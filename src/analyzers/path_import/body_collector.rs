// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

#[allow(unused_imports)]
use super::*;

/// Scans one non-module item of a module for names and rewrite candidates.
///
/// Collects rewrite candidates, bare identifier usage, and local bindings
/// into the owning [`ModuleScope`]. Function-local `use` statements are
/// recorded conservatively as if module-level; function-local modules are
/// left untouched (no candidates, no bindings).
pub(crate) struct BodyCollector<'scope> {
    /// Scope receiving the collected facts
    pub(crate) scope: &'scope mut ModuleScope
}

impl<'scope, 'ast> Visit<'ast> for BodyCollector<'scope> {
    fn visit_item(&mut self, node: &'ast Item) {
        match node {
            Item::Mod(_) => {}
            Item::Use(item) => {
                self.scope.symbols.record_use(item);
            }
            other => {
                if let Some(name) = item_bound_name(other) {
                    self.scope.symbols.bound.insert(name);
                }
                syn::visit::visit_item(self, node);
            }
        }
    }

    fn visit_expr_path(&mut self, node: &'ast ExprPath) {
        if node.qself.is_none() {
            if node.path.segments.len() == 1 {
                if let Some(only) = node.path.segments.first() {
                    self.scope
                        .symbols
                        .bare_idents
                        .insert(only.ident.to_string());
                }
            } else if PathImportAnalyzer::should_extract_to_import(&node.path)
                && let Some(last) = node.path.segments.last()
            {
                let path_start = node.path.span().byte_range().start;
                let last_start = last.ident.span().byte_range().start;
                if last_start > path_start {
                    self.scope.candidates.push(Candidate {
                        path:  path_to_string(&node.path),
                        ident: last.ident.to_string(),
                        range: path_start..last_start
                    });
                }
            }
        }
        syn::visit::visit_expr_path(self, node);
    }

    fn visit_pat_ident(&mut self, node: &'ast syn::PatIdent) {
        self.scope.symbols.bound.insert(node.ident.to_string());
        syn::visit::visit_pat_ident(self, node);
    }
}
