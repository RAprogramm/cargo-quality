// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Hybrid clustering strategy for grouping items into modules.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::{
    constants,
    splitter::{
        classify::ItemClass,
        graph::{DepGraph, DepKind, ItemId, ItemType},
        render::unique_stem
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
    let mut reserved = BTreeSet::new();
    for (idx, (class, (name, item_type, span, line_count))) in
        items.iter().zip(item_infos.iter()).enumerate()
    {
        if let ItemClass::Move(info) = class {
            let mut group = Group::new(unique_stem(&info.group, &mut reserved));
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

/// Call graph clustering strategy using strongly connected components.
///
/// Groups items by SCCs in the call graph, then merges small SCCs
/// by affinity to keep module count reasonable.
fn cluster_call_graph(
    items: &[ItemClass],
    item_infos: &[(String, ItemType, (usize, usize), usize)],
    graph: &DepGraph,
    config: &ClusterConfig
) -> Vec<Group> {
    let mut groups: HashMap<String, Group> = HashMap::new();
    let mut reserved = BTreeSet::new();

    // Build item lookup with original group names
    let mut item_map: HashMap<
        ItemId,
        (
            ItemId,
            String,
            String,
            ItemType,
            (usize, usize),
            usize,
            ItemClass
        )
    > = HashMap::new();
    for (idx, (class, info)) in items.iter().zip(item_infos.iter()).enumerate() {
        if let ItemClass::Move(move_info) = class {
            let id = crate::splitter::graph::ItemId(idx);
            item_map.insert(
                id,
                (
                    id,
                    info.0.clone(),
                    move_info.group.clone(),
                    info.1,
                    info.2,
                    info.3,
                    class.clone()
                )
            );
        }
    }

    // Get SCCs from the graph
    let sccs = graph.scc();

    // Filter SCCs to only include items we're clustering
    let mut scc_groups: Vec<Vec<ItemId>> = Vec::new();
    for scc in sccs {
        let filtered: Vec<ItemId> = scc
            .into_iter()
            .filter(|id| item_map.contains_key(id))
            .collect();
        if !filtered.is_empty() {
            scc_groups.push(filtered);
        }
    }

    // Process each SCC as a potential module
    for (scc_idx, scc) in scc_groups.into_iter().enumerate() {
        // Determine a meaningful name for this SCC:
        // prefer the group name of a struct/enum/trait in the SCC,
        // otherwise use the first item's group name
        let mut scc_name = format!("callgraph_{}", scc_idx);
        for id in &scc {
            if let Some((_, _, orig_group, item_type, _, _, _)) = item_map.get(id) {
                if matches!(
                    item_type,
                    ItemType::Struct | ItemType::Enum | ItemType::Union | ItemType::Trait
                ) {
                    scc_name = orig_group.clone();
                    break;
                }
            }
        }
        // If no type found, use first item's original group
        if scc_name == format!("callgraph_{}", scc_idx) {
            if let Some(first_id) = scc.first() {
                if let Some((_, _, orig_group, _, _, _, _)) = item_map.get(first_id) {
                    scc_name = orig_group.clone();
                }
            }
        }

        let mut group = Group::new(scc_name);
        for id in scc {
            if let Some((item_id, name, _, item_type, span, line_count, class)) =
                item_map.remove(&id)
            {
                group.add(GroupItem {
                    id: item_id,
                    name,
                    item_type,
                    item_class: class,
                    span,
                    line_count
                });
            }
        }
        // If group exceeds max_lines, split it
        if group.estimated_lines > config.max_lines {
            let split = split_by_lines(group, config.max_lines);
            for g in split {
                let stem = unique_stem(&g.name, &mut reserved);
                let mut new_group = Group::new(stem);
                new_group.items = g.items;
                new_group.estimated_lines = g.estimated_lines;
                groups.insert(new_group.name.clone(), new_group);
            }
        } else {
            let stem = unique_stem(&group.name, &mut reserved);
            let mut new_group = Group::new(stem);
            new_group.items = group.items;
            new_group.estimated_lines = group.estimated_lines;
            groups.insert(new_group.name.clone(), new_group);
        }
    }

    // Remaining items (not in any SCC or singleton SCCs) - assign by affinity
    let mut remaining: Vec<(
        ItemId,
        String,
        String,
        ItemType,
        (usize, usize),
        usize,
        ItemClass
    )> = item_map.into_values().collect();
    remaining.sort_by_key(|(id, _, _, _, _, _, _)| *id);

    for (id, name, orig_group, item_type, span, line_count, class) in remaining {
        assign_by_call_affinity(
            id.0,
            &orig_group,
            name.clone(),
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
        graph::{DepGraph, DepKind, ItemId, ItemType}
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

    /// Build a `GroupItem` with the given identity and line count.
    fn group_item(id: usize, name: &str, item_type: ItemType, line_count: usize) -> GroupItem {
        GroupItem {
            id: ItemId(id),
            name: name.to_string(),
            item_type,
            item_class: make_class(name),
            span: (0, 10),
            line_count
        }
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
        assert_eq!(groups[0].name, "foo");
        assert_eq!(groups[1].name, "bar");
    }

    #[test]
    fn test_cluster_one_per_file_uses_unique_stems_for_duplicate_names() {
        let items = vec![make_class("foo"), make_class("foo")];
        let infos = vec![
            ("foo".into(), ItemType::Struct, (0, 10), 5),
            ("impl_foo".into(), ItemType::ImplInherent, (10, 20), 5),
        ];
        let graph = DepGraph::new();
        let config = ClusterConfig {
            strategy: Strategy::OnePerFile,
            ..Default::default()
        };
        let groups = cluster_items(&items, &infos, &graph, &config);
        assert_eq!(groups.len(), 2);
        assert_ne!(groups[0].name, groups[1].name);
        assert!(groups[1].name.starts_with("foo"));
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

    #[test]
    fn test_group_add_variants_accumulate_items() {
        let mut group = Group::new("types".to_string());
        assert!(group.items.is_empty());
        assert_eq!(group.estimated_lines, 0);
        let item = group_item(0, "Foo", ItemType::Struct, 3);
        group.add_type(item.clone());
        group.add_impl(item.clone());
        group.add_trait_impl(item);
        assert_eq!(group.items.len(), 3);
        assert_eq!(group.estimated_lines, 9);
    }

    #[test]
    fn test_cluster_one_per_file_ignores_kept_items() {
        let items = vec![make_class("foo"), ItemClass::Keep];
        let infos = vec![
            ("Foo".to_string(), ItemType::Struct, (0, 10), 5),
            ("unused".to_string(), ItemType::Function, (10, 20), 5),
        ];
        let graph = DepGraph::new();
        let config = ClusterConfig {
            strategy: Strategy::OnePerFile,
            ..Default::default()
        };
        let groups = cluster_items(&items, &infos, &graph, &config);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].items.len(), 1);
    }

    #[test]
    fn test_cluster_call_graph_strategy_matches_type_centric() {
        let items = vec![make_class("foo")];
        let infos = vec![("Foo".to_string(), ItemType::Struct, (0, 10), 5)];
        let mut graph = DepGraph::new();
        graph.add_node(ItemId(0), "Foo".to_string(), ItemType::Struct, (0, 10));
        let config = ClusterConfig {
            strategy: Strategy::CallGraph,
            ..Default::default()
        };
        let groups = cluster_items(&items, &infos, &graph, &config);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "foo");
        assert_eq!(groups[0].items.len(), 1);
        let empty = cluster_items(&[], &[], &graph, &config);
        assert!(empty.is_empty());
    }

    #[test]
    fn test_cluster_type_centric_groups_unmatched_impls_separately() {
        let items = vec![make_class("foo"), ItemClass::Keep];
        let infos = vec![
            ("impl_Foo".to_string(), ItemType::ImplInherent, (0, 10), 5),
            ("unused".to_string(), ItemType::Function, (10, 20), 5),
        ];
        let graph = DepGraph::new();
        let config = ClusterConfig {
            strategy: Strategy::TypeCentric,
            ..Default::default()
        };
        let groups = cluster_items(&items, &infos, &graph, &config);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "impls");
        assert_eq!(groups[0].items.len(), 1);
    }

    #[test]
    fn test_cluster_type_centric_assigns_free_functions_by_call_affinity() {
        let mut graph = DepGraph::new();
        graph.add_node(ItemId(0), "Foo".to_string(), ItemType::Struct, (0, 10));
        for idx in 1..5 {
            graph.add_node(
                ItemId(idx),
                format!("helper{idx}"),
                ItemType::Function,
                (10, 20)
            );
        }
        graph.add_node(ItemId(5), "Bar".to_string(), ItemType::Struct, (20, 30));
        graph.add_edge(ItemId(1), ItemId(0), DepKind::Call);
        graph.add_edge(ItemId(2), ItemId(0), DepKind::TypeUse);
        graph.add_edge(ItemId(3), ItemId(0), DepKind::FieldAccess);
        graph.add_edge(ItemId(4), ItemId(0), DepKind::TraitImpl);
        graph.add_edge(ItemId(1), ItemId(0), DepKind::TypeUse);
        graph.add_edge(ItemId(1), ItemId(99), DepKind::Call);
        let mut items = vec![make_class("foo")];
        let mut infos = vec![("Foo".to_string(), ItemType::Struct, (0, 10), 5)];
        for idx in 1..5 {
            items.push(make_class("helpers"));
            infos.push((format!("helper{idx}"), ItemType::Function, (10, 20), 5));
        }
        items.push(make_class("bar"));
        infos.push(("Bar".to_string(), ItemType::Struct, (20, 30), 5));
        let config = ClusterConfig {
            strategy: Strategy::TypeCentric,
            ..Default::default()
        };
        let groups = cluster_items(&items, &infos, &graph, &config);
        assert_eq!(groups.len(), 2);
        let foo_group = groups
            .iter()
            .find(|group| group.name == "foo")
            .expect("foo group is missing");
        assert_eq!(foo_group.items.len(), 5);
        let bar_group = groups
            .iter()
            .find(|group| group.name == "bar")
            .expect("bar group is missing");
        assert_eq!(bar_group.items.len(), 1);
    }

    #[test]
    fn test_cluster_type_centric_places_unrelated_functions_in_functions_group() {
        let items = vec![make_class("foo"), make_class("helpers")];
        let infos = vec![
            ("Foo".to_string(), ItemType::Struct, (0, 10), 5),
            ("helper".to_string(), ItemType::Function, (10, 20), 5),
        ];
        let graph = DepGraph::new();
        let config = ClusterConfig {
            strategy: Strategy::TypeCentric,
            ..Default::default()
        };
        let groups = cluster_items(&items, &infos, &graph, &config);
        assert_eq!(groups.len(), 2);
        let names: Vec<&str> = groups.iter().map(|group| group.name.as_str()).collect();
        assert!(names.contains(&"foo"));
        assert!(names.contains(&"functions"));
    }

    #[test]
    fn test_cluster_hybrid_keeps_groups_within_line_budget() {
        let items = vec![make_class("foo")];
        let infos = vec![("Foo".to_string(), ItemType::Struct, (0, 10), 5)];
        let graph = DepGraph::new();
        let config = ClusterConfig {
            strategy:       Strategy::Hybrid,
            max_lines:      100,
            max_impl_lines: 100
        };
        let groups = cluster_items(&items, &infos, &graph, &config);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "foo");
        assert_eq!(groups[0].estimated_lines, 5);
    }

    #[test]
    fn test_cluster_hybrid_splits_oversized_group_by_call_graph() {
        let mut graph = DepGraph::new();
        graph.add_node(ItemId(0), "Foo".to_string(), ItemType::Struct, (0, 10));
        graph.add_node(
            ItemId(1),
            "helper".to_string(),
            ItemType::Function,
            (10, 20)
        );
        graph.add_edge(ItemId(1), ItemId(0), DepKind::Call);
        graph.add_edge(ItemId(0), ItemId(1), DepKind::TypeUse);
        let items = vec![make_class("foo"), make_class("helpers")];
        let infos = vec![
            ("Foo".to_string(), ItemType::Struct, (0, 10), 10),
            ("helper".to_string(), ItemType::Function, (10, 20), 10),
        ];
        let config = ClusterConfig {
            strategy:       Strategy::Hybrid,
            max_lines:      5,
            max_impl_lines: 100
        };
        let groups = cluster_items(&items, &infos, &graph, &config);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].name, "foo_0_0");
        assert_eq!(groups[1].name, "foo_0_1");
        assert_eq!(groups[0].items.len(), 1);
        assert_eq!(groups[1].items.len(), 1);
    }

    #[test]
    fn test_split_by_lines_handles_empty_group() {
        let empty = Group::new("empty".to_string());
        assert!(split_by_lines(empty, 10).is_empty());
    }
}
