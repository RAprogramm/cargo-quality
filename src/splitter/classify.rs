// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Classify each top-level item: keep it in the parent, or move it to a child
//! module file (with the visibility rewrites + re-export needed to preserve the
//! API).

use masterror::AppError;
use proc_macro2::Span;
use quote::quote;
use syn::{Attribute, Field, ImplItem, Item, Meta, Type, Visibility, spanned::Spanned};

fn safety_span(safety: &syn::Safety) -> Option<Span> {
    match safety {
        syn::Safety::Unsafe(token) => Some(token.span),
        syn::Safety::Safe(_) | syn::Safety::Default => None
    }
}

fn unsafety_span(unsafety: &Option<syn::token::Unsafe>) -> Option<Span> {
    unsafety.as_ref().map(|t| t.span)
}

/// Result of classifying one item.
#[derive(Debug, Clone)]
pub enum ItemClass {
    /// Stays in the parent module verbatim (`use`, `mod`, `macro_rules!`, …).
    Keep,
    /// Moves into a child file.
    Move(MoveInfo)
}

#[derive(Debug, Clone)]
pub struct MoveInfo {
    /// Target file stem.
    pub group:          String,
    /// Re-export for the parent (vis string, ident, cfg attrs). `None` for
    /// `impl`.
    pub reexport:       Option<ReExport>,
    /// Visibility rewrites (item + members), in *absolute* source byte
    /// coordinates.
    pub vis_edits_abs:  Vec<AbsVisEdit>,
    /// Path rewrites (super:: -> super::super::, self:: -> super::), absolute
    /// coordinates.
    pub path_edits_abs: Vec<AbsVisEdit>
}

#[derive(Debug, Clone)]
pub struct ReExport {
    pub vis:       String,
    pub name:      String,
    pub cfg_attrs: Vec<String>
}

/// A visibility/path edit in absolute source coordinates. A zero-width range is
/// an insertion.
#[derive(Debug, Clone)]
pub struct AbsVisEdit {
    pub start: usize,
    pub end:   usize,
    pub text:  String
}

impl AbsVisEdit {
    pub fn to_relative(self, base: usize) -> VisEdit {
        VisEdit {
            rel_start: self.start.saturating_sub(base),
            rel_end:   self.end.saturating_sub(base),
            text:      self.text
        }
    }
}

/// Relative edit within an item's source text.
#[derive(Debug, Clone)]
pub struct VisEdit {
    pub rel_start: usize,
    pub rel_end:   usize,
    pub text:      String
}

/// Render a visibility exactly as written (empty string for inherited/private).
fn render_vis(vis: &Visibility) -> String {
    match vis {
        Visibility::Inherited => String::new(),
        v => quote!(#v).to_string()
    }
}

/// Extract `#[cfg(...)]` / `#[cfg_attr(...)]` attributes as rendered strings.
fn cfg_attrs(attrs: &[Attribute]) -> Vec<String> {
    attrs
        .iter()
        .filter(|a| a.path().is_ident("cfg") || a.path().is_ident("cfg_attr"))
        .map(|a| quote!(#a).to_string())
        .collect()
}

fn tok_start(span: Span) -> usize {
    span.byte_range().start
}

/// Produce an edit that widens `vis` to at least `pub(crate)`, inserting at
/// `insert_at` when the visibility is currently inherited (private).
fn widen_to_crate(vis: &Visibility, insert_at: usize) -> Option<AbsVisEdit> {
    match vis {
        Visibility::Public(_) => None,
        Visibility::Restricted(r) => {
            if r.in_token.is_none() && r.path.is_ident("crate") {
                None
            } else {
                let span = vis.span().byte_range();
                Some(AbsVisEdit {
                    start: span.start,
                    end:   span.end,
                    text:  "pub(crate)".into()
                })
            }
        }
        Visibility::Inherited => Some(AbsVisEdit {
            start: insert_at,
            end:   insert_at,
            text:  "pub(crate) ".into()
        })
    }
}

/// Base identifier of a (possibly wrapped) type, used to key `impl` blocks.
fn type_base_ident(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
        Type::Reference(r) => type_base_ident(&r.elem),
        Type::Paren(p) => type_base_ident(&p.elem),
        Type::Group(g) => type_base_ident(&g.elem),
        Type::Slice(s) => type_base_ident(&s.elem),
        Type::Array(a) => type_base_ident(&a.elem),
        Type::Ptr(p) => type_base_ident(&p.elem),
        _ => None
    }
}

fn min_start(opts: &[Option<Span>], keyword: Span) -> usize {
    let mut m = tok_start(keyword);
    for o in opts.iter().flatten() {
        m = m.min(tok_start(*o));
    }
    m
}

/// Insertion offset for a field's visibility (after attributes, before the
/// name/type).
fn field_insert_at(field: &Field) -> usize {
    match &field.ident {
        Some(id) => tok_start(id.span()),
        None => tok_start(field.ty.span())
    }
}

/// Collect widening edits for the members of a struct/union/inherent-impl.
///
/// # Notes
///
/// - Inherent impl: members carry their own visibility.
fn member_edits(item: &Item) -> Vec<AbsVisEdit> {
    let mut edits = Vec::new();
    match item {
        Item::Struct(it) => {
            for f in &it.fields {
                if f.ident.is_some()
                    && let Some(e) = widen_to_crate(&f.vis, field_insert_at(f))
                {
                    edits.push(e);
                }
            }
        }
        Item::Union(it) => {
            for f in &it.fields.named {
                if let Some(e) = widen_to_crate(&f.vis, field_insert_at(f)) {
                    edits.push(e);
                }
            }
        }
        Item::Impl(it) if it.trait_.is_none() => {
            for member in &it.items {
                match member {
                    ImplItem::Fn(f) => {
                        let insert = min_start(
                            &[
                                f.sig.constness.map(|t| t.span()),
                                f.sig.asyncness.map(|t| t.span()),
                                safety_span(&f.sig.safety),
                                f.sig.abi.as_ref().map(|a| a.extern_token.span())
                            ],
                            f.sig.fn_token.span()
                        );
                        if let Some(e) = widen_to_crate(&f.vis, insert) {
                            edits.push(e);
                        }
                    }
                    ImplItem::Const(c) => {
                        if let Some(e) = widen_to_crate(&c.vis, tok_start(c.const_token.span())) {
                            edits.push(e);
                        }
                    }
                    ImplItem::Type(t) => {
                        if let Some(e) = widen_to_crate(&t.vis, tok_start(t.type_token.span())) {
                            edits.push(e);
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    edits
}

/// Whether the compiler insists on finding the item at the file root.
///
/// `fn main` is the binary entry point and proc-macro definitions have to live
/// in the crate root, so moving either of them out of the parent file breaks
/// the build (`main` function not found, proc-macro not exported).
fn must_stay_at_root(item: &Item) -> bool {
    let Item::Fn(it) = item else {
        return false;
    };
    if it.sig.ident == "main" {
        return true;
    }
    it.attrs.iter().any(|attr| {
        attr.path().is_ident("proc_macro")
            || attr.path().is_ident("proc_macro_derive")
            || attr.path().is_ident("proc_macro_attribute")
    })
}

pub fn classify(item: &Item, _src: &str) -> Result<ItemClass, AppError> {
    if must_stay_at_root(item) {
        return Ok(ItemClass::Keep);
    }
    let mut members = member_edits(item);
    members.extend(pathfix::relative_path_edits(item)?);
    match item {
        Item::Struct(it) => Ok(named(
            &it.vis,
            &it.ident,
            tok_start(it.struct_token.span()),
            &it.attrs,
            members
        )),
        Item::Enum(it) => Ok(named(
            &it.vis,
            &it.ident,
            tok_start(it.enum_token.span()),
            &it.attrs,
            members
        )),
        Item::Union(it) => Ok(named(
            &it.vis,
            &it.ident,
            tok_start(it.union_token.span()),
            &it.attrs,
            members
        )),
        Item::Trait(it) => {
            let insert = min_start(
                &[
                    unsafety_span(&it.unsafety),
                    it.modifiers.auto_token.map(|t| t.span())
                ],
                it.trait_token.span()
            );
            Ok(named(&it.vis, &it.ident, insert, &it.attrs, members))
        }
        Item::TraitAlias(it) => Ok(named(
            &it.vis,
            &it.ident,
            tok_start(it.trait_token.span()),
            &it.attrs,
            members
        )),
        Item::Type(it) => Ok(named(
            &it.vis,
            &it.ident,
            tok_start(it.type_token.span()),
            &it.attrs,
            members
        )),
        Item::Const(it) => Ok(named(
            &it.vis,
            &it.ident,
            tok_start(it.const_token.span()),
            &it.attrs,
            members
        )),
        Item::Static(it) => Ok(named(
            &it.vis,
            &it.ident,
            tok_start(it.static_token.span()),
            &it.attrs,
            members
        )),
        Item::Fn(it) => {
            let insert = min_start(
                &[
                    it.sig.constness.map(|t| t.span()),
                    it.sig.asyncness.map(|t| t.span()),
                    safety_span(&it.sig.safety),
                    it.sig.abi.as_ref().map(|a| a.extern_token.span())
                ],
                it.sig.fn_token.span()
            );
            Ok(named(&it.vis, &it.sig.ident, insert, &it.attrs, members))
        }
        Item::Impl(it) => {
            let self_type = type_base_ident(&it.self_ty).unwrap_or_else(|| "impl".to_string());
            let group = if let Some((path, _)) = &it.trait_ {
                let trait_name = path
                    .segments
                    .last()
                    .map(|segment| segment.ident.to_string())
                    .unwrap_or_else(|| "trait".to_string());
                format!(
                    "impl_{}_for_{}",
                    to_snake(&trait_name),
                    to_snake(&self_type)
                )
            } else {
                to_snake(&self_type)
            };
            Ok(ItemClass::Move(MoveInfo {
                group,
                reexport: None,
                vis_edits_abs: members,
                path_edits_abs: Vec::new()
            }))
        }
        _ => Ok(ItemClass::Keep)
    }
}

/// Check if an item is a `#[cfg(test)] mod tests { ... }` module
pub fn is_test_module(item: &Item) -> bool {
    if let Item::Mod(mod_item) = item {
        mod_item.attrs.iter().any(|attr| {
            if attr.path().is_ident("cfg") {
                if let Meta::List(list) = &attr.meta {
                    return list.tokens.to_string().contains("test");
                }
            }
            false
        })
    } else {
        false
    }
}

/// Extract test functions from a `#[cfg(test)] mod tests` module
/// Returns a list of (test_name, tested_item_name_hint)
///
/// # Notes
///
/// - Try to infer what item this test is for
pub fn extract_tests_from_module(item: &Item) -> Vec<(String, String)> {
    let mut tests = Vec::new();
    if let Item::Mod(mod_item) = item {
        if let Some((_, items)) = &mod_item.content {
            for inner_item in items {
                if let Item::Fn(fn_item) = inner_item {
                    if fn_item.attrs.iter().any(|a| a.path().is_ident("test")) {
                        let test_name = fn_item.sig.ident.to_string();
                        let tested_hint = infer_tested_item(&test_name);
                        tests.push((test_name, tested_hint));
                    }
                }
            }
        }
    }
    tests
}

/// Extract test function source code from a test module
/// Returns a list of (test_name, source_code, tested_item_hint)
///
/// # Notes
///
/// - Extract source code for this test function
pub fn extract_test_functions(item: &Item, src: &str) -> Vec<(String, String, String)> {
    let mut tests = Vec::new();
    if let Item::Mod(mod_item) = item {
        if let Some((_, items)) = &mod_item.content {
            for inner_item in items {
                if let Item::Fn(fn_item) = inner_item {
                    if fn_item.attrs.iter().any(|a| a.path().is_ident("test")) {
                        let test_name = fn_item.sig.ident.to_string();
                        let tested_hint = infer_tested_item(&test_name);
                        let span = fn_item.span().byte_range();
                        let test_src = src[span.start..span.end].to_string();
                        tests.push((test_name, test_src, tested_hint));
                    }
                }
            }
        }
    }
    tests
}

/// Infer which item a test function is testing based on naming convention
/// e.g., test_foo -> foo, test_bar_baz -> bar_baz
fn infer_tested_item(test_name: &str) -> String {
    test_name
        .strip_prefix("test_")
        .unwrap_or(test_name)
        .to_string()
}

/// # Notes
///
/// - Leave these in the parent untouched: * anonymous items (`const _: T =
///   ...;`) — can't be re-exported by name; * `_`-prefixed items —
///   conventionally side-effect-only (e.g. compile-time assertions), so
///   re-exporting them just yields dead `use` warnings; * raw identifiers —
///   awkward to re-export and rare. Kept private items stay reachable from
///   child modules via `use super::*`.
fn named(
    vis: &Visibility,
    ident: &syn::Ident,
    insert_at: usize,
    attrs: &[Attribute],
    mut edits: Vec<AbsVisEdit>
) -> ItemClass {
    let name = ident.to_string();
    if name.starts_with('_') || name.starts_with("r#") {
        return ItemClass::Keep;
    }
    let group = to_snake(&name);
    let reexport = Some(ReExport {
        vis: render_vis(vis),
        name,
        cfg_attrs: cfg_attrs(attrs)
    });
    if let Some(e) = widen_to_crate(vis, insert_at) {
        edits.push(e);
    }
    ItemClass::Move(MoveInfo {
        group,
        reexport,
        vis_edits_abs: edits,
        path_edits_abs: Vec::new()
    })
}

pub fn to_snake(name: &str) -> String {
    let mut result = String::with_capacity(name.len());
    for (i, ch) in name.chars().enumerate() {
        if ch.is_uppercase() {
            if i > 0 {
                result.push('_');
            }
            if let Some(lowercase) = ch.to_lowercase().next() {
                result.push(lowercase);
            }
        } else {
            result.push(ch);
        }
    }
    result
}

mod pathfix {
    use syn::visit::{self, Visit};

    use super::*;

    struct PathFixer {
        mod_depth: usize,
        edits:     Vec<AbsVisEdit>
    }

    impl<'ast> Visit<'ast> for PathFixer {
        fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
            self.mod_depth += 1;
            visit::visit_item_mod(self, m);
            self.mod_depth -= 1;
        }

        fn visit_visibility(&mut self, _v: &'ast syn::Visibility) {}

        fn visit_attribute(&mut self, _a: &'ast syn::Attribute) {}

        fn visit_item_use(&mut self, u: &'ast syn::ItemUse) {
            if self.mod_depth == 0
                && let syn::UseTree::Path(path) = &u.tree
            {
                let range = path.ident.span().byte_range();
                match path.ident.to_string().as_str() {
                    "super" => {
                        self.edits.push(AbsVisEdit {
                            start: range.start,
                            end:   range.start,
                            text:  "super::".into()
                        });
                        return;
                    }
                    "self" => {
                        self.edits.push(AbsVisEdit {
                            start: range.start,
                            end:   range.end,
                            text:  "super".into()
                        });
                        return;
                    }
                    _ => {}
                }
            }
            visit::visit_item_use(self, u);
        }

        fn visit_path(&mut self, p: &'ast syn::Path) {
            if p.leading_colon.is_none() && p.segments.len() >= 2 {
                let first = &p.segments[0].ident;
                let range = first.span().byte_range();
                match first.to_string().as_str() {
                    "super" => self.edits.push(AbsVisEdit {
                        start: range.start,
                        end:   range.start,
                        text:  "super::".into()
                    }),
                    "self" if self.mod_depth == 0 => self.edits.push(AbsVisEdit {
                        start: range.start,
                        end:   range.end,
                        text:  "super".into()
                    }),
                    _ => {}
                }
            }
            visit::visit_path(self, p);
        }

        /// # Notes
        ///
        /// - Visit bounds which may contain self:: or super:: paths
        fn visit_type_param(&mut self, tp: &'ast syn::TypeParam) {
            visit::visit_type_param(self, tp);
        }

        fn visit_type_param_bound(&mut self, bound: &'ast syn::TypeParamBound) {
            visit::visit_type_param_bound(self, bound);
        }
    }

    pub fn relative_path_edits(item: &syn::Item) -> Result<Vec<AbsVisEdit>, AppError> {
        let mut fixer = PathFixer {
            mod_depth: 0,
            edits:     Vec::new()
        };
        fixer.visit_item(item);
        Ok(fixer.edits)
    }
}

#[cfg(test)]
mod tests {
    use syn::parse_quote;

    use super::*;

    #[test]
    fn test_classify_struct() {
        let item: Item = parse_quote! {
            pub struct Foo { bar: i32 }
        };
        match classify(&item, "").unwrap() {
            ItemClass::Move(info) => {
                assert_eq!(info.group, "foo");
                assert!(info.reexport.is_some());
            }
            ItemClass::Keep => panic!("expected Move")
        }
    }

    #[test]
    fn test_classify_private_struct() {
        let item: Item = parse_quote! {
            struct Foo { bar: i32 }
        };
        match classify(&item, "").unwrap() {
            ItemClass::Move(info) => {
                assert_eq!(info.group, "foo");
                let re = info.reexport.unwrap();
                assert_eq!(re.vis, "");
            }
            ItemClass::Keep => panic!("expected Move")
        }
    }

    #[test]
    fn test_classify_keeps_entry_points_and_proc_macros() {
        let main_fn: Item = parse_quote! {
            fn main() {}
        };
        assert!(matches!(classify(&main_fn, "").unwrap(), ItemClass::Keep));
        let macro_def: Item = parse_quote! {
            #[proc_macro]
            pub fn expand(_: TokenStream) -> TokenStream {
                TokenStream::new()
            }
        };
        assert!(matches!(classify(&macro_def, "").unwrap(), ItemClass::Keep));
        let helper: Item = parse_quote! {
            fn helper() {}
        };
        assert!(matches!(classify(&helper, "").unwrap(), ItemClass::Move(_)));
    }

    #[test]
    fn test_classify_keep_use() {
        let item: Item = parse_quote! {
            use std::fs::read;
        };
        assert!(matches!(classify(&item, "").unwrap(), ItemClass::Keep));
    }

    #[test]
    fn test_classify_keep_mod() {
        let item: Item = parse_quote! {
            mod inner;
        };
        assert!(matches!(classify(&item, "").unwrap(), ItemClass::Keep));
    }

    #[test]
    fn test_classify_keep_macro() {
        let item: Item = parse_quote! {
            macro_rules! foo { () => {} }
        };
        assert!(matches!(classify(&item, "").unwrap(), ItemClass::Keep));
    }

    #[test]
    fn test_classify_impl_inherent() {
        let item: Item = parse_quote! {
            impl Foo { fn bar(&self) {} }
        };
        match classify(&item, "").unwrap() {
            ItemClass::Move(info) => {
                assert_eq!(info.group, "foo");
                assert!(info.reexport.is_none());
            }
            ItemClass::Keep => panic!("expected Move")
        }
    }

    #[test]
    fn test_classify_impl_trait() {
        let item: Item = parse_quote! {
            impl Debug for Foo { fn fmt(&self, f: &mut Formatter) -> FmtResult { Ok(()) } }
        };
        match classify(&item, "").unwrap() {
            ItemClass::Move(info) => {
                assert_eq!(info.group, "impl_debug_for_foo");
                assert!(info.reexport.is_none());
            }
            ItemClass::Keep => panic!("expected Move")
        }
    }

    #[test]
    fn test_classify_tuple_struct_does_not_add_field_visibility() {
        let item: Item = parse_quote! {
            pub struct Pair(i32);
        };
        match classify(&item, "").unwrap() {
            ItemClass::Move(info) => assert!(info.vis_edits_abs.is_empty()),
            ItemClass::Keep => panic!("expected Move")
        }
    }

    #[test]
    fn test_to_snake() {
        assert_eq!(to_snake("FooBar"), "foo_bar");
        assert_eq!(to_snake("HTTPClient"), "h_t_t_p_client");
        assert_eq!(to_snake("foo_bar"), "foo_bar");
    }
}
