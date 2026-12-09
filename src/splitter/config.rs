// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Configuration for the splitter.

use std::{fs::read_to_string, path::PathBuf};

use masterror::AppError;
use proc_macro2;
use serde::{Deserialize, Serialize};

use crate::{
    constants,
    error::{IoError, ParseError},
    splitter::cluster::Strategy
};

/// Splitter configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SplitConfig {
    /// Maximum lines per module file.
    pub max_lines:         usize,
    /// Maximum lines per impl block before splitting.
    pub max_impl_lines:    usize,
    /// Clustering strategy.
    #[serde(rename = "strategy")]
    pub strategy_str:      String,
    /// Use snake_case for module names.
    pub snake_case:        bool,
    /// Suffix for type modules.
    pub type_suffix:       String,
    /// Suffix for impl modules.
    pub impl_suffix:       String,
    /// Preserve comments in output.
    pub preserve_comments: bool,
    /// Format output with rustfmt.
    pub format:            bool,
    /// Run cargo check after split (verify).
    pub verify:            bool,
    /// Dry run - don't write files.
    pub dry_run:           bool,
    /// Use pure code lines (excluding tests, docs, imports, blanks) for
    /// thresholds.
    pub use_pure_lines:    bool,
    /// Pure code counting configuration.
    #[serde(skip)]
    pub pure_config:       crate::pure_code::PureCodeConfig
}

impl Default for SplitConfig {
    fn default() -> Self {
        Self {
            max_lines:         constants::DEFAULT_MAX_LINES,
            max_impl_lines:    constants::DEFAULT_MAX_IMPL_LINES,
            strategy_str:      constants::DEFAULT_STRATEGY.to_string(),
            snake_case:        constants::DEFAULT_SNAKE_CASE,
            type_suffix:       constants::DEFAULT_TYPE_SUFFIX.to_string(),
            impl_suffix:       constants::DEFAULT_IMPL_SUFFIX.to_string(),
            preserve_comments: constants::DEFAULT_PRESERVE_COMMENTS,
            format:            constants::DEFAULT_FORMAT,
            verify:            constants::DEFAULT_VERIFY,
            dry_run:           constants::DEFAULT_DRY_RUN,
            use_pure_lines:    constants::DEFAULT_USE_PURE_LINES,
            pure_config:       crate::pure_code::PureCodeConfig::default()
        }
    }
}

impl SplitConfig {
    /// Parse strategy from string.
    pub fn strategy(&self) -> Strategy {
        match self.strategy_str.as_str() {
            "one-per-file" => Strategy::OnePerFile,
            "type-centric" => Strategy::TypeCentric,
            "call-graph" => Strategy::CallGraph,
            "hybrid" => Strategy::Hybrid,
            _ => Strategy::Hybrid
        }
    }

    /// Load configuration from a TOML file.
    pub fn from_file(path: &PathBuf) -> Result<Self, AppError> {
        let content = read_to_string(path).map_err(IoError::from)?;
        toml::from_str(&content).map_err(|e| {
            ParseError::from(syn::Error::new(
                proc_macro2::Span::call_site(),
                e.to_string()
            ))
            .into()
        })
    }

    /// Merge with CLI overrides.
    pub fn merge_cli(&mut self, cli: &CliOverrides) {
        if let Some(v) = cli.max_lines {
            self.max_lines = v;
        }
        if let Some(v) = cli.max_impl_lines {
            self.max_impl_lines = v;
        }
        if let Some(v) = &cli.strategy {
            self.strategy_str = v.clone();
        }
        if let Some(v) = cli.snake_case {
            self.snake_case = v;
        }
        if let Some(v) = cli.verify {
            self.verify = v;
        }
        if let Some(v) = cli.dry_run {
            self.dry_run = v;
        }
    }
}

/// CLI overrides for configuration.
#[derive(Debug, Default, Clone)]
pub struct CliOverrides {
    pub max_lines:      Option<usize>,
    pub max_impl_lines: Option<usize>,
    pub strategy:       Option<String>,
    pub snake_case:     Option<bool>,
    pub verify:         Option<bool>,
    pub dry_run:        Option<bool>
}

impl CliOverrides {
    pub fn from_args(
        max_lines: Option<usize>,
        max_impl_lines: Option<usize>,
        strategy: Option<String>,
        snake_case: Option<bool>,
        verify: Option<bool>,
        dry_run: Option<bool>
    ) -> Self {
        Self {
            max_lines,
            max_impl_lines,
            strategy,
            snake_case,
            verify,
            dry_run
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use tempfile::NamedTempFile;

    use super::*;

    #[test]
    fn test_default_config() {
        let config = SplitConfig::default();
        assert_eq!(config.max_lines, 1000);
        assert_eq!(config.strategy(), Strategy::Hybrid);
    }

    #[test]
    fn test_strategy_parsing() {
        let config = SplitConfig {
            strategy_str: "type-centric".to_string(),
            ..Default::default()
        };
        assert_eq!(config.strategy(), Strategy::TypeCentric);
        let config = SplitConfig {
            strategy_str: "one-per-file".to_string(),
            ..Default::default()
        };
        assert_eq!(config.strategy(), Strategy::OnePerFile);
        let config = SplitConfig {
            strategy_str: "unknown".to_string(),
            ..Default::default()
        };
        assert_eq!(config.strategy(), Strategy::Hybrid);
    }

    #[test]
    fn test_load_from_file() {
        let mut file = NamedTempFile::new().unwrap();
        writeln!(
            file,
            r#"
            max_lines = 500
            strategy = "call-graph"
            verify = false
        "#
        )
        .unwrap();
        file.flush().unwrap();
        let config = SplitConfig::from_file(&file.path().to_path_buf()).unwrap();
        assert_eq!(config.max_lines, 500);
        assert_eq!(config.strategy(), Strategy::CallGraph);
        assert!(!config.verify);
    }

    #[test]
    fn test_merge_cli() {
        let mut config = SplitConfig::default();
        let cli = CliOverrides::from_args(
            Some(2000),
            None,
            Some("one-per-file".into()),
            Some(false),
            Some(false),
            Some(true)
        );
        config.merge_cli(&cli);
        assert_eq!(config.max_lines, 2000);
        assert_eq!(config.strategy(), Strategy::OnePerFile);
        assert!(!config.snake_case);
        assert!(!config.verify);
        assert!(config.dry_run);
    }
}
