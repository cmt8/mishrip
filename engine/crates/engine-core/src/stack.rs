//! The stack (CR 405). Spells are card objects in `GameState::objects` with `zone == Stack`;
//! activated abilities on the stack are objects that are **not cards** (CR 602.2a) and live
//! only here. `GameState::stack` is the single source of truth for stack order (last = top).

use crate::ids::{ObjectId, PlayerId};
use crate::layers::Characteristics;
use alloc::vec::Vec;
use card_model::{AbilityId, CardDefId};
use serde::{Deserialize, Serialize};

/// A chosen target (CR 115).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Target {
    Player(PlayerId),
    /// A permanent, or a spell on the stack.
    Object(ObjectId),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StackKind {
    /// The spell is the card object with the same id.
    Spell,
    /// An activated or triggered ability of `source`, whose card is `source_card`.
    /// `ability` is its text: of that card, or of the card that gave `source` the ability.
    /// An inherent player ability uses NO_SOURCE and a synthetic ability ID (CR 702.179d, 726.2).
    Ability {
        source: ObjectId,
        source_card: CardDefId,
        ability: AbilityId,
        /// A triggered ability (CR 603) rather than an activated one (CR 602).
        triggered: bool,
    },
}

/// D-292. Slots passed over before a later instruction in the
/// same mode. Only actual choices go in target lists and events.
/// Each pair is (chosen mode position, printed slot), in order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetGaps(Vec<(usize, usize)>);

impl TargetGaps {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn skip(&mut self, mode: usize, slots: core::ops::Range<usize>) {
        self.0.extend(slots.map(|i| (mode, i)));
    }

    /// D-552. Resolution has checked the player for each slot
    /// and compacted the targets of this variable group.
    pub(crate) fn clear_mode(&mut self, mode: usize) {
        self.0.retain(|(k, _)| *k != mode);
    }

    /// Printed slot for the nth chosen target or the next choice.
    pub fn slot(&self, mode: usize, mut n: usize) -> usize {
        for &(k, skipped) in &self.0 {
            if k == mode && skipped <= n {
                n += 1;
            }
        }
        n
    }

    /// Position of a group boundary in the compact target list.
    pub(crate) fn before(&self, mode: usize, slot: usize) -> usize {
        slot.saturating_sub(
            self.0
                .iter()
                .filter(|&&(k, i)| k == mode && i < slot)
                .count(),
        )
    }

    pub(crate) fn index(&self, mode: usize, slot: usize) -> Option<usize> {
        (!self.0.contains(&(mode, slot))).then(|| self.before(mode, slot))
    }
}

/// CR 601.2d, 115.7f: the assigned amounts stay with the target
/// slots, even when a spell or ability is copied or retargeted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DivisionChoice {
    /// Index into the chosen modes, just as for StackObject::targets.
    pub mode: usize,
    pub first: u8,
    pub kind: card_model::DivisionKind,
    pub shares: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevealedPayment {
    /// CR 707.10. A copy retains payment information but never
    /// keeps a card public once the original spell leaves.
    pub casting: ObjectId,
    pub card: ObjectId,
    pub last: Option<Characteristics>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct StackObject {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revealed_payment: Option<alloc::boxed::Box<RevealedPayment>>,
    pub id: ObjectId,
    pub controller: PlayerId,
    /// CR 800.4a. Earlier controllers, in order. A copy starts with
    /// an independent controller and no control changes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub previous_controllers: Vec<PlayerId>,
    pub kind: StackKind,
    /// For abilities: the source as it last existed on the battlefield, once it has left
    /// (CR 113.7a, 608.2h). `None` while the source is still there.
    pub source_lki: Option<Characteristics>,
    /// A trigger's subject ("it", "that creature") or a public
    /// permanent chosen for a spell or ability cost, including station.
    /// Keep its last known characteristics when
    /// it leaves the battlefield (CR 608.2h, 702.184a).
    #[serde(default)]
    pub subject: Option<ObjectId>,
    #[serde(default)]
    pub subject_lki: Option<Characteristics>,
    /// Chosen mode indices, ascending (non-modal bodies: `[0]`). Empty for permanent spells.
    pub modes: Vec<u8>,
    /// Announced X (CR 107.3a); 0 if none.
    pub x: u32,
    /// The chosen targets for each mode, in order.
    pub targets: Vec<Vec<Target>>,
    #[serde(default, skip_serializing_if = "TargetGaps::is_empty")]
    pub target_gaps: TargetGaps,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub divisions: Vec<DivisionChoice>,
    /// The total power, as they last existed, of the permanents sacrificed to pay for this
    /// ("the sacrificed creature's power", CR 608.2h).
    #[serde(default)]
    pub sacrificed_power: u32,
    /// D-164: what paid the sacrifice cost, immediately before it left
    /// the battlefield. Copied with the rest of the payment (CR 707.10).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sacrifices: Vec<Characteristics>,
    /// For triggered abilities: what else the triggering event carries.
    /// A spell may also use amount for a cast-time measurement.
    #[serde(default)]
    pub facts: crate::triggers::EventFacts,
    /// For an ability of a permanent: how many times the permanent had transformed when
    /// the ability was put on the stack (CR 701.27g).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_transforms: Option<u32>,
    /// For spells: the alternative cost paid to cast it (CR 118.9, 601.2b), an ability of
    /// its card. It decides where the card goes as it leaves the stack (flashback, CR
    /// 702.34a) and what its text is (overload, CR 702.96a).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt: Option<AbilityId>,
    /// CR 601.2b, 707.10. Chosen independently of the alternative cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optional: Option<card_model::OptionalCostKind>,
    /// CR 612.10, 701.20a, 707.10. Each added instruction
    /// with the object revealed for this casting, if any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spliced: Vec<(CardDefId, Option<ObjectId>)>,
    /// For abilities: what was chosen for the source as it entered, as it was when the
    /// ability was put on the stack — "the chosen type" in the ability's text (CR 607.2d),
    /// also once the source has left (CR 608.2h: a permanent's choice never changes while
    /// it is the same object).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chosen: Vec<card_model::Chosen>,
    /// Objects remembered by a delayed triggered ability (CR 603.7c)
    /// or identified in exile by an activation payment (CR 400.7j).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remembered: Vec<ObjectId>,
    /// D-596. The tokens that entered in one event (CR 603.6a).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub token_group: Vec<crate::triggers::TokenToCopy>,
    /// CR 106.6, 611.2. A mana rider or next-spell effect applied at cast time. Not
    /// copied (CR 707.10: a copy copies characteristics and decisions; no mana was spent
    /// on it). Serialized only when set.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub uncounterable: bool,
    /// D-728. Only the life announced for Phyrexian symbols.
    /// A copy put directly onto the stack was never cast.
    #[serde(default)]
    pub phyrexian_life: u32,
    /// CR 702.49b–c, 707.10. Also on copies of the activation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ninjutsu: Option<Ninjutsu>,
    /// CR 702.190b, 707.10. A resolving permanent spell or
    /// its copy enters attacking this designated defender.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sneak_defender: Option<crate::events::DamageTarget>,
    /// CR 602.2a, 701.20a, 702.94b. Only the original activation
    /// or miracle trigger keeps a card visible in hand. A copy
    /// retains the ability's identity.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub reveals_hand_source: bool,
    /// CR 707.10. Copies keep the original's payment objects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub convokers: Vec<(ObjectId, Option<alloc::boxed::Box<Characteristics>>)>,
    /// CR 608.2b,h. A departed target's characteristics can
    /// still determine whether the other targets are legal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub departed_targets: Vec<(ObjectId, Characteristics)>,
    /// CR 701.9c, 707.10. Only a defined discard can be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_discard: Option<alloc::boxed::Box<Characteristics>>,
    /// CR 702.56b. Each granted trigger is linked to its own price
    /// and source, including independent copies of a grantor.
    #[serde(default)]
    pub replicate_grants: Vec<(AbilityId, u32)>,
    /// CR 702.167c, 707.10. Material IDs survive on the copy.
    /// Only the craft source belongs to the ordinary return group.
    #[serde(default)]
    pub crafted_with: Vec<ObjectId>,
    /// CR 702.153b. Each accepted instance, keyed by its grantor.
    #[serde(default)]
    pub casualty_grants: Vec<AbilityId>,
    /// CR 702.175b. Only the grants actually paid for.
    #[serde(default)]
    pub offspring_grants: Vec<AbilityId>,
    /// CR 608.2h, 707.10. Last known mana value of the permanent
    /// returned to pay a cost read by this spell's entry replacement.
    #[serde(default)]
    pub returned_mana_value: Option<u32>,
}

crate::hash::serialize_with_extensions!(StackObject {
    fields: [
        revealed_payment => revealed_payment.is_some(),
        id, controller, previous_controllers => !previous_controllers.is_empty(),
        kind, source_lki, subject, subject_lki, modes, x, targets,
        target_gaps => !target_gaps.is_empty(), divisions => !divisions.is_empty(),
        sacrificed_power, sacrifices => !sacrifices.is_empty(),
        facts, source_transforms => source_transforms.is_some(),
        alt => alt.is_some(), optional => optional.is_some(),
        spliced => !spliced.is_empty(), chosen => !chosen.is_empty(),
        remembered => !remembered.is_empty(), token_group => !token_group.is_empty(),
        uncounterable => *uncounterable, phyrexian_life,
        ninjutsu => ninjutsu.is_some(), sneak_defender => sneak_defender.is_some(),
        reveals_hand_source => *reveals_hand_source,
        convokers => !convokers.is_empty(), departed_targets => !departed_targets.is_empty(),
        paid_discard => paid_discard.is_some(),
    ],
    added: [replicate_grants => !replicate_grants.is_empty(), crafted_with => !crafted_with.is_empty(), casualty_grants => !casualty_grants.is_empty(), offspring_grants => !offspring_grants.is_empty(), returned_mana_value => returned_mana_value.is_some()],
});

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ninjutsu {
    /// Only the actual activation keeps a card revealed in hand.
    pub activation: ObjectId,
    /// Before the cost is paid, no attack has been selected.
    /// A player or planeswalker, independent of the ability's targets.
    pub defender: Option<crate::events::DamageTarget>,
}

impl StackObject {
    /// CR 702.33d, 707.10. Includes spell copies.
    pub(crate) fn kicked(&self) -> bool {
        self.optional == Some(card_model::OptionalCostKind::Kicker) || self.multikicker() > 0
    }

    pub(crate) fn paired_kicker(&self) -> Option<card_model::KickerPayment> {
        match self.optional {
            Some(card_model::OptionalCostKind::KickerPair(paid)) => Some(paid),
            _ => None,
        }
    }

    pub(crate) fn multikicker(&self) -> u32 {
        match self.optional {
            Some(card_model::OptionalCostKind::KickerPair(card_model::KickerPayment::Both)) => 2,
            Some(card_model::OptionalCostKind::KickerPair(_)) => 1,
            Some(card_model::OptionalCostKind::Multikicker(n)) => n,
            _ => 0,
        }
    }

    pub(crate) fn revealed_cards(&self) -> impl Iterator<Item = ObjectId> + '_ {
        self.revealed_source()
            .into_iter()
            .chain(self.spliced.iter().filter_map(|&(_, object)| object))
            .chain(
                self.revealed_payment
                    .as_deref()
                    .filter(|c| c.casting == self.id)
                    .map(|c| c.card),
            )
    }

    pub(crate) fn revealed_source(&self) -> Option<ObjectId> {
        let StackKind::Ability { source, .. } = self.kind else {
            return None;
        };
        // Older saves record this for ninjutsu in the paid cost.
        (self.reveals_hand_source || self.ninjutsu.is_some_and(|n| n.activation == self.id))
            .then_some(source)
    }

    pub fn is_ability(&self) -> bool {
        matches!(self.kind, StackKind::Ability { .. })
    }

    /// The public amounts in the same order as all_targets. Zero
    /// marks a slot outside any divided instruction.
    pub fn divided_shares(&self) -> Vec<u32> {
        if self.divisions.is_empty() {
            return Vec::new();
        }
        let mut shares = alloc::vec![0; self.all_targets().count()];
        for d in &self.divisions {
            let i = self.targets[..d.mode].iter().map(Vec::len).sum::<usize>()
                + self.target_gaps.before(d.mode, usize::from(d.first));
            shares[i..i + d.shares.len()].copy_from_slice(&d.shares);
        }
        shares
    }

    pub fn all_targets(&self) -> impl Iterator<Item = &Target> {
        self.targets.iter().flatten()
    }
}
