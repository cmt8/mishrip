//! Zones (CR 400) and the ordered per-zone object index.

use crate::ids::{ObjectId, PlayerId};
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Zone {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Stack,
    Exile,
    Command,
    /// Not a zone of the rules: where the engine keeps a phased-out permanent (CR 702.26d:
    /// phasing doesn't change a permanent's zone; D-108). A phased-out permanent is treated
    /// as though it doesn't exist (702.26b), so it is in no list that says what is on the
    /// battlefield and no `zone == Battlefield` test passes for it; the few rules that see it
    /// name this zone. No event ever moves an object into or out of it.
    PhasedOut,
}

impl Zone {
    /// The same zone as a card's text names it.
    pub fn affect(self) -> card_model::AffectZone {
        use card_model::AffectZone as A;
        match self {
            Zone::Library => A::Library,
            Zone::Hand => A::Hand,
            Zone::Battlefield => A::Battlefield,
            Zone::Graveyard => A::Graveyard,
            Zone::Stack => A::Stack,
            Zone::Exile => A::Exile,
            Zone::Command => A::Command,
            // CR 702.26d: still on the battlefield as far as its zone goes.
            Zone::PhasedOut => A::Battlefield,
        }
    }

    pub fn from_affect(z: card_model::AffectZone) -> Zone {
        use card_model::AffectZone as A;
        match z {
            A::Library => Zone::Library,
            A::Hand => Zone::Hand,
            A::Battlefield => Zone::Battlefield,
            A::Graveyard => Zone::Graveyard,
            A::Stack => Zone::Stack,
            A::Exile => Zone::Exile,
            A::Command => Zone::Command,
        }
    }

    /// CR 400.1, 601.2a. Use the spell's original zone and
    /// card owner, both during casting and in turn history.
    pub(crate) fn matches_origin(self, own: bool, origin: card_model::CastOrigin) -> bool {
        use card_model::CastOrigin::*;
        match origin {
            YourGraveyard => own && self == Zone::Graveyard,
            Exile => self == Zone::Exile,
            YourGraveyardOrExile => self == Zone::Exile || own && self == Zone::Graveyard,
            OutsideYourHand => !own || self != Zone::Hand,
        }
    }

    /// CR 400.1 (2026-11-06): library, hand and graveyard are per-player zones.
    pub fn is_per_player(self) -> bool {
        matches!(self, Zone::Library | Zone::Hand | Zone::Graveyard)
    }
}

/// Where in a library an object goes (CR 401).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LibraryPosition {
    Top,
    Bottom,
    /// Beneath this many cards ("second from the top" is beneath one): the card goes into
    /// the library with that many cards above it; with fewer cards in the library than
    /// that, it goes on the bottom (CR 401.7).
    Beneath(u32),
}

/// Ordered contents of every zone.
///
/// Ordering conventions (documented in CLAUDE.md):
/// - library: index 0 = **bottom**, last = **top** (draw = pop).
/// - graveyard: last = most recently put there (top).
/// - battlefield/hand/exile/command: insertion order (= timestamp order for the battlefield).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneIndex {
    pub libraries: Vec<Vec<ObjectId>>,
    pub hands: Vec<Vec<ObjectId>>,
    pub graveyards: Vec<Vec<ObjectId>>,
    pub battlefield: Vec<ObjectId>,
    pub exile: Vec<ObjectId>,
    pub command: Vec<ObjectId>,
    /// Phased-out permanents (CR 702.26b, [`Zone::PhasedOut`]), in the order they phased out.
    /// Serialized only when there are some.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phased_out: Vec<ObjectId>,
}

impl ZoneIndex {
    pub fn new(num_players: usize) -> Self {
        ZoneIndex {
            libraries: (0..num_players).map(|_| Vec::new()).collect(),
            hands: (0..num_players).map(|_| Vec::new()).collect(),
            graveyards: (0..num_players).map(|_| Vec::new()).collect(),
            ..Default::default()
        }
    }

    /// The list for `zone`; `owner` selects the per-player list where relevant.
    /// The stack is not here: it is `GameState::stack` (see `stack.rs`).
    pub fn list(&self, zone: Zone, owner: PlayerId) -> &Vec<ObjectId> {
        match zone {
            Zone::Library => &self.libraries[owner.index()],
            Zone::Hand => &self.hands[owner.index()],
            Zone::Graveyard => &self.graveyards[owner.index()],
            Zone::Battlefield => &self.battlefield,
            Zone::Exile => &self.exile,
            Zone::Command => &self.command,
            Zone::PhasedOut => &self.phased_out,
            Zone::Stack => panic!("the stack is GameState::stack"),
        }
    }

    pub(crate) fn list_mut(&mut self, zone: Zone, owner: PlayerId) -> &mut Vec<ObjectId> {
        match zone {
            Zone::Library => &mut self.libraries[owner.index()],
            Zone::Hand => &mut self.hands[owner.index()],
            Zone::Graveyard => &mut self.graveyards[owner.index()],
            Zone::Battlefield => &mut self.battlefield,
            Zone::Exile => &mut self.exile,
            Zone::Command => &mut self.command,
            Zone::PhasedOut => &mut self.phased_out,
            Zone::Stack => panic!("the stack is GameState::stack"),
        }
    }

    /// Every (zone, owner-or-None, list) triple, in a fixed order. Used by invariant checks.
    pub fn all_lists(&self) -> Vec<(Zone, Option<PlayerId>, &Vec<ObjectId>)> {
        let mut out = Vec::new();
        for (zone, lists) in [
            (Zone::Library, &self.libraries),
            (Zone::Hand, &self.hands),
            (Zone::Graveyard, &self.graveyards),
        ] {
            for (i, l) in lists.iter().enumerate() {
                out.push((zone, Some(PlayerId(i as u8)), l));
            }
        }
        out.push((Zone::Battlefield, None, &self.battlefield));
        out.push((Zone::Exile, None, &self.exile));
        out.push((Zone::Command, None, &self.command));
        out.push((Zone::PhasedOut, None, &self.phased_out));
        out
    }
}

#[test]
fn outside_your_hand_includes_another_players_hand() {
    use card_model::CastOrigin::OutsideYourHand;
    assert!(!Zone::Hand.matches_origin(true, OutsideYourHand));
    assert!(Zone::Hand.matches_origin(false, OutsideYourHand));
    assert!(Zone::Graveyard.matches_origin(true, OutsideYourHand));
}
