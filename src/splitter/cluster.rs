// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Hybrid clustering strategy for grouping items into modules.

use std::collections::{HashMap, HashSet};

use crate::{
    constants,
    splitter::{
        classify::ItemClass,
        graph::{DepGraph, DepKind, ItemId, ItemType}
    }
};

/// A group of items that will become a module file.
#[derive(Debug, Default, Clone)]
pub struct Group {
    pub name:            String,
    pub items:           Vec<GroupItem>,
    pub estimated_lines: usize
}

#[derive(Debug, Clone)]
pub struct GroupItem {
    pub id:         ItemId,
    pub name:       String,
    pub item_type:  ItemType,
    pub item_class: ItemClass,
    pub span:       (usize, usize),
    pub line_count: usize
}

impl Group {
    pub fn new(name: String) -> Self {
        Self {
            name,
            items: Vec::new(),
            estimated_lines: 0
        }
    }

    pub fn add(&mut self, item: GroupItem) {
        self.estimated_lines += item.line_count;
        self.items.push(item);
    }

    pub fn add_type(&mut self, item: GroupItem) {
        self.add(item);
    }

    pub fn add_impl(&mut self, item: GroupItem) {
        self.add(item);
    }

    pub fn add_trait_impl(&mut self, item: GroupItem) {
        self.add(item);
    }
}

/// Clustering strategy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategy {
    /// One item per file (cargo-split-modules style).
    OnePerFile,
    /// Type-centric: struct/enum + their impls together.
    TypeCentric,
    /// Call graph clustering (splitrs style).
    CallGraph,
    /// Hybrid: type-centric base + call graph for large impls.
    Hybrid
}

/// Configuration for clustering.
#[derive(Debug, Clone)]
pub struct ClusterConfig {
    pub strategy:       Strategy,
    pub max_lines:      usize,
    pub max_impl_lines: usize
}

impl ClusterConfig {
    /// Create a ClusterConfig from a SplitConfig.
    pub fn from_split_config(config: &crate::splitter::config::SplitConfig) -> Self {
        Self {
            strategy:       config.strategy(),
            max_lines:      config.max_lines,
            max_impl_lines: config.max_impl_lines
        }
    }
}

impl Default for ClusterConfig {
    fn default() -> Self {
        Self {
            strategy:       Strategy::Hybrid,
            max_lines:      constants::DEFAULT_MAX_LINES,
            max_impl_lines: constants::DEFAULT_MAX_IMPL_LINES
        }
    }
}

/// Perform hybrid clustering of items into module groups.
pub fn cluster_items(
    items: &[crate::splitter::classify::ItemClass],
    item_infos: &[(String, ItemType, (usize, usize), usize)], // (name, type, span, line_count)
    graph: &DepGraph,
    config: &ClusterConfig
) -> Vec<Group> {
    match config.strategy {
        Strategy::OnePerFile => cluster_one_per_file(items, item_infos),
        Strategy::TypeCentric => cluster_type_centric(items, item_infos, graph),
        Strategy::CallGraph => cluster_call_graph(items, item_infos, graph, config),
        Strategy::Hybrid => cluster_hybrid(items, item_infos, graph, config)
    }
}

/// One item per file strategy.
fn cluster_one_per_file(
    items: &[ItemClass],
    item_infos: &[(String, ItemType, (usize, usize), usize)]
) -> Vec<Group> {
    let mut groups = Vec::new();
    for (idx, (class, (name, item_type, span, line_count))) in
        items.iter().zip(item_infos.iter()).enumerate()
    {
        if let ItemClass::Move(info) = class {
            let mut group = Group::new(info.group.clone());
            group.add(GroupItem {
                id:         crate::splitter::graph::ItemId(idx),
                name:       name.clone(),
                item_type:  *item_type,
                item_class: class.clone(),
                span:       *span,
                line_count: *line_count
            });
            groups.push(group);
        }
    }
    groups
}

/// Call graph clustering strategy.
///
/// # Notes
///
/// - For now, fall back to type-centric clustering A full implementation would
///   use the call graph to group related functions
fn cluster_call_graph(
    items: &[ItemClass],
    item_infos: &[(String, ItemType, (usize, usize), usize)],
    graph: &DepGraph,
    _config: &ClusterConfig
) -> Vec<Group> {
    cluster_type_centric(items, item_infos, graph)
}

/// Type-centric clustering: group struct/enum with their impls.
///
/// # Notes
///
/// - Attach impls to their type
/// - No matching type, create impls group
/// - Free functions/constants: assign by call graph affinity
fn cluster_type_centric(
    items: &[ItemClass],
    item_infos: &[(String, ItemType, (usize, usize), usize)],
    graph: &DepGraph
) -> Vec<Group> {
    let mut groups: HashMap<String, Group> = HashMap::new();
    let mut impl_items = Vec::new();
    let mut free_items = Vec::new();
    for (idx, (class, (name, item_type, span, line_count))) in
        items.iter().zip(item_infos.iter()).enumerate()
    {
        if let ItemClass::Move(info) = class {
            match item_type {
                ItemType::Struct | ItemType::Enum | ItemType::Union | ItemType::Trait => {
                    let group = groups
                        .entry(info.group.clone())
                        .or_insert_with(|| Group::new(info.group.clone()));
                    group.add(GroupItem {
                        id:         crate::splitter::graph::ItemId(idx),
                        name:       name.clone(),
                        item_type:  *item_type,
                        item_class: class.clone(),
                        span:       *span,
                        line_count: *line_count
                    });
                }
                ItemType::ImplInherent | ItemType::ImplTrait => {
                    impl_items.push((
                        idx,
                        info.group.clone(),
                        name.clone(),
                        *item_type,
                        *span,
                        *line_count,
                        class.clone()
                    ));
                }
                _ => {
                    free_items.push((
                        idx,
                        info.group.clone(),
                        name.clone(),
                        *item_type,
                        *span,
                        *line_count,
                        class.clone()
                    ));
                }
            }
        }
    }
    for (idx, group_name, name, item_type, span, line_count, class) in impl_items {
        let target = groups.get_mut(&group_name);
        if let Some(g) = target {
            g.add(GroupItem {
                id: crate::splitter::graph::ItemId(idx),
                name,
                item_type,
                item_class: class,
                span,
                line_count
            });
        } else {
            let group = groups
                .entry("impls".to_string())
                .or_insert_with(|| Group::new("impls".to_string()));
            group.add(GroupItem {
                id: crate::splitter::graph::ItemId(idx),
                name,
                item_type,
                item_class: class,
                span,
                line_count
            });
        }
    }
    for (idx, group_name, name, item_type, span, line_count, class) in free_items {
        assign_by_call_affinity(
            idx,
            &group_name,
            name,
            item_type,
            span,
            line_count,
            class,
            &mut groups,
            graph
        );
    }
    groups.into_values().collect()
}

/// Hybrid clustering: type-centric base + call graph splitting for oversized
/// groups.
///
/// # Notes
///
/// - Start with type-centric clustering
/// - Split oversized groups using call graph clustering
fn cluster_hybrid(
    items: &[ItemClass],
    item_infos: &[(String, ItemType, (usize, usize), usize)],
    graph: &DepGraph,
    config: &ClusterConfig
) -> Vec<Group> {
    let groups = cluster_type_centric(items, item_infos, graph);
    let mut result = Vec::new();
    for mut group in groups {
        if group.estimated_lines > config.max_lines {
            let split = split_by_call_graph(&mut group, graph, config);
            result.extend(split);
        } else {
            result.push(group);
        }
    }
    result
}

/// Assign free functions/constants to groups by call graph affinity.
///
/// # Notes
///
/// - Find the group with strongest connection
/// - Find which group contains this target
fn assign_by_call_affinity(
    idx: usize,
    _group_name: &str,
    name: String,
    item_type: ItemType,
    span: (usize, usize),
    line_count: usize,
    class: ItemClass,
    groups: &mut HashMap<String, Group>,
    graph: &DepGraph
) {
    let id = crate::splitter::graph::ItemId(idx);
    let mut best_group = None;
    let mut best_score = 0;
    for edge in graph.outgoing(id) {
        if graph.nodes.contains_key(&edge.to) {
            for (gname, g) in groups.iter() {
                if g.items.iter().any(|i| i.id == edge.to) {
                    let score = match edge.kind {
                        DepKind::Call => 3,
                        DepKind::TypeUse => 2,
                        DepKind::FieldAccess => 1,
                        DepKind::TraitImpl => 1
                    };
                    if score > best_score {
                        best_score = score;
                        best_group = Some(gname.clone());
                    }
                }
            }
        }
    }
    let target_group = best_group.unwrap_or_else(|| "functions".to_string());
    let group = groups
        .entry(target_group.clone())
        .or_insert_with(|| Group::new(target_group));
    group.add(GroupItem {
        id,
        name,
        item_type,
        item_class: class,
        span,
        line_count
    });
}

/// Split an oversized group using call graph clustering.
///
/// # Notes
///
/// - Build subgraph for this group's items
/// - Simple clustering: group by connected components in call graph
/// - Follow outgoing edges
/// - Convert clusters to groups
/// - If still too large, split by line count
fn split_by_call_graph(group: &mut Group, graph: &DepGraph, config: &ClusterConfig) -> Vec<Group> {
    let item_ids: HashSet<ItemId> = group.items.iter().map(|i| i.id).collect();
    let mut subgraph_edges = Vec::new();
    for edge in &graph.edges {
        if item_ids.contains(&edge.from) && item_ids.contains(&edge.to) {
            subgraph_edges.push(edge.clone());
        }
    }
    let mut clusters: Vec<Vec<GroupItem>> = Vec::new();
    let mut assigned = HashSet::new();
    for item in &group.items {
        if assigned.contains(&item.id) {
            continue;
        }
        let mut cluster = Vec::new();
        let mut stack = vec![item.id];
        assigned.insert(item.id);
        while let Some(current) = stack.pop() {
            if let Some(group_item) = group.items.iter().find(|i| i.id == current) {
                cluster.push(group_item.clone());
            }
            for edge in &subgraph_edges {
                if edge.from == current && !assigned.contains(&edge.to) {
                    assigned.insert(edge.to);
                    stack.push(edge.to);
                }
            }
        }
        clusters.push(cluster);
    }
    let mut result = Vec::new();
    for (i, cluster) in clusters.into_iter().enumerate() {
        let mut new_group = Group::new(format!("{}_{}", group.name, i));
        for item in cluster {
            new_group.add(item);
        }
        if new_group.estimated_lines > config.max_lines {
            result.extend(split_by_lines(new_group, config.max_lines));
        } else {
            result.push(new_group);
        }
    }
    result
}

/// Fallback: split by line count.
fn split_by_lines(mut group: Group, max_lines: usize) -> Vec<Group> {
    let mut result = Vec::new();
    let mut current = Group::new(format!("{}_{}", group.name, 0));
    let mut current_lines = 0;
    let mut part = 0;
    for item in group.items.drain(..) {
        if current_lines + item.line_count > max_lines && !current.items.is_empty() {
            result.push(current);
            part += 1;
            current = Group::new(format!("{}_{}", group.name, part));
            current_lines = 0;
        }
        current_lines += item.line_count;
        current.add(item);
    }
    if !current.items.is_empty() {
        result.push(current);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::splitter::{
        classify::{ItemClass, MoveInfo, ReExport},
        graph::{DepGraph, ItemType}
    };

    fn make_class(name: &str) -> ItemClass {
        ItemClass::Move(MoveInfo {
            group:          name.to_string(),
            reexport:       Some(ReExport {
                vis:       "pub".into(),
                name:      name.into(),
                cfg_attrs: vec![]
            }),
            vis_edits_abs:  vec![],
            path_edits_abs: vec![]
        })
    }

    #[test]
    fn test_cluster_one_per_file() {
        let items = vec![make_class("foo"), make_class("bar")];
        let infos = vec![
            ("foo".into(), ItemType::Function, (0, 10), 5),
            ("bar".into(), ItemType::Function, (10, 20), 5),
        ];
        let graph = DepGraph::new();
        let config = ClusterConfig {
            strategy: Strategy::OnePerFile,
            ..Default::default()
        };
        let groups = cluster_items(&items, &infos, &graph, &config);
        assert_eq!(groups.len(), 2);
    }

    #[test]
    fn test_cluster_type_centric() {
        let items = vec![
            make_class("foo"), // struct
            make_class("foo"), // impl
        ];
        let infos = vec![
            ("Foo".into(), ItemType::Struct, (0, 10), 5),
            ("impl_Foo".into(), ItemType::ImplInherent, (10, 30), 10),
        ];
        let graph = DepGraph::new();
        let config = ClusterConfig {
            strategy: Strategy::TypeCentric,
            ..Default::default()
        };
        let groups = cluster_items(&items, &infos, &graph, &config);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].items.len(), 2);
    }
}
