//! Where in a pack the good cards are, and where the token.

use std::collections::BTreeMap;

use rand::{SeedableRng as _, rngs::StdRng};

use crate::{Card, Finish, Product, Pull, Rarity};

/// What to expect of the card at one place in a pack.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    /// The chance that it is rare, or better.
    pub rare: f64,
    /// Whether the scarcest cards of all turn up here.
    pub headliner: bool,
    /// The chance that it is a token.
    pub token: f64,
}

/// The places in the packs of one product.
#[derive(Clone, Debug)]
pub struct Places {
    /// For every slot, what to expect of its cards, from the last one to the first.
    slots: Vec<Vec<Place>>,
}

impl Product {
    /// Works out where the good cards lie, and where the token.
    ///
    /// Which card of a slot is the rare one can depend on the rest of the pack, so this opens
    /// some to find out. What it finds in there does not matter, only which sheets the cards
    /// came from.
    pub fn places(&self) -> Places {
        const PACKS: usize = 600;
        let share = |of: fn(&Card) -> bool| -> Vec<f64> {
            let sheets = self.sheets.iter().map(|sheet| {
                let cards = sheet.positions.iter().map(|&card| &self.cards[card]);
                cards.filter(|card| of(card)).count() as f64 / sheet.positions.len() as f64
            });
            sheets.collect()
        };
        let (rares, tokens) = (share(is_rare), share(Card::is_token));

        let mut places = Places {
            slots: vec![Vec::new(); self.slots.len()],
        };
        let mut rng = StdRng::seed_from_u64(0);
        for _ in 0..PACKS {
            let (draws, pack): (Vec<_>, Vec<_>) = self.deal(&mut rng).into_iter().unzip();
            for (draw, (slot, seat)) in draws.into_iter().zip(places.seats(&pack)) {
                let Some(seat) = seat else { continue };
                let slot = &mut places.slots[slot];
                if slot.len() <= seat {
                    slot.resize(seat + 1, Place::default());
                }
                slot[seat].rare += rares[draw.sheet] / PACKS as f64;
                slot[seat].token += tokens[draw.sheet] / PACKS as f64;
            }
        }
        for place in places.slots.iter_mut().flatten() {
            // Adding up hundreds of numbers leaves a trace.
            for chance in [&mut place.rare, &mut place.token] {
                *chance = (*chance * 1e9).round() / 1e9;
            }
        }
        self.find_headliner(&mut places);
        places
    }

    /// Marks the places with the scarcest cards. Only those count that mostly have a rare: now
    /// and then a common is replaced by something wonderful, but nobody waits for that one.
    fn find_headliner(&self, places: &mut Places) {
        let all = places.slots.iter().flatten();
        let most = all.map(|place| place.rare).fold(0.0, f64::max);
        let often = 0.5_f64.min(0.8 * most);
        let copies = self.copies();
        let mut slots = Vec::new();
        for (slot, seats) in places.slots.iter().enumerate() {
            if seats.iter().any(|place| place.rare >= often) {
                slots.push((slot, self.scarcity(slot, &copies)));
            }
        }
        let scarcest = |(_, (copies, _)): &(usize, (f64, f64))| *copies;
        let limit = 1.05 * slots.iter().map(scarcest).fold(f64::INFINITY, f64::min);
        // If two slots have cards as scarce as each other, the one with more of them wins.
        let best = slots.iter().filter(|slot| scarcest(slot) <= limit);
        let best = best.max_by(|(_, (_, a)), (_, (_, b))| a.total_cmp(b));
        if let Some(&(slot, _)) = best {
            for place in &mut places.slots[slot] {
                place.headliner = place.rare >= often;
            }
        }
    }

    /// How many copies of the scarcest rare card of a slot are in an average pack. And how
    /// scarce the cards in it are on average, on a scale that goes up by one for every rare that
    /// is half as frequent.
    fn scarcity(&self, slot: usize, copies: &BTreeMap<(usize, Finish), f64>) -> (f64, f64) {
        let (mut least, mut scarce) = (f64::INFINITY, 0.0);
        for (_, cards, draw) in self.draws().filter(|&(gets, ..)| gets == slot) {
            let positions = &self.sheets[draw.sheet].positions;
            for &card in positions.iter().filter(|&&card| is_rare(&self.cards[card])) {
                let copies = copies[&(card, draw.finish)];
                least = least.min(copies);
                scarce -= cards / positions.len() as f64 * copies.min(1.0).log2();
            }
        }
        (least, scarce / self.slots[slot].count as f64)
    }
}

fn is_rare(card: &Card) -> bool {
    card.rarity >= Rarity::Rare
}

impl Places {
    /// What was to be expected of every card of a pack.
    pub fn of(&self, pack: &[Pull]) -> Vec<Place> {
        let place = |(slot, seat): (usize, Option<usize>)| self.slots[slot].get(seat?).copied();
        let places = self.seats(pack).into_iter().map(place);
        places.map(Option::unwrap_or_default).collect()
    }

    /// The best that can be said about any place of a slot.
    pub fn best(&self, slot: usize) -> Place {
        let places = self.slots[slot].iter();
        places.fold(Place::default(), |best, place| Place {
            rare: best.rare.max(place.rare),
            headliner: best.headliner || place.headliner,
            token: best.token.max(place.token),
        })
    }

    /// Which slot each card belongs to and which card of that slot it is, counted from the last.
    /// Nothing is to be said about strays, as that would only show up in packs that have one.
    fn seats(&self, pack: &[Pull]) -> Vec<(usize, Option<usize>)> {
        let mut behind = vec![0; self.slots.len()];
        let seat = |pull: &Pull| {
            let seat = (!pull.stray).then_some(behind[pull.slot]);
            behind[pull.slot] += usize::from(!pull.stray);
            (pull.slot, seat)
        };
        let mut seats: Vec<_> = pack.iter().rev().map(seat).collect();
        seats.reverse();
        seats
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    /// A star for the headliner, a full gem for a rare in every pack, a hollow one for some, and a coin
    /// for the token.
    fn marks(places: &[Place]) -> String {
        let mark = |place: &Place| match place {
            Place {
                headliner: true, ..
            } => '★',
            Place { rare, .. } if *rare > 0.9 => '◆',
            Place { rare, .. } if *rare > 0.045 => '◇',
            Place { token, .. } if *token > 0.5 => '◉',
            _ => '·',
        };
        places.iter().map(mark).collect()
    }

    #[test]
    fn the_good_places_are_known_before_a_pack_is_opened() {
        let packs = [
            // The rare lies at the bottom.
            ("lea", "··············★"),
            // It is the last but one or the last of four cards, one of them a legend.
            ("dom", "············★◇·◉"),
            ("war", "·············★·◉"),
            // Old cards are scarcer there than the rares of the set.
            ("tsr", "·············◆★◉"),
            // A foil and one other card can be anything. In front is a token, or an art card.
            ("mkm-play", "◉·◇★◇··········"),
            // The One Ring is among the foil commons, but nobody finds it.
            ("ltr-collector", "·······◆◆◆·◆◇·★◉"),
        ];
        let catalog = catalog();
        for (id, expected) in packs {
            let product = catalog.iter().find(|product| product.id == id).unwrap();
            let places = product.places();
            let mut rng = StdRng::seed_from_u64(7);
            for _ in 0..200 {
                let pack = product.open(&mut rng);
                if pack.iter().all(|pull| !pull.stray) {
                    assert_eq!(marks(&places.of(&pack)), expected, "{id}");
                }
            }
        }
    }

    #[test]
    fn marks_tell_the_truth() {
        for product in catalog() {
            let places = product.places();
            let mut rng = StdRng::seed_from_u64(8);
            let mut headliners = 0;
            for _ in 0..300 {
                let pack = product.open(&mut rng);
                let expected = places.of(&pack);
                for (place, pull) in expected.iter().zip(&pack) {
                    let card = &product.cards[pull.card];
                    for (found, chance) in
                        [(is_rare(card), place.rare), (card.is_token(), place.token)]
                    {
                        assert!(found || chance < 1.0, "{} never fails", product.id);
                        assert!(!found || chance > 0.0 || pull.stray, "{}", product.id);
                    }
                }
                headliners += expected.iter().filter(|place| place.headliner).count();
            }
            // Double Masters has two rares, and the smallest sets have them among the uncommons.
            let id = &product.id;
            assert!([300, 600].contains(&headliners), "{id}: {headliners}");
        }
    }

    #[test]
    fn every_token_has_its_place() {
        for product in catalog() {
            let places = product.places();
            for (index, slot) in product.slots.iter().enumerate() {
                let named = slot.label.to_lowercase().contains("token");
                let token = places.best(index).token;
                assert_eq!(named, token > 0.5, "{}: {} {token}", product.id, slot.label);
            }
        }
    }

    #[test]
    fn a_foil_among_other_cards_is_not_given_away() {
        let catalog = catalog();
        let product = catalog.iter().find(|product| product.id == "lrw").unwrap();
        let places = product.places();
        let mut rng = StdRng::seed_from_u64(9);
        let pack = loop {
            let pack = product.open(&mut rng);
            if let Some(foil) = pack.iter().find(|pull| pull.stray) {
                assert_ne!(foil.finish, Finish::Nonfoil);
                break pack;
            }
        };
        let of = places.of(&pack);
        let foil = pack.iter().position(|pull| pull.stray).unwrap();
        assert_eq!(of[foil], Place::default());
        assert_eq!(of.iter().filter(|place| place.headliner).count(), 1);
    }
}
