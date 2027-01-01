//! CR 709.5 (2026-11-06). See docs/rules-notes/d896-rooms.md.

use crate::{PlayerId, layers::Characteristics, objects::GameObject, zones::Zone};
use card_model::{CardCatalog, CardDefId};
use serde::{Deserialize, Serialize};

/// A door is a half of the split card, even on a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Door {
    Left,
    Right,
}

impl Door {
    pub fn face(self) -> u8 {
        match self {
            Self::Left => 1,
            Self::Right => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

/// The unlocked designations are independent of the permanent's copiable values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Doors {
    pub left: bool,
    pub right: bool,
}

impl Doors {
    pub(crate) fn locked(&self) -> bool {
        !self.left && !self.right
    }

    pub fn unlocked(self, door: Door) -> bool {
        match door {
            Door::Left => self.left,
            Door::Right => self.right,
        }
    }

    pub fn label(self) -> &'static str {
        match (self.left, self.right) {
            (true, true) => "Fully unlocked",
            (true, false) => "Left door unlocked",
            (false, true) => "Right door unlocked",
            (false, false) => "Both doors locked",
        }
    }

    pub(crate) fn lock(&mut self, door: Door) {
        match door {
            Door::Left => self.left = false,
            Door::Right => self.right = false,
        }
    }

    pub(crate) fn unlock(&mut self, door: Door) {
        match door {
            Door::Left => self.left = true,
            Door::Right => self.right = true,
        }
    }
}

impl GameObject {
    /// The combined catalog entry, including when this is a token or a copy.
    pub(crate) fn room(&self, catalog: &CardCatalog) -> Option<CardDefId> {
        if !matches!(self.zone, Zone::Battlefield | Zone::PhasedOut) || self.face_down.is_some() {
            return None;
        }
        let card = self
            .copy
            .as_ref()
            .map_or(self.card, |v| catalog.card_of(v.card));
        catalog.get(card).is_room().then_some(card)
    }
}

/// CR 709.4–5. Start with only the relevant halves. Do this before
/// adding copy exceptions, grants or other layer effects. Keep each
/// ability's catalog identity, including the indices of abilities it grants.
pub(crate) fn characteristics(
    catalog: &CardCatalog,
    card: CardDefId,
    doors: Doors,
    controller: PlayerId,
) -> Characteristics {
    let half = |door: Door| {
        let entry = catalog.face(card, door.face());
        Characteristics::printed(entry, catalog.get(entry), controller)
    };
    match (doors.left, doors.right) {
        (true, false) => half(Door::Left),
        (false, true) => half(Door::Right),
        (left, _) => {
            let mut c = Characteristics::printed(card, catalog.get(card), controller);
            if left {
                for door in [Door::Left, Door::Right] {
                    let h = half(door);
                    c.abilities.extend(h.abilities);
                    c.keywords.extend(h.keywords);
                }
            } else {
                c.name.clear();
                c.mana_cost = None;
                c.colors.clear();
            }
            c
        }
    }
}
