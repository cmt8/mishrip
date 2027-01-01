//! Host-side proof of the two workspaces together. Network access is explicit.
//! See engine/README.md for the caches and the scope of the coverage report.

mod coverage;
mod play;

use card_db::scryfall;
use mishrip_core::{Card, Product, Rarity};
use std::error::Error;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn product<'a>(catalog: &'a [Product], id: &str) -> Result<&'a Product> {
    catalog
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("unknown product {id}").into())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let catalog = mishrip_core::catalog();
    match args.first().map(String::as_str) {
        Some("prepare") if args.len() <= 2 => {
            let selection = product(&catalog, args.get(1).map_or("cmr-draft", String::as_str))?;
            let samples = play::samples(&catalog)?;
            let ids = selection.cards.iter().filter(|c| c.rarity != Rarity::Extra)
                .chain(samples.iter().map(|(p, pull)| &p.cards[pull.card]))
                .map(|c| c.image.id.as_str());
            let fetched = scryfall::fetch_printing_ids(ids)?;
            eprintln!("Cached {fetched} new printing identities for {} and the match.", selection.id);
        }
        Some("coverage") if args.len() == 2 => {
            let p = product(&catalog, &args[1])?;
            let rows = resolve(p.cards.iter())?;
            coverage::write(p, &rows, std::io::stdout().lock())?;
        }
        Some("match") if args.len() == 1 => play::verify(&catalog)?,
        _ => return Err("usage: cargo run -p harness --example mishrip -- prepare [PRODUCT] | coverage PRODUCT | match".into()),
    }
    Ok(())
}

/// Use the same Oracle identities and the same compiled library for the proof
/// and the report. Missing data must never select a same-named printing.
fn resolve<'a>(cards: impl IntoIterator<Item = &'a Card>) -> Result<Vec<coverage::Row>> {
    let ids = scryfall::load_printing_ids()?;
    let cards: Vec<_> = cards.into_iter().collect();
    if let Some(c) = cards
        .iter()
        .find(|c| c.rarity != Rarity::Extra && !ids.contains_key(&c.image.id))
    {
        return Err(format!(
            "uncached printing {} ({}). Run prepare for this product first",
            c.image.id, c.name
        )
        .into());
    }
    let bulk = scryfall::load_bulk()?;
    let library = harness::forge_library();
    coverage::resolve(&cards, &ids, &bulk, &library)
}
