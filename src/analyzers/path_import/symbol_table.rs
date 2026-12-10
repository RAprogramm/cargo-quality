// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

#[allow(unused_imports)]
use super::*;

/// Names one module binds and the bare identifiers its code relies on.
///
/// Mirrors how name resolution sees the module: names bound by items, `use`
/// statements, and local bindings, whether glob imports bring in unknown
/// names, and which bare identifiers the module's code already uses.
#[derive(Default)]
pub(crate) struct SymbolTable {
    /// Names bound in this module: items, `use`-bound names, local bindings
    pub(crate) bound:            HashSet<String>,
    /// Bare (single-segment) identifiers used in expressions in this module
    pub(crate) bare_idents:      HashSet<String>,
    /// Whether the module has `use super::*`
    pub(crate) has_super_glob:   bool,
    /// Whether the module has a glob import other than `use super::*`
    pub(crate) has_foreign_glob: bool
}

impl SymbolTable {
    /// Records the names and glob imports a `use` statement introduces.
    ///
    /// # Arguments
    ///
    /// * `item` - The `use` statement to record
    pub(crate) fn record_use(&mut self, item: &ItemUse) {
        let mut prefix = Vec::new();
        self.record_use_tree(&item.tree, &mut prefix);
    }

    /// Walks a use tree, recording bound names and glob imports.
    ///
    /// `use a::b::{self}` binds `b`, renames bind the new name, and globs set
    /// the matching flag: `use super::*` inherits the parent scope, while any
    /// other glob brings in names this analysis cannot enumerate.
    ///
    /// # Arguments
    ///
    /// * `tree` - Use tree node to walk
    /// * `prefix` - Path segments accumulated above this node
    pub(crate) fn record_use_tree(&mut self, tree: &UseTree, prefix: &mut Vec<String>) {
        match tree {
            UseTree::Path(path) => {
                prefix.push(path.ident.to_string());
                self.record_use_tree(&path.tree, prefix);
                prefix.pop();
            }
            UseTree::Name(name) => {
                let ident = name.ident.to_string();
                if ident == "self" {
                    if let Some(parent) = prefix.last() {
                        self.bound.insert(parent.clone());
                    }
                } else {
                    self.bound.insert(ident);
                }
            }
            UseTree::Rename(rename) => {
                self.bound.insert(rename.rename.to_string());
            }
            UseTree::Glob(_) => {
                if prefix.len() == 1 && prefix[0] == "super" {
                    self.has_super_glob = true;
                } else {
                    self.has_foreign_glob = true;
                }
            }
            UseTree::Group(group) => {
                for tree in &group.items {
                    self.record_use_tree(tree, prefix);
                }
            }
        }
    }
}
