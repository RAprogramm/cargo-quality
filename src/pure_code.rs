// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Pure code line counter.
//!
//! Counts lines of actual implementation code, excluding:
//! - Tests (`#[cfg(test)]`, `#[test]` functions)
//! - Documentation comments (`///`, `//!`)
//! - Import statements (`use`)
//! - Module declarations (`mod`)
//! - Blank lines
//! - Macro invocations that are test-related
//! - Attribute-only lines

use std::{fs::read_to_string, path::Path};

use masterror::AppError;
use syn::{Attribute, Item, Meta, spanned::Spanned, visit::Visit};

/// Result of pure code analysis.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PureCodeStats {
    /// Total lines in file
    pub total_lines:     usize,
    /// Lines of pure implementation code
    pub pure_code_lines: usize,
    /// Lines excluded as tests
    pub test_lines:      usize,
    /// Lines excluded as documentation
    pub doc_lines:       usize,
    /// Lines excluded as imports
    pub import_lines:    usize,
    /// Lines excluded as module declarations
    pub mod_lines:       usize,
    /// Blank lines
    pub blank_lines:     usize,
    /// Other excluded lines (attributes, macros, etc.)
    pub other_lines:     usize
}

impl PureCodeStats {
    /// Ratio of pure code to total (0.0 - 1.0)
    pub fn purity_ratio(&self) -> f64 {
        if self.total_lines == 0 {
            0.0
        } else {
            self.pure_code_lines as f64 / self.total_lines as f64
        }
    }
}

/// Configuration for pure code counting.
#[derive(Debug, Clone)]
pub struct PureCodeConfig {
    /// Count doc comments as excluded
    pub exclude_docs:    bool,
    /// Count test functions/modules as excluded
    pub exclude_tests:   bool,
    /// Count use statements as excluded
    pub exclude_imports: bool,
    /// Count mod declarations as excluded
    pub exclude_mods:    bool,
    /// Count blank lines as excluded
    pub exclude_blanks:  bool
}

impl Default for PureCodeConfig {
    fn default() -> Self {
        Self {
            exclude_docs:    true,
            exclude_tests:   true,
            exclude_imports: true,
            exclude_mods:    true,
            exclude_blanks:  true
        }
    }
}

/// Analyze a Rust file and return pure code statistics.
///
/// # Notes
///
/// - Track line ranges for each item
/// - Process top-level items
/// - Get attributes for this item
/// - Check attributes for test/docs/config
/// - Only the doc comment lines, not the item itself
/// - Find all test functions (including nested in modules)
/// - Also check for standalone doc comments and blank lines
/// - Blank lines
/// - Standalone doc comments (/// or //! not attached to item)
/// - #[test] and #[cfg(test)] on standalone lines
/// - Merge overlapping ranges
/// - Count excluded lines
pub fn analyze_pure_code(path: &Path, config: &PureCodeConfig) -> Result<PureCodeStats, AppError> {
    let content = read_to_string(path).map_err(crate::error::IoError::from)?;
    analyze_content(&content, config)
}

/// Analyze Rust source text without file I/O.
///
/// # Arguments
///
/// * `content` - Rust source code to analyze.
/// * `config` - Categories of lines to exclude.
///
/// # Returns
///
/// Pure code statistics for the supplied source.
///
/// # Errors
///
/// Returns an error when the source is not valid Rust.
fn analyze_content(content: &str, config: &PureCodeConfig) -> Result<PureCodeStats, AppError> {
    let file = syn::parse_file(content).map_err(crate::error::ParseError::from)?;
    let lines: Vec<&str> = content.lines().collect();
    let mut stats = PureCodeStats {
        total_lines: lines.len(),
        ..Default::default()
    };
    let mut excluded_ranges: Vec<std::ops::Range<usize>> = Vec::new();
    for item in &file.items {
        let span = item.span();
        let start_line = span.start().line.saturating_sub(1); // 0-indexed
        let end_line = span.end().line; // exclusive
        let attrs = item_attrs(item);
        let is_test = attrs.iter().any(is_test_attribute);
        let is_doc = attrs.iter().any(is_doc_attribute);
        let is_cfg_test = attrs.iter().any(is_cfg_test_attribute);
        match item {
            Item::Use(_) if config.exclude_imports => {
                excluded_ranges.push(start_line..end_line);
                stats.import_lines += end_line - start_line;
            }
            _ if is_cfg_test && config.exclude_tests => {
                excluded_ranges.push(start_line..end_line);
                stats.test_lines += end_line - start_line;
            }
            Item::Mod(_) if config.exclude_mods => {
                excluded_ranges.push(start_line..end_line);
                stats.mod_lines += end_line - start_line;
            }
            _ if is_test && config.exclude_tests => {
                excluded_ranges.push(start_line..end_line);
                stats.test_lines += end_line - start_line;
            }
            _ if is_doc && config.exclude_docs => {
                let doc_lines = count_doc_lines(&attrs, start_line, &lines);
                if doc_lines > 0 {
                    excluded_ranges.push(start_line..start_line + doc_lines);
                    stats.doc_lines += doc_lines;
                }
            }
            _ => {}
        }
    }
    if config.exclude_tests {
        let mut test_visitor = TestFunctionVisitor {
            test_ranges: Vec::new()
        };
        test_visitor.visit_file(&file);
        for range in test_visitor.test_ranges {
            let start = range.start;
            let len = range.end - range.start;
            if !is_in_ranges(start, &excluded_ranges) {
                excluded_ranges.push(range);
                stats.test_lines += len;
            }
        }
    }
    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if config.exclude_blanks && trimmed.is_empty() {
            if !is_in_ranges(i, &excluded_ranges) {
                excluded_ranges.push(i..i + 1);
                stats.blank_lines += 1;
            }
            continue;
        }
        if config.exclude_docs && (trimmed.starts_with("///") || trimmed.starts_with("//!")) {
            if !is_in_ranges(i, &excluded_ranges) {
                excluded_ranges.push(i..i + 1);
                stats.doc_lines += 1;
            }
            continue;
        }
        if config.exclude_tests
            && (trimmed.starts_with("#[test]") || trimmed.starts_with("#[cfg(test)]"))
        {
            if !is_in_ranges(i, &excluded_ranges) {
                excluded_ranges.push(i..i + 1);
                stats.test_lines += 1;
            }
            continue;
        }
    }
    excluded_ranges.sort_by_key(|r| r.start);
    let mut merged: Vec<std::ops::Range<usize>> = Vec::new();
    for range in excluded_ranges {
        if let Some(last) = merged.last_mut() {
            if range.start <= last.end {
                last.end = last.end.max(range.end);
            } else {
                merged.push(range);
            }
        } else {
            merged.push(range);
        }
    }
    let excluded_total: usize = merged.iter().map(|r| r.end - r.start).sum();
    stats.pure_code_lines = stats.total_lines.saturating_sub(excluded_total);
    stats.other_lines = stats.total_lines.saturating_sub(
        stats.pure_code_lines
            + stats.test_lines
            + stats.doc_lines
            + stats.import_lines
            + stats.mod_lines
            + stats.blank_lines
    );
    Ok(stats)
}

/// Check if attribute marks a test function
fn is_test_attribute(attr: &Attribute) -> bool {
    attr.path().is_ident("test")
}

/// Check if attribute is a doc comment
fn is_doc_attribute(attr: &Attribute) -> bool {
    attr.path().is_ident("doc")
}

/// Visitor to find all test functions in the AST (including nested)
struct TestFunctionVisitor {
    test_ranges: Vec<std::ops::Range<usize>>
}

impl<'ast> Visit<'ast> for TestFunctionVisitor {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        if node.attrs.iter().any(is_test_attribute) {
            let span = node.span();
            let start = span.start().line.saturating_sub(1);
            let end = span.end().line;
            self.test_ranges.push(start..end);
        }
        syn::visit::visit_item_fn(self, node);
    }
}

/// Check if attribute is #[cfg(test)]
fn is_cfg_test_attribute(attr: &Attribute) -> bool {
    if attr.path().is_ident("cfg") {
        if let Meta::List(list) = &attr.meta {
            let tokens = list.tokens.to_string();
            return tokens.contains("test");
        }
    }
    false
}

/// Extract attributes from any Item variant
fn item_attrs(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(i) => &i.attrs,
        Item::Enum(i) => &i.attrs,
        Item::ExternCrate(i) => &i.attrs,
        Item::Fn(i) => &i.attrs,
        Item::ForeignMod(i) => &i.attrs,
        Item::Impl(i) => &i.attrs,
        Item::Macro(i) => &i.attrs,
        Item::Mod(i) => &i.attrs,
        Item::Struct(i) => &i.attrs,
        Item::Trait(i) => &i.attrs,
        Item::TraitAlias(i) => &i.attrs,
        Item::Type(i) => &i.attrs,
        Item::Union(i) => &i.attrs,
        Item::Use(i) => &i.attrs,
        Item::Verbatim(_) => &[],
        _ => &[]
    }
}

/// Count doc comment lines preceding an item
///
/// # Notes
///
/// - Skip blank lines between docs and item
/// - Skip other attributes
fn count_doc_lines(_attrs: &[Attribute], item_start: usize, lines: &[&str]) -> usize {
    let mut count = 0;
    let mut i = item_start;
    while i > 0 {
        let trimmed = lines[i - 1].trim();
        if trimmed.starts_with("///") || trimmed.starts_with("//!") {
            count += 1;
            i -= 1;
        } else if trimmed.is_empty() {
            i -= 1;
        } else if trimmed.starts_with("#[") {
            i -= 1;
        } else {
            break;
        }
    }
    count
}

fn is_in_ranges(line: usize, ranges: &[std::ops::Range<usize>]) -> bool {
    ranges.iter().any(|r| r.contains(&line))
}

/// Count pure code lines from string content without file I/O.
///
/// # Arguments
///
/// * `content` - Rust source code to analyze.
/// * `config` - Categories of lines to exclude.
///
/// # Returns
///
/// Pure code statistics matching [`analyze_pure_code`].
///
/// # Errors
///
/// Returns an error when the source is not valid Rust.
///
/// # Example
///
/// ```no_run
/// use cargo_quality::pure_code::{PureCodeConfig, count_pure_code_lines};
///
/// let stats = count_pure_code_lines("pub fn value() -> i32 { 42 }", &PureCodeConfig::default())?;
/// assert!(stats.pure_code_lines > 0);
/// # Ok::<(), masterror::AppError>(())
/// ```
pub fn count_pure_code_lines(
    content: &str,
    config: &PureCodeConfig
) -> Result<PureCodeStats, AppError> {
    analyze_content(content, config)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tempfile::NamedTempFile;

    use super::*;

    /// # Notes
    ///
    /// - 14 lines total (no leading/trailing empty lines)
    #[test]
    fn test_pure_code_simple() {
        let code = concat!(
            "use std::collections::HashMap;\n",
            "\n",
            "/// Documentation for foo\n",
            "pub fn foo() -> i32 {\n",
            "    42\n",
            "}\n",
            "\n",
            "#[cfg(test)]\n",
            "mod tests {\n",
            "    #[test]\n",
            "    fn test_foo() {\n",
            "        assert_eq!(foo(), 42);\n",
            "    }\n",
            "}\n"
        );
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(code.as_bytes()).unwrap();
        file.flush().unwrap();
        let stats = analyze_pure_code(file.path(), &PureCodeConfig::default()).unwrap();
        assert_eq!(stats.total_lines, 14);
        assert!(stats.pure_code_lines > 0);
        assert!(stats.test_lines > 0);
        assert!(stats.import_lines > 0);
        assert!(stats.doc_lines > 0);
    }

    #[test]
    fn test_pure_code_no_exclusions() {
        let code = r#"
fn foo() -> i32 {
    42
}

fn bar() -> i32 {
    foo() + 1
}
"#;
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(code.as_bytes()).unwrap();
        file.flush().unwrap();
        let config = PureCodeConfig {
            exclude_docs:    false,
            exclude_tests:   false,
            exclude_imports: false,
            exclude_mods:    false,
            exclude_blanks:  false
        };
        let stats = analyze_pure_code(file.path(), &config).unwrap();
        assert_eq!(stats.pure_code_lines, stats.total_lines);
    }
}
