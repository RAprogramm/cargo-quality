// SPDX-FileCopyrightText: 2025 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

use std::{
    io::{self, Write},
    path::Path,
    process::Command
};

use masterror::{AppError, AppResult};

use crate::{constants::rustfmt, error::IoError, file_utils::collect_rust_files};

/// Base style settings: line width, braces, and trailing commas.
#[derive(Debug, Clone)]
pub struct StyleConfig {
    pub trailing_comma:    &'static str,
    pub brace_style:       &'static str,
    pub max_width:         u32,
    pub unstable_features: bool
}

/// Struct layout settings: field alignment and literal formatting.
#[derive(Debug, Clone)]
pub struct StructConfig {
    pub struct_field_align_threshold: u32,
    pub struct_lit_single_line:       bool
}

/// Comment formatting settings.
#[derive(Debug, Clone)]
pub struct CommentsConfig {
    pub wrap_comments:               bool,
    pub format_code_in_doc_comments: bool
}

/// Import ordering and grouping settings.
#[derive(Debug, Clone)]
pub struct ImportsConfig {
    pub imports_granularity: &'static str,
    pub group_imports:       &'static str,
    pub reorder_imports:     bool
}

/// Rustfmt configuration settings.
///
/// This structure holds the hardcoded quality standards for Rust code
/// formatting, grouped by concern. All settings are based on project
/// conventions and ensure consistent formatting across all codebases without
/// requiring local .rustfmt.toml files.
#[derive(Debug, Clone)]
pub struct RustfmtConfig {
    pub style:    StyleConfig,
    pub structs:  StructConfig,
    pub comments: CommentsConfig,
    pub imports:  ImportsConfig
}

impl Default for RustfmtConfig {
    /// Creates the default configuration matching project quality standards.
    ///
    /// # Returns
    ///
    /// `RustfmtConfig` with hardcoded quality settings
    ///
    /// # Examples
    ///
    /// ```
    /// use cargo_quality::formatter::RustfmtConfig;
    /// let config = RustfmtConfig::default();
    /// assert_eq!(config.style.max_width, 99);
    /// ```
    fn default() -> Self {
        Self {
            style:    StyleConfig {
                trailing_comma:    rustfmt::TRAILING_COMMA,
                brace_style:       rustfmt::BRACE_STYLE,
                max_width:         rustfmt::MAX_WIDTH,
                unstable_features: rustfmt::UNSTABLE_FEATURES
            },
            structs:  StructConfig {
                struct_field_align_threshold: rustfmt::STRUCT_FIELD_ALIGN_THRESHOLD,
                struct_lit_single_line:       rustfmt::STRUCT_LIT_SINGLE_LINE
            },
            comments: CommentsConfig {
                wrap_comments:               rustfmt::WRAP_COMMENTS,
                format_code_in_doc_comments: rustfmt::FORMAT_CODE_IN_DOC_COMMENTS
            },
            imports:  ImportsConfig {
                imports_granularity: rustfmt::IMPORTS_GRANULARITY,
                group_imports:       rustfmt::GROUP_IMPORTS,
                reorder_imports:     rustfmt::REORDER_IMPORTS
            }
        }
    }
}

impl RustfmtConfig {
    /// Converts configuration to rustfmt command-line arguments.
    ///
    /// Generates a vector of `--config key=value` arguments that can be
    /// passed directly to `cargo +nightly fmt`.
    ///
    /// # Returns
    ///
    /// `Vec<String>` containing all configuration arguments
    ///
    /// # Examples
    ///
    /// ```
    /// use cargo_quality::formatter::RustfmtConfig;
    /// let config = RustfmtConfig::default();
    /// let args = config.to_args();
    /// assert!(args.contains(&"--config".to_string()));
    /// assert!(args.contains(&"max_width=99".to_string()));
    /// ```
    pub fn to_args(&self) -> Vec<String> {
        let settings = [
            format!("trailing_comma={}", self.style.trailing_comma),
            format!("brace_style={}", self.style.brace_style),
            format!(
                "struct_field_align_threshold={}",
                self.structs.struct_field_align_threshold
            ),
            format!("wrap_comments={}", self.comments.wrap_comments),
            format!(
                "format_code_in_doc_comments={}",
                self.comments.format_code_in_doc_comments
            ),
            format!(
                "struct_lit_single_line={}",
                self.structs.struct_lit_single_line
            ),
            format!("max_width={}", self.style.max_width),
            format!("imports_granularity={}", self.imports.imports_granularity),
            format!("group_imports={}", self.imports.group_imports),
            format!("reorder_imports={}", self.imports.reorder_imports),
            format!("unstable_features={}", self.style.unstable_features)
        ];
        let mut args = Vec::with_capacity(settings.len() * 2);
        for setting in settings {
            args.push("--config".to_string());
            args.push(setting);
        }
        args
    }
}

/// Runs cargo +nightly fmt with hardcoded quality configuration.
///
/// Executes rustfmt with project-defined quality standards, ignoring any
/// local .rustfmt.toml files. This ensures consistent formatting across
/// all projects without configuration file duplication.
///
/// # Returns
///
/// `AppResult<()>` - Ok if formatting succeeds, error otherwise
///
/// # Examples
///
/// ```no_run
/// use cargo_quality::formatter::format_code;
/// format_code()?;
/// # Ok::<(), masterror::AppError>(())
/// ```
pub fn format_code() -> AppResult<()> {
    let config = RustfmtConfig::default();
    let args = config.to_args();
    let mut command = Command::new("cargo");
    command.arg("+nightly").arg("fmt").arg("--");
    for arg in args {
        command.arg(arg);
    }
    let status = command.status().map_err(IoError::from)?;
    if status.success() {
        io::stdout()
            .lock()
            .write_all(b"Code formatted successfully\n")
            .map_err(IoError::from)?;
        Ok(())
    } else {
        Err(IoError::from(std::io::Error::other(format!(
            "cargo fmt failed with status: {}",
            status
        )))
        .into())
    }
}

/// Build the nightly rustfmt invocation used for path-scoped formatting.
///
/// Unstable rustfmt options such as `imports_granularity` and
/// `group_imports` are only honoured by the nightly channel, so the stable
/// binary would silently ignore the configured standards.
///
/// # Returns
///
/// A command configured to run `rustfmt` from the nightly toolchain.
fn nightly_rustfmt_command() -> Command {
    let mut command = Command::new("rustup");
    command.arg("run").arg("nightly").arg("rustfmt");
    command
}

/// Format Rust files under a path with hardcoded quality settings.
///
/// Only Rust sources are touched; every other file under the path is
/// ignored. The nightly toolchain is required because the configured
/// standards rely on unstable rustfmt options.
///
/// # Arguments
///
/// * `path` - Rust file or directory to format.
///
/// # Returns
///
/// `AppResult<()>` - Ok when all selected files are formatted.
///
/// # Errors
///
/// Returns an error when the path contains no Rust files, when the nightly
/// toolchain is unavailable, or when rustfmt fails.
///
/// # Example
///
/// ```no_run
/// use std::path::Path;
///
/// use cargo_quality::formatter::format_code_at;
///
/// format_code_at(Path::new("src"))?;
/// # Ok::<(), masterror::AppError>(())
/// ```
pub fn format_code_at(path: &Path) -> AppResult<()> {
    let files = if path.is_file() {
        vec![path.to_path_buf()]
    } else {
        collect_rust_files(&path.to_string_lossy())?
    };
    if files.is_empty() {
        return Err(AppError::validation(format!(
            "No Rust files found in {}",
            path.display()
        )));
    }
    let config = RustfmtConfig::default();
    let mut command = nightly_rustfmt_command();
    command.arg("--edition").arg("2024");
    for file in &files {
        command.arg(file);
    }
    for arg in config.to_args() {
        command.arg(arg);
    }
    let status = command.status().map_err(|error| {
        AppError::validation(format!(
            "Nightly rustfmt is unavailable: {error}. \
             Install rustup and the nightly toolchain to run cargo qual fmt."
        ))
    })?;
    if !status.success() {
        return Err(IoError::from(std::io::Error::other(format!(
            "rustfmt failed with status: {status}"
        )))
        .into());
    }
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "Formatted {} Rust files", files.len()).map_err(IoError::from)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn test_default_config() {
        let config = RustfmtConfig::default();
        assert_eq!(config.style.max_width, 99);
        assert_eq!(config.style.trailing_comma, "Never");
        assert_eq!(config.style.brace_style, "SameLineWhere");
        assert_eq!(config.imports.imports_granularity, "Crate");
        assert_eq!(config.imports.group_imports, "StdExternalCrate");
        assert!(config.comments.wrap_comments);
        assert!(config.comments.format_code_in_doc_comments);
        assert!(!config.structs.struct_lit_single_line);
        assert!(config.imports.reorder_imports);
        assert!(config.style.unstable_features);
    }

    #[test]
    fn test_config_to_args() {
        let config = RustfmtConfig::default();
        let args = config.to_args();
        assert!(args.contains(&"--config".to_string()));
        assert!(args.contains(&"max_width=99".to_string()));
        assert!(args.contains(&"trailing_comma=Never".to_string()));
        assert!(args.contains(&"brace_style=SameLineWhere".to_string()));
        assert!(args.contains(&"imports_granularity=Crate".to_string()));
        assert!(args.contains(&"group_imports=StdExternalCrate".to_string()));
    }

    #[test]
    fn test_config_to_args_count() {
        let config = RustfmtConfig::default();
        let args = config.to_args();
        assert_eq!(args.len(), 22);
    }

    #[test]
    fn test_config_to_args_pairs() {
        let config = RustfmtConfig::default();
        let args = config.to_args();
        for i in (0..args.len()).step_by(2) {
            assert_eq!(args[i], "--config");
            assert!(args[i + 1].contains('='));
        }
    }

    #[test]
    fn test_format_code_at_rejects_empty_directory() {
        let temp = tempfile::TempDir::new().unwrap();
        let result = format_code_at(temp.path());
        assert!(result.is_err());
    }

    #[test]
    fn test_format_code_at_formats_selected_file() {
        let temp = tempfile::TempDir::new().unwrap();
        let path = temp.path().join("sample.rs");
        fs::write(&path, "pub fn value()->i32{42}\n").unwrap();
        let result = format_code_at(&path);
        assert!(result.is_ok());
        let formatted = fs::read_to_string(&path).unwrap();
        assert!(formatted.contains("pub fn value() -> i32"));
    }

    #[test]
    fn test_nightly_rustfmt_command_targets_nightly_channel() {
        let command = nightly_rustfmt_command();
        let program = command.get_program().to_string_lossy().to_string();
        let arguments: Vec<_> = command
            .get_args()
            .map(|argument| argument.to_string_lossy().to_string())
            .collect();
        assert_eq!(program, "rustup");
        assert_eq!(arguments, vec!["run", "nightly", "rustfmt"]);
    }
}
