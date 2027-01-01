//! D-2191. StableHasher writes the declaration index, including variants
//! that a golden game never reaches. Pin the serialized names at each index.
//! D-2521. Pin the order of named record fields and skipped positions.
//! To advance the prefix after review, run
//! cargo test -p engine-core --test replay_ids -- --ignored --exact append_new_ids
//!
//! The test reads both source trees. This includes private frame enums and
//! does not bind an enum to a particular module or source line.

use std::{collections::BTreeMap, fmt::Write, fs, path::Path};

type Inventory = BTreeMap<String, Vec<String>>;
const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/replay-ids.txt");

// Parse Rust syntax only in the integration test. Neither crate needs to
// expose private frame types or add metadata to serialized games.
use syn::{
    Attribute, Fields, ItemEnum, LitStr, Path as RustPath, Token, punctuated::Punctuated,
    visit::Visit,
};

fn derives_serialize(attrs: &[Attribute]) -> bool {
    attrs
        .iter()
        .filter(|a| a.path().is_ident("derive"))
        .any(|attr| {
            attr.parse_args_with(Punctuated::<RustPath, Token![,]>::parse_terminated)
                .unwrap()
                .iter()
                .any(|path| path.segments.last().is_some_and(|s| s.ident == "Serialize"))
        })
}

// Field order affects the stable hash even if both JSON inputs decode.
fn wire_name(ident: &syn::Ident, attrs: &[Attribute], field: bool) -> String {
    let mut name = ident.to_string();
    for attr in attrs {
        assert!(
            !attr.path().is_ident("cfg") && !attr.path().is_ident("cfg_attr"),
            "conditional ID: {name}"
        );
        if attr.path().is_ident("serde") {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("rename") {
                    name = meta.value()?.parse::<LitStr>()?.value();
                } else if meta.path.is_ident("alias")
                    || field
                        && (meta.path.is_ident("default")
                            || meta.path.is_ident("skip_serializing_if"))
                {
                    // The set of fields is pinned. The behavior of a
                    // predicate still needs an actual replay test.
                    if meta.input.peek(Token![=]) {
                        let _ = meta.value()?.parse::<LitStr>()?;
                    }
                } else {
                    return Err(meta.error(format!("review serialization of {name}")));
                }
                Ok(())
            })
            .unwrap();
        }
    }
    name
}

fn variant(v: &syn::Variant) -> String {
    let name = wire_name(&v.ident, &v.attrs, false);
    match &v.fields {
        Fields::Unit => name,
        Fields::Unnamed(fields) => format!("{name}({})", fields.unnamed.len()),
        Fields::Named(fields) => {
            let keys = fields
                .named
                .iter()
                .map(|f| wire_name(f.ident.as_ref().unwrap(), &f.attrs, true))
                .collect::<Vec<_>>();
            format!("{name}{{{}}}", keys.join(","))
        }
    }
}

// A skipped optional field still writes a marker into the stable hash.
// Pin the order and distinction between required, optional (?) and
// trailing extension (+) fields, including private suspended frames.
fn record_fields(fields: &syn::FieldsNamed) -> Vec<String> {
    fields
        .named
        .iter()
        .filter_map(|field| {
            let mut name = field.ident.as_ref().unwrap().to_string();
            let mut marker = "";
            let mut skip = false;
            for attr in &field.attrs {
                assert!(
                    !attr.path().is_ident("cfg") && !attr.path().is_ident("cfg_attr"),
                    "conditional serialized field: {name}"
                );
                if attr.path().is_ident("serde") {
                    attr.parse_nested_meta(|meta| {
                        if meta.path.is_ident("skip") {
                            skip = true;
                        } else if meta.path.is_ident("rename") {
                            name = meta.value()?.parse::<LitStr>()?.value();
                        } else if meta.path.is_ident("skip_serializing_if") {
                            marker = "?";
                            let _ = meta.value()?.parse::<LitStr>()?;
                        } else if meta.path.is_ident("default")
                            || meta.path.is_ident("alias")
                            || meta.path.is_ident("with")
                        {
                            if meta.input.peek(Token![=]) {
                                let _ = meta.value()?.parse::<LitStr>()?;
                            }
                        } else {
                            return Err(meta.error(format!("review serialization of {name}")));
                        }
                        Ok(())
                    })
                    .unwrap();
                }
            }
            (!skip).then(|| format!("{marker}{name}"))
        })
        .collect()
}

// These records have a hand-written writer shared by the production
// code. Its exhaustive binding checks that it lists every field.
fn extensions(input: syn::parse::ParseStream) -> syn::Result<(syn::Ident, Vec<String>)> {
    let name = input.parse()?;
    let record;
    syn::braced!(record in input);
    let mut fields = Vec::new();
    for kind in ["fields", "added"] {
        let label = record.parse::<syn::Ident>()?;
        assert_eq!(label, kind);
        record.parse::<Token![:]>()?;
        let items;
        syn::bracketed!(items in record);
        while !items.is_empty() {
            let field = items.parse::<syn::Ident>()?;
            let field = if items.peek(Token![as]) {
                assert_eq!(kind, "fields");
                items.parse::<Token![as]>()?;
                items.parse::<LitStr>()?.value()
            } else {
                field.to_string()
            };
            if items.peek(syn::Ident) {
                assert_eq!(kind, "fields");
                assert_eq!(items.parse::<syn::Ident>()?, "with");
                items.parse::<RustPath>()?;
            }
            let marker = if items.peek(Token![=>]) {
                items.parse::<Token![=>]>()?;
                items.parse::<syn::Expr>()?;
                if kind == "added" { "+" } else { "?" }
            } else {
                assert_eq!(kind, "fields");
                ""
            };
            fields.push(format!("{marker}{field}"));
            if !items.is_empty() {
                items.parse::<Token![,]>()?;
            }
        }
        if !record.is_empty() {
            record.parse::<Token![,]>()?;
        }
    }
    Ok((name, fields))
}

fn declarations(out: &mut Inventory, krate: &str, source: &str) {
    struct Declarations<'a> {
        out: &'a mut Inventory,
        krate: &'a str,
    }
    impl<'ast> Visit<'ast> for Declarations<'_> {
        fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
            if !item.attrs.iter().any(|a| {
                a.path().is_ident("cfg") && a.parse_args::<syn::Ident>().is_ok_and(|i| i == "test")
            }) {
                syn::visit::visit_item_mod(self, item);
            }
        }
        fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
            if let Fields::Named(fields) = &item.fields
                && derives_serialize(&item.attrs)
            {
                let key = format!("struct {}::{}", self.krate, item.ident);
                assert!(
                    item.attrs
                        .iter()
                        .filter(|a| a.path().is_ident("serde"))
                        .all(|a| a.parse_args::<syn::Ident>().is_ok_and(|v| v == "default")),
                    "review representation of {key}"
                );
                assert!(
                    self.out
                        .insert(key.clone(), record_fields(fields))
                        .is_none(),
                    "duplicate replay record {key}"
                );
            }
        }
        fn visit_item_macro(&mut self, item: &'ast syn::ItemMacro) {
            if item
                .mac
                .path
                .segments
                .last()
                .is_some_and(|s| s.ident == "serialize_with_extensions")
            {
                let (name, fields) = item.mac.parse_body_with(extensions).unwrap();
                let key = format!("struct {}::{name}", self.krate);
                assert!(
                    self.out.insert(key.clone(), fields).is_none(),
                    "duplicate replay record {key}"
                );
            }
        }
        fn visit_item_enum(&mut self, item: &'ast ItemEnum) {
            if !derives_serialize(&item.attrs) {
                return;
            }
            let key = format!("{}::{}", self.krate, item.ident);
            for attr in item.attrs.iter().filter(|a| a.path().is_ident("serde")) {
                let mode = attr
                    .parse_args::<syn::Ident>()
                    .expect("review enum representation");
                assert!(mode == "untagged", "review serialization of {key}");
            }
            let variants = item.variants.iter().map(variant).collect();
            assert!(
                self.out.insert(key.clone(), variants).is_none(),
                "duplicate replay enum {key}"
            );
        }
    }

    if source.contains("enum")
        || source.contains("struct")
        || source.contains("serialize_with_extensions")
    {
        Declarations { out, krate }
            .visit_file(&syn::parse_file(source).expect("parse rule declarations"));
    }
}

fn scan(out: &mut Inventory, krate: &str, dir: &Path) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            scan(out, krate, &path);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            declarations(out, krate, &fs::read_to_string(path).unwrap());
        }
    }
}

fn current(root: &Path) -> Inventory {
    let mut result = Inventory::new();
    for krate in ["card-model", "engine-core"] {
        scan(&mut result, krate, &root.join(krate).join("src"));
    }
    result
}

fn render(data: &Inventory) -> String {
    let mut text = String::new();
    for (name, variants) in data {
        if name.starts_with("struct ") {
            text.push_str(name);
            for field in variants {
                write!(text, " {field}").unwrap();
            }
            text.push('\n');
            continue;
        }
        writeln!(text, "[{name}]").unwrap();
        for (id, v) in variants.iter().enumerate() {
            writeln!(text, "{id} {v}").unwrap();
        }
    }
    text
}

fn frozen(text: &str) -> Inventory {
    let mut result = Inventory::new();
    let mut section = None;
    for line in text.lines() {
        if let Some(record) = line.strip_prefix("struct ") {
            let (name, fields) = record.split_once(' ').unwrap_or((record, ""));
            let fields = fields.split_whitespace().map(str::to_owned).collect();
            let key = format!("struct {name}");
            assert!(
                result.insert(key, fields).is_none(),
                "duplicate record {name}"
            );
            section = None;
        } else if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            assert!(!result.contains_key(name), "duplicate frozen enum {name}");
            section = Some(result.entry(name.to_owned()).or_default());
        } else {
            let (id, variant) = line
                .split_once(' ')
                .expect("expected ID and serialized variant");
            let names = section.as_deref_mut().expect("missing frozen enum");
            assert_eq!(id, names.len().to_string(), "non-contiguous ID at {line}");
            names.push(variant.to_owned());
        }
    }
    assert!(!result.is_empty(), "missing replay baseline");
    result
}

fn compatibility(old: &Inventory, new: &Inventory) -> Result<(), String> {
    for (key, variants) in old {
        let actual = new.get(key).ok_or_else(|| {
            if key.starts_with("struct ") {
                format!("missing serialized {key}")
            } else {
                format!("missing serialized enum {key}")
            }
        })?;
        if key.starts_with("struct ") {
            if !actual.starts_with(variants) {
                return Err(format!(
                    "{key} changed its serialized field order or skip markers. Expected {variants:?}, found {actual:?}"
                ));
            }
            if let Some(field) = actual[variants.len()..]
                .iter()
                .find(|s| !s.starts_with('+'))
            {
                return Err(format!(
                    "{key} added {field}. A derived field can change old hashes even when skipped. Use serialize_with_extensions! to preserve old saves, or review and record an intentional layout change explicitly."
                ));
            }
            continue;
        }
        for (id, expected) in variants.iter().enumerate() {
            let found = actual.get(id).map_or("<removed>", String::as_str);
            if found != expected {
                return Err(format!(
                    "{key} replay ID {id} was {expected}, found {found}. Append new variants at the end. Preserve the old variant's serialized name and field layout."
                ));
            }
        }
    }
    Ok(())
}

fn checked() -> Inventory {
    let previous = frozen(&fs::read_to_string(FILE).unwrap());
    let now = current(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap());
    if let Err(error) = compatibility(&previous, &now) {
        panic!("{error}");
    }
    now
}

#[test]
fn existing_replay_ids_are_stable() {
    let now = checked();
    assert!(
        fs::read_to_string(FILE).unwrap() == render(&now),
        "Unrecorded replay IDs or named fields. Review and record additions with cargo test -p engine-core --test replay_ids -- --ignored --exact append_new_ids"
    );
}

#[test]
#[ignore = "explicit baseline update after compatibility review"]
fn append_new_ids() {
    let data = checked();
    fs::write(FILE, render(&data)).unwrap();
}

#[test]
fn append_only_even_when_the_old_and_new_payloads_are_identical() {
    let source = r###"
        /// enum FalsePositive { A }
        #[derive(Debug,
              serde::Serialize)]
        pub(crate) enum Test {
            First,
            #[serde(rename = "HistoricalName")]
            Second(
                Vec<(u32, u32)>,
                BTreeMap<String, Vec<Item>>,
            ),
            /* nested /* , { } */ */
            Third { #[serde(default)] value: Option<[u32; 3]> },
        }
        const TEXT: &str = r#"#[derive(Serialize)] enum Fake { X }"#;
    "###;
    let inventory = |s: &str| {
        let mut out = Inventory::new();
        declarations(&mut out, "test", s);
        out
    };
    let old = inventory(source);
    let text = "[test::Test]\n0 First\n1 HistoricalName(2)\n2 Third{value}\n";
    assert_eq!(render(&old), text);
    assert_eq!(frozen(text), old);
    for bad in [
        source.replace("First,", "Other, First,"),
        source.replace("First,", ""),
        source.replace("First,", "New,"),
        source.replace("value:", "extra: u8, value:"),
        source.replace("value:", "different:"),
        source.replace("HistoricalName", "DifferentName"),
    ] {
        assert!(compatibility(&old, &inventory(&bad)).is_err());
    }
    let alias = source.replace("value:", r#"#[serde(rename = "value")] different:"#);
    compatibility(&old, &inventory(&alias)).unwrap();
    let appended = source.replace("3]> },", "3]> }, Tail,");
    let new = inventory(&appended);
    assert_eq!(new["test::Test"].len(), 4);
    compatibility(&old, &new).unwrap();
    compatibility(&old, &inventory(&source.replace("Second", "ThirdName"))).unwrap();
}

#[test]
fn reject_reordering_and_renamed_owners_even_before_refresh() {
    let old = frozen("[test::Rule]\n0 Draw(1)\n1 Damage(1)\n");
    let a = frozen("[test::Fields]\n0 Damage{amount,source}\n");
    let b = frozen("[test::Fields]\n0 Damage{source,amount}\n");
    assert!(compatibility(&a, &b).is_err());
    let swapped = frozen("[test::Rule]\n0 Damage(1)\n1 Draw(1)\n");
    let err = compatibility(&old, &swapped).unwrap_err();
    assert!(
        err.contains("test::Rule replay ID 0 was Draw(1), found Damage(1)"),
        "{err}"
    );
    assert!(
        compatibility(&old, &Inventory::new())
            .unwrap_err()
            .contains("missing serialized enum test::Rule")
    );
}

#[test]
fn records_keep_skip_markers_and_require_explicit_extensions() {
    let read = |s: &str| {
        let mut out = Inventory::new();
        declarations(&mut out, "test", s);
        out
    };
    let original = r#"
        #[derive(Serialize)] struct Pending {
            #[serde(default, skip_serializing_if = "Option::is_none")] a: Option<u32>,
            #[serde(skip)] cache: bool,
            #[serde(rename = "b")] current: u32,
        }
        #[cfg(test)] mod tests { #[derive(Serialize)] struct Local { id: u8 } }
    "#;
    let old = read(original);
    let text = "struct test::Pending ?a b\n";
    assert_eq!(render(&old), text);
    assert_eq!(frozen(text), old);
    for bad in [
        original.replace(r#", skip_serializing_if = "Option::is_none""#, ""),
        original.replace("current: u32,", "current: u32, #[serde(default, skip_serializing_if = \"Option::is_none\")] c: Option<u8>,"),
        original.replace("#[serde(skip)]", ""),
    ] {
        assert!(compatibility(&old, &read(&bad)).is_err());
    }
    let writer = r#"
        crate::hash::serialize_with_extensions!(Pending {
            fields: [a => a.is_some(), b],
            added: [c => c.is_some()],
        });
    "#;
    let extended = read(writer);
    let wrapped = writer.replace(
        "a => a.is_some(), b",
        r#"a with adapter::Ref => a.is_some(), current as "b""#,
    );
    assert_eq!(read(&wrapped), extended);
    compatibility(&old, &extended).unwrap();
    assert_eq!(render(&extended), "struct test::Pending ?a b +c\n");
    assert!(
        compatibility(
            &old,
            &read(&writer.replace("a => a.is_some(), b", "b, a => a.is_some()"))
        )
        .is_err()
    );
    assert!(compatibility(&extended, &old).is_err());
}
