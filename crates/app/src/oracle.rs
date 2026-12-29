//! Oracle mode: every pack is one that is known to hold something good. This is for trying out what
//! hardly ever happens, so there is always a sign for it on the screen.

use std::collections::HashMap;

use mishrip_core::{Omen, Product, Pull};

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
    pub fn next(&mut self, index: usize, product: &Product) -> Option<Omen> {
        if !self.is_on || product.omens.is_empty() {
            return None;
        }
        let given = self.given.entry(index).or_default();
        let omen = product.omens[*given % product.omens.len()];
        *given += 1;
        Some(omen)
    }
}

/// What it says about a pack that is still closed.
pub fn foretell(product: &Product, pull: &Pull) -> String {
    let name = &product.cards[pull.card].name;
    let name = name.split(" // ").next().unwrap_or(name);
    match pull.serial {
        Some((number, run)) => format!("Foretold: {name}, {number} of {run}"),
        None => format!("Foretold: {name}, {}", pull.finish.label().to_lowercase()),
    }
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
                assert_eq!(oracle.next(product, &catalog[product]), Some(*omen));
            }
        }
        assert!(Oracle::new().is_on(), "it is still on the next day");
        oracle.turn(false);
        assert_eq!(oracle.next(0, &catalog[0]), None);
    }
}
