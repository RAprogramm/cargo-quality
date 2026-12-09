// SPDX-FileCopyrightText: 2025 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Professional Rust code quality analysis with hardcoded standards.
//!
//! `cargo-quality` is a zero-configuration code quality tool that enforces
//! consistent standards across Rust projects. All rules are embedded in the
//! binary, ensuring uniform analysis across your entire codebase.

#![allow(
    clippy::pedantic,
    clippy::nursery,
    clippy::collapsible_if,
    clippy::too_many_arguments,
    clippy::needless_borrow,
    clippy::enum_glob_use,
    clippy::redundant_closure,
    clippy::redundant_closure_for_method_calls,
    clippy::type_repetition_in_bounds,
    clippy::explicit_iter_loop,
    clippy::uninlined_format_args,
    clippy::let_and_return,
    clippy::manual_map,
    clippy::manual_filter,
    clippy::manual_find,
    clippy::manual_filter_map,
    clippy::filter_map_bool_then,
    clippy::map_unwrap_or,
    clippy::manual_flatten,
    clippy::map_flatten,
    clippy::unnecessary_sort_by,
    clippy::unused_enumerate_index,
    clippy::needless_pass_by_ref_mut,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::missing_docs_in_private_items,
    clippy::doc_markdown,
    clippy::wildcard_imports,
    clippy::module_name_repetitions,
    clippy::must_use_candidate,
    clippy::missing_const_for_fn,
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    clippy::use_self,
    clippy::unused_async,
    clippy::await_holding_lock,
    clippy::if_same_then_else,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_lossless
)]
//! # Modules
//!
//! This library provides:
//!
//! - **[`analyzer`]** - Core trait and types for building analyzers
//! - **[`analyzers`]** - Built-in analyzers for common code quality issues
//! - **[`formatter`]** - Code formatting with hardcoded standards
//! - **[`differ`]** - Diff generation and visualization
//! - **[`report`]** - Analysis report generation
//! - **[`error`]** - Error types for quality operations
//! - **[`splitter`]** - Automatic splitting of large Rust files into submodules
//! - **[`pure_code`]** - Pure code line counting (excludes tests, docs,
//!   imports, blanks)
//!
//! # Quick Start
//!
//! Analyze code for path imports that should be extracted:
//!
//! ```rust
//! use cargo_quality::{analyzer::Analyzer, analyzers::PathImportAnalyzer};
//!
//! let analyzer = PathImportAnalyzer::new();
//! let code = r#"
//!     fn main() {
//!         let content = std::fs::read_to_string("file.txt");
//!     }
//! "#;
//! let ast = syn::parse_file(code).unwrap();
//! let result = analyzer.analyze(&ast, code).unwrap();
//!
//! assert!(!result.issues.is_empty());
//! assert!(result.issues[0].diagnostic.message.contains("Use import"));
//! ```
//!
//! # Available Analyzers
//!
//! | Analyzer | Description |
//! |----------|-------------|
//! | [`PathImportAnalyzer`] | Detects `std::fs::read` paths that should use `use` |
//! | [`FormatArgsAnalyzer`] | Finds `println!("{}", x)` that should use `{x}` |
//! | [`EmptyLinesAnalyzer`] | Finds empty lines in function bodies |
//! | [`InlineCommentsAnalyzer`] | Finds `//` comments that should be `///` |
//!
//! [`PathImportAnalyzer`]: analyzers::PathImportAnalyzer
//! [`FormatArgsAnalyzer`]: analyzers::FormatArgsAnalyzer
//! [`EmptyLinesAnalyzer`]: analyzers::EmptyLinesAnalyzer
//! [`InlineCommentsAnalyzer`]: analyzers::InlineCommentsAnalyzer
//!
//! # Running All Analyzers
//!
//! Use [`analyzers::default_analyzers()`] to get all built-in analyzers:
//!
//! ```rust
//! use cargo_quality::{analyzer::Analyzer, analyzers::default_analyzers};
//!
//! let code = r#"
//!     fn main() {
//!         let x = std::fs::read("file");
//!     }
//! "#;
//! let ast = syn::parse_file(code).unwrap();
//!
//! for analyzer in default_analyzers() {
//!     let result = analyzer.analyze(&ast, code).unwrap();
//!     println!("[{}] {} issues", analyzer.name(), result.issues.len());
//! }
//! ```
//!
//! # Custom Analyzers
//!
//! Implement the [`analyzer::Analyzer`] trait to create custom analyzers:
//!
//! ```rust
//! use cargo_quality::analyzer::{AnalysisResult, Analyzer};
//! use masterror::AppResult;
//! use syn::File;
//!
//! struct MyAnalyzer;
//!
//! impl Analyzer for MyAnalyzer {
//!     fn name(&self) -> &'static str {
//!         "my_analyzer"
//!     }
//!
//!     fn analyze(&self, _ast: &File, _content: &str) -> AppResult<AnalysisResult> {
//!         Ok(AnalysisResult::default())
//!     }
//! }
//! ```
//!
//! # Feature Flags
//!
//! This crate has no optional features. All functionality is enabled by
//! default.
//!
//! # Standards
//!
//! This tool enforces standards from [RustManifest](https://github.com/RAprogramm/RustManifest):
//!
//! - No inline `::` paths in code (use `use` statements)
//! - Named format arguments for readability
//! - No empty lines inside function bodies
//! - Doc comments only (no inline `//` comments)

pub mod analyzer;
pub mod analyzers;
pub mod cli;
pub mod constants;
pub mod differ;
pub mod error;
pub mod file_utils;
pub mod fixer;
pub mod formatter;
pub mod mod_rs;
pub mod pure_code;
pub mod report;
pub mod splitter;
