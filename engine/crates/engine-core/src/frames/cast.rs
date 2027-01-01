//! Casting spells (CR 601.2) and activating non-mana abilities (CR 602.2), as one resumable
//! frame. Text: docs/rules-notes/601-casting-602-activating-605-mana.md.
//!
//! **No rewinds (D-019).** CR 601.2/602.2 say an uncompletable cast "returns to the moment
//! before". apnap never gets there: `can_begin` only offers a cast/activation if a complete
//! legal sequence exists, and every later step only offers choices that keep completion
//! possible (legal modes, payable X, targets that exist, mana abilities that keep the cost
//! payable). So any shape-valid response leads to a completed cast.

mod additional;
mod announce;
mod casualty;
mod evidence;
mod finish;
mod life_for_color;
mod modes;
mod nonmana;
mod offering;
mod offspring;
mod payment;
mod price;
mod replicate;
mod substitution;
mod target_life;
mod targets;
mod variable;

pub(super) use casualty::{casualty_candidates, sacrifice_costs};
pub(super) use evidence::{GraveyardGroup, mana_value_reserve};
use life_for_color::ColorReductions;

use super::mana::{ManaActivations, PayGoal, goal_feasible, pay_options};
use super::{ApplyFrame, Flow, Frame, Input};
use crate::actions::{GameAction, execute, move_object};
use crate::decision::{ChoiceKind, OptionDesc, Primitive, Response};
use crate::events::Event;
use crate::ids::{ObjectId, PlayerId};
use crate::layers::{abilities, chars, controller_of};
use crate::mana::{ManaMask, ManaPool, ManaRequirement, ManaType, PhyrexianChoice};
use crate::replacement::{MoveCause, Proposed};
use crate::stack::Target;
use crate::state::GameState;
use crate::targeting::candidates;
use crate::triggers::{self, PendingTrigger};
use crate::zones::{LibraryPosition, Zone};
use alloc::borrow::Cow;
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use card_model::{
    AbilityDef, AbilityId, Body, CardType, Cost, GraveyardExile, Keyword, ManaCost, Timing,
};
use core::ops::ControlFlow::{self, Break, Continue};
use serde::{Deserialize, Serialize};

/// Keep the existing boxed frame while the cast can advance locally.
/// A break returns control to the outer interpreter to ask a question,
/// process another frame, or finish the cast.
type StageResult = ControlFlow<Flow, Box<CastFrame>>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CastSource {
    /// Cast this card (from hand in M1).
    Card(ObjectId),
    /// Activate ability `ability` of this object.
    Ability {
        source: ObjectId,
        ability: AbilityId,
    },
    /// Put a triggered ability on the stack (CR 603.3): modes and targets as in 601.2b–c,
    /// no costs; with no legal choice it's removed instead (603.3c–d).
    Trigger(Box<PendingTrigger>),
    /// Pay a cost while a spell or ability resolves (CR 118.12): nothing goes on the
    /// stack. `source` is the object the resolving ability is on ("sacrifice another
    /// creature" is relative to it; `{T}` and "sacrifice this" are it).
    Payment {
        source: ObjectId,
        cost: Box<Cost>,
        /// A sacrifice paid during resolution belongs to this stack
        /// object. The payment itself has no announcement (CR 118.12).
        resolving: Option<ObjectId>,
    },
    /// Cast this card with face `face` up (CR 712.8b: the back face of a modal
    /// double-faced card). Only that face is evaluated (CR 712.8c). Once the card is on the
    /// stack the frame's source is `Card`: the spell has that face up.
    Face { card: ObjectId, face: u8 },
}

impl CastSource {
    fn casting(card: ObjectId, face: u8) -> Self {
        if face == 0 {
            CastSource::Card(card)
        } else {
            CastSource::Face { card, face }
        }
    }

    /// The original source instance, independent of who controls the ability
    /// and of any card it has become since the trigger event.
    fn mode_key(&self) -> Option<(ObjectId, AbilityId)> {
        match self {
            CastSource::Trigger(t) => Some((t.source, t.ability)),
            CastSource::Ability { source, ability } => Some((*source, *ability)),
            _ => None,
        }
    }

    /// The card being cast, if a spell is.
    fn spell(&self) -> Option<ObjectId> {
        match self {
            CastSource::Card(card) | CastSource::Face { card, .. } => Some(*card),
            _ => None,
        }
    }
}

/// The card a spell source casts and the face it has up, or will have up on the stack
/// (CR 712.8): a `Card` is cast with the face it shows (its front face in a hand).
fn spell_face(st: &GameState, source: &CastSource) -> (ObjectId, u8) {
    match source {
        CastSource::Face { card, face } => (*card, *face),
        CastSource::Card(card) => (*card, st.object(*card).face),
        other => unreachable!("not a spell: {other:?}"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CastStage {
    Announce,
    Modes,
    X,
    Targets,
    /// CR 601.2h: choose what to sacrifice / discard for the cost. This comes after the
    /// mana abilities (CR 601.2g): what was sacrificed for mana can't be chosen any more.
    ChooseSacrifice,
    ChooseDiscard,
    /// CR 601.2g: mana abilities, until the pool covers the mana in the cost.
    Pay,
    PayGeneric,
    /// CR 601.2h: the cards to exile from the hand, then the permanents to return to the
    /// hand, for the cost (after `ChooseDiscard`).
    ChooseExile,
    ChooseReturn,
    /// CR 601.2h: the permanents to tap for the cost ("tap an untapped creature you
    /// control", crew), after `ChooseReturn`: what was tapped for mana can't be chosen.
    ChooseTap,
    /// CR 601.2h (D-110): which floating mana of a type pays, where that is a real choice
    /// (after `Pay`/`PayGeneric`, before `ChooseSacrifice`).
    Spend,
    /// CR 601.2b: choose hybrid colors and Phyrexian payments after X, before targets.
    Hybrid,
    /// CR 601.2i (D-123): finish casting once the cost's Apply batch returns.
    Paid,
    /// CR 601.2h (D-130): additional exile choices, after the hand.
    ChooseGraveyardExile,
    ChoosePermanentExile,
    /// CR 601.2b: after choosing modes, before X and targets.
    ChooseAdditional,
    /// CR 601.2h, 702.66: finished making mana, choosing the actual cards.
    Delve,
    /// CR 601.2d. After all targets, before paying costs.
    Divide {
        mode: usize,
        group: usize,
    },
    /// D-952. Pick the order of a sacrifice and a source return.
    /// After the first move, remember which one is still pending.
    PaySourceAndSacrifice {
        return_next: Option<bool>,
    },
    /// CR 601.2h. Resume after paying all nonrandom costs.
    RandomDiscard(u32),
    /// CR 601.2h. Allocate a fixed payment among individual
    /// permanents and counter kinds after producing mana.
    ChooseCounters,
    /// CR 702.138a. After any additional graveyard payment.
    ChooseEscape,
    /// CR 601.2h, 702.81. Choose the first card before another hand cost.
    ChooseRetrace,
    /// CR 702.180b. Choose the tap at announcement.
    Harmonize,
    /// CR 601.2b, 702.47. Add text before choosing targets.
    Splice,
    /// D-519, D-533. A separate sacrifice before any other chosen sacrifice.
    ChooseAdditionalSacrifice,
    /// CR 701.61a. Select the payment after producing mana.
    Forage,
    RevealCost,
    /// CR 118.8. Additional life for a reduction of one color only.
    LifeForColor,
    /// D-1230. Choose units that can only cover specific symbols
    /// before allocating the remaining generic mana by type.
    SpendNonGeneric,
    /// D-1382. Choose a legal opponent at payment.
    ChooseLifeRecipient,
    /// CR 701.68. A single untargeted counter recipient.
    ChooseBlight,
    /// CR 601.2f, 118.7e. Lock the chosen hybrid reduction.
    OfferingPrice,
    /// D-1676. Allocate only among counter kinds on the chosen permanent.
    CountersFrom(ObjectId),
    /// D-1847. The announcement and mana production precede this cost.
    ChooseLinkedCreature,
    /// D-1535, D-2607. Reserve actual substitutes before paying generic costs.
    ChooseColorless,
    /// CR 702.56b. Next granted instance, in layer order.
    GrantedReplicate(usize),
    /// CR 702.153b. Independent of printed optional costs.
    GrantedCasualty(usize),
    /// CR 601.2h. Choose each creature after mana production.
    ChooseCasualty,
    /// CR 702.175b. Independent of printed and other granted prices.
    GrantedOffspring(usize),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastFrame {
    pub player: PlayerId,
    pub source: CastSource,
    /// The stack object once announced (CR 601.2a / 602.2a).
    pub object: Option<ObjectId>,
    pub stage: CastStage,
    pub modes: Vec<u8>,
    pub x: u32,
    pub targets: Vec<Vec<Target>>,
    /// CR 700.13. An initial target qualifies. The ability or spell
    /// must still finish its announcement before this can trigger.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub crime: bool,
    #[serde(default, skip_serializing_if = "crate::stack::TargetGaps::is_empty")]
    pub target_gaps: crate::stack::TargetGaps,
    /// CR 601.2f, 903.8. Generic cost increases, including commander tax.
    pub tax: u32,
    /// D-506. Keep the commander component separate for
    /// the public event when other increases apply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    commander_component: Option<u32>,
    /// CR 601.2f: generic mana taken off by cost reductions, locked in with the tax.
    #[serde(default)]
    pub discount: u32,
    /// CR 601.2f. Locked reductions for colored mana only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    colored_cut: Option<[u32; 5]>,
    /// D-1738. Fixed after announcing the total cost and before
    /// producing mana or choosing other methods of payment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    minimum_mana: Option<core::num::NonZeroU32>,
    /// CR 601.2b. Accepted offers per announced color, including zero.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    life_for_color: Vec<(card_model::Color, u32)>,
    /// CR 601.3b. A timing condition applies until targets are announced.
    #[serde(
        default,
        rename = "needs_commander",
        skip_serializing_if = "core::ops::Not::not"
    )]
    needs_flash_target: bool,
    /// CR 601.3b. Determine this while the card is in its original zone.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    must_pay_flash: bool,
    /// CR 702.48, 702.119. Both reserve the promised sacrifice.
    /// Only offering has its own timing and typed price decisions.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    must_offer: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    offering: Option<ObjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    offering_price: Option<ManaRequirement>,
    /// Cast from the command zone (CR 903.8: counts toward future tax).
    pub from_command: Option<crate::ids::CardInstanceId>,
    /// The permanents chosen to be sacrificed, and the cards chosen to be discarded, as
    /// part of the cost.
    #[serde(default)]
    pub pay_sacrifice: Vec<ObjectId>,
    /// CR 701.61a. True for Food, false for graveyard exile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forage_food: Option<bool>,
    #[serde(default)]
    pub pay_discard: Vec<ObjectId>,
    /// Which mana in the pool pays the generic part of the cost (per mana type).
    #[serde(default)]
    pub generic: [u32; 6],
    /// In color order, how many symbols use the permitted substitute.
    /// Retain the field name from D-1535 for replay compatibility.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colorless_paid: Vec<u32>,
    /// D-1230. Decided nongeneric-only groups in pool order, including
    /// groups kept for later. Release the units with the other payments.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nongeneric: Vec<(u32, u32)>,
    /// Per chosen mode: no more targets will be chosen for it ("up to two targets": the
    /// player stopped, or nothing else can be targeted).
    #[serde(default)]
    pub targets_closed: Vec<bool>,
    /// The alternative cost chosen as casting began (CR 601.2b, 118.9a): an ability of the
    /// card ([`super::altcost`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt: Option<AbilityId>,
    /// Locked in while the spell was still in the graveyard (CR 601.2b).
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub retrace: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub jump_start: bool,
    /// CR 118.9, 608.2g. An alternative discard paid during resolution.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub(super) discard_instead: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub sacrifice_land: bool,
    /// CR 702.180b. The selected creature stays untapped
    /// until the total cost is paid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harmonize: Option<ObjectId>,
    /// CR 107.3f. A payment of a specified type during resolution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_color: Option<card_model::Color>,
    /// All objects chosen for exile (hand, graveyard, battlefield), and the permanents to be
    /// returned to the hand, as part of the cost.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pay_exile: Vec<ObjectId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pay_return: Vec<ObjectId>,
    /// CR 701.68. This choice can also be a tapped creature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pay_blight: Option<ObjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pay_linked_creature: Option<ObjectId>,
    /// D-1558. Distinct from cards exiled for other costs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pay_behold: Option<ObjectId>,
    /// The permanents chosen to be tapped for the cost ("tap two untapped artifacts you
    /// control", crew).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pay_tap: Vec<ObjectId>,
    /// CR 702.51, 702.126: the creatures and artifacts tapped while paying the mana, each
    /// for one mana of a color or (`None`) one generic mana of the total cost.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub convoked: Vec<(ObjectId, Option<ManaType>)>,
    /// CR 701.67b. How many direct payments used waterbend
    /// rather than another ability of the same spell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waterbent: Option<core::num::NonZeroU32>,
    /// CR 601.2h. Number of announced black symbols covered
    /// with life after the total cost was locked in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub black_paid: Option<core::num::NonZeroU32>,
    /// CR 702.66. Number of cards in pay_exile paying for generic
    /// mana. Other exiles may follow as additional costs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delved: Option<u32>,
    /// "Without paying its mana cost" (CR 118.9, D-103): the mana part of the cost isn't
    /// paid (X is 0, CR 107.3b); additional costs still are (118.9d).
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub free: bool,
    /// D-1806, D-2027. Use the second printed price of this activation.
    /// Retain the original field name on the wire.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    #[serde(rename = "equip_alternative")]
    pub alternate_activation: bool,
    /// CR 609.4b. This permission belongs only to this cast.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub any_type: bool,
    /// D-103: the resolving spell or ability whose instructions cast this spell (CR 608.2g).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub while_resolving: Option<ObjectId>,
    /// D-867, D-882. Source and chosen zone permission. The
    /// permission can grant an ability or impose a replacement.
    #[serde(
        default,
        alias = "graveyard_permission",
        skip_serializing_if = "Option::is_none"
    )]
    pub(super) zone_permission: Option<(ObjectId, AbilityId)>,
    /// CR 601.2h (D-110): for each type where it was a real choice, which of the floating
    /// mana of that type pays (`ChoiceKind::SpendMana`); the other types are paid the
    /// default way (`default_spend`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spend: Vec<(ManaType, Vec<(PoolKind, u32)>)>,
    /// One announcement per distinct two-color pair, in `HYBRID_PAIRS` order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hybrid: Vec<crate::mana::HybridChoice>,
    /// CR 601.2b. The expanded mana cost, before costs are adjusted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monocolored: Option<ManaCost>,
    /// CR 601.2b: one announcement per Phyrexian color, in WUBRG order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phyrexian: Vec<PhyrexianChoice>,
    /// The additional payment announced for a spell (D-143, D-1026).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub additional: Option<Box<Cost>>,
    /// Privately selected in resolution order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub splicing: Vec<ObjectId>,
    /// CR 601.2f–g: keep the life price through mana abilities and saves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activation_life: Option<u32>,
    /// D-442, D-884, D-885. Present when targets can affect
    /// the price. At CR 601.2f store life here and mana in tax.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    target_life: Option<u32>,
    /// D-2114. Price breakdown if more than one targeting tax
    /// applied to this spell. Earlier saves retained only the sum.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    target_life_parts: Vec<u32>,
    /// CR 601.2h–i. Mark the source and units that granted haste
    /// during payment. Apply only after all other costs are paid.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mana_haste: Vec<(ObjectId, AbilityId, u32)>,
    /// CR 601.2h. Units used for this spell only.
    #[serde(default, skip_serializing_if = "crate::mana::PaidFrom::is_empty")]
    paid_from: crate::mana::PaidFrom,
    /// D-828. Battlefield sources only, one entry per permanent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    paid_sources: Vec<ObjectId>,
}

/// A kind of floating mana of one type (D-110): plain units, the restricted mana at
/// `restricted_mana[i]`, or the noted pool units at `rider_mana[i]` (CR 106.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PoolKind {
    Plain,
    Restricted(u32),
    Rider(u32),
    Origin(u32),
}

impl PoolKind {
    pub(super) fn option(self, st: &GameState, p: PlayerId, t: ManaType) -> OptionDesc {
        match self {
            PoolKind::Origin(i) => OptionDesc::PoolMana {
                origin: st.player(p).origin_mana[i as usize].origin,
                mana: t,
                ability: None,
                restricted: false,
                source: None,
                persistent: false,
            },
            PoolKind::Plain => OptionDesc::PoolMana {
                origin: Default::default(),
                mana: t,
                ability: None,
                restricted: false,
                source: None,
                persistent: false,
            },
            PoolKind::Restricted(i) => {
                let r = &st.player(p).restricted_mana[i as usize];
                OptionDesc::PoolMana {
                    origin: r.origin,
                    mana: t,
                    ability: Some(r.ability),
                    restricted: true,
                    source: r.source,
                    persistent: r.persistent,
                }
            }
            PoolKind::Rider(i) => {
                let r = &st.player(p).rider_mana[i as usize];
                OptionDesc::PoolMana {
                    origin: r.origin,
                    mana: t,
                    ability: Some(r.ability),
                    restricted: false,
                    source: r.source,
                    persistent: r.persistent,
                }
            }
        }
    }
}

/// The floating mana of one kind that may pay for something: how much, and whether what it
/// carries would do something if it were spent on it.
#[derive(Clone, Copy, Debug)]
pub(super) struct SpendGroup {
    pub(super) kind: PoolKind,
    pub(super) amount: u32,
    applies: bool,
    /// It is restricted mana whose ability also has riders (whether or not they apply here).
    rider_restricted: bool,
}

/// CR 106.6 (D-110): would what `r` carries do something if it were spent on `payee` now
/// — grant haste, prevent countering, or trigger a delayed ability?
fn riders_apply(st: &GameState, p: PlayerId, r: &crate::state::CarriedMana, payee: Payee) -> bool {
    if matches!(payee, Payee::Ability(_) | Payee::GainedAnyColor(_)) {
        return activation_trigger(st, r).is_some();
    }
    let Payee::Spell(spell) = payee else {
        return false;
    };
    let AbilityDef::Mana { riders, .. } = st.catalog.ability(r.ability) else {
        return false;
    };
    riders
        .uncounterable
        .as_ref()
        .is_some_and(|s| spell_matches(st, p, s, r.chosen.as_slice(), spell))
        || riders
            .haste
            .as_ref()
            .is_some_and(|h| spell_matches(st, p, &h.spells, r.chosen.as_slice(), spell))
        || riders
            .counters
            .as_ref()
            .is_some_and(|c| spell_matches(st, p, &c.spells, r.chosen.as_slice(), spell))
        || riders
            .when_spent
            .is_some_and(|i| when_spent_triggers(st, p, r, i, spell))
}

/// CR 106.6a. This unit also triggers for an activated ability.
pub(super) fn activation_trigger(
    st: &GameState,
    r: &crate::state::CarriedMana,
) -> Option<AbilityId> {
    let AbilityDef::Mana { riders, .. } = st.catalog.ability(r.ability) else {
        return None;
    };
    let id = AbilityId::granted(r.ability.card, riders.when_spent?);
    matches!(
        st.catalog.ability(id),
        AbilityDef::Triggered {
            when: card_model::Trigger::ManaSpentOnSpellOrAbility,
            ..
        }
    )
    .then_some(id)
}

/// Does the spell `spell` (as `p` casts it, on the stack) match `s`?
fn spell_matches(
    st: &GameState,
    p: PlayerId,
    s: &card_model::Selector,
    chosen: &[card_model::Chosen],
    spell: ObjectId,
) -> bool {
    let Some(o) = st.objects.get(&spell) else {
        return false;
    };
    let c = chars(st, spell);
    let facts = crate::layers::Facts {
        id: spell,
        controller: p,
        owner: o.owner,
        is_token: false,
        tapped: false,
        attacking: false,
        blocking: false,
        arrival: crate::layers::Arrival::of(st, o.arrived),
    };
    crate::layers::matches_parts(&crate::chosen::bind(s, chosen), &c, facts, spell, p)
}

/// CR 106.6, 603.7a (D-110): does the delayed ability `granted` of `r`'s mana ability
/// ("when that mana is spent to cast …") trigger if that mana is spent on `spell`?
fn when_spent_triggers(
    st: &GameState,
    p: PlayerId,
    r: &crate::state::CarriedMana,
    granted: u16,
    spell: ObjectId,
) -> bool {
    let id = AbilityId::granted(r.ability.card, granted);
    if matches!(
        st.catalog.ability(id),
        AbilityDef::Triggered {
            when: card_model::Trigger::ManaSpentOnSpellOrAbility,
            ..
        }
    ) {
        return true;
    }
    let AbilityDef::Triggered {
        when:
            card_model::Trigger::ManaSpent {
                spells,
                shares_type_with_commander,
            },
        ..
    } = st.catalog.ability(id)
    else {
        return false;
    };
    (spells.is_empty()
        || spells
            .iter()
            .any(|sel| spell_matches(st, p, sel, r.chosen.as_slice(), spell)))
        && (!*shares_type_with_commander || shares_type_with_commander_of(st, p, spell))
}

/// CR 903.3e: does `spell` share a creature type with one of `p`'s commanders, as each is
/// now wherever it is? None: nothing shares a type with it.
fn shares_type_with_commander_of(st: &GameState, p: PlayerId, spell: ObjectId) -> bool {
    let types = |id: ObjectId| -> (bool, Vec<alloc::string::String>) {
        let c = chars(st, id);
        (
            c.all_creature_types,
            c.subtypes
                .iter()
                .filter(|t| card_model::chosen::is_creature_type(t))
                .cloned()
                .collect(),
        )
    };
    let (any, mine) = types(spell);
    st.commanders
        .iter()
        .filter(|(owner, _)| *owner == p)
        .filter_map(|(_, instance)| {
            st.objects
                .values()
                .find(|o| o.represents(*instance))
                .map(|o| o.id)
        })
        .any(|cmd| {
            let (all, theirs) = types(cmd);
            match (any, all) {
                (true, true) => true,
                (true, false) => !theirs.is_empty(),
                (false, true) => !mine.is_empty(),
                (false, false) => mine.iter().any(|t| theirs.contains(t)),
            }
        })
}

/// The floating mana of type `t` that `p` may spend on `payee`, by kind: the restricted
/// mana that may pay for it (in the order it was added), the plain units, the noted units
/// (D-110).
pub(super) fn spend_groups(
    st: &GameState,
    p: PlayerId,
    payee: Option<SpendOn>,
    t: ManaType,
) -> Vec<SpendGroup> {
    grouped_mana(st, p, payee, t, false)
}

/// D-1230. The nested mana payment checks concrete symbols when it
/// considers which units to spend.
pub(super) fn activation_groups(
    st: &GameState,
    p: PlayerId,
    t: ManaType,
    nongeneric: bool,
) -> Vec<SpendGroup> {
    let mut groups = grouped_mana(st, p, Some(SpendOn::FIXED), t, nongeneric);
    for group in &mut groups {
        if let PoolKind::Rider(i) = group.kind
            && activation_trigger(st, &st.player(p).rider_mana[i as usize]).is_some()
        {
            group.applies = true;
        }
    }
    groups
}

fn grouped_mana(
    st: &GameState,
    p: PlayerId,
    payee: Option<SpendOn>,
    t: ManaType,
    include_nongeneric: bool,
) -> Vec<SpendGroup> {
    let pl = st.player(p);
    let mut out = Vec::new();
    if let Some(payee) = payee {
        for (i, r) in pl.restricted_mana.iter().enumerate() {
            if r.mana == t
                && ((include_nongeneric && restriction(st, r).cant_pay_generic)
                    || may_spend(st, p, restriction(st, r), r.chosen.as_slice(), payee))
            {
                out.push(SpendGroup {
                    kind: PoolKind::Restricted(i as u32),
                    amount: r.amount,
                    applies: !r.origin.is_empty() || riders_apply(st, p, r, payee.payee),
                    rider_restricted: r.persistent
                        || matches!(
                            st.catalog.ability(r.ability),
                            AbilityDef::Mana { riders, .. } if !riders.is_none()
                        ),
                });
            }
        }
    }
    let noted: u32 = pl
        .rider_mana
        .iter()
        .filter(|r| r.mana == t)
        .map(|r| r.amount)
        .chain(
            pl.origin_mana
                .iter()
                .filter(|r| r.mana == t)
                .map(|r| r.amount),
        )
        .sum();
    let plain = pl.mana_pool.amounts[t.index()].saturating_sub(noted);
    if plain > 0 {
        out.push(SpendGroup {
            kind: PoolKind::Plain,
            amount: plain,
            applies: false,
            rider_restricted: false,
        });
    }
    // CR 106.3. Which origins are spent and which remain
    // matters, including while activating a mana ability.
    for (i, r) in pl.origin_mana.iter().enumerate() {
        if r.mana == t {
            out.push(SpendGroup {
                kind: PoolKind::Origin(i as u32),
                amount: r.amount,
                applies: true,
                rider_restricted: false,
            });
        }
    }
    for (i, r) in pl.rider_mana.iter().enumerate() {
        if r.mana == t {
            out.push(SpendGroup {
                kind: PoolKind::Rider(i as u32),
                amount: r.amount,
                applies: !r.origin.is_empty()
                    || r.persistent
                    || payee.is_some_and(|payee| riders_apply(st, p, r, payee.payee)),
                rider_restricted: false,
            });
        }
    }
    out
}

/// CR 601.2h (D-110): which floating mana pays `need` of one type is the player's choice
/// unless one way of paying keeps mana at least as useful as any other would: some of it
/// carries a rider that would apply here, two kinds of carried mana could pay (neither is
/// always worth more than the other), or restricted mana with riders could (worth less than
/// plain mana in what it may pay for, more in what it does).
pub(super) fn spend_is_a_choice(groups: &[SpendGroup], need: u32) -> bool {
    let total: u32 = groups.iter().map(|g| g.amount).sum();
    groups.len() >= 2
        && need < total
        && (groups.iter().any(|g| g.applies || g.rider_restricted)
            || groups
                .iter()
                .filter(|g| !matches!(g.kind, PoolKind::Plain))
                .count()
                >= 2)
}

/// Which floating mana pays `need` of one type when that is no real choice — only plain
/// mana and at most one kind of carried mana, a restriction without riders or riders
/// without a restriction that don't apply here: restricted mana first (it can do no more
/// than plain mana), then plain mana, then the units whose riders don't apply (they can do
/// no less). What is kept is then at least as useful as with any other choice (D-110).
fn default_spend(groups: &[SpendGroup], need: u32) -> Vec<(PoolKind, u32)> {
    let rank = |g: &SpendGroup| match (g.applies, g.kind) {
        (false, PoolKind::Restricted(_)) => 0,
        (false, PoolKind::Plain | PoolKind::Origin(_)) => 1,
        (false, PoolKind::Rider(_)) => 2,
        (true, _) => 3,
    };
    let mut order: Vec<&SpendGroup> = groups.iter().collect();
    order.sort_by_key(|g| rank(g));
    let mut left = need;
    let mut out = Vec::new();
    for g in order {
        let n = left.min(g.amount);
        if n > 0 {
            out.push((g.kind, n));
            left -= n;
        }
    }
    out
}

/// CR 106.6, 106.6a (D-110): what the mana just spent on `payee` carries happens, once for
/// each unit. Characteristic changes have to wait for CR 601.2i.
fn spend_riders(
    st: &mut GameState,
    p: PlayerId,
    payee: Payee,
    object: Option<ObjectId>,
    carried: &[(crate::state::CarriedMana, u32)],
    haste: &mut Vec<(ObjectId, AbilityId, u32)>,
) {
    if matches!(payee, Payee::Ability(_) | Payee::GainedAnyColor(_)) {
        for (r, n) in carried {
            if let Some(id) = activation_trigger(st, r) {
                for _ in 0..*n {
                    triggers::queue_mana_spent(st, p, r, id, object);
                }
            }
        }
        return;
    }
    let Payee::Spell(spell) = payee else {
        return;
    };
    for (r, n) in carried {
        let AbilityDef::Mana { riders, .. } = st.catalog.ability(r.ability).clone() else {
            continue;
        };
        if riders
            .uncounterable
            .as_ref()
            .is_some_and(|s| spell_matches(st, p, s, r.chosen.as_slice(), spell))
        {
            execute(st, GameAction::SetUncounterable { object: spell });
        }
        if let Some(h) = riders.haste
            && spell_matches(st, p, &h.spells, r.chosen.as_slice(), spell)
        {
            haste.push((r.source.expect("source of haste mana"), r.ability, *n));
        }
        // CR 106.6, 614.12. Each unit creates a separate effect
        // on this spell. The producer need not remain in play.
        if let Some(c) = riders.counters
            && spell_matches(st, p, &c.spells, r.chosen.as_slice(), spell)
        {
            let ability = AbilityId::granted(r.ability.card, c.replacement);
            for _ in 0..*n {
                execute(
                    st,
                    GameAction::AddLasting {
                        fixed_count: None,
                        affected_player: None,
                        spell_name: None,
                        source: r.source.expect("source of counter mana"),
                        controller: p,
                        abilities: vec![ability],
                        about: Some(spell),
                        until_end_of_turn: false,
                        while_source: false,
                        objects: Vec::new(),
                        until_your_next_turn: false,
                        until_your_turn_begins: false,
                        until_your_next_end_step: false,
                        until_end_of_combat: false,
                        while_controlled: false,
                        while_counter: None,
                    },
                );
            }
        }
        if let Some(i) = riders.when_spent
            && when_spent_triggers(st, p, r, i, spell)
        {
            let ability = AbilityId::granted(r.ability.card, i);
            for _ in 0..*n {
                triggers::queue_mana_spent(st, p, r, ability, Some(spell));
            }
        }
    }
}

/// The object mana is spent on, as `Event::CarriedManaSpent` names it.
fn payee_object(payee: Option<Payee>) -> Option<ObjectId> {
    match payee {
        Some(
            Payee::Spell(id)
            | Payee::Ability(id)
            | Payee::GainedAnyColor(id)
            | Payee::SpellFace(id, _),
        ) => Some(id),
        Some(Payee::Cost) | None => None,
    }
}

/// CR 903.8, 119.4. Return the mana and life components before
/// generic reductions. The count increments only when the spell
/// becomes cast, so this also reads the locked count during payment.
fn commander_price(st: &GameState, p: PlayerId, card: ObjectId, face: u8) -> (u32, u32) {
    if spell_origin(st, card) != Some(Zone::Command) {
        return (0, 0);
    }
    let o = st.object(card);
    let tax = st
        .player(p)
        .commander_casts
        .get(&o.card_instance)
        .copied()
        .unwrap_or(0)
        .saturating_mul(2);
    if tax > 0
        && o.face_down.is_none()
        && st
            .catalog
            .get(st.catalog.face(o.visible_card(), face))
            .abilities
            .contains(&AbilityDef::CommanderLifeTax)
    {
        (0, tax)
    } else {
        (tax, 0)
    }
}

/// CR 601.2a. Read the same origin during proposal and payment.
fn spell_origin(st: &GameState, card: ObjectId) -> Option<Zone> {
    let object = st.object(card);
    if object.zone == Zone::Stack {
        object.arrived.from
    } else {
        Some(object.zone)
    }
}

/// CR 400.1, 601.2a. Shared by cost reductions and restricted
/// mana, both before proposal and while the spell is on the stack.
fn matches_origin(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    origin: card_model::CastOrigin,
) -> bool {
    spell_origin(st, card)
        .is_some_and(|from| from.matches_origin(st.object(card).owner == p, origin))
}

/// CR 118.9d, 601.2a,f. Use the face actually being
/// cast, even while checking the permission to cast for free.
fn spell_taxes(st: &GameState, p: PlayerId, card: ObjectId, face: u8) -> u32 {
    spell_tax_plan(st, p, card, face, None)
}

fn spell_tax_plan(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    mut variable: Option<&mut XAdjustments>,
) -> u32 {
    use card_model::{TaxCaster as C, TaxSpells as S};
    let mut extra = 0u32;
    // CR 611.2a,c. A tax created on resolution uses that effect's
    // controller even when the source changes hands or leaves.
    let view = crate::layers::view(st);
    let battlefield = st.zones.battlefield.iter().flat_map(|id| {
        let c = &view[id];
        c.abilities
            .iter()
            .map(move |a| (c.controller, Some((*id, *a)), st.catalog.ability(*a)))
    });
    let lasting = crate::effects::lasting_abilities(st).map(|(e, _, a)| (e.controller, None, a));
    for (controller, source, a) in battlefield.chain(lasting) {
        if let AbilityDef::PriorSpellTax = a {
            // CR 601.2f,i. This cast is only noted after payment.
            extra = extra.saturating_add(st.player(p).cast_this_turn.len() as u32);
            continue;
        }
        let AbilityDef::SpellTax {
            caster,
            spells,
            amount,
        } = a
        else {
            continue;
        };
        let applies = match caster {
            C::Anyone => true,
            C::You => p == controller,
            C::Opponent => p != controller,
            C::OutsideOwnTurn => st.turn.active != p,
            C::OpponentOnYourTurn => p != controller && st.turn.active == controller,
        };
        if !applies {
            continue;
        }
        let spell = crate::layers::chars_as(st, card, face);
        let matches = match spells {
            S::Any => true,
            S::Noncreature => !spell.is(CardType::Creature),
            S::WithoutType(kind) => !spell.is(*kind),
            S::NoncreatureAtLeast(minimum) => {
                if spell.is(CardType::Creature) {
                    continue;
                }
                let base = spell.mana_value_with_x(0);
                let per_x = spell.mana_value_with_x(1).saturating_sub(base);
                if *minimum > base
                    && per_x > 0
                    && let Some(changes) = variable.as_deref_mut()
                {
                    changes.0.push(XChange::Increase {
                        from: (*minimum - base).div_ceil(per_x),
                        by: *amount,
                    });
                }
                base >= *minimum
            }
            // CR 601.2a,f. Quote the same price before and after the move.
            S::GraveyardOrExile => {
                matches!(spell_origin(st, card), Some(Zone::Exile | Zone::Graveyard))
            }
            S::ChosenName => source
                .and_then(|(id, ability)| crate::players::linked_card_name(st, id, ability))
                .is_some_and(|name| {
                    let def = st
                        .catalog
                        .get(st.catalog.face(st.object(card).visible_card(), face));
                    crate::players::spell_has_name(def, &spell, name)
                }),
            S::Types(ts) => ts.iter().any(|&t| spell.is(t)),
        };
        if matches {
            extra = extra.saturating_add(*amount);
        }
    }
    extra
}

fn all_taxes(st: &GameState, p: PlayerId, card: ObjectId, face: u8) -> u32 {
    commander_price(st, p, card, face)
        .0
        .saturating_add(spell_taxes(st, p, card, face))
}

/// Both prices reserve one unrestricted discard. Only jump-start
/// grants an exile replacement when the spell leaves the stack.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PermissionDiscard {
    JumpStart,
    InsteadOfMana,
}

/// What is being cast or activated, resolved from the catalog.
#[derive(Clone)]
struct Proposal {
    equip: bool,
    body: Option<Body>,
    cost: Option<ManaCost>,
    /// `{T}` in the cost: this permanent.
    tap: Option<ObjectId>,
    /// "Sacrifice this permanent" in the cost.
    sacrifice: Option<ObjectId>,
    /// The parts of the cost that aren't mana or this permanent: chosen sacrifices and
    /// discards, life. For a spell, its additional cost.
    extra: Cost,
    /// CR 702.138a. A grant can coexist with another exile cost
    /// and with delve. Reserve these unrestricted cards separately.
    escape: u32,
    retrace: bool,
    permission_discard: Option<PermissionDiscard>,
    sacrifice_land: bool,
    /// CR 702.153b. Additional sacrifices for the announced grants.
    casualties: usize,
    chosen_mana: Option<ManaType>,
    any_type: bool,
    /// CR 118.3c. Feasibility only, never recorded on the cast frame.
    activations: ManaActivations,
    /// CR 606.5. Keep this separate from the announced X.
    loyalty_increase: u32,
    /// D-539. Candidate X while pricing target-dependent costs.
    priced_x: Option<u32>,
    /// CR 601.3. Independent of what the player will actually pay.
    permission_limit: Option<u32>,
    /// Minimum announced X for this casting permission alone.
    permission_min_x: u32,
    /// D-902. Only for spells with X in the mana cost.
    reductions: XAdjustments,
}

/// CR 118.8: choices on the face being cast, independent of its
/// printed mana cost or the alternative cost being paid.
#[derive(Clone, Copy)]
enum SpellAdditions<'a> {
    KickerPair(&'a [ManaCost; 2]),
    Printed(&'a [Cost], Option<card_model::OptionalCostKind>),
    SacrificeHalf(CardType),
}

impl<'a> SpellAdditions<'a> {
    /// CR 601.2f–h. Preview and announcement count all matching
    /// permanents, even those that cannot pay. Once the addition
    /// enters CastFrame::additional the ordinary planner uses its
    /// fixed quantity throughout mana production and payment.
    fn priced(
        self,
        st: &GameState,
        p: PlayerId,
    ) -> (Cow<'a, [Cost]>, Option<card_model::OptionalCostKind>) {
        match self {
            Self::Printed(choices, kind) => (Cow::Borrowed(choices), kind),
            // CR 702.33b. Quote each subset in printed order.
            // Apply reductions to the whole announced price once.
            Self::KickerPair([first, second]) => {
                let mut both = first.clone();
                both.symbols.extend_from_slice(&second.symbols);
                let choices = [first.clone(), second.clone(), both].map(|mana| Cost {
                    mana: Some(mana),
                    ..Cost::default()
                });
                (
                    Cow::Owned(Vec::from(choices)),
                    Some(card_model::OptionalCostKind::Kicker),
                )
            }
            Self::SacrificeHalf(kind) => {
                let count = controlled_type_count(st, p, kind).div_ceil(2);
                if count == 0 {
                    return (Cow::Borrowed(&[]), None);
                }
                let price = Cost {
                    sacrifice: Some(card_model::CostChoice {
                        count,
                        what: vec![card_model::Selector {
                            types: vec![kind],
                            ..Default::default()
                        }],
                    }),
                    ..Cost::default()
                };
                (Cow::Owned(vec![price]), None)
            }
        }
    }
}

fn additions<'a>(st: &'a GameState, source: &CastSource) -> SpellAdditions<'a> {
    use SpellAdditions::Printed;
    if source.spell().is_none() {
        return Printed(&[], None);
    }
    let (card, face) = spell_face(st, source);
    let def = st
        .catalog
        .get(st.catalog.face(st.object(card).visible_card(), face));
    def.abilities
        .iter()
        .find_map(|a| match a {
            // D-1467. Include a mandatory waterbend payment in
            // the total after replacing the printed price, even
            // for a spell cast without paying its mana cost.
            AbilityDef::AdditionalCost(cost) if cost.waterbend => {
                Some(Printed(core::slice::from_ref(cost), None))
            }
            AbilityDef::AdditionalCostChoice(options) => Some(Printed(options, None)),
            AbilityDef::OptionalCost { kind, cost } => {
                Some(Printed(core::slice::from_ref(cost), Some(*kind)))
            }
            AbilityDef::KickerPair(costs) => Some(SpellAdditions::KickerPair(costs)),
            AbilityDef::SacrificeHalfOnCast(kind) => Some(SpellAdditions::SacrificeHalf(*kind)),
            _ => None,
        })
        .unwrap_or(Printed(&[], None))
}

impl Proposal {
    /// CR 606.5–6, 118.3. Price one net change before testing
    /// available counters and whether the change is permitted.
    fn net_counter_cost(&mut self, kind: card_model::CounterKind, remove: u32) {
        self.extra.remove_counters = Some((kind, remove.saturating_sub(self.loyalty_increase)));
        if self.loyalty_increase > 0 {
            self.extra.add_counters = self
                .loyalty_increase
                .checked_sub(remove)
                .filter(|&n| n > 0)
                .map(|n| (kind, n));
        }
    }

    fn price_x_counters(&mut self, x: u32) {
        if let Some(kind) = self.extra.remove_x_counters {
            self.net_counter_cost(kind, x);
        }
    }

    /// CR 717.2. Look at the activation, not just the type of its source.
    fn gains_class_level(&self) -> bool {
        matches!(
            &self.body,
            Some(Body::Effect(card_model::Mode {
                effect: card_model::Effect::SetClassLevel(_),
                ..
            }))
        )
    }

    fn spend_on(&self, payee: Option<Payee>) -> Option<SpendOn> {
        payee.map(|payee| SpendOn {
            payee,
            contains_x: self.cost.as_ref().is_some_and(ManaCost::has_x),
            priced_x: self.priced_x,
            outer: true,
            class_level_up: self.gains_class_level(),
            equip: self.equip,
        })
    }

    /// D-864, CR 601.2c,e, 903.3. Narrow only this casting proposal.
    /// Later target changes and resolution still use the printed enchant ability.
    fn require_flash_target(&mut self) {
        let Some(Body::Effect(mode)) = &mut self.body else {
            unreachable!("validated single-target flash spell")
        };
        // D-864, D-1654. Validation distinguishes the Aura's creature
        // target from the sorcery's unrestricted permanent target.
        let must = match mode.targets.as_slice() {
            [card_model::TargetFilter::Creature] => card_model::Selector {
                types: vec![CardType::Creature],
                commander: Some(true),
                ..Default::default()
            },
            [card_model::TargetFilter::Permanent(_)] => card_model::Selector {
                controller: card_model::Who::You,
                ..Default::default()
            },
            _ => unreachable!("validated single-target flash spell"),
        };
        mode.targets[0] = card_model::TargetFilter::Permanent(vec![must]);
    }

    /// CR 602.2b. Select either printed price before applying external
    /// cost increases and reductions. Preview and activation use this
    /// same substitution, including while choosing the target.
    fn alternate_activation(&mut self, st: &GameState, source: &CastSource) -> bool {
        let CastSource::Ability { ability, .. } = source else {
            return false;
        };
        let Some(cost) = st.catalog.ability(*ability).activation_alternative() else {
            return false;
        };
        self.cost = cost.mana.clone();
        self.extra = cost.clone();
        true
    }

    /// CR 702.6. Replace the entire equip price, including nonmana costs.
    fn zero_equip(&mut self) {
        self.cost = None;
        self.tap = None;
        self.sacrifice = None;
        self.extra = Cost::default();
    }
    /// CR 118.7, 601.2f–h. The printed cost is generic.
    /// Restrict only the actual mana used to pay the result.
    fn restrict_payment(&self, req: &mut ManaRequirement, tax: u32) -> bool {
        if let Some(hue) = self.extra.spend_x_color {
            // D-2118. The only printed mana is X. Generic reductions
            // can reduce X first, leaving unrelated increases generic.
            let x = req.generic.saturating_sub(tax);
            req.generic -= x;
            req.specific[ManaType::from_color(hue).index()] = x;
        }
        if self.extra.spend_chosen && req.generic > 0 {
            let Some(t) = self.chosen_mana else {
                return false;
            };
            req.specific[t.index()] = core::mem::take(&mut req.generic);
        }
        true
    }

    /// CR 601.2g–h. Both an untap payment and returning a
    /// tapped creature require it to survive mana production.
    fn reserve_tapped(&self) -> Option<card_model::UntapCost> {
        self.extra.untap.or_else(|| {
            self.returns_tapped()
                .then_some(card_model::UntapCost::Creatures(1))
        })
    }

    fn returns_tapped(&self) -> bool {
        self.extra
            .return_to_hand
            .as_ref()
            .is_some_and(|choice| *choice == Cost::return_tapped_creature())
    }

    /// CR 118.8. Permission to cast may impose one extra sacrifice.
    fn additional_sacrifice(&self) -> Option<Box<card_model::CostChoice>> {
        if self.extra.paired_sacrifice.is_some() {
            return self.extra.paired_sacrifice.clone();
        }
        self.sacrifice_land.then(|| {
            Box::new(card_model::CostChoice {
                count: 1,
                what: vec![card_model::Selector {
                    types: vec![card_model::CardType::Land],
                    ..Default::default()
                }],
            })
        })
    }

    fn escape_reserve(&self) -> u32 {
        // Reserve a disjoint set of cards in addition to the filtered
        // payment. An X payment is bounded by the announcement (107.3a).
        match &self.extra.exile_from_graveyard {
            Some(GraveyardExile::Cards(ch)) if self.escape != 0 => {
                self.escape.saturating_add(ch.count)
            }
            _ => self.escape,
        }
    }

    fn color_stage(&self) -> CastStage {
        if self
            .cost
            .as_ref()
            .is_some_and(|m| m.has_hybrid() || m.has_phyrexian())
        {
            CastStage::Hybrid
        } else {
            CastStage::LifeForColor
        }
    }

    /// Forage must be free to use either the graveyard or sacrifice
    /// payment slot after mana abilities have resolved (CR 601.2h).
    fn combines_with_forage(cost: &Cost) -> bool {
        !cost.forage
            && cost.sacrifice.is_none()
            && cost.paired_sacrifice.is_none()
            && cost.exile_from_graveyard.is_none()
            && cost.exile_permanents.is_none()
            && cost.return_to_hand.is_none()
    }

    /// CR 118.8, 118.9d. Only this permission adds the nonmana
    /// payment, including when the spell uses an alternative cost.
    fn zone_payment(&mut self, scope: card_model::ZoneSpell) -> Option<()> {
        let cost = match scope {
            card_model::ZoneSpell::GraveyardCreatureForExile { others } => {
                // CR 118.8, 601.2a. Reuse escape's disjoint payment
                // reserve. The spell keeps its own alternative cost.
                if self.extra.forage || self.extra.craft_materials().is_some() {
                    return None;
                }
                self.escape = self.escape.checked_add(others)?;
                return Some(());
            }
            card_model::ZoneSpell::GraveyardCreatureForage { .. } => {
                if self.escape > 0 || !Self::combines_with_forage(&self.extra) {
                    return None;
                }
                Cost {
                    forage: true,
                    ..Default::default()
                }
            }
            // D-2368. Reserve the permission's sacrifice independently
            // of an ordinary sacrifice or return on the spell.
            card_model::ZoneSpell::TopForNonland => Cost {
                paired_sacrifice: Some(Box::new(Cost::sacrifice_nonland())),
                ..Default::default()
            },
            card_model::ZoneSpell::TopForCreatureCounter => Cost {
                remove_any: Some(Box::new(card_model::CounterCost::among_creatures(1))),
                ..Default::default()
            },
            card_model::ZoneSpell::LinkedCreatureCounters { count } => Cost {
                remove_any: Some(Box::new(card_model::CounterCost::among_creatures(count))),
                ..Default::default()
            },
            _ => return Some(()),
        };
        self.extra = self.extra.with(&cost)?;
        Some(())
    }

    /// CR 601.2f: add mana before reducing the total. Cost::with combines
    /// the other payments, which card-db validates for every alternative.
    fn with_addition(mut self, cost: &Cost) -> Self {
        self.extra = self.extra.with(cost).expect("validated additional payment");
        if let Some(mana) = &cost.mana {
            self.cost
                .get_or_insert_with(ManaCost::default)
                .symbols
                .extend_from_slice(&mana.symbols);
        }
        self
    }

    /// CR 601.2b–c. One mandatory object with mana value
    /// exactly X. Check candidates before binding X.
    fn target_values(&self, st: &GameState, p: PlayerId, source: &CastSource) -> Option<Vec<u32>> {
        let Body::Effect(mode) = self.body.as_ref()? else {
            return None;
        };
        let [filter] = mode.targets.as_slice() else {
            return None;
        };
        let offset = filter.mana_value_x_offset();
        if offset.is_none()
            && !matches!(
                filter,
                card_model::TargetFilter::LinkedExiledAtX
                    | card_model::TargetFilter::LinkedCreatureAtX
            )
        {
            return None;
        }
        // CR 107.3b. A free spell doesn't inherit the targeted card's X.
        let zero = source.spell().is_some() && !self.cost.as_ref().is_some_and(ManaCost::has_x);
        let mut values: Vec<_> = candidates(st, filter, p, None, ability_source(st, source))
            .into_iter()
            .filter_map(|t| match t {
                Target::Object(id) => chars(st, id).mana_value().checked_sub(offset.unwrap_or(0)),
                Target::Player(_) => None,
            })
            .filter(|&n| !zero || n == 0)
            .collect();
        values.sort_unstable();
        values.dedup();
        Some(values)
    }

    /// CR 202.3, 601.3a. Combine a permission's mana value
    /// ceiling with independent restrictions, counting every X.
    fn x_ceiling(st: &GameState, p: PlayerId, source: &CastSource, grant: Option<u32>) -> u32 {
        if source.spell().is_none() {
            return u32::MAX;
        }
        let (id, face) = spell_face(st, source);
        let spell = crate::layers::chars_as(st, id, face);
        let base = spell.mana_value_with_x(0);
        let per_x = spell.mana_value_with_x(1).saturating_sub(base);
        if per_x == 0 {
            return u32::MAX;
        }
        let mut limit = grant;
        if let Some(max) = crate::players::noncreature_mana_limit(st, p)
            && !crate::players::proposed_creature(st, p, id, face)
        {
            limit = Some(limit.map_or(max, |n| n.min(max)));
        }
        limit.map_or(u32::MAX, |max| max.saturating_sub(base) / per_x)
    }

    /// CR 202.3, 601.3a. Include every X on the proposed face.
    /// A spell with a fixed mana value below the minimum cannot qualify.
    fn minimum_x(st: &GameState, source: &CastSource, minimum: u32) -> Option<u32> {
        let (id, face) = spell_face(st, source);
        crate::layers::chars_as(st, id, face).minimum_x_for_value(minimum)
    }

    fn x_requirements(
        &self,
        st: &GameState,
        p: PlayerId,
        source: &CastSource,
    ) -> crate::players::XRequirements {
        if source.spell().is_none() {
            let mut limits = crate::players::XRequirements::default();
            // If placing counters is illegal, the first permitted
            // X is the one yielding a net zero cost.
            if self.loyalty_increase > 0
                && let Some(kind) = self.extra.remove_x_counters
                && !crate::layers::can_put_counters(st, cost_source(source), kind)
            {
                limits.minimum = self.loyalty_increase;
            }
            return limits;
        }
        let (card, face) = spell_face(st, source);
        let mut limits = crate::players::x_requirements(st, p, card, face);
        limits.minimum = limits.minimum.max(self.permission_min_x);
        limits
    }

    fn payable(
        &self,
        st: &GameState,
        p: PlayerId,
        source: &CastSource,
        tax: u32,
        discount: u32,
    ) -> bool {
        if let Some(cost) = self.cost.as_ref().filter(|m| needs_hybrid_expansion(m)) {
            return expanded_hybrid_costs(cost).into_iter().any(|expanded| {
                let mut offer = self.clone();
                offer.cost = Some(expanded);
                offer.payable(st, p, source, tax, discount)
            });
        }
        let limits = self.x_requirements(st, p, source);
        // CR 107.3a. A positive minimum also applies when previewing
        // whether a variable kicker can be offered.
        let minimum = limits.next(u32::from(self.extra.positive_x));
        if self.priced_x.is_none()
            && (!self.reductions.0.is_empty() || self.permission_min_x > 0)
            && self.cost.as_ref().is_some_and(ManaCost::has_x)
        {
            let choices = self.target_values(st, p, source).unwrap_or_else(|| {
                core::iter::once(minimum)
                    .chain(self.reductions.starts().map(|x| limits.next(x)))
                    .collect()
            });
            return choices.into_iter().any(|x| {
                if !limits.permits(x) {
                    return false;
                }
                if let Some(card) = source.spell()
                    && x > st.players_in_game() as u32
                    && abilities(st, card)
                        .iter()
                        .any(|(_, a)| matches!(a, AbilityDef::XMaxPlayers))
                {
                    return false;
                }
                if let Some(Body::Effect(mode)) = &self.body
                    && mode.variable_targets() == Some(card_model::VariableTargets::ExactlyX)
                    && candidates(st, &mode.targets[0], p, source.spell(), None).len() < x as usize
                {
                    return false;
                }
                let mut offer = self.clone();
                offer.priced_x = Some(x);
                offer.extra.set_choice_count(x);
                if offer.extra.life_x {
                    offer.extra.life = offer.extra.life.saturating_add(x);
                }
                offer.payable(st, p, source, tax, discount)
            });
        }
        let cut = ActivationDiscount::best(
            st,
            p,
            source,
            self.reductions.at(discount, self.priced_x.unwrap_or(0)),
        );
        let min_x = match self
            .priced_x
            .map(|x| vec![x])
            .or_else(|| self.target_values(st, p, source))
        {
            None => minimum,
            Some(v) => match v.into_iter().find(|&x| x >= minimum && limits.permits(x)) {
                Some(x) => x,
                None => return false,
            },
        };
        if min_x < minimum || !limits.permits(min_x) {
            return false;
        }
        // CR 118.3, 606.6. Before announcing X a mandatory
        // mana-value target may already require a nonzero number
        // of counters. Reserve that cost just as on announcement.
        if min_x > 0
            && let Some(kind) = self.extra.remove_x_counters
            && self.extra.remove_counters.is_none()
        {
            let mut priced = self.clone();
            priced.priced_x = Some(min_x);
            priced.net_counter_cost(kind, min_x);
            return priced.payable(st, p, source, tax, discount);
        }
        if min_x > 0 && self.extra.pays_energy_x() && self.priced_x.is_none() {
            // CR 118.3. Even the cheapest eligible target needs this
            // much energy reserved during production of any fixed mana.
            let mut priced = self.clone();
            priced.priced_x = Some(min_x);
            priced.extra.set_choice_count(min_x);
            return priced.payable(st, p, source, tax, discount);
        }
        if min_x > 0 && min_x > Self::x_ceiling(st, p, source, self.permission_limit) {
            return false;
        }
        // CR 107.3b. A free cast fixes a mana-cost X at zero.
        // A variable loyalty payment announces X independently of mana.
        if source.spell().is_some()
            && !limits.permits(0)
            && !self.cost.as_ref().is_some_and(ManaCost::has_x)
        {
            return false;
        }
        let tax = self.reductions.tax_at(tax, min_x);
        if self.extra.spend_chosen || self.extra.spend_x_color.is_some() {
            let raw = total(&self.cost, min_x, tax, 0);
            let mut req = total(&self.cost, min_x, tax, cut.locked(raw, &[]));
            return self.restrict_payment(&mut req, tax)
                && extra_payable(st, p, source, self)
                && feasible(st, p, source, self, min_x, &req, false);
        }
        extra_payable(st, p, source, self)
            && feasible(
                st,
                p,
                source,
                self,
                min_x,
                &total(&self.cost, min_x, tax, cut.amount),
                cut.minimum_one && (tax > 0 || requirement(&self.cost, min_x).generic > 0),
            )
    }

    /// CR 700.2d, 702.120a, 702.172a, 702.183a. Announce a complete
    /// choice for repeatable modes or modes with a price. Check targets
    /// and affordability for the whole combination. At most five modes.
    fn mode_groups(
        &self,
        st: &GameState,
        p: PlayerId,
        source: &CastSource,
        mut can_pay: impl FnMut(&[u8], &Cost) -> bool,
    ) -> Option<Vec<OptionDesc>> {
        let body = self.body.as_ref()?;
        let Body::Modal {
            mode_costs,
            escalate,
            escalate_action,
            min,
            max,
            ..
        } = body
        else {
            return None;
        };
        if !body.grouped_modes() {
            return None;
        }
        let legal = legal_modes(
            st,
            body,
            p,
            source.spell(),
            None,
            None,
            self.permission_min_x,
        );
        let mut choices = Vec::new();
        if let Body::Modal {
            repeat: true,
            pawprints,
            ..
        } = body
        {
            // Keep the current index available. Each nondecreasing
            // sequence occurs exactly once regardless of selection order.
            fn groups(
                legal: &[u8],
                weights: &[u8],
                left: u8,
                modes: &mut Vec<u8>,
                emit: &mut impl FnMut(&[u8]),
            ) {
                // CR 700.2i. Leaving pawprints unspent is legal,
                // including the empty group when no mode can target.
                if left == 0 || !weights.is_empty() {
                    emit(modes);
                }
                if left == 0 {
                    return;
                }
                for (i, &mode) in legal.iter().enumerate() {
                    let weight = weights.get(usize::from(mode)).copied().unwrap_or(1);
                    if weight == 0 || weight > left {
                        continue;
                    }
                    modes.push(mode);
                    groups(&legal[i..], weights, left - weight, modes, emit);
                    modes.pop();
                }
            }
            groups(&legal, pawprints, *max, &mut Vec::new(), &mut |modes| {
                if can_pay(modes, &Cost::default()) {
                    choices.push(OptionDesc::ModeGroup {
                        modes: modes.to_vec(),
                    });
                }
            });
            return Some(choices);
        }
        for mask in 1..(1_usize << legal.len()) {
            let count = mask.count_ones() as u8;
            if count < *min || count > *max {
                continue;
            }
            let mut modes = Vec::new();
            let mut price = ManaCost::default();
            for (bit, &mode) in legal.iter().enumerate() {
                if mask & (1 << bit) != 0 {
                    // Only the number chosen matters for escalate.
                    // Any legal mode can be the first, even if mode 0 is illegal.
                    if let Some(extra) = escalate {
                        if !modes.is_empty() {
                            price.symbols.extend_from_slice(&extra.symbols);
                        }
                    } else if escalate_action.is_none() {
                        price
                            .symbols
                            .extend_from_slice(&mode_costs[mode as usize].symbols);
                    }
                    modes.push(mode);
                }
            }
            if let Some(&action) = escalate_action.as_ref() {
                let cost = action.price(modes.len());
                if self.extra.with(&cost).is_some() && can_pay(&modes, &cost) {
                    choices.push(OptionDesc::Escalate { modes, action });
                }
                continue;
            }
            if price.symbols.is_empty() {
                price.symbols.push(card_model::ManaSymbol::Generic(0));
            }
            let cost = Cost {
                mana: Some(price.clone()),
                ..Default::default()
            };
            if can_pay(&modes, &cost) {
                choices.push(OptionDesc::Spree { modes, price });
            }
        }
        Some(choices)
    }

    /// D-806, D-1876. The object count is always one. Price
    /// every candidate independently, including the fixed costs.
    fn object_mana_values(
        &self,
        st: &GameState,
        p: PlayerId,
        source: &CastSource,
        tax: u32,
        discount: u32,
    ) -> Vec<u32> {
        let targets = self.target_values(st, p, source);
        let mut values: Vec<_> = if self.extra.discards_mana_value_x() {
            st.zones.hands[p.index()]
                .iter()
                .map(|&id| chars(st, id).mana_value())
                .filter(|n| targets.as_ref().is_none_or(|v| v.contains(n)))
                .collect()
        } else {
            // Only prices with a legal graveyard target are relevant.
            // The payment planner reserves a different creature below.
            targets.unwrap_or_default()
        };
        values.sort_unstable();
        values.dedup();
        let mut priced = self.clone();
        values.retain(|&x| {
            priced.priced_x = Some(x);
            priced.extra.set_choice_count(x);
            priced.payable(st, p, source, tax, discount)
        });
        values
    }

    /// CR 118.3, D-019: one complete path through announcement and payment.
    fn can_begin(
        &self,
        st: &GameState,
        p: PlayerId,
        source: &CastSource,
        tax: u32,
        discount: u32,
    ) -> bool {
        if self.extra.pays_object_mana_value_x() {
            return !self
                .object_mana_values(st, p, source, tax, discount)
                .is_empty();
        }
        if let Some(options) = self.mode_groups(st, p, source, |_, cost| {
            self.clone()
                .with_addition(cost)
                .payable(st, p, source, tax, discount)
        }) {
            return !options.is_empty();
        }
        let (choices, optional) = additions(st, source).priced(st, p);
        match (choices.as_ref(), optional) {
            // The caster can always decline an optional cost.
            ([], _) | (_, Some(_)) => self.payable(st, p, source, tax, discount),
            (choices, None) => choices.iter().any(|c| {
                self.clone()
                    .with_addition(c)
                    .payable(st, p, source, tax, discount)
            }),
        }
    }
}

/// What `p` could tap to pay "tap N untapped [permanents] you control" (CR 118.3: not one
/// that is tapped already; never the permanent the cost taps with `{T}`, `not`).
pub(crate) fn tap_candidates(
    st: &GameState,
    p: PlayerId,
    choice: &card_model::CostChoice,
    source: ObjectId,
    not: Option<ObjectId>,
) -> Vec<ObjectId> {
    permanent_candidates(st, p, choice, source, not)
        .into_iter()
        .filter(|&id| !st.object(id).tapped)
        .collect()
}

/// CR 702.122a, 702.171a, 702.180b. Only the named ability
/// on the specified kind of permanent receives a modifier.
fn tap_power_candidates(
    st: &GameState,
    p: PlayerId,
    source: ObjectId,
    cost: Option<&Cost>,
) -> Vec<(ObjectId, i32)> {
    let crew = cost.is_some_and(|c| c.crew.is_some()) && chars(st, source).has_subtype("Vehicle");
    let saddle = cost.is_some_and(|c| c.saddle.is_some()) && chars(st, source).has_subtype("Mount");
    st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| id != source && !st.object(id).tapped && controller_of(st, id) == p)
        .filter_map(|id| {
            let c = chars(st, id);
            if !c.is(card_model::CardType::Creature) {
                return None;
            }
            // D-559. Use this same value for announcing crew
            // and every partial payment. Leave actual power alone.
            let mut n = c.power.unwrap_or(0);
            if crew || saddle {
                let mut bonus = 0i32;
                for ability in &c.abilities {
                    use card_model::CrewPower;
                    match st.catalog.ability(*ability) {
                        AbilityDef::CrewPower(CrewPower::CrewAndSaddleBonus(add)) => {
                            bonus = bonus.saturating_add(i32::from(*add))
                        }
                        AbilityDef::CrewPower(CrewPower::Bonus(add)) if crew => {
                            bonus = bonus.saturating_add(i32::from(*add))
                        }
                        AbilityDef::CrewPower(CrewPower::CrewAndSaddleToughness) => {
                            n = c.toughness.unwrap_or(0)
                        }
                        AbilityDef::CrewPower(CrewPower::Toughness) if crew => {
                            n = c.toughness.unwrap_or(0)
                        }
                        _ => {}
                    }
                }
                n = n.saturating_add(bonus);
            }
            Some((id, n))
        })
        .collect()
}

/// CR 601.2c, 602.2b. Use current control and artifact types.
fn artifact_count(st: &GameState, p: PlayerId, kind: card_model::ArtifactType) -> u32 {
    st.zones
        .battlefield
        .iter()
        .filter(|&&id| {
            let c = chars(st, id);
            c.controller == p && c.is(CardType::Artifact) && c.has_subtype(kind.name())
        })
        .count() as u32
}

/// CR 603.3d. Announce the current count when putting the trigger
/// on the stack, then preserve the chosen damage shares.
fn controlled_type_count(st: &GameState, p: PlayerId, ty: CardType) -> u32 {
    crate::layers::view(st)
        .values()
        .filter(|c| c.controller == p && c.is(ty))
        .count() as u32
}

/// CR 601.2c–d. The division happens before payment.
fn greatest_creature_power(st: &GameState, p: PlayerId) -> u32 {
    st.zones
        .battlefield
        .iter()
        .filter_map(|&id| {
            let c = chars(st, id);
            (c.controller == p && c.is(CardType::Creature))
                .then_some(c.power?)
                .filter(|&v| v > 0)
        })
        .max()
        .unwrap_or(0) as u32
}

/// Could creatures with these powers be tapped for a total power of `n` or greater?
fn tap_power_reachable(n: u32, have: i64, rest: &[(ObjectId, i32)]) -> bool {
    have + rest
        .iter()
        .map(|(_, p)| i64::from((*p).max(0)))
        .sum::<i64>()
        >= i64::from(n)
}

/// What `p` could sacrifice to pay `choice` for a cost whose source is `source`.
pub(crate) fn sacrifice_candidates(
    st: &GameState,
    p: PlayerId,
    choice: &card_model::CostChoice,
    source: ObjectId,
    not: Option<ObjectId>,
    action: bool,
) -> Vec<ObjectId> {
    permanent_candidates(st, p, choice, source, not)
        .into_iter()
        .filter(|&id| {
            crate::layers::can_sacrifice(st, id)
                && (!action || crate::players::allows_action_sacrifice(st, p, id))
        })
        .collect()
}

/// D-773. A permanent that cannot be sacrificed can still pay
/// costs that tap it, exile it or return it to its owner's hand.
pub(crate) fn permanent_candidates(
    st: &GameState,
    p: PlayerId,
    choice: &card_model::CostChoice,
    source: ObjectId,
    not: Option<ObjectId>,
) -> Vec<ObjectId> {
    st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| Some(id) != not)
        .filter(|&id| {
            let c = chars(st, id);
            // CR 701.21a: only a permanent they control.
            c.controller == p
                && choice.what.iter().any(|s| {
                    crate::layers::BattlefieldContext::default().matches(
                        st,
                        s,
                        &c,
                        st.object(id),
                        source,
                        p,
                    )
                })
        })
        .collect()
}

// CR 601.2h. Check the very same choices before offering the spell and
// when asking for each part of its cost. Each candidate appears only once,
// even if several alternative filters match it.
const MOVE_CHOICES: [CastStage; 11] = [
    CastStage::ChooseAdditionalSacrifice,
    CastStage::ChooseSacrifice,
    CastStage::ChooseRetrace,
    CastStage::ChooseDiscard,
    CastStage::ChooseExile,
    CastStage::ChooseGraveyardExile,
    CastStage::ChooseEscape,
    CastStage::ChoosePermanentExile,
    CastStage::ChooseReturn,
    CastStage::ChooseBlight,
    CastStage::ChooseLinkedCreature,
];

/// CR 701.4a. A permanent of the specified type need not be a
/// creature and may be a token. A card in hand must still be there
/// after the prospective spell has moved to the stack.
pub(crate) fn behold_candidates(
    st: &GameState,
    p: PlayerId,
    source: ObjectId,
    kind: card_model::CreatureType,
) -> Vec<ObjectId> {
    st.zones.hands[p.index()]
        .iter()
        .copied()
        .filter(|&id| id != source && chars(st, id).has_subtype(kind.name()))
        .chain(typed_permanents(st, p, kind))
        .collect()
}

pub(super) fn typed_permanents(
    st: &GameState,
    p: PlayerId,
    kind: card_model::CreatureType,
) -> impl Iterator<Item = ObjectId> + '_ {
    st.zones.battlefield.iter().copied().filter(move |&id| {
        let c = chars(st, id);
        c.controller == p && c.has_subtype(kind.name())
    })
}

fn move_choice(
    st: &GameState,
    p: PlayerId,
    source: &CastSource,
    prop: &Proposal,
    stage: CastStage,
    x: u32,
) -> Option<(ChoiceKind, usize, Vec<ObjectId>)> {
    let this = cost_source(source);
    let c = &prop.extra;
    let cards = |what: &[card_model::Selector], zone, exclude| {
        st.zones
            .list(zone, p)
            .iter()
            .copied()
            .filter(|&id| Some(id) != exclude)
            .filter(|&id| {
                what.iter()
                    .any(|s| (!s.other || id != this) && crate::targeting::card_matches(st, id, s))
            })
            .collect()
    };
    let permanents = |ch| {
        if matches!(
            stage,
            CastStage::ChooseSacrifice | CastStage::ChooseAdditionalSacrifice
        ) {
            let reserved = prop
                .sacrifice
                .or(prop.extra.return_this_permanent.then_some(this));
            sacrifice_candidates(
                st,
                p,
                ch,
                this,
                reserved,
                is_cast_or_activation(payee_of(source)),
            )
        } else {
            permanent_candidates(st, p, ch, this, prop.sacrifice)
        }
    };
    Some(match stage {
        CastStage::ChooseAdditionalSacrifice => {
            let mut first = permanents(prop.additional_sacrifice()?.as_ref());
            for stage in [
                CastStage::ChooseSacrifice,
                CastStage::ChoosePermanentExile,
                CastStage::ChooseReturn,
            ] {
                if let Some((_, n, pool)) = move_choice(st, p, source, prop, stage, x) {
                    first.retain(|id| pool.len() >= n + usize::from(pool.contains(id)));
                }
            }
            (ChoiceKind::Sacrifice, 1, first)
        }
        CastStage::ChooseSacrifice => {
            let ch = c.sacrifice.as_ref()?;
            (ChoiceKind::Sacrifice, ch.count as usize, permanents(ch))
        }
        CastStage::ChooseRetrace => {
            // D-1579. Pick the matching card first. A second matching
            // card is legal as the unrestricted discard.
            let mut pool_for_permission = if c.discard_another {
                if prop.permission_discard.is_some() || prop.retrace {
                    // Three independent choices are unsupported.
                    Vec::new()
                } else {
                    cards(&c.discard.as_ref()?.what, Zone::Hand, source.spell())
                }
            } else if prop.permission_discard.is_some() {
                st.zones.hands[p.index()].clone()
            } else if prop.retrace {
                super::mana::retrace_lands(st, p)
            } else {
                return None;
            };
            // CR 118.8. A legal first pick must leave a disjoint
            // payment for the spell's other discard or hand exile.
            for part in [CastStage::ChooseDiscard, CastStage::ChooseExile] {
                if let Some((_, n, pool)) = move_choice(st, p, source, prop, part, x) {
                    pool_for_permission
                        .retain(|id| pool.len() >= n + usize::from(pool.contains(id)));
                }
            }
            (ChoiceKind::Discard, 1, pool_for_permission)
        }
        CastStage::ChooseDiscard if c.discard_another => (
            ChoiceKind::Discard,
            1,
            st.zones.hands[p.index()]
                .iter()
                .copied()
                .filter(|&id| Some(id) != source.spell())
                .collect(),
        ),
        CastStage::ChooseDiscard => {
            let ch = c.discard.as_ref()?;
            let skip = source.spell().or(c.discard_self.then_some(this));
            (
                ChoiceKind::Discard,
                ch.count as usize,
                cards(&ch.what, Zone::Hand, skip),
            )
        }
        CastStage::ChooseExile => {
            let ch = c.exile_from_hand.as_ref()?;
            (
                ChoiceKind::ExileFromHand,
                ch.count as usize,
                cards(&ch.what, Zone::Hand, Some(this)),
            )
        }
        CastStage::ChooseEscape => {
            if prop.escape == 0 {
                return None;
            }
            (
                ChoiceKind::ExileFromGraveyard,
                prop.escape as usize,
                graveyard_cost_cards(st, p, payee_of(source)),
            )
        }
        CastStage::ChooseGraveyardExile => {
            let (n, what) = match c.exile_from_graveyard.as_ref()? {
                GraveyardExile::Cards(ch) => (ch.count, &ch.what),
                GraveyardExile::X(what) => (x, what),
                GraveyardExile::All
                | GraveyardExile::Evidence(_)
                | GraveyardExile::Historic(_)
                | GraveyardExile::DyingSource
                | GraveyardExile::Craft(_)
                | GraveyardExile::CraftAtLeast(_) => {
                    return None;
                }
            };
            // CR 601.2a. A card being cast leaves the graveyard first. An
            // ability's source stays there unless it is itself a fixed cost.
            let skip = source.spell().or(c.exile_self.then_some(this));
            (
                ChoiceKind::ExileFromGraveyard,
                n as usize,
                if c.forage {
                    graveyard_cost_cards(st, p, None)
                } else {
                    cards(what, Zone::Graveyard, skip)
                },
            )
        }
        CastStage::ChoosePermanentExile if let Some(kind) = c.choose_permanent => (
            ChoiceKind::ChooseCards,
            1,
            typed_permanents(st, p, kind).collect(),
        ),
        CastStage::ChoosePermanentExile if let Some(kind) = c.behold_exile => (
            ChoiceKind::ExileHandOrPermanent,
            1,
            behold_candidates(st, p, this, kind),
        ),
        CastStage::ChoosePermanentExile => {
            if let Some(ch) = c.craft_materials() {
                let mut pool = permanents(ch);
                pool.extend(graveyard_cost_cards(st, p, None).into_iter().filter(|&id| {
                    ch.what
                        .iter()
                        .any(|s| crate::targeting::card_matches(st, id, s))
                }));
                return Some((ChoiceKind::CraftMaterials, ch.count as usize, pool));
            }
            let ch = c.exile_permanents.as_ref()?;
            (
                ChoiceKind::ExilePermanents,
                ch.count as usize,
                permanents(ch),
            )
        }
        CastStage::ChooseLinkedCreature => {
            if !c.process_linked_creature {
                return None;
            }
            let pool = match source {
                CastSource::Ability { ability, .. }
                    if !ability.granted && ability.gained_from.is_none() =>
                {
                    st.linked_exile(this, ability.card)
                        .filter(|&id| {
                            crate::copy::is_face_up_card(st.object(id))
                                && chars(st, id).is(card_model::CardType::Creature)
                        })
                        .collect()
                }
                _ => Vec::new(),
            };
            (ChoiceKind::ProcessLinkedCreature, 1, pool)
        }
        CastStage::ChooseBlight => {
            let count = c.blight?;
            let kind = card_model::CounterKind::MinusOne;
            (
                ChoiceKind::ChooseForCounters { kind, count },
                1,
                crate::layers::creatures_for_counters(st, p, kind),
            )
        }
        CastStage::ChooseReturn => {
            let ch = c.return_to_hand.as_ref()?;
            (ChoiceKind::ReturnToHand, ch.count as usize, permanents(ch))
        }
        _ => unreachable!("not a move choice"),
    })
}

/// CR 122.1, 601.2h. One entry per eligible object and kind,
/// even for a permanent that satisfies several alternatives.
pub(super) fn counter_choices(
    st: &GameState,
    p: PlayerId,
    source: ObjectId,
    pay: &card_model::CounterCost,
) -> Vec<(ObjectId, card_model::CounterKind, u32)> {
    let mut choices = Vec::new();
    for &id in &st.zones.battlefield {
        let o = st.object(id);
        if o.counters.is_empty() {
            continue;
        }
        let valid = match &pay.permanents {
            None => id == source,
            Some(sels) => {
                let c = chars(st, id);
                c.controller == p
                    && sels
                        .iter()
                        .any(|s| crate::layers::matches(st, s, &c, o, source, p))
            }
        };
        if valid {
            for (&k, &n) in &o.counters {
                if n > 0
                    && pay.kind.is_none_or(|kind| kind == k)
                    && crate::layers::can_remove_counters(st, id, k)
                {
                    choices.push((id, k, n.min(pay.count)));
                }
            }
        }
    }
    choices
}

/// CR 601.2h, 702.153. Reuse the ordinary layers after the
/// proposed payment so power-setting and modifying effects still apply.
pub(super) fn after_counter(
    st: &GameState,
    object: ObjectId,
    kind: card_model::CounterKind,
) -> GameState {
    let mut preview = st.clone();
    execute(
        &mut preview,
        GameAction::RemoveCounters { object, kind, n: 1 },
    );
    preview
}

fn counter_removal(
    st: &GameState,
    removal: Vec<(ObjectId, card_model::CounterKind, u32)>,
) -> Frame {
    let events = removal
        .into_iter()
        .map(|(object, kind, n)| Proposed::RemoveCounters { object, kind, n })
        .collect();
    Frame::Apply(ApplyFrame::new(st, events))
}

/// CR 601.2g–h. Total all eligible kinds on each object, including
/// spare counters a mana ability can spend. Entries follow battlefield order.
pub(super) fn counter_totals(
    st: &GameState,
    choices: &[(ObjectId, card_model::CounterKind, u32)],
) -> Vec<(ObjectId, u64)> {
    let mut on: Vec<(ObjectId, u64)> = Vec::new();
    for &(id, kind, _) in choices {
        let n = u64::from(st.object(id).counters_of(kind));
        if let Some((_, sum)) = on.last_mut().filter(|(other, _)| *other == id) {
            *sum = sum.saturating_add(n);
        } else {
            on.push((id, n));
        }
    }
    on
}

/// The object a cost's "another" is relative to, and that pays `{T}`/"sacrifice this".
fn cost_source(source: &CastSource) -> ObjectId {
    match source {
        CastSource::Card(card) | CastSource::Face { card, .. } => *card,
        CastSource::Ability { source, .. } => *source,
        CastSource::Trigger(t) => t.source,
        CastSource::Payment { source, .. } => *source,
    }
}

/// The object an ability is on: what its "another target …" is other than. A spell has
/// none (it can't target itself, CR 115.5). For an ability that triggered on its source
/// leaving the battlefield, the card that source became (CR 603.10a: "another target
/// creature card" is not the dying creature's own card).
fn ability_source(st: &GameState, source: &CastSource) -> Option<ObjectId> {
    match source {
        CastSource::Card(_) | CastSource::Face { .. } => None,
        CastSource::Ability { source, .. } | CastSource::Payment { source, .. } => Some(*source),
        CastSource::Trigger(t) if t.source == ObjectId::NO_SOURCE => None,
        CastSource::Trigger(t) => Some(crate::triggers::this_card(
            st,
            t.source,
            t.subject,
            t.facts.moved,
        )),
    }
}

pub(super) fn forage_food() -> card_model::CostChoice {
    card_model::CostChoice {
        count: 1,
        what: vec![card_model::Selector {
            subtypes: vec!["Food".into()],
            ..Default::default()
        }],
    }
}

pub(super) fn forage_price(food: bool) -> Cost {
    if food {
        Cost {
            sacrifice: Some(forage_food()),
            ..Cost::default()
        }
    } else {
        Cost {
            exile_from_graveyard: Some(GraveyardExile::Cards(card_model::CostChoice {
                count: 3,
                what: vec![card_model::Selector::default()],
            })),
            ..Cost::default()
        }
    }
}

/// CR 119.7, 601.2h. A prohibition prevents payment. A replacement does not.
fn life_recipients(st: &GameState, p: PlayerId) -> impl Iterator<Item = PlayerId> + '_ {
    st.opponents(p)
        .into_iter()
        .filter(|&q| crate::players::can_gain_life(st, q))
}

/// CR 400.7j. A payment is remembered only by the activation
/// that needs the resulting exile objects during resolution.
fn remembers_exile_payment(ability: &AbilityDef) -> bool {
    use card_model::{Body, Effect, Mode, ObjRef};
    let AbilityDef::Activated {
        cost,
        body: Body::Effect(Mode { effect, .. }),
        ..
    } = ability
    else {
        return false;
    };
    match effect {
        Effect::TokenForExileCost { .. }
        | Effect::ExileWithSuspend {
            what: ObjRef::Noted,
            ..
        } => true,
        Effect::Lasting {
            about: Some(ObjRef::Noted),
            ..
        } => cost.exile_permanents.is_some(),
        _ => false,
    }
}

/// CR 301.5f. A creature granted the ability taps itself but
/// detaches or sacrifices the specific Equipment granting this instance.
fn equipment_for_cost(source: &CastSource) -> Option<ObjectId> {
    match source {
        CastSource::Ability { ability, .. } if ability.granted => ability.gained_from.map(ObjectId),
        CastSource::Ability { source, .. } => Some(*source),
        _ => None,
    }
}

/// CR 601.2h / 119.4: can `p` pay the non-mana parts of the cost at all?
fn extra_payable(st: &GameState, p: PlayerId, source: &CastSource, prop: &Proposal) -> bool {
    // CR 701.21a. The Equipment may have a different controller.
    // Never substitute another copy, even on the same creature.
    if prop.extra.sacrifice_grantor
        && !prop.sacrifice.is_some_and(|id| {
            st.still_there(id)
                && st.object(id).attached_to == Some(cost_source(source))
                && controller_of(st, id) == p
        })
    {
        return false;
    }
    if prop.sacrifice.is_some_and(|id| {
        !crate::layers::can_sacrifice(st, id)
            || is_cast_or_activation(payee_of(source))
                && !crate::players::allows_action_sacrifice(st, p, id)
    }) {
        return false;
    }
    let this = cost_source(source);
    if prop.extra.unattach_self
        && !equipment_for_cost(source).is_some_and(|gear| {
            st.objects.get(&gear).is_some_and(|o| {
                o.zone == Zone::Battlefield
                    && o.attached_to
                        .is_some_and(|host| st.still_there(host) && (gear == this || host == this))
            })
        })
    {
        return false;
    }
    MOVE_CHOICES.iter().all(|&stage| {
        // CR 601.2g. Mana sacrifices can supply the remaining
        // unrestricted cards. The planner checks these separately.
        stage == CastStage::ChooseEscape
            // CR 601.2h, 702.153. Removing a counter can change
            // power. The mana planner tests the resulting candidates.
            || (stage == CastStage::ChooseSacrifice
                && source.spell().is_some()
                && prop.extra.remove_any.as_ref().is_some_and(|cost| cost.count == 1))
            // CR 702.188a. A mana tap can supply the tapped creature.
            || (stage == CastStage::ChooseReturn && prop.returns_tapped())
            // CR 702.167. Mana abilities may move materials between zones.
            || (stage == CastStage::ChoosePermanentExile && prop.extra.craft_materials().is_some())
            || move_choice(st, p, source, prop, stage, 0).is_none_or(|(_, n, pool)| pool.len() >= n)
    })
        && prop.extra.reveal_from_hand.as_ref().is_none_or(|ch|
            st.zones.hands[p.index()].iter().copied().any(|id|id!=this && ch.what.iter().any(|s|crate::targeting::card_matches(st,id,s))))
        // CR 701.17b. No card identities are needed to test the cost.
        && crate::players::has_library_cards(st, p, prop.extra.mill as usize)
        && can_pay_price_life(st,p,prop.extra.life,payee_of(source))
        && (prop.extra.opponent_gains_life == 0 || life_recipients(st, p).next().is_some())
        // CR 107.14, 118.3: {E} can be paid only by a player who has that many.
        && st.player(p).counters_of(card_model::CounterKind::ENERGY) >= prop.extra.energy
        // CR 118.3: counters can be removed from this only if it has them; put on it only
        // while it is on the battlefield.
        && prop.extra.remove_all_counters.is_none_or(|kind| {
            st.objects.get(&this).is_some_and(|o| o.zone==Zone::Battlefield
                && (o.counters_of(kind)==0 || crate::layers::can_remove_counters(st,this,kind)))
        })
        && prop.extra.remove_counters.is_none_or(|(kind, n)| {
            st.objects
                .get(&this)
                .is_some_and(|o| o.zone == Zone::Battlefield && o.counters_of(kind) >= n)
                && (n == 0 || crate::layers::can_remove_counters(st,this,kind))
        })
        && prop.extra.add_counters.is_none_or(|(kind,n)| {
            st.objects
                .get(&this)
                .is_some_and(|o| o.zone == Zone::Battlefield)
                && (n==0 || crate::layers::can_put_counters(st,this,kind))
        })
        && prop.extra.tap_others.as_ref().is_none_or(|ch| {
            tap_candidates(st, p, ch, this, prop.tap).len() >= ch.count as usize
        })
        && prop
            .extra
            .crew
            .or(prop.extra.saddle)
            .is_none_or(|n| tap_power_reachable(n, 0, &tap_power_candidates(st, p, this, Some(&prop.extra))))
}

/// [`proposal`], with the alternative cost `alt` chosen (CR 601.2b, 118.9).
fn proposal_with(
    st: &GameState,
    p: PlayerId,
    source: &CastSource,
    alt: Option<AbilityId>,
) -> Proposal {
    let mut prop = proposal(st, source);
    if let Some(alt) = alt {
        super::altcost::apply(st, alt, &mut prop.cost, &mut prop.body, &mut prop.extra);
        if let card_model::AltKind::GrantedBlitz { minimum, .. } =
            super::altcost::alt_cost(st, alt).kind
        {
            prop.permission_min_x = Proposal::minimum_x(st, source, minimum)
                .expect("previewed a qualifying creature spell");
        }
        // D-2003. The unkeyworded price shares payment and reservation
        // with escape, while the stack retains the actual alternative.
        if let card_model::AltKind::Escape { others }
        | card_model::AltKind::GraveyardExile { others } = super::altcost::alt_cost(st, alt).kind
        {
            prop.escape = others;
        }
    }
    if let Some(card) = source.spell() {
        let life = commander_price(st, p, card, spell_face(st, source).1).1;
        prop.extra.life = prop.extra.life.saturating_add(life);
    }
    prop
}

fn proposal(st: &GameState, source: &CastSource) -> Proposal {
    match source {
        CastSource::Card(_) | CastSource::Face { .. } => {
            let (card, face) = spell_face(st, source);
            // CR 712.8c: only the face that will be up on the stack is evaluated.
            let def = st
                .catalog
                .get(st.catalog.face(st.object(card).visible_card(), face));
            Proposal {
                equip: false,
                // CR 303.4a: an Aura spell targets what its enchant ability allows.
                body: if st.stack_object(card).is_some_and(|s| {
                    matches!(s.optional, Some(card_model::OptionalCostKind::Gift(_)))
                }) {
                    def.gift().map(|(_, b)| b.clone())
                } else if st.stack_object(card).is_some_and(|s| s.kicked())
                    && let Some(body) = def.kicked_spell()
                {
                    Some(body.clone())
                } else {
                    def.spell_ability().cloned()
                }
                .or_else(|| {
                    def.enchant().map(|f| {
                        Body::Effect(card_model::Mode {
                            targets: vec![f],
                            groups: Vec::new(),
                            effect: card_model::Effect::Seq(Vec::new()),
                        })
                    })
                }),
                // CR 708.4. Paying {3} doesn't give the spell a
                // mana cost, modify its mana value or reveal an ability id.
                cost: if st.object(card).face_down.is_some() {
                    Some(card_model::FaceDown::cast_cost())
                } else {
                    crate::layers::chars_as(st, card, face).mana_cost
                },
                tap: None,
                sacrifice: None,
                // "As an additional cost to cast this spell, …"
                escape: 0,
                retrace: false,
                permission_discard: None,
                sacrifice_land: false,
                casualties: 0,
                chosen_mana: None,
                any_type: false,
                activations: ManaActivations::Allow,
                priced_x: None,
                permission_limit: None,
                permission_min_x: 0,
                reductions: XAdjustments::default(),
                loyalty_increase: 0,
                extra: def
                    .abilities
                    .iter()
                    .find_map(|a| match a {
                        // The mana-bearing addition goes through
                        // additions() and with_addition() exactly once.
                        AbilityDef::AdditionalCost(c) if !c.waterbend => Some(c.clone()),
                        _ => None,
                    })
                    .unwrap_or_default(),
            }
        }
        CastSource::Ability { source, ability } => match st.catalog.ability(*ability) {
            AbilityDef::Activated {
                cost,
                body,
                equip,
                timing,
                ..
            } => {
                let mut offer = Proposal {
                    equip: *equip,
                    body: Some(body.clone()),
                    cost: cost.mana.clone(),
                    tap: cost.tap.then_some(*source),
                    sacrifice: if cost.sacrifice_grantor {
                        ability.gained_from.map(ObjectId)
                    } else {
                        cost.sacrifice_self.then_some(*source)
                    },
                    escape: 0,
                    retrace: false,
                    permission_discard: None,
                    sacrifice_land: false,
                    casualties: 0,
                    // CR 607.5a. A gained ability cannot borrow a
                    // color chosen for an unrelated entry ability.
                    chosen_mana: if cost.spend_chosen && ability.gained_from.is_none() {
                        st.objects
                            .get(source)
                            .and_then(|o| o.chosen(card_model::ChoiceOf::Color))
                            .and_then(|chosen| {
                                if let card_model::Chosen::Color(c) = chosen {
                                    Some(ManaType::from_color(c))
                                } else {
                                    None
                                }
                            })
                    } else {
                        None
                    },
                    any_type: false,
                    activations: ManaActivations::Allow,
                    priced_x: None,
                    permission_limit: None,
                    permission_min_x: 0,
                    reductions: XAdjustments::default(),
                    loyalty_increase: 0,
                    extra: cost.clone(),
                };
                if st.catalog.ability(*ability).embalm_at_mana_cost()
                    && st.objects.contains_key(source)
                {
                    // CR 107.3a,k, 602.2b. Pay the actual symbols, with
                    // the same choices as other variable activations.
                    offer.cost = chars(st, *source).mana_cost.clone();
                }
                // D-2316, CR 107.3, 202.3e, 602.2b. Preserve the X
                // symbol for mana restrictions and set its required
                // value when checking affordability, before payment.
                if st.catalog.ability(*ability).encore_at_mana_value()
                    && st.objects.contains_key(source)
                {
                    offer.priced_x = Some(chars(st, *source).mana_value());
                }
                if *timing == Timing::Loyalty {
                    offer.loyalty_increase = crate::players::loyalty_increase(st, *source);
                    if let Some((_, n)) = &mut offer.extra.add_counters {
                        *n = n.saturating_add(offer.loyalty_increase);
                    } else if let Some((kind, n)) = offer.extra.remove_counters {
                        offer.net_counter_cost(kind, n);
                    }
                }
                offer
            }
            other => unreachable!("not an activated ability: {other:?}"),
        },
        // A cost paid on resolution: `{T}` and "sacrifice this" are the ability's source,
        // if the payer still controls it.
        CastSource::Payment { source, cost, .. } => {
            let here = |st: &GameState| {
                st.objects
                    .get(source)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
            };
            Proposal {
                equip: false,
                body: None,
                cost: cost.mana.clone(),
                tap: (cost.tap && here(st)).then_some(*source),
                sacrifice: (cost.sacrifice_self && here(st)).then_some(*source),
                escape: 0,
                retrace: false,
                permission_discard: None,
                sacrifice_land: false,
                casualties: 0,
                chosen_mana: None,
                any_type: false,
                activations: ManaActivations::Allow,
                priced_x: None,
                permission_limit: None,
                permission_min_x: 0,
                reductions: XAdjustments::default(),
                loyalty_increase: 0,
                extra: (**cost).clone(),
            }
        }
        CastSource::Trigger(t) => match st.catalog.ability(t.ability) {
            AbilityDef::Triggered { body, when, .. } => Proposal {
                equip: false,
                // CR 603.3c, 603.12a. Limit this one announcement,
                // never the catalog or other triggers of the same source.
                body: Some({
                    let mut body = body.clone();
                    if matches!(when, card_model::Trigger::PaidModes)
                        && let Body::Modal { max, .. } = &mut body
                    {
                        *max = t.facts.amount.min(u32::from(*max)) as u8;
                    }
                    body
                }),
                cost: None,
                tap: None,
                sacrifice: None,
                escape: 0,
                retrace: false,
                permission_discard: None,
                sacrifice_land: false,
                casualties: 0,
                chosen_mana: None,
                any_type: false,
                activations: ManaActivations::Allow,
                priced_x: None,
                permission_limit: None,
                permission_min_x: 0,
                reductions: XAdjustments::default(),
                loyalty_increase: 0,
                extra: Cost::default(),
            },
            other => unreachable!("not a triggered ability: {other:?}"),
        },
    }
}

fn needs_hybrid_expansion(cost: &ManaCost) -> bool {
    use card_model::ManaSymbol::{HybridPhyrexian, MonocoloredHybrid};
    cost.symbols
        .iter()
        .any(|s| matches!(s, MonocoloredHybrid(_) | HybridPhyrexian(..)))
}

/// CR 107.4e–f, 601.2b. Split each group before reductions and
/// target taxes. Choosing the Phyrexian branch leaves its color
/// or two life to the existing announcement. Only that branch
/// offers life, so there is one path per distinct payment.
fn expanded_hybrid_costs(cost: &ManaCost) -> Vec<ManaCost> {
    use card_model::ManaSymbol::{Colored, Generic, HybridPhyrexian, MonocoloredHybrid, Phyrexian};
    let mut groups: Vec<_> = cost
        .symbols
        .iter()
        .copied()
        .filter(|s| matches!(s, MonocoloredHybrid(_) | HybridPhyrexian(..)))
        .collect();
    // Keep the original WUBRG order of monocolored choices.
    groups.sort_unstable();
    groups.dedup();
    let mut options = vec![cost.clone()];
    for symbol in groups {
        let (first, second) = match symbol {
            MonocoloredHybrid(c) => (Colored(c), Generic(2)),
            HybridPhyrexian(a, b) => (Phyrexian(a), Colored(b)),
            _ => unreachable!(),
        };
        let count = cost.symbols.iter().filter(|&&s| s == symbol).count();
        let mut next = Vec::new();
        for prior in options {
            for n in 0..=count {
                let mut option = prior.clone();
                let mut left = n;
                for s in &mut option.symbols {
                    if *s == symbol {
                        *s = if left == 0 {
                            first
                        } else {
                            left -= 1;
                            second
                        };
                    }
                }
                next.push(option);
            }
        }
        options = next;
    }
    options
}

fn requirement(cost: &Option<ManaCost>, x: u32) -> ManaRequirement {
    cost.as_ref()
        .map(|c| ManaRequirement::from_cost(c, x))
        .unwrap_or_default()
}

/// CR 601.2f: the total cost — the mana cost plus additional costs such as commander tax,
/// minus cost reductions. CR 118.7a: a reduction by generic mana only touches the generic
/// part, which can't go below nothing.
fn total(cost: &Option<ManaCost>, x: u32, tax: u32, discount: u32) -> ManaRequirement {
    let mut r = requirement(cost, x);
    r.generic = r.generic.saturating_add(tax).saturating_sub(discount);
    r
}

/// D-1738. A minimum changes only the final generic component.
fn apply_minimum(req: &mut ManaRequirement, minimum: u32) {
    req.generic += minimum.saturating_sub(req.total());
}

/// CR 602.2b, 601.2f. Apply limited discounts first. Any further
/// unrestricted reduction can take the final generic mana off.
#[derive(Clone, Copy, Default, Debug)]
struct ActivationDiscount {
    amount: u32,
    minimum_one: bool,
}

impl ActivationDiscount {
    /// Cost before paying mana (including announced equivalents).
    fn locked(self, mut req: ManaRequirement, choices: &[PhyrexianChoice]) -> u32 {
        for &choice in choices {
            choice.announce(&mut req);
        }
        if self.minimum_one {
            self.amount.min(req.total().saturating_sub(1))
        } else {
            self.amount
        }
    }

    /// D-019. An equip ability can have discounts for specific
    /// targets. Multiple applicable discounts stack for one legal
    /// target. Two different creatures cannot share a discount.
    fn best(st: &GameState, p: PlayerId, src: &CastSource, otherwise: u32) -> Self {
        let CastSource::Ability { source, ability } = *src else {
            return Self {
                amount: otherwise,
                minimum_one: false,
            };
        };
        let def = st.catalog.ability(ability);
        if let AbilityDef::Activated {
            equip: true,
            body: Body::Effect(mode),
            ..
        } = def
        {
            candidates(st, &mode.targets[0], p, None, Some(source))
                .into_iter()
                .map(|target| activation_discount(st, p, source, def, &[target], true))
                .max_by_key(|d| (d.amount, !d.minimum_one))
                .unwrap_or_default()
        } else {
            let base = activation_discount(st, p, source, def, &[], true);
            // D-1430. When pricing a candidate set, target_life
            // supplies the combined, earned cut for that set.
            if otherwise > base.amount {
                Self {
                    amount: otherwise,
                    minimum_one: false,
                }
            } else {
                base
            }
        }
    }
}

fn first_creature_activation(st: &GameState, p: PlayerId) -> bool {
    st.turn.active == p && !st.player(p).activated_targeting_creature
}

fn your_creature(st: &GameState, p: PlayerId, t: Target) -> bool {
    matches!(t, Target::Object(id) if st.objects.get(&id).is_some_and(|o| o.zone==Zone::Battlefield) && {
        let c=chars(st,id);
        c.controller==p && c.is(card_model::CardType::Creature)
    })
}

fn activation_discount(
    st: &GameState,
    p: PlayerId,
    source: ObjectId,
    ability: &AbilityDef,
    targets: &[Target],
    first: bool,
) -> ActivationDiscount {
    use card_model::{ActivationGroup as G, CardType, EquipGroup as E};
    let target = targets.first().copied();
    let (cost, equip, cycling, reduce) = match ability {
        AbilityDef::Activated {
            cost,
            equip,
            cycling,
            reduce,
            ..
        } => (cost, *equip, *cycling, reduce.as_ref()),
        AbilityDef::Mana { cost, .. } => (cost, false, false, None),
        _ => return ActivationDiscount::default(),
    };
    if cost.mana.is_none()
        && !matches!(ability, AbilityDef::Activated { body, .. } if body.modes().iter().any(|m| !m.targets.is_empty()))
    {
        return ActivationDiscount::default();
    }
    let mut limited = 0u32;
    let o = st.object(source);
    let board = crate::layers::view(st);
    let mut amount = match (reduce, target) {
        (Some(card_model::ActivationCut::Count(a)), _) => {
            crate::layers::count_amount(st, a, source, p)
        }
        (Some(card_model::ActivationCut::YourTurn), _) => u32::from(st.turn.active == p),
        (Some(card_model::ActivationCut::EquipTargetPower), Some(Target::Object(t))) => {
            board[&t].power.unwrap_or(0).max(0) as u32
        }
        (Some(card_model::ActivationCut::EquipTargetCounters(kind)), Some(Target::Object(t))) => {
            st.object(t).counters_of(*kind)
        }
        (Some(card_model::ActivationCut::EquipTargetColors), Some(Target::Object(t))) => {
            card_model::Color::ALL
                .iter()
                .filter(|x| board[&t].colors.contains(x))
                .count() as u32
        }
        _ => 0,
    };
    for (&id, c) in board.iter() {
        let yours = c.controller == p;
        for &a in &c.abilities {
            let AbilityDef::ActivationReduction {
                amount: by,
                group,
                minimum_one,
            } = st.catalog.ability(a)
            else {
                continue;
            };
            let applies = match group {
                G::FirstTargetingYourCreature => {
                    yours
                        && first_creature_activation(st, p)
                        && targets.iter().any(|&t| your_creature(st, p, t))
                }
                G::FirstArtifact => {
                    first
                        && yours
                        && !st.player(p).activated_artifact_this_turn
                        && o.zone == Zone::Battlefield
                        && board[&source].is(CardType::Artifact)
                }
                G::YourNonmana => yours && matches!(ability, AbilityDef::Activated { .. }),
                G::Cycling => yours && cycling,
                G::Ninjutsu => yours && ability.is_ninjutsu(),
                G::Equip { which, your_turn } => {
                    yours
                        && equip
                        && (!your_turn || st.turn.active == p)
                        && match which {
                            E::All => true,
                            E::OtherEquipment => {
                                id != source && board[&source].has_subtype("Equipment")
                            }
                            E::TargetingThis => target == Some(Target::Object(id)),
                            E::TargetingEnchanted => c.attached_to.is_some_and(|host| {
                                target == Some(Target::Object(host))
                                    && board
                                        .get(&host)
                                        .is_some_and(|card| card.is(CardType::Creature))
                            }),
                            E::ThisEquipment => source == id,
                            E::ThisTargetingColorless => {
                                source == id
                                    && matches!(target,Some(Target::Object(t)) if board[&t].colors.is_empty())
                            }
                        }
                }
                G::Permanents(filter) => {
                    o.zone == Zone::Battlefield
                        && crate::layers::matches(st, filter, &board[&source], o, id, c.controller)
                }
                G::EnchantedArtifact => {
                    o.zone == Zone::Battlefield
                        && st.object(id).attached_to == Some(source)
                        && board[&source].is(CardType::Artifact)
                }
                G::YourGraveyard {
                    creatures,
                    with_commander,
                } => {
                    o.zone == Zone::Graveyard
                        && o.owner == c.controller
                        && (!creatures || chars(st, source).is(CardType::Creature))
                        && (!with_commander
                            || board.iter().any(|(&other, cmd)| {
                                cmd.is_commander
                                    && cmd.controller == c.controller
                                    && st.object(other).owner == c.controller
                            }))
                }
            };
            if applies {
                let n = by.unwrap_or_else(|| c.power.unwrap_or(0).max(0) as u32);
                if *minimum_one {
                    limited = limited.saturating_add(n);
                } else {
                    amount = amount.saturating_add(n);
                }
            }
        }
    }
    ActivationDiscount {
        amount: amount.saturating_add(limited),
        minimum_one: amount == 0 && limited != 0,
    }
}

pub(super) fn battlefield_artifact(st: &GameState, id: ObjectId) -> bool {
    st.objects
        .get(&id)
        .is_some_and(|o| o.zone == Zone::Battlefield)
        && chars(st, id).is(card_model::CardType::Artifact)
}

pub(super) fn note_artifact_activation(st: &mut GameState, player: PlayerId, source: ObjectId) {
    if !st.player(player).activated_artifact_this_turn && battlefield_artifact(st, source) {
        execute(st, GameAction::NoteArtifactActivation { player });
    }
}

/// CR 605.3. Return the part of the reduction available only once.
pub(super) fn discount_mana_ability(
    st: &GameState,
    p: PlayerId,
    source: ObjectId,
    ability: &AbilityDef,
    req: &mut ManaRequirement,
    first: bool,
) -> (bool, u32) {
    if req.generic == 0 {
        return (false, 0);
    }
    let cut = |allow| {
        activation_discount(st, p, source, ability, &[], allow)
            .locked(*req, &[])
            .min(req.generic)
    };
    let by = cut(first);
    let once = if first && by > 0 {
        by.saturating_sub(cut(false))
    } else {
        0
    };
    req.generic -= by;
    (by > 0, once)
}

/// D-1424. Some type additions reach permanent spells independently
/// of the cards in hand or another zone. Price those spells in the
/// same layers as the actual cast, with the caster as controller.
pub(crate) fn spell_type_changes(st: &GameState, p: PlayerId, card: ObjectId, face: u8) -> bool {
    let view = crate::layers::view(st);
    st.zones.battlefield.iter().any(|id| {
        view.get(id).is_some_and(|c| {
            c.abilities.iter().any(|&a| {
                matches!(st.catalog.ability(a), AbilityDef::Static {
                affected: card_model::Affected::InZones { cards, zones },
                effects, ..
            } if (zones.len() == 2 && zones.contains(&card_model::AffectZone::Stack)
                && zones.contains(&card_model::AffectZone::Battlefield)
                && matches!(effects.as_slice(), [card_model::ContinuousEffect::AddTypes { .. }]))
                // D-1765. Borrowed cards acquire their caster's all-zone
                // types when the proposed spell goes on the stack.
                || (st.object(card).owner != p && cards.includes_owned_spells(zones)))
            })
        })
    }) && crate::layers::chars_as(st, card, face).is_permanent_type()
}

/// CR 601.2a,b. The chosen face, controller and alternative cost
/// belong to the proposed spell. The real object is untouched.
pub(crate) fn spell_preview(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    alt: Option<AbilityId>,
) -> (GameState, ObjectId) {
    let mut preview = st.clone();
    let spell = crate::actions::move_object_face(&mut preview, card, Zone::Stack, Some(p), face);
    if let Some(ability) = alt {
        execute(
            &mut preview,
            GameAction::SetCastAlt {
                object: spell,
                ability,
            },
        );
    }
    (preview, spell)
}

/// CR 601.2a,f, 702.41a. Install the same affinity in the proposed
/// and actual stack state. A different permission grants nothing.
fn grant_exile_affinity(
    st: &mut GameState,
    p: PlayerId,
    spell: ObjectId,
    source: ObjectId,
    ability: AbilityId,
) {
    if let Some(index) = st.catalog.ability(ability).exile_affinity_grant() {
        execute(
            st,
            GameAction::GrantSpell {
                spell,
                source,
                controller: p,
                card: ability.card,
                until_end_of_turn: false,
                effects: alloc::vec![card_model::ContinuousEffect::GrantAbilities(alloc::vec![
                    index
                ])],
            },
        );
    }
}

/// CR 601.2a,c. A reduction depending on targets must have a
/// legal path with the spell actually on the stack. The caster's
/// hand, the graveyard and even the available targets can change.
fn projected_target_cast(
    st: &GameState,
    p: PlayerId,
    source: &CastSource,
    prop: &Proposal,
    tax: u32,
    alt: Option<AbilityId>,
    priority: Option<Permission>,
) -> Option<bool> {
    if let CastSource::Ability { ability, .. } = source {
        let projected = target_life::activation_price(st, p, *ability)?;
        let mut f = CastFrame::new(p, source.clone());
        f.discount = ActivationDiscount::best(st, p, source, 0)
            .amount
            .saturating_add(projected);
        f.target_life = Some(0);
        return Some(f.initial_price(st, prop));
    }
    source.spell()?;
    let (card, face) = spell_face(st, source);
    let def = st
        .catalog
        .get(st.catalog.face(st.object(card).visible_card(), face));
    let gift = def.gift().map(|(_, body)| body);
    let kicked = def.kicked_spell();
    let priced = target_life::applies(st, p, card, face, prop.body.as_ref(), gift.or(kicked));
    let harmonize = alt.is_some_and(|id| {
        matches!(
            super::altcost::alt_cost(st, id).kind,
            card_model::AltKind::Harmonize
        )
    });
    let payment = PaymentDiscount::for_card(def);
    let change = spell_type_changes(st, p, card, face);
    let offering = offering::Price::for_spell(st, def, alt);
    if !priced
        && !matches!(priority, Some(Permission::ExileAffinity { .. }))
        && offering.is_none()
        && !change
        && !harmonize
        && payment.is_none()
        && kicked.is_none()
        && !def
            .abilities
            .iter()
            .any(|a| matches!(a, AbilityDef::TargetReduction { .. }))
    {
        return None;
    }
    let (mut preview, spell) = spell_preview(st, p, card, face, alt);
    super::mana::grant_next_spell_abilities(&mut preview, p, spell);
    if let Some(Permission::ExileAffinity { source, ability }) = priority {
        if !chars(&preview, spell).is(CardType::Artifact) {
            return Some(false);
        }
        grant_exile_affinity(&mut preview, p, spell, source, ability);
    }
    let tax = if change {
        commander_price(st, p, card, face)
            .0
            .saturating_add(spell_taxes(&preview, p, spell, face))
            .saturating_add(priority.map_or(0, Permission::increase))
    } else {
        tax
    };
    let (base, variable) = reduction_plan(&preview, p, spell, face, alt);
    let mut priced_proposal = prop.clone();
    priced_proposal.reductions = variable;
    let prop = &priced_proposal;
    if priced || harmonize || kicked.is_some() || payment.is_some() || offering.is_some() {
        let mut f = CastFrame::new(p, CastSource::Card(spell));
        f.object = Some(spell);
        f.target_life = priced.then_some(0);
        f.tax = tax;
        f.alt = alt;
        f.retrace = prop.retrace;
        f.jump_start = prop.permission_discard == Some(PermissionDiscard::JumpStart);
        f.discard_instead = prop.permission_discard == Some(PermissionDiscard::InsteadOfMana);
        f.sacrifice_land = prop.sacrifice_land;
        f.any_type = prop.any_type;
        f.discount = base;
        if priced {
            f.discount = f
                .discount
                .saturating_add(crate::players::creature_discount(&preview, p));
        }
        if let Some(kind) = offering {
            f.must_offer = priority.is_some() && crate::players::needs_offering(st, p, card, face);
            let (optional, cards) = f.offering_options(&preview, prop, kind);
            return Some(optional || !cards.is_empty());
        }
        if let Some(discount) = payment {
            return Some(f.payment_prices(&preview, prop, discount).next().is_some());
        }
        if harmonize {
            return Some(!f.harmonize_options(&preview).is_empty());
        }
        return Some(
            f.initial_price(&preview, prop) || kicked.is_some_and(|b| {
                let SpellAdditions::Printed([cost], Some(card_model::OptionalCostKind::Kicker)) =
                    additions(st, source)
                else {
                    return false;
                };
                let mut branch = prop.clone().with_addition(cost);
                branch.body = Some(b.clone());
                f.initial_price(&preview, &branch)
            }) || gift.is_some_and(|b| {
                let mut promised = prop.clone();
                promised.body = Some(b.clone());
                f.initial_price(&preview, &promised)
            }),
        );
    }
    let source = CastSource::Card(spell);
    let legal = prop.body.as_ref().is_none_or(|b| {
        body_possible(
            &preview,
            b,
            p,
            Some(spell),
            None,
            None,
            prop.permission_min_x,
        )
    }) || gift_possible(&preview, p, &source, prop.permission_min_x);
    Some(legal && prop.can_begin(&preview, p, &source, tax, base))
}

/// CR 115.3. Every candidate in a fixed group may be included in
/// some valid set if the minimum can be met (checked by legal_modes).
/// A previously chosen nonmatching target cannot use up a matching one.
fn qualifying_target_available(
    st: &GameState,
    p: PlayerId,
    spell: ObjectId,
    filters: &[card_model::TargetFilter],
    valid: &card_model::TargetFilter,
) -> bool {
    filters.iter().any(|f| {
        candidates(st, f, p, Some(spell), None)
            .into_iter()
            .any(|t| crate::targeting::describes(st, valid, t, p, Some(spell), None))
    })
}

/// D-902, D-2132. At announcement the price is quoted at X = 0.
/// A discount can switch on or off at a threshold. A tax can
/// switch on, before reductions. Keep these adjustments separate.
#[derive(Clone)]
enum XChange {
    Reduction(core::ops::RangeInclusive<u32>, u32),
    Increase { from: u32, by: u32 },
}

#[derive(Clone, Default)]
struct XAdjustments(Vec<XChange>);

impl XAdjustments {
    fn discounts(&self) -> impl Iterator<Item = (&core::ops::RangeInclusive<u32>, u32)> + '_ {
        self.0.iter().filter_map(|change| match change {
            XChange::Reduction(range, by) => Some((range, *by)),
            XChange::Increase { .. } => None,
        })
    }

    fn tax_at(&self, tax: u32, x: u32) -> u32 {
        self.0.iter().fold(tax, |tax, change| match change {
            XChange::Increase { from, by } if x >= *from => tax.saturating_add(*by),
            _ => tax,
        })
    }

    fn at(&self, discount: u32, x: u32) -> u32 {
        let mut discount = discount;
        for (range, by) in self.discounts() {
            if range.contains(&0) && !range.contains(&x) {
                discount = discount.saturating_sub(by);
            }
        }
        for (range, by) in self.discounts() {
            if !range.contains(&0) && range.contains(&x) {
                discount = discount.saturating_add(by);
            }
        }
        discount
    }

    /// CR 106.6. A spending restriction can open a new payable
    /// interval without changing the price of the spell.
    fn spending_breaks(
        &mut self,
        c: &crate::layers::Characteristics,
        r: &card_model::ManaRestriction,
    ) {
        let base = c.mana_value_with_x(0);
        let xs = c.mana_value_with_x(1).saturating_sub(base);
        if xs > 0 {
            for n in r
                .spells
                .iter()
                .filter_map(|s| s.mana_value_min)
                .filter(|&n| n > base)
            {
                self.0
                    .push(XChange::Reduction((n - base).div_ceil(xs)..=u32::MAX, 0));
            }
        }
    }

    /// Between starts, a greater X cannot be cheaper. The next start
    /// can be payable even if a lower X is unaffordable.
    fn starts(&self) -> impl Iterator<Item = u32> + '_ {
        self.discounts()
            .map(|(range, _)| *range.start())
            .filter(|n| *n > 0)
    }
}

/// CR 601.2f: the generic mana cost reductions take off `card` as `p` casts it — from
/// permanents `p` controls ("Dragon spells you cast cost {1} less") and from the spell
/// itself ("this spell costs {1} less for each creature on the battlefield").
/// `face` is the face it is cast with (CR 712.8c).
fn cost_reduction(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    alt: Option<AbilityId>,
) -> u32 {
    reduction_plan(st, p, card, face, alt).0
}

fn reduction_plan(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    alt: Option<AbilityId>,
) -> (u32, XAdjustments) {
    reductions(st, p, card, face, alt, None).unwrap_or_else(|| {
        // CR 601.2a, f. Legality checks precede announcement. For a
        // conditional price, project the actual zone change in isolation
        // so even layered counts see the right hand and graveyard. Most
        // spells have no such rule and do not need a scratch state.
        let mut preview = st.clone();
        let spell =
            crate::actions::move_object_face(&mut preview, card, Zone::Stack, Some(p), face);
        if let Some(ability) = alt {
            execute(
                &mut preview,
                GameAction::SetCastAlt {
                    object: spell,
                    ability,
                },
            );
        }
        reductions(&preview, p, spell, face, alt, None).expect("announced spell")
    })
}

/// None if we must first see the state after moving the spell onto the stack.
fn reductions(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    alt: Option<AbilityId>,
    targets: Option<&[Target]>,
) -> Option<(u32, XAdjustments)> {
    let mut variable = XAdjustments::default();
    let announced = st.object(card).zone == Zone::Stack;
    let c = crate::layers::chars_as(st, card, face);
    if c.mana_value_with_x(1) > c.mana_value_with_x(0) {
        spell_tax_plan(st, p, card, face, Some(&mut variable));
    }
    let facts = crate::layers::Facts {
        id: card,
        controller: p,
        owner: st.object(card).owner,
        is_token: false,
        tapped: false,
        attacking: false,
        blocking: false,
        arrival: crate::layers::Arrival::of(st, st.object(card).arrived),
    };
    for r in &st.player(p).restricted_mana {
        variable.spending_breaks(&c, restriction(st, r));
    }
    let mut total = if c.has_subtype("Aura") {
        target_life::aura_discount(st, p, targets)
    } else {
        0
    };
    // CR 601.2f, 702.34a. This reduction belongs to the chosen
    // price. A different flashback ability does not inherit it.
    if alt.is_some_and(|id| {
        matches!(
            super::altcost::alt_cost(st, id).kind,
            card_model::AltKind::CommanderReducedFlashback
        )
    }) {
        total = total.saturating_add(crate::layers::count_amount(
            st,
            &card_model::Amount::GreatestCommanderInPlayOrCommand,
            card,
            p,
        ));
    }
    for &id in st.zones.battlefield.iter().chain(&st.zones.command) {
        let command = st.object(id).zone == Zone::Command;
        // CR 109.5, 113.6b, 601.2a. The proposed card
        // itself is no longer in the command zone.
        if command && (id == card || st.object(id).owner != p || st.object(id).emblem.is_some()) {
            continue;
        }
        let yours = command || controller_of(st, id) == p;
        // CLAUDE.md invariant 4: only abilities the permanent currently has.
        for (ability, a) in abilities(st, id) {
            if !command
                && yours
                && let AbilityDef::Mana { spend: Some(r), .. } = a
            {
                variable.spending_breaks(&c, r);
            }
            // CR 702.41a. Each instance is granted on the stack.
            // Project that zone change for the initial offer just as
            // for an affinity printed directly on the card.
            if !announced
                && !command
                && yours
                && matches!(a, AbilityDef::Static { .. })
                && a.affinity_grant(st.catalog.get(ability.card)).is_some()
            {
                return None;
            }
            let (spells, amount, condition) = match a {
                AbilityDef::CommandReduction { spells, amount } if yours => (spells, *amount, None),
                _ if command => continue,
                AbilityDef::ReduceByCommanderCasts(kind) if yours => {
                    if super::altcost::chosen(st, alt, *kind) {
                        total = total.saturating_add(crate::layers::count_amount(
                            st,
                            &card_model::Amount::CommanderCasts,
                            id,
                            p,
                        ));
                    }
                    continue;
                }
                AbilityDef::SharedExiledTypeReduction if yours => {
                    // D-1797. At 601.2f the proposed spell may have
                    // left exile or acquired different types on the stack.
                    if !announced {
                        return None;
                    }
                    let mut shared = Vec::new();
                    for exiled in st.linked_exile(id, ability.card) {
                        if st.object(exiled).face_down.is_some() {
                            continue;
                        }
                        let other = crate::layers::chars(st, exiled);
                        for &kind in &c.card_types {
                            if other.is(kind) && !shared.contains(&kind) {
                                shared.push(kind);
                            }
                        }
                    }
                    total = total.saturating_add(shared.len() as u32);
                    continue;
                }
                AbilityDef::ImprintReduction(amount) if yours => {
                    // CR 601.2f, 607.2a, 607.3. The spell has left its
                    // previous zone. Count this one rule once, regardless
                    // of how many matches there are among the linked cards.
                    if st.linked_exile(id, ability.card).any(|exiled| {
                        exiled != card && st.object(exiled).face_down.is_none() && {
                            let other = crate::layers::chars(st, exiled);
                            c.card_types.iter().any(|&kind| other.is(kind))
                        }
                    }) {
                        total = total.saturating_add(*amount);
                    }
                    continue;
                }
                AbilityDef::OriginReduction { origin, amount } if yours => {
                    if matches_origin(st, p, card, *origin) {
                        total = total.saturating_add(*amount);
                    }
                    continue;
                }
                AbilityDef::FirstInstantSorceryReduction { .. }
                    if yours
                        && !announced
                        && (c.is(CardType::Instant) || c.is(CardType::Sorcery)) =>
                {
                    return None;
                }
                AbilityDef::FirstSpellCounterReduction { spells, kind } if yours => {
                    // CR 601.2f. The cast that would earn new counters
                    // has not been recorded yet. Read this source now.
                    if st.player(p).cast_this_turn.iter().any(|l| {
                        crate::layers::cast_matches(st, l, core::slice::from_ref(spells), id, p)
                    }) {
                        continue;
                    }
                    (spells, st.object(id).counters_of(*kind), None)
                }
                AbilityDef::CountedReduction {
                    spells,
                    count,
                    your_turn,
                } if yours && (!*your_turn || st.turn.active == p) => {
                    // CR 601.2a, f (2026-11-06). Moving the spell to the
                    // stack can change the source's or its host's power
                    // (e.g. hand size). Project that move in the offer.
                    use card_model::Amount;
                    if !announced
                        && matches!(
                            **count,
                            Amount::Count(_) | Amount::SourcePower | Amount::TotalPower(_)
                        )
                    {
                        return None;
                    }
                    let amount = match **count {
                        // CR 107.1b. Negative power cannot raise the cost.
                        Amount::SourcePower => chars(st, id).power.unwrap_or(0).max(0) as u32,
                        _ => crate::layers::count_amount(st, count, id, p),
                    };
                    (spells, amount, None)
                }
                AbilityDef::CostReduction {
                    spells,
                    amount,
                    anyone,
                } if yours || *anyone => (spells, *amount, None),
                AbilityDef::ConditionalReduction {
                    spells: Some(spells),
                    amount,
                    only_if,
                } if yours => (spells, *amount, Some(only_if.as_ref())),
                _ => continue,
            };
            // CR 601.2b, f. A reduction for an alternative cost
            // checks this spell's choice, never how its source was cast.
            let condition = match condition {
                Some(card_model::Condition::CastFor(kind)) => {
                    if !super::altcost::chosen(st, alt, *kind) {
                        continue;
                    }
                    None
                }
                c => c,
            };
            if !announced && (condition.is_some() || spells.looks_at_pt()) {
                return None;
            }
            let mut filter = crate::chosen::bind_for(st, spells, id);
            let interval = if (filter.mana_value_min.is_some() || filter.mana_value_max.is_some())
                && c.stack_x.is_none()
                && c.mana_value_with_x(1) > c.mana_value()
            {
                let base = c.mana_value();
                let xs = c.mana_value_with_x(1) - base;
                let filter = filter.to_mut();
                let lower = filter
                    .mana_value_min
                    .take()
                    .unwrap_or(0)
                    .saturating_sub(base)
                    .div_ceil(xs);
                let upper = match filter.mana_value_max.take() {
                    Some(max) if max < base => continue,
                    Some(max) => (max - base) / xs,
                    None => u32::MAX,
                };
                if lower > upper {
                    continue;
                }
                Some(lower..=upper)
            } else {
                None
            };
            if !crate::layers::matches_parts(&filter, &c, facts, id, p)
                || !triggers::condition_holds(st, condition, p, id)
            {
                continue;
            }
            if let Some(range) = interval {
                let at_zero = range.contains(&0);
                if amount > 0 && (!at_zero || *range.end() < u32::MAX) {
                    variable.0.push(XChange::Reduction(range, amount));
                }
                if !at_zero {
                    continue;
                }
            }
            total = total.saturating_add(amount);
        }
    }
    // CR 611.2a,c. A resolved discount applies to the controller
    // of that effect, even if its source changed zones. The
    // measured amount is fixed at resolution, the spell is checked now.
    for (effect, _, a) in crate::effects::lasting_abilities(st) {
        if effect.controller != p {
            continue;
        }
        if a.resolved_life_discount()
            .is_some_and(|colors| colors.iter().any(|color| c.colors.contains(color)))
            || matches!(a,AbilityDef::OriginReductionX(origin) if matches_origin(st,p,card,*origin))
        {
            total = total.saturating_add(effect.fixed_count.unwrap_or(0));
        }
        if let AbilityDef::CostReduction {
            spells,
            amount,
            anyone: false,
        } = a
            && crate::layers::matches_parts(spells, &c, facts, effect.source, p)
        {
            total = total.saturating_add(*amount);
        }
    }
    for id in c.abilities {
        match st.catalog.ability(id) {
            AbilityDef::TargetReduction { valid, amount } => {
                if !announced {
                    return None;
                }
                let matches = match targets {
                    Some(chosen) => chosen
                        .iter()
                        .any(|&t| crate::targeting::describes(st, valid, t, p, Some(card), None)),
                    None => {
                        // Includes the single target of an Aura's enchant ability.
                        matches!(proposal(st,&CastSource::Card(card)).body,Some(Body::Effect(m))
                            if qualifying_target_available(st,p,card,&m.targets,valid))
                    }
                };
                if matches {
                    total = total.saturating_add(*amount);
                }
            }
            AbilityDef::OpposingLandReduction(kind) => {
                if !announced {
                    return None;
                }
                total = total.saturating_add(super::mana::opposing_lands_producing(st, p, *kind));
            }
            AbilityDef::SelfCostReduction(amount) => {
                // Announcing the spell cannot change the number
                // of players, so this discount is safe to preview.
                if !announced
                    && !matches!(
                        amount,
                        card_model::Amount::Fixed(_) | card_model::Amount::Players(_)
                    )
                {
                    return None;
                }
                total = total.saturating_add(crate::layers::count_amount(st, amount, card, p));
            }
            AbilityDef::ConditionalReduction {
                spells: None,
                amount,
                only_if,
            } => {
                if !announced {
                    return None;
                }
                if triggers::condition_holds(st, Some(only_if), p, card) {
                    total = total.saturating_add(*amount);
                }
            }
            _ => {}
        }
    }
    Some((total, variable))
}

/// CR 302.6 / 602.5a: can this permanent's `{T}` abilities be activated now?
pub(crate) fn can_tap_for_ability(
    st: &GameState,
    id: ObjectId,
    rules: &[crate::players::InForce<'_>],
) -> bool {
    !st.object(id).tapped && can_use_symbol(st, id, rules)
}

/// CR 302.6, 602.5a. Both symbols use the source's continuous
/// control test. Written tap and untap costs do not.
pub(super) fn can_use_symbol(
    st: &GameState,
    id: ObjectId,
    rules: &[crate::players::InForce<'_>],
) -> bool {
    let o = st.object(id);
    let c = chars(st, id);
    !c.is(CardType::Creature) || !o.summoning_sick || c.has(Keyword::Haste)
        // CR 609.4. Only for activation, including mana abilities.
        || rules.iter().any(|r| matches!(r.rule,
            card_model::PlayerRule::ActivateAsThoughHaste {other}
            if !other || r.source != id))
}

/// What mana is being spent on (CR 106.6: some mana can only be spent in certain ways).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Payee {
    /// A spell: the card being cast (in hand before it is announced, then on the stack).
    Spell(ObjectId),
    /// An activated ability of this permanent.
    Ability(ObjectId),
    /// A cost paid while something resolves (CR 118.12): neither casting a spell nor
    /// activating an ability, so mana restricted to those can't pay it.
    Cost,
    /// A spell about to be cast with this face up (CR 712.8c): the card in its zone.
    SpellFace(ObjectId, u8),
    /// D-512. A gained activation on a source with a
    /// spending permission for those activations.
    GainedAnyColor(ObjectId),
}

/// CR 106.6, 118.9, 601.2f. A payment restriction may concern
/// the chosen cost itself, independent of the spell or source.
#[derive(Clone, Copy)]
pub(crate) struct SpendOn {
    pub payee: Payee,
    /// Outer payment or a mana ability activated to help pay it.
    pub outer: bool,
    pub contains_x: bool,
    pub priced_x: Option<u32>,
    pub class_level_up: bool,
    pub equip: bool,
}

impl SpendOn {
    pub const FIXED: Self = Self {
        payee: Payee::Cost,
        outer: false,
        contains_x: false,
        priced_x: None,
        class_level_up: false,
        equip: false,
    };
}

pub(super) fn is_cast_or_activation(payee: Option<Payee>) -> bool {
    !matches!(payee, None | Some(Payee::Cost))
}

fn can_pay_price_life(st: &GameState, p: PlayerId, n: u32, payee: Option<Payee>) -> bool {
    n == 0
        || (crate::players::can_pay_life(st, p, n)
            && (!is_cast_or_activation(payee) || crate::players::allows_action_life(st, p, false)))
}

fn payee_of(source: &CastSource) -> Option<Payee> {
    match source {
        CastSource::Card(card) => Some(Payee::Spell(*card)),
        CastSource::Face { card, face } => Some(Payee::SpellFace(*card, *face)),
        CastSource::Ability { source, ability } if ability.gained_any_color => {
            Some(Payee::GainedAnyColor(*source))
        }
        CastSource::Ability { source, .. } => Some(Payee::Ability(*source)),
        CastSource::Trigger(_) => None,
        CastSource::Payment { .. } => Some(Payee::Cost),
    }
}

/// CR 116.2b. During the payment the special action is the next
/// continuation. A nested mana activation can still plan for that
/// same payment, with its cast frame suspended immediately above it.
fn paying_to_turn_face_up(st: &GameState, p: PlayerId) -> bool {
    let mut pending = st
        .frames
        .iter()
        .rev()
        .skip_while(|frame| matches!(frame, Frame::Mana(_)));
    match pending.next() {
        Some(Frame::TurnFaceUp { player, .. }) => *player == p,
        Some(Frame::Cast(cast)) if cast.player == p => matches!((&cast.source,pending.next()),
            (CastSource::Payment {source, resolving:None,..},Some(Frame::TurnFaceUp {object,player,..}))
                if source==object && *player==p),
        _ => false,
    }
}

/// CR 106.6: may mana restricted by `r` pay for `payee`, as `p` spends it?
pub(crate) fn may_spend(
    st: &GameState,
    p: PlayerId,
    r: &card_model::ManaRestriction,
    chosen: &[card_model::Chosen],
    payment: SpendOn,
) -> bool {
    // D-1230. These units are assigned to actual symbols separately.
    if r.cant_pay_generic {
        return false;
    }
    if r.cost_contains_x {
        return payment.contains_x;
    }
    let payee = payment.payee;
    // CR 111.10h: the cost of any activation, and payments during
    // resolution, are allowed regardless of the source's type or zone.
    if r.cant_cast_nonartifact
        && matches!(
            payee,
            Payee::Ability(_) | Payee::GainedAnyColor(_) | Payee::Cost
        )
    {
        return true;
    }
    // "A creature spell of the chosen type": the choice of the mana's source as it made
    // the mana (CR 607.2d); with none made (CR 607.5a) it allows nothing of that.
    // What the mana would pay for is gone (a mana ability sacrificed the source of the
    // ability being paid for): restricted mana isn't counted on (D-066, conservative).
    if let Payee::Spell(id)
    | Payee::Ability(id)
    | Payee::GainedAnyColor(id)
    | Payee::SpellFace(id, _) = payee
        && !st.objects.contains_key(&id)
    {
        return false;
    }
    match payee {
        Payee::Spell(card) | Payee::SpellFace(card, _) => {
            if let Some(origin) = r.cast_origin {
                return matches_origin(st, p, card, origin);
            }
            let mut c = match payee {
                Payee::SpellFace(_, face) => crate::layers::chars_as(st, card, face),
                _ => chars(st, card),
            };
            // CR 202.3e. During a preview the spell may not yet be
            // on the stack, or the value of X may still be undecided.
            c.stack_x = payment.priced_x.or(c.stack_x);
            if r.cant_cast_nonartifact {
                return c.is(CardType::Artifact);
            }
            // CR 106.6, 702.114a. Colorlessness alone is insufficient.
            if r.devoid && c.has(card_model::Keyword::Devoid) {
                return true;
            }
            // D-1537. The spell can have freerunning without
            // qualifying for or using that alternative price.
            if r.freerunning {
                let face = match payee {
                    Payee::SpellFace(_, face) => face,
                    _ => st.object(card).face,
                };
                if super::altcost::has_freerunning(st, p, card, face, &c.abilities) {
                    return true;
                }
            }
            let facts = crate::layers::Facts {
                id: card,
                controller: p,
                owner: st.object(card).owner,
                is_token: false,
                tapped: false,
                attacking: false,
                blocking: false,
                arrival: crate::layers::Arrival::of(st, st.object(card).arrived),
            };
            r.spells.iter().any(|s| {
                crate::layers::matches_parts(&crate::chosen::bind(s, chosen), &c, facts, card, p)
            })
        }
        Payee::Ability(source) | Payee::GainedAnyColor(source) => {
            if (r.class_level_up && payment.class_level_up) || (r.equip && payment.equip) {
                return true;
            }
            let c = chars(st, source);
            let fits = |s: &card_model::Selector| {
                let s = crate::chosen::bind(s, chosen);
                // Bound here: `matches` would take the choice of the ability's source.
                s.chosen.is_none()
                    && crate::layers::matches(st, &s, &c, st.object(source), source, p)
            };
            // "Abilities of Dragons": of Dragon permanents (CR 109.2); "of Dragon
            // sources": wherever the source is.
            (st.object(source).zone == Zone::Battlefield && r.abilities.iter().any(fits))
                || r.sources.iter().any(fits)
        }
        Payee::Cost => r.turn_face_up && payment.outer && paying_to_turn_face_up(st, p),
    }
}

/// What "the chosen type / color" of mana ability `ability`'s restriction is, as `source`
/// makes the mana (CR 607.2d): fixed with the mana, whatever becomes of the source.
/// (card-db refuses such a restriction on an ability that sacrifices its source.)
pub(crate) fn restriction_choice(
    st: &GameState,
    ability: card_model::AbilityId,
    source: ObjectId,
) -> Option<card_model::Chosen> {
    if ability.gained_from.is_some() {
        return None;
    }
    let AbilityDef::Mana {
        spend: Some(spend), ..
    } = st.catalog.ability(ability)
    else {
        return None;
    };
    let of = spend
        .spells
        .iter()
        .chain(&spend.abilities)
        .chain(&spend.sources)
        .find_map(|s| s.chosen)?;
    let want = match of {
        card_model::OfChosen::Type | card_model::OfChosen::NotType => {
            let o = st.objects.get(&source)?;
            if let Some(kind) = o.chosen(card_model::ChoiceOf::CardType(
                card_model::CardTypeChoices::ALL,
            )) {
                return Some(kind);
            }
            card_model::ChoiceOf::CreatureType
        }
        card_model::OfChosen::Color => card_model::ChoiceOf::Color,
    };
    st.objects.get(&source)?.chosen(want)
}

/// The restriction on a unit of restricted mana in a pool.
pub(super) fn restriction<'a>(
    st: &'a GameState,
    r: &crate::state::CarriedMana,
) -> &'a card_model::ManaRestriction {
    match st.catalog.ability(r.ability) {
        AbilityDef::Mana {
            spend: Some(spend), ..
        } => spend,
        other => other
            .persistent_mana()
            .and_then(|m| m.spend.as_ref())
            .expect("restricted carried mana"),
    }
}

/// The mana `p` could spend on `payee`: the unrestricted pool plus the restricted mana
/// that may pay for it (CR 106.6).
pub(crate) fn usable_pool(st: &GameState, p: PlayerId, payee: Option<SpendOn>) -> ManaPool {
    let mut pool = st.player(p).mana_pool;
    if let Some(payee) = payee {
        for r in &st.player(p).restricted_mana {
            if may_spend(st, p, restriction(st, r), r.chosen.as_slice(), payee) {
                pool.add(r.mana, r.amount);
            }
        }
    }
    pool
}

/// D-1230. These units cannot be counted in a general usable pool.
pub(super) fn nongeneric_pool(st: &GameState, p: PlayerId) -> ManaPool {
    let mut pool = ManaPool::default();
    for unit in &st.player(p).restricted_mana {
        if restriction(st, unit).cant_pay_generic {
            pool.add(unit.mana, unit.amount);
        }
    }
    pool
}

/// CR 609.4b. Use the exact symbol first. Excess units may only
/// pay symbols the conversion made flexible. Return how many did.
fn credit_symbol(price: &mut ManaRequirement, mana: ManaType, n: u32) -> u32 {
    let fixed = &mut price.specific[mana.index()];
    let matched = (*fixed).min(n);
    *fixed -= matched;
    price.generic -= n - matched;
    n - matched
}

/// The least mana still needed after using the available restricted
/// units. The original generic amount remains a hard lower bound.
fn after_symbols(mut price: ManaRequirement, generic: u32, units: &ManaPool) -> ManaRequirement {
    for t in ManaType::ALL {
        let n = units.amounts[t.index()]
            .min(price.specific[t.index()].saturating_add(price.generic - generic));
        credit_symbol(&mut price, t, n);
    }
    price
}

/// D-1230. Credit the later groups first to find how much this
/// one must supply. Any count up to its available slots works.
fn symbol_range(
    price: ManaRequirement,
    generic: u32,
    later: &ManaPool,
    ordinary: &ManaPool,
    t: ManaType,
    amount: u32,
) -> (u32, u32) {
    let j = t.index();
    let without = after_symbols(price, generic, later);
    let min = without
        .total()
        .saturating_sub(ordinary.total())
        .max(without.specific[j].saturating_sub(ordinary.amounts[j]));
    let max = amount.min(price.specific[j].saturating_add(price.generic - generic));
    debug_assert!(min <= max);
    (min, max)
}

/// CR 903.4: the colors of mana "in your commander's color identity", as a mask. Empty
/// without a commander (CR 903.4f: the ability then adds nothing).
pub(crate) fn identity_mask(st: &GameState, p: PlayerId) -> ManaMask {
    let mut mask = 0;
    for (owner, instance) in &st.commanders {
        if *owner != p {
            continue;
        }
        // CR 903.4a: the identity established for the card as the game began.
        if let Some(&card) = st.commander_cards.get(instance) {
            for c in card_model::color_identity(st.catalog.get(card)) {
                mask |= 1 << ManaType::from_color(c).index();
            }
        }
    }
    mask
}

/// CR 602.2b, 601.2f, 118.12. Calculate before activating mana
/// abilities, or when an offer to pay is made during resolution.
/// A commander with no colors gives zero. Without a commander the
/// identity price cannot be determined (Commander Legends rulings).
pub(super) fn calculated_life(
    st: &GameState,
    p: PlayerId,
    source: ObjectId,
    price: card_model::LifePrice,
) -> Option<u32> {
    use card_model::LifePrice;
    let n = match price {
        LifePrice::CommanderColors => {
            if st.config.format != crate::Format::Commander
                || !st.commanders.iter().any(|(owner, _)| *owner == p)
            {
                return None;
            }
            identity_mask(st, p).count_ones()
        }
        LifePrice::HalfRoundedUp => (st.player(p).life.max(0) as u32).div_ceil(2),
        LifePrice::PerCounter { kind, each } => {
            st.object(source).counters_of(kind).checked_mul(each)?
        }
    };
    (n <= i32::MAX as u32).then_some(n)
}

/// What paying for `source` asks (CR 601.2f–h), for the planner (`frames::mana`).
fn goal(
    st: &GameState,
    source: &CastSource,
    prop: &Proposal,
    payee: Option<Payee>,
    req: &ManaRequirement,
    x: u32,
) -> PayGoal {
    let (mut tap_pays, delve) = mana_payments(st, payee);
    tap_pays.waterbend = prop.extra.waterbend;
    if tap_pays.waterbend {
        // CR 701.67b. The cap is the printed component only.
        // The whole cost may also include taxes or splice payments.
        let changes = match payee {
            Some(Payee::Spell(card)) => additions(st, &CastSource::Card(card)),
            Some(Payee::SpellFace(card, face)) => additions(st, &CastSource::Face { card, face }),
            _ => SpellAdditions::Printed(&[], None),
        };
        let cost = match changes {
            SpellAdditions::Printed([cost, ..], _) => cost,
            _ => &prop.extra,
        };
        // D-1467, D-1598. Count only the waterbend component
        // even during preview, before X exists on the stack.
        tap_pays.waterbend_limit = cost
            .mana
            .as_ref()
            .and_then(|m| core::num::NonZeroU32::new(if m.has_x() { x } else { m.mana_value() }));
        tap_pays.waterbend = tap_pays.waterbend_limit.is_some();
    }
    let fixed = source.spell().is_some() || prop.extra.discard_self;
    let from_hand = st
        .objects
        .get(&cost_source(source))
        .is_some_and(|o| o.zone == Zone::Hand);
    let chosen = prop
        .extra
        .discard
        .as_ref()
        .or(prop.extra.exile_from_hand.as_ref())
        .or(prop.extra.reveal_from_hand.as_deref());
    PayGoal {
        req: *req,
        // CR 601.2g–h, 701.3. Both the host and the Equipment
        // must survive the mana abilities used to pay.
        attached_host: if prop.extra.unattach_self || prop.extra.sacrifice_grantor {
            equipment_for_cost(source)
                .and_then(|id| st.objects.get(&id))
                .and_then(|o| o.attached_to)
        } else {
            None
        },
        hand: ((fixed && from_hand)
            || chosen.is_some()
            || prop.retrace
            || prop.permission_discard.is_some())
        .then(|| {
            Box::new(super::mana::HandCost {
                reveal: prop
                    .extra
                    .reveal_from_hand
                    .as_ref()
                    .and_then(|_| payee_object(payee))
                    .and_then(|id| st.stack_object(id))
                    .and_then(|s| s.revealed_payment.as_ref())
                    .map(|c| c.card),
                reserve_source: fixed,
                exclude_source: fixed || prop.extra.exile_from_hand.is_some(),
                chosen: chosen.cloned(),
                retrace: prop.retrace,
                extra_discard: prop.permission_discard.is_some() || prop.extra.discard_another,
            })
        }),
        energy: core::num::NonZeroU32::new(prop.extra.energy),
        // CR 601.2g–h. Both the fixed removal and the chosen
        // payment must survive the intervening mana abilities.
        single_holder: prop.extra.removes_x_from_one(),
        remove_any: prop.extra.remove_any.clone().or_else(|| {
            prop.extra.remove_counters.map(|(kind, count)| {
                Box::new(card_model::CounterCost {
                    kind: Some(kind),
                    count,
                    permanents: None,
                })
            })
        }),
        payee,
        contains_x: prop.cost.as_ref().is_some_and(ManaCost::has_x),
        priced_x: prop.priced_x,
        class_level_up: prop.gains_class_level(),
        equip: prop.equip,
        tap: prop.tap,
        // CR 601.2g–h: a permanent to exile or return must survive mana
        // abilities just like a sacrifice. Only one chosen set (card-db).
        sacrifice: prop.sacrifice.or_else(|| {
            if prop.extra.unattach_self {
                equipment_for_cost(source)
            } else {
                // CR 601.2g–h. The number still on this permanent
                // is read after producing mana, so preserve the
                // source without reserving a fixed number of counters.
                (prop.extra.exiles_or_returns_source() || prop.extra.remove_all_counters.is_some())
                    .then_some(cost_source(source))
            }
        }),
        sac: prop
            .extra
            .sacrifice
            .clone()
            // D-1005. A tapped return is reserved by the planner's
            // tapped-permanent check, including potential mana taps.
            .or_else(|| {
                prop.extra
                    .return_to_hand
                    .as_ref()
                    .filter(|_| !prop.returns_tapped())
                    .cloned()
            })
            .or_else(|| prop.extra.exile_permanents.clone())
            .or_else(|| prop.extra.craft_materials().cloned())
            .or_else(|| prop.extra.forage.then(forage_food)),
        sac_source: cost_source(source),
        distinct_sacrifice_names: prop.extra.distinct_sacrifice_names,
        non_sacrifice_choice: prop.extra.return_to_hand.is_some()
            || prop.extra.exile_permanents.is_some()
            || prop.extra.craft_materials().is_some(),
        additional_sacrifice: prop.additional_sacrifice(),
        casualties: prop.casualties,
        untap: prop.reserve_tapped(),
        blight: prop.extra.blight.is_some() || prop.extra.blights_x(),
        behold_exile: prop.extra.behold_exile,
        choose_permanent: prop.extra.choose_permanent,
        life: prop.extra.life,
        spend_chosen: prop.extra.spend_chosen || prop.extra.spend_x_color.is_some(),
        any_type: prop.any_type,
        tap_cost: prop.extra.tap_others.clone(),
        tap_pays,
        // D-1738. A later minimum can introduce the first generic
        // unit. The planner limits delve to the final generic amount.
        delve,
        escape: core::num::NonZeroU32::new(if prop.extra.forage {
            3
        } else {
            prop.extra
                .craft_materials()
                .map_or_else(|| prop.escape_reserve(), |ch| ch.count)
        }),
        evidence: prop.extra.evidence(),
        historic_minimum: prop.extra.historic_minimum(),
        craft: prop.extra.craft_materials().is_some(),
        forage: prop.extra.forage,
    }
}

/// CR 702.51, 702.66, 702.126: other ways to pay mana for this spell.
fn mana_payments(st: &GameState, payee: Option<Payee>) -> (super::mana::TapPays, bool) {
    let spell = match payee {
        Some(Payee::Spell(card)) => Some((card, None)),
        Some(Payee::SpellFace(card, face)) => Some((card, Some(face))),
        _ => None,
    };
    let Some((card, face)) = spell else {
        return Default::default();
    };
    let c = match face {
        Some(face) => crate::layers::chars_as(st, card, face),
        None => chars(st, card),
    };
    (
        super::mana::TapPays {
            creatures: c.has(Keyword::Convoke),
            artifacts: c.has(Keyword::Improvise),
            ..Default::default()
        },
        c.has(Keyword::Delve),
    )
}

/// CR 601.2a, 702.66a: before announcement exclude the card being
/// cast. During payment use the same test against the live graveyard.
pub(super) fn graveyard_cost_cards(
    st: &GameState,
    p: PlayerId,
    payee: Option<Payee>,
) -> Vec<ObjectId> {
    let spell = match payee {
        Some(Payee::Spell(id) | Payee::SpellFace(id, _)) => Some(id),
        _ => None,
    };
    st.zones
        .list(Zone::Graveyard, p)
        .iter()
        .copied()
        .filter(|&id| {
            let o = st.object(id);
            Some(id) != spell && !o.is_token && !o.spell_copy
        })
        .collect()
}

/// Can `p` pay the mana `req` for `source` (with what is in their pool and the mana
/// abilities they could activate), and still pay the rest of its cost?
fn feasible(
    st: &GameState,
    p: PlayerId,
    source: &CastSource,
    prop: &Proposal,
    x: u32,
    req: &ManaRequirement,
    floor: bool,
) -> bool {
    let g = goal(st, source, prop, payee_of(source), req, x);
    can_finish(
        st,
        p,
        &g,
        &phyrexian_groups(prop.cost.as_ref()),
        floor,
        &[],
        prop.activations,
    )
}

/// CR 107.4f, 601.2b. Announcing the mana/life split for equal symbols
/// once avoids giving a player several ways to choose the same payment.
fn phyrexian_groups(cost: Option<&ManaCost>) -> Vec<(card_model::Color, u32)> {
    let Some(cost) = cost.filter(|m| m.has_phyrexian()) else {
        return Vec::new();
    };
    card_model::Color::ALL
        .into_iter()
        .filter_map(|color| {
            let n = cost
                .symbols
                .iter()
                .filter(|&&sym| sym == card_model::ManaSymbol::Phyrexian(color))
                .count();
            (n != 0).then_some((color, n as u32))
        })
        .collect()
}

fn splits((color, count): (card_model::Color, u32)) -> impl Iterator<Item = PhyrexianChoice> {
    (0..=count).map(move |n| PhyrexianChoice {
        color,
        mana: count - n,
        life: 2 * n,
    })
}

fn with_split(g: &PayGoal, choice: PhyrexianChoice) -> PayGoal {
    let mut next = g.clone();
    choice.announce(&mut next.req);
    next.life = next.life.saturating_add(choice.life);
    next
}

/// CR 118.3, 119.4. The same check handles the initial offer, X and every
/// announcement. Each of at most five remaining colors can be split. Ask
/// the planner about the *whole* goal including mana sources that cost life.
fn can_finish(
    st: &GameState,
    p: PlayerId,
    g: &PayGoal,
    groups: &[(card_model::Color, u32)],
    floor: bool,
    announced: &[(card_model::Color, u32)],
    activations: ManaActivations,
) -> bool {
    if g.life > i32::MAX as u32 || !can_pay_price_life(st, p, g.life, g.payee) {
        return false;
    }
    match groups.split_first() {
        // CR 601.2b,f. Paying life for the last Phyrexian
        // symbol may leave one generic mana still to pay.
        None if floor && g.req.total() == 0 => {
            let mut left = g.clone();
            left.req.generic = 1;
            activations.feasible(st, p, &left)
        }
        None => {
            ColorReductions::for_spell(st, p, g.payee, announced).feasible(st, p, g, activations)
        }
        Some((&group, rest)) => splits(group).any(|choice| {
            can_finish(
                st,
                p,
                &with_split(g, choice),
                rest,
                floor,
                announced,
                activations,
            )
        }),
    }
}

/// CR 118.3: can `p` pay `cost` right now — for an ability of `source` that is resolving?
/// (`{T}` and "sacrifice this" need the source to be theirs and able.)
pub(crate) fn can_pay(st: &GameState, p: PlayerId, source: ObjectId, cost: &Cost) -> bool {
    can_pay_x(st, p, source, cost, 0)
}

/// CR 107.3f. The value may be set by an earlier instruction.
/// Keep the symbol itself in the quoted cost until payment.
pub(super) fn can_pay_x(
    st: &GameState,
    p: PlayerId,
    source: ObjectId,
    cost: &Cost,
    x: u32,
) -> bool {
    // CR 118.3, 400.7. A copied trigger may have another controller.
    // Only the same card in the payer's graveyard can fund this payment.
    if cost.exile_self {
        return st
            .objects
            .get(&source)
            .is_some_and(|o| o.zone == Zone::Graveyard && o.owner == p);
    }
    // A death trigger supplied the exact object id, even if its owner and
    // controller differed. A second zone change ends the link (CR 603.6c).
    if cost.exiles_dying_source() {
        return st
            .objects
            .get(&source)
            .is_some_and(|o| o.zone == Zone::Graveyard);
    }
    let own = st
        .objects
        .get(&source)
        .is_some_and(|o| o.zone == Zone::Battlefield && controller_of(st, source) == p);
    if (cost.tap || cost.sacrifice_self || cost.exiles_or_returns_source()) && !own {
        return false;
    }
    if cost.tap && !can_tap_for_ability(st, source, &[]) {
        return false;
    }
    let src = CastSource::Payment {
        resolving: None,
        source,
        cost: Box::new(cost.clone()),
    };
    let prop = proposal(st, &src);
    extra_payable(st, p, &src, &prop)
        && feasible(st, p, &src, &prop, x, &total(&prop.cost, x, 0, 0), false)
}

/// CR 601.2c (2026-11-06). With distinct targets and two different
/// filters, a unique legal second target must be reserved for that slot.
fn reserve_partner(
    st: &GameState,
    pair: Option<card_model::TargetRelation>,
    first: &mut Vec<Target>,
    second: &[Target],
) {
    if let Some(pair) = pair {
        first.retain(|&a| {
            second
                .iter()
                .any(|&b| crate::targeting::paired(st, pair, a, b, None))
        });
        return;
    }
    match second {
        [] => first.clear(),
        [only] => first.retain(|t| t != only),
        _ => {}
    }
}

/// Mode indices whose every target slot has at least one legal choice (CR 700.2a).
fn legal_modes(
    st: &GameState,
    body: &Body,
    p: PlayerId,
    this: Option<ObjectId>,
    source: Option<ObjectId>,
    key: Option<(ObjectId, AbilityId)>,
    minimum_x: u32,
) -> Vec<u8> {
    let history = body.restriction().map(|rule| match rule {
        card_model::ModeRestriction::ThisTurn => &st.modes_this_turn,
        card_model::ModeRestriction::ThisGame => &st.modes_this_game,
    });
    body.modes()
        .iter()
        .enumerate()
        .filter(|(i, _)| match history {
            None => true,
            Some(used) => key.is_some_and(|(id, ability)| {
                !used.contains(&(id, st.catalog.printed_ability(ability), *i as u8))
            }),
        })
        .filter(|(_, m)| {
            m.targets.iter().enumerate().all(|(i, f)| {
                match m.group_of(i) {
                    None => !target_life::before_x(st, f, p, this, source).is_empty(),
                    // CR 115.3: a group needs `min` different targets (checked once).
                    Some(g) if i == g.first as usize => {
                        let mut legal = target_life::before_x(st, f, p, this, source);
                        if let Some(partner) = m.distinct_partner(i) {
                            reserve_partner(
                                st,
                                g.pair,
                                &mut legal,
                                &target_life::before_x(st, partner, p, this, source),
                            );
                            return !legal.is_empty();
                        }
                        if let Some(bound) = g.variable
                            && bound.per_seat() == Some(true)
                        {
                            return st
                                .players
                                .iter()
                                .filter(|other| {
                                    !other.has_lost
                                        && (other.id != p
                                            || bound == card_model::VariableTargets::EachPlayer)
                                })
                                .all(|other| {
                                    legal.iter().any(|&t| {
                                        crate::targeting::for_seat(st, t, other.id.index())
                                    })
                                });
                        }
                        if let Some(pair) = g.pair {
                            crate::targeting::pair_candidates(st, pair, &mut legal, &[]);
                        }
                        if g.one_graveyard {
                            crate::targeting::one_graveyard(st, &mut legal, &[], g.min as usize);
                        }
                        if g.variable == Some(card_model::VariableTargets::ExactlyX)
                            && this.is_some_and(|id| {
                                st.objects.get(&id).is_some_and(|o| {
                                    crate::players::x_requirements(st, p, id, o.face)
                                        .next(minimum_x)
                                        as usize
                                        > legal.len()
                                })
                            })
                        {
                            return false;
                        }
                        legal.len() >= g.min as usize
                    }
                    Some(_) => true,
                }
            })
        })
        .map(|(i, _)| i as u8)
        .collect()
}

/// Can the body be put on the stack with legal targets? `this`: the spell itself — once cast
/// it is on the stack and can't target itself (CR 115.5, 601.2c): a card in a graveyard cast
/// from there (flashback) is no target for "target card from a graveyard".
fn body_possible(
    st: &GameState,
    body: &Body,
    p: PlayerId,
    this: Option<ObjectId>,
    source: Option<ObjectId>,
    key: Option<(ObjectId, AbilityId)>,
    minimum_x: u32,
) -> bool {
    let n = legal_modes(st, body, p, this, source, key, minimum_x).len();
    match body {
        Body::Effect(_) => n == 1,
        Body::RandomMode(_) | Body::DistinctOpponentModes(_) => n != 0,
        Body::Fused(_) | Body::Simultaneous(_) => n == 2,
        // An optional trigger can always decline and be removed.
        Body::OptionalPlayerPair(_) => true,
        Body::Modal { min: 0, .. } => true,
        Body::Modal { repeat: true, .. } => n != 0,
        Body::Modal { min, .. } => n >= *min as usize,
    }
}

/// CR 702.174a. A spell legal only with a promise can still be cast.
fn gift_possible(st: &GameState, p: PlayerId, source: &CastSource, minimum_x: u32) -> bool {
    matches!(source,CastSource::Card(card)
        if st.card_def(*card).gift().is_some_and(|(_,b)| body_possible(st,b,p,Some(*card),None,None,minimum_x))
            && !st.opponents(p).is_empty())
}

/// CR 117.1a / 307.1: sorcery timing.
pub(crate) fn sorcery_timing(st: &GameState, p: PlayerId) -> bool {
    st.turn.active == p && st.turn.step.is_main_phase() && st.stack.is_empty()
}

/// CR 709.3, 702.102a. An ordinary split card can never be
/// announced using its combined characteristics. A spell cast
/// during resolution has the same hand requirement for fuse.
fn combined_cast_allowed(st: &GameState, card: ObjectId, p: PlayerId) -> bool {
    let o = st.object(card);
    let def = st.catalog.get(o.visible_card());
    !def.layout.cast_by_faces_only() || (o.zone == Zone::Hand && o.owner == p && def.has_fuse())
}

/// Other faces that may be proposed, subject to permissions and
/// prices. Disturb separately grants its graveyard permission.
pub(crate) fn castable_faces(st: &GameState, card: ObjectId) -> Vec<u8> {
    let def = st.catalog.get(st.object(card).card);
    match def.layout {
        // CR 702.162a. A back-face spell requires its special price.
        card_model::Layout::Transform if def.abilities.iter().any(|a|
            matches!(a,AbilityDef::AlternativeCost(cost) if cost.kind==card_model::AltKind::MoreThanMeetsTheEye)
        ) => vec![1],
        // CR 719.3. Choose the inset before determining cast legality
        // and payment. It can also be used with an alternative cost.
        card_model::Layout::Prototype=>vec![1],
        // CR 712.8b; CR 709.3: a split card is cast as one of its halves.
        card_model::Layout::Modal | card_model::Layout::Split => {
            (1..=def.faces.len() as u8).collect()
        }
        // CR 716.3, 721.3: as an Adventure or an Omen. (Not from exile after an Adventure,
        // CR 716.3d: `players::may_play_face` lets that card be played only as itself.)
        card_model::Layout::Adventure | card_model::Layout::Omen => alloc::vec![1],
        _ => Vec::new(),
    }
}

/// CR 712.8a–d. A nonmodal back face and the explicit permission
/// to cast transformed or converted are inseparable. In particular
/// another alternative price, even a free cast, can't use that face.
fn legal_spell_face(st: &GameState, card: ObjectId, face: u8, alt: Option<AbilityId>) -> bool {
    let nonmodal = st.catalog.get(st.object(card).card).layout == card_model::Layout::Transform;
    if alt.is_some_and(|id| {
        matches!(
            super::altcost::alt_cost(st, id).kind,
            card_model::AltKind::Disturb | card_model::AltKind::MoreThanMeetsTheEye
        )
    }) {
        return face == 1 && nonmodal;
    }
    face == 0 || (!nonmodal && castable_faces(st, card).contains(&face))
}

/// CR 708.4. Check the ability on the actual card, then evaluate
/// the proposed spell. Reuse all ordinary timing, permission, cost
/// reduction, restricted mana and payment logic on that projection.
pub(crate) fn face_down_preview(
    st: &GameState,
    card: ObjectId,
) -> Option<(card_model::FaceDown, GameState)> {
    if !st.objects.contains_key(&card)
        || !st
            .card_def(card)
            .abilities
            .iter()
            .any(|a| matches!(a, AbilityDef::TurnUp { .. } | AbilityDef::MorphSacrifice(_)))
    {
        return None;
    }
    let how = abilities(st, card).into_iter().find_map(|(_, a)| match a {
        AbilityDef::TurnUp { kind, .. } => kind.face_down(),
        AbilityDef::MorphSacrifice(_) => Some(card_model::FaceDown::Morph),
        _ => None,
    })?;
    let mut preview = st.clone();
    execute(&mut preview, GameAction::FaceDown { object: card, how });
    Some((how, preview))
}

/// Whether `p` may begin casting/activating `source` now and could complete it (D-019).
pub(crate) fn can_begin(st: &GameState, p: PlayerId, source: CastSource) -> bool {
    can_begin_with(st, p, source, None)
}

/// [`can_begin`], casting the card with the alternative cost `alt` (CR 601.2b, 118.9).
pub(crate) fn can_begin_with(
    st: &GameState,
    p: PlayerId,
    source: CastSource,
    alt: Option<AbilityId>,
) -> bool {
    can_begin_route(st, p, source, alt, Permission::Normal)
}

/// D-377, D-412. For special permissions the priority menu
/// has checked the proposed face and zone. A permission can
/// impose its own additional payment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Permission {
    Normal,
    Retrace,
    JumpStart,
    ZoneAllowance,
    TopNoncreatureAsFlash,
    ZoneLimited(u32),
    ZoneMinimum(u32),
    ZoneAnyType,
    SacrificeLand,
    FirstEquip,
    AlternateActivation,
    PaidGraveyard(AbilityId),
    ZoneIncrease(u32),
    ZonePayment(card_model::ZoneSpell),
    ExileAffinity {
        source: ObjectId,
        ability: AbilityId,
    },
}

impl Permission {
    fn increase(self) -> u32 {
        match self {
            Self::ZoneIncrease(more) => more,
            _ => 0,
        }
    }
}

/// CR 601.2f. The same cost for preview and for the actual cast.
pub(super) fn graveyard_price(st: &GameState, permission: AbilityId) -> Cost {
    match st.catalog.ability(permission) {
        AbilityDef::GraveyardCounterCost(pay) => Cost {
            remove_any: Some(Box::new(pay.clone())),
            ..Default::default()
        },
        AbilityDef::GraveyardLifeDiscard { life } => Cost::life_and_discard(*life),
        _ => unreachable!("expected a priced graveyard permission"),
    }
}

/// CR 702.103d. Project the Aura before checking permission, timing,
/// restrictions, reductions, mana sources and legal targets. Keep
/// the original zone, e.g. for permission to play the top card.
pub(super) fn bestow_preview(
    st: &GameState,
    card: ObjectId,
    alt: Option<AbilityId>,
) -> Option<GameState> {
    super::altcost::bestow(st, alt)?;
    let mut state = st.clone();
    execute(
        &mut state,
        GameAction::SetCastAlt {
            object: card,
            ability: alt?,
        },
    );
    Some(state)
}

pub(super) fn can_begin_route(
    st: &GameState,
    p: PlayerId,
    source: CastSource,
    alt: Option<AbilityId>,
    permission: Permission,
) -> bool {
    let free_equip = permission == Permission::FirstEquip;
    if free_equip && !matches!(source, CastSource::Ability { .. }) {
        return false;
    }
    let preview = source
        .spell()
        .and_then(|card| bestow_preview(st, card, alt));
    let st = preview.as_ref().unwrap_or(st);
    match &source {
        CastSource::Card(_) | CastSource::Face { .. } => {
            let (card, face) = spell_face(st, &source);
            let o = st.object(card);
            // From your hand, or your commander from the command zone (CR 903.8), or from
            // where a rule lets you (CR 601.3: "you may cast … from your graveyard") — the
            // rule judged by the face being cast (CR 712.8c) — or a card you sent on an
            // Adventure (CR 716.3d).
            let mut from_ok = permission != Permission::Normal
                || (o.owner == p && o.zone == Zone::Command && st.is_commander(card))
                || crate::players::may_play_face(st, p, card, face);
            // CR 601.2b, 118.9: an alternative cost of the face being cast; flashback is
            // its own permission to cast from the graveyard (CR 702.34a).
            if let Some(alt) = alt {
                from_ok = super::altcost::may_begin(st, p, card, face, alt, from_ok);
            }
            if !legal_spell_face(st, card, face, alt) {
                return false;
            }
            if face == 0 && !combined_cast_allowed(st, card, p) {
                return false;
            }
            // CR 712.8c: only the face it would have up on the stack is evaluated.
            let c = crate::layers::chars_as(st, card, face);
            // CR 702.34a. A card can have gained flashback as an
            // instant or sorcery, yet have a different permanent face.
            if alt.is_some_and(|id| {
                matches!(
                    super::altcost::alt_cost(st, id).kind,
                    card_model::AltKind::Flashback | card_model::AltKind::CommanderReducedFlashback
                )
            }) && !c.is(CardType::Instant)
                && !c.is(CardType::Sorcery)
            {
                return false;
            }
            // CR 118.6, 118.9, 708.4. A missing mana cost cannot be paid.
            // A face-down cast has its own {3} alternative cost.
            if !from_ok
                || c.is(CardType::Land)
                || (alt.is_none_or(|a| super::altcost::alt_cost(st, a).own_mana)
                    && o.face_down.is_none()
                    && c.mana_cost.is_none())
            {
                return false;
            }
            // CR 117.1a, 702.8a, 601.3 (D-109): its timing — flash, or a rule that lets it be
            // cast as though it had flash — and no rule forbidding it.
            if permission == Permission::TopNoncreatureAsFlash {
                if !crate::players::may_cast_top_noncreature_as_flash(st, p, card, face) {
                    return false;
                }
            } else if !crate::players::may_begin_to_cast(
                st,
                p,
                card,
                face,
                if super::altcost::sneak(st, alt) {
                    crate::players::CastTime::Sneak
                } else {
                    crate::players::CastTime::Priority
                },
            ) {
                return false;
            }
        }
        CastSource::Trigger(_) | CastSource::Payment { .. } => return false,
        CastSource::Ability { source, ability } => {
            let (source, ability) = (*source, *ability);
            let o = st.object(source);
            // CLAUDE.md invariant 4: only abilities the object currently has.
            let Some((
                _,
                AbilityDef::Activated {
                    cost,
                    timing,
                    only_if,
                    from,
                    limit,
                    equip,
                    ..
                },
            )) = abilities(st, source)
                .into_iter()
                .find(|(i, _)| *i == ability)
            else {
                return false;
            };
            // CR 118.6. A missing mana cost cannot be paid. An
            // explicit zero cost uses the normal activation path.
            if st.catalog.ability(ability).embalm_at_mana_cost()
                && chars(st, source).mana_cost.is_none()
            {
                return false;
            }
            // CR 602.5b (D-119): "activate only once each turn" — not once it is used up.
            if !within_limit(st, source, ability, *limit) {
                return false;
            }
            // CR 113.6: the zone the ability works from. Off the battlefield a card is
            // its owner's to use.
            let here = match from {
                card_model::ActivationZone::Battlefield => {
                    o.zone == Zone::Battlefield
                        && match timing {
                            Timing::AnyPlayer => true,
                            Timing::OpponentSorcery => controller_of(st, source) != p,
                            _ => controller_of(st, source) == p,
                        }
                }
                card_model::ActivationZone::Hand => o.zone == Zone::Hand && o.owner == p,
                card_model::ActivationZone::Command => {
                    // CR 114.4. Only the granted abilities of this emblem,
                    // or the printed command-zone ability of this card.
                    o.zone == Zone::Command && o.owner == p && o.emblem.is_some() == ability.granted
                }
                card_model::ActivationZone::HandOrCommand => {
                    matches!(o.zone, Zone::Hand | Zone::Command)
                        && o.owner == p
                        && o.emblem.is_none()
                }
                card_model::ActivationZone::Graveyard => o.zone == Zone::Graveyard && o.owner == p,
            };
            if !here {
                return false;
            }
            // CR 602.5 (D-109): no rule forbids it.
            let kind = if *timing == Timing::Loyalty {
                crate::players::ActivationKind::Loyalty
            } else {
                crate::players::ActivationKind::Other
            };
            let rules = crate::players::activation_rules(st, p);
            if crate::players::forbids_activation(st, &rules, source, kind) {
                return false;
            }
            // "Activate only if …" (CR 602.5b).
            if !triggers::condition_holds(st, only_if.as_ref(), p, source) {
                return false;
            }
            if !crate::players::within_restriction(st, p, *timing) {
                return false;
            }
            if free_equip && (!*equip || !crate::players::first_equip(st, p)) {
                return false;
            }
            if matches!(timing, Timing::Sorcery | Timing::OpponentSorcery)
                && !sorcery_timing(st, p)
                && !(*equip && crate::players::equip_instant(st, p))
            {
                return false;
            }
            // CR 606.3. Check timing and the per-object limit independently.
            if *timing == Timing::Loyalty
                && (crate::players::loyalty_use(st, p, source, ability).is_none()
                    || (!sorcery_timing(st, p) && !crate::players::loyalty_instant(st, p, source)))
            {
                return false;
            }
            if !free_equip
                && cost.untap == Some(card_model::UntapCost::Symbol)
                && !can_use_symbol(st, source, &rules)
            {
                return false;
            }
            if !free_equip && cost.tap && !can_tap_for_ability(st, source, &rules) {
                return false;
            }
        }
    }
    let mut prop = proposal_with(st, p, &source, alt);
    if let Some(card) = source.spell()
        && !super::altcost::sneak(st, alt)
        && permission != Permission::TopNoncreatureAsFlash
        && crate::players::needs_flash_target(st, p, card, spell_face(st, &source).1)
    {
        prop.require_flash_target();
    }
    // CR 601.3b, 601.2f. Include the promised additional payment in
    // every legality preview, including X, taxes and reductions.
    if let Some(card) = source.spell()
        && !super::altcost::sneak(st, alt)
        && permission != Permission::TopNoncreatureAsFlash
        && let Some(cost) =
            crate::players::required_flash_cost(st, p, card, spell_face(st, &source).1)
    {
        prop = prop.with_addition(cost);
    }
    if free_equip {
        prop.zero_equip();
    } else if permission == Permission::AlternateActivation
        && !prop.alternate_activation(st, &source)
    {
        return false;
    }
    prop.retrace = permission == Permission::Retrace;
    prop.permission_discard =
        (permission == Permission::JumpStart).then_some(PermissionDiscard::JumpStart);
    if let Permission::ZonePayment(scope) = permission
        && (prop.zone_payment(scope).is_none()
            || additions(st, &source).priced(st, p).0.iter().any(|cost| {
                prop.extra.with(cost).is_none()
                    || prop.escape > 0 && (cost.forage || cost.craft_materials().is_some())
                    || prop.extra.forage && !Proposal::combines_with_forage(cost)
            }))
    {
        // The two cards are compiled separately. Reject combinations
        // whose payments cannot be represented together.
        return false;
    }
    if let Permission::PaidGraveyard(id) = permission {
        let cost = graveyard_price(st, id);
        // Both permissions add only nonmana costs. The alternative
        // mana price can already include a payment of life.
        if prop.extra.life.saturating_add(cost.life) > i32::MAX as u32 {
            return false;
        }
        let Some(extra) = prop.extra.with(&cost) else {
            return false;
        };
        prop.extra = extra;
    }
    if permission == Permission::Normal
        && let Some(card) = source.spell()
    {
        prop.any_type = crate::players::exile_any_type(st, p, card);
    } else if permission == Permission::ZoneAnyType {
        prop.any_type = true;
    }
    if let Permission::ZoneLimited(max) = permission {
        // Check the permission while trying each cost reduction
        // threshold too, so an unreachable X cannot start a cast.
        prop.permission_limit = Some(max);
    } else if let Permission::ZoneMinimum(minimum) = permission {
        let Some(x) = Proposal::minimum_x(st, &source, minimum) else {
            return false;
        };
        prop.permission_min_x = prop.permission_min_x.max(x);
    }
    prop.sacrifice_land = permission == Permission::SacrificeLand;
    if let Some(price) = prop.extra.life_by {
        let Some(n) = calculated_life(st, p, cost_source(&source), price) else {
            return false;
        };
        prop.extra.life = n;
    }
    let tax = source
        .spell()
        .map_or(0, |card| all_taxes(st, p, card, spell_face(st, &source).1))
        .saturating_add(permission.increase());
    if let Some(ok) = projected_target_cast(st, p, &source, &prop, tax, alt, Some(permission)) {
        return ok;
    }
    if let Some(b) = &prop.body
        && !body_possible(
            st,
            b,
            p,
            source.spell(),
            ability_source(st, &source),
            source.mode_key(),
            prop.permission_min_x,
        )
        && !gift_possible(st, p, &source, prop.permission_min_x)
    {
        return false;
    }
    let discount = match &source {
        CastSource::Card(_) | CastSource::Face { .. } => {
            let (card, face) = spell_face(st, &source);
            let (base, variable) = reduction_plan(st, p, card, face, alt);
            prop.reductions = variable;
            base
        }
        _ => 0,
    };
    prop.can_begin(st, p, &source, tax, discount)
}

/// CR 602.5b, 602.5c, 113.2c (D-119): may `source` activate `ability` once more under its
/// `limit` ("activate only once each turn", "… only once")? The count is per object and
/// ability as written on its card, whoever controls it; an object that has the ability more
/// than once (given twice by two objects of the same card) may activate it once for each
/// instance it has now. No limit: always.
pub(crate) fn within_limit(
    st: &GameState,
    source: ObjectId,
    ability: AbilityId,
    limit: Option<card_model::ActivationLimit>,
) -> bool {
    // CR 602.5c. This is an additional limit. Check a printed
    // restriction (for example once per game) independently below.
    if ability.gained_from.is_some()
        && st
            .objects
            .get(&source)
            .is_some_and(|o| o.craft_grant(ability))
        && st
            .activated_this_turn
            .iter()
            .any(|r| r.source == source && r.ability == st.catalog.printed_ability(ability))
    {
        return false;
    }
    let Some(l) = limit else {
        return true;
    };
    let list = if l.each_turn {
        &st.activated_this_turn
    } else {
        &st.activated_this_game
    };
    let used = list
        .iter()
        .find(|r| r.source == source && r.ability == st.catalog.printed_ability(ability))
        .map_or(0, |r| r.times);
    let c = chars(st, source);
    let mut times = l.times;
    if l.boast {
        // CR 702.142, 508.4. Only declaring this object as
        // an attacker counts. Reevaluate the allowance now.
        if !c.declarations.attacked {
            return false;
        }
        if c.is(CardType::Creature) && crate::players::boasts_twice(st, c.controller) {
            times = 2;
        }
    }
    let identity = st.catalog.printed_ability(ability);
    let instances = c
        .abilities
        .iter()
        .filter(|a| st.catalog.printed_ability(**a) == identity)
        .count() as u32;
    used < times * instances.max(1)
}

/// CR 702.35a–b, 608.2g. A resolving trigger may prescribe a
/// different alternative cost. This does not grant priority timing.
pub(crate) fn can_cast_during_resolution(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    free: bool,
    alt: Option<AbilityId>,
) -> bool {
    can_cast_payment(st, p, card, face, free, alt, false)
}

/// CR 608.2g (D-103): could `p` cast `card` now, as a resolving effect allows — whatever
/// its timing and wherever it is ("cast it", 601.2a–i) — [without paying its mana cost]?
/// Not a land (CR 305.9), and the rest of the cast must be possible: targets, additional
/// costs, and the mana unless it is free.
pub(super) fn can_cast_payment(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    free: bool,
    alt: Option<AbilityId>,
    any_type: bool,
) -> bool {
    debug_assert!(!free || alt.is_none());
    // CR 702.190a. Sneak specifically requires instant timing.
    // Nobody has priority during a resolving effect.
    if super::altcost::sneak(st, alt) {
        return false;
    }
    legal_spell_face(st, card, face, alt)
        && can_cast_permitted_face(
            st,
            p,
            card,
            face,
            if free {
                ResolutionPrice::Free
            } else {
                ResolutionPrice::Mana
            },
            alt,
            any_type,
        )
}

/// CR 310.12b, 712.8. The defeat trigger itself allows the
/// transformed face. A general offer to cast for free does not.
pub(super) fn can_cast_defeated(st: &GameState, p: PlayerId, card: ObjectId) -> bool {
    let o = st.object(card);
    o.zone == Zone::Exile
        && o.face_down.is_none()
        && crate::copy::is_card(o)
        && st.catalog.get(o.card).layout == card_model::Layout::Transform
        && st.in_game(p)
        && can_cast_permitted_face(st, p, card, 1, ResolutionPrice::Free, None, false)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResolutionPrice {
    Mana,
    Free,
    FreeWithoutActivations,
    Discard,
}

/// CR 118.3c, 608.2g. The payment planner has already found this
/// free cast legal with ordinary mana abilities available.
pub(super) fn copy_needs_mana_activation(st: &GameState, p: PlayerId, offer: &OptionDesc) -> bool {
    let (card, face) = match *offer {
        OptionDesc::Card { card } => (card, 0),
        OptionDesc::CastFace { card, face } => (card, face),
        _ => return false,
    };
    st.object(card).spell_copy
        && !can_cast_permitted_face(
            st,
            p,
            card,
            face,
            ResolutionPrice::FreeWithoutActivations,
            None,
            false,
        )
}

pub(super) fn can_cast_for_discard(st: &GameState, p: PlayerId, card: ObjectId, face: u8) -> bool {
    legal_spell_face(st, card, face, None)
        && can_cast_permitted_face(st, p, card, face, ResolutionPrice::Discard, None, false)
}

/// CR 601.3, 608.2g. After checking that the chosen face is
/// permitted, test restrictions, targets and payment for that spell.
fn can_cast_permitted_face(
    st: &GameState,
    p: PlayerId,
    card: ObjectId,
    face: u8,
    price: ResolutionPrice,
    alt: Option<AbilityId>,
    any_type: bool,
) -> bool {
    let preview = bestow_preview(st, card, alt);
    let st = preview.as_ref().unwrap_or(st);
    if face == 0 && !combined_cast_allowed(st, card, p) {
        return false;
    }
    let c = crate::layers::chars_as(st, card, face);
    if c.is(CardType::Land) {
        return false;
    }
    // CR 601.3, 608.2g (D-109): a spell cast this way is cast — every prohibition applies.
    if !crate::players::may_begin_to_cast(st, p, card, face, crate::players::CastTime::Resolving) {
        return false;
    }
    let source = CastSource::casting(card, face);
    let mut prop = proposal_with(st, p, &source, alt);
    prop.any_type = any_type;
    if price == ResolutionPrice::FreeWithoutActivations {
        prop.activations = ManaActivations::Skip;
    }
    if price != ResolutionPrice::Mana {
        prop.cost = None;
        if price == ResolutionPrice::Discard {
            prop.permission_discard = Some(PermissionDiscard::InsteadOfMana);
        }
    } else if prop.cost.is_none()
        && alt.is_none_or(|a| {
            let price = super::altcost::alt_cost(st, a);
            matches!(price.kind, card_model::AltKind::ReducedMiracle { .. })
                || (price.own_mana
                    && matches!(
                        price.kind,
                        card_model::AltKind::Emerge(_) | card_model::AltKind::GrantedBlitz { .. }
                    ))
        })
    {
        // A card with no mana cost can't be cast by paying it (CR 118.6).
        return false;
    }
    let tax = all_taxes(st, p, card, face);
    if let Some(ok) = projected_target_cast(st, p, &source, &prop, tax, alt, None) {
        return ok;
    }
    if let Some(b) = &prop.body
        && !body_possible(
            st,
            b,
            p,
            source.spell(),
            ability_source(st, &source),
            source.mode_key(),
            prop.permission_min_x,
        )
        && !gift_possible(st, p, &source, prop.permission_min_x)
    {
        return false;
    }
    // CR 118.9d: even "without paying its mana cost" retains
    // additional mana payments and reductions to the resulting total.
    let (base, variable) = reduction_plan(st, p, card, face, alt);
    prop.reductions = variable;
    prop.can_begin(st, p, &source, tax, base)
}

/// An additional price chosen as a count before paying for the spell.
#[derive(Clone, Copy)]
enum PaymentDiscount {
    Exile(card_model::Color, u32),
    SacrificeNonland,
}

impl PaymentDiscount {
    fn for_card(def: &card_model::CardDef) -> Option<Self> {
        if let Some((color, each)) = def.exile_discount() {
            return Some(Self::Exile(color, each));
        }
        def.abilities
            .iter()
            .any(|a| matches!(a, AbilityDef::SacrificeNonlandDiscount))
            .then_some(Self::SacrificeNonland)
    }
    fn reduction(self, cost: &Cost) -> u32 {
        match self {
            Self::Exile(_, each) => each.saturating_mul(
                cost.exile_from_hand
                    .as_ref()
                    .expect("announced exiles")
                    .count,
            ),
            Self::SacrificeNonland => cost.sacrifice.as_ref().expect("announced sacrifices").count,
        }
    }
}

impl CastFrame {
    /// CR 608.2g: `player` casts `card` as an effect resolves — [without paying its mana
    /// cost: CR 118.9, the mana part is not paid and X is 0, 107.3b].
    pub(crate) fn during_resolution(
        player: PlayerId,
        card: ObjectId,
        face: u8,
        free: bool,
        by: ObjectId,
    ) -> Self {
        Self::during_resolution_with_mana(player, card, face, free, by, false)
    }

    pub(crate) fn during_resolution_with_mana(
        player: PlayerId,
        card: ObjectId,
        face: u8,
        free: bool,
        by: ObjectId,
        any_type: bool,
    ) -> Self {
        CastFrame {
            free,
            any_type,
            while_resolving: Some(by),
            ..CastFrame::new(player, CastSource::casting(card, face))
        }
    }

    pub(crate) fn new(player: PlayerId, source: CastSource) -> Self {
        CastFrame {
            player,
            source,
            object: None,
            stage: CastStage::Announce,
            modes: Vec::new(),
            x: 0,
            targets: Vec::new(),
            target_gaps: Default::default(),
            crime: false,
            tax: 0,
            commander_component: None,
            discount: 0,
            colored_cut: None,
            minimum_mana: None,
            life_for_color: Vec::new(),
            needs_flash_target: false,
            must_pay_flash: false,
            must_offer: false,
            offering: None,
            offering_price: None,
            from_command: None,
            pay_sacrifice: Vec::new(),
            forage_food: None,
            pay_discard: Vec::new(),
            generic: [0; 6],
            colorless_paid: Vec::new(),
            nongeneric: Vec::new(),
            targets_closed: Vec::new(),
            alt: None,
            retrace: false,
            jump_start: false,
            discard_instead: false,
            sacrifice_land: false,
            harmonize: None,
            payment_color: None,
            pay_exile: Vec::new(),
            pay_return: Vec::new(),
            pay_blight: None,
            pay_linked_creature: None,
            pay_behold: None,
            pay_tap: Vec::new(),
            convoked: Vec::new(),
            waterbent: None,
            black_paid: None,
            delved: None,
            free: false,
            alternate_activation: false,
            any_type: false,
            while_resolving: None,
            zone_permission: None,
            spend: Vec::new(),
            hybrid: Vec::new(),
            monocolored: None,
            phyrexian: Vec::new(),
            additional: None,
            splicing: Vec::new(),
            activation_life: None,
            target_life: None,
            target_life_parts: Vec::new(),
            mana_haste: Vec::new(),
            paid_from: Default::default(),
            paid_sources: Vec::new(),
        }
    }

    /// Cast a card (`Card` or `Face`) with the alternative cost `alt` of the face being
    /// cast (one `can_begin_with` allows).
    pub(crate) fn with_alt(player: PlayerId, source: CastSource, alt: AbilityId) -> Self {
        CastFrame {
            alt: Some(alt),
            ..CastFrame::new(player, source)
        }
    }

    pub(crate) fn trigger(t: PendingTrigger) -> Self {
        // CR 107.3a,m. Use the captured X even when the source is
        // already gone. This trigger has no announcement of its own.
        CastFrame {
            x: t.facts.entry_x.unwrap_or(0),
            ..CastFrame::new(t.controller, CastSource::Trigger(Box::new(t)))
        }
    }

    /// `player` pays `cost` now, for an ability of `source` that is resolving. Only for a
    /// cost `can_pay` says they can pay.
    pub(crate) fn payment(
        player: PlayerId,
        source: ObjectId,
        cost: Cost,
        resolving: Option<ObjectId>,
    ) -> Self {
        let announce = cost
            .mana
            .as_ref()
            .is_some_and(|m| m.has_hybrid() || m.has_phyrexian());
        let mut f = CastFrame::new(
            player,
            CastSource::Payment {
                resolving,
                source,
                cost: Box::new(cost),
            },
        );
        // Only the payment itself (CR 118.12); no stack object or targets.
        f.stage = if announce {
            CastStage::Hybrid
        } else {
            CastStage::Pay
        };
        f
    }

    /// CR 107.3f, 118.3. Keep a repeated colored payment
    /// grouped even when the player can afford a large X.
    pub(super) fn pay_x(
        player: PlayerId,
        source: ObjectId,
        resolving: Option<ObjectId>,
        color: Option<card_model::Color>,
        x: u32,
    ) -> Self {
        let cost = Cost {
            mana: Some(ManaCost {
                // Paying any amount of a color has no {X} symbol.
                symbols: vec![if color.is_some() {
                    card_model::ManaSymbol::Generic(x)
                } else {
                    card_model::ManaSymbol::X
                }],
            }),
            ..Default::default()
        };
        Self {
            x,
            payment_color: color,
            ..Self::payment(player, source, cost, resolving)
        }
    }

    /// CR 608.2g. A voluntary contribution is a generic payment.
    /// "Any amount" contains no X symbol for restricted mana.
    pub(super) fn contribution(
        player: PlayerId,
        source: ObjectId,
        resolving: Option<ObjectId>,
        n: u32,
    ) -> Self {
        Self::payment(
            player,
            source,
            Cost {
                mana: Some(ManaCost {
                    symbols: vec![card_model::ManaSymbol::Generic(n)],
                }),
                ..Cost::default()
            },
            resolving,
        )
    }
    pub(super) fn contribution_limit(st: &GameState, player: PlayerId, source: ObjectId) -> u32 {
        Self::payment_limit(
            st,
            player,
            Self::contribution(player, source, None, 0),
            None,
        )
    }
    pub(super) fn x_limit(
        st: &GameState,
        player: PlayerId,
        source: ObjectId,
        color: Option<card_model::Color>,
    ) -> u32 {
        Self::payment_limit(
            st,
            player,
            Self::pay_x(player, source, None, color, 0),
            color,
        )
    }

    /// Maximum variable payment after reserving any fixed specific
    /// symbols in the payment. The variable component is the entire
    /// generic requirement, or the entire requirement of one color.
    pub(super) fn payment_limit(
        st: &GameState,
        player: PlayerId,
        f: Self,
        color: Option<card_model::Color>,
    ) -> u32 {
        let prop = f.proposal(st);
        let mut g = goal(st, &f.source, &prop, f.payee(), &f.requirement(&prop), f.x);
        let limit = super::mana::finite_x_limit(st, player, &g, 0);
        let payable = |g: &mut PayGoal, n: u32| {
            if let Some(c) = color {
                g.req.specific[ManaType::from_color(c).index()] = n;
            } else {
                g.req.generic = n;
            }
            super::mana::goal_feasible(st, player, g)
        };
        let (mut max, mut upper) = (0, 1.min(limit));
        while payable(&mut g, upper) {
            if upper == limit {
                return limit;
            }
            max = upper;
            upper = upper.saturating_mul(2).min(limit);
        }
        while upper - max > 1 {
            let mid = max + (upper - max) / 2;
            if payable(&mut g, mid) {
                max = mid;
            } else {
                upper = mid;
            }
        }
        max
    }

    /// CR 118.8, 601.2b, f. Each proposed count has to leave a full
    /// payment, including taxes, targets and the required cards or permanents.
    /// A card spent for mana cannot also pay this cost. Test the
    /// counts separately since a greater discount may use a mana source.
    fn payment_prices<'a>(
        &'a self,
        st: &'a GameState,
        prop: &'a Proposal,
        discount: PaymentDiscount,
    ) -> impl Iterator<Item = OptionDesc> + 'a {
        let (filter, count) = match discount {
            PaymentDiscount::Exile(color, _) => {
                let filter = card_model::Selector {
                    colors: vec![color],
                    ..Default::default()
                };
                let n = st
                    .zones
                    .list(Zone::Hand, self.player)
                    .iter()
                    .filter(|&&id| crate::targeting::card_matches(st, id, &filter))
                    .count();
                (filter, n as u32)
            }
            PaymentDiscount::SacrificeNonland => {
                let filter = card_model::Selector {
                    not_types: vec![CardType::Land],
                    ..Default::default()
                };
                let one = card_model::CostChoice {
                    count: 1,
                    what: vec![filter.clone()],
                };
                let n = sacrifice_candidates(
                    st,
                    self.player,
                    &one,
                    self.object.expect("spell"),
                    None,
                    true,
                )
                .len();
                (filter, n as u32)
            }
        };
        // A creature spell has no spell body to choose modes for.
        let payable = move |offer: &mut Self, price: &Proposal| match discount {
            PaymentDiscount::SacrificeNonland => price.payable(
                st,
                offer.player,
                &offer.priced_source(),
                offer.tax,
                offer.discount,
            ),
            PaymentDiscount::Exile(..) => offer.initial_price(st, price),
        };
        (0..=count).filter_map(move |n| {
            let mut offer = self.clone();
            if n == 0 {
                return payable(&mut offer, prop).then_some(OptionDesc::Decline);
            }
            let price = Some(card_model::CostChoice {
                count: n,
                what: vec![filter.clone()],
            });
            let cost = Box::new(match discount {
                PaymentDiscount::Exile(..) => Cost {
                    exile_from_hand: price,
                    ..Default::default()
                },
                PaymentDiscount::SacrificeNonland => Cost {
                    sacrifice: price,
                    ..Default::default()
                },
            });
            let mut paid = prop.clone();
            paid.extra = paid.extra.with(&cost)?;
            offer.discount = offer.discount.saturating_add(discount.reduction(&cost));
            payable(&mut offer, &paid).then_some(OptionDesc::PayCost { cost })
        })
    }

    /// CR 601.2b. The chosen face is on the stack already.
    /// Grantor identities remain stable through announcement.
    fn stack_cast_grant(
        &self,
        st: &GameState,
        trigger: &card_model::Trigger,
        index: usize,
    ) -> Option<AbilityId> {
        self.source.spell()?;
        crate::layers::view(st).get(&self.object?)?.abilities.iter().copied()
            .filter(|&id| id.granted && id.gained_from.is_some()
                && matches!(st.catalog.ability(id), AbilityDef::Triggered { when, .. } if when == trigger))
            .nth(index)
    }

    /// CR 601.2f. Merge each accepted grant into the complete
    /// price. The public choice event reports only this increment.
    fn add_granted_mana(&mut self, st: &mut GameState, object: ObjectId, unit: ManaCost) {
        if unit.mana_value() != 0 {
            self.additional
                .get_or_insert_with(Box::default)
                .mana
                .get_or_insert_default()
                .symbols
                .extend_from_slice(&unit.symbols);
        }
        st.emit(Event::AdditionalCostChosen {
            object,
            cost: Box::new(Cost {
                mana: Some(unit),
                ..Cost::default()
            }),
        });
    }

    fn can_sacrifice_food(&self, st: &GameState) -> bool {
        let casualties = self
            .object
            .and_then(|id| st.stack_object(id))
            .map_or(0, |s| s.casualty_grants.len());
        let food = sacrifice_candidates(
            st,
            self.player,
            &forage_food(),
            cost_source(&self.priced_source()),
            None,
            is_cast_or_activation(self.payee()),
        );
        if casualties == 0 {
            return !food.is_empty();
        }
        let pool = casualty_candidates(
            st,
            self.player,
            cost_source(&self.priced_source()),
            self.offering,
        );
        food.iter()
            .any(|id| pool.len() >= casualties + usize::from(pool.contains(id)))
    }

    /// The proposal's body/cost, read through the *current* source object; "pay X life"
    /// with the X announced (CR 107.3a).
    fn proposal(&self, st: &GameState) -> Proposal {
        let mut prop = self.proposal_as_written(st);
        if let Some(expanded) = &self.monocolored {
            prop.cost = Some(expanded.clone());
        }
        prop.extra.set_choice_count(self.x);
        if let Some(food) = self.forage_food {
            let price = forage_price(food);
            prop.extra.sacrifice = price.sacrifice;
            prop.extra.exile_from_graveyard = price.exile_from_graveyard;
        }
        if prop.extra.life_x {
            prop.extra.life += self.x;
        }
        for choice in &self.phyrexian {
            prop.extra.life += choice.life;
        }
        for &(_, n) in &self.life_for_color {
            prop.extra.life = prop.extra.life.saturating_add(n.saturating_mul(2));
        }
        if let Some(n) = self.black_paid {
            prop.extra.life += 2 * n.get();
        }
        // D-1472. Price the net payment without changing the announced X.
        prop.price_x_counters(self.x);
        prop
    }

    fn permission_min_x(&self, st: &GameState) -> u32 {
        let minimum = match self.alt.map(|id| &super::altcost::alt_cost(st, id).kind) {
            Some(card_model::AltKind::GrantedBlitz { minimum, .. }) => *minimum,
            _ => 0,
        };
        let minimum = if let Some((_, id)) = self.zone_permission
            && let AbilityDef::PlayerRule {
                rule:
                    card_model::PlayerRule::ZoneSpell(card_model::ZoneSpell::TopManaValueMinimum {
                        min_mana_value,
                    }),
                ..
            } = st.catalog.ability(id)
        {
            minimum.max(*min_mana_value)
        } else {
            minimum
        };
        if minimum == 0 {
            return 0;
        }
        Proposal::minimum_x(st, &self.priced_source(), minimum)
            .expect("announced a qualifying spell")
    }

    fn proposal_as_written(&self, st: &GameState) -> Proposal {
        match &self.source {
            CastSource::Card(_) => {
                let mut prop = proposal_with(
                    st,
                    self.player,
                    &CastSource::Card(self.object.expect("announced")),
                    self.alt,
                );
                if !self.free
                    && !self.discard_instead
                    && prop.cost.as_ref().is_some_and(ManaCost::has_x)
                {
                    let spell = self.object.expect("announced");
                    if st.stack_object(spell).is_some_and(|s| s.x == 0) {
                        prop.reductions =
                            reduction_plan(st, self.player, spell, st.object(spell).face, self.alt)
                                .1;
                    }
                }
                if self.needs_flash_target {
                    prop.require_flash_target();
                }
                if let Some((_, id)) = self.zone_permission
                    && let AbilityDef::PlayerRule {
                        rule: card_model::PlayerRule::ZoneSpell(scope),
                        ..
                    } = st.catalog.ability(id)
                {
                    prop.zone_payment(*scope).expect("previewed zone payment");
                    prop.permission_limit = scope.permanent_limit();
                    prop.permission_min_x = self.permission_min_x(st);
                }
                prop.retrace = self.retrace;
                prop.permission_discard = if self.discard_instead {
                    Some(PermissionDiscard::InsteadOfMana)
                } else {
                    self.jump_start.then_some(PermissionDiscard::JumpStart)
                };
                prop.sacrifice_land = self.sacrifice_land;
                prop.casualties = st
                    .stack_object(self.object.expect("announced"))
                    .map_or(0, |o| o.casualty_grants.len());
                prop.any_type = self.any_type;
                prop.tap = self.harmonize;
                prop.sacrifice = self.offering;
                if self.free || self.discard_instead {
                    prop.cost = None;
                }
                if let Some(cost) = &self.additional {
                    prop = prop.with_addition(cost);
                }
                // CR 118.9d, 601.2f. Count announced targets even
                // after payment starts. Foregoing the mana cost
                // does not remove increases. Apply reductions once
                // to the complete requirement, as for other costs.
                if let [targets] = self.targets.as_slice()
                    && targets.len() > 1
                    && let Some(price) = st
                        .card_def(self.object.expect("announced"))
                        .extra_target_cost()
                {
                    let mana = prop.cost.get_or_insert_default();
                    for _ in 1..targets.len() {
                        mana.symbols.extend_from_slice(&price.symbols);
                    }
                }
                prop.extra.life += self.target_life.unwrap_or(0);
                prop
            }
            s => {
                let mut prop = proposal(st, s);
                if self.free && matches!(s, CastSource::Ability { .. }) {
                    prop.zero_equip();
                } else if self.alternate_activation {
                    assert!(
                        prop.alternate_activation(st, s),
                        "validated printed activation alternative"
                    );
                }
                // CR 607.2d. A mana ability can sacrifice
                // the source after the activation was announced.
                if prop.extra.spend_chosen
                    && let Some(activation) = self.object.and_then(|id| st.stack_object(id))
                {
                    prop.chosen_mana = activation.chosen.iter().find_map(|chosen| match chosen {
                        card_model::Chosen::Color(c) => Some(ManaType::from_color(*c)),
                        _ => None,
                    });
                }
                if let Some(n) = self.activation_life {
                    prop.extra.life = n;
                }
                prop
            }
        }
    }

    /// CR 601.2f: the mana of the total cost still to pay — less what creatures and
    /// artifacts tapped for convoke or improvise paid and the cards
    /// exiled for delve (CR 702.51a, 702.66a, 702.126a).
    fn requirement(&self, prop: &Proposal) -> ManaRequirement {
        self.requirement_at(prop, self.discount)
    }

    fn pool_price(&self, st: &GameState, req: ManaRequirement) -> ManaRequirement {
        self.price_and_source(st, req).0
    }

    fn price_and_source(
        &self,
        st: &GameState,
        req: ManaRequirement,
    ) -> (ManaRequirement, Option<ManaType>) {
        let (price, source) =
            super::mana::price_and_source(st, self.player, self.payee(), req, self.any_type);
        (
            source.map_or(price, |t| {
                substitution::apply(price, &self.colorless_paid, t)
            }),
            source,
        )
    }

    fn requirement_at(&self, prop: &Proposal, discount: u32) -> ManaRequirement {
        let mut r = self
            .offering_price
            .unwrap_or_else(|| total(&prop.cost, self.x, self.tax, discount));
        if let Some(c) = self.payment_color {
            r.specific[ManaType::from_color(c).index()] = core::mem::take(&mut r.generic);
        }
        assert!(
            prop.restrict_payment(&mut r, self.tax),
            "announced activation has a legal mana color"
        );
        for &choice in &self.hybrid {
            r.announce(choice);
        }
        for &choice in &self.phyrexian {
            choice.announce(&mut r);
        }
        if let Some(cut) = self.colored_cut {
            for (n, by) in r.specific.iter_mut().zip(cut) {
                *n = n.saturating_sub(by);
            }
        }
        if let Some(minimum) = self.minimum_mana {
            apply_minimum(&mut r, minimum.get());
        }
        r.generic -= self.delved.unwrap_or(0);
        if let Some(n) = self.black_paid {
            r.specific[ManaType::Black.index()] -= n.get();
        }
        for (_, mana) in &self.convoked {
            match mana {
                Some(t) => r.specific[t.index()] = r.specific[t.index()].saturating_sub(1),
                None => r.generic = r.generic.saturating_sub(1),
            }
        }
        r
    }

    fn remaining_goal(&self, st: &GameState, prop: &Proposal, req: &ManaRequirement) -> PayGoal {
        let mut g = goal(st, &self.source, prop, self.payee(), req, self.x);
        if let (Some(used), Some(limit)) = (self.waterbent, g.tap_pays.waterbend_limit) {
            g.tap_pays.waterbend_limit =
                core::num::NonZeroU32::new(limit.get().saturating_sub(used.get()));
            g.tap_pays.waterbend = g.tap_pays.waterbend_limit.is_some();
        }
        g
    }

    /// What the mana is spent on: the spell as it is now (on the stack), or the ability's
    /// source.
    fn payee(&self) -> Option<Payee> {
        match &self.source {
            CastSource::Card(_) => self.object.map(Payee::Spell),
            s => payee_of(s),
        }
    }

    /// Skipping closes only the remainder of this instance of
    /// “target”. Keep the compact representation for a final group.
    fn skip_targets(&mut self, k: usize, mode: &card_model::Mode) {
        let i = self.target_gaps.slot(k, self.targets[k].len());
        let g = mode.group_of(i).expect("optional target in a group");
        let end = usize::from(g.first) + usize::from(g.count);
        if end == mode.targets.len() {
            self.targets_closed[k] = true;
        } else {
            self.target_gaps.skip(k, i..end);
        }
    }

    fn target_reduction<'a>(&self, st: &'a GameState) -> Option<&'a card_model::TargetFilter> {
        self.source.spell()?;
        let spell = self.object?;
        abilities(st, spell).into_iter().find_map(|(_, a)| match a {
            AbilityDef::TargetReduction { valid, .. } => Some(valid.as_ref()),
            _ => None,
        })
    }

    /// D-019, D-231. If the announced cost needs a qualifying
    /// target, don't allow early completion. Keep nonmatching
    /// choices while a later slot can still provide the reduction.
    fn needs_target(
        &self,
        st: &GameState,
        chosen: &[Target],
        later: &[card_model::TargetFilter],
        after_group: &[card_model::TargetFilter],
        legal: &mut Vec<Target>,
    ) -> bool {
        let Some(valid) = self.target_reduction(st) else {
            return false;
        };
        let spell = self.object.expect("announced");
        let p = self.player;
        let qualifies =
            |&t: &Target| crate::targeting::describes(st, valid, t, p, Some(spell), None);
        if chosen.iter().any(qualifies) {
            return false;
        }
        let base = reductions(st, p, spell, st.object(spell).face, self.alt, Some(&[]))
            .expect("announced")
            .0;
        if self.discount == base {
            return false;
        }
        let prop = self.proposal(st);
        let g = goal(
            st,
            &CastSource::Card(spell),
            &prop,
            self.payee(),
            &self.requirement_at(&prop, base),
            self.x,
        );
        if can_finish(
            st,
            p,
            &g,
            &[],
            false,
            &self.life_for_color,
            ManaActivations::Allow,
        ) {
            return false;
        }
        // D-292. It is safe to skip even the rest of this group if
        // a later independent instruction can supply the discount.
        if qualifying_target_available(st, p, spell, after_group, valid) {
            return false;
        }
        if !qualifying_target_available(st, p, spell, later, valid) {
            legal.retain(qualifies);
        }
        true
    }

    /// CR 702.180b, 601.2f–h. Check each optional creature
    /// against the resulting price, unavailable for mana.
    fn harmonize_options(&self, st: &GameState) -> Vec<OptionDesc> {
        let spell = self.object.expect("announced");
        let choices = tap_power_candidates(st, self.player, spell, None);
        core::iter::once((None, 0))
            .chain(
                choices
                    .into_iter()
                    .map(|(id, power)| (Some(id), power.max(0) as u32)),
            )
            .filter_map(|(creature, reduction)| {
                let mut f = self.clone();
                f.harmonize = creature;
                f.discount = f.discount.saturating_add(reduction);
                let prop = f.proposal(st);
                f.initial_price(st, &prop).then_some(OptionDesc::Harmonize {
                    creature,
                    reduction,
                })
            })
            .collect()
    }

    // CR 601.2b. This choice changes the minimum and maximum
    // number of modes and must precede the mode picker.
    fn kicker_changes_modes(&self, st: &GameState) -> bool {
        self.source.spell().is_some()
            && st
                .card_def(self.object.expect("announced"))
                .kicked_spell()
                .is_some_and(Body::is_modal)
    }

    // CR 601.2b, 700.2. The payment decision also selects modes.
    fn has_mode_payment(&self, st: &GameState) -> bool {
        self.source.spell().is_some()
            && matches!(additions(st, &CastSource::Card(self.object.expect("announced"))),
                SpellAdditions::Printed(_,Some(kind)) if kind.selects_all_modes())
    }

    fn is_trigger(&self) -> bool {
        matches!(self.source, CastSource::Trigger(_))
    }

    /// CR 603.3c–d: a triggered ability with no legal mode/target is removed from the stack.
    fn remove_trigger(&self, st: &mut GameState) -> Flow {
        execute(
            st,
            GameAction::RemoveAbility {
                ability: self.object.expect("announced"),
                reason: crate::events::StackExit::Abandoned,
            },
        );
        Flow::done()
    }

    /// CR 603.3a,d, 800.4g. The target list and trigger still belong
    /// to the controller. Only the decision goes to another player.
    fn ask_event_player_target(
        self: Box<Self>,
        st: &mut GameState,
        substitute: Option<PlayerId>,
        options: Vec<OptionDesc>,
    ) -> Flow {
        let CastSource::Trigger(trigger) = &self.source else {
            unreachable!("the triggering event supplies the chooser")
        };
        let one = Primitive::PickN { min: 1, max: 1 };
        let chooser = if let Some(player) = trigger
            .facts
            .player
            .filter(|&p| st.in_game(p))
            .or(substitute)
        {
            player
        } else {
            let opponents = st.opponents(self.player);
            match opponents.as_slice() {
                [] => return self.remove_trigger(st),
                [only] => *only,
                _ => {
                    return self.ask(
                        ChoiceKind::ChoosePlayer,
                        one,
                        opponents
                            .into_iter()
                            .map(|player| OptionDesc::Player { player })
                            .collect(),
                    );
                }
            }
        };
        Flow::ask(
            Frame::Cast(self),
            chooser,
            ChoiceKind::ChooseTargets { slot: 0 },
            one,
            options,
        )
    }

    fn ask(self: Box<Self>, kind: ChoiceKind, prim: Primitive, options: Vec<OptionDesc>) -> Flow {
        let p = self.player;
        Flow::ask(Frame::Cast(self), p, kind, prim, options)
    }

    pub(crate) fn run(mut self: Box<Self>, st: &mut GameState, mut input: Option<Input>) -> Flow {
        loop {
            let step = match self.stage {
                CastStage::Paid => return self.becomes_cast(st),
                CastStage::PaySourceAndSacrifice { return_next } => {
                    self.pay_source_and_sacrifice(st, &mut input, return_next)
                }
                CastStage::RandomDiscard(n) => self.random_discard(st, n),
                CastStage::Announce => self.announce(st),
                CastStage::RevealCost => self.reveal_cost(st, &mut input),
                CastStage::Harmonize => self.choose_harmonize(st, &mut input),
                CastStage::Modes => self.choose_modes(st, &mut input),
                CastStage::ChooseAdditional => self.choose_additional(st, &mut input),
                CastStage::Splice => self.choose_splice(st, &mut input),
                CastStage::X => self.choose_x(st, &mut input),
                CastStage::GrantedOffspring(index) => self.granted_offspring(st, &mut input, index),
                CastStage::GrantedReplicate(i) => self.granted_replicate(st, &mut input, i),
                CastStage::GrantedCasualty(index) => self.granted_casualty(st, &mut input, index),
                CastStage::Hybrid => self.choose_hybrid(st, &mut input),
                CastStage::LifeForColor => self.life_for_color(st, &mut input),
                CastStage::Targets => self.choose_targets(st, &mut input),
                CastStage::OfferingPrice => self.offering_price(st, &mut input),
                CastStage::Divide { mode, group } => self.divide(st, &mut input, mode, group),
                // CR 601.2h: which permanents / cards pay the cost, chosen once the mana
                // abilities are done (CR 601.2g): a land can be tapped for mana and then
                // sacrificed, but a Treasure sacrificed for mana is gone. They leave with
                // the rest of the payment (`finish`).
                CastStage::ChooseCasualty => self.choose_casualty(st, &mut input),
                CastStage::ChooseAdditionalSacrifice
                | CastStage::ChooseSacrifice
                | CastStage::ChooseRetrace
                | CastStage::ChooseDiscard
                | CastStage::ChooseExile
                | CastStage::ChooseGraveyardExile
                | CastStage::ChooseEscape
                | CastStage::ChoosePermanentExile
                | CastStage::ChooseReturn
                | CastStage::ChooseLinkedCreature
                | CastStage::ChooseBlight => self.choose_sacrifice(st, &mut input),
                // CR 601.2h: the permanents tapped for the cost, chosen once the mana
                // abilities are done (CR 601.2g: what was tapped for mana can't be).
                CastStage::ChooseTap => self.choose_tap(st, &mut input),
                CastStage::ChooseLifeRecipient => self.choose_life_recipient(st, &mut input),
                CastStage::ChooseCounters | CastStage::CountersFrom(_) => {
                    self.choose_counters(st, &mut input)
                }
                CastStage::Pay
                | CastStage::Delve
                | CastStage::SpendNonGeneric
                | CastStage::ChooseColorless => self.pay_mana(st, &mut input),
                CastStage::PayGeneric => self.pay_generic(&mut input),
                CastStage::Forage => self.choose_forage(st, &mut input),
                CastStage::Spend => self.spend_mana(st, &mut input),
            };
            match step {
                Continue(next) => self = next,
                Break(flow) => return flow,
            }
        }
    }
}
#[cfg(test)]
mod symbol_tests {
    use super::{ManaPool, ManaRequirement, ManaType, after_symbols, symbol_range};

    /// D-1230. Compare the compact budget with all exact assignments
    /// from two types of mana, including split groups of the same type.
    #[test]
    fn nongeneric_ranges_allow_exactly_the_completable_payments() {
        for mut code in 0..3u32.pow(9) {
            let mut next = || {
                let n = code % 3;
                code /= 3;
                n
            };
            let (w, u, g, f) = (next(), next(), next(), next());
            let (plain_w, plain_u, first, later_w, later_u) =
                (next(), next(), next(), next(), next());
            let pool = |w, u| {
                let mut p = ManaPool::default();
                p.add(ManaType::White, w);
                p.add(ManaType::Blue, u);
                p
            };
            let price = ManaRequirement {
                generic: g + f,
                specific: pool(w, u).amounts,
                ..Default::default()
            };
            let ordinary = pool(plain_w, plain_u);
            let possible = |n: u32| {
                (0..=later_w).any(|x| {
                    (0..=later_u).any(|y| {
                        let a = n + x;
                        a + plain_w >= w
                            && y + plain_u >= u
                            && a.saturating_sub(w) + y.saturating_sub(u) <= f
                            && a + y + plain_w + plain_u >= price.total()
                    })
                })
            };
            let ok =
                after_symbols(price, g, &pool(first + later_w, later_u)).payable_from(&ordinary);
            assert_eq!(ok, (0..=first).any(possible));
            if ok {
                let (min, max) = symbol_range(
                    price,
                    g,
                    &pool(later_w, later_u),
                    &ordinary,
                    ManaType::White,
                    first,
                );
                for n in 0..=first {
                    assert_eq!(possible(n), (min..=max).contains(&n));
                }
            }
        }
    }
}
