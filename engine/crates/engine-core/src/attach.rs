//! What may be attached to what (CR 701.3a (2026-11-06), 301.5, 303.4; D-114). Text:
//! docs/rules-notes/d114-attach.md.
//!
//! One judge, asked by everything that attaches or keeps attached: the state-based actions
//! (704.5m: an Aura on an illegal object goes to the graveyard; 704.5n: an Equipment is
//! unattached), an Aura entering attached to an object chosen for it (303.4f–g:
//! `replacement::aura_hosts`), and every attach effect (701.3b, 303.4j, 301.5b: it doesn't
//! move). Attaching is not targeting (115.10a): hexproof and shroud don't matter here, an
//! enchant ability is matched as a description (`targeting::describes`); protection does
//! (702.16c–d, `protection::may_attach`).

use crate::ids::ObjectId;
use crate::layers::{Characteristics, chars};
use crate::stack::Target;
use crate::state::GameState;
use crate::zones::Zone;
use alloc::vec::Vec;
use card_model::{AbilityDef, CardType, TargetFilter};

/// What kind of attachment a permanent is, by its characteristics (CR 701.3b: only an Aura,
/// Equipment or Fortification can be attached; this engine has no Fortification yet).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Aura,
    Equipment,
    Neither,
}

/// CR 205.3: what its subtypes make it (an Aura that is also an Equipment is judged as an
/// Aura — no card is both).
pub fn kind(c: &Characteristics) -> Kind {
    if c.has_subtype("Aura") {
        Kind::Aura
    } else if c.has_subtype("Equipment") {
        Kind::Equipment
    } else {
        Kind::Neither
    }
}

/// The enchant abilities of `id` (CR 702.5c). A current Aura
/// can have lost its enchant ability in layer 6 (CR 704.5m).
pub fn enchant(st: &GameState, id: ObjectId) -> Vec<TargetFilter> {
    chars(st, id)
        .abilities
        .iter()
        .filter_map(|a| match st.catalog.ability(*a) {
            AbilityDef::Enchant(f) => Some(f.clone()),
            _ => None,
        })
        .collect()
}

/// CR 303.4, 303.4d, 702.5c, 702.16c: may an Aura with characteristics `aura` and enchant
/// abilities `enchant` be (or stay) attached to `host`? `aura_id` is the Aura, if it is an
/// object yet (`None` for one entering the battlefield, CR 303.4f). Judged for the Aura's
/// controller (`aura.controller`): "enchant creature you control".
pub fn may_enchant(
    st: &GameState,
    aura_id: Option<ObjectId>,
    aura: &Characteristics,
    enchant: &[TargetFilter],
    host: ObjectId,
) -> bool {
    // CR 702.5a: without an enchant ability there is nothing it can enchant.
    !enchant.is_empty()
        // CR 303.4d: not itself; an Aura that is also a creature can't enchant anything.
        && aura_id != Some(host)
        && !aura.is(CardType::Creature)
        && st.objects.get(&host).is_some_and(|o| match o.zone {
            Zone::Battlefield => crate::protection::may_be_attached(st, aura_id,aura, host),
            // CR 113.6. Protection on a graveyard card is inactive.
            Zone::Graveyard => enchant.iter().all(|f| matches!(f, TargetFilter::CardInGraveyard { .. })),
            _ => false,
        })
        && enchant.iter().all(|f| {
            // D-1104. “Another Aura” cannot count this same
            // Aura when rechecking an existing attachment.
            crate::targeting::describes(st, f, Target::Object(host), aura.controller, aura_id, aura_id)
        })
}

/// CR 303.4e–f, 702.16c. A nontargeted attachment or a
/// continued attachment ignores hexproof but respects protection.
pub(crate) fn may_enchant_player(
    st: &GameState,
    aura: &Characteristics,
    enchant: &[TargetFilter],
    player: crate::ids::PlayerId,
) -> bool {
    st.in_game(player)
        && !enchant.is_empty()
        && !aura.is(CardType::Creature)
        && enchant.iter().all(|f| {
            crate::targeting::describes(st, f, Target::Player(player), aura.controller, None, None)
        })
        && !crate::protection::protects(
            st,
            Target::Player(player),
            crate::protection::Source::of(aura),
        )
}

/// CR 701.3b. Unlike checking an existing attachment, a move
/// must also change the host to give the Aura a fresh timestamp.
pub(crate) fn can_move_to_player(
    st: &GameState,
    id: ObjectId,
    aura: &Characteristics,
    player: crate::ids::PlayerId,
) -> bool {
    st.object(id).attached_player != Some(player)
        && kind(aura) == Kind::Aura
        && may_enchant_player(st, aura, &enchant(st, id), player)
}

/// CR 702.151. Look at actual activated abilities, including
/// changes in layers 1 and 6. Either activation identifies its pair.
pub(crate) fn reconfigure(st: &GameState, c: &Characteristics) -> Option<card_model::CardDefId> {
    if !c.has_subtype("Equipment") {
        return None;
    }
    c.abilities.iter().find_map(|a| {
        matches!(
            st.catalog.ability(*a),
            AbilityDef::Activated {
                body: card_model::Body::Effect(card_model::Mode {
                    effect: card_model::Effect::Reconfigure { .. },
                    ..
                }),
                ..
            }
        )
        .then_some(a.card)
    })
}

/// CR 301.5, 301.5c, 702.16d: may the Equipment `id` (characteristics `equipment`) be (or
/// stay) attached to `host`? Only to another creature without protection from it.
/// Equipment creatures must have reconfigure.
pub fn may_equip(
    st: &GameState,
    id: ObjectId,
    equipment: &Characteristics,
    host: ObjectId,
) -> bool {
    can_equip(st, id, equipment, host, false)
}

fn can_equip(
    st: &GameState,
    id: ObjectId,
    equipment: &Characteristics,
    host: ObjectId,
    as_creature: bool,
) -> bool {
    if !equipment.has_subtype("Equipment")
        || (equipment.is(CardType::Creature) && reconfigure(st, equipment).is_none())
        || host == id
        || st
            .objects
            .get(&host)
            .is_none_or(|x| x.zone != Zone::Battlefield)
    {
        return false;
    }
    // CR 701.3b, 704.5n. Use current layered power, including
    // this Equipment's bonus if it is already attached.
    let current = chars(st, host);
    (as_creature || current.is(CardType::Creature))
        && equipment
            .abilities
            .iter()
            .all(|&a| match st.catalog.ability(a) {
                AbilityDef::EquipMinimumPower(minimum) => current
                    .power
                    .is_some_and(|power| i64::from(power) >= i64::from(*minimum)),
                _ => true,
            })
        && crate::protection::may_be_attached(st, Some(id), equipment, host)
}

/// CR 701.3a–b: may the permanent `id`, as it is now, be attached to `host`? Something
/// that is neither an Aura nor an Equipment can't be attached to anything.
pub fn may_attach(st: &GameState, id: ObjectId, host: ObjectId) -> bool {
    let c = chars(st, id);
    match kind(&c) {
        Kind::Aura => may_enchant(st, Some(id), &c, &enchant(st, id), host),
        Kind::Equipment => may_equip(st, id, &c, host),
        Kind::Neither => false,
    }
}

/// CR 701.3b. An illegal attachment or the same host does nothing.
/// CR 702.6e. Treat the planeswalker as a creature only for the
/// corresponding equip action. Ordinary rules apply at the next SBA.
pub(crate) fn can_move(st: &GameState, id: ObjectId, host: ObjectId, walker: bool) -> bool {
    let on_battlefield = |st: &GameState, x: ObjectId| {
        st.objects
            .get(&x)
            .is_some_and(|o| o.zone == Zone::Battlefield)
    };
    if !on_battlefield(st, id)
        || st.object(id).attached_to == Some(host)
        || !on_battlefield(st, host)
    {
        return false;
    }
    if walker {
        chars(st, host).is(CardType::Planeswalker) && can_equip(st, id, &chars(st, id), host, true)
    } else {
        may_attach(st, id, host)
    }
}
