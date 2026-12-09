// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Build a [`SplitPlan`] from a single source file: parse, classify, slice,
//! group, and render both the child files' item sources and the rewritten
//! parent.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf}
};

use masterror::AppError;
use syn::spanned::Spanned;

use crate::{
    error::{IoError, ParseError},
    splitter::{
        classify::{AbsVisEdit, ItemClass, MoveInfo, ReExport, VisEdit},
        cluster::{ClusterConfig, Group, GroupItem, Strategy, cluster_items},
        config::SplitConfig,
        graph::{DepGraph, ItemId, build_graph, trait_name, type_base_ident},
        render::{
            build_parent, child_path, collapse_blank_lines, leading_comment_start, render_child,
            unique_stem
        }
    }
};

/// How the file owns its submodules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// File is mod.rs, lib.rs, or main.rs - owns a directory.
    DirOwner,
    /// Regular file - creates adjacent directory.
    Adjacent
}

/// A moved item with all its metadata.
#[derive(Debug, Clone)]
pub struct MovedItem {
    pub group:           String,
    pub leading_comment: String,
    pub text:            String,
    pub vis_edits:       Vec<VisEdit>,
    pub reexport:        Option<ReExport>,
    pub order:           usize
}

/// A child module file with its item indices.
#[derive(Debug, Clone)]
pub struct GroupFile {
    pub stem:         String,
    pub item_indices: Vec<usize>
}

/// Complete split plan.
#[derive(Debug, Clone)]
pub struct SplitPlan {
    pub source_path:     PathBuf,
    pub layout:          Layout,
    pub out_dir:         PathBuf,
    pub parent_contents: String,
    pub moved:           Vec<MovedItem>,
    pub files:           Vec<GroupFile>
}

/// Determine how the file owns its submodules.
fn layout_of(path: &Path) -> Layout {
    match path.file_name().and_then(|s| s.to_str()) {
        Some("mod.rs") | Some("lib.rs") | Some("main.rs") => Layout::DirOwner,
        _ => Layout::Adjacent
    }
}

/// Build the split plan for `path` with the already-read `src`.
pub fn build_plan(path: &Path, src: &str, config: &SplitConfig) -> Result<SplitPlan, AppError> {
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
        Layout::DirOwner => parent_dir.clone()
    };

    // Collect all top-level items with their classification
    let mut item_infos = Vec::new();
    let mut item_classes = Vec::new();

    for (order, item) in file.items.iter().enumerate() {
        let span = item.span().byte_range();
        let (start, end) = (span.start, span.end);
        let line_count = src[start..end].lines().count();

        let (name, item_type) = item_info(item);
        item_infos.push((name, item_type, (start, end), line_count));

        let class = crate::splitter::classify::classify(item)?;
        item_classes.push(class);
    }

    // Build dependency graph
    let graph = build_graph(&file.items)?;

    // Cluster items into groups
    let cluster_config = ClusterConfig {
        strategy:       config.strategy(),
        max_lines:      config.max_lines,
        max_impl_lines: config.max_impl_lines
    };
    let groups = cluster_items(&item_classes, &item_infos, &graph, &cluster_config);

    // Convert groups to GroupFile structure with unique stems
    let mut reserved = reserved_names(path, &out_dir, layout, &file);
    let mut files = Vec::new();
    let mut moved = Vec::new();
    let mut delete_ranges = Vec::new();

    // First, collect all raw items with their group assignments
    struct RawItem {
        group:           String,
        leading_comment: String,
        text:            String,
        vis_edits:       Vec<VisEdit>,
        reexport:        Option<ReExport>,
        order:           usize,
        delete:          (usize, usize)
    }

    let mut raws: Vec<RawItem> = Vec::new();
    let mut consumed_end = 0usize;

    // We need to map items back to their classification
    // For simplicity, we'll re-iterate and match by order
    let mut group_for_order: HashMap<usize, String> = HashMap::new();
    for group in &groups {
        for item in &group.items {
            group_for_order.insert(item.id.0, group.name.clone());
        }
    }

    // Build a map from item name to group for test assignment
    let mut name_to_group: HashMap<String, String> = HashMap::new();
    for group in &groups {
        for item in &group.items {
            name_to_group.insert(item.name.clone(), group.name.clone());
        }
    }

    // Handle test modules: extract tests and assign to appropriate groups
    let mut test_items: Vec<(usize, String, String)> = Vec::new(); // (order, test_name, group_name)
    for (order, item) in file.items.iter().enumerate() {
        if crate::splitter::classify::is_test_module(item) {
            let tests = crate::splitter::classify::extract_tests_from_module(item);
            for (test_name, tested_hint) in tests {
                // Try to find the group for the tested item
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
        if let ItemClass::Move(info) = class {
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
                delete: (lead_start, end_ext)
            });
            delete_ranges.push((lead_start, end_ext));
        }
    }

    // Add extracted test functions as RawItems
    for (mod_order, test_name, group_name) in &test_items {
        // Find the test module item
        if let Some(test_mod_item) = file.items.get(*mod_order) {
            let tests = crate::splitter::classify::extract_test_functions(test_mod_item, src);
            for (t_name, t_src, _tested_hint) in tests {
                if t_name == *test_name {
                    // Only add the specific test we're looking for
                    let leading_comment = String::new();
                    let vis_edits: Vec<VisEdit> = Vec::new();

                    raws.push(RawItem {
                        group: group_name.clone(),
                        leading_comment,
                        text: t_src,
                        vis_edits,
                        reexport: None,
                        order: *mod_order,
                        delete: (0, 0) // Don't delete from parent - the whole mod is deleted
                    });
                }
            }
        }
    }

    // Assign final, de-duplicated stems per raw group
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

    // Materialise moved items with final stems
    for r in &raws {
        let group = stem_map[&r.group].clone();
        moved.push(MovedItem {
            group,
            leading_comment: r.leading_comment.clone(),
            text: r.text.clone(),
            vis_edits: r.vis_edits.clone(),
            reexport: r.reexport.clone(),
            order: r.order
        });
    }

    // Group moved item indices by final stem
    let mut files_map: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (idx, m) in moved.iter().enumerate() {
        files_map.entry(m.group.clone()).or_default().push(idx);
    }
    for (stem, mut item_indices) in files_map {
        item_indices.sort_by_key(|&i| moved[i].order);
        files.push(GroupFile {
            stem,
            item_indices
        });
    }

    // Rewrite the parent
    let parent_contents = build_parent(src, &mut delete_ranges, &files, &moved);

    Ok(SplitPlan {
        source_path: path.to_path_buf(),
        layout,
        out_dir,
        parent_contents,
        moved,
        files
    })
}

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
                // In syn 3.0, trait_ is Option<(Path, Token![for])>
                // where the first element is the trait path.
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
        _ => ("unknown".to_string(), ItemType::Function)
    }
}

/// Names already taken in the target directory / parent module.
fn reserved_names(
    path: &Path,
    out_dir: &Path,
    layout: Layout,
    file: &syn::File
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
    if let Ok(rd) = std::fs::read_dir(out_dir) {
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
fn extend_trailing_comment(src: &str, end: usize) -> usize {
    let mut e = end;
    while e < src.len() {
        match src.as_bytes()[e] {
            b' ' | b'\t' => e += 1,
            b'/' if e + 1 < src.len() && src.as_bytes()[e + 1] == b'/' => {
                // Skip to end of line
                while e < src.len() && src.as_bytes()[e] != b'\n' {
                    e += 1;
                }
            }
            b'\n' => {
                e += 1;
                break;
            }
            _ => break
        }
    }
    e
}

use std::collections::HashMap;

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tempfile::NamedTempFile;

    use super::*;
    use crate::splitter::config::SplitConfig;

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
    }

    #[test]
    fn test_extend_trailing_comment() {
        let src = "struct Foo;\n// comment\n";
        let end = src.find(";").unwrap() + 1;
        let extended = extend_trailing_comment(src, end);
        assert!(extended > end);
    }
}
