// SPDX-FileCopyrightText: 2025 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Command-line interface definitions using clap.
//!
//! Defines the CLI structure for cargo-quality with support for check, fix,
//! and format subcommands. Uses clap derive macros for argument parsing.

use std::env::args;

use clap::{Parser, Subcommand};

use crate::constants;

/// Quality analysis and fixes for Rust code.
///
/// Main argument structure containing the subcommand to execute.
#[derive(Parser, Debug)]
#[command(name = "cargo-qual")]
#[command(bin_name = "cargo qual")]
#[command(author, version, about, long_about = None)]
#[command(disable_help_flag = true, disable_help_subcommand = true)]
pub struct QualityArgs {
    /// Subcommand to execute
    #[command(subcommand)]
    pub command: Command
}

/// Available quality analysis commands.
///
/// Each variant represents a different operation mode:
/// - Check: Report issues without modifications
/// - Fix: Apply automatic fixes
/// - Format: Format code according to rules
#[derive(Subcommand, Debug)]
pub enum Command {
    /// Check code quality without modifying files
    Check {
        /// Path to analyze (default: current directory)
        #[arg(default_value = ".")]
        path: String,

        /// Show detailed output
        #[arg(short, long)]
        verbose: bool,

        /// Run specific analyzer only (e.g., inline_comments, empty_lines)
        #[arg(short, long)]
        analyzer: Option<String>,

        /// Enable colored output
        #[arg(short, long)]
        color: bool
    },

    /// Automatically fix quality issues
    Fix {
        /// Path to analyze (default: current directory)
        #[arg(default_value = ".")]
        path: String,

        /// Dry run - show changes without applying
        #[arg(short, long)]
        dry_run: bool,

        /// Run specific analyzer only (e.g., inline_comments, empty_lines)
        #[arg(short, long)]
        analyzer: Option<String>
    },

    /// Format code according to quality rules
    Format {
        /// Path to analyze (default: current directory)
        #[arg(default_value = ".")]
        path: String
    },

    /// Format code using cargo +nightly fmt with project configuration
    Fmt {
        /// Path to format (default: current directory)
        #[arg(default_value = ".")]
        path: String
    },

    /// Show diff of proposed changes before applying
    Diff {
        /// Path to analyze (default: current directory)
        #[arg(default_value = ".")]
        path: String,

        /// Show brief summary only
        #[arg(short, long)]
        summary: bool,

        /// Interactive mode - select changes to apply
        #[arg(short, long)]
        interactive: bool,

        /// Run specific analyzer only (e.g., inline_comments, empty_lines)
        #[arg(short, long)]
        analyzer: Option<String>,

        /// Enable colored output
        #[arg(short, long)]
        color: bool
    },

    /// Display beautiful help with examples and usage
    Help,

    /// Generate shell completions
    Completions {
        /// Shell to generate completions for
        #[arg(value_enum)]
        shell: Shell
    },

    /// Setup shell completions automatically
    Setup,

    /// Find and fix mod.rs files (convert to modern module style)
    ModRs {
        /// Path to analyze (default: current directory)
        #[arg(default_value = ".")]
        path: String,

        /// Apply fixes automatically
        #[arg(long)]
        fix: bool
    },

    /// Split large Rust files into submodules
    Split {
        /// Path to analyze (default: current directory)
        #[arg(default_value = ".")]
        path: String,

        /// Maximum lines per module file
        #[arg(long, default_value = constants::DEFAULT_MAX_LINES_STR)]
        max_lines: usize,

        /// Maximum lines per impl block before splitting
        #[arg(long, default_value = constants::DEFAULT_MAX_IMPL_LINES_STR)]
        max_impl_lines: usize,

        /// Clustering strategy: one-per-file, type-centric, call-graph, hybrid
        #[arg(long, default_value = constants::DEFAULT_STRATEGY)]
        strategy: String,

        /// Use snake_case for module names
        #[arg(long, default_value = constants::DEFAULT_SNAKE_CASE_STR)]
        snake_case: bool,

        /// Run cargo check after split to verify
        #[arg(long, default_value = constants::DEFAULT_VERIFY_STR)]
        verify: bool,

        /// Dry run - show what would be done without writing
        #[arg(short, long)]
        dry_run: bool,

        /// Recursively split all large files in directory
        #[arg(short, long)]
        recursive: bool,

        /// Use pure code lines (exclude tests, docs, imports, blanks) for
        /// thresholds
        #[arg(long, default_value = constants::DEFAULT_USE_PURE_LINES_STR)]
        pure_lines: bool,

        /// Configuration file path
        #[arg(short, long)]
        config: Option<String>
    },

    /// Count pure code lines (excluding tests, docs, imports, blanks)
    Lines {
        /// Path to analyze (default: current directory)
        #[arg(default_value = ".")]
        path: String,

        /// Include documentation lines in count
        #[arg(long, default_value_t = false)]
        include_docs: bool,

        /// Include test lines in count
        #[arg(long, default_value_t = false)]
        include_tests: bool,

        /// Include import lines in count
        #[arg(long, default_value_t = false)]
        include_imports: bool,

        /// Include module declarations in count
        #[arg(long, default_value_t = false)]
        include_mods: bool,

        /// Include blank lines in count
        #[arg(long, default_value_t = false)]
        include_blanks: bool,

        /// Output format: text, json
        #[arg(long, default_value = "text")]
        format: String
    }
}

/// Supported shells for completion generation
#[derive(Debug, Clone, clap::ValueEnum)]
#[allow(clippy::enum_variant_names)]
pub enum Shell {
    Bash,
    Fish,
    Zsh,
    PowerShell,
    Elvish
}

impl QualityArgs {
    /// Parse command-line arguments.
    ///
    /// Handles both `cargo qual <cmd>` and direct `cargo-qual <cmd>`
    /// invocations.
    ///
    /// # Returns
    ///
    /// Parsed `QualityArgs` with selected subcommand
    ///
    /// # Notes
    ///
    /// - cargo passes "qual" as first arg when running `cargo qual`
    pub fn parse_args() -> Self {
        let mut args: Vec<String> = args().collect();
        if args.len() > 1 && args[1] == "qual" {
            args.remove(1);
        }
        Self::parse_from(args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cli_parsing_check() {
        let args = QualityArgs::parse_from(["cargo-qual", "check", "src"]);
        match args.command {
            Command::Check {
                path,
                verbose,
                analyzer,
                color
            } => {
                assert_eq!(path, "src");
                assert!(!verbose);
                assert!(analyzer.is_none());
                assert!(!color);
            }
            _ => panic!("Expected Check command")
        }
    }

    #[test]
    fn test_cli_parsing_fix() {
        let args = QualityArgs::parse_from(["cargo-qual", "fix", "--dry-run"]);
        match args.command {
            Command::Fix {
                path,
                dry_run,
                analyzer
            } => {
                assert_eq!(path, ".");
                assert!(dry_run);
                assert!(analyzer.is_none());
            }
            _ => panic!("Expected Fix command")
        }
    }

    #[test]
    fn test_cli_parsing_format() {
        let args = QualityArgs::parse_from(["cargo-qual", "format"]);
        match args.command {
            Command::Format {
                path
            } => {
                assert_eq!(path, ".");
            }
            _ => panic!("Expected Format command")
        }
    }

    #[test]
    fn test_cli_parsing_check_verbose() {
        let args = QualityArgs::parse_from(["cargo-qual", "check", "--verbose"]);
        match args.command {
            Command::Check {
                path,
                verbose,
                analyzer,
                color
            } => {
                assert_eq!(path, ".");
                assert!(verbose);
                assert!(analyzer.is_none());
                assert!(!color);
            }
            _ => panic!("Expected Check command")
        }
    }

    #[test]
    fn test_cli_parsing_fix_no_dry_run() {
        let args = QualityArgs::parse_from(["cargo-qual", "fix"]);
        match args.command {
            Command::Fix {
                path,
                dry_run,
                analyzer
            } => {
                assert_eq!(path, ".");
                assert!(!dry_run);
                assert!(analyzer.is_none());
            }
            _ => panic!("Expected Fix command")
        }
    }

    #[test]
    fn test_cli_parsing_format_with_path() {
        let args = QualityArgs::parse_from(["cargo-qual", "format", "src/"]);
        match args.command {
            Command::Format {
                path
            } => {
                assert_eq!(path, "src/");
            }
            _ => panic!("Expected Format command")
        }
    }

    #[test]
    fn test_cli_parsing_fmt() {
        let args = QualityArgs::parse_from(["cargo-qual", "fmt"]);
        match args.command {
            Command::Fmt {
                path
            } => {
                assert_eq!(path, ".");
            }
            _ => panic!("Expected Fmt command")
        }
    }

    #[test]
    fn test_cli_parsing_fmt_with_path() {
        let args = QualityArgs::parse_from(["cargo-qual", "fmt", "src/"]);
        match args.command {
            Command::Fmt {
                path
            } => {
                assert_eq!(path, "src/");
            }
            _ => panic!("Expected Fmt command")
        }
    }

    #[test]
    fn test_cli_parsing_help() {
        let args = QualityArgs::parse_from(["cargo-qual", "help"]);
        match args.command {
            Command::Help => {}
            _ => panic!("Expected Help command")
        }
    }

    #[test]
    fn test_cli_parsing_diff() {
        let args = QualityArgs::parse_from(["cargo-qual", "diff"]);
        match args.command {
            Command::Diff {
                path,
                summary,
                interactive,
                analyzer,
                color
            } => {
                assert_eq!(path, ".");
                assert!(!summary);
                assert!(!interactive);
                assert!(analyzer.is_none());
                assert!(!color);
            }
            _ => panic!("Expected Diff command")
        }
    }

    #[test]
    fn test_cli_parsing_diff_summary() {
        let args = QualityArgs::parse_from(["cargo-qual", "diff", "--summary"]);
        match args.command {
            Command::Diff {
                path,
                summary,
                interactive,
                analyzer,
                color
            } => {
                assert_eq!(path, ".");
                assert!(summary);
                assert!(!interactive);
                assert!(analyzer.is_none());
                assert!(!color);
            }
            _ => panic!("Expected Diff command")
        }
    }

    #[test]
    fn test_cli_parsing_diff_interactive() {
        let args = QualityArgs::parse_from(["cargo-qual", "diff", "--interactive"]);
        match args.command {
            Command::Diff {
                path,
                summary,
                interactive,
                analyzer,
                color
            } => {
                assert_eq!(path, ".");
                assert!(!summary);
                assert!(interactive);
                assert!(analyzer.is_none());
                assert!(!color);
            }
            _ => panic!("Expected Diff command")
        }
    }

    #[test]
    fn test_cli_parsing_diff_with_path() {
        let args = QualityArgs::parse_from(["cargo-qual", "diff", "src/"]);
        match args.command {
            Command::Diff {
                path,
                summary,
                interactive,
                analyzer,
                color
            } => {
                assert_eq!(path, "src/");
                assert!(!summary);
                assert!(!interactive);
                assert!(analyzer.is_none());
                assert!(!color);
            }
            _ => panic!("Expected Diff command")
        }
    }

    #[test]
    fn test_cli_parsing_completions() {
        let args = QualityArgs::parse_from(["cargo-qual", "completions", "fish"]);
        match args.command {
            Command::Completions {
                shell
            } => match shell {
                Shell::Fish => {}
                _ => panic!("Expected Fish shell")
            },
            _ => panic!("Expected Completions command")
        }
    }

    #[test]
    fn test_cli_parsing_check_with_analyzer() {
        let args =
            QualityArgs::parse_from(["cargo-qual", "check", "--analyzer", "inline_comments"]);
        match args.command {
            Command::Check {
                path,
                verbose,
                analyzer,
                color
            } => {
                assert_eq!(path, ".");
                assert!(!verbose);
                assert_eq!(analyzer, Some("inline_comments".to_string()));
                assert!(!color);
            }
            _ => panic!("Expected Check command")
        }
    }
}
