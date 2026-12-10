// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

#[allow(unused_imports)]
use super::*;

pub(crate) struct PathVisitor {
    pub(crate) issues: Vec<Issue>
}

impl PathVisitor {
    pub(crate) fn check_path(&mut self, path: &Path) {
        if PathImportAnalyzer::should_extract_to_import(path) {
            let span = path.span();
            let start = span.start();
            let path_str = path_to_string(path);
            let function_name = path
                .segments
                .last()
                .map(|s| s.ident.to_string())
                .unwrap_or_default();
            self.issues.push(Issue::new(
                start.line,
                start.column,
                format!("Use import instead of path: {}", path_str),
                Fix::WithImport {
                    import:      format!("use {};", path_str),
                    pattern:     path_str.clone(),
                    replacement: function_name
                }
            ));
        }
    }
}

impl<'ast> Visit<'ast> for PathVisitor {
    fn visit_expr_path(&mut self, node: &'ast ExprPath) {
        self.check_path(&node.path);
        syn::visit::visit_expr_path(self, node);
    }
}
