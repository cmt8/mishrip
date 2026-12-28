//! Checks the packs against the numbers people actually published.

use std::collections::HashMap;
use std::thread;

use mishrip_core::{Card, Finish, Product, Rarity, SlotOdds, catalog};

mod collector_boosters;
mod opened_packs;
mod print_sheets;
mod rarities;

fn product(id: &str) -> Product {
    let found = catalog().into_iter().find(|product| product.id == id);
    found.unwrap_or_else(|| panic!("no product {id}"))
}

/// The chance that a card in a slot is of a wanted kind, in percent.
fn percent(product: &Product, slot: &str, wanted: impl Fn(&SlotOdds<'_>) -> bool) -> f64 {
    let slot = product.slots.iter().position(|s| s.label == slot).unwrap();
    let odds = product.slot_odds(slot);
    let chances = odds.iter().filter(|kind| wanted(kind)).map(|o| o.chance);
    chances.sum::<f64>() * 100.0
}

/// Whether a percentage is the published one, which is text because its digits say how
/// precisely the two have to agree.
///
/// "<1" is "less than 1%". "15.…" was cut off there instead of rounded. "" is for a kind of
/// card that is listed without a percentage.
fn agrees(percent: f64, published: &str) -> bool {
    if let Some(digits) = published.strip_suffix('…') {
        return format!("{percent:?}").starts_with(digits);
    }
    match published {
        "" => percent > 0.0,
        "<1" => percent > 0.0 && percent < 1.0,
        _ => {
            let decimals = published.split_once('.').map_or(0, |(_, d)| d.len());
            format!("{percent:.decimals$}") == published
        }
    }
}

/// The cards on a sheet, position by position.
fn sheet<'a>(product: &'a Product, name: &str) -> Vec<&'a Card> {
    let sheet = product.sheets.iter().find(|sheet| sheet.name == name);
    let positions = &sheet.unwrap().positions;
    positions.iter().map(|&card| &product.cards[card]).collect()
}

/// How many copies of each card there are per pack, whatever their artwork or treatment. Without
/// double-faced cards, which come from sheets of their own.
fn copies_by_name(product: &Product, rarity: Rarity, finish: Finish) -> HashMap<&str, f64> {
    let mut copies: HashMap<&str, f64> = HashMap::new();
    for (i, card) in product.cards.iter().enumerate() {
        if card.rarity == rarity && !card.double_faced {
            *copies.entry(&card.name).or_default() += product.copies_per_pack(i, finish);
        }
    }
    copies
}

/// Runs a check on all boosters at the same time. A panic names its thread, and so the booster.
fn check_every_booster(check: fn(&Product)) {
    thread::scope(|scope| {
        for booster in catalog() {
            let thread = thread::Builder::new().name(booster.id.clone());
            let handle = thread.spawn_scoped(scope, move || check(&booster));
            handle.unwrap();
        }
    });
}
