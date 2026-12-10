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

/// Build the rewritten parent module content.
///
/// # Notes
///
/// - Delete moved spans from the original source, working back-to-front.
/// - Also swallow a single trailing newline left behind by the deletion.
/// - Collapse 3+ consecutive blank lines that deletions may leave behind.
/// - Module declarations, sorted for determinism.
/// - Re-exports, grouped per file in original item order.
/// - Add #[macro_export] to macros used by moved items.
/// - Transform impl facade blocks to contain pub use statements.
pub fn build_parent(
    src: &str,
    delete_ranges: &mut [(usize, usize)],
    files: &[GroupFile],
    moved: &[MovedItem],
    macros_to_export: &[String],
    impl_facades: &[crate::splitter::plan::ImplFacadePlan]
) -> String {
    // Collect all changes: deletions + facade replacements
    let mut changes = Vec::new();

    // Add deletions
    for &(s, e) in delete_ranges.iter() {
        let mut e2 = e;
        if e2 < src.len() && src[e2..].starts_with('\n') {
            e2 += 1;
        }
        changes.push((s, e2, String::new())); // empty = delete
    }

    // Add facade replacements (replace entire impl block with facade version)
    for facade in impl_facades {
        let (start, end) = facade.span;
        if start < src.len() && end <= src.len() && start < end {
            let facade_source = generate_facade_impl_source(facade);
            changes.push((start, end, facade_source));
        }
    }

    // Sort all changes by start position (descending) for safe replacement
    changes.sort_by(|a, b| b.0.cmp(&a.0));

    // Apply all changes
    let mut body = src.to_string();
    for (s, e, replacement) in changes {
        if e <= body.len() && s <= e {
            body.replace_range(s..e, &replacement);
        }
    }

    let body = collapse_blank_lines(&body);
    let body = add_macro_export_attrs(&body, macros_to_export);

    let mut out = body.trim_end().to_string();
    out.push('\n');
    out.push('\n');
    out.push_str("// === cargo-quality: generated submodules ===\n");
    let mut stems: Vec<&str> = files.iter().map(|f| f.stem.as_str()).collect();
    stems.sort_unstable();
    for stem in &stems {
        out.push_str(&format!("mod {stem};\n"));
    }
    let mut any_reexport = false;
    let mut reexport_block = String::new();
    for file in files {
        for &idx in &file.item_indices {
            if let Some(re) = &moved[idx].reexport {
                reexport_block.push_str(&reexport_line(&file.stem, re));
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

/// Generate the facade impl block source code.
fn generate_facade_impl_source(facade: &crate::splitter::plan::ImplFacadePlan) -> String {
    let methods = &facade.methods;

    let mut items = Vec::new();

    for method in methods {
        // For both trait and inherent impls, generate:
        // 1. pub use statement to re-export from child module
        // 2. Method signature that calls the child module function
        items.push(format!(
            "    pub use super::{}::{};\n    fn {}();",
            method, method, method
        ));
    }

    let items_str = items.join("\n");

    let header = if let Some(trait_name) = &facade.trait_name {
        format!("impl {} for {}", trait_name, facade.self_type)
    } else {
        format!("impl {}", facade.self_type)
    };

    format!("{} {{\n{}\n}}", header, items_str)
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
                if trimmed.starts_with("//") || trimmed.starts_with("#!") {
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
            macros_to_export: Vec::new(),
            impl_facades:     Vec::new()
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
