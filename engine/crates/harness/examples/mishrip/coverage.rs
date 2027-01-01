use super::Result;
use card_db::{
    forge::Library,
    scryfall::{PrintingIds, ScryfallData},
};
use card_model::CardCatalog;
use harness::ranked::Compilation;
use mishrip_bridge::PrintingIndex;
use mishrip_core::{Card, Product, Rarity};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
};

#[derive(Debug, Default)]
pub(super) struct Row {
    oracle_id: String,
    canonical: String,
    key: String,
    script: String,
    status: &'static str,
    reason: String,
}

impl Row {
    pub(super) fn register(&self, index: &mut PrintingIndex, card: &Card) -> Result<()> {
        if self.status != "compiled" {
            return Err(format!("{}: {} {}", card.name, self.status, self.reason).into());
        }
        index.register(&card.image.id, &self.oracle_id, &self.key)?;
        Ok(())
    }
}

/// An APNAP key may be an alias or only a front face. Take it exclusively
/// from the English Oracle record for this printing, never the label on a pull.
pub(super) fn resolve(
    cards: &[&Card],
    ids: &PrintingIds,
    bulk: &ScryfallData,
    lib: &Library,
) -> Result<Vec<Row>> {
    let mut names = BTreeMap::new();
    for record in bulk.cards.values().filter(|c| c.is_real()) {
        if let Some(id) = record.oracle_id.as_deref() {
            names
                .entry(id)
                .and_modify(|name| *name = None)
                .or_insert(Some(record.name.as_str()));
        }
    }
    let mut rows = Vec::with_capacity(cards.len());
    for &card in cards {
        let mut row = Row::default();
        if card.rarity == Rarity::Extra {
            row.status = "extra";
            row.reason.clone_from(&card.treatment);
        } else if let Some(Some(id)) = ids.get(&card.image.id) {
            row.oracle_id.clone_from(id);
            if let Some(&Some(name)) = names.get(id.as_str()) {
                row.canonical = name.into();
                let result = Compilation::lookup(lib, name);
                row.status = result.status();
                row.script = result.script().unwrap_or_default().into();
                row.reason = result.blockers();
                if let Compilation::Compiled { key, .. } = result {
                    row.key = key.into();
                }
            } else {
                row.status = "unresolved";
                row.reason = "no unique playable Oracle record".into();
            }
        } else {
            row.status = "unresolved";
            row.reason = "no Oracle ID for printing".into();
        }
        rows.push(row);
    }
    // Do not let a built-in card or a token with the same name mask an
    // unavailable script. Validate the complete deck-facing catalog together.
    let keys = rows
        .iter()
        .filter(|r| r.status == "compiled")
        .map(|r| r.key.as_str());
    let catalog = lib
        .catalog_for(&CardCatalog::default(), keys)
        .map_err(|e| e.join(", "))?;
    for row in rows.iter_mut().filter(|r| r.status == "compiled") {
        if !catalog.find(&row.key).is_some_and(|id| {
            let def = catalog.get(id);
            !def.token
                && def.face_of.is_none()
                && def.name == row.script
                && catalog.find(&row.script) == Some(id)
        }) {
            row.status = "unresolved";
            row.reason = "catalog key did not resolve to its script".into();
        }
    }
    Ok(rows)
}

pub(super) fn write(product: &Product, rows: &[Row], mut out: impl Write) -> Result<()> {
    if product.cards.len() != rows.len() || rows.is_empty() {
        return Err("coverage must account for every printing".into());
    }
    out.write_all(b"product,set,collector_number,card,treatment,language,printing_id,oracle_id,oracle_name,status,catalog_key,forge_script,reason\r\n")?;
    let mut counts = BTreeMap::new();
    let mut unique = BTreeMap::<_, BTreeSet<&str>>::new();
    for (card, row) in product.cards.iter().zip(rows) {
        *counts.entry(row.status).or_insert(0usize) += 1;
        if !row.oracle_id.is_empty() {
            unique.entry(row.status).or_default().insert(&row.oracle_id);
        }
        let values: [&str; 13] = [
            &product.id,
            &card.set,
            &card.number,
            &card.name,
            &card.treatment,
            &card.language,
            &card.image.id,
            &row.oracle_id,
            &row.canonical,
            row.status,
            &row.key,
            &row.script,
            &row.reason,
        ];
        let line = values
            .map(|s| format!("\"{}\"", s.replace('"', "\"\"")))
            .join(",");
        write!(out, "{line}\r\n")?;
    }
    out.flush()?;
    eprintln!("{}: {} printings", product.id, rows.len());
    for (status, n) in counts {
        let cards = unique.get(status).map_or(0, BTreeSet::len);
        eprintln!("{status}: {n} printings ({cards} distinct Oracle IDs)");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_name_fallback_and_no_silent_omissions() {
        let mut p = mishrip_core::catalog().remove(0);
        p.cards.truncate(4);
        p.cards[0].name = "A, \"quoted\" card".into();
        p.cards[3].rarity = Rarity::Extra;
        p.cards[3].treatment = "Art card".into();
        let ids = PrintingIds::from([
            (p.cards[0].image.id.clone(), Some("blocked".into())),
            (p.cards[1].image.id.clone(), Some("other".into())),
            (p.cards[2].image.id.clone(), None),
        ]);
        let bulk = serde_json::from_value(serde_json::json!({"cards":{
            "Real": {"name":"Real","oracle_id":"blocked"},
            "Other": {"name":"Other","oracle_id":"other"}
        }}))
        .unwrap();
        let mut lib = Library::default();
        lib.blocked
            .insert("Real".into(), BTreeSet::from(["cost".into()]));
        let rows = resolve(&p.cards.iter().collect::<Vec<_>>(), &ids, &bulk, &lib).unwrap();
        assert_eq!(
            rows.iter().map(|r| r.status).collect::<Vec<_>>(),
            ["blocked", "no script", "unresolved", "extra"]
        );
        assert_eq!(rows[0].reason, "cost");
        let mut output = Vec::new();
        write(&p, &rows, &mut output).unwrap();
        let csv = String::from_utf8(output).unwrap();
        assert_eq!(csv.matches("\r\n").count(), 5);
        assert!(csv.contains("\"A, \"\"quoted\"\" card\""));
        assert!(write(&p, &rows[..3], Vec::new()).is_err());
    }
}
