// SPDX-FileCopyrightText: 2026 RAprogramm <andrey.rozanov.vl@gmail.com>
// SPDX-License-Identifier: MIT

//! Extract individual methods from impl blocks for fine-grained splitting.

use std::collections::HashMap;

use proc_macro2::Span;
use quote::quote;
use syn::{
    Generics, ImplItem, ImplItemFn, Item, ItemImpl, Signature, Type, WhereClause,
    spanned::Spanned, visit_mut::VisitMut
};

use crate::splitter::graph::ItemType;

/// Represents an extracted method from an impl block.
#[derive(Debug, Clone)]
pub struct ExtractedMethod {
    /// The method signature (without body)
    pub signature:       Signature,
    /// The method body as a string
    pub body:            String,
    /// The full method source (sig + body) for moving to child module
    pub full_source:     String,
    /// Method name
    pub name:            String,
    /// Line count of the method (pure code)
    pub pure_line_count: usize,
    /// Span in original source
    pub span:            (usize, usize),
    /// Whether this is an inherent impl or trait impl
    pub is_trait_impl:   bool,
    /// Trait name if trait impl
    pub trait_name:      Option<String>,
    /// Self type
    pub self_type:       String
}

/// Result of splitting an impl block.
#[derive(Debug, Clone)]
pub struct SplitImplResult {
    /// The facade impl block (signatures only, with pub use statements)
    pub facade_source: String,
    /// The extracted methods
    pub methods:       Vec<ExtractedMethod>,
    /// Original span of the impl block
    pub original_span: (usize, usize)
}

/// Extract methods from an impl block and create a facade.
pub fn split_impl_block(
    impl_block: &ItemImpl,
    src: &str,
    config: &crate::splitter::config::SplitConfig
) -> SplitImplResult {
    let span = impl_block.span().byte_range();
    let (start, end) = (span.start, span.end);
    let original_source = &src[start..end];

    let self_type = type_to_string(&impl_block.self_ty);
    let is_trait_impl = impl_block.trait_.is_some();
    let trait_name = if is_trait_impl {
        impl_block
            .trait_
            .as_ref()
            .and_then(|(path, _)| path.segments.last().map(|s| s.ident.to_string()))
    } else {
        None
    };

    let mut methods = Vec::new();
    let mut facade_items = Vec::new();

    // Process each item in the impl block
    for item in &impl_block.items {
        if let ImplItem::Fn(method) = item {
            let extracted = extract_method(
                method,
                &self_type,
                is_trait_impl,
                trait_name.clone(),
                src,
                config
            );
            facade_items.push(generate_facade_item(&extracted));
            methods.push(extracted);
        } else {
            // Keep associated types, constants as-is in facade
            facade_items.push(quote! { #item });
        }
    }

    // Generate the facade impl block
    let facade_source = generate_facade_impl(impl_block, facade_items);

    SplitImplResult {
        facade_source,
        methods,
        original_span: (start, end)
    }
}

/// Extract a single method from an impl block.
fn extract_method(
    method: &ImplItemFn,
    self_type: &str,
    is_trait_impl: bool,
    trait_name: Option<String>,
    src: &str,
    config: &crate::splitter::config::SplitConfig
) -> ExtractedMethod {
    let span = method.span().byte_range();
    let (start, end) = (span.start, span.end);
    let full_source = &src[start..end];

    // Calculate pure line count
    let pure_line_count = if config.use_pure_lines {
        crate::pure_code::count_pure_lines(full_source)
    } else {
        full_source.lines().count()
    };

    // Generate the full method source for the child module
    // Need to add the self type context
    let full_method_source =
        generate_standalone_method(method, self_type, is_trait_impl, trait_name.clone());

    ExtractedMethod {
        signature: method.sig.clone(),
        body: method.block.to_token_stream().to_string(),
        full_source: full_method_source,
        name: method.sig.ident.to_string(),
        pure_line_count,
        span,
        is_trait_impl,
        trait_name,
        self_type: self_type.to_string()
    }
}

/// Generate a standalone method that can live in a child module.
fn generate_standalone_method(
    method: &ImplItemFn,
    self_type: &str,
    is_trait_impl: bool,
    trait_name: Option<String>
) -> String {
    let sig = &method.sig;
    let attrs = &method.attrs;
    let block = &method.block;

    // For trait impls, we need to keep the trait bounds
    let generics = &sig.generics;

    let method_tokens = quote! {
        #(#attrs)*
        #sig #generics #block
    };

    method_tokens.to_string()
}

/// Generate a facade item (signature + pub use) for the impl block.
fn generate_facade_item(extracted: &ExtractedMethod) -> proc_macro2::TokenStream {
    let sig = &extracted.signature;
    let name = &extracted.name;
    let generics = &sig.generics;

    // Create the pub use statement
    let use_stmt = if extracted.is_trait_impl {
        let trait_name = extracted.trait_name.as_ref().unwrap();
        quote! {
            pub use super::#name::#name as _;
            // Actually, for trait impls, we need a different approach
            // The method stays in the trait impl facade
            #sig #generics { unimplemented!() }
        }
    } else {
        // For inherent impls, re-export from child module
        quote! {
            pub use super::#name::#name;
            #sig #generics { super::#name::#name() }
        }
    };

    use_stmt
}

/// Generate the facade impl block.
fn generate_facade_impl(
    original: &ItemImpl,
    facade_items: Vec<proc_macro2::TokenStream>
) -> String {
    let attrs = &original.attrs;
    let unsafety = &original.unsafety;
    let generics = &original.generics;
    let trait_ref = &original.trait_;
    let self_ty = &original.self_ty;

    let impl_tokens = quote! {
        #(#attrs)*
        #unsafety impl #generics #trait_ref #self_ty #generics {
            #(#facade_items)*
        }
    };

    impl_tokens.to_string()
}

/// Convert a type to string.
fn type_to_string(ty: &Type) -> String {
    quote! { #ty }.to_string()
}

/// Count pure code lines in a string.
fn count_pure_lines(source: &str) -> usize {
    crate::pure_code::count_pure_lines(source)
}

/// Visitor to extract impl blocks from a file.
pub struct ImplBlockExtractor {
    pub impl_blocks: Vec<(usize, ItemImpl)> // (index in file.items, impl_block)
}

impl VisitMut for ImplBlockExtractor {
    fn visit_item_mut(&mut self, item: &mut Item) {
        if let Item::Impl(impl_block) = item {
            self.impl_blocks
                .push((self.impl_blocks.len(), impl_block.clone()));
        }
        syn::visit_mut::visit_item_mut(self, item);
    }
}

/// Pre-process a file to extract methods from impl blocks.
pub fn preprocess_file_for_impl_splitting(
    file: &syn::File,
    src: &str,
    config: &crate::splitter::config::SplitConfig
) -> (Vec<Item>, HashMap<usize, SplitImplResult>) {
    let mut extractor = ImplBlockExtractor {
        impl_blocks: Vec::new()
    };
    let mut file_clone = file.clone();
    extractor.visit_file_mut(&mut file_clone);

    let mut split_results = HashMap::new();
    let mut new_items = Vec::new();

    for (idx, item) in file.items.iter().enumerate() {
        if let Item::Impl(impl_block) = item {
            let result = split_impl_block(impl_block, src, config);
            split_results.insert(idx, result.clone());

            // Add the facade impl block
            let facade_item: Item = syn::parse_str(&result.facade_source).unwrap();
            new_items.push(facade_item);

            // The extracted methods will be handled separately as virtual items
            // We don't add them to new_items here - they'll be processed as
            // separate items
        } else {
            new_items.push(item.clone());
        }
    }

    (new_items, split_results)
}
