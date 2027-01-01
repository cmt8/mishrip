//! Generate a borrowing walk of the public card vocabulary for the validator.
//! Only card-db needs this. No derives, runtime registry, or changes to the
//! no_std library or the serialized model. The generated matches are compiled
//! against the declarations that supplied them.
use quote::{format_ident, quote};
use std::{env, fs, path::PathBuf};
use syn::{Fields, Item, Visibility};

fn main() {
    let mut names = Vec::new();
    let mut walks = Vec::new();
    for file in ["lib", "chosen", "undercity"] {
        let path = format!("../card-model/src/{file}.rs");
        println!("cargo:rerun-if-changed={path}");
        let content = fs::read_to_string(&path).expect("card model source");
        let file = syn::parse_file(&content).expect("card model syntax");
        for item in file.items {
            // Tuples and records use identical bindings. For example
            // Effect::Seq(values) visits the Vec, and all of its elements.
            let arm = |pattern, fields: &Fields, is_enum: bool| {
                let mut bindings = Vec::new();
                let mut follow = Vec::new();
                for (i, field) in fields.iter().enumerate() {
                    // The inner numeric representation of the model's
                    // opaque choice words is not a rule.
                    if !is_enum && !matches!(field.vis, Visibility::Public(_)) {
                        continue;
                    }
                    let local = format_ident!("field{i}");
                    let key = field
                        .ident
                        .clone()
                        .map(syn::Member::Named)
                        .unwrap_or_else(|| syn::Member::Unnamed(i.into()));
                    bindings.push(quote!(#key: #local));
                    follow.push(quote!(#local.visit(out);));
                }
                if follow.is_empty() {
                    return quote!(#pattern {..} => {});
                }
                quote!(#pattern {#(#bindings,)* ..}=>{#(#follow)*})
            };
            let (name, arms) = match item {
                Item::Enum(e)
                    if matches!(e.vis, Visibility::Public(_)) && e.generics.params.is_empty() =>
                {
                    let arms = e
                        .variants
                        .iter()
                        .map(|v| {
                            let variant = &v.ident;
                            arm(quote!(Self::#variant), &v.fields, true)
                        })
                        .collect::<Vec<_>>();
                    (e.ident, arms)
                }
                Item::Struct(s)
                    if matches!(s.vis, Visibility::Public(_)) && s.generics.params.is_empty() =>
                {
                    // Catalog and script containers are outside a face's
                    // ability tree. Start at the two ability lists.
                    if matches!(
                        s.ident.to_string().as_str(),
                        "CardDef" | "CardCatalog" | "CardScript"
                    ) {
                        continue;
                    }
                    (s.ident, vec![arm(quote!(Self), &s.fields, false)])
                }
                _ => continue,
            };
            names.push(name.clone());
            walks.push(quote!(
                impl Walk for card_model::#name {
                    fn visit<'a>(&'a self, out:&mut Rules<'a>){
                        out.0.push(Node::#name(self));
                        match self { #(#arms,)* }
                    }
                }
            ));
        }
    }
    let generated = quote!(
        #[derive(Clone,Copy)]
        pub(super) enum Node<'a>{ #(#names(&'a card_model::#names),)* }
        #(
            impl Kind for card_model::#names {
                fn get(node:Node<'_>)->Option<&Self>{
                    if let Node::#names(value)=node {Some(value)} else {None}
                }
            }
        )*
        #(#walks)*
    );
    let dest = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("rule_walk.rs");
    fs::write(dest, generated.to_string()).expect("write typed validation walk");
}
