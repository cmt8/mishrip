use crate::{Finish, Product, Rarity};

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
    /// What a slot can hold, likeliest first. The chances add up to one.
    pub fn slot_odds(&self, slot: usize) -> Vec<SlotOdds<'_>> {
        let slot = &self.slots[slot];
        let mut odds: Vec<SlotOdds<'_>> = Vec::new();
        for draw in &slot.draws {
            let positions = &self.sheets[draw.sheet].positions;
            let chance = draw.weight / slot.total_weight() / positions.len() as f64;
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
        let mut copies = 0.0;
        for slot in &self.slots {
            for draw in slot.draws.iter().filter(|draw| draw.finish == finish) {
                let positions = &self.sheets[draw.sheet].positions;
                let share = positions.iter().filter(|&&p| p == card).count() as f64
                    / positions.len() as f64;
                copies += slot.count as f64 * draw.weight / slot.total_weight() * share;
            }
        }
        copies
    }

    /// Whether the odds of pulling this card rest on a guess.
    pub fn is_estimate(&self, card: usize, finish: Finish) -> bool {
        self.slots.iter().flat_map(|slot| &slot.draws).any(|draw| {
            draw.estimate
                && draw.finish == finish
                && self.sheets[draw.sheet].positions.contains(&card)
        })
    }
}
