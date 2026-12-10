// SPDX-FileCopyrightText: 2025 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Path import analyzer for detecting inline path usage.
//!
//! This analyzer identifies module paths with `::` that should be moved to
//! import statements. It distinguishes between:
//! - Free functions from absolute module paths (should be imported)
//! - Associated functions on types (should NOT be imported)
//! - Enum variants (should NOT be imported)
//! - Associated constants (should NOT be imported)
//!
//! Only absolute paths — rooted at `std`, `core`, `alloc`, or `crate` — are
//! rewritten. Relative paths (including `self::` and `super::`) resolve
//! against the module they appear in, so hoisting them into a `use` statement
//! would change their meaning.
//!
//! Fixes are scope-aware: each rewrite consults a per-module symbol table
//! built from the file (item definitions, `use`-bound names, glob imports,
//! and local bindings), the required `use` statement is inserted into the
//! module containing the rewritten path, and a rewrite is skipped whenever
//! the bare name could collide with or silently rebind an existing name.

use std::{
    collections::{HashMap, HashSet},
    ops::Range
};

use masterror::AppResult;
use syn::{ExprPath, File, Item, ItemUse, Path, UseTree, spanned::Spanned, visit::Visit};

use crate::{
    analyzer::{AnalysisResult, Analyzer, Fix, ImportEdit, Issue, Suggestion, TextEdit},
    fixer::import_insertion_offset
};

#[cfg(test)]
mod tests {
    use syn::parse_quote;

    use super::*;
    use crate::fixer::apply_suggestions;

    #[test]
    fn test_analyzer_name() {
        let analyzer = PathImportAnalyzer::new();
        assert_eq!(analyzer.name(), "path_import");
    }

    #[test]
    fn test_detect_path_separator() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let content = std::fs::read_to_string("file.txt");
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert!(!result.issues.is_empty());
    }

    #[test]
    fn test_ignore_enum_variants() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let err = AppError::NotFound;
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert_eq!(result.issues.len(), 0);
    }

    #[test]
    fn test_detect_stdlib_free_functions() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let content = std::fs::read_to_string("file.txt");
                let result = std::io::stdin();
                let data = core::mem::size_of::<u32>();
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert_eq!(result.issues.len(), 3);
    }

    #[test]
    fn test_ignore_associated_functions() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let v = Vec::new();
                let s = String::from("hello");
                let p = PathBuf::from("/path");
                let m = std::collections::HashMap::new();
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert_eq!(result.issues.len(), 0);
    }

    #[test]
    fn test_ignore_option_result_variants() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let x = Option::Some(42);
                let y = Option::None;
                let ok = Result::Ok(1);
                let err = Result::Err("error");
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert_eq!(result.issues.len(), 0);
    }

    #[test]
    fn test_ignore_associated_constants() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let max = u32::MAX;
                let min = i64::MIN;
                let pi = f64::consts::PI;
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert_eq!(result.issues.len(), 0);
    }

    #[test]
    fn test_ignore_relative_module_paths() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let data = helpers::io::load("file");
                let more = my_mod::sub::func();
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert_eq!(result.issues.len(), 0);
    }

    #[test]
    fn test_ignore_super_and_self_paths() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            mod inner {
                fn f() {
                    super::helpers::run();
                    self::local::call();
                }
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert_eq!(result.issues.len(), 0);
    }

    #[test]
    fn test_detect_crate_rooted_paths() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                crate::util::helper();
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert_eq!(result.issues.len(), 1);
    }

    #[test]
    fn test_mixed_scenarios() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let content = std::fs::read_to_string("file.txt");
                let v = Vec::new();
                let opt = Option::Some(42);
                let max = u32::MAX;
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert_eq!(result.issues.len(), 1);
    }

    fn apply_fix(content: &str) -> (usize, String) {
        let analyzer = PathImportAnalyzer::new();
        let ast = syn::parse_file(content).unwrap();
        let suggestions = analyzer.suggestions(&ast, content).unwrap();
        let fixed = suggestions.len();
        let output = apply_suggestions(content, &suggestions);
        (fixed, output)
    }

    #[test]
    fn test_fix_rewrites_path_and_adds_import() {
        let content = "fn main() {\n    let content = std::fs::read_to_string(\"file.txt\");\n}\n";
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 1);
        assert!(output.contains("use std::fs::read_to_string;"));
        assert!(output.contains("read_to_string(\"file.txt\")"));
        assert!(!output.contains("std::fs::read_to_string("));
    }

    #[test]
    fn test_fix_preserves_comments_and_blank_lines() {
        let content = concat!(
            "// top comment\n",
            "fn main() {\n",
            "    // inline note\n",
            "    let x = std::fs::read_to_string(\"f\");\n",
            "\n",
            "    let _ = x;\n",
            "}\n"
        );
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 1);
        assert!(output.contains("// top comment"), "top comment preserved");
        assert!(
            output.contains("// inline note"),
            "inline comment preserved"
        );
        assert!(
            output.contains("\n\n    let _ = x;"),
            "blank line preserved"
        );
        assert!(output.contains("use std::fs::read_to_string;"));
        assert!(output.contains("let x = read_to_string(\"f\");"));
    }

    #[test]
    fn test_fix_returns_zero_without_issues() {
        let content = "fn main() {\n    let v = Vec::new();\n}\n";
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 0);
        assert_eq!(output, content);
    }

    #[test]
    fn test_fix_dedups_repeated_import() {
        let content = concat!(
            "fn main() {\n",
            "    let a = std::fs::read_to_string(\"a\");\n",
            "    let b = std::fs::read_to_string(\"b\");\n",
            "}\n"
        );
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 2);
        assert_eq!(output.matches("use std::fs::read_to_string;").count(), 1);
    }

    #[test]
    fn test_fix_skips_short_name_collision() {
        let content = concat!(
            "fn main() {\n",
            "    let a = std::fs::read(\"x\");\n",
            "    let b = crate::helpers::read(\"y\");\n",
            "}\n"
        );
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 0);
        assert!(output.contains("std::fs::read(\"x\")"));
        assert!(output.contains("crate::helpers::read(\"y\")"));
        assert!(!output.contains("use std::fs::read;"));
        assert!(!output.contains("use crate::helpers::read;"));
    }

    #[test]
    fn test_fix_same_path_repeated_is_not_collision() {
        let content = concat!(
            "fn main() {\n",
            "    let a = std::fs::read(\"x\");\n",
            "    let b = std::fs::read(\"y\");\n",
            "}\n"
        );
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 2);
        assert_eq!(output.matches("use std::fs::read;").count(), 1);
    }

    #[test]
    fn test_fix_preserves_generic_arguments() {
        let content = "fn main() {\n    let size = core::mem::size_of::<u32>();\n}\n";
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 1);
        assert!(output.contains("use core::mem::size_of;"));
        assert!(output.contains("size_of::<u32>()"));
    }

    #[test]
    fn test_fix_skips_name_bound_by_existing_import() {
        let content =
            "use crate::util::read;\n\nfn main() {\n    let a = std::fs::read(\"x\");\n}\n";
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 0);
        assert_eq!(output, content);
    }

    #[test]
    fn test_fix_skips_already_imported_path() {
        let content = "use std::fs::read;\n\nfn main() {\n    let a = std::fs::read(\"x\");\n}\n";
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 0);
        assert_eq!(output, content);
    }

    #[test]
    fn test_fix_skips_name_bound_by_local_fn() {
        let content = concat!(
            "fn read(path: &str) -> &str {\n",
            "    path\n",
            "}\n",
            "\n",
            "fn main() {\n",
            "    let a = std::fs::read(\"x\");\n",
            "}\n"
        );
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 0);
        assert_eq!(output, content);
    }

    #[test]
    fn test_fix_skips_name_bound_by_local_binding() {
        let content = concat!(
            "fn main() {\n",
            "    let read = 1;\n",
            "    let a = std::fs::read(\"x\");\n",
            "    let _ = read;\n",
            "}\n"
        );
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 0);
        assert_eq!(output, content);
    }

    #[test]
    fn test_fix_skips_module_with_foreign_glob() {
        let content = "use helpers::*;\n\nfn main() {\n    let a = std::fs::read(\"x\");\n}\n";
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 0);
        assert_eq!(output, content);
    }

    #[test]
    fn test_fix_inserts_import_into_nested_module() {
        let content = concat!(
            "fn top() {\n",
            "    let a = std::fs::read_to_string(\"a\");\n",
            "}\n",
            "\n",
            "mod inner {\n",
            "    fn f() {\n",
            "        let b = std::fs::read_to_string(\"b\");\n",
            "    }\n",
            "}\n"
        );
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 2);
        assert_eq!(output.matches("use std::fs::read_to_string;").count(), 2);
        assert!(!output.contains("std::fs::read_to_string("));
        let import_pos = output.find("mod inner").unwrap();
        assert!(
            output[import_pos..].contains("use std::fs::read_to_string;"),
            "nested module receives its own import"
        );
    }

    #[test]
    fn test_fix_respects_names_inherited_via_super_glob() {
        let content = concat!(
            "fn read() {}\n",
            "\n",
            "mod inner {\n",
            "    use super::*;\n",
            "\n",
            "    fn f() {\n",
            "        let x = std::fs::read(\"f\");\n",
            "    }\n",
            "}\n"
        );
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 0);
        assert_eq!(output, content);
    }

    #[test]
    fn test_fix_skips_when_descendant_uses_name_bare() {
        let content = concat!(
            "fn parent_call() {\n",
            "    let a = std::fs::read(\"f\");\n",
            "}\n",
            "\n",
            "mod inner {\n",
            "    use super::*;\n",
            "\n",
            "    fn g() {\n",
            "        read(\"x\");\n",
            "    }\n",
            "}\n"
        );
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 0);
        assert_eq!(output, content);
    }

    #[test]
    fn test_fix_allows_test_module_with_super_glob() {
        let content = concat!(
            "fn top() {\n",
            "    let a = std::fs::read_to_string(\"a\");\n",
            "}\n",
            "\n",
            "mod tests {\n",
            "    use super::*;\n",
            "\n",
            "    fn t() {\n",
            "        let b = std::fs::read_to_string(\"b\");\n",
            "    }\n",
            "}\n"
        );
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 2);
        assert!(!output.contains("std::fs::read_to_string("));
    }

    #[test]
    fn test_fix_crate_rooted_path() {
        let content = "fn main() {\n    crate::util::helper();\n}\n";
        let (fixed, output) = apply_fix(content);
        assert_eq!(fixed, 1);
        assert!(output.contains("use crate::util::helper;"));
        assert!(output.contains("    helper();"));
    }

    #[test]
    fn test_default_implementation() {
        let analyzer = PathImportAnalyzer;
        assert_eq!(analyzer.name(), "path_import");
    }

    #[test]
    fn test_single_segment_path() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                println!("test");
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert_eq!(result.issues.len(), 0);
    }

    #[test]
    fn test_core_module_functions() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let size = core::mem::size_of::<u32>();
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert!(!result.issues.is_empty());
    }

    #[test]
    fn test_alloc_module_functions() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let data = alloc::format::format(format_args!("test"));
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert!(!result.issues.is_empty());
    }

    #[test]
    fn test_two_segment_path() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let x = fs::read("file");
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert_eq!(result.issues.len(), 0);
    }

    #[test]
    fn test_screaming_snake_case_constant() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let x = std::u32::MAX_VALUE;
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert_eq!(result.issues.len(), 0);
    }

    #[test]
    fn test_result_fixable_count() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let a = std::fs::read_to_string("f");
                let b = std::io::stdin();
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert_eq!(result.fixable_count, result.issues.len());
    }

    #[test]
    fn test_issue_format() {
        let analyzer = PathImportAnalyzer::new();
        let code: File = parse_quote! {
            fn main() {
                let x = std::fs::read("file");
            }
        };
        let result = analyzer.analyze(&code, "").unwrap();
        assert!(!result.issues.is_empty());
        let issue = &result.issues[0];
        assert!(
            issue
                .diagnostic
                .message
                .contains("Use import instead of path")
        );
        assert!(issue.fix.is_available());
        if let Some((import, pattern, replacement)) = issue.fix.as_import() {
            assert!(import.contains("use"));
            assert_eq!(pattern, "std::fs::read");
            assert_eq!(replacement, "read");
        } else {
            panic!("Expected Fix::WithImport");
        }
    }
}

// === cargo-quality: generated submodules ===
mod body_collector;
mod candidate;
mod functions;
mod module_scope;
mod path_import_analyzer;
mod path_visitor;
mod symbol_table;

use body_collector::BodyCollector;
use candidate::Candidate;
use functions::{item_bound_name, path_to_string};
use module_scope::ModuleScope;
pub use path_import_analyzer::PathImportAnalyzer;
use path_visitor::PathVisitor;
use symbol_table::SymbolTable;
