// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Centralized constants for default configuration values.
//!
//! This module serves as the single source of truth for all default
//! configuration values used across the CLI, splitter, and other components.
//!
//! Package metadata is sourced from Cargo.toml at compile time via `env!`
//! macros.

/// Package version from Cargo.toml.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Package name from Cargo.toml.
pub const NAME: &str = env!("CARGO_PKG_NAME");

/// Package description from Cargo.toml.
pub const DESCRIPTION: &str = env!("CARGO_PKG_DESCRIPTION");

/// Package authors from Cargo.toml.
pub const AUTHORS: &str = env!("CARGO_PKG_AUTHORS");

/// Package repository URL from Cargo.toml.
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// Package homepage from Cargo.toml.
pub const HOMEPAGE: &str = env!("CARGO_PKG_HOMEPAGE");

/// Default maximum lines per module file.
pub const DEFAULT_MAX_LINES: usize = 1000;

/// Default maximum lines per impl block before splitting.
pub const DEFAULT_MAX_IMPL_LINES: usize = 500;

/// Default clustering strategy.
pub const DEFAULT_STRATEGY: &str = "hybrid";

/// Default snake_case setting for module names.
pub const DEFAULT_SNAKE_CASE: bool = true;

/// Default type module suffix.
pub const DEFAULT_TYPE_SUFFIX: &str = "_type";

/// Default impl module suffix.
pub const DEFAULT_IMPL_SUFFIX: &str = "_impl";

/// Default preserve comments setting.
pub const DEFAULT_PRESERVE_COMMENTS: bool = true;

/// Default format output setting.
pub const DEFAULT_FORMAT: bool = true;

/// Default verify (cargo check) setting.
pub const DEFAULT_VERIFY: bool = true;

/// Default dry run setting.
pub const DEFAULT_DRY_RUN: bool = false;

/// Default pure lines setting.
pub const DEFAULT_USE_PURE_LINES: bool = false;

/// Default maximum lines per individual item before considering split.
pub const DEFAULT_MAX_ITEM_LINES: usize = 300;

/// Default minimum items per module to avoid tiny files.
pub const DEFAULT_MIN_ITEMS_PER_MODULE: usize = 2;

/// Default module name template.
pub const DEFAULT_MODULE_NAME_TEMPLATE: &str = "{type}_{kind}";

/// Default keep-together patterns (regex).
pub const DEFAULT_KEEP_TOGETHER: &[&str] = &[];

/// Default exclude patterns (regex).
pub const DEFAULT_EXCLUDE_PATTERNS: &[&str] = &[];

/// String representation of DEFAULT_MAX_LINES for clap.
pub const DEFAULT_MAX_LINES_STR: &str = "1000";

/// String representation of DEFAULT_MAX_IMPL_LINES for clap.
pub const DEFAULT_MAX_IMPL_LINES_STR: &str = "500";

/// String representation of DEFAULT_MAX_ITEM_LINES for clap.
pub const DEFAULT_MAX_ITEM_LINES_STR: &str = "300";

/// String representation of DEFAULT_MIN_ITEMS_PER_MODULE for clap.
pub const DEFAULT_MIN_ITEMS_PER_MODULE_STR: &str = "2";

/// String representation of DEFAULT_SNAKE_CASE for clap.
pub const DEFAULT_SNAKE_CASE_STR: &str = "true";

/// String representation of DEFAULT_VERIFY for clap.
pub const DEFAULT_VERIFY_STR: &str = "true";

/// String representation of DEFAULT_USE_PURE_LINES for clap.
pub const DEFAULT_USE_PURE_LINES_STR: &str = "false";

/// Rustfmt configuration constants.
pub mod rustfmt {
    /// Trailing comma style.
    pub const TRAILING_COMMA: &str = "Never";
    /// Brace style.
    pub const BRACE_STYLE: &str = "SameLineWhere";
    /// Default max width.
    pub const MAX_WIDTH: u32 = 99;
    /// Unstable features enabled.
    pub const UNSTABLE_FEATURES: bool = true;
    /// Struct field align threshold.
    pub const STRUCT_FIELD_ALIGN_THRESHOLD: u32 = 20;
    /// Struct lit single line.
    pub const STRUCT_LIT_SINGLE_LINE: bool = false;
    /// Wrap comments.
    pub const WRAP_COMMENTS: bool = true;
    /// Format code in doc comments.
    pub const FORMAT_CODE_IN_DOC_COMMENTS: bool = true;
    /// Imports granularity.
    pub const IMPORTS_GRANULARITY: &str = "Crate";
    /// Group imports.
    pub const GROUP_IMPORTS: &str = "StdExternalCrate";
    /// Reorder imports.
    pub const REORDER_IMPORTS: bool = true;
}
