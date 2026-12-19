// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Automatic splitting of large Rust files into well-organized submodules.
//!
//! This module provides functionality to analyze large Rust source files and
//! automatically split them into smaller, maintainable modules while preserving
//! the public API and ensuring the code still compiles.
//!
//! # Example
//!
//! ```no_run
//! use std::path::Path;
//!
//! use cargo_quality::splitter::{SplitConfig, split_file};
//!
//! let config = SplitConfig::default();
//! let result = split_file(Path::new("src/large_module.rs"), &config)?;
//! println!("Split into {} modules", result.files.len());
//! # Ok::<(), masterror::AppError>(())
//! ```

use std::{fs::read_to_string, path::Path};

use masterror::AppError;
use tracing::{debug, info, instrument, warn};

pub mod classify;
pub mod cluster;
pub mod config;
pub mod graph;
pub mod plan;
pub mod preview;
pub mod render;
pub mod verify;
pub mod watch;

pub use crate::splitter::{
    config::SplitConfig,
    render::diff_plan,
    verify::Applied,
    watch::{WatchConfig, watch_and_split}
};
use crate::{
    error::IoError,
    splitter::{
        plan::{SplitPlan, build_plan, build_plan_internal},
        preview::preview_recursive,
        verify::apply_and_verify
    }
};

/// Split a single Rust file into submodules.
///
/// This function:
/// 1. Parses the source file
/// 2. Classifies top-level items (what to move, what to keep)
/// 3. Builds a dependency graph for intelligent clustering
/// 4. Groups items into modules using the configured strategy
/// 5. Generates a split plan with all necessary edits
/// 6. Writes the files to disk
/// 7. Runs `cargo check` to verify the split compiles (if enabled)
/// 8. Rolls back automatically on failure
///
/// # Arguments
///
/// * `path` - Path to the Rust source file to split
/// * `config` - Split configuration
///
/// # Returns
///
/// `AppResult<Applied>` containing the applied split details, or an error.
#[instrument(skip(config), fields(path = %path.display(), max_lines = config.max_lines))]
pub fn split_file(path: &Path, config: &SplitConfig) -> Result<Applied, AppError> {
    info!("Starting split for {}", path.display());
    let src = read_to_string(path).map_err(IoError::from)?;
    let plan = build_plan(path, &src, config)?;
    info!(
        "Built plan: {} modules, {} items",
        plan.files.len(),
        plan.moved.len()
    );
    apply_and_verify(&plan, config)
}

/// Split multiple files recursively in a directory.
///
/// Walks the directory tree, finds Rust files exceeding the line threshold,
/// and splits each one transactionally.
///
/// # Arguments
///
/// * `path` - Directory to process recursively
/// * `config` - Split configuration
///
/// # Returns
///
/// `AppResult<Vec<Applied>>` - List of applied splits.
///
/// # Notes
///
/// - Check if file exceeds max_lines
/// - Return the first traversal, read, parse, or split error
/// - Apply plans transactionally and roll back completed files on failure
#[instrument(skip(config), fields(path = %path.display(), max_lines = config.max_lines))]
pub fn split_recursive(path: &Path, config: &SplitConfig) -> Result<Vec<Applied>, AppError> {
    info!("Starting recursive split in {}", path.display());
    let preview = preview_recursive(path, config)?;
    info!("Found {} files exceeding threshold", preview.files.len());
    let mut applied = Vec::with_capacity(preview.files.len());
    for candidate in preview.files {
        info!(
            "Splitting {} ({} counted lines)",
            candidate.source_path.display(),
            candidate.counted_lines
        );
        match candidate.apply(config) {
            Ok(result) => applied.push(result),
            Err(error) => {
                let mut rollback_errors = Vec::new();
                for result in applied.iter().rev() {
                    if let Err(rollback_error) = result.rollback() {
                        rollback_errors.push(rollback_error.to_string());
                    }
                }
                if !rollback_errors.is_empty() {
                    warn!(
                        "Rollback after recursive split failure was incomplete: {rollback_errors:?}"
                    );
                }
                return Err(AppError::internal(format!(
                    "recursive split failed: {error}; rollback errors: {rollback_errors:?}"
                )));
            }
        }
    }
    Ok(applied)
}

/// Dry run: show what would be split without writing files.
#[instrument(skip(config), fields(path = %path.display(), max_lines = config.max_lines))]
pub fn dry_run(path: &Path, config: &SplitConfig) -> Result<SplitPlan, AppError> {
    debug!("Dry run for {}", path.display());
    let src = read_to_string(path).map_err(IoError::from)?;
    let plan = build_plan(path, &src, config)?;
    debug!("Dry run plan: {} modules", plan.files.len());
    Ok(plan)
}

/// Incremental split: only split items that exceed per-item threshold,
/// preserving existing child modules.
///
/// This is useful for re-running the splitter on a file that was already
/// split, to handle newly added large items without disturbing existing
/// module structure.
#[instrument(skip(config), fields(path = %path.display(), max_lines = config.max_lines))]
pub fn split_incremental(path: &Path, config: &SplitConfig) -> Result<Applied, AppError> {
    info!("Incremental split for {}", path.display());
    let src = read_to_string(path).map_err(IoError::from)?;
    let plan = build_incremental_plan(path, &src, config)?;
    apply_and_verify(&plan, config)
}

/// Build an incremental split plan that preserves existing child modules.
fn build_incremental_plan(
    path: &Path,
    src: &str,
    config: &SplitConfig
) -> Result<SplitPlan, AppError> {
    build_plan_internal(path, src, config, true)
}

#[cfg(test)]
mod tests {
    use std::{
        fs::{metadata, set_permissions, write},
        io::Write
    };

    use tempfile::NamedTempFile;

    use super::*;
    use crate::splitter::config::SplitConfig;

    #[test]
    fn test_split_file_simple() {
        let src = r#"
pub struct Foo {
    bar: i32,
}

impl Foo {
    pub fn new() -> Self {
        Self { bar: 0 }
    }
}

pub fn helper() -> i32 {
    42
}
"#;
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(src.as_bytes()).unwrap();
        file.flush().unwrap();
        let config = SplitConfig {
            max_lines: 10,
            dry_run: true,
            verify: false,
            ..Default::default()
        };
        let plan = dry_run(file.path(), &config).unwrap();
        assert!(!plan.files.is_empty());
    }

    #[test]
    #[cfg(unix)]
    fn test_split_recursive_rolls_back_successful_files_after_failure() {
        use std::{fs::read_to_string, os::unix::fs::PermissionsExt};
        let temp = tempfile::TempDir::new().unwrap();
        let failing = temp.path().join("z_failing.rs");
        let successful = temp.path().join("a_successful.rs");
        let source = "pub struct Item;\npub struct Other;\n";
        write(&failing, source).unwrap();
        write(&successful, source).unwrap();
        let mut permissions = metadata(&failing).unwrap().permissions();
        permissions.set_mode(0o444);
        set_permissions(&failing, permissions).unwrap();
        let config = SplitConfig {
            max_lines: 1,
            verify: false,
            format: false,
            ..Default::default()
        };
        let error = split_recursive(temp.path(), &config).unwrap_err();
        assert!(error.to_string().contains("recursive split failed"));
        assert_eq!(read_to_string(&successful).unwrap(), source);
        assert!(!temp.path().join("a_successful").exists());
        assert!(!temp.path().join("z_failing").exists());
    }

    #[test]
    fn test_incremental_plan_moves_only_oversized_items() {
        let src = r#"pub struct Small;

pub fn large() -> i32 {
    let value = 1;
    value
}
"#;
        let mut file = NamedTempFile::new().unwrap();
        file.write_all(src.as_bytes()).unwrap();
        file.flush().unwrap();
        let config = SplitConfig {
            max_item_lines: 2,
            verify: false,
            format: false,
            ..Default::default()
        };
        let plan = build_incremental_plan(file.path(), src, &config).unwrap();
        assert_eq!(plan.moved.len(), 1);
        assert!(plan.moved[0].text.contains("fn large"));
        assert!(plan.parent_contents.contains("struct Small"));
    }

    #[test]
    fn test_split_recursive() {
        let temp = tempfile::TempDir::new().unwrap();
        let src = r#"
pub struct Foo { bar: i32 }
impl Foo { pub fn new() -> Self { Self { bar: 0 } } }
pub fn helper() -> i32 { 42 }
"#;
        write(temp.path().join("large.rs"), src).unwrap();
        let config = SplitConfig {
            max_lines: 3,
            verify: false,
            ..Default::default()
        };
        let results = split_recursive(temp.path(), &config).unwrap();
        assert!(!results.is_empty());
    }
}
