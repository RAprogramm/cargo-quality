// SPDX-FileCopyrightText: 2025 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Command-line interface definitions using clap.
//!
//! Defines the CLI structure for cargo-quality with support for check, fix,
//! and format subcommands. Uses clap derive macros for argument parsing.

use std::env::args;

use clap::{Parser, Subcommand};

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
        /// Path to file or directory to analyze
        path: String,

        /// Maximum lines per module file; defaults to config
        #[arg(long)]
        max_lines: Option<usize>,

        /// Maximum lines per impl block; defaults to config
        #[arg(long)]
        max_impl_lines: Option<usize>,

        /// Maximum lines per individual item in incremental splits
        #[arg(long)]
        max_item_lines: Option<usize>,

        /// Minimum number of items in generated modules
        #[arg(long)]
        min_items_per_module: Option<usize>,

        /// Module name template with {type} and {kind} placeholders
        #[arg(long)]
        module_name_template: Option<String>,

        /// Regex patterns for items that must stay in one module
        #[arg(long = "keep-together", value_name = "REGEX")]
        keep_together: Vec<String>,

        /// Regex patterns for items excluded from splitting
        #[arg(long = "exclude-pattern", value_name = "REGEX")]
        exclude_patterns: Vec<String>,

        /// Clustering strategy: one-per-file, type-centric, call-graph, hybrid
        #[arg(
            long,
            value_parser = ["one-per-file", "type-centric", "call-graph", "hybrid"]
        )]
        strategy: Option<String>,

        /// Use snake_case for module names; pass false to disable
        #[arg(long, num_args = 0..=1, default_missing_value = "true")]
        snake_case: Option<bool>,

        /// Run cargo check after split; pass false to disable
        #[arg(long, num_args = 0..=1, default_missing_value = "true")]
        verify: Option<bool>,

        /// Dry run - show what would be done without writing
        #[arg(short, long)]
        dry_run: bool,

        /// Recursively split all large files in directory
        #[arg(short, long)]
        recursive: bool,

        /// Use pure code lines for thresholds; pass false to disable
        #[arg(long, num_args = 0..=1, default_missing_value = "true")]
        pure_lines: Option<bool>,

        /// Configuration file path
        #[arg(short, long)]
        config: Option<String>
    },

    /// Watch directory for changes and auto-split large files
    Watch {
        /// Path to watch (default: current directory)
        #[arg(default_value = ".")]
        path: String,

        /// Maximum lines per module file; defaults to config
        #[arg(long)]
        max_lines: Option<usize>,

        /// Maximum lines per impl block; defaults to config
        #[arg(long)]
        max_impl_lines: Option<usize>,

        /// Maximum lines per individual item before considering a split
        #[arg(long)]
        max_item_lines: Option<usize>,

        /// Minimum number of items in a generated module
        #[arg(long)]
        min_items_per_module: Option<usize>,

        /// Module name template with {type}, {kind}, and {group} placeholders
        #[arg(long)]
        module_name_template: Option<String>,

        /// Regular expression for items that must stay in one module
        #[arg(long, value_name = "REGEX")]
        keep_together: Vec<String>,

        /// Regular expression for items excluded from splitting
        #[arg(long = "exclude-pattern", value_name = "REGEX")]
        exclude_patterns: Vec<String>,

        /// Clustering strategy: one-per-file, type-centric, call-graph, hybrid
        #[arg(
            long,
            value_parser = ["one-per-file", "type-centric", "call-graph", "hybrid"]
        )]
        strategy: Option<String>,

        /// Use snake_case for module names; pass false to disable
        #[arg(long, num_args = 0..=1, default_missing_value = "true")]
        snake_case: Option<bool>,

        /// Run cargo check after split; pass false to disable
        #[arg(long, num_args = 0..=1, default_missing_value = "true")]
        verify: Option<bool>,

        /// Debounce duration in milliseconds
        #[arg(long, default_value = "500")]
        debounce_ms: u64,

        /// Watch non-recursively
        #[arg(long)]
        no_recursive: bool,

        /// Configuration file path
        #[arg(short, long)]
        config: Option<String>,

        /// Use pure code lines for thresholds; pass false to disable
        #[arg(long, num_args = 0..=1, default_missing_value = "true")]
        pure_lines: Option<bool>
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

        /// Minimum total lines required for a file to be listed
        #[arg(long, default_value_t = 0)]
        min_lines: usize,

        /// Sort order: path, total, pure
        #[arg(long, default_value = "path", value_parser = ["path", "total", "pure"])]
        sort: String,

        /// Output format: text, json
        #[arg(long, default_value = "text", value_parser = ["text", "json"])]
        format: String
    },

    /// Cut a release: local checks, version bump, commit and push
    Release {
        /// Version bump: patch, minor, major, or an explicit X.Y.Z
        #[arg(default_value = "patch")]
        bump: String,

        /// Print the release plan without changing anything
        #[arg(short, long)]
        dry_run: bool,

        /// Skip local quality gates (CI runs the full suite)
        #[arg(long)]
        skip_checks: bool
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
    Elvish,
    Nushell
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

    #[test]
    fn test_cli_parsing_lines_defaults() {
        let args = QualityArgs::parse_from(["cargo-qual", "lines"]);
        match args.command {
            Command::Lines {
                path,
                min_lines,
                sort,
                format,
                ..
            } => {
                assert_eq!(path, ".");
                assert_eq!(min_lines, 0);
                assert_eq!(sort, "path");
                assert_eq!(format, "text");
            }
            _ => panic!("Expected Lines command")
        }
    }

    #[test]
    fn test_cli_parsing_split_overrides_are_optional() {
        let args = QualityArgs::parse_from([
            "cargo-qual",
            "split",
            "src",
            "--max-lines",
            "5",
            "--max-item-lines",
            "20",
            "--min-items-per-module",
            "2",
            "--module-name-template",
            "{type}_{kind}",
            "--keep-together",
            "Foo",
            "--exclude-pattern",
            "Bar",
            "--strategy",
            "one-per-file",
            "--verify=false",
            "--pure-lines=true"
        ]);
        match args.command {
            Command::Split {
                path,
                max_lines,
                max_item_lines,
                min_items_per_module,
                module_name_template,
                keep_together,
                exclude_patterns,
                strategy,
                verify,
                pure_lines,
                ..
            } => {
                assert_eq!(path, "src");
                assert_eq!(max_lines, Some(5));
                assert_eq!(max_item_lines, Some(20));
                assert_eq!(min_items_per_module, Some(2));
                assert_eq!(module_name_template, Some("{type}_{kind}".to_string()));
                assert_eq!(keep_together, vec!["Foo".to_string()]);
                assert_eq!(exclude_patterns, vec!["Bar".to_string()]);
                assert_eq!(strategy, Some("one-per-file".to_string()));
                assert_eq!(verify, Some(false));
                assert_eq!(pure_lines, Some(true));
            }
            _ => panic!("Expected Split command")
        }
    }

    #[test]
    fn test_cli_parsing_split_defaults_delegate_to_config() {
        let args = QualityArgs::parse_from(["cargo-qual", "split", "src"]);
        match args.command {
            Command::Split {
                max_lines,
                max_impl_lines,
                strategy,
                snake_case,
                verify,
                pure_lines,
                ..
            } => {
                assert!(max_lines.is_none());
                assert!(max_impl_lines.is_none());
                assert!(strategy.is_none());
                assert!(snake_case.is_none());
                assert!(verify.is_none());
                assert!(pure_lines.is_none());
            }
            _ => panic!("Expected Split command")
        }
    }

    #[test]
    fn test_cli_rejects_unknown_enums() {
        assert!(
            QualityArgs::try_parse_from(["cargo-qual", "split", "src", "--strategy", "bogus"])
                .is_err()
        );
        assert!(
            QualityArgs::try_parse_from(["cargo-qual", "lines", "src", "--format", "yaml"])
                .is_err()
        );
    }

    #[test]
    fn test_cli_parsing_lines_with_filter_and_sort() {
        let args = QualityArgs::parse_from([
            "cargo-qual",
            "lines",
            "src",
            "--min-lines",
            "500",
            "--sort",
            "total"
        ]);
        match args.command {
            Command::Lines {
                path,
                min_lines,
                sort,
                ..
            } => {
                assert_eq!(path, "src");
                assert_eq!(min_lines, 500);
                assert_eq!(sort, "total");
            }
            _ => panic!("Expected Lines command")
        }
    }
}
