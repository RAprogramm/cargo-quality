// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

#[allow(unused_imports)]
use super::*;

/// Scope tree node: one module's symbols, rewrite candidates, and children.
pub(crate) struct ModuleScope {
    /// Names bound in and bare identifiers used by this module
    pub(crate) symbols:       SymbolTable,
    /// Byte offset at which to insert `use` statements for this module
    pub(crate) insert_offset: Option<usize>,
    /// Rewrite candidates found directly in this module
    pub(crate) candidates:    Vec<Candidate>,
    /// Inline child modules
    pub(crate) children:      Vec<ModuleScope>
}

impl ModuleScope {
    /// Builds the scope tree for a module's items.
    ///
    /// Inline child modules become child scopes; `use` statements and item
    /// definitions populate the symbol table; function bodies are scanned for
    /// rewrite candidates, bare identifier usage, and local bindings.
    ///
    /// # Arguments
    ///
    /// * `items` - Items of the module
    /// * `insert_offset` - Byte offset for this module's `use` insertions
    ///
    /// # Returns
    ///
    /// The populated scope for this module and its descendants
    pub(crate) fn build(items: &[Item], insert_offset: Option<usize>) -> Self {
        let mut scope = Self {
            symbols: SymbolTable::default(),
            insert_offset,
            candidates: Vec::new(),
            children: Vec::new()
        };
        for item in items {
            if let Item::Mod(module) = item {
                scope.symbols.bound.insert(module.ident.to_string());
                if let Some((_, child_items)) = &module.content {
                    let child_offset = child_items
                        .first()
                        .map(|first| first.span().byte_range().start);
                    scope.children.push(Self::build(child_items, child_offset));
                }
                continue;
            }
            let mut collector = BodyCollector {
                scope: &mut scope
            };
            collector.visit_item(item);
        }
        scope
    }

    /// Final identifiers reachable from more than one distinct path here.
    ///
    /// Rewriting such an identifier would create ambiguous imports inside
    /// this module, so those paths are left qualified.
    ///
    /// # Returns
    ///
    /// Set of ambiguous final identifiers
    pub(crate) fn ambiguous_idents(&self) -> HashSet<String> {
        let mut sources: HashMap<&str, &str> = HashMap::new();
        let mut ambiguous = HashSet::new();
        for candidate in &self.candidates {
            match sources.get(candidate.ident.as_str()) {
                Some(path) if *path != candidate.path.as_str() => {
                    ambiguous.insert(candidate.ident.clone());
                }
                Some(_) => {}
                None => {
                    sources.insert(&candidate.ident, &candidate.path);
                }
            }
        }
        ambiguous
    }

    /// Whether importing a name here would rebind a descendant's bare usage.
    ///
    /// A descendant module reachable through a chain of `use super::*` globs
    /// sees names imported here. If such a descendant already uses the name
    /// bare without binding it itself, adding the import could silently
    /// change what that usage resolves to.
    ///
    /// # Arguments
    ///
    /// * `name` - Candidate import name to check
    ///
    /// # Returns
    ///
    /// `true` if a glob-inheriting descendant uses the name unbound
    pub(crate) fn descendant_bare_conflict(&self, name: &str) -> bool {
        self.children.iter().any(|child| {
            child.symbols.has_super_glob
                && ((child.symbols.bare_idents.contains(name)
                    && !child.symbols.bound.contains(name))
                    || child.descendant_bare_conflict(name))
        })
    }

    /// Emits scope-safe suggestions for this module and its descendants.
    ///
    /// A candidate is rewritten only when its bare name is not already bound
    /// in the effective scope (own names plus names inherited through
    /// `use super::*`), is unambiguous among this module's candidates, and
    /// cannot rebind a descendant's bare usage. Modules whose scope contains
    /// a glob of unknown names produce no rewrites at all.
    ///
    /// # Arguments
    ///
    /// * `inherited_bound` - Names visible from ancestors via `use super::*`
    /// * `inherited_foreign_glob` - Whether ancestors leak unknown glob names
    /// * `suggestions` - Output collection
    pub(crate) fn collect_suggestions(
        &self,
        inherited_bound: &HashSet<String>,
        inherited_foreign_glob: bool,
        suggestions: &mut Vec<Suggestion>
    ) {
        let foreign_glob = self.symbols.has_foreign_glob
            || (self.symbols.has_super_glob && inherited_foreign_glob);
        let mut visible = self.symbols.bound.clone();
        if self.symbols.has_super_glob {
            visible.extend(inherited_bound.iter().cloned());
        }
        if !foreign_glob && let Some(offset) = self.insert_offset {
            let ambiguous = self.ambiguous_idents();
            for candidate in &self.candidates {
                if ambiguous.contains(&candidate.ident)
                    || visible.contains(&candidate.ident)
                    || self.descendant_bare_conflict(&candidate.ident)
                {
                    continue;
                }
                suggestions.push(Suggestion {
                    edit:   TextEdit {
                        range:       candidate.range.clone(),
                        replacement: String::new()
                    },
                    import: Some(ImportEdit {
                        offset,
                        statement: format!("use {};", candidate.path)
                    })
                });
            }
        }
        for child in &self.children {
            child.collect_suggestions(&visible, foreign_glob, suggestions);
        }
    }
}
