// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Configuration for the splitter.

use std::{fs::read_to_string, path::PathBuf};

use masterror::AppError;
use proc_macro2;
use serde::{Deserialize, Serialize};

use crate::{
    constants,
    error::{InvalidConfigError, IoError, ParseError},
    splitter::cluster::Strategy
};

/// Splitter configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SplitConfig {
    /// Maximum lines per module file.
    pub max_lines:            usize,
    /// Maximum lines per impl block before splitting.
    pub max_impl_lines:       usize,
    /// Maximum lines per individual item before considering split.
    pub max_item_lines:       usize,
    /// Minimum items per module to avoid tiny single-item files.
    pub min_items_per_module: usize,
    /// Clustering strategy.
    #[serde(rename = "strategy")]
    pub strategy_str:         String,
    /// Use snake_case for module names.
    pub snake_case:           bool,
    /// Suffix for type modules.
    pub type_suffix:          String,
    /// Suffix for impl modules.
    pub impl_suffix:          String,
    /// Module name template (e.g., "{type}_{kind}").
    pub module_name_template: String,
    /// Regex patterns of items to keep together in same module.
    pub keep_together:        Vec<String>,
    /// Regex patterns of items to exclude from splitting.
    pub exclude_patterns:     Vec<String>,
    /// Preserve comments in output.
    pub preserve_comments:    bool,
    /// Format output with rustfmt.
    pub format:               bool,
    /// Run cargo check after split (verify).
    pub verify:               bool,
    /// Dry run - don't write files.
    pub dry_run:              bool,
    /// Use pure code lines (excluding tests, docs, imports, blanks) for
    /// thresholds.
    #[serde(alias = "pure_lines")]
    pub use_pure_lines:       bool,
    /// Pure code counting configuration.
    #[serde(skip)]
    pub pure_config:          crate::pure_code::PureCodeConfig
}

impl Default for SplitConfig {
    fn default() -> Self {
        Self {
            max_lines:            constants::DEFAULT_MAX_LINES,
            max_impl_lines:       constants::DEFAULT_MAX_IMPL_LINES,
            max_item_lines:       constants::DEFAULT_MAX_ITEM_LINES,
            min_items_per_module: constants::DEFAULT_MIN_ITEMS_PER_MODULE,
            strategy_str:         constants::DEFAULT_STRATEGY.to_string(),
            snake_case:           constants::DEFAULT_SNAKE_CASE,
            type_suffix:          constants::DEFAULT_TYPE_SUFFIX.to_string(),
            impl_suffix:          constants::DEFAULT_IMPL_SUFFIX.to_string(),
            module_name_template: constants::DEFAULT_MODULE_NAME_TEMPLATE.to_string(),
            keep_together:        constants::DEFAULT_KEEP_TOGETHER
                .iter()
                .map(|s| s.to_string())
                .collect(),
            exclude_patterns:     constants::DEFAULT_EXCLUDE_PATTERNS
                .iter()
                .map(|s| s.to_string())
                .collect(),
            preserve_comments:    constants::DEFAULT_PRESERVE_COMMENTS,
            format:               constants::DEFAULT_FORMAT,
            verify:               constants::DEFAULT_VERIFY,
            dry_run:              constants::DEFAULT_DRY_RUN,
            use_pure_lines:       constants::DEFAULT_USE_PURE_LINES,
            pure_config:          crate::pure_code::PureCodeConfig::default()
        }
    }
}

impl SplitConfig {
    /// Parse strategy from string.
    ///
    /// # Returns
    ///
    /// The clustering strategy, falling back to [`Strategy::Hybrid`] for
    /// unknown names.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use cargo_quality::splitter::{SplitConfig, cluster::Strategy};
    ///
    /// let config = SplitConfig::default();
    /// assert_eq!(config.strategy(), Strategy::Hybrid);
    /// ```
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
    ///
    /// # Arguments
    ///
    /// * `path` - Path to the TOML configuration file.
    ///
    /// # Returns
    ///
    /// The parsed configuration, or an error when the file is unreadable,
    /// malformed, or declares an unknown strategy.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use std::path::PathBuf;
    ///
    /// use cargo_quality::splitter::SplitConfig;
    ///
    /// let config = SplitConfig::from_file(&PathBuf::from("split.toml"))?;
    /// # Ok::<(), masterror::AppError>(())
    /// ```
    pub fn from_file(path: &PathBuf) -> Result<Self, AppError> {
        let content = read_to_string(path).map_err(IoError::from)?;
        let config: Self = toml::from_str(&content).map_err(|error| {
            ParseError::from(syn::Error::new(
                proc_macro2::Span::call_site(),
                error.to_string()
            ))
        })?;
        if !matches!(
            config.strategy_str.as_str(),
            "one-per-file" | "type-centric" | "call-graph" | "hybrid"
        ) {
            return Err(InvalidConfigError::new(format!(
                "unknown split strategy: {}",
                config.strategy_str
            ))
            .into());
        }
        Ok(config)
    }

    /// Merge with CLI overrides.
    ///
    /// Only the values that were explicitly passed on the command line
    /// replace the configuration, so file-based settings survive.
    ///
    /// # Arguments
    ///
    /// * `cli` - Overrides collected from the command line.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use cargo_quality::splitter::{SplitConfig, config::CliOverrides};
    ///
    /// let mut config = SplitConfig::default();
    /// config.merge_cli(&CliOverrides {
    ///     max_lines: Some(250),
    ///     ..Default::default()
    /// });
    /// assert_eq!(config.max_lines, 250);
    /// ```
    pub fn merge_cli(&mut self, cli: &CliOverrides) {
        if let Some(v) = cli.max_lines {
            self.max_lines = v;
        }
        if let Some(v) = cli.max_impl_lines {
            self.max_impl_lines = v;
        }
        if let Some(v) = cli.max_item_lines {
            self.max_item_lines = v;
        }
        if let Some(v) = cli.min_items_per_module {
            self.min_items_per_module = v;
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
        if let Some(v) = cli.pure_lines {
            self.use_pure_lines = v;
        }
        if let Some(v) = &cli.module_name_template {
            self.module_name_template = v.clone();
        }
        if let Some(v) = &cli.keep_together {
            self.keep_together = v.clone();
        }
        if let Some(v) = &cli.exclude_patterns {
            self.exclude_patterns = v.clone();
        }
    }
}

/// CLI overrides for configuration.
///
/// Every field is optional: `None` keeps the value coming from the
/// configuration file or from the built-in defaults.
///
/// # Example
///
/// ```no_run
/// use cargo_quality::splitter::config::CliOverrides;
///
/// let overrides = CliOverrides {
///     max_lines: Some(500),
///     ..Default::default()
/// };
/// assert_eq!(overrides.max_lines, Some(500));
/// ```
#[derive(Debug, Default, Clone)]
pub struct CliOverrides {
    /// Maximum lines per module file.
    pub max_lines:            Option<usize>,
    /// Maximum lines per impl block before splitting.
    pub max_impl_lines:       Option<usize>,
    /// Maximum lines per individual item before considering split.
    pub max_item_lines:       Option<usize>,
    /// Minimum items per module to avoid tiny single-item files.
    pub min_items_per_module: Option<usize>,
    /// Clustering strategy name.
    pub strategy:             Option<String>,
    /// Whether snake_case module names are used.
    pub snake_case:           Option<bool>,
    /// Whether the split is verified with `cargo check`.
    pub verify:               Option<bool>,
    /// Whether the split only reports the planned changes.
    pub dry_run:              Option<bool>,
    /// Whether pure code lines are used for thresholds.
    pub pure_lines:           Option<bool>,
    /// Module name template.
    pub module_name_template: Option<String>,
    /// Regex patterns of items to keep together.
    pub keep_together:        Option<Vec<String>>,
    /// Regex patterns of items to exclude from splitting.
    pub exclude_patterns:     Option<Vec<String>>
}

impl CliOverrides {
    /// Build overrides from individual command-line values.
    ///
    /// # Arguments
    ///
    /// * `max_lines` - Maximum lines per module file.
    /// * `max_impl_lines` - Maximum lines per impl block.
    /// * `strategy` - Clustering strategy name.
    /// * `snake_case` - Whether snake_case module names are used.
    /// * `verify` - Whether the split is verified with `cargo check`.
    /// * `dry_run` - Whether the split only reports the planned changes.
    /// * `pure_lines` - Whether pure code lines are used for thresholds.
    /// * `max_item_lines` - Maximum lines per individual item.
    /// * `min_items_per_module` - Minimum items per module.
    /// * `module_name_template` - Module name template.
    /// * `keep_together` - Regex patterns to keep together.
    /// * `exclude_patterns` - Regex patterns to exclude.
    ///
    /// # Returns
    ///
    /// Overrides carrying only the values that were explicitly provided.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use cargo_quality::splitter::config::CliOverrides;
    ///
    /// let overrides = CliOverrides::from_args(
    ///     Some(300),
    ///     None,
    ///     Some("hybrid".to_string()),
    ///     None,
    ///     Some(false),
    ///     None,
    ///     None,
    ///     None,
    ///     None,
    ///     None,
    ///     None,
    ///     None
    /// );
    /// assert_eq!(overrides.max_lines, Some(300));
    /// ```
    pub fn from_args(
        max_lines: Option<usize>,
        max_impl_lines: Option<usize>,
        strategy: Option<String>,
        snake_case: Option<bool>,
        verify: Option<bool>,
        dry_run: Option<bool>,
        pure_lines: Option<bool>,
        max_item_lines: Option<usize>,
        min_items_per_module: Option<usize>,
        module_name_template: Option<String>,
        keep_together: Option<Vec<String>>,
        exclude_patterns: Option<Vec<String>>
    ) -> Self {
        Self {
            max_lines,
            max_impl_lines,
            max_item_lines,
            min_items_per_module,
            strategy,
            snake_case,
            verify,
            dry_run,
            pure_lines,
            module_name_template,
            keep_together,
            exclude_patterns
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
    fn test_merge_cli_preserves_config_when_overrides_absent() {
        let mut config = SplitConfig {
            max_lines: 42,
            strategy_str: "call-graph".to_string(),
            verify: false,
            use_pure_lines: true,
            ..Default::default()
        };
        config.merge_cli(&CliOverrides::default());
        assert_eq!(config.max_lines, 42);
        assert_eq!(config.strategy(), Strategy::CallGraph);
        assert!(!config.verify);
        assert!(config.use_pure_lines);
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
    fn test_load_from_file_accepts_pure_lines_alias_and_dry_run() {
        let mut file = NamedTempFile::new().unwrap();
        writeln!(file, "pure_lines = true\ndry_run = true").unwrap();
        file.flush().unwrap();
        let config = SplitConfig::from_file(&file.path().to_path_buf()).unwrap();
        assert!(config.use_pure_lines);
        assert!(config.dry_run);
    }

    #[test]
    fn test_load_from_file_rejects_unknown_strategy() {
        let mut file = NamedTempFile::new().unwrap();
        writeln!(file, "strategy = \"bogus\"").unwrap();
        file.flush().unwrap();
        let error = SplitConfig::from_file(&file.path().to_path_buf()).unwrap_err();
        assert!(error.to_string().contains("unknown split strategy"));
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
            Some(true),
            Some(true),
            None,
            None,
            None,
            None,
            None
        );
        config.merge_cli(&cli);
        assert_eq!(config.max_lines, 2000);
        assert_eq!(config.strategy(), Strategy::OnePerFile);
        assert!(!config.snake_case);
        assert!(!config.verify);
        assert!(config.dry_run);
        assert!(config.use_pure_lines);
    }
}
