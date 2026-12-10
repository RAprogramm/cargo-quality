// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Dependency graph construction for call graph clustering.

use std::collections::{HashMap, HashSet};

use masterror::AppError;
use syn::{
    Item, Type,
    spanned::Spanned,
    visit::{self, Visit}
};

/// Unique identifier for a top-level item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub struct ItemId(pub usize);

/// Node in the dependency graph.
#[derive(Debug, Clone)]
pub struct ItemNode {
    pub id:        ItemId,
    pub name:      String,
    pub item_type: ItemType,
    pub span:      (usize, usize)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemType {
    Struct,
    Enum,
    Union,
    Trait,
    TypeAlias,
    Const,
    Static,
    Function,
    ImplInherent,
    ImplTrait
}

/// Edge in the dependency graph.
#[derive(Debug, Clone)]
pub struct DepEdge {
    pub from: ItemId,
    pub to:   ItemId,
    pub kind: DepKind
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepKind {
    Call,
    TypeUse,
    FieldAccess,
    TraitImpl
}

/// Complete dependency graph.
#[derive(Debug, Default)]
pub struct DepGraph {
    pub nodes:      HashMap<ItemId, ItemNode>,
    pub edges:      Vec<DepEdge>,
    pub name_to_id: HashMap<String, ItemId>
}

impl DepGraph {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_node(
        &mut self,
        id: ItemId,
        name: String,
        item_type: ItemType,
        span: (usize, usize)
    ) {
        self.name_to_id.insert(name.clone(), id);
        self.nodes.insert(
            id,
            ItemNode {
                id,
                name,
                item_type,
                span
            }
        );
    }

    pub fn add_edge(&mut self, from: ItemId, to: ItemId, kind: DepKind) {
        self.edges.push(DepEdge {
            from,
            to,
            kind
        });
    }

    pub fn get_id(&self, name: &str) -> Option<ItemId> {
        self.name_to_id.get(name).copied()
    }

    pub fn outgoing(&self, from: ItemId) -> Vec<&DepEdge> {
        self.edges.iter().filter(|e| e.from == from).collect()
    }

    pub fn incoming(&self, to: ItemId) -> Vec<&DepEdge> {
        self.edges.iter().filter(|e| e.to == to).collect()
    }

    /// Find strongly connected components using Tarjan's algorithm.
    pub fn scc(&self) -> Vec<Vec<ItemId>> {
        let mut index = 0;
        let mut indices = HashMap::new();
        let mut lowlink = HashMap::new();
        let mut on_stack = HashSet::new();
        let mut stack = Vec::new();
        let mut sccs = Vec::new();
        fn strongconnect(
            v: ItemId,
            graph: &DepGraph,
            index: &mut usize,
            indices: &mut HashMap<ItemId, usize>,
            lowlink: &mut HashMap<ItemId, usize>,
            on_stack: &mut HashSet<ItemId>,
            stack: &mut Vec<ItemId>,
            sccs: &mut Vec<Vec<ItemId>>
        ) {
            indices.insert(v, *index);
            lowlink.insert(v, *index);
            *index += 1;
            stack.push(v);
            on_stack.insert(v);
            for edge in graph.outgoing(v) {
                let w = edge.to;
                if !indices.contains_key(&w) {
                    strongconnect(w, graph, index, indices, lowlink, on_stack, stack, sccs);
                    lowlink.insert(v, lowlink[&v].min(lowlink[&w]));
                } else if on_stack.contains(&w) {
                    lowlink.insert(v, lowlink[&v].min(indices[&w]));
                }
            }
            if lowlink[&v] == indices[&v] {
                let mut scc = Vec::new();
                loop {
                    let w = stack.pop().unwrap();
                    on_stack.remove(&w);
                    scc.push(w);
                    if w == v {
                        break;
                    }
                }
                sccs.push(scc);
            }
        }
        for &node_id in self.nodes.keys() {
            if !indices.contains_key(&node_id) {
                strongconnect(
                    node_id,
                    self,
                    &mut index,
                    &mut indices,
                    &mut lowlink,
                    &mut on_stack,
                    &mut stack,
                    &mut sccs
                );
            }
        }
        sccs
    }
}

/// Build a dependency graph from a list of items.
///
/// # Notes
///
/// - First pass: register all nodes
/// - Second pass: build edges by visiting each item
pub fn build_graph(items: &[Item]) -> Result<DepGraph, AppError> {
    let mut graph = DepGraph::new();
    for (idx, item) in items.iter().enumerate() {
        let id = ItemId(idx);
        let (name, item_type) = item_info(item);
        let span = item.span().byte_range();
        graph.add_node(id, name, item_type, (span.start, span.end));
    }
    for (idx, item) in items.iter().enumerate() {
        let from_id = ItemId(idx);
        let mut visitor = GraphVisitor {
            graph: &mut graph,
            from_id
        };
        visitor.visit_item(item);
    }
    Ok(graph)
}

/// # Notes
///
/// - Extract trait name from the impl's trait_ field or use a fallback. In syn
///   3.0, trait_ is Option<(Path, Token![for])> where the first element is the
///   trait path.
fn item_info(item: &Item) -> (String, ItemType) {
    match item {
        Item::Struct(it) => (it.ident.to_string(), ItemType::Struct),
        Item::Enum(it) => (it.ident.to_string(), ItemType::Enum),
        Item::Union(it) => (it.ident.to_string(), ItemType::Union),
        Item::Trait(it) => (it.ident.to_string(), ItemType::Trait),
        Item::Type(it) => (it.ident.to_string(), ItemType::TypeAlias),
        Item::Const(it) => (it.ident.to_string(), ItemType::Const),
        Item::Static(it) => (it.ident.to_string(), ItemType::Static),
        Item::Fn(it) => (it.sig.ident.to_string(), ItemType::Function),
        Item::Impl(it) => {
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
                    ItemType::ImplTrait
                )
            }
        }
        Item::Macro(mac) => {
            if let Some(ident) = &mac.ident {
                (ident.to_string(), ItemType::Function)
            } else {
                ("unknown".to_string(), ItemType::Function)
            }
        }
        _ => ("unknown".to_string(), ItemType::Function)
    }
}

pub fn type_base_ident(ty: &Type) -> Option<String> {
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

pub fn trait_name(
    bounds: &syn::punctuated::Punctuated<syn::TypeParamBound, syn::token::Plus>
) -> String {
    for bound in bounds {
        if let syn::TypeParamBound::Trait(trait_bound) = bound {
            if let Some(seg) = trait_bound.path.segments.last() {
                return seg.ident.to_string();
            }
        }
    }
    "Trait".to_string()
}

struct GraphVisitor<'a> {
    graph:   &'a mut DepGraph,
    from_id: ItemId
}

impl<'ast> Visit<'ast> for GraphVisitor<'_> {
    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let syn::Expr::Path(path) = &*call.func {
            if let Some(seg) = path.path.segments.last() {
                let name = seg.ident.to_string();
                if let Some(to_id) = self.graph.get_id(&name) {
                    self.graph.add_edge(self.from_id, to_id, DepKind::Call);
                }
            }
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let name = call.method.to_string();
        if let Some(to_id) = self.graph.get_id(&name) {
            self.graph.add_edge(self.from_id, to_id, DepKind::Call);
        }
        visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_macro(&mut self, mac: &'ast syn::ExprMacro) {
        let name = mac.mac.path.segments.last().map(|s| s.ident.to_string());
        if let Some(name) = name {
            if let Some(to_id) = self.graph.get_id(&name) {
                self.graph.add_edge(self.from_id, to_id, DepKind::Call);
            }
        }
        visit::visit_expr_macro(self, mac);
    }

    fn visit_expr_path(&mut self, path: &'ast syn::ExprPath) {
        if let Some(seg) = path.path.segments.last() {
            let name = seg.ident.to_string();
            if let Some(to_id) = self.graph.get_id(&name) {
                self.graph.add_edge(self.from_id, to_id, DepKind::TypeUse);
            }
        }
        visit::visit_expr_path(self, path);
    }

    fn visit_type(&mut self, ty: &'ast Type) {
        if let Type::Path(p) = ty {
            if let Some(seg) = p.path.segments.last() {
                let name = seg.ident.to_string();
                if let Some(to_id) = self.graph.get_id(&name) {
                    self.graph.add_edge(self.from_id, to_id, DepKind::TypeUse);
                }
            }
        }
        visit::visit_type(self, ty);
    }

    /// # Notes
    ///
    /// - Track field access via the parent type
    fn visit_field(&mut self, field: &'ast syn::Field) {
        visit::visit_field(self, field);
    }

    fn visit_impl_item(&mut self, item: &'ast syn::ImplItem) {
        visit::visit_impl_item(self, item);
    }
}

#[cfg(test)]
mod tests {
    use syn::parse_quote;

    use super::*;

    #[test]
    fn test_build_graph() {
        let items: Vec<Item> = vec![
            parse_quote! { struct Foo; },
            parse_quote! { fn bar() { Foo; } },
        ];
        let graph = build_graph(&items).unwrap();
        assert_eq!(graph.nodes.len(), 2);
        assert_eq!(graph.edges.len(), 1);
        assert_eq!(graph.edges[0].kind, DepKind::TypeUse);
    }

    #[test]
    fn test_scc_simple() {
        let mut graph = DepGraph::new();
        let a = ItemId(0);
        let b = ItemId(1);
        graph.add_node(a, "a".into(), ItemType::Function, (0, 1));
        graph.add_node(b, "b".into(), ItemType::Function, (2, 3));
        graph.add_edge(a, b, DepKind::Call);
        graph.add_edge(b, a, DepKind::Call);
        let sccs = graph.scc();
        assert_eq!(sccs.len(), 1);
        assert_eq!(sccs[0].len(), 2);
    }

    #[test]
    fn test_scc_no_cycle() {
        let mut graph = DepGraph::new();
        let a = ItemId(0);
        let b = ItemId(1);
        graph.add_node(a, "a".into(), ItemType::Function, (0, 1));
        graph.add_node(b, "b".into(), ItemType::Function, (2, 3));
        graph.add_edge(a, b, DepKind::Call);
        let sccs = graph.scc();
        assert_eq!(sccs.len(), 2);
    }
}
