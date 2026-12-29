//! Packs that are known in advance, to try out what happens with cards that hardly ever turn up.

use rand::{SeedableRng as _, rngs::StdRng};
use serde::{Deserialize, Serialize};

use crate::{Finish, Product, Pull};

/// A pack that holds a certain card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Omen {
    /// What [`Product::open_with`] needs to open it.
    pub seed: u64,
    /// Which card in the pack it is, counted from 0.
    pub place: usize,
    /// Index into [`Product::cards`].
    pub card: usize,
    pub finish: Finish,
}

impl Omen {
    fn is(&self, pull: &Pull) -> bool {
        (pull.card, pull.finish) == (self.card, self.finish)
    }

    /// The card in a pack that this is about.
    pub fn find<'a>(&self, pack: &'a [Pull]) -> Option<&'a Pull> {
        pack.get(self.place).filter(|pull| self.is(pull))
    }
}

impl Product {
    /// Opens the pack that belongs to a seed. It is always the same one.
    pub fn open_with(&self, seed: u64) -> Vec<Pull> {
        self.open(&mut StdRng::seed_from_u64(seed))
    }

    /// Whether the pack that belongs to a seed holds a card, and where.
    pub fn foretell(&self, seed: u64, card: usize, finish: Finish) -> Option<Omen> {
        let mut omen = Omen {
            seed,
            place: 0,
            card,
            finish,
        };
        let pack = self.open_with(seed);
        omen.place = pack.iter().position(|pull| omen.is(pull))?;
        Some(omen)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use crate::catalog;

    /// If this fails after a change to what is in the packs, or after an update of `rand`, run
    /// `cargo run -p mishrip-fetch`. That looks for new ones.
    #[test]
    fn every_omen_comes_true() {
        for product in catalog() {
            let id = &product.id;
            assert!(product.omens.len() >= 3, "{id} has too few");
            for omen in &product.omens {
                let pack = product.open_with(omen.seed);
                let name = &product.cards[omen.card].name;
                let found = omen.find(&pack);
                assert!(found.is_some(), "{id}: no {name} with seed {}", omen.seed);
            }
            let seeds: HashSet<u64> = product.omens.iter().map(|omen| omen.seed).collect();
            assert_eq!(seeds.len(), product.omens.len(), "{id} has the same twice");
        }
    }

    #[test]
    fn every_kind_of_numbered_card_can_be_seen() {
        for product in catalog() {
            for (sheet, finish, run) in product
                .slots
                .iter()
                .flat_map(|slot| &slot.draws)
                .filter_map(|draw| Some((&product.sheets[draw.sheet], draw.finish, draw.numbered?)))
            {
                let is_shown = product
                    .omens
                    .iter()
                    .any(|omen| omen.finish == finish && sheet.positions.contains(&omen.card));
                assert!(is_shown, "{}: {}, of {run}", product.id, sheet.name);
            }
        }
    }
}
