//! Oracle mode: every pack is one that is known to hold something good. This is for trying out what
//! hardly ever happens, so there is always a sign for it on the screen.

use std::collections::HashMap;

use mishrip_core::{Finish, Omen, Product, Pull};

use crate::keep;

/// Whether it is on, as it is remembered.
const SETTING: &str = "oracle";

pub struct Oracle {
    is_on: bool,
    /// How many packs of each product it has given out.
    given: HashMap<usize, usize>,
}

impl Oracle {
    pub fn new() -> Self {
        Self {
            is_on: keep::setting(SETTING).as_deref() == Some("on"),
            given: HashMap::new(),
        }
    }

    pub fn is_on(&self) -> bool {
        self.is_on
    }

    pub fn turn(&mut self, on: bool) {
        self.is_on = on;
        keep::set(SETTING, if on { "on" } else { "off" });
    }

    /// Which pack of a product comes next, if it is up to the oracle. After the last one it starts
    /// over.
    pub fn next(&mut self, index: usize, product: &Product) -> Option<(Omen, Vec<Pull>)> {
        if !self.is_on || product.omens.is_empty() {
            return None;
        }
        let given = self.given.entry(index).or_default();
        // Keep the exact pack we verified. A stale seed must never advertise a
        // different printing or finish, even after collation or RNG changes.
        for _ in &product.omens {
            let omen = product.omens[*given % product.omens.len()];
            *given += 1;
            let pulls = product.open_with(omen.seed);
            if omen.find(&pulls).is_some() {
                return Some((omen, pulls));
            }
        }
        None
    }
}

/// What it says about a pack that is still closed.
pub fn foretell(product: &Product, omen: Omen, pulls: &[Pull]) -> Option<String> {
    let pull = omen.find(pulls)?;
    let card = &product.cards[pull.card];
    let name = card.name.split(" // ").next().unwrap_or(&card.name);
    // An art card can have the very same name as the playable printing.
    let kind = match pull.finish {
        Finish::GoldStamped => "gold-stamped art card".to_owned(),
        _ if card.is_token() => format!("{} token", pull.finish.label().to_lowercase()),
        _ if card.treatment == "Art card" => "art card".to_owned(),
        _ => pull.finish.label().to_lowercase(),
    };
    let detail = match pull.serial {
        Some((number, run)) => format!("{kind} {number}/{run}"),
        None => kind,
    };
    Some(format!("Foretold #{} · {name}, {detail}", omen.place + 1))
}

#[cfg(test)]
mod tests {
    use mishrip_core::catalog;

    use super::*;

    #[test]
    fn it_gives_out_all_that_it_knows_and_starts_over() {
        let catalog = catalog();
        let mut oracle = Oracle::new();
        assert_eq!(oracle.next(0, &catalog[0]), None, "nobody has asked for it");
        oracle.turn(true);
        for product in [0, 3] {
            let omens = &catalog[product].omens;
            for omen in omens.iter().chain(&omens[..2]) {
                let next = oracle.next(product, &catalog[product]).unwrap();
                assert_eq!(next.0, *omen);
                assert_eq!(next.1, catalog[product].open_with(omen.seed));
            }
        }
        assert!(Oracle::new().is_on(), "it is still on the next day");
        oracle.turn(false);
        assert_eq!(oracle.next(0, &catalog[0]), None);
    }

    #[test]
    fn forecasts_distinguish_an_art_card_from_a_signed_playable_card() {
        let mut oracle = Oracle {
            is_on: true,
            given: HashMap::new(),
        };
        let mut art = 0;
        let mut signed = 0;
        for (index, product) in catalog().iter().enumerate() {
            for &expected in &product.omens {
                let (omen, pack) = oracle.next(index, product).unwrap();
                assert_eq!(omen, expected);
                let card = &product.cards[pack[omen.place].card];
                let forecast = foretell(product, omen, &pack).unwrap();
                assert!(forecast.contains(&format!("#{} · ", omen.place + 1)));
                assert!(forecast.contains(card.name.split(" // ").next().unwrap()));
                if let Some((n, run)) = pack[omen.place].serial {
                    assert!(forecast.contains(&format!("{n}/{run}")));
                }
                if omen.finish == Finish::StampedFoil {
                    assert!(forecast.contains("foil-stamped signature"), "{forecast}");
                    assert!(!forecast.contains("art card"), "{forecast}");
                }
                if card.treatment == "Art card" {
                    assert!(forecast.contains("art card"), "{forecast}");
                    art += 1;
                } else if omen.finish == Finish::Signed {
                    assert!(forecast.contains("hand-signed foil"), "{forecast}");
                    assert!(!forecast.contains("art card"));
                    signed += 1;
                }
            }
        }
        assert!(art > 0 && signed > 0);
    }

    #[test]
    fn a_stale_prediction_is_skipped_and_never_shown() {
        let mut product = catalog().remove(0);
        let mut oracle = Oracle {
            is_on: true,
            given: HashMap::new(),
        };
        let bad = Omen {
            place: usize::MAX,
            ..product.omens[0]
        };
        product.omens[0] = bad;
        assert_eq!(oracle.next(0, &product).unwrap().0, product.omens[1]);
        assert!(foretell(&product, bad, &product.open_with(bad.seed)).is_none());
        product.omens.truncate(1);
        assert!(oracle.next(0, &product).is_none());
    }
}
