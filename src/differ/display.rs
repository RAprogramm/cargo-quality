// SPDX-FileCopyrightText: 2025 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Professional responsive diff display with grid layout.
//!
//! This module provides a sophisticated diff visualization system that adapts
//! to terminal width, offering newspaper-style column layouts for optimal
//! screen space utilization. Features include intelligent import grouping,
//! ANSI-aware text measurement, and zero-allocation rendering paths.
//!
//! # Architecture
//!
//! The display system is organized into specialized modules:
//!
//! - `types` - Core data structures for rendered output
//! - `formatting` - Text padding and width calculation
//! - `grouping` - Import deduplication and intelligent grouping
//! - `grid` - Responsive column layout calculations
//! - `render` - File diff block rendering
//!
//! # Performance
//!
//! - Pre-allocated vectors with estimated capacities
//! - Single-pass width calculations
//! - ANSI-aware measurements using `console` crate
//! - Minimal string allocations
//! - Zero-cost abstractions for layout logic
//!
//! # Examples
//!
//! ```no_run
//! use cargo_quality::differ::{DiffResult, display::show_full};
//!
//! let result = DiffResult::new();
//! show_full(&result, false);
//! ```

pub mod formatting;
pub mod grid;
pub mod grouping;
pub mod render;
pub mod types;

// Re-export key types and functions for public API
use std::{
    collections::HashMap,
    io::{self, BufWriter, Write}
};

use masterror::AppResult;
use owo_colors::OwoColorize;
use terminal_size::{Width, terminal_size};

pub use self::{
    grid::{calculate_columns, render_grid},
    render::render_file_block
};
use super::types::{DiffEntry, DiffResult, FileDiff};
use crate::error::IoError;

/// Displays diff in summary mode with brief statistics.
///
/// Shows a compact overview of changes grouped by file and analyzer,
/// providing quick insight into the scope of modifications without
/// showing detailed line-by-line changes.
///
/// # Output Format
///
/// ```text
/// DIFF SUMMARY
///
/// file1.rs:
///   analyzer1: 3 issues
///   analyzer2: 1 issue
///
/// file2.rs:
///   analyzer1: 2 issues
///
/// Total: 6 changes in 2 files
/// ```
///
/// # Arguments
///
/// * `result` - Diff results to display
///
/// # Examples
///
/// ```no_run
/// use cargo_quality::differ::{DiffResult, display::show_summary};
///
/// let result = DiffResult::new();
/// show_summary(&result, false);
/// ```
pub fn show_summary(result: &DiffResult, color: bool) {
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    write_summary(&mut out, result, color).ok();
    out.flush().ok();
}

/// Writes the diff summary into the given writer.
///
/// # Arguments
///
/// * `out` - Destination writer
/// * `result` - Diff results to render
/// * `color` - Enable colored output
///
/// # Returns
///
/// `io::Result<()>` - Ok when every line was written
fn write_summary(out: &mut impl Write, result: &DiffResult, color: bool) -> io::Result<()> {
    if color {
        writeln!(out, "\n{}\n", "DIFF SUMMARY".bold())?;
    } else {
        out.write_all(b"\nDIFF SUMMARY\n\n")?;
    }
    for file in &result.files {
        if color {
            writeln!(out, "{}:", file.path.cyan().bold())?;
        } else {
            writeln!(out, "{}:", file.path)?;
        }
        let mut analyzer_counts = HashMap::new();
        for entry in &file.entries {
            *analyzer_counts.entry(&entry.analyzer).or_insert(0) += 1;
        }
        for (analyzer, count) in analyzer_counts {
            let noun = if count == 1 { "issue" } else { "issues" };
            if color {
                writeln!(
                    out,
                    "  {analyzer}: {count} {noun}",
                    analyzer = analyzer.green()
                )?;
            } else {
                writeln!(out, "  {analyzer}: {count} {noun}")?;
            }
        }
        out.write_all(b"\n")?;
    }
    write_totals(out, result, color)
}

/// Writes the closing totals line shared by the summary and full views.
///
/// # Arguments
///
/// * `out` - Destination writer
/// * `result` - Diff results to summarize
/// * `color` - Enable colored output
///
/// # Returns
///
/// `io::Result<()>` - Ok when the line was written
fn write_totals(out: &mut impl Write, result: &DiffResult, color: bool) -> io::Result<()> {
    let summary = format!(
        "Total: {} changes in {} files",
        result.total_changes(),
        result.total_files()
    );
    if color {
        writeln!(out, "{}", summary.yellow().bold())
    } else {
        writeln!(out, "{}", summary)
    }
}

/// Displays full responsive diff output with adaptive grid layout.
///
/// Automatically arranges file diffs in newspaper-style columns based on
/// terminal width. On narrow terminals, displays one file per row. On wider
/// terminals, arranges multiple files side-by-side for efficient space usage.
///
/// # Layout Modes
///
/// - **Narrow** (< 100 chars): Single column, vertical stacking
/// - **Medium** (100-200 chars): 2 columns side-by-side
/// - **Wide** (> 200 chars): 3+ columns based on content width
///
/// # Arguments
///
/// * `result` - Diff results to display
///
/// # Performance
///
/// - Pre-renders all files once
/// - Calculates optimal column count based on terminal width
/// - Uses ANSI-aware padding for perfect alignment
/// - Minimal allocations during grid rendering
///
/// # Examples
///
/// ```no_run
/// use cargo_quality::differ::{DiffResult, display::show_full};
///
/// let result = DiffResult::new();
/// show_full(&result, false);
/// ```
pub fn show_full(result: &DiffResult, color: bool) {
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    if color {
        writeln!(out, "\n{}\n", "DIFF OUTPUT".bold()).ok();
    } else {
        out.write_all(b"\nDIFF OUTPUT\n\n").ok();
    }
    let term_width = terminal_size()
        .map(|(Width(w), _)| w as usize)
        .unwrap_or(80);
    let rendered: Vec<_> = result
        .files
        .iter()
        .map(|f| render_file_block(f, color))
        .collect();
    let columns = calculate_columns(&rendered, term_width);
    if columns > 1 {
        let layout_info = format!(
            "Layout: {} columns (terminal width: {})",
            columns, term_width
        );
        if color {
            writeln!(out, "{}\n", layout_info.dimmed()).ok();
        } else {
            writeln!(out, "{}\n", layout_info).ok();
        }
    }
    out.flush().ok();
    render_grid(&rendered, columns);
    write_totals(&mut out, result, color).ok();
    out.flush().ok();
}

/// Displays interactive diff with user prompts for selective application.
///
/// Presents each change individually and asks for user confirmation before
/// applying. Supports batch operations (apply all, quit) for efficiency.
///
/// # Commands
///
/// - `y` / `yes` - Apply this change
/// - `n` / `no` - Skip this change
/// - `a` / `all` - Apply all remaining changes
/// - `q` / `quit` - Exit without processing remaining changes
///
/// # Arguments
///
/// * `result` - Diff results to display
///
/// # Returns
///
/// `AppResult<DiffResult>` - Selected entries grouped by file, or error
///
/// # Errors
///
/// Returns error if I/O operations fail during user input reading.
///
/// # Examples
///
/// ```no_run
/// use cargo_quality::differ::{DiffResult, display::show_interactive};
///
/// let result = DiffResult::new();
/// let selected = show_interactive(&result, false).unwrap();
/// println!("Selected {} changes", selected.total_changes());
/// ```
pub fn show_interactive(result: &DiffResult, color: bool) -> AppResult<DiffResult> {
    let mut selected = DiffResult::new();
    let mut apply_all = false;
    let stdout = io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    if color {
        writeln!(out, "\n{}\n", "INTERACTIVE DIFF".bold()).map_err(IoError::from)?;
        writeln!(out, "{}", "Commands: y=yes, n=no, a=all, q=quit\n".dimmed())
            .map_err(IoError::from)?;
    } else {
        out.write_all(b"\nINTERACTIVE DIFF\n\nCommands: y=yes, n=no, a=all, q=quit\n\n")
            .map_err(IoError::from)?;
    }
    for file in &result.files {
        if color {
            writeln!(out, "{}", format!("File: {}", file.path).cyan().bold())
                .map_err(IoError::from)?;
        } else {
            writeln!(out, "File: {}", file.path).map_err(IoError::from)?;
        }
        out.write_all(b"\n").map_err(IoError::from)?;
        let mut file_selected = FileDiff::new(file.path.clone());
        for (idx, entry) in file.entries.iter().enumerate() {
            write_entry(&mut out, idx, file.entries.len(), entry, color).map_err(IoError::from)?;
            if apply_all {
                file_selected.add_entry(entry.clone());
                continue;
            }
            write!(out, "{}", "Apply this fix? [y/n/a/q]: ".bold()).map_err(IoError::from)?;
            out.flush().map_err(IoError::from)?;
            let mut input = String::new();
            io::stdin().read_line(&mut input).map_err(IoError::from)?;
            match input.trim().to_lowercase().as_str() {
                "y" | "yes" => {
                    file_selected.add_entry(entry.clone());
                    writeln!(out, "{}", "Applied".green()).map_err(IoError::from)?;
                }
                "n" | "no" => {
                    writeln!(out, "{}", "Skipped".yellow()).map_err(IoError::from)?;
                }
                "a" | "all" => {
                    apply_all = true;
                    file_selected.add_entry(entry.clone());
                    writeln!(out, "{}", "Applying all remaining changes".green().bold())
                        .map_err(IoError::from)?;
                }
                "q" | "quit" => {
                    writeln!(out, "{}", "Quit".red()).map_err(IoError::from)?;
                    selected.add_file(file_selected);
                    write_selected_total(&mut out, &selected).map_err(IoError::from)?;
                    out.flush().map_err(IoError::from)?;
                    return Ok(selected);
                }
                _ => {
                    writeln!(out, "{}", "Invalid input, skipping".red()).map_err(IoError::from)?;
                }
            }
            out.write_all(b"\n").map_err(IoError::from)?;
        }
        selected.add_file(file_selected);
    }
    write_selected_total(&mut out, &selected).map_err(IoError::from)?;
    out.flush().map_err(IoError::from)?;
    Ok(selected)
}

/// Writes one interactive diff entry block.
///
/// # Arguments
///
/// * `out` - Destination writer
/// * `idx` - Zero-based entry index within the file
/// * `total` - Total entries in the file
/// * `entry` - Entry to render
/// * `color` - Enable colored output
///
/// # Returns
///
/// `io::Result<()>` - Ok when every line was written
fn write_entry(
    out: &mut impl Write,
    idx: usize,
    total: usize,
    entry: &DiffEntry,
    color: bool
) -> io::Result<()> {
    if color {
        let index = format_args!("[{}/{}]", idx + 1, total);
        let analyzer = &entry.analyzer;
        writeln!(
            out,
            "{index} {analyzer}",
            index = index.yellow(),
            analyzer = analyzer.green()
        )?;
        writeln!(
            out,
            "{line}",
            line = format_args!("Line {}:", entry.line).dimmed()
        )?;
        writeln!(
            out,
            "- {original}",
            original = format_args!("- {}", entry.preview.original).red()
        )?;
        if let Some(import) = &entry.suggestion.import {
            writeln!(
                out,
                "+ {import}",
                import = format_args!("+ {}", import.statement).green()
            )?;
        }
        writeln!(
            out,
            "+ {modified}",
            modified = format_args!("+ {}", entry.preview.modified).green()
        )?;
    } else {
        writeln!(
            out,
            "{index} {analyzer}",
            index = format_args!("[{}/{}]", idx + 1, total),
            analyzer = entry.analyzer
        )?;
        writeln!(out, "Line {line}:", line = entry.line)?;
        writeln!(out, "- {original}", original = entry.preview.original)?;
        if let Some(import) = &entry.suggestion.import {
            writeln!(out, "+ {import}", import = import.statement)?;
        }
        writeln!(out, "+ {modified}", modified = entry.preview.modified)?;
    }
    out.write_all(b"\n")
}

/// Writes the closing "selected changes" line of the interactive flow.
///
/// # Arguments
///
/// * `out` - Destination writer
/// * `selected` - Accumulated selection to report
///
/// # Returns
///
/// `io::Result<()>` - Ok when the line was written
fn write_selected_total(out: &mut impl Write, selected: &DiffResult) -> io::Result<()> {
    writeln!(
        out,
        "\n{}",
        format!(
            "Selected {} changes for application",
            selected.total_changes()
        )
        .yellow()
        .bold()
    )
}

#[cfg(test)]
mod tests {
    use std::{
        env,
        fs::File,
        process::{Command, Output, Stdio}
    };

    use super::*;
    use crate::{
        analyzer::{ImportEdit, Suggestion, TextEdit},
        differ::types::{ChangePreview, DiffEntry}
    };

    /// Environment variable marking a process as an interactive child.
    const INTERACTIVE_CHILD_ENV: &str = "CARGO_QUALITY_TEST_INTERACTIVE_CHILD";

    /// Writer that fails every write, used to exercise error propagation paths.
    struct FailingWriter;

    impl Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("write failed"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::other("flush failed"))
        }
    }

    /// Writer that fails once the accumulated output contains a marker.
    ///
    /// The failure is raised by the write that introduces the marker, which
    /// pins the error to the exact statement that produced the marker.
    struct MarkerFailingWriter {
        marker: Vec<u8>,
        buffer: Vec<u8>
    }

    impl MarkerFailingWriter {
        /// Creates a writer that fails once the marker appears in the output.
        ///
        /// # Arguments
        ///
        /// * `marker` - Byte sequence that triggers the failure
        ///
        /// # Returns
        ///
        /// Writer primed with the marker
        fn new(marker: &str) -> Self {
            Self {
                marker: marker.as_bytes().to_vec(),
                buffer: Vec::new()
            }
        }
    }

    impl Write for MarkerFailingWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.buffer.extend_from_slice(buf);
            let reached = !self.marker.is_empty()
                && self
                    .buffer
                    .windows(self.marker.len())
                    .any(|window| window == self.marker.as_slice());
            if reached {
                return Err(io::Error::other("marker reached"));
            }
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Writer that fails on an exact payload once a marker was already written.
    struct PayloadFailingWriter {
        marker:  Vec<u8>,
        payload: Vec<u8>,
        buffer:  Vec<u8>
    }

    impl PayloadFailingWriter {
        /// Creates a writer that fails on an exact payload after a marker.
        ///
        /// # Arguments
        ///
        /// * `marker` - Byte sequence that has to appear before the failure
        /// * `payload` - Byte sequence that triggers the failure
        ///
        /// # Returns
        ///
        /// Writer primed with the marker and the payload
        fn new(marker: &str, payload: &[u8]) -> Self {
            Self {
                marker:  marker.as_bytes().to_vec(),
                payload: payload.to_vec(),
                buffer:  Vec::new()
            }
        }
    }

    impl Write for PayloadFailingWriter {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let marker_seen = !self.marker.is_empty()
                && self
                    .buffer
                    .windows(self.marker.len())
                    .any(|window| window == self.marker.as_slice());
            if buf == self.payload.as_slice() && marker_seen {
                return Err(io::Error::other("payload reached"));
            }
            self.buffer.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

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

    /// Builds a diff result holding a single file with the given entries.
    ///
    /// # Arguments
    ///
    /// * `path` - Path of the file the entries belong to
    /// * `entries` - Entries attached to the file
    ///
    /// # Returns
    ///
    /// Diff result ready to be rendered
    fn make_result(path: &str, entries: Vec<DiffEntry>) -> DiffResult {
        let mut result = DiffResult::new();
        let mut file = FileDiff::new(path.to_string());
        for entry in entries {
            file.add_entry(entry);
        }
        result.add_file(file);
        result
    }

    /// Returns the libtest path of a test that lives in this module.
    ///
    /// # Arguments
    ///
    /// * `test_name` - Name of the test function
    ///
    /// # Returns
    ///
    /// Test path accepted by the libtest `--exact` filter
    fn harness_test_path(test_name: &str) -> String {
        let module = module_path!();
        let prefix = format!("{}::", env!("CARGO_CRATE_NAME"));
        let trimmed = module.strip_prefix(prefix.as_str()).unwrap_or(module);
        format!("{}::{}", trimmed, test_name)
    }

    /// Reports whether the current process is the spawned interactive child.
    ///
    /// # Returns
    ///
    /// `true` when the process was spawned by an interactive test
    fn is_interactive_child() -> bool {
        env::var(INTERACTIVE_CHILD_ENV).is_ok()
    }

    /// Spawns the current test binary to run the interactive flow with a
    /// script.
    ///
    /// The child receives the scripted answers on its standard input, so the
    /// interactive flow runs against a deterministic input instead of the
    /// terminal attached to the test runner.
    ///
    /// # Arguments
    ///
    /// * `test_name` - Name of the test that spawns the child
    /// * `script` - Bytes written to the child's standard input
    ///
    /// # Returns
    ///
    /// Captured output of the child process
    fn spawn_interactive_child(test_name: &str, script: &[u8]) -> Output {
        let exe = env::current_exe().expect("the test binary path is available");
        let mut child = Command::new(exe)
            .arg("--exact")
            .arg(harness_test_path(test_name))
            .arg("--nocapture")
            .arg("--test-threads=1")
            .env(INTERACTIVE_CHILD_ENV, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the test binary is spawned");
        {
            let mut stdin = child.stdin.take().expect("the child stdin is piped");
            stdin
                .write_all(script)
                .expect("the input script is written");
        }
        child
            .wait_with_output()
            .expect("the child output is collected")
    }

    /// Spawns the current test binary with a custom standard input.
    ///
    /// # Arguments
    ///
    /// * `test_name` - Name of the test that spawns the child
    /// * `stdin` - File used as the standard input of the child
    ///
    /// # Returns
    ///
    /// Captured output of the child process
    fn spawn_interactive_child_with_stdin(test_name: &str, stdin: File) -> Output {
        let exe = env::current_exe().expect("the test binary path is available");
        let child = Command::new(exe)
            .arg("--exact")
            .arg(harness_test_path(test_name))
            .arg("--nocapture")
            .arg("--test-threads=1")
            .env(INTERACTIVE_CHILD_ENV, "1")
            .stdin(Stdio::from(stdin))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the test binary is spawned");
        child
            .wait_with_output()
            .expect("the child output is collected")
    }

    /// Runs the interactive flow and validates the produced selection.
    ///
    /// # Arguments
    ///
    /// * `result` - Diff result offered to the interactive flow
    /// * `color` - Whether colored output is requested
    /// * `expected_changes` - Number of changes expected in the selection
    /// * `expected_files` - Number of files expected in the selection
    fn assert_interactive_selection(
        result: &DiffResult,
        color: bool,
        expected_changes: usize,
        expected_files: usize
    ) {
        let selected = show_interactive(result, color).expect("the interactive diff succeeds");
        assert_eq!(
            selected.total_changes(),
            expected_changes,
            "unexpected number of selected changes"
        );
        assert_eq!(
            selected.total_files(),
            expected_files,
            "unexpected number of selected files"
        );
    }

    /// Runs the scenario that accepts, skips and bulk-applies changes.
    ///
    /// # Arguments
    ///
    /// * `color` - Whether colored output is requested
    fn run_apply_scenario(color: bool) {
        let result = make_result(
            "apply.rs",
            vec![
                make_entry_with_import("path_import", 1, "use std::fs::read;"),
                make_entry("inline_comments", 2),
                make_entry("format_args", 3),
                make_entry("empty_lines", 4),
                make_entry("path_import", 5),
            ]
        );
        assert_interactive_selection(&result, color, 3, 1);
    }

    /// Runs the scenario that uses the long command aliases.
    ///
    /// # Arguments
    ///
    /// * `color` - Whether colored output is requested
    fn run_alias_scenario(color: bool) {
        let result = make_result(
            "alias.rs",
            vec![
                make_entry_with_import("path_import", 1, "use std::fs::read;"),
                make_entry("inline_comments", 2),
                make_entry("format_args", 3),
            ]
        );
        assert_interactive_selection(&result, color, 2, 1);
    }

    /// Runs the scenario that quits before any change is accepted.
    ///
    /// # Arguments
    ///
    /// * `color` - Whether colored output is requested
    fn run_quit_scenario(color: bool) {
        let result = make_result(
            "quit.rs",
            vec![
                make_entry("inline_comments", 1),
                make_entry("format_args", 2),
                make_entry("path_import", 3),
            ]
        );
        assert_interactive_selection(&result, color, 0, 0);
    }

    #[test]
    fn test_show_summary_empty() {
        let result = DiffResult::new();
        show_summary(&result, false);
    }

    #[test]
    fn test_show_full_empty() {
        let result = DiffResult::new();
        show_full(&result, false);
    }

    #[test]
    fn test_show_summary_with_data() {
        let mut result = DiffResult::new();
        let mut file = FileDiff::new("test.rs".to_string());
        file.add_entry(DiffEntry {
            line:       1,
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
        result.add_file(file);
        show_summary(&result, false);
    }

    #[test]
    fn test_show_full_with_data() {
        let mut result = DiffResult::new();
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
        result.add_file(file);
        show_full(&result, false);
    }

    #[test]
    fn test_show_summary_with_color() {
        let result = make_result("color.rs", vec![make_entry("test", 1)]);
        show_summary(&result, true);
    }

    #[test]
    fn test_show_full_with_color() {
        let result = make_result("color.rs", vec![make_entry("test", 1)]);
        show_full(&result, true);
    }

    #[test]
    fn test_write_summary_without_files() {
        let mut out = Vec::new();
        let result = DiffResult::new();
        write_summary(&mut out, &result, false).expect("the output is written");
        assert_eq!(
            String::from_utf8(out).expect("the output is valid utf8"),
            "\nDIFF SUMMARY\n\nTotal: 0 changes in 0 files\n"
        );
    }

    #[test]
    fn test_write_summary_uses_singular_noun_for_single_issue() {
        let mut out = Vec::new();
        let result = make_result("src/main.rs", vec![make_entry("alpha", 1)]);
        write_summary(&mut out, &result, false).expect("the output is written");
        assert_eq!(
            String::from_utf8(out).expect("the output is valid utf8"),
            "\nDIFF SUMMARY\n\nsrc/main.rs:\n  alpha: 1 issue\n\nTotal: 1 changes in 1 files\n"
        );
    }

    #[test]
    fn test_write_summary_uses_plural_noun_for_multiple_issues() {
        let mut out = Vec::new();
        let result = make_result(
            "src/main.rs",
            vec![make_entry("alpha", 1), make_entry("alpha", 2)]
        );
        write_summary(&mut out, &result, false).expect("the output is written");
        assert_eq!(
            String::from_utf8(out).expect("the output is valid utf8"),
            "\nDIFF SUMMARY\n\nsrc/main.rs:\n  alpha: 2 issues\n\nTotal: 2 changes in 1 files\n"
        );
    }

    #[test]
    fn test_write_summary_groups_entries_by_analyzer() {
        let mut out = Vec::new();
        let result = make_result(
            "src/main.rs",
            vec![
                make_entry("alpha", 1),
                make_entry("beta", 2),
                make_entry("alpha", 3),
            ]
        );
        write_summary(&mut out, &result, false).expect("the output is written");
        let text = String::from_utf8(out).expect("the output is valid utf8");
        assert!(
            text.contains("src/main.rs:"),
            "missing file header in {text}"
        );
        assert!(
            text.contains("  alpha: 2 issues"),
            "missing alpha group in {text}"
        );
        assert!(
            text.contains("  beta: 1 issue"),
            "missing beta group in {text}"
        );
        assert!(
            text.contains("Total: 3 changes in 1 files"),
            "missing totals in {text}"
        );
    }

    #[test]
    fn test_write_summary_with_color_emits_ansi_codes() {
        let mut out = Vec::new();
        let result = make_result(
            "src/main.rs",
            vec![make_entry("alpha", 1), make_entry("beta", 2)]
        );
        write_summary(&mut out, &result, true).expect("the output is written");
        let text = String::from_utf8(out).expect("the output is valid utf8");
        assert!(text.contains("DIFF SUMMARY"), "missing header in {text}");
        assert!(
            text.contains("\u{1b}[36m"),
            "file path is not cyan in {text}"
        );
        assert!(
            text.contains("\u{1b}[32m"),
            "analyzer name is not green in {text}"
        );
        assert!(text.contains("\u{1b}[1m"), "header is not bold in {text}");
        assert!(text.contains("alpha"), "missing alpha group in {text}");
        assert!(text.contains("beta"), "missing beta group in {text}");
        assert!(
            text.contains(": 1 issue"),
            "missing issue counter in {text}"
        );
    }

    #[test]
    fn test_write_summary_propagates_write_error() {
        let mut out = FailingWriter;
        let result = make_result("src/main.rs", vec![make_entry("alpha", 1)]);
        let error = write_summary(&mut out, &result, false)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_failing_writer_reports_flush_error() {
        let mut out = FailingWriter;
        let error = out
            .flush()
            .expect_err("a failing writer must reject flushes");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_marker_writers_flush_successfully() {
        let mut marker = MarkerFailingWriter::new("alpha");
        marker.flush().expect("the marker writer flushes");
        let mut payload = PayloadFailingWriter::new(": 1 issue\n", b"\n");
        payload.flush().expect("the payload writer flushes");
    }

    #[test]
    fn test_write_summary_propagates_color_header_error() {
        let mut out = MarkerFailingWriter::new("DIFF SUMMARY");
        let result = DiffResult::new();
        let error = write_summary(&mut out, &result, true)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_summary_propagates_color_path_error() {
        let mut out = MarkerFailingWriter::new("src/main.rs");
        let result = make_result("src/main.rs", vec![make_entry("alpha", 1)]);
        let error = write_summary(&mut out, &result, true)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_summary_propagates_plain_path_error() {
        let mut out = MarkerFailingWriter::new("src/main.rs");
        let result = make_result("src/main.rs", vec![make_entry("alpha", 1)]);
        let error = write_summary(&mut out, &result, false)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_summary_propagates_color_analyzer_error() {
        let mut out = MarkerFailingWriter::new("alpha");
        let result = make_result("src/main.rs", vec![make_entry("alpha", 1)]);
        let error = write_summary(&mut out, &result, true)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_summary_propagates_plain_analyzer_error() {
        let mut out = MarkerFailingWriter::new("alpha");
        let result = make_result("src/main.rs", vec![make_entry("alpha", 1)]);
        let error = write_summary(&mut out, &result, false)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_summary_propagates_separator_error() {
        let mut out = PayloadFailingWriter::new(": 1 issue\n", b"\n");
        let result = make_result("src/main.rs", vec![make_entry("alpha", 1)]);
        let error = write_summary(&mut out, &result, false)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_summary_propagates_color_separator_error() {
        let mut out = PayloadFailingWriter::new(": 1 issue\n", b"\n");
        let result = make_result("src/main.rs", vec![make_entry("alpha", 1)]);
        let error = write_summary(&mut out, &result, true)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_totals_without_color() {
        let mut out = Vec::new();
        let result = make_result("src/main.rs", vec![make_entry("alpha", 1)]);
        write_totals(&mut out, &result, false).expect("the output is written");
        assert_eq!(
            String::from_utf8(out).expect("the output is valid utf8"),
            "Total: 1 changes in 1 files\n"
        );
    }

    #[test]
    fn test_write_totals_with_color_emits_ansi_codes() {
        let mut out = Vec::new();
        let result = make_result("src/main.rs", vec![make_entry("alpha", 1)]);
        write_totals(&mut out, &result, true).expect("the output is written");
        let text = String::from_utf8(out).expect("the output is valid utf8");
        assert!(
            text.contains("Total: 1 changes in 1 files"),
            "missing totals in {text}"
        );
        assert!(
            text.contains("\u{1b}[33m"),
            "totals are not yellow in {text}"
        );
        assert!(text.contains("\u{1b}[1m"), "totals are not bold in {text}");
    }

    #[test]
    fn test_write_totals_propagates_write_error() {
        let mut out = FailingWriter;
        let result = DiffResult::new();
        let error = write_totals(&mut out, &result, false)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_entry_without_import() {
        let mut out = Vec::new();
        let entry = make_entry("alpha", 10);
        write_entry(&mut out, 0, 2, &entry, false).expect("the output is written");
        assert_eq!(
            String::from_utf8(out).expect("the output is valid utf8"),
            "[1/2] alpha\nLine 10:\n- old code\n+ new code\n\n"
        );
    }

    #[test]
    fn test_write_entry_with_import() {
        let mut out = Vec::new();
        let entry = make_entry_with_import("path_import", 7, "use std::fs::read;");
        write_entry(&mut out, 1, 3, &entry, false).expect("the output is written");
        assert_eq!(
            String::from_utf8(out).expect("the output is valid utf8"),
            "[2/3] path_import\nLine 7:\n- old code\n+ use std::fs::read;\n+ new code\n\n"
        );
    }

    #[test]
    fn test_write_entry_with_color_emits_ansi_codes() {
        let mut out = Vec::new();
        let entry = make_entry_with_import("path_import", 7, "use std::fs::read;");
        write_entry(&mut out, 1, 3, &entry, true).expect("the output is written");
        let text = String::from_utf8(out).expect("the output is valid utf8");
        assert!(text.contains("[2/3]"), "missing index line in {text}");
        assert!(text.contains("path_import"), "missing analyzer in {text}");
        assert!(text.contains("Line 7:"), "missing line header in {text}");
        assert!(
            text.contains("- old code"),
            "missing removed line in {text}"
        );
        assert!(
            text.contains("+ use std::fs::read;"),
            "missing import line in {text}"
        );
        assert!(text.contains("+ new code"), "missing added line in {text}");
        assert!(text.contains("\u{1b}[33m"), "index is not yellow in {text}");
        assert!(
            text.contains("\u{1b}[32m"),
            "analyzer is not green in {text}"
        );
        assert!(
            text.contains("\u{1b}[2m"),
            "line header is not dimmed in {text}"
        );
        assert!(
            text.contains("\u{1b}[31m"),
            "removed line is not red in {text}"
        );
    }

    #[test]
    fn test_write_entry_propagates_write_error() {
        let mut out = FailingWriter;
        let entry = make_entry("alpha", 10);
        let error = write_entry(&mut out, 0, 1, &entry, false)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_entry_propagates_color_index_error() {
        let mut out = MarkerFailingWriter::new("alpha");
        let entry = make_entry("alpha", 10);
        let error = write_entry(&mut out, 0, 1, &entry, true)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_entry_propagates_color_line_header_error() {
        let mut out = MarkerFailingWriter::new("Line 10");
        let entry = make_entry("alpha", 10);
        let error = write_entry(&mut out, 0, 1, &entry, true)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_entry_propagates_color_removed_error() {
        let mut out = MarkerFailingWriter::new("old code");
        let entry = make_entry("alpha", 10);
        let error = write_entry(&mut out, 0, 1, &entry, true)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_entry_propagates_color_import_error() {
        let mut out = MarkerFailingWriter::new("use std::fs::read;");
        let entry = make_entry_with_import("path_import", 10, "use std::fs::read;");
        let error = write_entry(&mut out, 0, 1, &entry, true)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_entry_propagates_color_added_error() {
        let mut out = MarkerFailingWriter::new("new code");
        let entry = make_entry("alpha", 10);
        let error = write_entry(&mut out, 0, 1, &entry, true)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_entry_propagates_plain_index_error() {
        let mut out = MarkerFailingWriter::new("alpha");
        let entry = make_entry("alpha", 10);
        let error = write_entry(&mut out, 0, 1, &entry, false)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_entry_propagates_plain_line_header_error() {
        let mut out = MarkerFailingWriter::new("Line 10");
        let entry = make_entry("alpha", 10);
        let error = write_entry(&mut out, 0, 1, &entry, false)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_entry_propagates_plain_removed_error() {
        let mut out = MarkerFailingWriter::new("old code");
        let entry = make_entry("alpha", 10);
        let error = write_entry(&mut out, 0, 1, &entry, false)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_entry_propagates_plain_import_error() {
        let mut out = MarkerFailingWriter::new("use std::fs::read;");
        let entry = make_entry_with_import("path_import", 10, "use std::fs::read;");
        let error = write_entry(&mut out, 0, 1, &entry, false)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_entry_propagates_plain_added_error() {
        let mut out = MarkerFailingWriter::new("new code");
        let entry = make_entry("alpha", 10);
        let error = write_entry(&mut out, 0, 1, &entry, false)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_write_selected_total_reports_count() {
        let mut out = Vec::new();
        let selected = make_result("src/main.rs", vec![make_entry("alpha", 1)]);
        write_selected_total(&mut out, &selected).expect("the output is written");
        let text = String::from_utf8(out).expect("the output is valid utf8");
        assert!(
            text.contains("Selected 1 changes for application"),
            "unexpected selected total in {text}"
        );
        assert!(text.contains("\u{1b}[33m"), "total is not yellow in {text}");
    }

    #[test]
    fn test_write_selected_total_propagates_write_error() {
        let mut out = FailingWriter;
        let selected = DiffResult::new();
        let error = write_selected_total(&mut out, &selected)
            .expect_err("a failing writer must produce an error");
        assert_eq!(error.kind(), io::ErrorKind::Other, "unexpected error kind");
    }

    #[test]
    fn test_show_interactive_without_files_selects_nothing() {
        let result = DiffResult::new();
        let selected = show_interactive(&result, false).expect("the interactive diff succeeds");
        assert_eq!(selected.total_changes(), 0, "unexpected selected changes");
        assert_eq!(selected.total_files(), 0, "unexpected selected files");
    }

    #[test]
    fn test_show_interactive_propagates_stdin_error() {
        if is_interactive_child() {
            let result = make_result("stdin.rs", vec![make_entry("alpha", 1)]);
            let error = show_interactive(&result, false).expect_err("a broken stdin must fail");
            assert!(
                format!("{error}").contains("IO error"),
                "unexpected error message: {error}"
            );
            return;
        }
        let directory =
            File::open(env!("CARGO_MANIFEST_DIR")).expect("the project directory opens");
        let output = spawn_interactive_child_with_stdin(
            "test_show_interactive_propagates_stdin_error",
            directory
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "interactive child failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
    }

    #[test]
    fn test_show_interactive_apply_flow() {
        if is_interactive_child() {
            run_apply_scenario(false);
            return;
        }
        let output =
            spawn_interactive_child("test_show_interactive_apply_flow", b"y\nn\nbogus\na\n");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "interactive child failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(stdout.contains("Applied"), "missing 'Applied' in {stdout}");
        assert!(stdout.contains("Skipped"), "missing 'Skipped' in {stdout}");
        assert!(
            stdout.contains("Invalid input, skipping"),
            "missing invalid input notice in {stdout}"
        );
        assert!(
            stdout.contains("Applying all remaining changes"),
            "missing bulk apply notice in {stdout}"
        );
        assert!(
            stdout.contains("Selected 3 changes for application"),
            "missing selected total in {stdout}"
        );
    }

    #[test]
    fn test_show_interactive_alias_flow_with_color() {
        if is_interactive_child() {
            run_alias_scenario(true);
            return;
        }
        let output = spawn_interactive_child(
            "test_show_interactive_alias_flow_with_color",
            b"yes\nno\nall\n"
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "interactive child failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(stdout.contains("Applied"), "missing 'Applied' in {stdout}");
        assert!(stdout.contains("Skipped"), "missing 'Skipped' in {stdout}");
        assert!(
            stdout.contains("Applying all remaining changes"),
            "missing bulk apply notice in {stdout}"
        );
        assert!(
            stdout.contains("Selected 2 changes for application"),
            "missing selected total in {stdout}"
        );
        assert!(
            stdout.contains("\u{1b}[36m"),
            "colored output is missing cyan codes in {stdout}"
        );
    }

    #[test]
    fn test_show_interactive_quit_flow() {
        if is_interactive_child() {
            run_quit_scenario(false);
            return;
        }
        let output = spawn_interactive_child("test_show_interactive_quit_flow", b"q\n");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "interactive child failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(stdout.contains("Quit"), "missing 'Quit' in {stdout}");
        assert!(
            stdout.contains("Selected 0 changes for application"),
            "missing selected total in {stdout}"
        );
    }

    #[test]
    fn test_show_interactive_quit_alias_flow_with_color() {
        if is_interactive_child() {
            run_quit_scenario(true);
            return;
        }
        let output = spawn_interactive_child(
            "test_show_interactive_quit_alias_flow_with_color",
            b"quit\n"
        );
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "interactive child failed\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
        assert!(stdout.contains("Quit"), "missing 'Quit' in {stdout}");
        assert!(
            stdout.contains("Selected 0 changes for application"),
            "missing selected total in {stdout}"
        );
    }
}
