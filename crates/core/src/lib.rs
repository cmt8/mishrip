//! What is in a booster pack, and how the cards got there.
//!
//! A [`Product`] is one kind of booster: its cards, the print [`Sheet`]s they sit on,
//! and the [`Slot`]s a pack is filled from. [`Product::open`] rips one open and
//! [`Product::slot_odds`] / [`Product::copies_per_pack`] give the exact odds.

mod collation;
mod odds;
mod product;

pub use collation::Collation;
pub use odds::SlotOdds;
pub use product::{
    COMMON_BACK, Card, Draw, Finish, ImageRef, Order, Product, Pull, Rarity, Sheet, Side, Slot,
    Source, Split, Wrapper,
};

/// How native builds introduce themselves to Scryfall, which requires an app name and
/// version. Browsers send their own, which Scryfall asks web apps to leave alone.
pub const USER_AGENT: &str = concat!("mishrip/", env!("CARGO_PKG_VERSION"));

/// Every booster the app knows, oldest first.
///
/// To add one, describe it in `products/`, run `cargo run -p mishrip-fetch`, then list
/// the file it writes here.
pub fn catalog() -> Vec<Product> {
    [
        include_str!("../../../data/lea.json"),
        include_str!("../../../data/leb.json"),
        include_str!("../../../data/2ed.json"),
        include_str!("../../../data/arn.json"),
        include_str!("../../../data/tdm-collector.json"),
        include_str!("../../../data/eoe-collector.json"),
        include_str!("../../../data/ecl-collector.json"),
        include_str!("../../../data/sos-collector.json"),
        include_str!("../../../data/fra-collector.json"),
    ]
    .into_iter()
    .map(|json| serde_json::from_str(json).expect("data/ is out of date: run mishrip-fetch"))
    .collect()
}
