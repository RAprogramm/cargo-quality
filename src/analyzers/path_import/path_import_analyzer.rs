// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

#[allow(unused_imports)]
use super::*;

/// Analyzer for detecting path separators that should be imports.
///
/// Detects module-level function calls using `::` syntax that should be
/// converted to proper import statements for cleaner, more idiomatic code.
///
/// # Examples
///
/// Detects this pattern:
/// ```ignore
/// let content = std::fs::read_to_string("file.txt");
/// ```
///
/// Suggests:
/// ```ignore
/// use std::fs::read_to_string;
/// let content = read_to_string("file.txt");
/// ```
pub struct PathImportAnalyzer;

impl PathImportAnalyzer {
    /// Create new path import analyzer instance.
    #[inline]
    pub fn new() -> Self {
        Self
    }

    /// Determine if path should be extracted to import statement.
    ///
    /// Only absolute paths rooted at `std`, `core`, `alloc`, or `crate` whose
    /// final segment names a free function are accepted. Type paths, enum
    /// variants, associated items, and relative module paths are rejected.
    ///
    /// # Arguments
    ///
    /// * `path` - Syntax path to analyze
    ///
    /// # Returns
    ///
    /// `true` if path represents free function that should be imported
    pub(crate) fn should_extract_to_import(path: &Path) -> bool {
        if path.segments.len() < 2 {
            return false;
        }
        let first_segment = match path.segments.first() {
            Some(seg) => seg,
            None => return false
        };
        let first_name = first_segment.ident.to_string();
        let first_char = match first_name.chars().next() {
            Some(c) => c,
            None => return false
        };
        if first_char.is_uppercase() {
            return false;
        }
        let last_segment = match path.segments.last() {
            Some(seg) => seg,
            None => return false
        };
        let last_name = last_segment.ident.to_string();
        if Self::is_screaming_snake_case(&last_name) {
            return false;
        }
        let last_first_char = match last_name.chars().next() {
            Some(c) => c,
            None => return false
        };
        if last_first_char.is_uppercase() {
            return false;
        }
        if path.segments.len() >= 2 {
            let second_to_last = path.segments.iter().rev().nth(1);
            if let Some(seg) = second_to_last {
                let seg_name = seg.ident.to_string();
                if let Some(c) = seg_name.chars().next()
                    && c.is_uppercase()
                {
                    return false;
                }
            }
        }
        Self::is_extractable_root(&first_name)
    }

    /// Check if identifier is SCREAMING_SNAKE_CASE constant.
    ///
    /// # Arguments
    ///
    /// * `s` - Identifier string to check
    ///
    /// # Returns
    ///
    /// `true` if all characters are uppercase, underscore, or numeric
    pub(crate) fn is_screaming_snake_case(s: &str) -> bool {
        s.chars()
            .all(|c| c.is_uppercase() || c == '_' || c.is_numeric())
    }

    /// Check if name roots an absolute path that is safe to import from.
    ///
    /// Relative roots (module names, `self`, `super`) resolve against the
    /// module the path appears in, so hoisting them into a `use` statement
    /// would change their meaning.
    ///
    /// # Arguments
    ///
    /// * `name` - Root segment name to check
    ///
    /// # Returns
    ///
    /// `true` if name is `std`, `core`, `alloc`, or `crate`
    pub(crate) fn is_extractable_root(name: &str) -> bool {
        matches!(name, "std" | "core" | "alloc" | "crate")
    }
}

impl Analyzer for PathImportAnalyzer {
    fn name(&self) -> &'static str {
        "path_import"
    }

    fn analyze(&self, ast: &File, _content: &str) -> AppResult<AnalysisResult> {
        let mut visitor = PathVisitor {
            issues: Vec::new()
        };
        visitor.visit_file(ast);
        let fixable_count = visitor.issues.len();
        Ok(AnalysisResult {
            issues: visitor.issues,
            fixable_count
        })
    }

    fn suggestions(&self, ast: &File, content: &str) -> AppResult<Vec<Suggestion>> {
        let root = ModuleScope::build(&ast.items, Some(import_insertion_offset(content)));
        let mut suggestions = Vec::new();
        root.collect_suggestions(&HashSet::new(), false, &mut suggestions);
        Ok(suggestions)
    }
}

impl Default for PathImportAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}
