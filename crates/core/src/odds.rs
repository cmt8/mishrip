use std::collections::{BTreeMap, HashSet};

use crate::{Draw, Finish, Product, Rarity};

/// The chance that one card in a slot is of a given kind.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotOdds<'a> {
    pub treatment: &'a str,
    pub rarity: Rarity,
    pub finish: Finish,
    pub chance: f64,
    pub estimate: bool,
}

impl Product {
    /// Every draw, with the slot that gets its cards and their average number in a pack.
    pub(crate) fn draws(&self) -> impl Iterator<Item = (usize, f64, &Draw)> {
        self.slots.iter().enumerate().flat_map(|(own, slot)| {
            let count = if slot.splits.is_empty() {
                slot.count as f64 / slot.total_weight()
            } else {
                // The weights are numbers of cards already.
                1.0
            };
            let draws = slot.draws.iter();
            draws.map(move |draw| (draw.slot.unwrap_or(own), count * draw.weight, draw))
        })
    }

    /// What a slot can hold, likeliest first. The chances add up to one.
    pub fn slot_odds(&self, slot: usize) -> Vec<SlotOdds<'_>> {
        let count = self.slots[slot].count as f64;
        let mut odds: Vec<SlotOdds<'_>> = Vec::new();
        for (_, cards, draw) in self.draws().filter(|&(gets, ..)| gets == slot) {
            let positions = &self.sheets[draw.sheet].positions;
            let chance = cards / count / positions.len() as f64;
            for &card in positions {
                let card = &self.cards[card];
                let same_kind = odds.iter_mut().find(|kind| {
                    kind.treatment == card.treatment
                        && kind.rarity == card.rarity
                        && kind.finish == draw.finish
                });
                match same_kind {
                    Some(kind) => kind.chance += chance,
                    None => odds.push(SlotOdds {
                        treatment: &card.treatment,
                        rarity: card.rarity,
                        finish: draw.finish,
                        chance,
                        estimate: draw.estimate,
                    }),
                }
            }
        }
        odds.sort_by(|a, b| b.chance.total_cmp(&a.chance));
        odds
    }

    /// Average number of copies of one printing, in one finish, per pack.
    ///
    /// For anything scarcer than a basic land this is also the chance of pulling it.
    pub fn copies_per_pack(&self, card: usize, finish: Finish) -> f64 {
        let draws = self.draws().filter(|(.., draw)| draw.finish == finish);
        let copies = draws.map(|(_, cards, draw)| {
            let positions = &self.sheets[draw.sheet].positions;
            let found = positions.iter().filter(|&&p| p == card).count();
            cards * found as f64 / positions.len() as f64
        });
        copies.sum()
    }

    /// The same for all printings, in every finish that they come in.
    pub(crate) fn copies(&self) -> BTreeMap<(usize, Finish), f64> {
        let mut copies = BTreeMap::new();
        for (_, cards, draw) in self.draws() {
            let positions = &self.sheets[draw.sheet].positions;
            for &card in positions {
                *copies.entry((card, draw.finish)).or_default() += cards / positions.len() as f64;
            }
        }
        copies
    }

    /// The cards, each with its finish, that are something special to find.
    ///
    /// Fewer than one pack in a hundred has a given one of them, and hardly more than one is in
    /// an average pack. Some sets have hundreds of cards that are scarce only because there are
    /// so many, and those are left out.
    pub fn scarce_cards(&self) -> HashSet<(usize, Finish)> {
        const IN_A_PACK: f64 = 1.4;
        let mut copies = self.copies();
        copies.retain(|&(card, finish), copies| {
            // Every pack has a token or a timeshifted card.
            let in_every_pack = finish == Finish::Nonfoil
                && matches!(self.cards[card].rarity, Rarity::Extra | Rarity::Special);
            !in_every_pack && *copies < 0.01
        });
        let mut cards: Vec<_> = copies.into_iter().collect();
        cards.sort_by(|a, b| a.1.total_cmp(&b.1));

        let mut scarce = HashSet::new();
        let mut in_a_pack = 0.0;
        // Published percentages are rounded, so cards that are equally scarce differ a little.
        for alike in cards.chunk_by(|a, b| b.1 < 1.02 * a.1) {
            in_a_pack += alike.iter().map(|(_, copies)| copies).sum::<f64>();
            if in_a_pack > IN_A_PACK {
                break;
            }
            scarce.extend(alike.iter().map(|(card, _)| *card));
        }
        scarce
    }

    /// Whether the odds of pulling this card rest on a guess.
    pub fn is_estimate(&self, card: usize, finish: Finish) -> bool {
        self.draws().any(|(.., draw)| {
            draw.estimate
                && draw.finish == finish
                && self.sheets[draw.sheet].positions.contains(&card)
        })
    }
}
