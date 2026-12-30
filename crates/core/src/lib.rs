//! What is in a booster pack, and how the cards got there.
//!
//! A [`Product`] is one kind of booster: its cards, the print [`Sheet`]s they sit on,
//! and the [`Slot`]s a pack is filled from. [`Product::open`] rips one open and
//! [`Product::slot_odds`] / [`Product::copies_per_pack`] give the exact odds.

mod collation;
mod odds;
mod omens;
mod places;
mod product;

pub use collation::Collation;
pub use odds::SlotOdds;
pub use omens::Omen;
pub use places::{Place, Places};
pub use product::{
    COMMON_BACK, Card, Draw, Finish, Flaw, ImageRef, Order, Product, Pull, Rarity, Sheet, Side,
    Slot, Source, Split, Wrapper,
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
        include_str!("../../../data/atq.json"),
        include_str!("../../../data/3ed.json"),
        include_str!("../../../data/leg.json"),
        include_str!("../../../data/drk.json"),
        include_str!("../../../data/fem.json"),
        include_str!("../../../data/4ed.json"),
        include_str!("../../../data/ice.json"),
        include_str!("../../../data/mir.json"),
        include_str!("../../../data/tmp.json"),
        include_str!("../../../data/usg.json"),
        include_str!("../../../data/ulg.json"),
        include_str!("../../../data/6ed.json"),
        include_str!("../../../data/uds.json"),
        include_str!("../../../data/mmq.json"),
        include_str!("../../../data/inv.json"),
        include_str!("../../../data/pls.json"),
        include_str!("../../../data/apc.json"),
        include_str!("../../../data/lrw.json"),
        include_str!("../../../data/zen.json"),
        include_str!("../../../data/wwk.json"),
        include_str!("../../../data/roe.json"),
        include_str!("../../../data/som.json"),
        include_str!("../../../data/nph.json"),
        include_str!("../../../data/dka.json"),
        include_str!("../../../data/rtr.json"),
        include_str!("../../../data/mma.json"),
        include_str!("../../../data/ktk.json"),
        include_str!("../../../data/soi.json"),
        include_str!("../../../data/ema.json"),
        include_str!("../../../data/emn.json"),
        include_str!("../../../data/aer.json"),
        include_str!("../../../data/hou.json"),
        include_str!("../../../data/xln.json"),
        include_str!("../../../data/dom.json"),
        include_str!("../../../data/uma.json"),
        include_str!("../../../data/war.json"),
        include_str!("../../../data/eld-collector.json"),
        include_str!("../../../data/iko.json"),
        include_str!("../../../data/2xm.json"),
        include_str!("../../../data/cmr-draft.json"),
        include_str!("../../../data/tsr.json"),
        include_str!("../../../data/stx.json"),
        include_str!("../../../data/mh2-draft.json"),
        include_str!("../../../data/neo.json"),
        include_str!("../../../data/one-collector.json"),
        include_str!("../../../data/mom-collector.json"),
        include_str!("../../../data/ltr-collector.json"),
        include_str!("../../../data/woe-collector.json"),
        include_str!("../../../data/ltr-special.json"),
        include_str!("../../../data/lci-collector.json"),
        include_str!("../../../data/rvr-collector.json"),
        include_str!("../../../data/mkm-play.json"),
        include_str!("../../../data/mkm-collector.json"),
        include_str!("../../../data/otj-collector.json"),
        include_str!("../../../data/mh3-collector.json"),
        include_str!("../../../data/acr-collector.json"),
        include_str!("../../../data/blb-collector.json"),
        include_str!("../../../data/dsk-collector.json"),
        include_str!("../../../data/fdn-collector.json"),
        include_str!("../../../data/inr-collector.json"),
        include_str!("../../../data/dft-collector.json"),
        include_str!("../../../data/tdm-collector.json"),
        include_str!("../../../data/fin-collector.json"),
        include_str!("../../../data/eoe-collector.json"),
        include_str!("../../../data/spm-collector.json"),
        include_str!("../../../data/tla-collector.json"),
        include_str!("../../../data/ecl-collector.json"),
        include_str!("../../../data/tmt-collector.json"),
        include_str!("../../../data/sos-collector.json"),
        include_str!("../../../data/msh-collector.json"),
        include_str!("../../../data/hob-collector.json"),
        include_str!("../../../data/fra-collector.json"),
        include_str!("../../../data/trk-collector.json"),
    ]
    .into_iter()
    .map(|json| serde_json::from_str(json).expect("data/ is out of date: run mishrip-fetch"))
    .collect()
}
