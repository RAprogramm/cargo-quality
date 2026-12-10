// SPDX-FileCopyrightText: 2025 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

use console::measure_text_width;
use owo_colors::OwoColorize;

use super::{grouping::group_imports, types::RenderedFile};
use crate::differ::types::FileDiff;

/// Estimated lines per file diff for pre-allocation.
///
/// Based on typical diff structure:
/// - 2 lines for header
/// - 1-5 lines for imports
/// - 3-5 lines per issue (analyzer header + line + old + new + blank)
const ESTIMATED_LINES_PER_FILE: usize = 20;

/// Renders a single file diff into formatted output lines.
///
/// Transforms file diff data into visual representation with colors,
/// separators, and grouped imports. Pre-calculates visual width for grid layout
/// optimization.
///
/// # Structure
///
/// ```text
/// File: path/to/file.rs           <- Header (cyan + bold)
/// ────────────────────────────    <- Separator
/// Imports (file top)              <- Import section header
/// +    use std::fs::write;        <- Grouped imports (green)
///
/// analyzer_name (N issues)        <- Analyzer section (green + bold)
///
/// Line 42                         <- Line number (cyan)
/// -    old code                   <- Removal (red)
/// +    new code                   <- Addition (green)
///
/// ════════════════════════════    <- End separator
/// ```
///
/// # Arguments
///
/// * `file` - File diff containing all changes
///
/// # Returns
///
/// `RenderedFile` with formatted lines and calculated width
///
/// # Performance
///
/// - Pre-allocates Vec with estimated capacity
/// - Groups and deduplicates imports once
/// - Calculates width incrementally (single pass)
/// - Minimizes string allocations
///
/// # Examples
///
/// ```no_run
/// use cargo_quality::differ::{display::render::render_file_block, types::FileDiff};
///
/// let file_diff = FileDiff::new("test.rs".to_string());
/// let rendered = render_file_block(&file_diff, false);
///
/// assert!(!rendered.lines.is_empty());
/// assert!(rendered.width >= 40);
/// ```
pub fn render_file_block(file: &FileDiff, color: bool) -> RenderedFile {
    let estimated_capacity = ESTIMATED_LINES_PER_FILE + file.entries.len() * 5;
    let mut lines = Vec::with_capacity(estimated_capacity);
    let mut max_width = 0;
    render_header(&mut lines, &mut max_width, &file.path, color);
    render_imports(&mut lines, &mut max_width, file, color);
    render_issues(&mut lines, &mut max_width, file, color);
    render_empty_lines_note(&mut lines, max_width, file, color);
    render_footer(&mut lines, &mut max_width, color);
    RenderedFile {
        lines,
        width: max_width.max(RenderedFile::MIN_WIDTH)
    }
}

/// Renders file header with path.
///
/// # Arguments
///
/// * `lines` - Output buffer
/// * `max_width` - Running maximum width tracker
/// * `path` - File path string
#[inline]
fn render_header(lines: &mut Vec<String>, max_width: &mut usize, path: &str, color: bool) {
    let header = format!("File: {}", path);
    *max_width = (*max_width).max(measure_text_width(&header));
    if color {
        lines.push(header.cyan().bold().to_string());
    } else {
        lines.push(header);
    }
    let separator = "─".repeat(40);
    *max_width = (*max_width).max(measure_text_width(&separator));
    if color {
        lines.push(separator.dimmed().to_string());
    } else {
        lines.push(separator);
    }
}

/// Renders grouped import section if present.
///
/// # Arguments
///
/// * `lines` - Output buffer
/// * `max_width` - Running maximum width tracker
/// * `file` - File diff data
#[inline]
fn render_imports(lines: &mut Vec<String>, max_width: &mut usize, file: &FileDiff, color: bool) {
    let imports: Vec<&str> = file
        .entries
        .iter()
        .filter_map(|e| e.suggestion.import.as_ref().map(|i| i.statement.as_str()))
        .collect();
    if imports.is_empty() {
        return;
    }
    let import_header = "Imports";
    *max_width = (*max_width).max(measure_text_width(import_header));
    if color {
        lines.push(import_header.dimmed().to_string());
    } else {
        lines.push(import_header.to_string());
    }
    let grouped = group_imports(&imports);
    for import in grouped {
        let import_line = format!("+    {}", import);
        *max_width = (*max_width).max(measure_text_width(&import_line));
        if color {
            lines.push(import_line.green().to_string());
        } else {
            lines.push(import_line);
        }
    }
    lines.push(String::new());
}

/// Renders all issues grouped by analyzer.
///
/// # Arguments
///
/// * `lines` - Output buffer
/// * `max_width` - Running maximum width tracker
/// * `file` - File diff data
#[inline]
fn render_issues(lines: &mut Vec<String>, max_width: &mut usize, file: &FileDiff, color: bool) {
    let mut last_analyzer = "";
    for entry in &file.entries {
        if entry.analyzer == "empty_lines" {
            continue;
        }
        if entry.analyzer != last_analyzer {
            if !last_analyzer.is_empty() {
                lines.push(String::new());
            }
            let analyzer_line = format!(
                "{} ({} issues)",
                entry.analyzer,
                file.entries
                    .iter()
                    .filter(|e| e.analyzer == entry.analyzer)
                    .count()
            );
            *max_width = (*max_width).max(measure_text_width(&analyzer_line));
            if color {
                lines.push(analyzer_line.green().bold().to_string());
            } else {
                lines.push(analyzer_line);
            }
            lines.push(String::new());
            last_analyzer = &entry.analyzer;
        }
        render_issue_entry(lines, max_width, entry, color);
    }
}

/// Renders single issue entry with line changes.
///
/// # Arguments
///
/// * `lines` - Output buffer
/// * `max_width` - Running maximum width tracker
/// * `entry` - Diff entry data
#[inline]
fn render_issue_entry(
    lines: &mut Vec<String>,
    max_width: &mut usize,
    entry: &crate::differ::types::DiffEntry,
    color: bool
) {
    let line_header = format!("Line {}", entry.line);
    *max_width = (*max_width).max(measure_text_width(&line_header));
    if color {
        lines.push(line_header.cyan().to_string());
    } else {
        lines.push(line_header);
    }
    let old_line = format!("-    {}", entry.preview.original);
    *max_width = (*max_width).max(measure_text_width(&old_line));
    if color {
        lines.push(old_line.red().to_string());
    } else {
        lines.push(old_line);
    }
    let new_line = format!("+    {}", entry.preview.modified);
    *max_width = (*max_width).max(measure_text_width(&new_line));
    if color {
        lines.push(new_line.green().to_string());
    } else {
        lines.push(new_line);
    }
    lines.push(String::new());
}

/// Renders empty lines removal note if present.
///
/// # Arguments
///
/// * `lines` - Output buffer
/// * `max_width` - Maximum width from other content (not updated)
/// * `file` - File diff data
#[inline]
fn render_empty_lines_note(
    lines: &mut Vec<String>,
    max_width: usize,
    file: &FileDiff,
    color: bool
) {
    let empty_entries: Vec<_> = file
        .entries
        .iter()
        .filter(|e| e.analyzer == "empty_lines")
        .collect();
    if empty_entries.is_empty() {
        return;
    }
    let line_numbers: Vec<String> = empty_entries.iter().map(|e| e.line.to_string()).collect();
    let prefix = format!(
        "Note: {} empty {} will be removed from lines: ",
        empty_entries.len(),
        if empty_entries.len() == 1 {
            "line"
        } else {
            "lines"
        }
    );
    let mut current_line = prefix.clone();
    for (i, num) in line_numbers.iter().enumerate() {
        let separator = if i == 0 { "" } else { ", " };
        let addition = format!("{}{}", separator, num);
        if current_line.len() + addition.len() > max_width && i > 0 {
            if color {
                lines.push(current_line.dimmed().italic().to_string());
            } else {
                lines.push(current_line);
            }
            current_line = format!(" {}", num);
        } else {
            current_line.push_str(&addition);
        }
    }
    if !current_line.is_empty() {
        if color {
            lines.push(current_line.dimmed().italic().to_string());
        } else {
            lines.push(current_line);
        }
    }
    lines.push(String::new());
}

/// Renders footer separator.
///
/// # Arguments
///
/// * `lines` - Output buffer
/// * `max_width` - Running maximum width tracker
#[inline]
fn render_footer(lines: &mut Vec<String>, max_width: &mut usize, color: bool) {
    let end_separator = "═".repeat(40);
    *max_width = (*max_width).max(measure_text_width(&end_separator));
    if color {
        lines.push(end_separator.dimmed().to_string());
    } else {
        lines.push(end_separator);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        analyzer::{ImportEdit, Suggestion, TextEdit},
        differ::types::{ChangePreview, DiffEntry, FileDiff}
    };

    /// Builds a diff entry without an import suggestion.
    ///
    /// # Arguments
    ///
    /// * `analyzer` - Name of the analyzer that produced the change
    /// * `line` - Source line number of the change
    ///
    /// # Returns
    ///
    /// Diff entry ready to be attached to a file diff
    fn make_entry(analyzer: &str, line: usize) -> DiffEntry {
        DiffEntry {
            line,
            analyzer: analyzer.to_string(),
            preview: ChangePreview {
                original:    "old code".to_string(),
                modified:    "new code".to_string(),
                description: "description".to_string()
            },
            suggestion: Suggestion {
                edit:   TextEdit::default(),
                import: None
            }
        }
    }

    /// Builds a diff entry that carries an import suggestion.
    ///
    /// # Arguments
    ///
    /// * `analyzer` - Name of the analyzer that produced the change
    /// * `line` - Source line number of the change
    /// * `statement` - Import statement inserted by the suggestion
    ///
    /// # Returns
    ///
    /// Diff entry ready to be attached to a file diff
    fn make_entry_with_import(analyzer: &str, line: usize, statement: &str) -> DiffEntry {
        let mut entry = make_entry(analyzer, line);
        entry.suggestion.import = Some(ImportEdit {
            offset:    0,
            statement: statement.to_string()
        });
        entry
    }

    /// Returns every rendered line that contains the given needle.
    ///
    /// # Arguments
    ///
    /// * `rendered` - Rendered file to inspect
    /// * `needle` - Substring to look for
    ///
    /// # Returns
    ///
    /// Borrowed lines matching the needle
    fn lines_containing<'a>(rendered: &'a RenderedFile, needle: &str) -> Vec<&'a String> {
        rendered
            .lines
            .iter()
            .filter(|line| line.contains(needle))
            .collect()
    }

    #[test]
    fn test_render_file_block_empty() {
        let file = FileDiff::new("test.rs".to_string());
        let rendered = render_file_block(&file, false);
        assert!(!rendered.lines.is_empty());
        assert!(rendered.width >= RenderedFile::MIN_WIDTH);
    }

    #[test]
    fn test_render_file_block_with_entry() {
        let mut file = FileDiff::new("test.rs".to_string());
        file.add_entry(DiffEntry {
            line:       10,
            analyzer:   "test".to_string(),
            preview:    ChangePreview {
                original:    "old".to_string(),
                modified:    "new".to_string(),
                description: "desc".to_string()
            },
            suggestion: Suggestion {
                edit:   TextEdit::default(),
                import: None
            }
        });
        let rendered = render_file_block(&file, false);
        assert!(rendered.line_count() > 5);
    }

    #[test]
    fn test_render_file_block_with_import() {
        let mut file = FileDiff::new("test.rs".to_string());
        file.add_entry(DiffEntry {
            line:       10,
            analyzer:   "path_import".to_string(),
            preview:    ChangePreview {
                original:    "std::fs::read()".to_string(),
                modified:    "read()".to_string(),
                description: "Use import".to_string()
            },
            suggestion: Suggestion {
                edit:   TextEdit::default(),
                import: Some(ImportEdit {
                    offset:    0,
                    statement: "use std::fs::read;".to_string()
                })
            }
        });
        let rendered = render_file_block(&file, false);
        assert!(rendered.lines.iter().any(|l| l.contains("Imports")));
    }

    #[test]
    fn test_render_file_block_multiple_analyzers() {
        let mut file = FileDiff::new("test.rs".to_string());
        file.add_entry(DiffEntry {
            line:       10,
            analyzer:   "analyzer1".to_string(),
            preview:    ChangePreview {
                original:    "old1".to_string(),
                modified:    "new1".to_string(),
                description: "desc1".to_string()
            },
            suggestion: Suggestion {
                edit:   TextEdit::default(),
                import: None
            }
        });
        file.add_entry(DiffEntry {
            line:       20,
            analyzer:   "analyzer2".to_string(),
            preview:    ChangePreview {
                original:    "old2".to_string(),
                modified:    "new2".to_string(),
                description: "desc2".to_string()
            },
            suggestion: Suggestion {
                edit:   TextEdit::default(),
                import: None
            }
        });
        let rendered = render_file_block(&file, false);
        assert!(rendered.lines.iter().any(|l| l.contains("analyzer1")));
        assert!(rendered.lines.iter().any(|l| l.contains("analyzer2")));
    }

    #[test]
    fn test_render_respects_capacity() {
        let file = FileDiff::new("test.rs".to_string());
        let rendered = render_file_block(&file, false);
        assert!(rendered.lines.capacity() >= ESTIMATED_LINES_PER_FILE);
    }

    #[test]
    fn test_render_file_block_with_color_emits_ansi_codes() {
        let mut file = FileDiff::new("color.rs".to_string());
        file.add_entry(make_entry_with_import(
            "path_import",
            10,
            "use std::fs::read;"
        ));
        let rendered = render_file_block(&file, true);
        let header = lines_containing(&rendered, "File: color.rs");
        assert_eq!(header.len(), 1, "expected exactly one header line");
        assert!(
            header[0].contains("\u{1b}[36m"),
            "header is not cyan: {}",
            header[0]
        );
        assert!(
            header[0].contains("\u{1b}[1m"),
            "header is not bold: {}",
            header[0]
        );
        let imports = lines_containing(&rendered, "+    use std::fs::read;");
        assert_eq!(imports.len(), 1, "expected exactly one import line");
        assert!(
            imports[0].contains("\u{1b}[32m"),
            "import is not green: {}",
            imports[0]
        );
        let analyzer = lines_containing(&rendered, "path_import (1 issues)");
        assert_eq!(analyzer.len(), 1, "expected exactly one analyzer line");
        assert!(
            analyzer[0].contains("\u{1b}[32m"),
            "analyzer is not green: {}",
            analyzer[0]
        );
        let line_header = lines_containing(&rendered, "Line 10");
        assert_eq!(line_header.len(), 1, "expected exactly one line header");
        assert!(
            line_header[0].contains("\u{1b}[36m"),
            "line header is not cyan: {}",
            line_header[0]
        );
        let removed = lines_containing(&rendered, "-    old code");
        assert_eq!(removed.len(), 1, "expected exactly one removed line");
        assert!(
            removed[0].contains("\u{1b}[31m"),
            "removed line is not red: {}",
            removed[0]
        );
        let added = lines_containing(&rendered, "+    new code");
        assert_eq!(added.len(), 1, "expected exactly one added line");
        assert!(
            added[0].contains("\u{1b}[32m"),
            "added line is not green: {}",
            added[0]
        );
        let separators = lines_containing(&rendered, "\u{2500}");
        assert_eq!(separators.len(), 1, "expected exactly one header separator");
        assert!(
            separators[0].contains("\u{1b}[2m"),
            "separator is not dimmed: {}",
            separators[0]
        );
        let footer = lines_containing(&rendered, "\u{2550}");
        assert_eq!(footer.len(), 1, "expected exactly one footer separator");
        assert!(
            footer[0].contains("\u{1b}[2m"),
            "footer is not dimmed: {}",
            footer[0]
        );
    }

    #[test]
    fn test_render_file_block_skips_empty_lines_analyzer_section() {
        let mut file = FileDiff::new("empty.rs".to_string());
        file.add_entry(make_entry("empty_lines", 42));
        let rendered = render_file_block(&file, false);
        assert!(
            !rendered
                .lines
                .iter()
                .any(|line| line.contains("empty_lines (")),
            "empty_lines analyzer must not produce an analyzer section"
        );
        assert!(
            rendered
                .lines
                .iter()
                .any(|line| line.contains("Note: 1 empty line will be removed")),
            "missing empty lines note in {:?}",
            rendered.lines
        );
    }

    #[test]
    fn test_render_empty_lines_note_reports_single_line() {
        let mut file = FileDiff::new("single.rs".to_string());
        file.add_entry(make_entry("empty_lines", 42));
        let rendered = render_file_block(&file, false);
        let notes = lines_containing(&rendered, "empty line");
        assert_eq!(notes.len(), 1, "expected exactly one note line");
        assert_eq!(
            notes[0], "Note: 1 empty line will be removed from lines: 42",
            "unexpected note content"
        );
    }

    #[test]
    fn test_render_empty_lines_note_wraps_long_list() {
        let mut file = FileDiff::new("wrap.rs".to_string());
        file.add_entry(make_entry("empty_lines", 10));
        file.add_entry(make_entry("empty_lines", 20));
        file.add_entry(make_entry("empty_lines", 30));
        let rendered = render_file_block(&file, false);
        let notes = lines_containing(&rendered, "empty lines");
        assert_eq!(notes.len(), 1, "expected exactly one note header");
        assert_eq!(
            notes[0], "Note: 3 empty lines will be removed from lines: 10",
            "unexpected note header"
        );
        assert!(
            rendered.lines.iter().any(|line| line == " 20, 30"),
            "expected wrapped continuation line in {:?}",
            rendered.lines
        );
    }

    #[test]
    fn test_render_empty_lines_note_with_color() {
        let mut file = FileDiff::new("color_note.rs".to_string());
        file.add_entry(make_entry("empty_lines", 42));
        let rendered = render_file_block(&file, true);
        let notes = lines_containing(&rendered, "empty line");
        assert_eq!(notes.len(), 1, "expected exactly one note line");
        assert!(
            notes[0].contains("\u{1b}[2m"),
            "note is not dimmed: {}",
            notes[0]
        );
        assert!(
            notes[0].contains("\u{1b}[3m"),
            "note is not italic: {}",
            notes[0]
        );
    }

    #[test]
    fn test_render_empty_lines_note_wraps_long_list_with_color() {
        let mut file = FileDiff::new("color_wrap.rs".to_string());
        file.add_entry(make_entry("empty_lines", 10));
        file.add_entry(make_entry("empty_lines", 20));
        let rendered = render_file_block(&file, true);
        let headers = lines_containing(&rendered, "empty lines");
        assert_eq!(headers.len(), 1, "expected exactly one note header");
        assert!(
            headers[0].contains("\u{1b}[2m"),
            "wrapped note is not dimmed: {}",
            headers[0]
        );
        let continuation = lines_containing(&rendered, " 20");
        assert_eq!(
            continuation.len(),
            1,
            "expected exactly one continuation line"
        );
        assert!(
            continuation[0].contains("\u{1b}[2m"),
            "continuation is not dimmed: {}",
            continuation[0]
        );
    }

    #[test]
    fn test_render_file_block_groups_consecutive_entries_of_same_analyzer() {
        let mut file = FileDiff::new("same.rs".to_string());
        file.add_entry(make_entry("inline_comments", 5));
        file.add_entry(make_entry("inline_comments", 9));
        let rendered = render_file_block(&file, false);
        let headers = lines_containing(&rendered, "inline_comments (2 issues)");
        assert_eq!(headers.len(), 1, "expected exactly one analyzer header");
        assert!(
            rendered.lines.iter().any(|line| line == "Line 5"),
            "missing first issue in {:?}",
            rendered.lines
        );
        assert!(
            rendered.lines.iter().any(|line| line == "Line 9"),
            "missing second issue in {:?}",
            rendered.lines
        );
    }

    #[test]
    fn test_render_file_block_without_empty_lines_has_no_note() {
        let mut file = FileDiff::new("plain.rs".to_string());
        file.add_entry(make_entry("inline_comments", 7));
        let rendered = render_file_block(&file, false);
        assert!(
            !rendered.lines.iter().any(|line| line.starts_with("Note:")),
            "unexpected empty lines note in {:?}",
            rendered.lines
        );
        assert!(
            rendered
                .lines
                .iter()
                .any(|line| line == "inline_comments (1 issues)"),
            "missing analyzer section in {:?}",
            rendered.lines
        );
    }

    #[test]
    fn test_render_file_block_empty_path_keeps_minimum_width() {
        let file = FileDiff::new(String::new());
        let rendered = render_file_block(&file, false);
        assert_eq!(rendered.width, RenderedFile::MIN_WIDTH, "unexpected width");
        assert_eq!(rendered.lines[0], "File: ", "unexpected header");
    }
}
