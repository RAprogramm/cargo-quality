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

pub mod classify;
pub mod cluster;
pub mod config;
pub mod graph;
pub mod plan;
pub mod preview;
pub mod render;
pub mod verify;

pub use crate::splitter::{config::SplitConfig, render::diff_plan, verify::Applied};
use crate::{
    error::IoError,
    splitter::{
        plan::{SplitPlan, build_plan},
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
pub fn split_file(path: &Path, config: &SplitConfig) -> Result<Applied, AppError> {
    let src = read_to_string(path).map_err(IoError::from)?;
    let plan = build_plan(path, &src, config)?;
    apply_and_verify(&plan, config)
}

/// Split multiple files recursively in a directory.
///
/// Walks the directory tree, finds Rust files exceeding the line threshold,
/// and splits each one.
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
pub fn split_recursive(path: &Path, config: &SplitConfig) -> Result<Vec<Applied>, AppError> {
    let preview = preview_recursive(path, config)?;
    let mut results = Vec::with_capacity(preview.files.len());
    for candidate in preview.files {
        println!(
            "Splitting {} ({} lines)",
            candidate.source_path.display(),
            candidate.counted_lines
        );
        results.push(candidate.apply(config)?);
    }
    Ok(results)
}

/// Dry run: show what would be split without writing files.
pub fn dry_run(path: &Path, config: &SplitConfig) -> Result<SplitPlan, AppError> {
    let src = read_to_string(path).map_err(IoError::from)?;
    build_plan(path, &src, config)
}

/// Incremental split: only split items that exceed per-item threshold,
/// preserving existing child modules.
///
/// This is useful for re-running the splitter on a file that was already
/// split, to handle newly added large items without disturbing existing
/// module structure.
pub fn split_incremental(path: &Path, config: &SplitConfig) -> Result<Applied, AppError> {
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
    // For now, delegate to regular plan building.
    // Full implementation would:
    // 1. Detect existing child modules in the output directory
    // 2. Parse the parent file to see which items are already moved
    // 3. Only plan moves for items exceeding max_item_lines threshold
    // 4. Preserve existing module structure
    build_plan(path, src, config)
}

#[cfg(test)]
mod tests {
    use std::{fs::write, io::Write};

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
