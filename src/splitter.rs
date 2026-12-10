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
    watch::{WatchConfig, watch_and_split},
};
use crate::{
    error::IoError,
    splitter::{
        plan::{SplitPlan, build_plan},
        preview::preview_recursive,
        verify::apply_and_verify,
    },
};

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
// trigger watch

// === cargo-quality: generated submodules ===
mod functions;
mod tests_2;

use functions::build_incremental_plan;
pub use functions::dry_run;
pub use functions::split_file;
pub use functions::split_incremental;
pub use functions::split_recursive;
// trigger watch

// === cargo-quality: generated submodules ===
mod tests_3;
