//! Validate one ability in its original face and slot. Check links and
//! contextual references before dispatching to the individual ability kinds.

mod definition;
mod events;
mod origin;
mod targets;
mod triggers;

use super::FaceContext;
use crate::rules::Rules;
use card_model::{self as cm, AbilityDef};

/// A numeric index is meaningful only in its own list.
#[derive(Clone, Copy)]
pub(super) enum Slot {
    Printed(usize),
    Granted(usize),
}

impl Slot {
    fn index(self) -> usize {
        match self {
            Self::Printed(i) | Self::Granted(i) => i,
        }
    }
    fn at(self, message: String) -> String {
        match self {
            Self::Printed(i) => format!("ability {i}: {message}"),
            Self::Granted(i) => format!("granted ability {i}: {message}"),
        }
    }
}

struct AbilityCheck<'a> {
    face: &'a FaceContext<'a>,
    slot: Slot,
    definition: &'a AbilityDef,
    rules: Rules<'a>,
}

/// Whether an ability has a specific origin elsewhere on the face.
struct Origin {
    copied_partner: bool,
    watches_departure: bool,
    storm: Option<u16>,
    carried: bool,
}

/// Indices checked against the actual casting permissions on this card.
struct SpellLinks<'a> {
    exile_uncast: bool,
    cascade: Option<(cm::CascadeGrant<'a>, &'a [u16])>,
    stack_price: Option<u16>,
    affinity: Option<u16>,
    replicate: Option<u16>,
    ripple: Option<u16>,
    demonstrate: Option<u16>,
}

impl FaceContext<'_> {
    pub(super) fn check(&self, a: &AbilityDef, slot: Slot, p: &mut Vec<String>) {
        let ability = AbilityCheck {
            face: self,
            slot,
            definition: a,
            rules: Rules::of(a),
        };
        let Some(origin) = ability.origin(p) else {
            return;
        };
        let spells = ability.spell_links(&origin, p);
        let changed_text = matches!(a, AbilityDef::AlternativeCost(alt) if matches!(alt.kind, card_model::AltKind::Overload(_)|card_model::AltKind::Cleave(_)));
        let kicked_return = ability.targets(changed_text, p);
        ability.payment_and_zone_references(&origin, changed_text, p);
        ability.combat_references(p);
        ability.departures(&origin, p);
        ability.delayed_references(p);
        ability.trigger_context(kicked_return, p);
        ability.conditions(p);
        ability.check_definition(&origin, &spells, p);
    }
}
