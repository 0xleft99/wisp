//! Generate a static query and decode returned rows without requiring a second derive.
#![forbid(unsafe_code)]
use proc_macro::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Error, Fields, LitStr, Result, parse_macro_input};

#[proc_macro_derive(Extract, attributes(wisp))]
pub fn derive(input: TokenStream) -> TokenStream {
    expand(parse_macro_input!(input as DeriveInput))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn expand(input: DeriveInput) -> Result<proc_macro2::TokenStream> {
    let mut root: Option<LitStr> = None;
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("wisp")) {
        attr.parse_nested_meta(|meta| {
            if !meta.path.is_ident("selector") || root.is_some() {
                return Err(meta.error("expected one selector"));
            }
            root = Some(meta.value()?.parse()?);
            Ok(())
        })?;
    }
    let name = input.ident;
    let root =
        root.ok_or_else(|| Error::new_spanned(&name, "missing #[wisp(selector = \"...\")]"))?;
    let Data::Struct(data) = input.data else {
        return Err(Error::new_spanned(name, "expected a struct"));
    };
    let Fields::Named(fields) = data.fields else {
        return Err(Error::new_spanned(name, "expected named fields"));
    };
    let mut schema = Vec::new();
    let mut decode = Vec::new();
    for field in fields.named {
        let id = field.ident.as_ref().unwrap();
        let mut text: Option<LitStr> = None;
        let mut selector: Option<LitStr> = None;
        let mut attr: Option<LitStr> = None;
        for a in field.attrs.iter().filter(|a| a.path().is_ident("wisp")) {
            a.parse_nested_meta(|meta| {
                let dest = if meta.path.is_ident("text") {
                    &mut text
                } else if meta.path.is_ident("selector") {
                    &mut selector
                } else if meta.path.is_ident("attr") {
                    &mut attr
                } else {
                    return Err(meta.error("expected text, selector or attr"));
                };
                if dest.is_some() {
                    return Err(meta.error("duplicate extraction option"));
                }
                *dest = Some(meta.value()?.parse()?);
                Ok(())
            })?;
        }
        let (sel, key) = match (text, selector, attr) {
            (Some(sel), None, None) => (sel, quote!(None)),
            (None, Some(sel), Some(key)) => (sel, quote!(Some(#key))),
            _ => return Err(Error::new_spanned(id, "use text or selector + attr")),
        };
        schema.push(quote!(::wisp::Field::new(stringify!(#id),#sel,#key)));
        decode.push(quote!(#id: ::wisp::field_value(&row,stringify!(#id))?));
    }
    let (imp, ty, clause) = input.generics.split_for_impl();
    Ok(quote! {
        impl #imp ::wisp::Extract for #name #ty #clause {
            const ROOT:&'static str=#root;
            fn fields()->Vec<::wisp::Field>{vec![#(#schema),*]}
            fn from_row(row: ::wisp::Value)->::wisp::Result<Self>{
                Ok(Self{#(#decode),*})
            }
        }
    })
}
