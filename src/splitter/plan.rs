// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Build a [`SplitPlan`] from a single source file: parse, classify, slice,
//! group, and render both the child files' item sources and the rewritten
//! parent.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::read_dir,
    path::{Path, PathBuf},
};

use masterror::AppError;
use syn::{Item, spanned::Spanned};
use tracing::{Level, debug, info, instrument, span};

use crate::{
    error::ParseError,
    splitter::{
        classify::{
            ItemClass, ReExport, VisEdit, classify, extract_test_functions,
            extract_tests_from_module, is_test_module, to_snake,
        },
        cluster::{ClusterConfig, cluster_items},
        config::SplitConfig,
        graph::{ItemId, build_graph, type_base_ident},
        render::{build_parent, leading_comment_start, render_child, unique_stem},
    },
};

/// How the file owns its submodules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// File is mod.rs, lib.rs, or main.rs - owns a directory.
    DirOwner,
    /// Regular file - creates adjacent directory.
    Adjacent,
}

/// A moved item with all its metadata.
#[derive(Debug, Clone)]
pub struct MovedItem {
    pub group: String,
    pub leading_comment: String,
    pub text: String,
    pub vis_edits: Vec<VisEdit>,
    pub reexport: Option<ReExport>,
    pub order: usize,
}

/// A child module file with its item indices.
#[derive(Debug, Clone)]
pub struct GroupFile {
    pub stem: String,
    pub item_indices: Vec<usize>,
}

/// Complete split plan.
#[derive(Debug, Clone)]
pub struct SplitPlan {
    pub source_path: PathBuf,
    pub layout: Layout,
    pub out_dir: PathBuf,
    pub parent_contents: String,
    pub moved: Vec<MovedItem>,
    pub files: Vec<GroupFile>,
    /// Names of macro_rules! definitions that are used by moved items
    /// and need #[macro_export] added.
    pub macros_to_export: Vec<String>,
    /// Impl blocks that should be transformed into facades.
    pub impl_facades: Vec<ImplFacadePlan>,
}

/// Plan for transforming an impl block into a facade.
#[derive(Debug, Clone)]
pub struct ImplFacadePlan {
    /// Original span of the impl block
    pub span: (usize, usize),
    /// Self type name (e.g., "Foo")
    pub self_type: String,
    /// Whether this is a trait impl
    pub is_trait_impl: bool,
    /// Trait name if trait impl
    pub trait_name: Option<String>,
    /// Methods to re-export
    pub methods: Vec<String>,
}

/// Determine how the file owns its submodules.
fn layout_of(path: &Path) -> Layout {
    match path.file_name().and_then(|s| s.to_str()) {
        Some("mod.rs") | Some("lib.rs") | Some("main.rs") => Layout::DirOwner,
        _ => Layout::Adjacent,
    }
}

/// Build the split plan for `path` with the already-read `src`.
///
/// # Notes
///
/// - Collect all top-level items with their classification
/// - Build dependency graph
/// - Cluster items into groups
/// - Convert groups to GroupFile structure with unique stems
/// - First, collect all raw items with their group assignments
/// - We need to map items back to their classification For simplicity, we'll
///   re-iterate and match by order
/// - Build a map from item name to group for test assignment
/// - Handle test modules: extract tests and assign to appropriate groups
/// - Try to find the group for the tested item
/// - Add extracted test functions as RawItems
/// - Find the test module item
/// - Only add the specific test we're looking for
/// - Assign final, de-duplicated stems per raw group
/// - Materialise moved items with final stems
/// - Group moved item indices by final stem
/// - Rewrite the parent
#[instrument(skip(src, config), fields(path = %path.display(), max_lines = config.max_lines))]
pub fn build_plan(path: &Path, src: &str, config: &SplitConfig) -> Result<SplitPlan, AppError> {
    let _span = span!(Level::INFO, "build_plan", path = %path.display()).entered();
    info!("Parsing source file");
    let file = syn::parse_file(src).map_err(|e| {
        let parse_err: ParseError = ParseError::from(e);
        AppError::from(parse_err)
    })?;
    let layout = layout_of(path);
    let parent_dir = path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let out_dir = match layout {
        Layout::Adjacent => {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| AppError::validation("source file has no stem".to_string()))?;
            parent_dir.join(stem)
        }
        Layout::DirOwner => parent_dir.clone(),
    };
    let mut item_infos = Vec::new();
    let mut item_classes = Vec::new();
    for (_order, item) in file.items.iter().enumerate() {
        let span = item.span().byte_range();
        let (start, end) = (span.start, span.end);
        let line_count = src[start..end].lines().count();
        let (name, item_type) = item_info(item);
        item_infos.push((name, item_type, (start, end), line_count));
        let class = classify(item, src)?;
        item_classes.push(class);
    }
    let graph = build_graph(&file.items)?;

    // Collect macro definitions and find which are used by moved items.
    let mut macro_names: HashMap<String, ItemId> = HashMap::new();
    for (idx, item) in file.items.iter().enumerate() {
        if let Item::Macro(mac) = item {
            if let Some(ident) = &mac.ident {
                macro_names.insert(ident.to_string(), ItemId(idx));
            }
        }
    }
    let mut macros_to_export = Vec::new();
    for (idx, class) in item_classes.iter().enumerate() {
        if matches!(class, ItemClass::Move(_) | ItemClass::ImplFacade(_)) {
            let from_id = ItemId(idx);
            for edge in graph.outgoing(from_id) {
                if let Some(macro_name) = macro_names
                    .iter()
                    .find(|&(_, &id)| id == edge.to)
                    .map(|(n, _)| n)
                {
                    if !macros_to_export.contains(macro_name) {
                        macros_to_export.push(macro_name.clone());
                    }
                }
            }
        }
    }

    let cluster_config = ClusterConfig::from_split_config(config);
    let groups = cluster_items(&item_classes, &item_infos, &graph, &cluster_config);
    let mut reserved = reserved_names(path, &out_dir, layout, &file);
    let mut files = Vec::new();
    let mut moved = Vec::new();
    let mut delete_ranges = Vec::new();
    let mut impl_facades = Vec::new();
    struct RawItem {
        group: String,
        leading_comment: String,
        text: String,
        vis_edits: Vec<VisEdit>,
        reexport: Option<ReExport>,
        order: usize,
        _delete: (usize, usize),
    }
    let mut raws: Vec<RawItem> = Vec::new();
    let mut consumed_end = 0usize;
    let mut group_for_order: HashMap<usize, String> = HashMap::new();
    for group in &groups {
        for item in &group.items {
            group_for_order.insert(item.id.0, group.name.clone());
        }
    }
    let mut name_to_group: HashMap<String, String> = HashMap::new();
    for group in &groups {
        for item in &group.items {
            name_to_group.insert(item.name.clone(), group.name.clone());
        }
    }
    let mut test_items: Vec<(usize, String, String)> = Vec::new();
    for (order, item) in file.items.iter().enumerate() {
        if is_test_module(item) {
            let tests = extract_tests_from_module(item);
            for (test_name, tested_hint) in tests {
                let group_name = name_to_group
                    .get(&tested_hint)
                    .cloned()
                    .unwrap_or_else(|| "tests".to_string());
                test_items.push((order, test_name, group_name));
            }
        }
    }
    for (order, item) in file.items.iter().enumerate() {
        let span = item.span().byte_range();
        let (start, end) = (span.start, span.end);
        let lead_start = leading_comment_start(src, consumed_end, start);
        let end_ext = extend_trailing_comment(src, end);
        consumed_end = end_ext;
        let class = &item_classes[order];
        match class {
            ItemClass::Move(info) => {
                let group_name = group_for_order
                    .get(&order)
                    .cloned()
                    .unwrap_or_else(|| info.group.clone());
                let leading_comment = src[lead_start..start].to_string();
                let text = src[start..end_ext].to_string();
                let vis_edits = info
                    .vis_edits_abs
                    .iter()
                    .map(|e| e.clone().to_relative(start))
                    .collect();
                let reexport = info.reexport.clone();
                raws.push(RawItem {
                    group: group_name,
                    leading_comment,
                    text,
                    vis_edits,
                    reexport,
                    order,
                    _delete: (lead_start, end_ext),
                });
                delete_ranges.push((lead_start, end_ext));
            }
            ItemClass::ImplFacade(facade_info) => {
                // For impl facade, we keep the impl block in parent (as facade)
                // and create separate moved items for each method

                // The impl block itself stays in parent - we don't delete it
                // But we need to transform it into a facade

                // Create moved items for each method (for child modules)
                // But DON'T add to delete_ranges - the facade replacement will
                // handle the entire impl block
                for (method_name, method_span, method_pure_lines) in &facade_info.methods {
                    let method_start = method_span.0;
                    let method_end = method_span.1;
                    let method_lead_start = leading_comment_start(src, consumed_end, method_start);
                    let method_end_ext = extend_trailing_comment(src, method_end);

                    let leading_comment = src[method_lead_start..method_start].to_string();
                    let text = src[method_start..method_end_ext].to_string();

                    // Create a synthetic MoveInfo for this method
                    let group = format!("{}_{}", facade_info.self_type, to_snake(method_name));
                    let reexport = Some(crate::splitter::classify::ReExport {
                        vis: "pub".to_string(),
                        name: method_name.clone(),
                        cfg_attrs: Vec::new(),
                    });

                    raws.push(RawItem {
                        group,
                        leading_comment,
                        text,
                        vis_edits: Vec::new(),
                        reexport,
                        order,
                        // Don't delete individual methods - facade replacement
                        // handles the whole impl block
                        _delete: (0, 0),
                    });
                    // NOTE: Don't add to delete_ranges - facade replacement
                    // handles the whole impl block
                }

                // The impl block itself stays in parent - mark it for facade
                // transformation We'll handle the facade generation in
                // render.rs For now, don't delete the impl block

                // Collect facade info for render.rs
                let facade_plan = ImplFacadePlan {
                    span: facade_info.span,
                    self_type: facade_info.self_type.clone(),
                    is_trait_impl: facade_info.is_trait_impl,
                    trait_name: facade_info.trait_name.clone(),
                    methods: facade_info
                        .methods
                        .iter()
                        .map(|(name, _, _)| name.clone())
                        .collect(),
                };
                impl_facades.push(facade_plan);
            }
            ItemClass::Keep => {
                // Keep items stay in parent, nothing to do
            }
        }
    }
    for (mod_order, test_name, group_name) in &test_items {
        if let Some(test_mod_item) = file.items.get(*mod_order) {
            let tests = extract_test_functions(test_mod_item, src);
            for (t_name, t_src, _tested_hint) in tests {
                if t_name == *test_name {
                    let leading_comment = String::new();
                    let vis_edits: Vec<VisEdit> = Vec::new();
                    raws.push(RawItem {
                        group: group_name.clone(),
                        leading_comment,
                        text: t_src,
                        vis_edits,
                        reexport: None,
                        order: *mod_order,
                        _delete: (0, 0), // Don't delete from parent - the whole mod is deleted
                    });
                }
            }
        }
    }
    let mut stem_map: BTreeMap<String, String> = BTreeMap::new();
    let mut seen_order: Vec<String> = Vec::new();
    for r in &raws {
        if !stem_map.contains_key(&r.group) {
            seen_order.push(r.group.clone());
            stem_map.insert(r.group.clone(), String::new());
        }
    }
    for raw_group in &seen_order {
        let final_stem = unique_stem(raw_group, &mut reserved);
        stem_map.insert(raw_group.clone(), final_stem);
    }
    for r in &raws {
        let group = stem_map[&r.group].clone();
        moved.push(MovedItem {
            group,
            leading_comment: r.leading_comment.clone(),
            text: r.text.clone(),
            vis_edits: r.vis_edits.clone(),
            reexport: r.reexport.clone(),
            order: r.order,
        });
    }
    let mut files_map: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, m) in moved.iter().enumerate() {
        files_map.entry(m.group.clone()).or_default().push(idx);
    }
    for (stem, mut item_indices) in files_map {
        item_indices.sort_by_key(|&i| moved[i].order);
        files.push(GroupFile { stem, item_indices });
    }
    let parent_contents = build_parent(
        src,
        &mut delete_ranges,
        &files,
        &moved,
        &macros_to_export,
        &impl_facades,
    );
    Ok(SplitPlan {
        source_path: path.to_path_buf(),
        layout,
        out_dir,
        parent_contents,
        moved,
        files,
        macros_to_export,
        impl_facades,
    })
}

/// # Notes
///
/// - In syn 3.0, trait_ is Option<(Path, Token![for])> where the first element
///   is the trait path.
fn item_info(item: &syn::Item) -> (String, crate::splitter::graph::ItemType) {
    use crate::splitter::graph::ItemType;
    match item {
        syn::Item::Struct(it) => (it.ident.to_string(), ItemType::Struct),
        syn::Item::Enum(it) => (it.ident.to_string(), ItemType::Enum),
        syn::Item::Union(it) => (it.ident.to_string(), ItemType::Union),
        syn::Item::Trait(it) => (it.ident.to_string(), ItemType::Trait),
        syn::Item::Type(it) => (it.ident.to_string(), ItemType::TypeAlias),
        syn::Item::Const(it) => (it.ident.to_string(), ItemType::Const),
        syn::Item::Static(it) => (it.ident.to_string(), ItemType::Static),
        syn::Item::Fn(it) => (it.sig.ident.to_string(), ItemType::Function),
        syn::Item::Impl(it) => {
            if it.trait_.is_none() {
                let name = type_base_ident(&it.self_ty).unwrap_or_else(|| "impl".to_string());
                (format!("impl_{}", name), ItemType::ImplInherent)
            } else {
                let trait_name = it
                    .trait_
                    .as_ref()
                    .and_then(|(path, _)| path.segments.last().map(|s| s.ident.to_string()))
                    .unwrap_or_else(|| "Trait".to_string());
                let self_name = type_base_ident(&it.self_ty).unwrap_or_else(|| "impl".to_string());
                (
                    format!("impl_{}_for_{}", trait_name, self_name),
                    ItemType::ImplTrait,
                )
            }
        }
        _ => ("unknown".to_string(), ItemType::Function),
    }
}

/// Names already taken in the target directory / parent module.
fn reserved_names(
    path: &Path,
    out_dir: &Path,
    layout: Layout,
    file: &syn::File,
) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for item in &file.items {
        match item {
            syn::Item::Mod(m) => {
                set.insert(m.ident.to_string());
            }
            syn::Item::Use(u) => collect_use_names(&u.tree, &mut set),
            _ => {}
        }
    }
    if let Ok(rd) = read_dir(out_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("rs") {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    set.insert(stem.to_string());
                }
            }
        }
    }
    if layout == Layout::DirOwner {
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            set.insert(stem.to_string());
        }
    }
    set
}

fn collect_use_names(tree: &syn::UseTree, set: &mut BTreeSet<String>) {
    match tree {
        syn::UseTree::Path(p) => collect_use_names(&p.tree, set),
        syn::UseTree::Name(n) => {
            set.insert(n.ident.to_string());
        }
        syn::UseTree::Rename(r) => {
            set.insert(r.rename.to_string());
        }
        syn::UseTree::Group(g) => {
            for item in &g.items {
                collect_use_names(item, set);
            }
        }
        syn::UseTree::Glob(_) => {}
    }
}

/// Extend range to include trailing comment on the same line.
///
/// # Notes
///
/// - Skip to end of line
fn extend_trailing_comment(src: &str, end: usize) -> usize {
    let mut e = end;
    while e < src.len() {
        match src.as_bytes()[e] {
            b' ' | b'\t' => e += 1,
            b'/' if e + 1 < src.len() && src.as_bytes()[e + 1] == b'/' => {
                while e < src.len() && src.as_bytes()[e] != b'\n' {
                    e += 1;
                }
            }
            b'\n' => {
                e += 1;
                break;
            }
            _ => break,
        }
    }
    e
}

use std::collections::HashMap;

#[cfg(test)]
mod tests {
    use std::{
        fs::{create_dir_all, write},
        io::Write,
        path::PathBuf,
    };

    use tempfile::{NamedTempFile, TempDir};

    use super::*;
    use crate::splitter::{config::SplitConfig, graph::ItemType};

    /// Build a plan for `src` stored at `path` with the default configuration.
    fn plan_for(path: &Path, src: &str) -> SplitPlan {
        let config = SplitConfig::default();
        build_plan(path, src, &config).unwrap()
    }

    #[test]
    fn test_build_plan_simple() {
        let src = r#"
pub struct Foo {
    bar: i32,
}

impl Foo {
    pub fn new() -> Self {
        Self { bar: 0 }
    }
}
"#;
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(src.as_bytes()).unwrap();
        file.flush().unwrap();
        let config = SplitConfig::default();
        let plan = build_plan(file.path(), src, &config).unwrap();
        assert!(!plan.files.is_empty());
        assert!(!plan.moved.is_empty());
        assert!(plan.parent_contents.contains("mod "));
    }

    #[test]
    fn test_layout_detection() {
        assert_eq!(layout_of(Path::new("src/mod.rs")), Layout::DirOwner);
        assert_eq!(layout_of(Path::new("src/lib.rs")), Layout::DirOwner);
        assert_eq!(layout_of(Path::new("src/main.rs")), Layout::DirOwner);
        assert_eq!(layout_of(Path::new("src/foo.rs")), Layout::Adjacent);
        assert_eq!(layout_of(Path::new("/")), Layout::Adjacent);
    }

    #[test]
    fn test_extend_trailing_comment() {
        let src = "struct Foo;\n// comment\n";
        let end = src.find(";").unwrap() + 1;
        let extended = extend_trailing_comment(src, end);
        assert!(extended > end);
    }

    #[test]
    fn test_build_plan_rejects_invalid_source() {
        let config = SplitConfig::default();
        let error = build_plan(Path::new("broken.rs"), "pub struct Foo {", &config).unwrap_err();
        assert!(error.to_string().contains("Parse error"));
    }

    #[test]
    fn test_build_plan_rejects_path_without_stem() {
        let config = SplitConfig::default();
        let error = build_plan(Path::new("/"), "pub struct Foo;", &config).unwrap_err();
        assert!(error.to_string().contains("no stem"));
    }

    #[test]
    fn test_build_plan_empty_source_creates_no_files() {
        let plan = plan_for(Path::new("empty.rs"), "");
        assert!(plan.moved.is_empty());
        assert!(plan.files.is_empty());
        assert!(plan.parent_contents.contains("generated submodules"));
    }

    #[test]
    fn test_build_plan_uses_sibling_directory_for_adjacent_layout() {
        let plan = plan_for(Path::new("src/sample.rs"), "pub struct Foo { bar: i32 }\n");
        assert_eq!(plan.layout, Layout::Adjacent);
        assert_eq!(plan.out_dir, PathBuf::from("src/sample"));
        let rootless = plan_for(Path::new("sample.rs"), "pub struct Foo { bar: i32 }\n");
        assert_eq!(rootless.out_dir, PathBuf::from("sample"));
    }

    #[test]
    fn test_build_plan_uses_parent_directory_for_dir_owner_layout() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("mod.rs");
        let src = "pub struct Foo { bar: i32 }\n";
        write(&path, src).unwrap();
        let plan = plan_for(&path, src);
        assert_eq!(plan.layout, Layout::DirOwner);
        assert_eq!(plan.out_dir, dir.path());
        let empty_dir = TempDir::new().unwrap();
        let empty_path = empty_dir.path().join("mod.rs");
        write(&empty_path, "").unwrap();
        let empty_plan = plan_for(&empty_path, "");
        assert!(empty_plan.moved.is_empty());
        assert!(empty_plan.files.is_empty());
    }

    #[test]
    fn test_build_plan_keeps_use_items_in_parent() {
        let src = "use std::io;\npub struct Foo { bar: i32 }\n";
        let plan = plan_for(Path::new("src/sample.rs"), src);
        assert_eq!(plan.moved.len(), 1);
        assert!(plan.moved[0].text.contains("struct Foo"));
        assert!(plan.parent_contents.contains("use std::io;"));
    }

    #[test]
    fn test_build_plan_moves_test_functions_out_of_test_module() {
        let src = r#"
pub struct foo {
    bar: i32,
}

#[cfg(test)]
mod checks {
    #[test]
    fn test_foo() {
        assert_eq!(foo { bar: 1 }.bar, 1);
    }

    #[test]
    fn test_unknown_item() {
        assert!(true);
    }
}
"#;
        let plan = plan_for(Path::new("src/sample.rs"), src);
        let foo_test = plan
            .moved
            .iter()
            .find(|item| item.text.contains("fn test_foo"))
            .unwrap();
        assert_eq!(foo_test.group, "foo");
        let unknown = plan
            .moved
            .iter()
            .find(|item| item.text.contains("fn test_unknown_item"))
            .unwrap();
        assert_eq!(unknown.group, "tests");
        assert!(
            !plan
                .moved
                .iter()
                .any(|item| item.text.contains("mod checks"))
        );
    }

    #[test]
    fn test_item_info_reports_type_for_every_item_kind() {
        let src = r#"
struct S;
enum E { A }
union U { f: i32 }
trait T { fn m(&self); }
type Alias = i32;
const C: i32 = 1;
static ST: i32 = 2;
fn f() {}
impl S { fn m(&self) {} }
impl T for S {}
mod m;
"#;
        let file = syn::parse_file(src).unwrap();
        let infos: Vec<(String, ItemType)> = file.items.iter().map(item_info).collect();
        assert_eq!(infos[0], ("S".to_string(), ItemType::Struct));
        assert_eq!(infos[1], ("E".to_string(), ItemType::Enum));
        assert_eq!(infos[2], ("U".to_string(), ItemType::Union));
        assert_eq!(infos[3], ("T".to_string(), ItemType::Trait));
        assert_eq!(infos[4], ("Alias".to_string(), ItemType::TypeAlias));
        assert_eq!(infos[5], ("C".to_string(), ItemType::Const));
        assert_eq!(infos[6], ("ST".to_string(), ItemType::Static));
        assert_eq!(infos[7], ("f".to_string(), ItemType::Function));
        assert_eq!(infos[8], ("impl_S".to_string(), ItemType::ImplInherent));
        assert_eq!(infos[9], ("impl_T_for_S".to_string(), ItemType::ImplTrait));
        assert_eq!(infos[10], ("unknown".to_string(), ItemType::Function));
    }

    #[test]
    fn test_reserved_names_collects_modules_and_use_aliases() {
        let src = r#"
mod inner;
use a::b;
use c;
use d as e;
use f::{g, h};
use i::*;
"#;
        let file = syn::parse_file(src).unwrap();
        let reserved = reserved_names(
            Path::new("src/mod.rs"),
            Path::new("src"),
            Layout::DirOwner,
            &file,
        );
        assert!(reserved.contains("inner"));
        assert!(reserved.contains("b"));
        assert!(reserved.contains("c"));
        assert!(reserved.contains("e"));
        assert!(reserved.contains("g"));
        assert!(reserved.contains("h"));
        assert!(!reserved.contains("i"));
        assert!(reserved.contains("mod"));
    }

    #[test]
    fn test_reserved_names_ignores_non_rust_files() {
        let dir = TempDir::new().unwrap();
        write(dir.path().join("existing.rs"), "").unwrap();
        write(dir.path().join("notes.txt"), "").unwrap();
        let file = syn::parse_file("").unwrap();
        let reserved = reserved_names(
            Path::new("src/sample.rs"),
            dir.path(),
            Layout::Adjacent,
            &file,
        );
        assert!(reserved.contains("existing"));
        assert!(!reserved.contains("notes"));
        let root = reserved_names(Path::new("/"), dir.path(), Layout::DirOwner, &file);
        assert!(root.contains("existing"));
        assert!(!root.contains("mod"));
    }

    #[test]
    fn test_build_plan_avoids_existing_child_file_names() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("sample.rs");
        let src = "pub struct Foo { bar: i32 }\n";
        write(&path, src).unwrap();
        let out_dir = dir.path().join("sample");
        create_dir_all(&out_dir).unwrap();
        write(out_dir.join("foo.rs"), "").unwrap();
        let plan = plan_for(&path, src);
        assert_eq!(plan.files.len(), 1);
        assert_eq!(plan.files[0].stem, "foo_2");
    }

    #[test]
    fn test_extend_trailing_comment_handles_all_terminators() {
        let src = "struct Foo; // trailing\nstruct Bar;";
        let end = src.find(';').unwrap() + 1;
        let extended = extend_trailing_comment(src, end);
        assert_eq!(&src[end..extended], " // trailing\n");
        let dense = "struct Foo;struct Bar;";
        let dense_end = dense.find(';').unwrap() + 1;
        assert_eq!(extend_trailing_comment(dense, dense_end), dense_end);
        assert_eq!(extend_trailing_comment("", 0), 0);
    }

    #[test]
    fn test_macro_export_detection() {
        let src = r#"
macro_rules! my_macro {
    () => { 42 };
}

pub struct Foo {
    bar: i32,
}

impl Foo {
    pub fn new() -> Self {
        Self { bar: my_macro!() }
    }
}
"#;
        let config = SplitConfig {
            max_lines: 5,
            verify: false,
            format: false,
            ..Default::default()
        };
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(src.as_bytes()).unwrap();
        file.flush().unwrap();
        let plan = build_plan(file.path(), src, &config).unwrap();

        // Macro should be in macros_to_export
        assert!(plan.macros_to_export.contains(&"my_macro".to_string()));

        // Parent should have #[macro_export] on the macro
        assert!(plan.parent_contents.contains("#[macro_export]"));
        assert!(plan.parent_contents.contains("macro_rules! my_macro"));
    }

    #[test]
    fn test_generic_type_parameters_preserved() {
        let src = r#"
pub struct Container<T> {
    value: T,
}

impl<T> Container<T> {
    pub fn new(value: T) -> Self {
        Self { value }
    }
    
    pub fn get(&self) -> &T {
        &self.value
    }
}
"#;
        let config = SplitConfig {
            max_lines: 5,
            verify: false,
            format: false,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();

        // Both struct and impl should be moved together
        let container_moved = plan
            .moved
            .iter()
            .any(|m| m.text.contains("struct Container"));
        let impl_facade = plan.impl_facades.iter().any(|f| f.self_type == "Container");
        assert!(container_moved);
        assert!(impl_facade);

        // Child file should have proper generics
        for file in &plan.files {
            let child_content = render_child(&plan, file);
            if child_content.contains("struct Container") {
                assert!(child_content.contains("<T>"));
            }
        }
    }

    #[test]
    fn test_associated_types_in_traits() {
        let src = r#"
pub trait Iterator {
    type Item;
    fn next(&mut self) -> Option<Self::Item>;
}

pub struct MyIter {
    data: Vec<i32>,
}

impl Iterator for MyIter {
    type Item = i32;
    fn next(&mut self) -> Option<Self::Item> {
        self.data.pop()
    }
}
"#;
        let config = SplitConfig {
            max_lines: 5,
            verify: false,
            format: false,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();

        // Trait should be moved, impl should be facade
        let trait_moved = plan.moved.iter().any(|m| m.text.contains("trait Iterator"));
        let impl_facade = plan
            .impl_facades
            .iter()
            .any(|f| f.self_type == "MyIter" && f.trait_name.as_deref() == Some("Iterator"));
        assert!(trait_moved);
        assert!(impl_facade);
    }

    #[test]
    fn test_path_attribute_preserved() {
        let src = r#"
#[path = "custom.rs"]
pub mod custom_module;

pub struct Foo;
"#;
        let config = SplitConfig {
            max_lines: 2,
            verify: false,
            format: false,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();

        // The mod declaration with #[path] should stay in parent
        assert!(plan.parent_contents.contains("#[path = \"custom.rs\"]"));
        assert!(plan.parent_contents.contains("mod custom_module"));
    }

    #[test]
    fn test_unicode_identifiers() {
        let src = r#"
pub struct Данные {
    значение: i32,
}

impl Данные {
    pub fn новый() -> Self {
        Self { значение: 0 }
    }
}
"#;
        let config = SplitConfig {
            max_lines: 3,
            verify: false,
            format: false,
            snake_case: false, // Keep original names
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();

        // Unicode identifiers should work
        let struct_moved = plan.moved.iter().any(|m| m.text.contains("struct Данные"));
        let impl_facade = plan.impl_facades.iter().any(|f| f.self_type == "Данные");
        assert!(struct_moved);
        assert!(impl_facade);
    }

    #[test]
    fn test_raw_identifiers() {
        let src = r#"
pub struct r#type {
    r#struct: i32,
}

impl r#type {
    pub fn r#fn() -> Self {
        Self { r#struct: 0 }
    }
}
"#;
        let config = SplitConfig {
            max_lines: 3,
            verify: false,
            format: false,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();

        // Raw identifiers should be kept (not moved) as they start with r#
        let struct_kept = plan.moved.iter().any(|m| m.text.contains("struct r#type"));
        // Actually raw identifiers are kept in parent (they start with r# which
        // triggers Keep) So they should NOT be in moved
        let struct_in_parent = plan.parent_contents.contains("struct r#type");
        assert!(struct_in_parent);
    }

    #[test]
    fn test_const_and_static_items() {
        let src = r#"
pub const MAX_SIZE: usize = 1024;
pub static mut GLOBAL_COUNTER: i32 = 0;

pub fn helper() -> i32 {
    MAX_SIZE as i32 + unsafe { GLOBAL_COUNTER }
}
"#;
        let config = SplitConfig {
            max_lines: 3,
            verify: false,
            format: false,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();

        // Const and static should be moved
        let const_moved = plan.moved.iter().any(|m| m.text.contains("const MAX_SIZE"));
        let static_moved = plan
            .moved
            .iter()
            .any(|m| m.text.contains("static mut GLOBAL_COUNTER"));
        assert!(const_moved);
        assert!(static_moved);

        // Function using them should also be moved
        let fn_moved = plan.moved.iter().any(|m| m.text.contains("fn helper"));
        assert!(fn_moved);
    }

    #[test]
    fn test_type_alias_items() {
        let src = r#"
pub type Result<T> = std::result::Result<T, MyError>;
pub type Callback = fn(i32) -> i32;

pub struct MyError;
"#;
        let config = SplitConfig {
            max_lines: 3,
            verify: false,
            format: false,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();

        // Type aliases should be moved
        let type1_moved = plan.moved.iter().any(|m| m.text.contains("type Result"));
        let type2_moved = plan.moved.iter().any(|m| m.text.contains("type Callback"));
        assert!(type1_moved);
        assert!(type2_moved);
    }
}
