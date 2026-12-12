// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Rendering of child module files and rewritten parent.

use std::path::PathBuf;

use crate::splitter::plan::{GroupFile, MovedItem, SplitPlan};

/// Render one child module file's full contents.
pub fn render_child(plan: &SplitPlan, file: &GroupFile) -> String {
    let mut out = String::new();
    out.push_str("#[allow(unused_imports)]\nuse super::*;\n");
    for &idx in &file.item_indices {
        let item = &plan.moved[idx];
        out.push('\n');
        if !item.leading_comment.is_empty() {
            out.push_str(item.leading_comment.trim_end_matches(['\n', ' ', '\t']));
            out.push('\n');
        }
        let body = if item.vis_edits.is_empty() {
            item.text.clone()
        } else {
            apply_vis_edits(&item.text, &item.vis_edits)
        };
        out.push_str(body.trim_end());
        out.push('\n');
    }
    out
}

/// Apply visibility edits to an item's source text (back-to-front so earlier
/// offsets stay valid).
fn apply_vis_edits(text: &str, edits: &[crate::splitter::classify::VisEdit]) -> String {
    let mut sorted: Vec<&crate::splitter::classify::VisEdit> = edits.iter().collect();
    sorted.sort_by(|a, b| b.rel_start.cmp(&a.rel_start));
    let mut out = text.to_string();
    for e in sorted {
        out.replace_range(e.rel_start..e.rel_end, &e.text);
    }
    out
}

pub(crate) const GENERATED_SUBMODULES_MARKER: &str =
    "// === cargo-quality: generated submodules ===";

/// Where a moved private item is still referenced from once the split lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReExportNeed {
    /// Nothing refers to it: a parent import would be dead.
    Dead,
    /// Only the parent's `#[cfg(test)]` items refer to it.
    TestOnly,
    /// The parent body or a child in another file refers to it.
    Needed
}

/// Whether `name` occurs at `start` in `body` as a standalone identifier.
///
/// Two shapes look like a mention but are not a use of the name: `.name`
/// (field or method access) and `name:` (struct literal key or field
/// declaration), so both are rejected.
fn is_standalone_mention(body: &str, start: usize, len: usize) -> bool {
    let is_ident_char = |c: char| c.is_alphanumeric() || c == '_';
    let before = body[..start].chars().next_back();
    let after = body[start + len..].chars().next();
    if before.is_some_and(is_ident_char) || after.is_some_and(is_ident_char) {
        return false;
    }
    if before == Some('.') {
        return false;
    }
    if after == Some(':') && !body[start + len..].starts_with("::") {
        return false;
    }
    true
}

/// Whether `name` occurs in `body` as a standalone identifier.
fn body_mentions(body: &str, name: &str) -> bool {
    !name.is_empty()
        && body
            .match_indices(name)
            .any(|(start, _)| is_standalone_mention(body, start, name.len()))
}

/// Map each moved item index to the index of the child file that owns it.
fn owner_index(files: &[GroupFile], moved_len: usize) -> Vec<usize> {
    let mut owner = vec![usize::MAX; moved_len];
    for (file_idx, file) in files.iter().enumerate() {
        for &idx in &file.item_indices {
            if let Some(slot) = owner.get_mut(idx) {
                *slot = file_idx;
            }
        }
    }
    owner
}

/// Decide whether the parent must keep a re-export for a moved private item.
///
/// Mentions inside a moved span are skipped: a child sees the item directly
/// when they share a file, and a child in another file reaches it through the
/// parent, which the sibling scan below covers. Mentions inside the parent's
/// `#[cfg(test)]` items keep the import, but only for test builds.
fn reexport_need(
    src: &str,
    moved_spans: &[(usize, usize)],
    test_spans: &[(usize, usize)],
    moved: &[MovedItem],
    owner: &[usize],
    idx: usize,
    name: &str
) -> ReExportNeed {
    let inside = |spans: &[(usize, usize)], at: usize| {
        spans.iter().any(|&(start, end)| at >= start && at < end)
    };
    let mut needed = false;
    let mut test_only = false;
    for (start, _) in src.match_indices(name) {
        if !is_standalone_mention(src, start, name.len()) || inside(moved_spans, start) {
            continue;
        }
        if inside(test_spans, start) {
            test_only = true;
        } else {
            needed = true;
        }
    }
    if !needed {
        needed = moved.iter().enumerate().any(|(i, item)| {
            owner.get(i).copied() != owner.get(idx).copied() && body_mentions(&item.text, name)
        });
    }
    if needed {
        ReExportNeed::Needed
    } else if test_only {
        ReExportNeed::TestOnly
    } else {
        ReExportNeed::Dead
    }
}

/// Build the rewritten parent module content.
///
/// `test_spans` are byte ranges of the `#[cfg(test)]` items that stay in the
/// parent, in original-source coordinates.
///
/// # Notes
///
/// - Delete moved spans from the original source, working back-to-front.
/// - Also swallow a single trailing newline left behind by the deletion.
/// - Collapse 3+ consecutive blank lines that deletions may leave behind.
/// - Module declarations, sorted for determinism.
/// - Re-exports, grouped per file in original item order. A private item
///   nothing refers to any more gets no re-export line, and one only the test
///   module refers to is re-exported under `#[cfg(test)]`, so the parent stays
///   free of dead `use` lines.
/// - Add `#[macro_export]` to macros used by moved items.
/// - Preserve an existing generated-submodules marker instead of duplicating
///   it.
pub fn build_parent(
    src: &str,
    delete_ranges: &mut [(usize, usize)],
    files: &[GroupFile],
    moved: &[MovedItem],
    macros_to_export: &[String],
    test_spans: &[(usize, usize)]
) -> String {
    let mut changes = Vec::new();

    for &(s, e) in delete_ranges.iter() {
        let mut e2 = e;
        if e2 < src.len() && src[e2..].starts_with('\n') {
            e2 += 1;
        }
        changes.push((s, e2, String::new()));
    }

    changes.sort_by(|a, b| b.0.cmp(&a.0));

    let mut body = src.to_string();
    for (s, e, replacement) in changes {
        if e <= body.len() && s <= e {
            body.replace_range(s..e, &replacement);
        }
    }

    let body = collapse_blank_lines(&body);
    let body = add_macro_export_attrs(&body, macros_to_export);
    let has_marker = body.contains(GENERATED_SUBMODULES_MARKER);

    let mut out = body.trim_end().to_string();
    out.push('\n');
    if !has_marker {
        out.push('\n');
        out.push_str(GENERATED_SUBMODULES_MARKER);
        out.push('\n');
    } else {
        out.push('\n');
    }
    let mut stems: Vec<&str> = files.iter().map(|f| f.stem.as_str()).collect();
    stems.sort_unstable();
    for stem in &stems {
        out.push_str(&format!("mod {stem};\n"));
    }
    let owner = owner_index(files, moved.len());
    let mut any_reexport = false;
    let mut reexport_block = String::new();
    for file in files {
        for &idx in &file.item_indices {
            if let Some(re) = &moved[idx].reexport {
                let line = if re.vis.is_empty() {
                    match reexport_need(
                        src,
                        delete_ranges,
                        test_spans,
                        moved,
                        &owner,
                        idx,
                        &re.name
                    ) {
                        ReExportNeed::Dead => continue,
                        ReExportNeed::Needed => reexport_line(&file.stem, re),
                        ReExportNeed::TestOnly => {
                            let mut gated = re.clone();
                            gated.cfg_attrs.push("#[cfg(test)]".to_owned());
                            reexport_line(&file.stem, &gated)
                        }
                    }
                } else {
                    reexport_line(&file.stem, re)
                };
                reexport_block.push_str(&line);
                reexport_block.push('\n');
                any_reexport = true;
            }
        }
    }
    if any_reexport {
        out.push('\n');
        out.push_str(&reexport_block);
    }
    out
}

/// Add #[macro_export] attribute to macro_rules! definitions that are used by
/// moved items.
fn add_macro_export_attrs(src: &str, macros_to_export: &[String]) -> String {
    if macros_to_export.is_empty() {
        return src.to_string();
    }
    let mut out = String::with_capacity(src.len() + macros_to_export.len() * 20);
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        if trimmed.starts_with("macro_rules!") {
            // Check if this macro is in the export list
            for macro_name in macros_to_export {
                if trimmed.starts_with(&format!("macro_rules! {macro_name} "))
                    || trimmed == format!("macro_rules! {macro_name}")
                {
                    // Add #[macro_export] before this line
                    // Check if there's already an attribute
                    let mut has_attr = false;
                    if i > 0 {
                        let prev = lines[i - 1].trim();
                        if prev.starts_with("#[") {
                            has_attr = true;
                        }
                    }
                    if !has_attr {
                        out.push_str("#[macro_export]\n");
                    }
                }
            }
        }
        out.push_str(line);
        out.push('\n');
        i += 1;
    }
    out
}

/// Render the visibility + cfg prefix for a re-export line.
fn reexport_line(stem: &str, re: &crate::splitter::classify::ReExport) -> String {
    let mut prefix = String::new();
    for cfg in &re.cfg_attrs {
        prefix.push_str(cfg);
        prefix.push(' ');
    }
    if re.vis.is_empty() {
        format!("{prefix}use {stem}::{};", re.name)
    } else {
        format!("{prefix}{} use {stem}::{};", re.vis, re.name)
    }
}

/// Replace runs of 3+ newlines (2+ blank lines) with a single blank line.
pub fn collapse_blank_lines(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut newline_run = 0;
    for ch in s.chars() {
        if ch == '\n' {
            newline_run += 1;
            if newline_run <= 2 {
                out.push(ch);
            }
        } else {
            newline_run = 0;
            out.push(ch);
        }
    }
    out
}

/// Find the start of leading comments (doc comments and // comments) before an
/// item.
///
/// # Notes
///
/// - Check if the line before is a comment
/// - Inner lines (`//!` module docs, `#![...]` inner attributes) belong to the
///   enclosing module, so the walk stops there instead of dragging a file
///   header into a child module, where it would no longer compile.
pub fn leading_comment_start(src: &str, from: usize, item_start: usize) -> usize {
    let mut pos = item_start;
    while pos > from {
        let prev = pos.saturating_sub(1);
        if prev >= src.len() {
            break;
        }
        match src.as_bytes()[prev] {
            b'\n' => {
                let line_start = find_line_start(src, prev);
                let line = &src[line_start..prev];
                let trimmed = line.trim_start();
                if trimmed.starts_with("//!") || trimmed.starts_with("#!") {
                    break;
                }
                if trimmed.starts_with("//") {
                    pos = line_start;
                    continue;
                }
                break;
            }
            b' ' | b'\t' | b'\r' => {
                pos = prev;
            }
            _ => break
        }
    }
    pos
}

fn find_line_start(src: &str, from: usize) -> usize {
    let mut pos = from;
    while pos > 0 {
        if src.as_bytes()[pos - 1] == b'\n' {
            break;
        }
        pos -= 1;
    }
    pos
}

/// Child file path for a group stem under this plan.
pub fn child_path(plan: &SplitPlan, stem: &str) -> PathBuf {
    plan.out_dir.join(format!("{stem}.rs"))
}

/// Make `stem` unique against `reserved`, recording the chosen name as
/// reserved.
pub fn unique_stem(stem: &str, reserved: &mut std::collections::BTreeSet<String>) -> String {
    if !reserved.contains(stem) {
        reserved.insert(stem.to_string());
        return stem.to_string();
    }
    let mut n = 2;
    loop {
        let candidate = format!("{stem}_{n}");
        if !reserved.contains(&candidate) {
            reserved.insert(candidate.clone());
            return candidate;
        }
        n += 1;
    }
}

/// Generate a unified diff showing what changes would be made by the split
/// plan. Returns a string containing the diff for the parent file and each
/// child file.
pub fn diff_plan(plan: &SplitPlan, _config: &crate::splitter::config::SplitConfig) -> String {
    use std::fs::read_to_string;

    use crate::splitter::render::render_child;

    let mut diff_output = String::new();

    // Diff for parent file
    let original_parent = read_to_string(&plan.source_path).unwrap_or_default();
    let new_parent = &plan.parent_contents;
    diff_output.push_str(&unified_diff(
        &plan.source_path.to_string_lossy(),
        "original",
        &original_parent,
        "split",
        new_parent
    ));

    // Diff for each child file (new files)
    for file in &plan.files {
        let child_path = child_path(plan, &file.stem);
        let new_child = render_child(plan, file);
        diff_output.push_str(&unified_diff(
            &child_path.to_string_lossy(),
            "/dev/null",
            "",
            "new",
            &new_child
        ));
    }

    diff_output
}

/// Generate a simple unified diff between two strings.
fn unified_diff(path: &str, old_label: &str, old: &str, new_label: &str, new: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    writeln!(out, "--- {}/{}", path, old_label).ok();
    writeln!(out, "+++ {}/{}", path, new_label).ok();

    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();

    // Simple line-by-line diff (not optimal but works for display)
    let max_len = old_lines.len().max(new_lines.len());
    for i in 0..max_len {
        let old_line = old_lines.get(i);
        let new_line = new_lines.get(i);
        match (old_line, new_line) {
            (Some(o), Some(n)) if o == n => {
                writeln!(out, " {}", o).ok();
            }
            (Some(o), Some(n)) => {
                writeln!(out, "-{}", o).ok();
                writeln!(out, "+{}", n).ok();
            }
            (Some(o), None) => {
                writeln!(out, "-{}", o).ok();
            }
            (None, Some(n)) => {
                writeln!(out, "+{}", n).ok();
            }
            (None, None) => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::splitter::{
        classify::ReExport,
        plan::{GroupFile, MovedItem, SplitPlan}
    };

    #[test]
    fn test_collapse_blank_lines() {
        let input = "line1\n\n\nline2\n\n\n\nline3";
        let output = collapse_blank_lines(input);
        assert_eq!(output, "line1\n\nline2\n\nline3");
    }

    #[test]
    fn test_body_mentions_respects_word_boundaries() {
        assert!(body_mentions("let x = helper();", "helper"));
        assert!(body_mentions("helper(1)", "helper"));
        assert!(body_mentions("    helper", "helper"));
        assert!(!body_mentions("let y = helper_extra();", "helper"));
        assert!(!body_mentions("myhelper(1)", "helper"));
        assert!(!body_mentions("", "helper"));
        assert!(!body_mentions("it.fields.named", "named"));
        assert!(!body_mentions("value.helper();", "helper"));
        assert!(!body_mentions("pub cfg_attrs: Vec<String>", "cfg_attrs"));
        assert!(!body_mentions("Foo { named: 1 }", "named"));
        assert!(body_mentions("named::foo()", "named"));
        assert!(body_mentions("let v = cfg_attrs(attrs);", "cfg_attrs"));
    }

    #[test]
    fn test_build_parent_drops_reexport_the_parent_no_longer_needs() {
        let src = "pub struct Keep {\n    pub n: i32,\n}\n\nfn used_by_parent() -> i32 {\n    1\n}\n\nfn orphan() -> i32 {\n    2\n}\n\npub fn public() -> i32 {\n    used_by_parent()\n}\n";
        let span_of = |name: &str| -> (usize, usize) {
            let start = src.find(&format!("fn {name}")).unwrap();
            let close = src[start..].find("\n}\n").unwrap() + start;
            (start, close + 3)
        };
        let mut ranges = [span_of("used_by_parent"), span_of("orphan")];
        let moved = vec![
            MovedItem {
                group:           "helpers".into(),
                leading_comment: String::new(),
                text:            "pub(crate) fn used_by_parent() -> i32 { 1 }".into(),
                vis_edits:       vec![],
                reexport:        Some(ReExport {
                    vis:       String::new(),
                    name:      "used_by_parent".into(),
                    cfg_attrs: vec![]
                }),
                order:           0
            },
            MovedItem {
                group:           "helpers".into(),
                leading_comment: String::new(),
                text:            "pub(crate) fn orphan() -> i32 { 2 }".into(),
                vis_edits:       vec![],
                reexport:        Some(ReExport {
                    vis:       String::new(),
                    name:      "orphan".into(),
                    cfg_attrs: vec![]
                }),
                order:           1
            },
            MovedItem {
                group:           "helpers".into(),
                leading_comment: String::new(),
                text:            "pub(crate) fn sibling_only() -> i32 { 3 }".into(),
                vis_edits:       vec![],
                reexport:        Some(ReExport {
                    vis:       String::new(),
                    name:      "sibling_only".into(),
                    cfg_attrs: vec![]
                }),
                order:           2
            },
            MovedItem {
                group:           "other".into(),
                leading_comment: String::new(),
                text:            "pub(crate) fn caller() -> i32 {\n    sibling_only()\n}".into(),
                vis_edits:       vec![],
                reexport:        Some(ReExport {
                    vis:       String::new(),
                    name:      "caller".into(),
                    cfg_attrs: vec![]
                }),
                order:           3
            },
        ];
        let files = vec![
            GroupFile {
                stem:         "helpers".into(),
                item_indices: vec![0, 1, 2]
            },
            GroupFile {
                stem:         "other".into(),
                item_indices: vec![3]
            },
        ];
        let out = build_parent(src, &mut ranges, &files, &moved, &[], &[]);
        assert!(out.contains("mod helpers;"));
        assert!(out.contains("mod other;"));
        assert!(out.contains("use helpers::used_by_parent;"));
        assert!(out.contains("use helpers::sibling_only;"));
        assert!(!out.contains("use other::caller;"));
        assert!(!out.contains("orphan"));
        assert!(out.contains("pub fn public()"));
    }

    #[test]
    fn test_build_parent_gates_test_only_reexport() {
        let src = "pub struct Keep {\n    pub n: i32,\n}\n\nfn test_only_helper() -> i32 {\n    1\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn helper_works() {\n        assert_eq!(test_only_helper(), 1);\n    }\n}\n";
        let start = src.find("fn test_only_helper").unwrap();
        let close = src[start..].find("\n}\n").unwrap() + start;
        let mut ranges = [(start, close + 3)];
        let test_start = src.find("#[cfg(test)]").unwrap();
        let test_spans = [(test_start, src.len())];
        let moved = vec![MovedItem {
            group:           "helpers".into(),
            leading_comment: String::new(),
            text:            "pub(crate) fn test_only_helper() -> i32 { 1 }".into(),
            vis_edits:       vec![],
            reexport:        Some(ReExport {
                vis:       String::new(),
                name:      "test_only_helper".into(),
                cfg_attrs: vec![]
            }),
            order:           0
        }];
        let files = vec![GroupFile {
            stem:         "helpers".into(),
            item_indices: vec![0]
        }];
        let out = build_parent(src, &mut ranges, &files, &moved, &[], &test_spans);
        assert!(out.contains("#[cfg(test)] use helpers::test_only_helper;"));
    }

    #[test]
    fn test_reexport_line() {
        let re = ReExport {
            vis:       "pub".into(),
            name:      "Foo".into(),
            cfg_attrs: vec![]
        };
        assert_eq!(reexport_line("foo", &re), "pub use foo::Foo;");
        let re = ReExport {
            vis:       "".into(),
            name:      "Bar".into(),
            cfg_attrs: vec!["#[cfg(test)]".into()]
        };
        assert_eq!(reexport_line("bar", &re), "#[cfg(test)] use bar::Bar;");
    }

    #[test]
    fn test_render_child() {
        let plan = SplitPlan {
            source_path:      PathBuf::from("src/foo.rs"),
            layout:           crate::splitter::plan::Layout::Adjacent,
            out_dir:          PathBuf::from("src/foo"),
            original_source:  String::new(),
            parent_contents:  String::new(),
            moved:            vec![MovedItem {
                group:           "foo".into(),
                leading_comment: "/// Doc comment\n".into(),
                text:            "pub struct Foo { bar: i32 }".into(),
                vis_edits:       vec![],
                reexport:        Some(ReExport {
                    vis:       "pub".into(),
                    name:      "Foo".into(),
                    cfg_attrs: vec![]
                }),
                order:           0
            }],
            files:            vec![GroupFile {
                stem:         "foo".into(),
                item_indices: vec![0]
            }],
            macros_to_export: Vec::new()
        };
        let child = render_child(&plan, &plan.files[0]);
        assert!(child.contains("#[allow(unused_imports)]"));
        assert!(child.contains("use super::*;"));
        assert!(child.contains("/// Doc comment"));
        assert!(child.contains("pub struct Foo"));
    }

    #[test]
    fn test_unique_stem() {
        let mut reserved = std::collections::BTreeSet::new();
        reserved.insert("foo".into());
        assert_eq!(unique_stem("foo", &mut reserved), "foo_2");
        assert_eq!(unique_stem("bar", &mut reserved), "bar");
    }
}
