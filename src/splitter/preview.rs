// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Read-only split previews with file metrics and concrete module plans.
//!
//! Previewing uses the same thresholds and plan builder as the actual splitter.
//! It never writes source files, which makes it suitable for inspecting a whole
//! repository before applying a recursive split. Reported sizes are measured on
//! rendered contents before rustfmt runs.

use std::{
    collections::BTreeSet,
    fmt,
    fs::read_to_string,
    path::{Path, PathBuf}
};

use ignore::WalkBuilder;
use masterror::AppError;

use crate::{
    error::IoError,
    pure_code::analyze_pure_code,
    splitter::{
        config::SplitConfig,
        plan::{SplitPlan, build_plan},
        render::{GENERATED_SUBMODULES_MARKER, child_path, render_child},
        verify::{Applied, apply_and_verify}
    }
};

/// Planned child module with its rendered size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModulePreview {
    /// Path of the module file that would be created.
    pub path:       PathBuf,
    /// Number of top-level items moved into the module.
    pub item_count: usize,
    /// Number of lines in the rendered module contents.
    pub line_count: usize
}

/// Read-only split analysis for one Rust source file.
#[derive(Debug, Clone)]
pub struct FilePreview {
    /// Source file inspected by the preview.
    pub source_path:    PathBuf,
    /// Total physical lines in the source file.
    pub total_lines:    usize,
    /// Lines compared against the configured threshold.
    pub counted_lines:  usize,
    /// Maximum permitted lines before a split is required.
    pub max_lines:      usize,
    /// Whether `counted_lines` contains pure code lines instead of total lines.
    pub use_pure_lines: bool,
    /// Whether the source exceeds the configured threshold.
    pub required:       bool,
    /// Number of lines remaining in the parent after the planned split.
    pub parent_lines:   usize,
    /// Child modules in the planned split.
    pub modules:        Vec<ModulePreview>,
    /// Plan reused when the preview is applied, preventing name drift.
    pub plan:           Option<SplitPlan>
}

impl FilePreview {
    /// Apply the already-built plan to disk and optionally verify it.
    ///
    /// # Arguments
    ///
    /// * `config` - Split settings used for writing and verification.
    ///
    /// # Returns
    ///
    /// The applied split, or an error if the file did not require splitting or
    /// verification failed.
    ///
    /// # Errors
    ///
    /// Returns an error when no plan exists or writing or verification fails.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use std::path::Path;
    ///
    /// use cargo_quality::splitter::{SplitConfig, preview::preview_file};
    ///
    /// let config = SplitConfig::default();
    /// let preview = preview_file(Path::new("src/large.rs"), &config)?;
    /// if preview.required {
    ///     let applied = preview.apply(&config)?;
    ///     println!("{} modules written", applied.files.len());
    /// }
    /// # Ok::<(), masterror::AppError>(())
    /// ```
    pub fn apply(self, config: &SplitConfig) -> Result<Applied, AppError> {
        if !self.required {
            return Err(AppError::validation(format!(
                "{} does not exceed the split threshold",
                self.source_path.display()
            )));
        }
        let plan = self
            .plan
            .ok_or_else(|| AppError::internal("split plan is missing".to_string()))?;
        apply_and_verify(&plan, config)
    }
}

impl fmt::Display for FilePreview {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: ", self.source_path.display())?;
        write_counted_lines(formatter, self)?;
        if !self.required {
            let line_kind = if self.use_pure_lines {
                "pure code lines"
            } else {
                "lines"
            };
            return writeln!(
                formatter,
                " (threshold: {max_lines} {line_kind}; no split needed)",
                max_lines = self.max_lines,
                line_kind = line_kind
            );
        }
        writeln!(
            formatter,
            " -> {modules} modules",
            modules = self.modules.len()
        )?;
        writeln!(
            formatter,
            "  parent after split: {lines} lines",
            lines = self.parent_lines
        )?;
        for module in &self.modules {
            writeln!(
                formatter,
                "  {path}: {lines} lines, {items} {item_label}",
                path = module.path.display(),
                lines = module.line_count,
                items = module.item_count,
                item_label = item_label(module.item_count)
            )?;
        }
        Ok(())
    }
}

/// Aggregated read-only split analysis for a directory tree.
#[derive(Debug, Clone)]
pub struct PreviewReport {
    /// Root directory or file that was inspected.
    pub root:           PathBuf,
    /// Number of Rust source files inspected.
    pub scanned_files:  usize,
    /// Maximum permitted lines before a split is required.
    pub max_lines:      usize,
    /// Whether thresholds use pure code lines instead of total lines.
    pub use_pure_lines: bool,
    /// Files exceeding the threshold, sorted by descending counted size.
    pub files:          Vec<FilePreview>
}

impl fmt::Display for PreviewReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            formatter,
            "Scanned Rust files: {scanned} in {root}",
            scanned = self.scanned_files,
            root = self.root.display()
        )?;
        let line_kind = if self.use_pure_lines {
            "pure code lines"
        } else {
            "total lines"
        };
        writeln!(
            formatter,
            "Split threshold: more than {max_lines} {line_kind}",
            max_lines = self.max_lines,
            line_kind = line_kind
        )?;
        if self.files.is_empty() {
            return writeln!(formatter, "No files require splitting");
        }
        writeln!(
            formatter,
            "Files requiring a split: {files}",
            files = self.files.len()
        )?;
        for file in &self.files {
            writeln!(formatter)?;
            write!(formatter, "{file}")?;
        }
        let module_count: usize = self.files.iter().map(|file| file.modules.len()).sum();
        writeln!(
            formatter,
            "\nSummary: {files} files, {modules} planned modules",
            files = self.files.len(),
            modules = module_count
        )
    }
}

/// Build a read-only split preview for one Rust source file.
///
/// Files at or below the threshold are returned with `required == false` and
/// are not parsed or planned. Larger files are parsed and rendered in memory.
///
/// # Arguments
///
/// * `path` - Rust source file to inspect.
/// * `config` - Split threshold, line counting mode, and clustering settings.
///
/// # Returns
///
/// File metrics and, when required, the concrete planned child modules.
///
/// # Errors
///
/// Returns an error when the file cannot be read or a required plan cannot be
/// built from its Rust source.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
///
/// use cargo_quality::splitter::{SplitConfig, preview::preview_file};
///
/// let preview = preview_file(Path::new("src/main.rs"), &SplitConfig::default())?;
/// if preview.required {
///     println!("{} modules would be created", preview.modules.len());
/// }
/// # Ok::<(), masterror::AppError>(())
/// ```
pub fn preview_file(path: &Path, config: &SplitConfig) -> Result<FilePreview, AppError> {
    let source = read_to_string(path).map_err(IoError::from)?;
    let total_lines = source.lines().count();
    let counted_lines = if config.use_pure_lines {
        analyze_pure_code(path, &config.pure_config)?.pure_code_lines
    } else {
        total_lines
    };
    let required = counted_lines > config.max_lines;
    let mut preview = FilePreview {
        source_path: path.to_path_buf(),
        total_lines,
        counted_lines,
        max_lines: config.max_lines,
        use_pure_lines: config.use_pure_lines,
        required,
        parent_lines: total_lines,
        modules: Vec::new(),
        plan: None
    };
    if !required {
        return Ok(preview);
    }
    let plan = build_plan(path, &source, config)?;
    preview.plan = Some(plan.clone());
    preview.parent_lines = plan.parent_contents.lines().count();
    preview.modules = plan
        .files
        .iter()
        .map(|file| ModulePreview {
            path:       child_path(&plan, &file.stem),
            item_count: file.item_indices.len(),
            line_count: render_child(&plan, file).lines().count()
        })
        .collect();
    Ok(preview)
}

/// Build a deterministic recursive preview without modifying any files.
///
/// The returned candidates are sorted by descending counted size, then by path.
/// Every candidate contains the same module plan used by the actual splitter.
///
/// # Arguments
///
/// * `path` - Directory tree or individual Rust source file to inspect.
/// * `config` - Split threshold, line counting mode, and clustering settings.
///
/// # Returns
///
/// The number of scanned Rust files and detailed plans for oversized files.
///
/// # Errors
///
/// Returns an error when traversal, file reading, pure-line analysis, or split
/// planning fails. Errors are never silently skipped.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
///
/// use cargo_quality::splitter::{SplitConfig, preview::preview_recursive};
///
/// let report = preview_recursive(Path::new("src"), &SplitConfig::default())?;
/// println!("{} large files", report.files.len());
/// # Ok::<(), masterror::AppError>(())
/// ```
pub fn preview_recursive(path: &Path, config: &SplitConfig) -> Result<PreviewReport, AppError> {
    let source_files = collect_source_files(path)?;
    let mut candidates = Vec::new();
    for source_file in &source_files {
        let preview = preview_file(source_file, config)?;
        if preview.required {
            candidates.push(preview);
        }
    }
    candidates.sort_by(|left, right| {
        right
            .counted_lines
            .cmp(&left.counted_lines)
            .then_with(|| left.source_path.cmp(&right.source_path))
    });
    Ok(PreviewReport {
        root:           path.to_path_buf(),
        scanned_files:  source_files.len(),
        max_lines:      config.max_lines,
        use_pure_lines: config.use_pure_lines,
        files:          candidates
    })
}

/// Write the source size in the selected threshold unit.
fn write_counted_lines(formatter: &mut fmt::Formatter<'_>, preview: &FilePreview) -> fmt::Result {
    if preview.use_pure_lines {
        write!(
            formatter,
            "{pure} pure / {total} total lines",
            pure = preview.counted_lines,
            total = preview.total_lines
        )
    } else {
        write!(formatter, "{total} lines", total = preview.total_lines)
    }
}

/// Select the singular or plural form for an item count.
fn item_label(count: usize) -> &'static str {
    if count == 1 { "item" } else { "items" }
}

fn generated_module_stems(owner: &Path) -> BTreeSet<String> {
    let mut stems = BTreeSet::new();
    let Ok(content) = read_to_string(owner) else {
        return stems;
    };
    let Some((_, generated)) = content.split_once(GENERATED_SUBMODULES_MARKER) else {
        return stems;
    };
    for line in generated.lines() {
        let Some(declaration) = line.trim().strip_prefix("mod ") else {
            continue;
        };
        let Some(stem) = declaration.strip_suffix(';') else {
            continue;
        };
        if !stem.is_empty() && !stem.contains(char::is_whitespace) {
            stems.insert(stem.to_string());
        }
    }
    stems
}

fn generated_module_owners(path: &Path) -> Vec<PathBuf> {
    let mut owners = Vec::new();
    if let Some(parent) = path.parent() {
        for name in ["mod.rs", "lib.rs", "main.rs"] {
            owners.push(parent.join(name));
        }
    }
    let mut directory = path.parent();
    while let Some(current) = directory {
        let Some(name) = current.file_name() else {
            break;
        };
        let mut owner_name = name.to_os_string();
        owner_name.push(".rs");
        owners.push(current.parent().unwrap_or(current).join(owner_name));
        directory = current.parent();
    }
    owners
}

fn is_generated_module(path: &Path) -> bool {
    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return false;
    };
    generated_module_owners(path)
        .into_iter()
        .any(|owner| generated_module_stems(&owner).contains(stem))
}

/// Collect Rust source files while preserving traversal errors.
fn collect_source_files(path: &Path) -> Result<Vec<PathBuf>, AppError> {
    if path.is_file() {
        let is_rust = path.extension().is_some_and(|extension| extension == "rs");
        return Ok(if is_rust {
            vec![path.to_path_buf()]
        } else {
            Vec::new()
        });
    }
    let mut files = Vec::new();
    for entry in WalkBuilder::new(path)
        .follow_links(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .build()
    {
        let entry = entry.map_err(|error| {
            AppError::internal(format!("walking {path}: {error}", path = path.display()))
        })?;
        if entry
            .file_type()
            .is_some_and(|file_type| file_type.is_file())
            && entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "rs")
            && !is_generated_module(entry.path())
        {
            files.push(entry.path().to_path_buf());
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use std::fs::write;

    use tempfile::TempDir;

    use super::*;

    #[test]
    fn below_threshold_does_not_build_a_plan() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("small.rs");
        write(&path, "pub fn small() {}\n").unwrap();
        let preview = preview_file(&path, &SplitConfig::default()).unwrap();
        assert!(!preview.required);
        assert_eq!(preview.total_lines, 1);
        assert_eq!(preview.parent_lines, 1);
        assert!(preview.modules.is_empty());
    }

    #[test]
    fn preview_contains_module_paths_and_rendered_sizes() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("large.rs");
        let source = concat!(
            "pub struct Foo;\n",
            "impl Foo {\n    pub fn new() -> Self {\n        Self\n    }\n}\n",
            "pub fn helper() -> i32 {\n    42\n}\n"
        );
        write(&path, source).unwrap();
        let config = SplitConfig {
            max_lines: 2,
            ..Default::default()
        };
        let preview = preview_file(&path, &config).unwrap();
        assert!(preview.required);
        assert_eq!(preview.counted_lines, source.lines().count());
        assert!(!preview.modules.is_empty());
        assert!(preview.modules.iter().all(|module| module.line_count > 0));
        assert!(preview.modules.iter().all(|module| !module.path.exists()));
        assert!(preview.parent_lines > 0);
    }

    #[test]
    fn recursive_preview_counts_scans_and_sorts_candidates() {
        let temp = TempDir::new().unwrap();
        write(temp.path().join("small.rs"), "fn small() {}\n").unwrap();
        write(
            temp.path().join("medium.rs"),
            "pub fn medium() -> i32 {\n    20\n}\n"
        )
        .unwrap();
        write(
            temp.path().join("large.rs"),
            concat!(
                "pub struct Large;\n",
                "pub fn large() -> i32 {\n    10\n}\n",
                "pub fn other() -> i32 {\n    20\n}\n"
            )
        )
        .unwrap();
        let config = SplitConfig {
            max_lines: 2,
            ..Default::default()
        };
        let report = preview_recursive(temp.path(), &config).unwrap();
        assert_eq!(report.scanned_files, 3);
        assert_eq!(report.files.len(), 2);
        assert!(report.files[0].counted_lines >= report.files[1].counted_lines);
        assert!(report.files.iter().all(|file| file.required));
    }

    #[test]
    fn recursive_preview_propagates_parse_errors() {
        let temp = TempDir::new().unwrap();
        write(temp.path().join("broken.rs"), "pub fn broken() {\n").unwrap();
        let config = SplitConfig {
            max_lines: 0,
            ..Default::default()
        };
        assert!(preview_recursive(temp.path(), &config).is_err());
    }

    #[test]
    fn apply_rejects_file_below_threshold() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("small.rs");
        write(&path, "pub fn small() {}\n").unwrap();
        let preview = preview_file(&path, &SplitConfig::default()).unwrap();
        let error = preview.apply(&SplitConfig::default()).unwrap_err();
        assert!(error.to_string().contains("does not exceed"));
    }

    #[test]
    fn apply_uses_the_exact_planned_modules() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("large.rs");
        let source = concat!(
            "pub struct Alpha;\n",
            "pub struct Beta;\n",
            "pub fn helper() -> i32 {\n    42\n}\n"
        );
        write(&path, source).unwrap();
        let config = SplitConfig {
            max_lines: 2,
            verify: false,
            format: false,
            ..Default::default()
        };
        let preview = preview_file(&path, &config).unwrap();
        let expected: Vec<_> = preview.modules.iter().map(|m| m.path.clone()).collect();
        assert!(!expected.is_empty());
        let applied = preview.apply(&config).unwrap();
        for module in expected {
            assert!(module.exists());
        }
        assert!(applied.files.contains(&path));
    }

    #[test]
    fn display_reports_threshold_and_line_kind() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("small.rs");
        write(&path, "pub fn small() {}\n").unwrap();
        let preview = preview_file(&path, &SplitConfig::default()).unwrap();
        let text = preview.to_string();
        assert!(text.contains("1 lines"));
        assert!(text.contains("threshold: 1000 lines; no split needed"));
        let config = SplitConfig {
            use_pure_lines: true,
            ..Default::default()
        };
        let pure_preview = preview_file(&path, &config).unwrap();
        assert!(pure_preview.to_string().contains("1 total lines"));
    }

    #[test]
    fn recursive_preview_ignores_non_rust_files() {
        let temp = TempDir::new().unwrap();
        write(temp.path().join("notes.txt"), "not rust").unwrap();
        let report = preview_recursive(temp.path(), &SplitConfig::default()).unwrap();
        assert_eq!(report.scanned_files, 0);
        assert!(report.to_string().contains("No files require splitting"));
    }

    #[test]
    fn pure_line_threshold_uses_pure_code_count() {
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("documented.rs");
        write(
            &path,
            "/// Documentation\n/// More documentation\npub fn value() -> i32 {\n    42\n}\n"
        )
        .unwrap();
        let config = SplitConfig {
            max_lines: 3,
            use_pure_lines: true,
            ..Default::default()
        };
        let preview = preview_file(&path, &config).unwrap();
        assert!(!preview.required);
        assert_eq!(preview.total_lines, 5);
        assert_eq!(preview.counted_lines, 3);
    }

    #[test]
    fn recursive_preview_skips_modules_generated_by_previous_split() {
        let temp = TempDir::new().unwrap();
        let source = concat!(
            "pub fn large() -> i32 {\n",
            "    let a = 1;\n",
            "    let b = 2;\n",
            "    let c = 3;\n",
            "    let d = 4;\n",
            "    let e = 5;\n",
            "    let f = 6;\n",
            "    let g = 7;\n",
            "    let h = 8;\n",
            "    let i = 9;\n",
            "    let j = 10;\n",
            "    a + b + c + d + e + f + g + h + i + j\n",
            "}\n"
        );
        write(temp.path().join("large.rs"), source).unwrap();
        let config = SplitConfig {
            max_lines: 10,
            verify: false,
            format: false,
            ..Default::default()
        };
        let first = preview_recursive(temp.path(), &config).unwrap();
        assert_eq!(first.files.len(), 1);
        first
            .files
            .into_iter()
            .next()
            .unwrap()
            .apply(&config)
            .unwrap();
        let second = preview_recursive(temp.path(), &config).unwrap();
        assert!(second.files.is_empty(), "{second:?}");
        assert_eq!(second.scanned_files, 1);
    }

    #[test]
    fn report_displays_scan_and_module_summary() {
        let temp = TempDir::new().unwrap();
        write(
            temp.path().join("large.rs"),
            "pub fn large() -> i32 {\n    42\n}\n"
        )
        .unwrap();
        let config = SplitConfig {
            max_lines: 1,
            ..Default::default()
        };
        let report = preview_recursive(temp.path(), &config).unwrap();
        let output = report.to_string();
        assert!(output.contains("Scanned Rust files: 1"));
        assert!(output.contains("Files requiring a split: 1"));
        assert!(output.contains("Summary: 1 files"));
        assert!(output.contains("planned modules"));
    }
}
