// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Build a [`SplitPlan`] from a single source file: parse, classify, slice,
//! group, and render both the child files' item sources and the rewritten
//! parent.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs::read_dir,
    path::{Path, PathBuf}
};

use masterror::AppError;
use regex::Regex;
use syn::{Item, spanned::Spanned};
use tracing::{Level, info, instrument, span};

use crate::{
    constants,
    error::ParseError,
    splitter::{
        classify::{ItemClass, ReExport, VisEdit, classify, is_test_module, to_snake},
        cluster::{ClusterConfig, cluster_items},
        config::SplitConfig,
        graph::{ItemId, build_graph, type_base_ident},
        render::{build_parent, leading_comment_start, unique_stem}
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
    pub source_path:      PathBuf,
    pub layout:           Layout,
    pub out_dir:          PathBuf,
    /// Exact source text used to build the plan.
    pub original_source:  String,
    pub parent_contents:  String,
    pub moved:            Vec<MovedItem>,
    pub files:            Vec<GroupFile>,
    /// Names of macro_rules! definitions that are used by moved items
    /// and need `#[macro_export]` added.
    pub macros_to_export: Vec<String>
}

/// Determine how the file owns its submodules.
fn layout_of(path: &Path) -> Layout {
    match path.file_name().and_then(|s| s.to_str()) {
        Some("mod.rs") | Some("lib.rs") | Some("main.rs") => Layout::DirOwner,
        _ => Layout::Adjacent
    }
}

fn compile_patterns(patterns: &[String]) -> Result<Vec<Regex>, AppError> {
    patterns
        .iter()
        .map(|pattern| {
            Regex::new(pattern).map_err(|error| {
                AppError::validation(format!("invalid split pattern '{pattern}': {error}"))
            })
        })
        .collect()
}

fn preserved_case_group(name: &str, item_type: crate::splitter::graph::ItemType) -> String {
    match item_type {
        crate::splitter::graph::ItemType::ImplInherent => {
            name.strip_prefix("impl_").unwrap_or(name).to_string()
        }
        _ => name.to_string()
    }
}

fn module_template_name(
    template: &str,
    item_name: &str,
    item_type: crate::splitter::graph::ItemType,
    snake_case: bool,
    group: &str
) -> String {
    use crate::splitter::graph::ItemType;
    let type_name = match item_type {
        ItemType::ImplInherent => item_name.strip_prefix("impl_").unwrap_or(item_name),
        ItemType::ImplTrait => item_name
            .rsplit_once("_for_")
            .map_or(item_name, |(_, name)| name),
        _ => item_name
    };
    let type_name = if snake_case {
        to_snake(type_name)
    } else {
        type_name.to_string()
    };
    let kind = match item_type {
        ItemType::Struct | ItemType::Enum | ItemType::Union | ItemType::TypeAlias => "type",
        ItemType::Trait => "trait",
        ItemType::Const => "const",
        ItemType::Static => "static",
        ItemType::Function => "function",
        ItemType::ImplInherent | ItemType::ImplTrait => "impl"
    };
    let rendered = template
        .replace("{group}", group)
        .replace("{type}", &type_name)
        .replace("{kind}", kind);
    let mut sanitized = String::with_capacity(rendered.len());
    for character in rendered.chars() {
        if character.is_alphanumeric() || character == '_' {
            sanitized.push(character);
        } else {
            sanitized.push('_');
        }
    }
    if sanitized
        .chars()
        .next()
        .is_some_and(|character| character.is_ascii_digit())
    {
        sanitized.insert(0, '_');
    }
    if sanitized.is_empty() {
        "module".to_string()
    } else {
        sanitized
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
/// - Assign final, de-duplicated stems per raw group
/// - Materialise moved items with final stems
/// - Group moved item indices by final stem
/// - Rewrite the parent
#[instrument(skip(src, config), fields(path = %path.display(), max_lines = config.max_lines))]
pub fn build_plan(path: &Path, src: &str, config: &SplitConfig) -> Result<SplitPlan, AppError> {
    build_plan_internal(path, src, config, false)
}

/// Build a split plan with optional incremental item filtering.
///
/// `only_oversized_items` keeps items at or below `max_item_lines` in the
/// parent instead of moving them into generated modules.
///
/// # Notes
///
/// - Collect macro definitions and find which are used by moved items.
pub(crate) fn build_plan_internal(
    path: &Path,
    src: &str,
    config: &SplitConfig,
    only_oversized_items: bool
) -> Result<SplitPlan, AppError> {
    let _span = span!(Level::INFO, "build_plan", path = %path.display()).entered();
    info!("Parsing source file");
    let file = syn::parse_file(src).map_err(|e| {
        let parse_err: ParseError = ParseError::from(e);
        AppError::from(parse_err)
    })?;
    let exclude_patterns = compile_patterns(&config.exclude_patterns)?;
    let keep_together_patterns = compile_patterns(&config.keep_together)?;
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
    if !config.snake_case {
        for (class, info) in item_classes.iter_mut().zip(&item_infos) {
            if let ItemClass::Move(move_info) = class {
                move_info.group = preserved_case_group(&info.0, info.1);
            }
        }
    }
    let graph = build_graph(&file.items)?;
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
        if matches!(class, ItemClass::Move(_)) {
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
    let mut test_spans: Vec<(usize, usize)> = Vec::new();
    struct RawItem {
        group:           String,
        leading_comment: String,
        text:            String,
        vis_edits:       Vec<VisEdit>,
        reexport:        Option<ReExport>,
        order:           usize,
        _delete:         (usize, usize)
    }
    let mut raws: Vec<RawItem> = Vec::new();
    let mut consumed_end = 0usize;
    let mut group_for_order: HashMap<usize, String> = HashMap::new();
    for group in &groups {
        for item in &group.items {
            group_for_order.insert(item.id.0, group.name.clone());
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
                let item_name = &item_infos[order].0;
                if exclude_patterns
                    .iter()
                    .any(|pattern| pattern.is_match(item_name) || pattern.is_match(&info.group))
                {
                    continue;
                }
                let mut group_name = group_for_order
                    .get(&order)
                    .cloned()
                    .unwrap_or_else(|| info.group.clone());
                let keep_together = keep_together_patterns
                    .iter()
                    .any(|pattern| pattern.is_match(item_name));
                if keep_together {
                    group_name = "kept_together".to_string();
                } else if config.module_name_template != constants::DEFAULT_MODULE_NAME_TEMPLATE {
                    group_name = module_template_name(
                        &config.module_name_template,
                        item_name,
                        item_infos[order].1,
                        config.snake_case,
                        &group_name
                    );
                } else if !config.snake_case {
                    group_name = item_name.clone();
                }
                let leading_comment = if config.preserve_comments {
                    src[lead_start..start].to_string()
                } else {
                    String::new()
                };
                let text = src[start..end_ext].to_string();
                let is_impl = matches!(
                    item_infos[order].1,
                    crate::splitter::graph::ItemType::ImplInherent
                        | crate::splitter::graph::ItemType::ImplTrait
                );
                if is_impl && text.lines().count() <= config.max_impl_lines {
                    continue;
                }
                if only_oversized_items && text.lines().count() <= config.max_item_lines {
                    continue;
                }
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
                    _delete: (lead_start, end_ext)
                });
                delete_ranges.push((lead_start, end_ext));
            }
            ItemClass::Keep => {
                if is_test_module(item) {
                    test_spans.push((start, end));
                }
            }
        }
    }
    if config.min_items_per_module > 1
        && config.strategy() != crate::splitter::cluster::Strategy::OnePerFile
    {
        let mut item_counts: BTreeMap<String, usize> = BTreeMap::new();
        for raw in &raws {
            *item_counts.entry(raw.group.clone()).or_default() += 1;
        }
        let small_groups: BTreeSet<String> = item_counts
            .iter()
            .filter(|(group, count)| {
                **count < config.min_items_per_module && group.as_str() != "kept_together"
            })
            .map(|(group, _)| group.clone())
            .collect();
        if small_groups.len() > 1 {
            for raw in &mut raws {
                if small_groups.contains(&raw.group) {
                    raw.group = "small_items".to_string();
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
            order: r.order
        });
    }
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
    let parent_contents = build_parent(
        src,
        &mut delete_ranges,
        &files,
        &moved,
        &macros_to_export,
        &test_spans
    );
    Ok(SplitPlan {
        source_path: path.to_path_buf(),
        layout,
        out_dir,
        original_source: src.to_string(),
        parent_contents,
        moved,
        files,
        macros_to_export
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
            _ => break
        }
    }
    e
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{create_dir_all, write},
        io::Write,
        path::PathBuf
    };

    use tempfile::{NamedTempFile, TempDir};

    use super::*;
    use crate::splitter::{config::SplitConfig, graph::ItemType, render::render_child};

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
    fn test_build_plan_keeps_test_module_in_parent() {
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
        assert_eq!(plan.moved.len(), 1);
        assert!(plan.moved[0].text.contains("struct foo"));
        assert!(plan.parent_contents.contains("#[cfg(test)]"));
        assert!(plan.parent_contents.contains("mod checks"));
        assert!(plan.parent_contents.contains("fn test_foo"));
        assert!(plan.parent_contents.contains("fn test_unknown_item"));
    }

    #[test]
    fn test_build_plan_merges_small_modules() {
        let src = "pub struct Foo;\npub struct Bar;\n";
        let config = SplitConfig {
            min_items_per_module: 2,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();
        assert_eq!(plan.files.len(), 1);
        assert_eq!(plan.files[0].item_indices.len(), 2);
    }

    #[test]
    fn test_build_plan_honors_module_name_template() {
        let src = "pub struct Foo;\npub fn helper() {}\n";
        let config = SplitConfig {
            module_name_template: "{type}_{kind}".to_string(),
            min_items_per_module: 1,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();
        let stems: BTreeSet<&str> = plan.files.iter().map(|file| file.stem.as_str()).collect();
        assert_eq!(stems, BTreeSet::from(["foo_type", "helper_function"]));
    }

    #[test]
    fn test_build_plan_applies_template_before_case_preservation() {
        let src = "pub struct HTTPClient;\n";
        let config = SplitConfig {
            module_name_template: "{type}_{kind}".to_string(),
            snake_case: false,
            min_items_per_module: 1,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();
        assert_eq!(plan.files[0].stem, "HTTPClient_type");
    }

    #[test]
    fn test_build_plan_can_preserve_item_name_case() {
        let src = "pub struct HTTPClient;\n";
        let config = SplitConfig {
            snake_case: false,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();
        assert_eq!(plan.files[0].stem, "HTTPClient");
    }

    #[test]
    fn test_build_plan_can_drop_leading_comments() {
        let src = "/// Item docs.\npub struct Foo;\n";
        let config = SplitConfig {
            preserve_comments: false,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();
        assert!(plan.moved[0].leading_comment.is_empty());
        assert!(!plan.parent_contents.contains("Item docs"));
    }

    #[test]
    fn test_build_plan_leaves_inner_doc_header_in_parent() {
        let src = "//! Crate docs.\n//!\n//! More.\npub struct Foo;\n\npub struct Bar;\n";
        let config = SplitConfig {
            max_lines: 1,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/lib.rs"), src, &config).unwrap();
        assert!(plan.parent_contents.starts_with("//! Crate docs."));
        assert!(
            plan.files
                .iter()
                .all(|file| !render_child(&plan, file).contains("//!")),
            "a child module must not inherit the parent's inner doc header"
        );
    }

    #[test]
    fn test_build_plan_honors_max_impl_lines() {
        let src = r#"pub struct Foo;

impl Foo {
    pub fn value(&self) -> i32 {
        42
    }
}
"#;
        let config = SplitConfig {
            max_impl_lines: 5,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();
        assert!(!plan.moved.iter().any(|item| item.text.contains("impl Foo")));
        assert!(plan.parent_contents.contains("impl Foo"));
        let config = SplitConfig {
            max_impl_lines: 1,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();
        assert!(plan.moved.iter().any(|item| item.text.contains("impl Foo")));
    }

    #[test]
    fn test_build_plan_honors_exclude_patterns() {
        let src = "pub struct Foo;\npub struct Bar;\n";
        let config = SplitConfig {
            exclude_patterns: vec!["Foo".to_string()],
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();
        assert_eq!(plan.moved.len(), 1);
        assert!(plan.moved[0].text.contains("struct Bar"));
        assert!(plan.parent_contents.contains("struct Foo"));
    }

    #[test]
    fn test_build_plan_honors_keep_together_patterns() {
        let src = "pub struct Foo;\npub struct Bar;\n";
        let config = SplitConfig {
            keep_together: vec!["Foo".to_string(), "Bar".to_string()],
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();
        assert_eq!(plan.files.len(), 1);
        assert_eq!(plan.files[0].item_indices.len(), 2);
    }

    #[test]
    fn test_build_plan_rejects_invalid_patterns() {
        let config = SplitConfig {
            exclude_patterns: vec!["[".to_string()],
            ..Default::default()
        };
        let error =
            build_plan(Path::new("src/sample.rs"), "pub struct Foo;\n", &config).unwrap_err();
        assert!(error.to_string().contains("invalid split pattern"));
    }

    #[test]
    fn test_build_plan_does_not_duplicate_generated_marker() {
        let src = "pub struct Foo { bar: i32 }\n";
        let first = plan_for(Path::new("src/sample.rs"), src);
        let second = plan_for(Path::new("src/sample.rs"), &first.parent_contents);
        assert_eq!(
            second
                .parent_contents
                .matches("// === cargo-quality: generated submodules ===")
                .count(),
            1
        );
    }

    #[test]
    fn test_build_plan_rewrites_relative_paths_for_child_module() {
        let src = r#"
fn helper() {
    use super::Thing;
    let _ = self::constant;
}
"#;
        let plan = plan_for(Path::new("src/sample.rs"), src);
        let child = render_child(&plan, &plan.files[0]);
        assert!(child.contains("use super::super::Thing;"), "{child}");
        assert!(child.contains("let _ = super::constant;"), "{child}");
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
            &file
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
            &file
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

    /// # Notes
    ///
    /// - Macro should be in macros_to_export
    /// - Parent should have #[macro_export] on the macro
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
            max_impl_lines: 0,
            verify: false,
            format: false,
            ..Default::default()
        };
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(src.as_bytes()).unwrap();
        file.flush().unwrap();
        let plan = build_plan(file.path(), src, &config).unwrap();
        assert!(plan.macros_to_export.contains(&"my_macro".to_string()));
        assert!(plan.parent_contents.contains("#[macro_export]"));
        assert!(plan.parent_contents.contains("macro_rules! my_macro"));
    }

    /// # Notes
    ///
    /// - Both struct and impl should be moved together
    /// - Child file should have proper generics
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
            max_impl_lines: 0,
            verify: false,
            format: false,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();
        let container_moved = plan
            .moved
            .iter()
            .any(|m| m.text.contains("struct Container"));
        let impl_moved = plan
            .moved
            .iter()
            .any(|m| m.text.contains("impl<T> Container<T>"));
        assert!(container_moved);
        assert!(impl_moved);
        for file in &plan.files {
            let child_content = render_child(&plan, file);
            if child_content.contains("struct Container") {
                assert!(child_content.contains("<T>"));
            }
        }
    }

    /// # Notes
    ///
    /// - Trait should be moved, impl should be facade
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
            max_impl_lines: 0,
            verify: false,
            format: false,
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();
        let trait_moved = plan.moved.iter().any(|m| m.text.contains("trait Iterator"));
        let impl_moved = plan
            .moved
            .iter()
            .any(|m| m.text.contains("impl Iterator for MyIter"));
        assert!(trait_moved);
        assert!(impl_moved);
    }

    /// # Notes
    ///
    /// - The mod declaration with #[path] should stay in parent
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
        assert!(plan.parent_contents.contains("#[path = \"custom.rs\"]"));
        assert!(plan.parent_contents.contains("mod custom_module"));
    }

    /// # Notes
    ///
    /// - Unicode identifiers should work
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
            max_impl_lines: 0,
            verify: false,
            format: false,
            snake_case: false, // Keep original names
            ..Default::default()
        };
        let plan = build_plan(Path::new("src/sample.rs"), src, &config).unwrap();
        let struct_moved = plan.moved.iter().any(|m| m.text.contains("struct Данные"));
        let impl_moved = plan.moved.iter().any(|m| m.text.contains("impl Данные"));
        assert!(struct_moved);
        assert!(impl_moved);
    }

    /// # Notes
    ///
    /// - Raw identifiers should be kept (not moved) as they start with r#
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
        let struct_kept = plan.moved.iter().any(|m| m.text.contains("struct r#type"));
        let struct_in_parent = plan.parent_contents.contains("struct r#type");
        assert!(!struct_kept);
        assert!(struct_in_parent);
    }

    /// # Notes
    ///
    /// - Const and static should be moved
    /// - Function using them should also be moved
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
        let const_moved = plan.moved.iter().any(|m| m.text.contains("const MAX_SIZE"));
        let static_moved = plan
            .moved
            .iter()
            .any(|m| m.text.contains("static mut GLOBAL_COUNTER"));
        assert!(const_moved);
        assert!(static_moved);
        let fn_moved = plan.moved.iter().any(|m| m.text.contains("fn helper"));
        assert!(fn_moved);
    }

    /// # Notes
    ///
    /// - Type aliases should be moved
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
        let type1_moved = plan.moved.iter().any(|m| m.text.contains("type Result"));
        let type2_moved = plan.moved.iter().any(|m| m.text.contains("type Callback"));
        assert!(type1_moved);
        assert!(type2_moved);
    }
}
