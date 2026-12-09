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
//! let result = split_file(Path::new("src/large_module.rs"), &config).unwrap();
//! println!("Split into {} modules", result.files.len());
//! ```

pub mod classify;
pub mod cluster;
pub mod config;
pub mod graph;
pub mod plan;
pub mod render;
pub mod verify;

use std::path::Path;

use masterror::AppError;

pub use crate::splitter::{config::SplitConfig, verify::Applied};
use crate::{
    error::IoError,
    pure_code,
    splitter::{plan::SplitPlan, render::child_path, verify::apply_and_verify}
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
    let src = std::fs::read_to_string(path).map_err(IoError::from)?;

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
pub fn split_recursive(path: &Path, config: &SplitConfig) -> Result<Vec<Applied>, AppError> {
    use ignore::WalkBuilder;

    let mut results = Vec::new();

    for entry in WalkBuilder::new(path)
        .follow_links(true)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .build()
        .flatten()
    {
        let entry_path = entry.path();
        if entry.file_type().is_some_and(|ft| ft.is_file())
            && entry_path.extension().and_then(|s| s.to_str()) == Some("rs")
        {
            // Check if file exceeds max_lines
            if let Ok(src) = std::fs::read_to_string(entry_path) {
                let line_count = if config.use_pure_lines {
                    match crate::pure_code::analyze_pure_code(entry_path, &config.pure_config) {
                        Ok(stats) => {
                            eprintln!(
                                "DEBUG: {} pure lines: {}",
                                entry_path.display(),
                                stats.pure_code_lines
                            );
                            stats.pure_code_lines
                        }
                        Err(e) => {
                            eprintln!(
                                "DEBUG: pure code analysis failed for {}: {}",
                                entry_path.display(),
                                e
                            );
                            src.lines().count()
                        }
                    }
                } else {
                    src.lines().count()
                };
                if line_count > config.max_lines {
                    println!("Splitting {} ({} lines)", entry_path.display(), line_count);
                    match split_file(entry_path, config) {
                        Ok(applied) => results.push(applied),
                        Err(e) => {
                            eprintln!("Failed to split {}: {}", entry_path.display(), e);
                            // Continue with other files
                        }
                    }
                }
            }
        }
    }

    Ok(results)
}

/// Dry run: show what would be split without writing files.
pub fn dry_run(path: &Path, config: &SplitConfig) -> Result<SplitPlan, AppError> {
    let src = std::fs::read_to_string(path).map_err(IoError::from)?;

    build_plan(path, &src, config)
}

use crate::splitter::plan::build_plan;

#[cfg(test)]
mod tests {
    use std::io::Write;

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

        let mut config = SplitConfig::default();
        config.max_lines = 10; // Force split
        config.dry_run = true;
        config.verify = false;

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
        std::fs::write(temp.path().join("large.rs"), src).unwrap();

        let mut config = SplitConfig::default();
        config.max_lines = 2;
        config.verify = false;

        let results = split_recursive(temp.path(), &config).unwrap();
        assert!(!results.is_empty());
    }
}
