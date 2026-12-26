use proc_macro::TokenStream;
use quote::quote;
use syn::{parse::Parser, punctuated::Punctuated, Expr, ItemStruct, Lit, MetaNameValue, Token};

#[proc_macro_attribute]
pub fn message(args: TokenStream, input: TokenStream) -> TokenStream {
    let args = match Punctuated::<MetaNameValue, Token![,]>::parse_terminated.parse(args) {
        Ok(args) => args,
        Err(error) => return error.into_compile_error().into(),
    };
    let id = match args.iter().next() {
        Some(arg) if args.len() == 1 && arg.path.is_ident("id") => match &arg.value {
            Expr::Lit(lit) => match &lit.lit {
                Lit::Str(id) if !id.value().is_empty() => id,
                _ => return syn::Error::new_spanned(arg, "id must be a non-empty string").into_compile_error().into(),
            },
            _ => return syn::Error::new_spanned(arg, "expected string id").into_compile_error().into(),
        },
        _ => return syn::Error::new(proc_macro2::Span::call_site(), "expected id = \"message_id\"").into_compile_error().into(),
    };
    let item = syn::parse_macro_input!(input as ItemStruct);
    let name = &item.ident;
    let (impl_generics, type_generics, where_clause) = item.generics.split_for_impl();
    quote! {
        #[derive(::socket_rs::serde::Serialize, ::socket_rs::serde::Deserialize)]
        #[serde(crate = "::socket_rs::serde")]
        #item

        impl #impl_generics ::socket_rs::TypedMessage for #name #type_generics #where_clause {
            const ID: &'static str = #id;
        }
    }.into()
}
