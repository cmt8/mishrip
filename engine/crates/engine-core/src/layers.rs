//! Characteristic computation: the layer system (CR 613 (2026-11-06)).
//! Text: docs/rules-notes/613-layers.md.
//!
//! `chars(st, id)` returns an object's current characteristics. For permanents they come
//! from a layered view of the whole battlefield, recomputed when `GameState::generation`
//! changes (every performed action bumps it) and memoized in between.
//!
//! The walk:
//! - Starts from printed values (CR 613.1).
//! - Visits every layer/sublayer slot in order: 1a, 1b, 2, 3, 4, 5, 6, 7a, 7b, 7c, 7d.
//!   Only layers 4–7 have effect vocabulary so far (D-023).
//! - Within a layer, orders effects by dependency, then timestamp (CR 613.7–613.8): pick an
//!   effect that depends on no other unapplied effect, earliest timestamp first. If none
//!   qualifies (a dependency loop), take the earliest timestamp. Re-evaluate after each
//!   application (613.8c).
//! - A static ability's effect exists only while its source has that ability *when the
//!   effect would begin to apply* (CR 604.2). Once it has applied in one layer it keeps
//!   applying, to the same set of objects, in later layers (CR 613.6) — CLAUDE.md
//!   invariant 4 as qualified by 613.6.
//! - Effects from resolved spells use the set locked in when they began (CR 611.2c).
//! - 7c effects and counters are additions, so their relative order doesn't matter.

use crate::effects::ContinuousInstance;
use crate::ids::{ObjectId, PlayerId, Timestamp};
use crate::objects::GameObject;
use crate::state::GameState;
use crate::zones::Zone;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use card_model::{
    AbilityDef, AbilityId, Affected, Amount, AttachmentFilter, BasicLandType, CardDef, CardDefId,
    CardType, Color, Condition, ContinuousEffect, CounterKind, Keyword, ManaCost, Selector,
    Supertype, Who,
};
use core::cell::RefCell;
use core::fmt;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Characteristics {
    pub name: String,
    pub mana_cost: Option<ManaCost>,
    pub colors: Vec<Color>,
    pub supertypes: Vec<Supertype>,
    pub card_types: Vec<CardType>,
    /// Creature types and other non-land subtypes.
    pub subtypes: Vec<String>,
    pub land_types: Vec<BasicLandType>,
    pub keywords: Vec<Keyword>,
    /// CR 702.16n–p. For each quality, attached objects exempted
    /// by every current instance of this protection in layer 6.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) aura_exceptions: Vec<(card_model::Quality, ObjectId)>,
    /// The abilities the object has: the printed ones it still has (layer 6 can remove
    /// them) and the ones other objects or effects give it (CR 113.2c). The same ability
    /// can be listed more than once: given twice, it is had twice (CR 113.2c).
    pub abilities: Vec<AbilityId>,
    pub power: Option<i32>,
    /// CR 208.4b. Power after layer 7b, kept for last known
    /// information only where different from final power.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    different_base_power: Option<i32>,
    pub toughness: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    different_base_toughness: Option<i32>,
    /// Layer 2 (CR 613.1b). Off the battlefield/stack: the owner.
    pub controller: PlayerId,
    /// CR 603.10. Record with control for conditional additional triggers on departure.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub(crate) controller_has_story: bool,
    /// It lost all abilities (layer 6) — also the "{T}: Add [mana]" its basic land types
    /// give it (CR 305.6: an ability it has, though no text says so).
    #[serde(default)]
    pub land_abilities_lost: bool,
    /// The mana cost its mana value is calculated from when that isn't its own: the front
    /// face's, for the back face of a nonmodal double-faced card (CR 202.3b, 712.6d).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_value_from: Option<ManaCost>,
    /// CR 202.3e. A spell snapshot remembers an announced X
    /// for mana-value tests, without changing its printed symbols.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stack_x: Option<u32>,
    /// CR 702.16. Keep the source's actual status in last known information.
    /// These facts do not copy, even when the spell itself is copied.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub(crate) is_spell: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) permanent_cast_turn: Option<u32>,
    /// CR 701.54a. Retain this noncopiable designation for LKI.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub(crate) is_ring_bearer: bool,
    /// CR 400.7d, 608.2h. Public payment history for LKI, outside
    /// the object's copiable values.
    #[serde(default, skip_serializing_if = "crate::mana::ManaPool::is_empty")]
    pub(crate) spent_to_cast: crate::mana::ManaPool,
    /// It has an Adventure (CR 716.2a, 716.2b: part of its copiable values), whether or
    /// not it uses those characteristics now.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub has_adventure: bool,
    /// It is every creature type, either from changeling (CR 702.73a,
    /// applied first) or a later effect in layer four (CR 613.1d).
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub all_creature_types: bool,
    /// The counters on it (CR 122) — not a characteristic, but known with them so that a
    /// permanent that has left is known with the counters it had (CR 608.2h). Filled in
    /// for permanents.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<(CounterKind, u32)>,
    /// CR 903.3: like counters, carried for last known information even
    /// though it is not a characteristic. Never part of copiable values.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub is_commander: bool,
    /// CR 110.5a, 608.2h, 708.1. Status accompanies the snapshot
    /// of a spell or permanent. Copying its values never copies this.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub is_face_down: bool,
    /// D-260. Accompanies LKI. Never a copiable value.
    #[serde(default, skip_serializing_if = "Declarations::empty")]
    pub declarations: Declarations,
    /// CR 608.2h. Snapshot damage history for LKI and object tests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage_history: Option<alloc::boxed::Box<crate::objects::DamageHistory>>,
    /// CR 111.12, 608.2h, 707.2. Only departure snapshots retain
    /// the layer-one values needed to make a token of a gone object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copiable: Option<alloc::boxed::Box<crate::copy::Copiable>>,
    /// Like counters, an attachment isn't a characteristic. Keep the host's identity
    /// with the source's last known information (CR 113.7a, 608.2h, D-129).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attached_to: Option<ObjectId>,
    /// CR 303.4, 608.2h. A player Aura likewise retains its host in LKI.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) attached_player: Option<PlayerId>,
    /// CR 608.2h: what was attached to this source before it left (D-140).
    #[serde(default, skip_serializing_if = "Attachments::empty")]
    attachments: Attachments,
    /// CR 608.2h, 701.3. Only a departure snapshot retains the
    /// identities, distinct from the counts used by layers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) prior_equipment: Vec<ObjectId>,
    /// CR 509.1g, 608.2b,h. The attackers it was blocking,
    /// retained only on a departure snapshot.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) prior_blocks: Vec<ObjectId>,
    /// D-2411. Retained only with the source snapshot of an
    /// ability that checks the designation on resolution.
    #[serde(default)]
    pub(crate) was_saddled: bool,
    /// CR 608.2h. Departure snapshot of the original source only.
    #[serde(default)]
    pub(crate) mutations: u32,
    /// CR 702.112b. Available to selectors and LKI, never a copiable value.
    #[serde(default)]
    pub(crate) renowned: bool,
    /// CR 608.2h. Last note for an ability whose source has left.
    #[serde(default)]
    pub(crate) noted_life: Option<i32>,
}

crate::hash::serialize_with_extensions!(Characteristics {
    fields: [
        name, mana_cost, colors, supertypes, card_types, subtypes, land_types, keywords,
        aura_exceptions => !aura_exceptions.is_empty(),
        abilities, power, different_base_power => different_base_power.is_some(),
        toughness, different_base_toughness => different_base_toughness.is_some(),
        controller, controller_has_story => *controller_has_story,
        land_abilities_lost, mana_value_from => mana_value_from.is_some(),
        stack_x => stack_x.is_some(), is_spell => *is_spell,
        permanent_cast_turn => permanent_cast_turn.is_some(),
        is_ring_bearer => *is_ring_bearer,
        spent_to_cast => !spent_to_cast.is_empty(),
        has_adventure => *has_adventure, all_creature_types => *all_creature_types,
        counters => !counters.is_empty(), is_commander => *is_commander,
        is_face_down => *is_face_down, declarations => !declarations.empty(),
        damage_history => damage_history.is_some(), copiable => copiable.is_some(),
        attached_to => attached_to.is_some(), attached_player => attached_player.is_some(),
        attachments => !attachments.empty(), prior_equipment => !prior_equipment.is_empty(),
        prior_blocks => !prior_blocks.is_empty(),
    ],
    added: [was_saddled => *was_saddled, mutations => *mutations != 0, renowned => *renowned, noted_life => noted_life.is_some()],
});

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Attachments {
    auras: u32,
    equipment: u32,
    either: u32,
    /// CR 700.9. Only an Aura that shares the host's controller
    /// modifies it. Keep this with the counts for leaves triggers.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    controlled_aura: bool,
    /// D-1441. One entry per Aura on a departure snapshot. Preserve
    /// all controllers because a trigger may itself be copied.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    prior_aura_controllers: Vec<PlayerId>,
}

impl Attachments {
    fn empty(&self) -> bool {
        self.either == 0
    }

    fn modifies(&self, c: &Characteristics) -> bool {
        self.equipment > 0 || self.controlled_aura || c.counters.iter().any(|(_, n)| *n > 0)
    }

    fn include(&mut self, aura: bool, equipment: bool, same_controller: bool) {
        self.auras += u32::from(aura);
        self.equipment += u32::from(equipment);
        self.either += u32::from(aura || equipment);
        self.controlled_aura |= aura && same_controller;
    }

    /// The only three filters compiled for counting the source's attachments.
    fn count(&self, sel: &Selector) -> u32 {
        match sel.subtypes.as_slice() {
            [one] if one == "Aura" => self.auras,
            [one] if one == "Equipment" => self.equipment,
            [_, _] => self.either,
            _ => 0,
        }
    }
}

/// CR 508.4, 509.4. Actual declarations this turn, distinct
/// from being an attacking or blocking creature right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Declarations {
    pub attacked: bool,
    /// D-583. Beyond the first declaration this turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_attacks: Option<core::num::NonZeroU32>,
    pub blocked: bool,
}

impl Declarations {
    /// CR 508.4. Excludes creatures put into combat attacking.
    pub fn attacks_this_turn(&self) -> u32 {
        u32::from(self.attacked) + self.repeat_attacks.map_or(0, |n| n.get())
    }

    pub(crate) fn empty(&self) -> bool {
        !self.attacked && !self.blocked
    }

    pub(crate) fn of(st: &GameState, id: ObjectId) -> Self {
        Self {
            attacked: st
                .players
                .iter()
                .any(|p| p.attackers_declared_this_turn.contains(&id)),
            repeat_attacks: st.players.iter().find_map(|p| {
                p.repeat_attacks_this_turn
                    .get(&id)
                    .and_then(|n| core::num::NonZeroU32::new(*n))
            }),
            blocked: st
                .players
                .iter()
                .any(|p| p.blockers_declared_this_turn.contains(&id)),
        }
    }
}

/// Printed abilities before layer effects. A token has its template's
/// abilities even before the battlefield object receives an ID.
pub(crate) fn printed_abilities(card: CardDefId, d: &CardDef) -> Vec<AbilityId> {
    (0..d.abilities.len() as u16)
        .map(|i| AbilityId::printed(card, i))
        .collect()
}

impl Characteristics {
    /// CR 120.3–4. Use the event total, independent of marked damage.
    pub(crate) fn damage_received_this_turn(&self) -> u32 {
        self.damage_history
            .as_ref()
            .map_or(0, |h| h.amount_received_this_turn)
    }

    /// CR 201.2a, 709.4a. One shared name suffices.
    pub(crate) fn shares_name(&self, other: &Self) -> bool {
        self.name
            .split(" // ")
            .any(|n| !n.is_empty() && other.name.split(" // ").any(|m| m == n))
    }

    /// `card` is `d`'s id in the catalog.
    pub fn printed(card: CardDefId, d: &CardDef, controller: PlayerId) -> Self {
        // CR 604.3a, 613.3. Unconditional type CDAs, including
        // changeling, are already in force for every other type effect.
        let mut subtypes = d.creature_types.clone();
        for ability in &d.abilities {
            match ability {
                AbilityDef::AdditionalCreatureTypes(types) => {
                    for t in types {
                        if !subtypes.iter().any(|s| s == t.name()) {
                            subtypes.push(t.name().into());
                        }
                    }
                }
                AbilityDef::AllNonbasicLandTypes => {
                    for t in card_model::LAND_TYPES {
                        if BasicLandType::named(t).is_none()
                            && !subtypes
                                .iter()
                                .any(|s| s == t || (t == "Urza's" && s == "Urza’s"))
                        {
                            subtypes.push(t.into());
                        }
                    }
                }
                _ => {}
            }
        }
        Characteristics {
            controller,
            controller_has_story: false,
            name: d.name.clone(),
            mana_cost: d.mana_cost.clone(),
            colors: d.printed_colors(),
            supertypes: d.supertypes.clone(),
            card_types: d.card_types.clone(),
            subtypes,
            land_types: d.land_types.clone(),
            keywords: d.keywords.clone(),
            aura_exceptions: Vec::new(),
            abilities: printed_abilities(card, d),
            power: d.power,
            different_base_power: None,
            different_base_toughness: None,
            toughness: d.toughness,
            land_abilities_lost: false,
            mana_value_from: None,
            stack_x: None,
            is_spell: false,
            permanent_cast_turn: None,
            is_ring_bearer: false,
            spent_to_cast: Default::default(),
            // A catalog entry of a face carries its card's layout.
            has_adventure: d.layout == card_model::Layout::Adventure,
            all_creature_types: d.has_keyword(Keyword::Changeling),
            counters: Vec::new(),
            is_commander: false,
            is_face_down: false,
            declarations: Declarations::default(),
            damage_history: None,
            copiable: None,
            attached_to: None,
            attached_player: None,
            attachments: Attachments::default(),
            prior_equipment: Vec::new(),
            prior_blocks: Vec::new(),
            mutations: 0,
            was_saddled: false,
            renowned: false,
            noted_life: None,
        }
    }

    pub(crate) fn remember_relationships(&mut self, st: &GameState, id: ObjectId) {
        if let Some(combat) = &st.combat {
            self.prior_blocks = combat
                .attackers
                .iter()
                .filter(|a| a.blockers.contains(&id))
                .map(|a| a.attacker)
                .collect();
        }
        if !self.attachments.empty() {
            self.prior_equipment.clear();
            self.attachments.prior_aura_controllers.clear();
            for &other in &st.zones.battlefield {
                if st.object(other).attached_to != Some(id) {
                    continue;
                }
                let attached = chars(st, other);
                if attached.has_subtype("Equipment") {
                    self.prior_equipment.push(other);
                }
                if attached.has_subtype("Aura") {
                    self.attachments
                        .prior_aura_controllers
                        .push(attached.controller);
                }
            }
        }
    }

    pub(crate) fn prior_auras(&self, player: PlayerId) -> u32 {
        self.attachments
            .prior_aura_controllers
            .iter()
            .filter(|&&p| p == player)
            .count() as u32
    }

    /// The printed characteristics of the face of `id` that is up (CR 712.6), or with
    /// `face` the ones it would have with that face up.
    pub fn of_face(st: &GameState, id: ObjectId, face: u8, controller: PlayerId) -> Self {
        let o = st.object(id);
        let entry = st.catalog.face(o.visible_card(), face);
        let def = st.catalog.get(entry);
        let mut c = if def.is_room() {
            let doors = if matches!(
                o.zone,
                crate::zones::Zone::Battlefield | crate::zones::Zone::PhasedOut
            ) {
                o.doors
            } else {
                crate::rooms::Doors {
                    left: true,
                    right: true,
                }
            };
            crate::rooms::characteristics(&st.catalog, entry, doors, controller)
        } else {
            Characteristics::printed(entry, def, controller)
        };
        c.is_commander = st.is_commander(id);
        if let Some((p, t)) = o.token_pt {
            c.power = Some(p);
            c.toughness = Some(t);
        }
        c.is_face_down = o.face_down.is_some();
        c.declarations = Declarations::of(st, id);
        c.damage_history = o.damage_history.clone();
        // CR 202.3b: the back face of a nonmodal double-faced card has the mana value of
        // its front face's mana cost.
        if face != 0 && st.catalog.get(o.card).layout == card_model::Layout::Transform {
            c.mana_value_from = Some(st.catalog.get(o.card).mana_cost.clone().unwrap_or_default());
        } else if face == 1
            && let Some(part) = o.meld
            && crate::copy::top_copy(o).is_none()
        {
            // CR 202.3c. A copy never takes this alternate calculation.
            let mut combined = st.catalog.get(o.card).mana_cost.clone().unwrap_or_default();
            if let Some(cost) = &st.catalog.get(part.card).mana_cost {
                combined.symbols.extend_from_slice(&cost.symbols);
            }
            c.mana_value_from = Some(combined);
        }
        c
    }

    /// CR 113.2c, 602.2b. Sum the increases this object still has.
    pub(crate) fn mana_life_tax(&self, st: &GameState) -> u32 {
        self.abilities
            .iter()
            .fold(0u32, |n, id| match st.catalog.ability(*id) {
                AbilityDef::ManaLifeTax(by) => n.saturating_add(*by),
                _ => n,
            })
    }

    /// CR 202.3e, 608.2h. X counts as zero off the stack. A spell's
    /// last known information keeps its value from the stack.
    pub fn mana_value(&self) -> u32 {
        self.mana_value_with_x(self.stack_x.unwrap_or(0))
    }

    /// CR 202.3e, 601.4. Each X symbol counts separately.
    /// A fixed mana value below the minimum cannot qualify.
    pub(crate) fn minimum_x_for_value(&self, minimum: u32) -> Option<u32> {
        let base = self.mana_value_with_x(0);
        if base >= minimum {
            return Some(0);
        }
        let xs = self.mana_value_with_x(1).saturating_sub(base);
        (xs > 0).then(|| (minimum - base).div_ceil(xs))
    }

    pub(crate) fn mana_value_with_x(&self, x: u32) -> u32 {
        let Some(cost) = self.mana_value_from.as_ref().or(self.mana_cost.as_ref()) else {
            return 0;
        };
        let printed = cost.mana_value();
        if x == 0 {
            return printed;
        }
        let xs = cost
            .symbols
            .iter()
            .filter(|y| **y == card_model::ManaSymbol::X)
            .count() as u32;
        printed.saturating_add(xs.saturating_mul(x))
    }

    /// CR 208.4b, 613.4. Positive excess only. The difference of
    /// two signed powers can be as large as u32::MAX.
    pub fn power_above_base(&self) -> u32 {
        match (self.power, self.different_base_power) {
            (Some(power), Some(base)) if power > base => power.abs_diff(base),
            _ => 0,
        }
    }

    pub fn is(&self, t: CardType) -> bool {
        self.card_types.contains(&t)
    }

    /// CR 305.6, 613.1f. An intrinsic ability can also be lost.
    fn has_intrinsic_mana(&self) -> bool {
        self.is(CardType::Land) && !self.land_types.is_empty() && !self.land_abilities_lost
    }

    pub fn has(&self, k: Keyword) -> bool {
        Keyword::present(&self.keywords, k)
    }

    /// CR 700.6. Multiple qualifying characteristics still count only once.
    pub(crate) fn is_historic(&self) -> bool {
        self.supertypes.contains(&card_model::Supertype::Legendary)
            || self.is(CardType::Artifact)
            || self.has_subtype("Saga")
    }

    /// CR 700.9, 608.2h. Use the counters and attachments recorded together.
    pub(crate) fn modified(&self) -> bool {
        self.attachments.modifies(self)
    }

    /// Does it have this subtype (CR 205.3)? Basic land types are subtypes too: "Mountains
    /// you control" counts every land with the type Mountain.
    pub fn has_subtype(&self, name: &str) -> bool {
        self.subtypes.iter().any(|s| s == name)
            || (self.all_creature_types && card_model::is_creature_type(name))
            || self.land_types.iter().any(|t| {
                name == match t {
                    BasicLandType::Plains => "Plains",
                    BasicLandType::Island => "Island",
                    BasicLandType::Swamp => "Swamp",
                    BasicLandType::Mountain => "Mountain",
                    BasicLandType::Forest => "Forest",
                }
            })
    }

    /// CR 205.3m, 702.73a. A typeless creature shares no type
    /// even with a changeling. Ignore artifact and land subtypes.
    pub fn shares_creature_type(&self, other: &Self) -> bool {
        if self.all_creature_types {
            other.all_creature_types
                || other
                    .subtypes
                    .iter()
                    .any(|t| card_model::is_creature_type(t))
        } else {
            self.subtypes
                .iter()
                .any(|t| card_model::is_creature_type(t) && other.has_subtype(t))
        }
    }

    /// CR 110.4: permanent card types.
    pub fn is_permanent_type(&self) -> bool {
        card_model::KeepByType::PERMANENT_TYPES
            .into_iter()
            .any(|t| self.is(t))
    }

    /// CR 205.2a. A kindred permanent can share a card type
    /// with another permanent without sharing a permanent type.
    pub(crate) fn shares_card_type(&self, other: &Self) -> bool {
        self.card_types.iter().any(|t| other.is(*t))
    }
}

pub(crate) type View = BTreeMap<ObjectId, Characteristics>;

/// Memo of the layered battlefield view, keyed by `GameState::generation`. The flag says
/// the view is being worked out right now: nothing asked from inside the layer walk may
/// need the finished view (see [`chars`]).
#[derive(Clone, Default)]
pub struct LayerCache(RefCell<Option<(u64, Arc<View>)>>, core::cell::Cell<bool>);

impl fmt::Debug for LayerCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LayerCache")
    }
}

impl LayerCache {
    /// Forget the memoized view (it is worked out again when next asked for).
    pub(crate) fn invalidate(&self) {
        *self.0.borrow_mut() = None;
    }
}

/// A grant can bind later instructions, costs or usage limits to
/// the individual object that granted it (CR 113.2c, 201.5a).
fn tracks_grantor(ability: &AbilityDef) -> bool {
    use card_model::{Body, Effect, Mode, ObjFilter, ObjRef, Trigger};
    match ability {
        AbilityDef::AlternativeCost(card_model::AltCost {
            kind: card_model::AltKind::GrantedBlitz { .. },
            ..
        })
        | AbilityDef::Triggered {
            once_each_turn: true,
            ..
        }
        | AbilityDef::Triggered {
            when: Trigger::CastThisReplicate | Trigger::CastThisCasualty | Trigger::EntersOffspring,
            ..
        } => true,
        AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            body:
                Body::Effect(Mode {
                    effect: Effect::May(inner),
                    ..
                }),
            ..
        } => matches!(
            **inner,
            Effect::Fight {
                second: ObjRef::Grantor,
                ..
            }
        ),
        AbilityDef::Activated { cost, .. } => cost.unattach_self || cost.sacrifice_grantor,
        _ => ability.watches_granting_caster(),
    }
}

/// CR 122.1, 707.2. Every zone can contain cards with counters.
/// Start with the object's copiable values, then its own counters.
/// A card outside the layer walk must expose the same snapshot
/// metadata as one included in that walk (D-091, D-277).
fn object_base(st: &GameState, o: &GameObject, face: u8) -> Characteristics {
    let mut c = crate::copy::base(st, o.id, face, o.controller);
    // D-686. Apply to a spell or card here, never to its copiable
    // values or to the prospective permanent used for entry checks.
    if !matches!(o.zone, Zone::Battlefield | Zone::PhasedOut)
        && c.is(CardType::Planeswalker)
        && !c.is_face_down
    {
        for &id in &c.abilities {
            if let AbilityDef::CreatureOutsideBattlefield {
                subtype,
                power,
                toughness,
            } = st.catalog.ability(id)
            {
                if !c.card_types.contains(&CardType::Creature) {
                    c.card_types.push(CardType::Creature);
                }
                if !c.subtypes.iter().any(|name| name == subtype.name()) {
                    c.subtypes.push(subtype.name().into());
                }
                c.power = Some(*power);
                c.toughness = Some(*toughness);
            }
        }
    }
    // CR 702.103b–d. The casting preview has the choice on
    // the card. A spell (including a copy) carries it on the
    // stack. The permanent has its own layer 4 and 6 effects.
    let alt = match o.zone {
        Zone::Stack => st.stack_object(o.id).and_then(|s| s.alt),
        Zone::Battlefield | Zone::PhasedOut => None,
        _ => o.cast_with,
    };
    // CR 400.7g, 702.185a. Keep the ability used to cast the
    // card, even if the grantor has left. A copy was not cast this
    // way and does not copy a grant from the hand (CR 707.2, 707.10).
    if o.zone == Zone::Stack
        && !o.spell_copy
        && let Some(ability) = alt
        && ability.granted
        && matches!(st.catalog.ability(ability),AbilityDef::AlternativeCost(cost)
            if matches!(cost.kind,card_model::AltKind::Warp{..}))
        && !c.abilities.contains(&ability)
    {
        c.abilities.push(ability);
    }
    if let Some(enchant) = crate::frames::altcost::bestow(st, alt) {
        c.card_types = alloc::vec![CardType::Enchantment];
        c.subtypes = alloc::vec!["Aura".into()];
        c.all_creature_types = false;
        c.power = None;
        c.toughness = None;
        c.abilities.push(enchant);
    }
    c.is_spell = o.zone == Zone::Stack;
    c.is_ring_bearer = o.zone == Zone::Battlefield
        && st
            .players
            .iter()
            .any(|p| p.ring.is_some_and(|ring| ring.bearer == Some(o.id)));
    c.permanent_cast_turn =
        (o.zone == Zone::Battlefield && o.arrived.cast.is_some()).then_some(o.arrived.turn);
    c.spent_to_cast = o.spent_to_cast;
    c.renowned = o.renowned;
    c.counters = o.counters.iter().map(|(k, n)| (*k, *n)).collect();
    c
}

/// The current characteristics of object `id` (CLAUDE.md invariant 3).
pub fn chars(st: &GameState, id: ObjectId) -> Characteristics {
    if st.object(id).zone == Zone::Battlefield
        && let Some(c) = view(st).get(&id)
    {
        return c.clone();
    }
    chars_as(st, id, st.object(id).face)
}

/// The characteristics `id`, which is not on the battlefield, would have with face `face`
/// up: what is evaluated to see whether a face can be cast or played (CR 712.8c, 712.9),
/// and what a permanent about to enter is checked against (CR 614.12).
pub fn chars_as(st: &GameState, id: ObjectId, face: u8) -> Characteristics {
    let o = st.object(id);
    // D-091: a card in another zone a static ability reaches ("instant and sorcery cards in
    // your graveyard have flashback") is in the layered view, with the face it has there
    // (CR 712.8a). Inside the walk, what is printed is all there is.
    if o.zone != Zone::Battlefield && !st.layer_cache.1.get() {
        // CR 601.3e. Any test of a proposed face must see the
        // same layers as a test for flash or an alternative cost.
        let current = if face == o.face {
            view(st).get(&id).cloned()
        } else {
            proposed_face(st, id, face)
        };
        if let Some(c) = current {
            return cdas(st, id, c);
        }
    }
    // CR 613.1, 707.10: a copy (of a spell) starts from the values it copied.
    let mut c = object_base(st, o, face);
    // A proposed face in another zone has its own base name. Name
    // stickers still apply and retain the original word positions.
    for &sticker in &o.name_stickers {
        sticker.apply(st, o.owner, &mut c.name);
    }
    // Inside the layer walk only what is printed is looked at for a card that isn't on
    // the battlefield (its types — never its power or toughness: card-db sees to that), and
    // working out its "*" could need the very view being built.
    if st.layer_cache.1.get() {
        return c;
    }
    cdas(st, id, c)
}

/// CR 604.3: characteristic-defining abilities function in every zone: the power and
/// toughness of `id`, not on the battlefield, as its own "*" says.
fn cdas(st: &GameState, id: ObjectId, mut c: Characteristics) -> Characteristics {
    let o = st.object(id);
    let own: Vec<AbilityId> = c.abilities.clone();
    for a in own.iter().map(|a| st.catalog.ability(*a)) {
        if let AbilityDef::Static {
            affected: Affected::This,
            effects,
            ..
        } = a
        {
            for e in effects {
                if let ContinuousEffect::SetPTBy { power, toughness } = e {
                    let you = if o.zone == Zone::Stack {
                        o.controller
                    } else {
                        o.owner
                    };
                    if let Some(p) = power {
                        c.power = Some(count_amount(st, p, id, you) as i32);
                    }
                    if let Some(t) = toughness {
                        c.toughness = Some(count_amount(st, t, id, you) as i32);
                    }
                }
            }
        }
    }
    // CR 122.1a. Creature cards can have counters outside the
    // battlefield. Apply them after any characteristic-defining effect.
    if o.zone != Zone::Battlefield {
        apply_stat_counters(&mut c, o);
    }
    c
}

/// CR 613.4c. Count each component independently, saturating
/// only after the complete addition (including negative counters).
fn apply_stat_counters(c: &mut Characteristics, object: &GameObject) {
    let (Some(p), Some(t)) = (c.power.as_mut(), c.toughness.as_mut()) else {
        return;
    };
    let (mut power, mut toughness) = (i64::from(*p), i64::from(*t));
    for (&kind, &n) in &object.counters {
        let (subtract, x, y) = match kind {
            CounterKind::PlusOne => (false, 1, 1),
            CounterKind::MinusOne => (true, 1, 1),
            CounterKind::Stat {
                subtract,
                power,
                toughness,
            } => (subtract, power, toughness),
            CounterKind::Named(_) => continue,
        };
        let count = if subtract {
            -i64::from(n)
        } else {
            i64::from(n)
        };
        power += count * i64::from(x);
        toughness += count * i64::from(y);
    }
    *p = power.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    *t = toughness.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
}

/// CR 603.10d. Keep the existing layered view only in games whose
/// catalog can observe losing control. Detection reads its abilities
/// even if a change also removes them or brings them back.
pub(crate) fn before_control_change(st: &GameState) -> Option<Arc<View>> {
    st.has_control_triggers
        .get_or_init(|| {
            st.catalog.defs.iter().any(|d| {
                d.abilities.iter().any(|a| {
                    matches!(a, AbilityDef::Triggered {when,..} if when.watches_control_loss()
                        || matches!(when,card_model::Trigger::OpponentGainsControlFromYou))
                })
            })
        })
        .then(|| view(st))
}

/// Notice permanents whose layered controller changed since the engine last looked, and
/// record it (summoning sickness, CR 302.6). Called by the driver after every frame step.
pub(crate) fn sync_control(st: &mut GameState, mut prior: Option<Arc<View>>) {
    // D-712. Ending a control effect can change the controller
    // of another source. Each extra pass removes at least one
    // continuous instance, so a chain of these effects is finite.
    loop {
        let v = view(st);
        let changed: Vec<(ObjectId, PlayerId)> = v
            .iter()
            .filter(|(id, c)| st.object(**id).last_controller != c.controller)
            .map(|(id, c)| (*id, c.controller))
            .collect();
        // CR 702.95e, 702.26f. A lost partner cannot return to the
        // old pairing, even when both change control together.
        let broken: Vec<_> = st
            .pairs
            .iter()
            .filter_map(|&(p, pair)| {
                pair.iter()
                    .any(|id| {
                        v.get(id)
                            .is_none_or(|c| c.controller != p || !c.is(CardType::Creature))
                    })
                    .then_some(pair[0])
            })
            .collect();
        let before = st.continuous.len();
        for &member in &broken {
            crate::actions::execute(st, crate::actions::GameAction::Unpair { member });
        }
        for (object, controller) in changed {
            if let Some(view) = &prior {
                crate::triggers::detect_lost_control(st, object, controller, view);
            }
            crate::actions::execute(
                st,
                crate::actions::GameAction::ControlChanged { object, controller },
            );
        }
        if st.continuous.len() == before && broken.is_empty() {
            break;
        }
        prior = prior.map(|_| v);
    }
    // CR 506.4: an attacking or blocking creature that stops being a creature (a God
    // whose devotion fell) is removed from combat.
    if let Some(c) = &st.combat {
        let v = view(st);
        let mut gone: Vec<ObjectId> = Vec::new();
        let participants = c
            .attackers
            .iter()
            .flat_map(|a| core::iter::once(a.attacker).chain(a.blockers.iter().copied()))
            .chain(c.blocking_without_attacker.iter().copied());
        for id in participants {
            if v.get(&id)
                .is_some_and(|ch| !ch.is(CardType::Creature) || ch.is(CardType::Battle))
                && !gone.contains(&id)
            {
                gone.push(id);
            }
        }
        for a in &c.attackers {
            if !a.destination_left
                && let Some(id) = a.planeswalker.or(a.battle)
                && a.permanent_in_combat(st).is_none()
                && !gone.contains(&id)
            {
                gone.push(id);
            }
        }
        for object in gone {
            crate::actions::execute(st, crate::actions::GameAction::RemoveFromCombat { object });
        }
    }
}

/// The current controller of `id`: layered on the battlefield (CR 613.1b), the controller of
/// a spell on the stack, otherwise its owner.
pub fn controller_of(st: &GameState, id: ObjectId) -> PlayerId {
    let o = st.object(id);
    if o.zone == Zone::Battlefield
        && let Some(c) = view(st).get(&id)
    {
        return c.controller;
    }
    o.controller
}

/// CR 122.6, 614.12. Check the recipient's own restrictions and
/// the sources already on the battlefield. An entrant isn't one of
/// the latter, even when another object enters at the same time.
pub(crate) fn accepts_counters(
    st: &GameState,
    recipient: &Characteristics,
    kind: CounterKind,
) -> bool {
    let blocked = |ability: AbilityId| match st.catalog.ability(ability) {
        AbilityDef::CantPutCounters { on, kind: ban } if ban.is_none_or(|k| k == kind) => Some(on),
        _ => None,
    };
    if recipient
        .abilities
        .iter()
        .any(|&a| matches!(blocked(a), Some(None)))
    {
        return false;
    }
    !view(st).values().any(|source| {
        source.abilities.iter().any(|&ability| {
            let Some(Some(scope)) = blocked(ability) else {
                return false;
            };
            crate::triggers::who_matches(scope.controller, recipient.controller, source.controller)
                && scope.types.iter().any(|t| recipient.is(*t))
        })
    })
}

/// CR 614.17a,c–d. Inspect the actual card before attempting to
/// modify its entry. Only active permanents impose a prohibition.
pub(crate) fn entry_prohibited(st: &GameState, id: ObjectId) -> bool {
    let Some(o) = st.objects.get(&id) else {
        return false;
    };
    if !matches!(o.zone, Zone::Graveyard | Zone::Library) || o.is_token || o.spell_copy {
        return false;
    }
    let mut before = None;
    view(st).values().any(|source| {
        source.abilities.iter().any(|&ability| {
            let AbilityDef::CantEnterFrom { cards, libraries } = st.catalog.ability(ability) else {
                return false;
            };
            if o.zone == Zone::Library && !libraries {
                return false;
            }
            let c = before.get_or_insert_with(|| chars(st, id));
            match cards {
                card_model::EntryBan::Creature => c.is(CardType::Creature),
                card_model::EntryBan::Permanent => c.is_permanent_type(),
                card_model::EntryBan::NonlandPermanent => {
                    c.is_permanent_type() && !c.is(CardType::Land)
                }
            }
        })
    })
}

/// CR 614.17. Check the affected permanent and every source as
/// they are now. Other kinds and cards outside play are unaffected.
pub(crate) fn can_remove_counters(st: &GameState, id: ObjectId, kind: CounterKind) -> bool {
    if kind != CounterKind::STUN {
        return true;
    }
    let layered = view(st);
    let Some(affected) = layered.get(&id) else {
        return true;
    };
    !layered.values().any(|source| {
        source.abilities.iter().any(|&ability| {
            matches!(st.catalog.ability(ability), AbilityDef::CantRemoveStunCounters(who)
            if crate::triggers::who_matches(*who, affected.controller, source.controller))
        })
    })
}

/// CR 608.2d, 701.68b. A chooser can use any creature
/// they control that accepts this kind of counter.
pub(crate) fn creatures_for_counters(
    st: &GameState,
    p: PlayerId,
    kind: CounterKind,
) -> Vec<ObjectId> {
    let layered = view(st);
    st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| {
            layered.get(id).is_some_and(|c| {
                c.controller == p && c.is(CardType::Creature) && accepts_counters(st, c, kind)
            })
        })
        .collect()
}

pub(crate) fn can_put_counters(st: &GameState, id: ObjectId, kind: CounterKind) -> bool {
    view(st)
        .get(&id)
        .is_some_and(|c| accepts_counters(st, c, kind))
}

/// CR 614.17, 708.8. Check the prohibition before attempting
/// to turn a permanent face up, without inspecting its hidden face.
pub(crate) fn can_turn_face_up(st: &GameState, id: ObjectId) -> bool {
    st.objects
        .get(&id)
        .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield && o.face_down.is_some())
        && !st.zones.battlefield.iter().any(|&aura| {
            st.object(aura).attached_to == Some(id)
                && abilities(st, aura)
                    .iter()
                    .any(|(_, a)| matches!(a, AbilityDef::CantTurnEnchantedFaceUp))
        })
}

/// CR 101.2, 118.3, 701.21a. Check the current layered
/// abilities of the permanent and any Equipment attached to it.
/// The caller checks the sacrificing player's control.
pub(crate) fn can_sacrifice(st: &GameState, id: ObjectId) -> bool {
    let layered = view(st);
    let Some(c) = layered.get(&id) else {
        return false;
    };
    let prevents = |card: &Characteristics, equipped| {
        card.abilities.iter().any(|&index|
        matches!(st.catalog.ability(index),AbilityDef::CantSacrifice{equipped:host} if *host==equipped))
    };
    if prevents(c, false)
        // CR 611.2a. A prohibition on an individual follows it across
        // control changes. A player's prohibition on sacrificing a
        // group applies only while that player controls the object.
        || st.lasting.iter().any(|r| (r.about==Some(id)
            || (r.controller==c.controller && r.objects.contains(&id))) && r.live(st)
            && r.abilities.iter().any(|&a|matches!(st.catalog.ability(a),AbilityDef::CantSacrifice{equipped:false})))
    {
        return false;
    }
    !(c.is(CardType::Creature)
        && st.zones.battlefield.iter().any(|&source| {
            st.object(source).attached_to == Some(id)
                && layered
                    .get(&source)
                    .is_some_and(|gear| prevents(gear, true))
        }))
}

/// The abilities `id` currently has — printed on it or given to it — with their names.
pub fn abilities(st: &GameState, id: ObjectId) -> Vec<(AbilityId, &AbilityDef)> {
    let c = chars(st, id);
    // CR 702.147a. Derive the triggered ability from each instance
    // present after layer six, including grants and keyword counters.
    let decayed = c
        .keywords
        .iter()
        .filter(|&&k| k == card_model::Keyword::Decayed)
        .map(|_| AbilityId::DECAYED_ATTACK);
    c.abilities
        .into_iter()
        .chain(decayed)
        .map(|a| (a, st.catalog.ability(a)))
        .collect()
}

/// The layered view of every permanent on the battlefield.
pub fn view(st: &GameState) -> Arc<View> {
    if let Some((generation, v)) = &*st.layer_cache.0.borrow()
        && *generation == st.generation
    {
        return v.clone();
    }
    debug_assert!(
        !st.layer_cache.1.get(),
        "the layered view was asked for while it was being worked out"
    );
    st.layer_cache.1.set(true);
    let v = Arc::new(compute(st));
    st.layer_cache.1.set(false);
    *st.layer_cache.0.borrow_mut() = Some((st.generation, v.clone()));
    v
}

/// CR 107.1b, 608.2h, 613.4. A comparison uses actual signed
/// power. Where the reference is known only from a trigger, the
/// competitors still come from the current battlefield.
pub(crate) fn has_greatest_power(
    st: &GameState,
    c: &Characteristics,
    who: card_model::Who,
    you: PlayerId,
    current: Option<&View>,
) -> bool {
    let live;
    let all = if let Some(current) = current {
        current
    } else {
        live = view(st);
        &live
    };
    let power = c.power.unwrap_or(0);
    c.is(CardType::Creature)
        && st.zones.battlefield.iter().all(|id| {
            all.get(id).is_none_or(|other| {
                !other.is(CardType::Creature)
                    || !who_is(who, other.controller, you)
                    || power >= other.power.unwrap_or(0)
            })
        })
}

/// CR 602.1, 605.1a. Activation restrictions and the source's
/// current zone do not change whether the ability exists.
pub(crate) fn has_activated_ability(st: &GameState, c: &Characteristics) -> bool {
    c.has_intrinsic_mana()
        || c.abilities.iter().any(|&id| {
            matches!(
                st.catalog.ability(id),
                AbilityDef::Activated { .. }
                    | AbilityDef::Mana { .. }
                    | AbilityDef::ExileHandForMana(_)
            )
        })
}

/// Does object `o` (with characteristics `c`) match `sel`, relative to an ability whose
/// source is `source`, controlled by `controller`?
pub fn matches(
    st: &GameState,
    sel: &Selector,
    c: &Characteristics,
    o: &GameObject,
    source: ObjectId,
    controller: PlayerId,
) -> bool {
    matches_in(st, sel, c, o, source, controller, None)
}

/// When the layer walk tests a selector, the type and controller of a
/// third permanent must come from its view. Calling chars would recurse.
fn matches_in(
    st: &GameState,
    sel: &Selector,
    c: &Characteristics,
    o: &GameObject,
    source: ObjectId,
    controller: PlayerId,
    view: Option<&View>,
) -> bool {
    let (attacking, blocking) = combat_role(st, o.id);
    let facts = Facts {
        id: o.id,
        controller: c.controller,
        owner: o.owner,
        is_token: o.is_token,
        tapped: o.tapped,
        attacking,
        blocking,
        arrival: Arrival::of(st, o.arrived),
    };
    if sel.greatest_power && !has_greatest_power(st, c, sel.controller, controller, view) {
        return false;
    }
    // "Of the chosen type": the choice of the ability's source (CR 607.2d).
    let mut sel = crate::chosen::bind_for(st, sel, source);
    // D-1795. Payment belongs to the actual cast, not its spell copies.
    if let Some(t) = sel.cast
        && t.artifact_mana
    {
        if o.zone != Zone::Stack
            || !st
                .stack_object(o.id)
                .is_some_and(|so| so.facts.paid_from.artifact > 0)
        {
            return false;
        }
        sel.to_mut().cast = Some(card_model::CastTest {
            artifact_mana: false,
            ..t
        });
    }
    // CR 601.2i. The layer walk on completion of a cast precedes
    // recording it. Later walks identify that same spell by its
    // stack object, even if a second spell was cast in response.
    if let Some(t) = sel.cast
        && (t.first_spell || t.first_from.is_some())
    {
        if o.zone != Zone::Stack
            || o.arrived.cast.is_none_or(|cast| {
                t.first_from
                    .is_some_and(|origin| !cast.from.matches_origin(o.owner == cast.by, origin))
                    || st
                        .player(cast.by)
                        .cast_history(t.first_from)
                        .next()
                        .is_some_and(|first| first.arrived.cast.and_then(|c| c.spell) != Some(o.id))
            })
        {
            return false;
        }
        sel.to_mut().cast = Some(card_model::CastTest {
            first_spell: false,
            first_from: None,
            ..t
        });
    }
    // D-1084. During a layer walk, use this view’s source controller.
    // D-1885. A battlefield move can also test actual crew
    // payments using just the source and candidate object IDs.
    if let Some(
        relation @ (card_model::CombatRelation::AttackingOpponent
        | card_model::CombatRelation::AttackingEnchantedPlayer
        | card_model::CombatRelation::CrewedSource),
    ) = sel.combat_relation
    {
        if !BattlefieldContext::default().binds(st, relation, c, o, source, controller) {
            return false;
        }
        sel.to_mut().combat_relation = None;
    }
    // CR 702.124n. Use the current object's abilities, after copies
    // and effects that remove abilities. Actual deck pairing is irrelevant.
    if sel.with_partner {
        if !c.abilities.iter().any(|&id| matches!(st.catalog.ability(id), AbilityDef::Commander(rule) if rule.is_partner())) {
            return false;
        }
        sel.to_mut().with_partner = false;
    }
    // CR 107.5, 305.6, 605.1–2. Test ability identity, never
    // activatability or the amount of mana it could produce.
    use card_model::ManaTest::{HasActivatedAbility, HasManaAbility, HasTapSymbol};
    if sel.mana_test == Some(HasActivatedAbility) {
        if !has_activated_ability(st, c) {
            return false;
        }
        sel.to_mut().mana_test = None;
    }
    if let Some(test @ (HasManaAbility | HasTapSymbol)) = sel.mana_test {
        if !c.has_intrinsic_mana()
            && !c.abilities.iter().any(|&id| {
                let ability = st.catalog.ability(id);
                if test == HasTapSymbol {
                    matches!(ability, AbilityDef::Mana { cost,.. } | AbilityDef::Activated { cost,.. } if cost.tap)
                } else {
                    matches!(ability, AbilityDef::Mana { .. }
                        | AbilityDef::ManaTrigger { .. }
                        | AbilityDef::LandManaBonus
                        | AbilityDef::ExileHandForMana(_))
                }
            })
        {
            return false;
        }
        sel.to_mut().mana_test = None;
    }
    // In a layer walk, use the current view (including hypothetical
    // changes during dependency checks). Elsewhere the permanent's
    // characteristics already carry its final attachment status.
    if let Some(view) = view
        && sel.checks_attachments()
    {
        let mut attachments = Attachments::default();
        for other in &st.zones.battlefield {
            if let Some(a) = view.get(other)
                && a.attached_to == Some(o.id)
            {
                attachments.include(
                    a.has_subtype("Aura"),
                    a.has_subtype("Equipment"),
                    a.controller == c.controller,
                );
            }
        }
        return matches_properties(&sel, c, facts, source, controller, &attachments);
    }
    if let Some(AttachmentFilter::EnchantedBy {
        other,
        controller: who,
    }) = sel.attachment
    {
        // D-1104. Neither a count nor the host's controller
        // identifies who controls each attached Aura.
        let fits =
            |a: &Characteristics| a.has_subtype("Aura") && who_is(who, a.controller, controller);
        let attached = st.zones.battlefield.iter().any(|&id| {
            (!other || source != id)
                && st.object(id).attached_to == Some(o.id)
                && match view {
                    Some(v) => v.get(&id).is_some_and(fits),
                    None => fits(&chars(st, id)),
                }
        });
        return attached && matches_properties(&sel, c, facts, source, controller, &c.attachments);
    }
    if sel.attachment == Some(AttachmentFilter::ControlledByEnchantedPlayer) {
        let enchanted = st.objects.get(&source).and_then(|a| a.attached_player);
        return matches_enchanted_controller(&sel, c, facts, source, controller, enchanted);
    }
    let host = if sel.attachment == Some(AttachmentFilter::Host) {
        st.objects.get(&source).and_then(|o| o.attached_to)
    } else {
        None
    };
    let on_host = match sel.attachment {
        Some(AttachmentFilter::OnType(kind, who)) => Some((Some(kind), who)),
        Some(AttachmentFilter::OnPermanent(who)) => Some((None, who)),
        _ => None,
    };
    if let Some((kind, who)) = on_host {
        let Some(id) = c.attached_to.filter(|id| {
            st.objects
                .get(id)
                .is_some_and(|o| o.zone == Zone::Battlefield)
        }) else {
            return false;
        };
        let fits = |h: &Characteristics| {
            kind.is_none_or(|t| h.is(t)) && who_is(who, h.controller, controller)
        };
        let ok = match view {
            Some(v) => v.get(&id).is_some_and(fits),
            None => fits(&chars(st, id)),
        };
        return ok && matches_properties(&sel, c, facts, source, controller, &c.attachments);
    }
    matches_with_host(&sel, c, facts, source, controller, host)
}

/// CR 508.5, 603.2. Keep the player and attacker identified by
/// the trigger separate from current combat and control effects.
#[derive(Clone, Copy, Default)]
pub(crate) struct BattlefieldContext<'a> {
    pub player: Option<PlayerId>,
    pub attacker: Option<ObjectId>,
    pub last_source: Option<&'a Characteristics>,
}

impl BattlefieldContext<'_> {
    pub fn matches(
        self,
        st: &GameState,
        sel: &Selector,
        c: &Characteristics,
        o: &GameObject,
        source: ObjectId,
        you: PlayerId,
    ) -> bool {
        let Some(relation) = sel.combat_relation else {
            return matches(st, sel, c, o, source, you);
        };
        if !self.binds(st, relation, c, o, source, you) {
            return false;
        }
        let mut plain = sel.clone();
        plain.combat_relation = None;
        matches(st, &plain, c, o, source, you)
    }

    fn binds(
        self,
        st: &GameState,
        relation: card_model::CombatRelation,
        c: &Characteristics,
        o: &GameObject,
        source: ObjectId,
        you: PlayerId,
    ) -> bool {
        use card_model::CombatRelation::*;
        match relation {
            ControlledByDefender | ControlledByTriggeringPlayer => {
                self.player == Some(c.controller) && st.in_game(c.controller)
            }
            SaddledSource => o.mounts_saddled.contains(&source),
            CrewedSource => o.vehicles_crewed.contains(&source),
            RequiredToAttack => st
                .combat
                .as_ref()
                .is_some_and(|combat| combat.required_attackers.contains(&o.id)),
            BlockedBySourceLki if !st.still_there(source) => self
                .last_source
                .is_some_and(|c| c.prior_blocks.contains(&o.id)),
            _ => st.combat.as_ref().is_some_and(|combat| {
                combat.attackers.iter().any(|a| match relation {
                    BlockingTriggeredAttacker => {
                        Some(a.attacker) == self.attacker && a.blockers.contains(&o.id)
                    }
                    // CR 509.1h, 508.4d. The blocked flag stays set
                    // when blockers leave. Before declarations neither
                    // status applies, even if the blockers list is empty.
                    UnblockedAttacker => {
                        a.attacker == o.id
                            && !a.blocked
                            && matches!(
                                st.turn.step,
                                crate::turn::Step::DeclareBlockers
                                    | crate::turn::Step::CombatDamage
                                    | crate::turn::Step::EndOfCombat
                            )
                    }
                    BlockingSource => a.attacker == source && a.blockers.contains(&o.id),
                    BlockedBySource | BlockedBySourceLki => {
                        a.attacker == o.id && a.blockers.contains(&source)
                    }
                    AttackingOpponent | OtherAttackingOpponent | AttackingOpponentOrWalker => {
                        (relation != OtherAttackingOpponent
                            || self.attacker.is_some_and(|id| id != o.id))
                            && a.attacker == o.id
                            && (a.attacks_player()
                                || (relation == AttackingOpponentOrWalker
                                    && a.planeswalker_in_combat(st).is_some()))
                            && a.defender != you
                            && st.in_game(a.defender)
                    }
                    AttackingEnchantedPlayer => {
                        a.attacker == o.id
                            && a.attacks_player()
                            && st
                                .objects
                                .get(&source)
                                .and_then(|aura| aura.attached_player)
                                == Some(a.defender)
                    }
                    AttackingYou | AttackingYouOrWalker => {
                        a.attacker == o.id
                            && a.defender == you
                            && (a.attacks_player()
                                || (relation == AttackingYouOrWalker
                                    && a.planeswalker_in_combat(st).is_some()))
                    }
                    ControlledByDefender
                    | ControlledByTriggeringPlayer
                    | SaddledSource
                    | CrewedSource
                    | RequiredToAttack => {
                        unreachable!()
                    }
                })
            }),
        }
    }

    pub fn matching(
        self,
        st: &GameState,
        sel: &Selector,
        source: ObjectId,
        you: PlayerId,
    ) -> Vec<ObjectId> {
        st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| self.matches(st, sel, &chars(st, id), st.object(id), source, you))
            .collect()
    }
}

/// Is `id` an attacking creature / a blocking creature right now (CR 506.4)?
pub fn combat_role(st: &GameState, id: ObjectId) -> (bool, bool) {
    match &st.combat {
        None => (false, false),
        Some(c) => (
            c.attackers.iter().any(|a| a.attacker == id),
            c.is_blocking(id),
        ),
    }
}

/// What a selector looks at besides an object's characteristics.
#[derive(Clone, Copy, Debug)]
pub struct Facts {
    pub id: ObjectId,
    pub controller: PlayerId,
    pub owner: PlayerId,
    pub is_token: bool,
    pub tapped: bool,
    pub attacking: bool,
    pub blocking: bool,
    pub arrival: Arrival,
}

/// When the object came into its zone, as a selector asks it ("entered this turn").
#[derive(Clone, Copy, Debug, Default)]
pub struct Arrival {
    pub this_turn: bool,
    pub milled: bool,
    pub from: Option<Zone>,
    /// Who cast it and from where, if it is a cast spell or what one became (D-111).
    pub cast: Option<crate::objects::CastBy>,
}

impl Arrival {
    /// An object that arrived as `a`, in the game `st`.
    pub fn of(st: &GameState, a: crate::objects::Arrived) -> Arrival {
        Arrival {
            this_turn: a.turn == st.turn.turn_number,
            milled: a.milled,
            from: a.from,
            cast: a.cast,
        }
    }
}

/// Filters a condition compares with characteristics in this walk. Every
/// alternative matters for a count in another zone (CR 613.8a, D-120).
fn counted_selectors(a: &Amount) -> &[Selector] {
    match a {
        Amount::Count(s)
        | Amount::Among { of: s, .. }
        | Amount::MostControlled { of: s, .. }
        | Amount::FewestControlled { of: s, .. }
        | Amount::BattlefieldAndGraveyards(s)
        | Amount::Greatest { of: s, .. } => core::slice::from_ref(s),
        Amount::CountPair { filters, .. } | Amount::ExtremeCountPair { filters, .. } => {
            filters.as_slice()
        }
        Amount::CardsIn { cards, .. } | Amount::InGraveyards { cards, .. } => cards,
        Amount::Calc(base, _) => counted_selectors(base),
        Amount::IfAtLeast { test, .. } => counted_selectors(test),
        _ => &[],
    }
}

/// CR 613.8a. Changing a property can change a count even when every
/// object still matches the selector, e.g. colors among permanents.
fn counts_in_layer(a: &Amount, layer: Layer) -> bool {
    use card_model::Aggregate;
    match a {
        Amount::InGraveyards {
            what:
                card_model::GraveyardProperty::CardTypes | card_model::GraveyardProperty::PermanentTypes,
            ..
        }
        | Amount::Among {
            what: Aggregate::CardTypes | Aggregate::CreatureTypes | Aggregate::MostSameCreatureType,
            ..
        } => layer == Layer::L4,
        Amount::Among {
            what: Aggregate::Colors,
            ..
        } => layer == Layer::L5,
        Amount::Calc(base, _) => counts_in_layer(base, layer),
        Amount::IfAtLeast { test, .. } => counts_in_layer(test, layer),
        _ => false,
    }
}

/// A card in another zone can have characteristics modified by
/// continuous effects (CR 613.1). Where an effect needs its current
/// P/T, evaluate its defining ability too, outside the layer walk.
fn card_view<'v>(
    st: &GameState,
    layered: &'v View,
    id: ObjectId,
    by_pt: bool,
) -> alloc::borrow::Cow<'v, Characteristics> {
    use alloc::borrow::Cow;
    if by_pt {
        Cow::Owned(chars(st, id))
    } else if let Some(c) = layered.get(&id) {
        Cow::Borrowed(c)
    } else {
        let o = st.object(id);
        Cow::Owned(Characteristics::of_face(st, id, o.face, o.owner))
    }
}

/// D-144. Preserve distinct values across the entire selection.
/// Each card is considered once, even for overlapping alternatives.
fn graveyard_property(
    st: &GameState,
    layered: &View,
    cards: &[Selector],
    what: card_model::GraveyardProperty,
    walk: Option<&Walk<'_>>,
    source: ObjectId,
    you: PlayerId,
) -> u32 {
    use alloc::collections::BTreeSet;
    use card_model::GraveyardProperty::*;
    if what == Represented {
        return cards
            .iter()
            .filter(|&filter| {
                count_cards(
                    st,
                    card_model::CardZone::Graveyard,
                    core::slice::from_ref(filter),
                    source,
                    you,
                    layered,
                ) > 0
            })
            .count() as u32;
    }
    // During the layer walk use its own view and card_stats
    // below. Outside it chars() can compute CDAs directly.
    let by_pt =
        (what == GreatestPower && walk.is_none()) || cards.iter().any(Selector::looks_at_pt);
    let mut types = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut values = BTreeSet::new();
    let mut total = 0;
    for p in &st.players {
        for &id in st.zones.list(Zone::Graveyard, p.id) {
            let o = st.object(id);
            if o.is_token || o.spell_copy {
                continue;
            }
            let c = card_view(st, layered, id, by_pt);
            if !cards.is_empty() && !cards.iter().any(|s| matches(st, s, &c, o, source, you)) {
                continue;
            }
            match what {
                CardTypes | PermanentTypes => types.extend(c.card_types.iter().copied()),
                Names if !c.name.is_empty() => {
                    names.insert(c.name.clone());
                }
                Names => (),
                ManaValues => {
                    values.insert(c.mana_value());
                }
                TotalManaValue => total += c.mana_value(),
                GreatestPower => {
                    let power = match walk {
                        Some(walk) => walk.card_stats(id, c.into_owned(), layered).0,
                        None => c.power.unwrap_or(0),
                    };
                    total = total.max(power.max(0) as u32);
                }
                Represented => unreachable!("checked per filter"),
            }
        }
    }
    match what {
        CardTypes => types.len() as u32,
        PermanentTypes => types
            .iter()
            .filter(|t| !matches!(t, CardType::Instant | CardType::Sorcery | CardType::Kindred))
            .count() as u32,
        Names => names.len() as u32,
        ManaValues => values.len() as u32,
        TotalManaValue | GreatestPower => total,
        Represented => unreachable!("checked per filter"),
    }
}

/// CR 613.1, 611.3a (2026-11-06). Count each card once even if it matches several
/// alternatives. A static effect can reach into another zone (D-091). Use the view
/// being built there too, without starting a second walk or evaluating a card's
/// characteristic-defining P/T unless the filter actually asks for it.
fn count_cards(
    st: &GameState,
    zone: card_model::CardZone,
    cards: &[Selector],
    source: ObjectId,
    controller: PlayerId,
    layered: &View,
) -> u32 {
    use card_model::CardZone;
    let by_pt = cards.iter().any(Selector::looks_at_pt);
    let fits = |&&id: &&ObjectId| {
        let o = st.object(id);
        // CR 111.6, 111.7. A token is never a card, even before the
        // state-based action that removes it from a graveyard.
        if zone != CardZone::Battlefield && (o.is_token || o.spell_copy) {
            return false;
        }
        if cards.is_empty() {
            return true;
        }
        let c = card_view(st, layered, id, by_pt);
        cards
            .iter()
            .any(|s| matches_in(st, s, &c, o, source, controller, Some(layered)))
    };
    let zone = match zone {
        CardZone::Hand => Zone::Hand,
        CardZone::Library => Zone::Library,
        CardZone::Graveyard => Zone::Graveyard,
        // CR 406.3. Knowing a face-down card's identity does not
        // make its characteristics available to a general count.
        CardZone::Exile => {
            return st
                .zones
                .exile
                .iter()
                .filter(|&&id| crate::copy::is_face_up_card(st.object(id)))
                .filter(fits)
                .count() as u32;
        }
        // Shared zone. An emblem is not a card (CR 114.3).
        CardZone::Command => {
            return st
                .zones
                .command
                .iter()
                .filter(|&&id| st.object(id).emblem.is_none())
                .filter(fits)
                .count() as u32;
        }
        CardZone::Battlefield => return st.zones.battlefield.iter().filter(fits).count() as u32,
    };
    st.players
        .iter()
        .map(|p| st.zones.list(zone, p.id).iter().filter(fits).count() as u32)
        .sum()
}

/// CR 611.3a, 613.1. A resolving instruction supplies the finished view,
/// while static amounts use the current walk. Never include cards in other
/// zones just because the walk has computed their characteristics too.
pub(crate) fn permanents_matching<'a>(
    st: &'a GameState,
    layered: &'a View,
    of: &'a Selector,
    source: ObjectId,
    controller: PlayerId,
) -> impl Iterator<Item = &'a Characteristics> {
    st.zones.battlefield.iter().filter_map(move |id| {
        let c = layered.get(id)?;
        matches_in(st, of, c, st.object(*id), source, controller, Some(layered)).then_some(c)
    })
}

/// D-135. CR 107.1b: include negative powers when comparing or adding.
/// Apply the zero floor to the result of a sum.
fn among<'a>(
    st: &GameState,
    you: PlayerId,
    permanents: impl Iterator<Item = &'a Characteristics>,
    what: card_model::Aggregate,
) -> u32 {
    use card_model::{Aggregate as A, Measure};
    fn different<T: Ord>(values: impl Iterator<Item = T>) -> u32 {
        values.collect::<alloc::collections::BTreeSet<_>>().len() as u32
    }
    let name = |c: &'a Characteristics| (!c.name.is_empty()).then_some(c.name.as_str());
    match what {
        A::Different(Measure::Power) => different(permanents.filter_map(|c| c.power)),
        A::Different(Measure::Toughness) => different(permanents.filter_map(|c| c.toughness)),
        A::Different(Measure::ColorCount) => different(permanents.map(|c| c.colors.len())),
        A::Different(Measure::ManaValue) => different(permanents.map(Characteristics::mana_value)),
        A::Controllers => different(permanents.map(|c| c.controller)),
        // D-2493. Include opponents with no matching permanent.
        // Evaluate once against the same layered view for every seat.
        A::OpponentsWithFewer => {
            let mut counts = alloc::vec![0usize;st.players.len()];
            for c in permanents {
                counts[c.controller.index()] += 1;
            }
            st.players
                .iter()
                .filter(|p| {
                    !p.has_lost && p.id != you && counts[p.id.index()] < counts[you.index()]
                })
                .count() as u32
        }
        A::Names => different(permanents.filter_map(name)),
        A::MostSameName => {
            let mut by_name = BTreeMap::new();
            for n in permanents.filter_map(name) {
                *by_name.entry(n).or_insert(0) += 1;
            }
            by_name.into_values().max().unwrap_or(0)
        }
        A::Colors => different(permanents.flat_map(|c| &c.colors)),
        A::CardTypes => different(permanents.flat_map(|c| &c.card_types)),
        A::MostSameCreatureType => {
            // CR 205.3m, 702.73a. Changelings count once even in
            // groups corresponding to their printed subtypes.
            let mut by_type = BTreeMap::new();
            let mut all = 0;
            for c in permanents {
                if c.all_creature_types {
                    all += 1;
                    continue;
                }
                for (i, t) in c.subtypes.iter().enumerate() {
                    if card_model::is_creature_type(t) && !c.subtypes[..i].contains(t) {
                        *by_type.entry(t).or_insert(0) += 1;
                    }
                }
            }
            all + by_type.into_values().max().unwrap_or(0)
        }
        A::CreatureTypes => {
            let mut types = alloc::collections::BTreeSet::new();
            for c in permanents {
                if c.all_creature_types {
                    return card_model::CREATURE_TYPES.len() as u32;
                }
                types.extend(
                    c.subtypes
                        .iter()
                        .filter(|t| card_model::is_creature_type(t)),
                );
            }
            types.len() as u32
        }
        A::TotalManaValue => permanents.map(Characteristics::mana_value).sum(),
        A::TotalToughness => nonnegative_total(permanents.filter_map(|c| c.toughness)),
        A::Counters(kind) => permanents
            .flat_map(|c| &c.counters)
            .filter(|(k, _)| kind.is_none_or(|kind| kind == *k))
            .map(|(_, n)| *n)
            .sum(),
    }
}

/// CR 608.2h. Compare current types and controllers in the same
/// layer view. Only players still in the game can contribute.
fn players_with_more(
    st: &GameState,
    layered: &View,
    kind: CardType,
    controller: PlayerId,
    margin: u8,
) -> u32 {
    let mut counts = alloc::vec![0u32;st.players.len()];
    for id in &st.zones.battlefield {
        if let Some(c) = layered.get(id)
            && c.is(kind)
        {
            counts[c.controller.index()] += 1;
        }
    }
    let mine = counts[controller.index()];
    st.players
        .iter()
        .filter(|p| !p.has_lost && counts[p.id.index()].saturating_sub(mine) >= u32::from(margin))
        .count() as u32
}

fn control_extreme(
    st: &GameState,
    layered: &View,
    of: &Selector,
    players: Who,
    source: ObjectId,
    controller: PlayerId,
    minimum: bool,
) -> u32 {
    let counts = st
        .players
        .iter()
        .filter(|p| !p.has_lost && who_is(players, p.id, controller))
        .map(|p| {
            permanents_matching(st, layered, of, source, p.id)
                .filter(|c| c.controller == p.id)
                .count() as u32
        });
    if minimum { counts.min() } else { counts.max() }.unwrap_or(0)
}

/// CR 400.7, 611.3a. The specific source must still be a permanent.
pub(crate) fn source_matches(
    st: &GameState,
    layered: &View,
    what: &Selector,
    alternative: Option<&Selector>,
    source: ObjectId,
    you: PlayerId,
) -> bool {
    (st.zones.battlefield.contains(&source)
        && layered.get(&source).is_some_and(|c| {
            matches_in(st, what, c, st.object(source), source, you, Some(layered))
        }))
        || alternative.is_some_and(|other| {
            permanents_matching(st, layered, other, source, you)
                .next()
                .is_some()
        })
}

pub(crate) fn opponent_controls_more(
    st: &GameState,
    layered: &View,
    of: &Selector,
    source: ObjectId,
    you: PlayerId,
) -> bool {
    control_extreme(st, layered, of, Who::Opponent, source, you, false)
        > control_extreme(st, layered, of, Who::You, source, you, false)
}

/// CR 107.1b. Compare actual signed life totals.
pub(crate) fn opponent_has_more_life(st: &GameState, you: PlayerId) -> bool {
    st.players
        .iter()
        .any(|p| !p.has_lost && p.id != you && p.life > st.player(you).life)
}

/// D-142. A comparison uses the actual signed life total, even
/// during resolution before the next state-based actions (CR 107.1b).
pub(crate) fn compare_players(
    st: &GameState,
    you: PlayerId,
    test: card_model::PlayerComparison,
) -> bool {
    use card_model::PlayerComparison::*;
    let life = i64::from(st.player(you).life);
    let starting = i64::from(st.config.starting_life);
    let mut opponents = st.players.iter().filter(|p| !p.has_lost && p.id != you);
    match test {
        LifeAtLeastStartingPlus(n) => life >= starting + i64::from(n),
        LifeBelowStarting => life < starting,
        LifeAtMostHalfStarting => life * 2 <= starting,
        // D-453. The turn ledger includes losses before a player
        // left the game (CR 800.4i). Never add opponents together.
        LostLifeThisTurn { opponent, at_least } => st
            .players
            .iter()
            .any(|p| (!opponent || p.id != you) && p.life_lost_this_turn >= at_least),
        YourFirstTurns(n) => {
            st.turn.active == you && (1..=n).contains(&st.player(you).turns_started)
        }
        OpponentHasLessLife => opponents.any(|p| i64::from(p.life) < life),
        MoreCardsInHandThanEachOpponent => opponents
            .all(|p| st.zones.hands[p.id.index()].len() < st.zones.hands[you.index()].len()),
        OpponentHasMoreCardsInHand => opponents
            .any(|p| st.zones.hands[p.id.index()].len() > st.zones.hands[you.index()].len()),
    }
}

// CR 608.2h, 611.3a. Evaluate both counts in the same layer view.
fn count_pair(
    st: &GameState,
    layered: &View,
    zones: &[card_model::CardZone; 2],
    filters: &[Selector; 2],
    source: ObjectId,
    controller: PlayerId,
    combine: fn(u32, u32) -> u32,
) -> u32 {
    let count = |i: usize| {
        count_cards(
            st,
            zones[i],
            core::slice::from_ref(&filters[i]),
            source,
            controller,
            layered,
        )
    };
    combine(count(0), count(1))
}

fn battlefield_and_graveyards(
    st: &GameState,
    layered: &View,
    of: &Selector,
    source: ObjectId,
    controller: PlayerId,
) -> u32 {
    permanents_matching(st, layered, of, source, controller).count() as u32
        + count_cards(
            st,
            card_model::CardZone::Graveyard,
            core::slice::from_ref(of),
            source,
            controller,
            layered,
        )
}

/// Is `player` `who`, relative to `you`?
fn who_is(who: card_model::Who, player: PlayerId, you: PlayerId) -> bool {
    match who {
        card_model::Who::Any => true,
        card_model::Who::You => player == you,
        card_model::Who::Opponent => player != you,
    }
}

/// CR 107.1b (2026-11-06). For a nonnegative amount, clamp only the final sum.
pub(crate) fn nonnegative_total(values: impl Iterator<Item = i32>) -> u32 {
    values
        .map(i64::from)
        .sum::<i64>()
        .clamp(0, i64::from(u32::MAX)) as u32
}

pub(crate) fn total_power(st: &GameState, ids: &[ObjectId]) -> u32 {
    nonnegative_total(ids.iter().filter_map(|&id| chars(st, id).power))
}

/// CR 700.8a–c. Track which of the sixteen subsets of roles can be
/// filled. Extend only subsets reachable before considering this creature,
/// so even a changeling can fill at most one slot. No player choices.
fn party_size<C: core::borrow::Borrow<Characteristics>>(
    cards: impl Iterator<Item = C>,
    player: PlayerId,
) -> u32 {
    const ROLES: [&str; 4] = ["Cleric", "Rogue", "Warrior", "Wizard"];
    let mut fills = [false; 16];
    fills[0] = true;
    let mut best = 0;
    for card in cards {
        let c = card.borrow();
        if c.controller != player || !c.is(CardType::Creature) {
            continue;
        }
        let before = fills;
        for (i, role) in ROLES.iter().enumerate() {
            if c.has_subtype(role) {
                for (subset, possible) in before.iter().enumerate() {
                    if *possible {
                        let next = subset | (1 << i);
                        fills[next] = true;
                        best = best.max(next.count_ones());
                    }
                }
            }
        }
        if best == 4 {
            break;
        }
    }
    best
}

/// D-1725. Reduce each term as we go. Saturating a total of
/// counters of different kinds first could reverse its parity.
pub(crate) fn counter_remainder(
    counts: impl Iterator<Item = u32>,
    divisor: core::num::NonZeroU32,
) -> u32 {
    let d = u64::from(divisor.get());
    counts.fold(0u64, |subtotal, n| (subtotal + u64::from(n)) % d) as u32
}

/// CR 700.5a. The current controller and mana cost reflect layers
/// one through three. Read the modifier before any ability loss.
/// No supported text change rewrites this unconditional bonus.
fn devotion(
    st: &GameState,
    id: ObjectId,
    c: &Characteristics,
    colors: &[card_model::Color],
) -> u32 {
    let o = st.object(id);
    let base = crate::copy::base(st, id, o.face, o.controller);
    let bonus = base
        .abilities
        .iter()
        .filter(|&&a| matches!(st.catalog.ability(a), AbilityDef::DevotionBonus))
        .count() as u32;
    c.mana_cost
        .as_ref()
        .map_or(0, |m| m.devotion(colors))
        .saturating_add(bonus)
}

/// CR 601.2i. Compare only characteristics captured as this spell was cast.
pub(crate) fn cast_matches(
    st: &GameState,
    l: &crate::triggers::Lki,
    spells: &[card_model::Selector],
    source: ObjectId,
    controller: PlayerId,
) -> bool {
    // D-2405. Compare "other" with the actual stack
    // identity of this cast, even if the spell is gone.
    let facts = Facts {
        id: l.arrived.cast.and_then(|cast| cast.spell).unwrap_or(source),
        controller: l.controller,
        owner: l.owner,
        is_token: l.is_token,
        tapped: false,
        attacking: false,
        blocking: false,
        arrival: Arrival::of(st, l.arrived),
    };
    spells.is_empty()
        || spells
            .iter()
            .any(|s| matches_parts(s, &l.chars, facts, source, controller))
}

/// An amount read off the battlefield ("the number of …", "the total power of …"); 0 for
/// amounts that depend on a resolving spell or ability.
pub fn count_amount(
    st: &GameState,
    a: &card_model::Amount,
    source: ObjectId,
    controller: PlayerId,
) -> u32 {
    count_amount_from(st, a, source, controller, None)
}

/// CR 608.2h: the source's own attachment relationship survives it
/// leaving. A host must still be the same permanent on the battlefield.
pub(crate) fn count_matching(
    st: &GameState,
    sel: &Selector,
    source: ObjectId,
    controller: PlayerId,
    lki: Option<&Characteristics>,
) -> u32 {
    if let Some(last) = lki {
        match sel.attachment {
            Some(AttachmentFilter::OnSource) => return last.attachments.count(sel),
            Some(AttachmentFilter::Host) => {
                let Some(id) = last.attached_to.filter(|id| {
                    st.objects
                        .get(id)
                        .is_some_and(|o| o.zone == Zone::Battlefield)
                }) else {
                    return 0;
                };
                let mut bare = sel.clone();
                bare.attachment = None;
                return u32::from(matches(
                    st,
                    &bare,
                    &chars(st, id),
                    st.object(id),
                    source,
                    controller,
                ));
            }
            _ => {}
        }
    }
    matching(st, sel, source, controller).len() as u32
}

pub(crate) fn linked_card_count(st: &GameState, source: ObjectId, card: CardDefId) -> u32 {
    st.linked_exile(source, card)
        .filter(|&id| crate::copy::is_card(st.object(id)))
        .count() as u32
}

fn graveyard_size(st: &GameState, p: PlayerId) -> u32 {
    st.zones
        .list(Zone::Graveyard, p)
        .iter()
        .filter(|&&id| {
            let o = st.object(id);
            !o.is_token && !o.spell_copy
        })
        .count() as u32
}

pub(crate) fn count_amount_from(
    st: &GameState,
    a: &Amount,
    source: ObjectId,
    controller: PlayerId,
    lki: Option<&Characteristics>,
) -> u32 {
    use card_model::Amount;
    match a {
        Amount::Fixed(n) => *n,
        Amount::Count(sel) => count_matching(st, sel, source, controller, lki),
        Amount::HaveRingBearer => u32::from(st.ring_bearer(controller).is_some()),
        Amount::TemptationsAsBearer => st
            .player(controller)
            .ring
            .filter(|_| st.ring_bearer(controller) == Some(source))
            .map_or(0, |r| r.times),
        Amount::EnduringStory => u32::from(st.player(controller).enduring_story),
        Amount::CitysBlessing => u32::from(st.player(controller).citys_blessing),
        Amount::Monarch(who) => u32::from(
            st.monarch
                .is_some_and(|p| crate::triggers::who_matches(*who, p, controller)),
        ),
        Amount::AllAttackersDeclared => st
            .players
            .iter()
            .map(|p| p.attackers_declared_this_turn.len() as u32)
            .sum(),
        Amount::CastTotalManaSpent | Amount::CastManaType(_) | Amount::Converge => {
            let paid = st
                .objects
                .get(&source)
                .map(|o| o.spent_to_cast)
                .or_else(|| lki.map(|c| c.spent_to_cast))
                .unwrap_or_default();
            match a {
                Amount::Converge => paid.colors(),
                Amount::CastManaType(kind) => paid.amounts[kind.index()],
                _ => paid.total(),
            }
        }
        Amount::NoncombatDamageOfColor(c) => st
            .player(controller)
            .noncombat_damage_by_color
            .get(c)
            .copied()
            .unwrap_or(0),
        Amount::DamageToOpponents | Amount::NoncombatDamageToOpponents => st
            .players
            .iter()
            .filter(|p| p.id != controller)
            .map(|p| {
                if matches!(a, Amount::DamageToOpponents) {
                    p.damage_received_this_turn
                } else {
                    p.noncombat_damage_received_this_turn
                }
            })
            .fold(0, u32::saturating_add),
        Amount::MaxOpponentDamageThisTurn => st
            .opponents(controller)
            .into_iter()
            .map(|p| st.player(p).damage_received_this_turn)
            .max()
            .unwrap_or(0),
        Amount::AttackersDeclared => {
            st.player(controller).attackers_declared_this_turn.len() as u32
        }
        Amount::TotalPower(sel) => nonnegative_total(
            permanents_matching(st, &view(st), sel, source, controller).filter_map(|c| c.power),
        ),
        Amount::Among { of, what } => among(
            st,
            controller,
            permanents_matching(st, &view(st), of, source, controller),
            *what,
        ),
        Amount::CountPair { zones, filters } => count_pair(
            st,
            &view(st),
            zones,
            filters,
            source,
            controller,
            u32::saturating_add,
        ),
        Amount::ExtremeCountPair {
            zones,
            filters,
            greatest,
        } => count_pair(
            st,
            &view(st),
            zones,
            filters,
            source,
            controller,
            if *greatest { u32::max } else { u32::min },
        ),
        Amount::BattlefieldAndGraveyards(of) => {
            battlefield_and_graveyards(st, &view(st), of, source, controller)
        }
        Amount::PlayersWithMore { kind, margin } => {
            players_with_more(st, &view(st), *kind, controller, *margin)
        }
        Amount::MostControlled { players, of } => {
            control_extreme(st, &view(st), of, *players, source, controller, false)
        }
        Amount::FewestControlled { players, of } => {
            control_extreme(st, &view(st), of, *players, source, controller, true)
        }
        Amount::Revolt => u32::from(st.player(controller).permanent_left_this_turn),
        Amount::Void => u32::from(st.void_this_turn),
        Amount::CastThisTurnFrom(origin) => st.player(controller).casts_this_turn_from(*origin),
        Amount::CastThisTurn {
            by,
            spells,
            from_your_hand,
            card_types,
        } => {
            // CR 601.2i, 608.2i. Only NoteCast records a spell. This
            // is its snapshot, regardless of where its card ended up.
            let casts = st
                .players
                .iter()
                .filter(|p| who_is(*by, p.id, controller))
                .flat_map(|p| p.cast_this_turn.iter())
                .filter(|l| {
                    if *from_your_hand
                        && (l.owner != controller
                            || !l
                                .arrived
                                .cast
                                .is_some_and(|c| c.by == controller && c.from == Zone::Hand))
                    {
                        return false;
                    }
                    cast_matches(st, l, spells, source, controller)
                });
            if *card_types {
                casts
                    .flat_map(|l| &l.chars.card_types)
                    .collect::<alloc::collections::BTreeSet<_>>()
                    .len() as u32
            } else {
                casts.count() as u32
            }
        }
        // D-601. CR 608.2h. Each opponent still in the game
        // contributes at most one to each count. Use the land's
        // controller at entry even if it moved again or changed hands.
        // CR 800.4i. Previously dealt damage still counts,
        // even if that damage eliminated this opponent.
        Amount::OpponentsDealtCombatDamage => st
            .players
            .iter()
            .filter(|p| p.id != controller && p.took_combat_damage_this_turn)
            .count() as u32,
        Amount::PlayersWithHandAtMost(n) | Amount::OpponentsWithHandAtMost(n) => {
            st.players
                .iter()
                .filter(|p| {
                    !p.has_lost
                        && (p.id != controller || matches!(a, Amount::PlayersWithHandAtMost(_)))
                        && st.zones.hands[p.id.index()].len() <= *n as usize
                })
                .count() as u32
        }
        Amount::OpponentsWithLargerHands => st
            .players
            .iter()
            .filter(|p| {
                !p.has_lost
                    && p.id != controller
                    && st.zones.hands[p.id.index()].len() > st.zones.hands[controller.index()].len()
            })
            .count() as u32,
        // CR 903.8. Tax is tracked on each card. This count
        // sums the controller's command-zone casts of all partners.
        Amount::LinkedCardCount => st
            .objects
            .get(&source)
            .filter(|o| o.zone == Zone::Battlefield)
            .map_or(0, |_| {
                linked_card_count(st, source, crate::copy::text_card(st, source))
            }),
        Amount::CommanderCasts => st
            .commanders
            .iter()
            .filter(|(p, _)| *p == controller)
            .filter_map(|(_, id)| st.player(controller).commander_casts.get(id).copied())
            .fold(0u32, u32::saturating_add),
        // CR 800.4i. Departed players' earlier actions still count.
        Amount::DiscardsThisTurn(who) => st
            .players
            .iter()
            .filter(|p| crate::triggers::who_matches(*who, p.id, controller))
            .map(|p| p.discarded_this_turn)
            .fold(0u32, u32::saturating_add),
        Amount::PlayersWhoDiscardedThisTurn => st
            .players
            .iter()
            .filter(|p| p.discarded_this_turn != 0)
            .count() as u32,
        Amount::AllSacrificedThisTurn(kind) => st
            .players
            .iter()
            .filter_map(|p| p.sacrifices_this_turn.get(kind).copied())
            .fold(0u32, u32::saturating_add),
        Amount::SacrificedThisTurn(kind) => st
            .player(controller)
            .sacrifices_this_turn
            .get(kind)
            .copied()
            .unwrap_or(0),
        Amount::PlaneswalkerActivationsThisTurn => {
            st.player(controller).planeswalker_activations.len() as u32
        }
        Amount::OpponentDrawsThisTurn => st
            .players
            .iter()
            .filter(|p| !p.has_lost && p.id != controller)
            .map(|p| p.drawn_this_turn)
            .fold(0u32, u32::saturating_add),
        Amount::LifeBelowStarting => (i64::from(st.config.starting_life)
            - i64::from(st.player(controller).life))
        .max(0) as u32,
        Amount::OpponentsWithDraws(n) => st
            .players
            .iter()
            .filter(|p| !p.has_lost && p.id != controller && p.drawn_this_turn >= *n)
            .count() as u32,
        // CR 508.6. In individual-turn formats only the active player
        // controls attackers. Each direct, current destination counts once.
        Amount::PlayersBeingAttacked(scope) => {
            use card_model::AttackCount;
            st.combat
                .as_ref()
                .filter(|_| *scope != AttackCount::ByYou || controller == st.turn.active)
                .map_or(0, |combat| {
                    combat
                        .attackers
                        .iter()
                        .filter(|a| a.attacks_player() && a.has_destination(st))
                        .map(|a| a.defender)
                        .filter(|p| *scope == AttackCount::Players || *p != controller)
                        .collect::<alloc::collections::BTreeSet<_>>()
                        .len() as u32
                })
        }
        // CR 508.1b, 508.4, 702.121. Consult the declaration,
        // including attackers that subsequently left combat.
        Amount::OpponentsAttackedThisCombat => st
            .combat
            .as_ref()
            .filter(|_| controller == st.turn.active)
            .map_or(0, |combat| {
                combat
                    .declared
                    .iter()
                    .filter(|attack| attack.attacks_player())
                    .map(|attack| attack.defender)
                    .collect::<alloc::collections::BTreeSet<_>>()
                    .len() as u32
            }),
        // CR 508.1, 608.2i, 800.4i. Both sets retain declarations
        // across combats, control changes and player elimination.
        Amount::OpponentsAttackedThisTurn => {
            let attackers = &st.player(controller).attackers_declared_this_turn;
            st.players
                .iter()
                .filter(|p| p.id != controller && !p.attacked_by_this_turn.is_disjoint(attackers))
                .count() as u32
        }
        Amount::OpponentsWithLandEntries(n) => st
            .players
            .iter()
            .filter(|p| !p.has_lost && p.id != controller)
            .filter(|p| {
                st.zone_entries
                    .iter()
                    .filter(|e| {
                        e.to == Zone::Battlefield
                            && e.lki.controller == p.id
                            && e.lki.chars.is(CardType::Land)
                    })
                    .take(*n as usize)
                    .count()
                    == *n as usize
            })
            .count() as u32,
        Amount::MostDrawnThisTurn(players) => st
            .players
            .iter()
            .filter(|p| !p.has_lost && who_is(*players, p.id, controller))
            .map(|p| p.drawn_this_turn)
            .max()
            .unwrap_or(0),
        Amount::StartingLife => st.config.starting_life.max(0) as u32,
        Amount::CompletedDungeons => st.player(controller).completed_dungeons,
        Amount::HasInitiative => u32::from(st.initiative == Some(controller)),
        Amount::AllCardsInExile | Amount::CardsInExileOwnedBy(_) => st
            .zones
            .exile
            .iter()
            .filter(|&&id| {
                let card = st.object(id);
                crate::copy::is_card(card)
                    && match a {
                        Amount::CardsInExileOwnedBy(who) => who_is(*who, card.owner, controller),
                        _ => true,
                    }
            })
            .count() as u32,
        // D-1887. Ownership and number of counters do not rely on
        // the card's characteristics (even if the card is face down).
        Amount::OwnedExileWithCounter(kind) => st
            .zones
            .exile
            .iter()
            .filter(|&&id| {
                let card = st.object(id);
                crate::copy::is_card(card)
                    && card.owner == controller
                    && card.counters_of(*kind) > 0
            })
            .count() as u32,
        Amount::YourSpeed => u32::from(st.player(controller).speed),
        Amount::LargestHand(players) => st
            .players
            .iter()
            .filter(|p| !p.has_lost && who_is(*players, p.id, controller))
            .map(|p| st.zones.hands[p.id.index()].len() as u32)
            .max()
            .unwrap_or(0),
        Amount::InGraveyards { cards, what } => {
            graveyard_property(st, &view(st), cards, *what, None, source, controller)
        }
        Amount::ChosenGraveyardSize => crate::chosen::of_source(st, source)
            .iter()
            .find_map(|choice| match choice {
                card_model::Chosen::Player(seat) => Some(PlayerId(*seat)),
                _ => None,
            })
            .filter(|&p| st.in_game(p))
            .map_or(0, |p| graveyard_size(st, p)),
        Amount::LargestGraveyard(players) => st
            .players
            .iter()
            .filter(|p| !p.has_lost && who_is(*players, p.id, controller))
            .map(|p| graveyard_size(st, p.id))
            .max()
            .unwrap_or(0),
        Amount::CardsIn { zone, cards } => {
            count_cards(st, *zone, cards, source, controller, &view(st))
        }
        // CR 400.7, 608.2i: what came into the zone since this turn began, each as it last
        // existed before (as it entered, for the battlefield), whether it is still there.
        Amount::EnteredThisTurn { to, from, what } => {
            let (to, from) = (Zone::from_affect(*to), from.map(Zone::from_affect));
            st.zone_entries
                .iter()
                .filter(|e| e.to == to && (from.is_none() || e.from == from))
                .filter(|e| {
                    what.is_empty()
                        || what.iter().any(|sel| {
                            // Never "another" than itself: the object it was counts as the
                            // source too (a dying source is not "another creature").
                            if sel.other && e.old == Some(source) {
                                return false;
                            }
                            let l = &e.lki;
                            let facts = Facts {
                                id: e.new,
                                controller: l.controller,
                                owner: l.owner,
                                is_token: l.is_token,
                                tapped: l.tapped,
                                attacking: l.attacking,
                                blocking: l.blocking,
                                // CR 608.2i. The record is for this turn. Its
                                // origin is the actual one after replacements,
                                // even if the card has moved again (D-2447).
                                arrival: Arrival {
                                    this_turn: true,
                                    milled: false,
                                    from: e.from,
                                    cast: None,
                                },
                            };
                            let sel = crate::chosen::bind_for(st, sel, source);
                            matches_parts(&sel, &l.chars, facts, source, controller)
                        })
                })
                .count() as u32
        }
        Amount::Calc(base, card_model::Calc::Remainder(d))
            if matches!(base.as_ref(), Amount::AllCountersOnThis) =>
        {
            st.objects
                .get(&source)
                .filter(|o| o.zone == Zone::Battlefield)
                .map_or(0, |o| counter_remainder(o.counters.values().copied(), *d))
        }
        Amount::Calc(base, op) => op.apply(count_amount_from(st, base, source, controller, lki)),
        Amount::IfAtLeast {
            test,
            at_least,
            then,
            otherwise,
        } => {
            if count_amount_from(st, test, source, controller, lki) >= *at_least {
                *then
            } else {
                *otherwise
            }
        }
        // CR 205.3i, 305.7. Each requested combination of subtypes
        // must occur on a single land. Use current characteristics.
        Amount::ControlsLands(groups) => u32::from(groups.iter().all(|types| {
            st.zones.battlefield.iter().any(|&id| {
                let land = chars(st, id);
                land.controller == controller
                    && land.is(CardType::Land)
                    && types.iter().all(|t| {
                        land.has_subtype(t) || (t == "Urza's" && land.has_subtype("Urza’s"))
                    })
            })
        })),
        Amount::Party => party_size(
            st.zones.battlefield.iter().map(|&id| chars(st, id)),
            controller,
        ),
        // CR 305.6 / "domain".
        Amount::Domain => {
            let mut types: Vec<card_model::BasicLandType> = Vec::new();
            for &id in &st.zones.battlefield {
                let c = chars(st, id);
                if c.controller == controller && c.is(CardType::Land) {
                    for t in &c.land_types {
                        if !types.contains(t) {
                            types.push(*t);
                        }
                    }
                }
            }
            types.len() as u32
        }
        // CR 700.5.
        Amount::Devotion(colors) => st
            .zones
            .battlefield
            .iter()
            .map(|&id| (id, chars(st, id)))
            .filter(|(_, c)| c.controller == controller)
            .map(|(id, c)| devotion(st, id, &c, colors))
            .sum(),
        // CR 202.3, 406.3. A face-down card has no mana cost.
        // Use base values, independent of an ongoing layer walk.
        Amount::GreatestExileManaValue => st
            .zones
            .exile
            .iter()
            .copied()
            .filter_map(|id| {
                let o = st.object(id);
                (!o.is_token && !o.spell_copy && o.face_down.is_none())
                    .then(|| crate::copy::base(st, id, o.face, o.controller).mana_value())
            })
            .max()
            .unwrap_or(0),
        // CR 903.3e, 202.3b,e: inspect the actual cards in every zone.
        // Faces and copies determine mana costs before the rest of the
        // layer walk, so this can also be used inside that walk.
        Amount::GreatestCommanderManaValue | Amount::GreatestCommanderInPlayOrCommand => st
            .commanders
            .iter()
            .filter(|(owner, _)| *owner == controller)
            .filter_map(|(_, card)| {
                st.objects.values().find(|o| {
                    o.represents(*card)
                        && o.zone != Zone::PhasedOut
                        && (matches!(a, Amount::GreatestCommanderManaValue)
                            || matches!(o.zone, Zone::Battlefield | Zone::Command))
                })
            })
            .map(|o| {
                let c = crate::copy::base(st, o.id, o.face, o.controller);
                let x = st.stack_object(o.id).map_or(0, |s| s.x);
                c.mana_value_with_x(x)
            })
            .max()
            .unwrap_or(0),
        Amount::Greatest { of, what } => matching(st, of, source, controller)
            .into_iter()
            .map(|id| {
                let c = chars(st, id);
                match what {
                    card_model::Measure::Power => c.power.unwrap_or(0).max(0) as u32,
                    card_model::Measure::Toughness => c.toughness.unwrap_or(0).max(0) as u32,
                    card_model::Measure::ColorCount => c.colors.len() as u32,
                    card_model::Measure::ManaValue => c.mana_value(),
                }
            })
            .max()
            .unwrap_or(0),
        Amount::HandSize => st.zones.list(Zone::Hand, controller).len() as u32,
        Amount::AllUnspentMana => {
            let player = st.player(controller);
            player
                .restricted_mana
                .iter()
                .fold(player.mana_pool.total(), |n, r| n.saturating_add(r.amount))
        }
        Amount::UnspentMana(c) => {
            let player = st.player(controller);
            let t = card_model::ManaType::from_color(*c);
            player
                .restricted_mana
                .iter()
                .filter(|r| r.mana == t)
                .fold(player.mana_pool.amounts[t.index()], |n, r| {
                    n.saturating_add(r.amount)
                })
        }
        Amount::LifeTotal => st.player(controller).life.max(0) as u32,
        // CR 102.2–3: players still in the game.
        Amount::Players(who) => st
            .players
            .iter()
            .filter(|p| !p.has_lost && who_is(*who, p.id, controller))
            .count() as u32,
        Amount::LifeAmong { players, highest } => {
            let lives = st
                .players
                .iter()
                .filter(|p| !p.has_lost && who_is(*players, p.id, controller))
                .map(|p| p.life.max(0) as u32);
            if *highest { lives.max() } else { lives.min() }.unwrap_or(0)
        }
        Amount::X
        | Amount::LinkedCardsManaValue
        | Amount::TimesMutated
        | Amount::SourcePower
        | Amount::SourceToughness
        | Amount::OtherEntrantsThisTurn(_)
        | Amount::GraveyardArrivalTypes
        | Amount::SourceDamageByYouThisTurn
        | Amount::SourceDamageReceivedThisTurn
        | Amount::TriggeringPower
        | Amount::AmassedPower
        | Amount::TriggeringToughness
        | Amount::TargetManaTotal
        | Amount::TargetPowerExcess { .. }
        | Amount::EnteringStatDifference
        | Amount::EnteringManaValue
        | Amount::DeclaredGroupPower { .. }
        | Amount::DyingGroupPower
        | Amount::TargetLands(_)
        | Amount::TappedByHostController(_)
        | Amount::ControlledByTargets(_)
        | Amount::TriggeringAmount
        | Amount::TriggeringMatches { .. }
        | Amount::CreaturesRelativeToTrigger { .. }
        | Amount::DepartedAurasYouControlled
        | Amount::DepartedCounters(_)
        | Amount::TriggeringPlayerSpellCount
        | Amount::TriggeringSpellManaSpent
        | Amount::TriggeringPlayerLifeShortfall(_)
        | Amount::TriggeringPlayerCounters(_)
        | Amount::TriggeringSpellManaShortfall
        | Amount::TriggeringSpellConverge
        | Amount::TriggeringSpellColors
        | Amount::TriggeringCommanderCasts
        | Amount::TriggeringSpellManaValue
        | Amount::TriggeringSpellX
        | Amount::PaidDiscard(_)
        | Amount::PaidCounterGroups(_)
        | Amount::YourSacrificedToughness
        | Amount::SacrificedPower
        | Amount::PaidSacrifice(_)
        | Amount::CastSnowMana
        | Amount::ActivationManaFrom(_)
        | Amount::ManaSpentOnTarget(_)
        | Amount::OfTarget { .. }
        | Amount::CountersOnTarget { .. }
        | Amount::TargetPlayerDamage
        | Amount::TargetPlayerLifeLost
        | Amount::TargetPlayerDiscards
        | Amount::DrawnBy(_)
        | Amount::HandOf(_)
        | Amount::LibraryOf(_)
        | Amount::LifeOf(_)
        | Amount::Noted(_)
        | Amount::GreatestManaValueDiscarded
        | Amount::GreatestPowerSacrificed
        | Amount::GreatestPowerExiled
        | Amount::NotedTotal(_)
        | Amount::NotedExiledPermanents
        | Amount::NotedInGraveyard(_)
        | Amount::SourceEnteredThisTurn(_)
        | Amount::NotedMostOfOnePlayer
        | Amount::DistinctTypesDiscarded
        | Amount::OpponentsUnableToDiscard
        | Amount::RingBearerPower
        | Amount::PerCardStillExiled(_)
        | Amount::PerPlayer(_)
        | Amount::IfCastFrom { .. }
        | Amount::TimesKicked
        | Amount::OtherSpellManaValue
        | Amount::AtCast(_)
        | Amount::ForTargetedPlayer(_)
        | Amount::ChosenOrRevealedPower { .. }
        | Amount::IfBargained { .. }
        | Amount::IfKicked { .. }
        | Amount::IfWaterbent { .. }
        | Amount::IfBlighted { .. }
        | Amount::IfForetold { .. }
        | Amount::ResolvedThisTurn
        | Amount::Outcome(_)
        | Amount::LifeLostThisWay => 0,
        // CR 608.2h. An intervening condition can refer to the
        // source's counters as it last existed on the battlefield.
        Amount::CountersOnThis(kind) if !st.still_there(source) => lki
            .and_then(|c| c.counters.iter().find(|(k, _)| k == kind))
            .map_or(0, |(_, n)| *n),
        Amount::CountersOnThis(kind) => st
            .objects
            .get(&source)
            .filter(|o| o.zone == Zone::Battlefield)
            .map_or(0, |o| o.counters_of(*kind)),
        Amount::CounterKindsOnThis if !st.still_there(source) => lki.map_or(0, |c| {
            c.counters.iter().filter(|(_, n)| *n != 0).count() as u32
        }),
        Amount::CounterKindsOnThis => st
            .objects
            .get(&source)
            .filter(|o| o.zone == Zone::Battlefield)
            .map_or(0, |o| {
                o.counters.values().filter(|&&n| n != 0).count() as u32
            }),
        Amount::AllCountersOnThis => st
            .objects
            .get(&source)
            .filter(|o| o.zone == Zone::Battlefield)
            .map_or(0, |o| {
                o.counters.values().copied().fold(0u32, u32::saturating_add)
            }),
        // CR 119.3, 608.2h, 800.4i. Current comparisons exclude
        // opponents who left. Historical events remain in the ledger.
        Amount::DescentsThisTurn => st.player(controller).descents_this_turn(),
        Amount::EnergyRemovedThisTurn => st.player(controller).energy_removed_this_turn,
        Amount::CountersPlacedThisTurn(which) => st
            .player(controller)
            .counter_totals_this_turn
            .get(which)
            .copied()
            .unwrap_or(0),
        Amount::OpponentsWithLessLife => st
            .players
            .iter()
            .filter(|p| !p.has_lost && p.id != controller && p.life < st.player(controller).life)
            .count() as u32,
        Amount::PlayersWhoLost => st.players.iter().filter(|p| p.has_lost).count() as u32,
        Amount::PlayersWithGraveyardAtLeast(n) => st
            .players
            .iter()
            .filter(|p| !p.has_lost && st.zones.graveyards[p.id.index()].len() >= *n as usize)
            .count() as u32,
        Amount::PlayersWhoLostLife => st
            .players
            .iter()
            .filter(|p| p.life_lost_this_turn > 0)
            .count() as u32,
        Amount::OpponentsWhoLostLife => st
            .players
            .iter()
            .filter(|p| p.id != controller && p.life_lost_this_turn > 0)
            .count() as u32,
        Amount::LifeThisTurn { players, gained } => st
            .players
            .iter()
            .filter(|p| who_is(*players, p.id, controller))
            .map(|p| {
                if *gained {
                    p.life_gained_this_turn
                } else {
                    p.life_lost_this_turn
                }
            })
            .fold(0u32, u32::saturating_add),
        // CR 122.1: counters on players still in the game.
        Amount::PlayerCounters {
            players,
            kind,
            highest,
        } => {
            let n = st
                .players
                .iter()
                .filter(|p| !p.has_lost && who_is(*players, p.id, controller))
                .map(|p| p.counters_of(*kind));
            if *highest {
                n.max().unwrap_or(0)
            } else {
                n.sum()
            }
        }
    }
}

/// Every permanent matching `sel` right now, in battlefield (timestamp) order.
pub fn matching(
    st: &GameState,
    sel: &Selector,
    source: ObjectId,
    controller: PlayerId,
) -> Vec<ObjectId> {
    BattlefieldContext::default().matching(st, sel, source, controller)
}

/// [`matches`] for an object that may no longer exist (last known information).
pub fn matches_parts(
    sel: &Selector,
    c: &Characteristics,
    facts: Facts,
    source: ObjectId,
    controller: PlayerId,
) -> bool {
    matches_with_host(sel, c, facts, source, controller, None)
}

/// CR 303.4, 603.10a. The enchanted player can be supplied by
/// last known information if the Aura also left the battlefield.
pub(crate) fn matches_enchanted_controller(
    sel: &Selector,
    c: &Characteristics,
    facts: Facts,
    source: ObjectId,
    controller: PlayerId,
    enchanted: Option<PlayerId>,
) -> bool {
    enchanted == Some(c.controller)
        && matches_properties(sel, c, facts, source, controller, &c.attachments)
}

/// When a trigger looks back, the source can be attached to a permanent
/// that has already left. Judge that relationship before the move.
pub(crate) fn matches_with_host(
    sel: &Selector,
    c: &Characteristics,
    facts: Facts,
    source: ObjectId,
    controller: PlayerId,
    host: Option<ObjectId>,
) -> bool {
    let relation = match sel.attachment {
        Some(AttachmentFilter::OnSource) => c.attached_to == Some(source),
        Some(AttachmentFilter::Host) => host == Some(facts.id),
        Some(
            AttachmentFilter::OnType(..)
            | AttachmentFilter::OnPermanent(_)
            | AttachmentFilter::EnchantedBy { .. }
            | AttachmentFilter::ControlledByEnchantedPlayer,
        ) => false, // requires the full view
        None
        | Some(
            AttachmentFilter::Equipped(_)
            | AttachmentFilter::Enchanted(_)
            | AttachmentFilter::Modified,
        ) => true,
    };
    relation && matches_properties(sel, c, facts, source, controller, &c.attachments)
}

fn matches_properties(
    sel: &Selector,
    c: &Characteristics,
    facts: Facts,
    source: ObjectId,
    controller: PlayerId,
    attachments: &Attachments,
) -> bool {
    if let Some(test) = sel.declared {
        use card_model::DeclarationTest::*;
        let hit = match test {
            Attacked(yes) => c.declarations.attacked == yes,
            Blocked(yes) => c.declarations.blocked == yes,
        };
        if !hit {
            return false;
        }
    }
    if let Some(test) = sel.damage {
        use card_model::DamageTest::*;
        let history = c.damage_history.as_deref();
        let hit = match test {
            ReceivedThisTurn => history.is_some_and(|h| h.received_this_turn),
            ReceivedFromThis => history.is_some_and(|h| {
                h.dealers_this_turn
                    .iter()
                    .any(|d| d.permanent == Some(source))
            }),
            ReceivedFromYours(kind) => history.is_some_and(|h| {
                h.dealers_this_turn
                    .iter()
                    .any(|d| d.controller == controller && (d.all_types || d.kinds.contains(&kind)))
            }),
            NotReceivedThisTurn => history.is_none_or(|h| !h.received_this_turn),
            DealtThisTurn => history.is_some_and(|h| h.dealt_this_turn),
            DealtCombatToYouThisTurn => {
                history.is_some_and(|h| h.combat_players_this_turn.contains(&controller))
            }
            DealtToYouThisTurn => {
                history.is_some_and(|h| h.players_this_turn.contains(&controller))
            }
            DealtToOpponentThisTurn => {
                history.is_some_and(|h| h.players_this_turn.iter().any(|p| *p != controller))
            }
            EverDealt => history.is_some_and(|h| h.ever_dealt),
            NeverDealt => history.is_none_or(|h| !h.ever_dealt),
        };
        if !hit {
            return false;
        }
    }
    let fits = match sel.attachment {
        Some(AttachmentFilter::Equipped(b)) => (attachments.equipment > 0) == b,
        Some(AttachmentFilter::Enchanted(b)) => (attachments.auras > 0) == b,
        Some(AttachmentFilter::Modified) => attachments.modifies(c),
        _ => true,
    };
    if !fits {
        return false;
    }
    let Facts {
        id,
        controller: object_controller,
        owner,
        is_token,
        tapped,
        attacking,
        blocking,
        arrival,
    } = facts;
    // CR 205.2b. One predicate over each object preserves the set
    // even when several alternatives match the same object.
    sel.combat_relation.is_none()
        && (sel.one_of.is_empty() || sel.one_of.iter().any(|s| matches_properties(s, c, facts, source, controller, attachments)))
        && (sel.types.is_empty() || sel.types.iter().any(|t| c.is(*t)))
        && sel.min_card_types.is_none_or(|n| {
            let kinds = CardType::SPELL_TYPES.into_iter().chain([CardType::Land]);
            kinds.filter(|t| c.is(*t)).count() >= usize::from(n)
        })
        && sel.all_types.iter().all(|t| c.is(*t))
        && sel.commander.is_none_or(|b| b == c.is_commander)
        && sel.face_down.is_none_or(|b| b == c.is_face_down)
        && sel.renowned.is_none_or(|b| b == c.renowned)
        && sel.has_counters.is_none_or(|b| b == c.counters.iter().any(|(_, n)| *n > 0))
        && sel.counters.iter().all(|t| t.holds_on(&c.counters))
        && match sel.entered {
            None => true,
            Some(card_model::Entered::ThisTurn) => arrival.this_turn,
            Some(card_model::Entered::ThisTurnFrom(z)) => {
                arrival.this_turn && arrival.from == Some(Zone::from_affect(z))
            }
            Some(card_model::Entered::NotThisTurn) => !arrival.this_turn,
            Some(card_model::Entered::MilledThisTurn) => arrival.this_turn && arrival.milled,
        }
        && !sel.not_types.iter().any(|t| c.is(*t))
        && sel.supertypes.iter().all(|s| c.supertypes.contains(s))
        && sel.historic.is_none_or(|yes| c.is_historic() == yes)
        && (if sel.require_all_subtypes {
            sel.subtypes.iter().all(|s| c.has_subtype(s))
        } else {
            sel.subtypes.is_empty() || sel.subtypes.iter().any(|s| c.has_subtype(s))
        })
        && !sel.not_subtypes.iter().any(|s| c.has_subtype(s))
        && (sel.colors.is_empty() || sel.colors.iter().any(|x| c.colors.contains(x)))
        && sel.color_count.is_none_or(|test| {
            use card_model::{Color, ColorCount};
            let count = Color::ALL.iter().filter(|x| c.colors.contains(x)).count();
            match test {
                ColorCount::Colored => count != 0,
                ColorCount::Monocolored => count == 1,
                ColorCount::Multicolored => count >= 2,
                ColorCount::All => count == 5,
            }
        })
        && sel.base_power.is_none_or(|p| c.different_base_power.or(c.power)==Some(p))
        && sel.base_toughness.is_none_or(|t| c.different_base_toughness.or(c.toughness)==Some(t))
        && (!sel.above_base_power || c.power_above_base() > 0)
        && (!sel.toughness_above_power || matches!((c.power,c.toughness),(Some(p),Some(t)) if t>p))
        && (!sel.equal_pt || matches!((c.power,c.toughness),(Some(p),Some(t)) if t==p))
        // D-1812. Preserve negative power and add in a wider type.
        && (!sel.checks_total_pt()||c.power.zip(c.toughness).is_some_and(|(p,t)|{
            let sum=i64::from(p)+i64::from(t);
            sel.total_pt_min.is_none_or(|n|sum>=i64::from(n))
                &&sel.total_pt_max.is_none_or(|n|sum<=i64::from(n))
        }))
        && sel
            .power_min
            .is_none_or(|n| c.power.is_some_and(|p| p >= n))
        && sel
            .toughness_min
            .is_none_or(|n| c.toughness.is_some_and(|t| t >= n))
        && sel.tapped.is_none_or(|t| tapped == t)
        // "attacking or blocking": either is enough when both are asked for.
        && match (sel.attacking, sel.blocking) {
            (Some(true), Some(true)) => attacking || blocking,
            (a, b) => a.is_none_or(|a| attacking == a) && b.is_none_or(|b| blocking == b),
        }
        && sel.keywords.iter().all(|k| c.has(*k))
        && !sel.with_partner // This check requires the catalog in matches_in.
        // D-1884. Check current characteristics, even where an
        // ability doesn't function or its cost cannot be paid.
        && sel.with_abilities.is_none_or(|want|
            (!c.keywords.is_empty() || !c.abilities.is_empty() || c.has_intrinsic_mana()) == want
        )
        && sel.with_protection.is_none_or(|want|
            c.keywords.iter().any(|&k|card_model::SharedKeyword::Protection.includes(k)) == want
        )
        && sel.with_toxic.is_none_or(|want|
            c.keywords.iter().any(|k|matches!(k,Keyword::Toxic(_))) == want
        )
        && !sel.not_keywords.iter().any(|k| c.has(*k))
        && sel
            .power_max
            .is_none_or(|n| c.power.is_some_and(|p| p <= n))
        && match sel.controller {
            Who::Any => true,
            Who::You => object_controller == controller,
            Who::Opponent => object_controller != controller,
        }
        && match sel.owner {
            Who::Any => true,
            Who::You => owner == controller,
            Who::Opponent => owner != controller,
        }
        && !(sel.other && id == source)
        && (!sel.only_source || id==source)
        && sel.token.is_none_or(|t| is_token == t)
        && sel.has_adventure.is_none_or(|b| c.has_adventure == b)
        && sel.mana_test.is_none_or(|test|match test {
            card_model::ManaTest::CostContainsX=>c.mana_cost.as_ref().is_some_and(card_model::ManaCost::has_x),
            card_model::ManaTest::EvenValue=>c.mana_value().is_multiple_of(2),
            card_model::ManaTest::OddValue=>!c.mana_value().is_multiple_of(2),
            // Needs the catalog. Handled by matches_in before this point.
            card_model::ManaTest::HasActivatedAbility|card_model::ManaTest::HasManaAbility|card_model::ManaTest::HasTapSymbol=>false,
        })
        && {
            // CR 202.3: no mana cost is mana value 0.
            let mv = c.mana_value();
            sel.mana_value_min.is_none_or(|n| mv >= n) && sel.mana_value_max.is_none_or(|n| mv <= n)
        }
        && (sel.names.is_empty() || c.name.split(" // ").any(|n|sel.names.iter().any(|name|name==n)))
        && sel.not_name.as_ref().is_none_or(|name|!c.name.split(" // ").any(|n|name==n))
        && !sel.not_colors.iter().any(|x| c.colors.contains(x))
        && !sel.not_supertypes.iter().any(|x| c.supertypes.contains(x))
        && sel
            .toughness_max
            .is_none_or(|n| c.toughness.is_some_and(|t| t <= n))
        // A reference to a choice still here wasn't bound (`chosen::bind`): nothing was
        // chosen (CR 607.5a) — "of the chosen type" is nothing, "not of it" everything.
        && match sel.chosen {
            None | Some(card_model::OfChosen::NotType) => true,
            Some(card_model::OfChosen::Type | card_model::OfChosen::Color) => false,
        }
        && sel
            .cast
            .is_none_or(|t| cast_passes(t, arrival.cast, owner, controller))
        // CR 111.1, 608.3f (D-113): created as a token — it came from no zone.
        && (!sel.created || (is_token && arrival.from.is_none()))
        // CR 202.1, 202.1b: the mana cost itself, not its mana value.
        && (sel.mana_costs.is_empty()
            || c
                .mana_cost
                .as_ref()
                .is_some_and(|m| sel.mana_costs.contains(m)))
}

/// "If you cast it [from your hand]", "if it was cast" (CR 400.7d, 601.2a; D-111): how the
/// object came to be, for an ability controlled by `controller`. The zone it was cast from
/// is its owner's (601.2a moves the card from where it is).
pub(crate) fn cast_passes(
    t: card_model::CastTest,
    cast: Option<crate::objects::CastBy>,
    owner: PlayerId,
    controller: PlayerId,
) -> bool {
    if t.first_spell || t.first_from.is_some() || t.artifact_mana {
        // Requires a current stack object, bound in matches_in.
        return false;
    }
    if t.first_exile && cast.is_none_or(|c| !c.first_exile) {
        return false;
    }
    if t.first_treasure && cast.is_none_or(|c| !c.first_treasure) {
        return false;
    }
    if t.card_only && cast.is_none_or(|c| c.card_copy) {
        return false;
    }
    let passes = cast.is_some_and(|c| {
        let whose_zone = if t.caster_zone { c.by } else { controller };
        (match t.by {
            Who::Any => true,
            Who::You => c.by == controller,
            Who::Opponent => c.by != controller,
        }) && t
            .from
            .is_none_or(|z| c.from == Zone::from_affect(z) && (t.any_owner || owner == whose_zone))
    });
    passes != t.negated
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    L1a,
    L1b,
    L2,
    L3,
    L4,
    L5,
    L6,
    L7a,
    L7b,
    L7c,
    L7d,
}

const LAYERS: [Layer; 11] = [
    Layer::L1a,
    Layer::L1b,
    Layer::L2,
    Layer::L3,
    Layer::L4,
    Layer::L5,
    Layer::L6,
    Layer::L7a,
    Layer::L7b,
    Layer::L7c,
    Layer::L7d,
];

fn color_protection(colors: impl IntoIterator<Item = Color>) -> Vec<Keyword> {
    colors
        .into_iter()
        .map(|color| Keyword::Protection(card_model::Quality::Color(color)))
        .collect()
}

fn layer_of(e: &ContinuousEffect) -> Layer {
    match e {
        ContinuousEffect::GainControl | ContinuousEffect::OwnerControl => Layer::L2,
        ContinuousEffect::SetName(_) | ContinuousEffect::SetAttachedName => Layer::L3,
        ContinuousEffect::AddTypes { .. } => Layer::L4,
        ContinuousEffect::SetColors(_)
        | ContinuousEffect::AddColors(_)
        | ContinuousEffect::AddChosenColor
        | ContinuousEffect::SetChosenColor => Layer::L5,
        ContinuousEffect::AddKeywords(_)
        | ContinuousEffect::ChosenKeywordPair(_)
        | ContinuousEffect::ProtectionKeepingAuras
        | ContinuousEffect::ProtectionFromControlledColors
        | ContinuousEffect::ProtectionKeepingAttachments
        | ContinuousEffect::AuraProtection(_)
        | ContinuousEffect::HexproofFromOwnColors
        | ContinuousEffect::ProtectionOutsideIdentity
        | ContinuousEffect::LoseKeywords(_)
        | ContinuousEffect::LoseLandwalk
        | ContinuousEffect::LoseProtection
        | ContinuousEffect::LoseWard
        | ContinuousEffect::CantHaveKeywords(_)
        | ContinuousEffect::LoseAllAbilities
        | ContinuousEffect::LoseGraveyardEnchant
        | ContinuousEffect::GainActivated { .. }
        | ContinuousEffect::GainCraftActivated
        | ContinuousEffect::GainLinkedActivated(_)
        | ContinuousEffect::GainTopActivated(_)
        | ContinuousEffect::FixedActivations(_)
        | ContinuousEffect::GrantAbilities(_) => Layer::L6,
        ContinuousEffect::SetPTBy { .. } | ContinuousEffect::SetCraftPower => Layer::L7a,
        ContinuousEffect::GainCraftKeywords(_) => Layer::L6,
        ContinuousEffect::SetPT(..)
        | ContinuousEffect::SetBaseEqual(_)
        | ContinuousEffect::SetBaseStat { .. }
        | ContinuousEffect::SetLinkedBase
        | ContinuousEffect::SetBasePT { .. } => Layer::L7b,
        ContinuousEffect::ModifyPT(..)
        | ContinuousEffect::ModifyEach { .. }
        | ContinuousEffect::ModifyPTBy { .. }
        | ContinuousEffect::ModifyByControllerCounters { .. }
        | ContinuousEffect::TriplePT { .. }
        | ContinuousEffect::DoublePT { .. } => Layer::L7c,
        ContinuousEffect::SwitchPT => Layer::L7d,
        ContinuousEffect::SetTypes { .. }
        | ContinuousEffect::RemoveSubtypes(_)
        | ContinuousEffect::SetChosenLandType
        | ContinuousEffect::SetLandTypes(_)
        | ContinuousEffect::MakeLegendary
        | ContinuousEffect::LoseLegendary
        | ContinuousEffect::LoseSnow
        | ContinuousEffect::RemoveTypes(_)
        | ContinuousEffect::AddChosenType
        | ContinuousEffect::AddLinkedCreatureTypes
        | ContinuousEffect::AddAllCreatureTypes
        | ContinuousEffect::SetAttachedCreatureType
        | ContinuousEffect::LoseCreatureTypes => Layer::L4,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    /// Static ability `ability` that `source` has as its copiable values say (printed on
    /// it, or on what it copied, CR 707.2).
    Static {
        source: ObjectId,
        ability: AbilityId,
    },
    Resolved(u32),
    /// CR 123.6c. Each inserted word has its own timestamp.
    NameSticker {
        source: ObjectId,
        index: usize,
    },
    /// A static ability an object was given in this walk (layer 6), numbered as found.
    Granted(u32),
    /// Printed ability `index` of card `source`, a static ability that works from the zone
    /// the card is in (`AbilityDef::FromZone`, CR 113.6b).
    FromZone {
        source: ObjectId,
        index: u16,
    },
    /// Static ability `ability` of the emblem `source`, which works from the command zone
    /// (CR 114.4).
    Emblem {
        source: ObjectId,
        ability: AbilityId,
    },
    /// CR 122.1b, 613.1f: the keyword counters of kind `kind` on `object`.
    Counter {
        object: ObjectId,
        kind: CounterKind,
    },
}

/// One continuous effect taking part in the walk.
struct Eff<'a> {
    key: Key,
    timestamp: Timestamp,
    source: ObjectId,
    controller: PlayerId,
    parts: &'a [ContinuousEffect],
    affected: Aff<'a>,
    /// "as long as …": a static effect exists only while this holds.
    cond: Option<&'a Condition>,
    /// The card the effect is written on: `GrantAbilities` names abilities of its
    /// `granted` list.
    card: CardDefId,
    /// For a static ability: the ability its source must still have (invariant 4).
    held: Option<AbilityId>,
}

enum Aff<'a> {
    /// CR 611.2c: fixed when a resolved effect began.
    Locked(&'a [ObjectId]),
    /// CR 611.3a: whatever matches now.
    Dynamic(&'a Affected),
}

struct Walk<'a> {
    st: &'a GameState,
    /// CR 613.6: static effects that already applied in an earlier layer, with their set.
    started: BTreeMap<Key, Vec<ObjectId>>,
    /// Given static abilities that were lost again before they applied. (Being given the
    /// same ability once more makes a new effect, not this one.)
    lost: Vec<Key>,
    /// CR 113.11. Only needed while applying layer six.
    prohibited: BTreeMap<ObjectId, Vec<Keyword>>,
}

/// CR 113.2c, 602.5c, 609.4b. A continuous donor and a
/// snapshot use the same ability and activation-limit semantics.
#[derive(Default)]
struct ActivationGrant {
    nonmana: bool,
    loyalty_only: bool,
    any_color: bool,
}

impl ActivationGrant {
    fn append(&self, st: &GameState, id: ObjectId, c: &Characteristics, out: &mut Vec<AbilityId>) {
        let gained = |a: AbilityId| AbilityId {
            gained_from: Some(id.0),
            // CR 609.4b. A donor's own permission is
            // not among its activated abilities.
            gained_any_color: self.any_color,
            ..a
        };
        out.extend(
            c.abilities
                .iter()
                .copied()
                .filter(|a| match st.catalog.ability(*a) {
                    AbilityDef::Activated { timing, .. } => {
                        !self.loyalty_only || *timing == card_model::Timing::Loyalty
                    }
                    AbilityDef::Mana { .. } | AbilityDef::ExileHandForMana(_) => !self.nonmana,
                    _ => false,
                })
                .map(gained),
        );
        // CR 305.6. Intrinsic mana abilities normally need no
        // catalog id. Here they can act on a nonland recipient.
        if !self.nonmana && c.is(CardType::Land) && !c.land_abilities_lost {
            out.extend(
                c.land_types
                    .iter()
                    .copied()
                    .map(AbilityId::land_mana)
                    .map(gained),
            );
        }
    }
}

pub(crate) fn activated_abilities(
    st: &GameState,
    donor: &Characteristics,
    grant: ObjectId,
) -> Vec<AbilityId> {
    let mut out = Vec::new();
    ActivationGrant::default().append(st, grant, donor, &mut out);
    out
}

impl Walk<'_> {
    /// The permanents in the view (D-091: the view may also hold cards in other zones),
    /// visited through the battlefield's list rather than the whole view.
    fn permanents<'v>(
        &self,
        view: &'v View,
    ) -> impl Iterator<Item = (ObjectId, &'v Characteristics)> + use<'_, 'v> {
        self.st
            .zones
            .battlefield
            .iter()
            .filter_map(move |id| view.get(id).map(|c| (*id, c)))
    }

    fn exists(&self, e: &Eff<'_>, view: &View) -> bool {
        if matches!(e.key, Key::FromZone { .. }) {
            return self.started.contains_key(&e.key) || self.holds(e, view);
        }
        match e.held {
            None => true,
            Some(held) => {
                self.started.contains_key(&e.key)
                    || (!self.lost.contains(&e.key)
                        && view
                            .get(&e.source)
                            .is_some_and(|c| c.abilities.contains(&held))
                        && self.holds(e, view))
            }
        }
    }

    /// Does the effect's "as long as" condition hold, judged by the view as computed so
    /// far? (Never through `chars`: that would be this computation calling itself.)
    fn holds(&self, e: &Eff<'_>, view: &View) -> bool {
        e.cond.is_none_or(|cond| self.meets(e, view, cond))
    }

    fn meets(&self, e: &Eff<'_>, view: &View, cond: &Condition) -> bool {
        let you = self.you(e, view);
        let count = |sel: &Selector| {
            self.permanents(view)
                .filter(|(id, c)| {
                    matches_in(
                        self.st,
                        sel,
                        c,
                        self.st.object(*id),
                        e.source,
                        you,
                        Some(view),
                    )
                })
                .count()
        };
        match cond {
            Condition::SourceMatches { what, or_control } => {
                source_matches(self.st, view, what, or_control.as_deref(), e.source, you)
            }
            Condition::OpponentControlsMore(of) => {
                opponent_controls_more(self.st, view, of, e.source, you)
            }
            Condition::OpponentHasMoreLife => opponent_has_more_life(self.st, you),
            Condition::LifeAtMost(n) => self.st.player(you).life <= *n,
            Condition::LifeAtLeast(n) => self.st.player(you).life >= *n,
            Condition::ControlPair(pair) => pair.iter().all(|what| count(what) > 0),
            Condition::Control { what, at_least } => count(what) >= *at_least as usize,
            // D-763. Ask the current relationships in combat. A
            // blocked attacker can have no blockers left (509.1h).
            Condition::EquippedInCombatWith(kinds) => {
                let Some(host) = self.st.objects.get(&e.source).and_then(|o| o.attached_to) else {
                    return false;
                };
                let hit = |id: &ObjectId| {
                    view.get(id).is_some_and(|c| {
                        c.is(CardType::Creature) && kinds.iter().any(|k| c.has_subtype(k))
                    })
                };
                self.st.combat.as_ref().is_some_and(|combat| {
                    combat.attackers.iter().any(|a| {
                        (a.attacker == host && a.blockers.iter().any(hit))
                            || (a.blockers.contains(&host) && hit(&a.attacker))
                    })
                })
            }
            Condition::ControlAtMost { what, at_most } => count(what) <= *at_most as usize,
            // Cards in a graveyard have their printed characteristics.
            Condition::CardsInGraveyard { cards, at_least } => {
                self.st
                    .zones
                    .list(Zone::Graveyard, you)
                    .iter()
                    .filter(|&&id| {
                        let o = self.st.object(id);
                        if o.is_token || o.spell_copy {
                            return false;
                        }
                        let cards = crate::chosen::bind_for(self.st, cards, e.source);
                        crate::targeting::card_matches(self.st, id, &cards)
                    })
                    .count()
                    >= *at_least as usize
            }
            Condition::GainedAndLostLife | Condition::ManaSpent { .. } => {
                crate::triggers::condition_holds(self.st, Some(cond), you, e.source)
            }
            Condition::DeclaredAttackingYouOrWalker { .. }
            | Condition::ReturnedUnderYou
            | Condition::NoneAttackedYou
            | Condition::LibraryAtMost(_)
            | Condition::EvidenceCollected
            | Condition::TriggeringPlayerControlsMore(_)
            | Condition::ControlExceptEntering { .. }
            | Condition::TriggeringPlayerNotActive
            | Condition::TriggeringPlayerCount { .. }
            | Condition::Evolve
            | Condition::Increment
            | Condition::CastPaymentExceedsPower
            | Condition::AttackedOpponentMoreLife
            | Condition::NoOtherAttackerAtPlayer
            | Condition::AttackedOpponentHighestLife
            | Condition::DefenderControlsMore(_)
            | Condition::DefendingThisAttack
            | Condition::EnteringPowerLessThanSource
            | Condition::RollBeatsDamageOrEquals(_)
            | Condition::SourceCountersOrHand { .. }
            | Condition::SourceSaddled(_)
            | Condition::TargetsAnotherYouControl
            | Condition::HasLinkedExile
            | Condition::SharesCardTypeWithLinkedExile
            | Condition::CanPair
            | Condition::ToSolve { .. }
            | Condition::ToSolveWithoutSuspected(_)
            | Condition::CastWithManaFromThis
            | Condition::CastTreasureMana
            | Condition::CastCreatureMana(_)
            | Condition::EnteringNameUnique
            | Condition::EnteringPowerGreater
            | Condition::ControlGreatestPower
            | Condition::ControlGreatestToughness
            | Condition::ControlGreatestManaValue(_) => false,
            Condition::Harnessed => {
                self.st.still_there(e.source) && self.st.harnessed.contains(&e.source)
            }
            Condition::Unprepared => {
                self.st.still_there(e.source) && !self.st.prepared.contains_key(&e.source)
            }
            Condition::ChosenWord(word) => {
                self.st.still_there(e.source) && self.st.object(e.source).chose_word(*word)
            }
            Condition::Solved => self.st.still_there(e.source) && self.st.object(e.source).solved,
            Condition::MeldPartner {
                kind,
                name,
                graveyard_lands,
            } => {
                crate::meld::enough_land_cards(self.st, you, *graveyard_lands)
                    && self.st.still_there(e.source)
                    && self.st.object(e.source).owner == you
                    && view.get(&e.source).is_some_and(|c| c.controller == you)
                    && self.permanents(view).any(|(id, c)| {
                        id != e.source
                            && self.st.object(id).owner == you
                            && c.controller == you
                            && c.is(*kind)
                            && c.name == *name
                    })
            }
            Condition::ClassLevel { level, at_least } => {
                self.st.still_there(e.source)
                    && self.st.object(e.source).has_level(*level, *at_least)
            }
            Condition::DuringTurn { yours, other } => {
                (self.st.turn.active == you) == *yours && self.meets(e, view, other)
            }
            Condition::MaxSpeed(max) => (self.st.player(you).speed == 4) == *max,
            Condition::ActivePlayerAttackedYou => {
                !self.st.player(you).attacked_by_this_turn.is_disjoint(
                    &self
                        .st
                        .player(self.st.turn.active)
                        .attackers_declared_this_turn,
                )
            }
            Condition::IncompleteTomb => !self.st.player(you).completed_tomb,
            Condition::CompletedDungeon => self.st.player(you).completed_dungeons > 0,
            Condition::HasInitiative => self.st.initiative == Some(you),
            Condition::PoisonedPlayerUnderAttack => {
                crate::triggers::poisoned_player_under_attack(self.st)
            }
            Condition::OpponentHitByLegendaryCreature => self
                .st
                .combat_damage_types_this_turn
                .legendary_hit_opponent(you),
            Condition::CombatDamageBy(kind) => {
                self.st.combat_damage_types_this_turn.contains(*kind)
            }
            Condition::AttackedWithToken => self.st.player(you).attacked_with_token_this_turn,
            Condition::OpponentPermanentExcess => self.st.opponent_permanent_excess(you),
            Condition::SourceDamagedAnotherCreature => {
                self.st.turn.damaged_another_creature.contains(&e.source)
            }
            Condition::SourceMonstrous => self.st.is_monstrous(e.source),
            Condition::PutLoreOnSourceThisTurn => {
                self.st.turn.lore_placements.contains(&(you, e.source))
            }
            Condition::SourceReceivedCounterThisTurn => {
                self.st.received_counter_this_turn(e.source)
            }
            Condition::DescendedThisTurn => self.st.player(you).descended_this_turn,
            Condition::OpponentSearchedOwnLibrary => {
                self.st.opponent_searched_library_this_turn(you)
            }
            Condition::YourEndStep => {
                self.st.turn.active == you && self.st.turn.step == crate::turn::Step::End
            }
            Condition::YourTurn => self.st.turn.active == you,
            Condition::DuringCombat => self.st.turn.at_boundary(card_model::PhaseBoundary::Combat),
            Condition::YourMainPhase => {
                self.st.turn.active == you && self.st.turn.step.is_main_phase()
            }
            Condition::ExtraTurn => self.st.turn.resume_after.is_some(),
            Condition::NotYourTurn => self.st.turn.active != you,
            Condition::PlayedOutsideHandThisTurn => {
                self.st.player(you).played_outside_hand_this_turn()
            }
            Condition::BentAllThisTurn => self.st.turn.bent_all(you),
            Condition::GraveyardDepartures {
                minimum,
                or_sacrificed,
            } => self
                .st
                .player(you)
                .graveyard_departures_met(*minimum, *or_sacrificed),
            Condition::NoCombatDamageSinceLastTurn => {
                !self.st.took_combat_damage_since_last_turn(you)
            }
            Condition::AnotherCreatureEnteredLastTurn => {
                self.st.another_creature_entered_last_turn(you, e.source)
            }
            Condition::NoSpellsLastTurn => self.st.turn.no_spells_last_turn(),
            Condition::OpponentCastAtLeast(n) => self.st.opponent_cast_at_least(you, *n),
            Condition::PlayerCastTwoLastTurn => self.st.turn.player_cast_two_last_turn(),
            Condition::SourceOnBattlefield => self.st.zones.battlefield.contains(&e.source),
            Condition::SourceInYourGraveyard => {
                self.st.zones.list(Zone::Graveyard, you).contains(&e.source)
            }
            Condition::SourceInCommand => self.st.zones.command.contains(&e.source),
            Condition::SourceInCommandOrBattlefield => {
                self.st.zones.battlefield.contains(&e.source)
                    || self.st.zones.command.contains(&e.source)
            }
            Condition::OpponentsTurn => self.st.active_turn_of(you, false),
            Condition::HandAtMost(n) => self.st.zones.hands[you.index()].len() <= *n as usize,
            // (card-db: only amounts the walk can count in place.)
            Condition::Compare { amount, cmp, n } => {
                cmp.holds(self.amount(amount, e, view).max(0) as u32, *n)
            }
            // CR 903.3d: a permanent that is a commander, controlled as computed so far.
            Condition::ControlCommander { own } => self.permanents(view).any(|(id, c)| {
                self.st.is_commander(id)
                    && c.controller == you
                    && (!own || self.st.object(id).owner == you)
            }),
            Condition::CastFor(kind) => crate::frames::altcost::cast_for(self.st, e.source, *kind),
            Condition::Impending => crate::frames::altcost::impending(self.st, e.source),
            // D-119: only where an instruction is reached (card-db refuses it here).
            Condition::PlayerComparison(test) => compare_players(self.st, you, *test),
            Condition::Is { .. }
            | Condition::TargetAtMost { .. }
            | Condition::CreatureDiedOtherThanTarget
            | Condition::ControlExceptTarget(_)
            | Condition::TriggeringPlayerOwnsMarkedExile { .. }
            | Condition::TriggeringPlayerLifeAtMost(_)
            | Condition::TriggeringPlayerMost(_)
            | Condition::FromHandAndAnotherNamed(_)
            | Condition::AttackingHighestLifePlayer
            | Condition::SpellWasCast { .. } => false,
        }
    }

    /// The value of "+N" in a static "+N/+N for each …" right now.
    fn amount(&self, a: &Amount, e: &Eff<'_>, view: &View) -> i32 {
        match a {
            Amount::Fixed(n) => *n as i32,
            Amount::Count(sel) => {
                let you = self.you(e, view);
                self.permanents(view)
                    .filter(|(id, c)| {
                        matches_in(
                            self.st,
                            sel,
                            c,
                            self.st.object(*id),
                            e.source,
                            you,
                            Some(view),
                        )
                    })
                    .count() as i32
            }
            Amount::Among { of, what } => {
                let you = self.you(e, view);
                among(
                    self.st,
                    you,
                    permanents_matching(self.st, view, of, e.source, you),
                    *what,
                ) as i32
            }
            Amount::CountPair { zones, filters } => count_pair(
                self.st,
                view,
                zones,
                filters,
                e.source,
                self.you(e, view),
                u32::saturating_add,
            ) as i32,
            Amount::ExtremeCountPair {
                zones,
                filters,
                greatest,
            } => count_pair(
                self.st,
                view,
                zones,
                filters,
                e.source,
                self.you(e, view),
                if *greatest { u32::max } else { u32::min },
            ) as i32,
            Amount::BattlefieldAndGraveyards(of) => {
                battlefield_and_graveyards(self.st, view, of, e.source, self.you(e, view)) as i32
            }
            Amount::PlayersWithMore { kind, margin } => {
                players_with_more(self.st, view, *kind, self.you(e, view), *margin) as i32
            }
            Amount::MostControlled { players, of } => control_extreme(
                self.st,
                view,
                of,
                *players,
                e.source,
                self.you(e, view),
                false,
            ) as i32,
            Amount::FewestControlled { players, of } => control_extreme(
                self.st,
                view,
                of,
                *players,
                e.source,
                self.you(e, view),
                true,
            ) as i32,
            Amount::InGraveyards { cards, what } => graveyard_property(
                self.st,
                view,
                cards,
                *what,
                Some(self),
                e.source,
                self.you(e, view),
            ) as i32,
            Amount::CardsIn { zone, cards } => {
                count_cards(self.st, *zone, cards, e.source, self.you(e, view), view) as i32
            }
            Amount::Greatest {
                of,
                what: card_model::Measure::ManaValue,
            } => {
                let you = self.you(e, view);
                self.permanents(view)
                    .filter(|(id, c)| {
                        matches_in(
                            self.st,
                            of,
                            c,
                            self.st.object(*id),
                            e.source,
                            you,
                            Some(view),
                        )
                    })
                    .map(|(_, c)| c.mana_value())
                    .max()
                    .unwrap_or(0) as i32
            }
            Amount::Party => {
                party_size(self.permanents(view).map(|(_, c)| c), self.you(e, view)) as i32
            }
            // Lands' types are settled in layer 4, mana costs are never changed.
            Amount::Domain => {
                let you = self.you(e, view);
                let mut types: Vec<card_model::BasicLandType> = Vec::new();
                for (_, c) in self.permanents(view) {
                    if c.controller == you && c.is(CardType::Land) {
                        for t in &c.land_types {
                            if !types.contains(t) {
                                types.push(*t);
                            }
                        }
                    }
                }
                types.len() as i32
            }
            Amount::Devotion(colors) => {
                let you = self.you(e, view);
                self.permanents(view)
                    .filter(|(_, c)| c.controller == you)
                    .map(|(id, c)| devotion(self.st, id, c, colors) as i32)
                    .sum()
            }
            // CR 607.2a. Count only objects in exile linked by the
            // same printed pair, including a copied definition.
            Amount::LinkedCardCount => linked_card_count(self.st, e.source, e.card) as i32,
            // These are independent of the current walk, including turn history.
            Amount::EnteredThisTurn { .. }
            | Amount::GreatestCommanderManaValue
            | Amount::GreatestCommanderInPlayOrCommand
            | Amount::GreatestExileManaValue
            | Amount::ChosenGraveyardSize
            | Amount::LargestGraveyard(_)
            | Amount::LargestHand(_)
            | Amount::MostDrawnThisTurn(_)
            | Amount::OpponentsDealtCombatDamage
            | Amount::OpponentsWithLargerHands
            | Amount::PlayersWithHandAtMost(_)
            | Amount::OpponentsWithHandAtMost(_)
            | Amount::PlaneswalkerActivationsThisTurn
            | Amount::SacrificedThisTurn(_)
            | Amount::AllSacrificedThisTurn(_)
            | Amount::DiscardsThisTurn(_)
            | Amount::PlayersWhoDiscardedThisTurn
            | Amount::OpponentDrawsThisTurn
            | Amount::LifeBelowStarting
            | Amount::CommanderCasts
            | Amount::OpponentsWithDraws(_)
            | Amount::OpponentsWithLandEntries(_)
            | Amount::OpponentsAttackedThisCombat
            | Amount::PlayersBeingAttacked(_)
            | Amount::OpponentsAttackedThisTurn
            | Amount::StartingLife
            | Amount::YourSpeed
            | Amount::CompletedDungeons
            | Amount::HasInitiative
            | Amount::CardsInExileOwnedBy(_)
            | Amount::AllCardsInExile
            | Amount::OwnedExileWithCounter(_)
            | Amount::Revolt
            | Amount::Void
            | Amount::CastThisTurn { .. }
            | Amount::CastThisTurnFrom(_)
            | Amount::HandSize
            | Amount::LifeTotal
            | Amount::AllUnspentMana
            | Amount::UnspentMana(_)
            | Amount::Players(_)
            | Amount::LifeAmong { .. }
            | Amount::CountersOnThis(_)
            | Amount::AllCountersOnThis
            | Amount::CounterKindsOnThis
            | Amount::Monarch(_)
            | Amount::TemptationsAsBearer
            | Amount::HaveRingBearer
            | Amount::CitysBlessing
            | Amount::EnduringStory
            | Amount::AllAttackersDeclared
            | Amount::CastTotalManaSpent
            | Amount::Converge
            | Amount::CastManaType(_)
            | Amount::AttackersDeclared
            | Amount::NoncombatDamageOfColor(_)
            | Amount::MaxOpponentDamageThisTurn
            | Amount::DamageToOpponents
            | Amount::NoncombatDamageToOpponents
            | Amount::LifeThisTurn { .. }
            | Amount::PlayersWhoLost
            | Amount::PlayersWhoLostLife
            | Amount::PlayersWithGraveyardAtLeast(_)
            | Amount::OpponentsWhoLostLife
            | Amount::OpponentsWithLessLife
            | Amount::EnergyRemovedThisTurn
            | Amount::DescentsThisTurn
            | Amount::CountersPlacedThisTurn(_)
            | Amount::PlayerCounters { .. } => {
                count_amount(self.st, a, e.source, self.you(e, view)) as i32
            }
            Amount::Calc(base, card_model::Calc::Remainder(_))
                if matches!(
                    base.as_ref(),
                    Amount::AllCountersOnThis | Amount::CountersOnThis(_)
                ) =>
            {
                count_amount(self.st, a, e.source, self.you(e, view)) as i32
            }
            Amount::Calc(base, op) => op.apply(self.amount(base, e, view).max(0) as u32) as i32,
            Amount::IfAtLeast {
                test,
                at_least,
                then,
                otherwise,
            } => {
                if self.amount(test, e, view) >= *at_least as i32 {
                    *then as i32
                } else {
                    *otherwise as i32
                }
            }
            // card-db rejects anything else in a static ability
            // (`Amount::countable_in_layers`).
            _ => 0,
        }
    }

    /// "You" for this effect: a static ability's source's current controller (layer 2 may
    /// have changed it), or the controller of a resolved effect.
    fn you(&self, e: &Eff<'_>, view: &View) -> PlayerId {
        match e.key {
            Key::Static { .. } | Key::Granted(_) => {
                view.get(&e.source).map_or(e.controller, |c| c.controller)
            }
            Key::NameSticker { .. }
            | Key::Resolved(_)
            | Key::FromZone { .. }
            | Key::Emblem { .. }
            | Key::Counter { .. } => e.controller,
        }
    }

    fn affected(&self, e: &Eff<'_>, view: &View) -> Vec<ObjectId> {
        if let Some(set) = self.started.get(&e.key) {
            return set
                .iter()
                .copied()
                .filter(|o| view.contains_key(o))
                .collect();
        }
        match e.affected {
            Aff::Locked(ids) => ids
                .iter()
                .copied()
                .filter(|o| view.contains_key(o))
                .collect(),
            Aff::Dynamic(Affected::Pair) => {
                // Type and control changes precede the granted abilities
                // and power/toughness bonuses in these static effects.
                self.st
                    .pairs
                    .iter()
                    .find_map(|&(p, pair)| {
                        (pair.contains(&e.source)
                            && pair.iter().all(|id| {
                                view.get(id)
                                    .is_some_and(|c| c.controller == p && c.is(CardType::Creature))
                            }))
                        .then(|| pair.to_vec())
                    })
                    .unwrap_or_default()
            }
            Aff::Dynamic(Affected::This) => {
                if view.contains_key(&e.source) {
                    alloc::vec![e.source]
                } else {
                    Vec::new()
                }
            }
            // CR 613.5–6 (2026-11-06): filter the one object in the view at this
            // layer. The started set above keeps that choice across subsequent layers.
            Aff::Dynamic(Affected::Qualified {
                host,
                filter,
                attachment,
            }) => {
                let id = if *host {
                    self.st.object(e.source).attached_to
                } else {
                    Some(e.source)
                };
                // An enchanted creature is a permanent, even when
                // this Aura previously enchanted a graveyard card.
                let Some((id, c)) = id
                    .filter(|id| {
                        !*host
                            || self
                                .st
                                .objects
                                .get(id)
                                .is_some_and(|o| o.zone == Zone::Battlefield)
                    })
                    .and_then(|id| view.get(&id).map(|c| (id, c)))
                else {
                    return Vec::new();
                };
                if !matches_in(
                    self.st,
                    filter,
                    c,
                    self.st.object(id),
                    e.source,
                    self.you(e, view),
                    Some(view),
                ) {
                    return Vec::new();
                }
                // CR 301.5a, 303.4b: look for an actual attachment, not just something
                // that could equip or enchant this permanent. Never recurse into chars.
                if let Some(test) = attachment {
                    use card_model::AttachmentTest;
                    let mut matches = self.permanents(view).filter(|(other, a)| {
                        self.st.object(*other).attached_to == Some(id)
                            && match test {
                                AttachmentTest::Equipment | AttachmentTest::MultipleEquipment => {
                                    a.has_subtype("Equipment")
                                }
                                AttachmentTest::Aura => a.has_subtype("Aura"),
                                AttachmentTest::OtherAura => {
                                    *other != e.source && a.has_subtype("Aura")
                                }
                            }
                    });
                    // D-1828. Count the source if it is still an Equipment.
                    let index = usize::from(*test == AttachmentTest::MultipleEquipment);
                    if matches.nth(index).is_none() {
                        return Vec::new();
                    }
                }
                alloc::vec![id]
            }
            Aff::Dynamic(Affected::All(sel)) => {
                let you = self.you(e, view);
                let mut set: Vec<ObjectId> = self
                    .permanents(view)
                    .filter(|(id, c)| {
                        matches_in(
                            self.st,
                            sel,
                            c,
                            self.st.object(*id),
                            e.source,
                            you,
                            Some(view),
                        )
                    })
                    .map(|(id, _)| id)
                    .collect();
                // In id order, as the view is.
                set.sort_unstable();
                set
            }
            // D-091: every object in those zones that matches (CR 611.3a).
            Aff::Dynamic(Affected::InZones { cards, zones }) => {
                let you = self.you(e, view);
                view.iter()
                    .filter(|(id, c)| {
                        let o = self.st.object(**id);
                        if !zones.iter().any(|z| in_affect_zone(*z, o.zone))
                            || (o.spell_copy && cards.token == Some(false))
                        {
                            return false;
                        }
                        // D-1765. A spell can also be an owned card outside
                        // the battlefield. The copy of a spell never is one.
                        let mut owned;
                        let sel = if o.zone == Zone::Stack
                            && c.controller != you
                            && o.owner == you
                            && crate::copy::is_card(o)
                            && cards.includes_owned_spells(zones)
                        {
                            owned = cards.clone();
                            owned.controller = Who::Any;
                            &owned
                        } else {
                            cards
                        };
                        matches_in(self.st, sel, c, o, e.source, you, Some(view))
                    })
                    .map(|(id, _)| *id)
                    .collect()
            }
            // Only lasting effects are about something; they change no characteristics
            // (card-db sees to that).
            Aff::Dynamic(Affected::Remembered) => {
                // CR 701.54c. A Ring follows the current designation,
                // including if its bearer has stopped being a creature.
                self.st
                    .player(e.controller)
                    .ring
                    .filter(|r| r.emblem == e.source)
                    .and_then(|_| self.st.ring_bearer(e.controller))
                    .filter(|id| view.get(id).is_some_and(|c| c.controller == e.controller))
                    .into_iter()
                    .collect()
            }
            // CR 303.4m: "enchanted [object]" = whatever the source is attached to.
            Aff::Dynamic(Affected::Enchanted) => self
                .st
                .objects
                .get(&e.source)
                .and_then(|o| o.attached_to)
                .filter(|t| view.contains_key(t) && self.st.object(*t).zone == Zone::Battlefield)
                .into_iter()
                .collect(),
        }
    }

    /// CR 113.2c, 602.5c. Keep each original definition, including
    /// activation costs and zone restrictions. The recipient becomes
    /// the source. Distinguish identical text acquired from different
    /// objects for once-per-turn restrictions.
    fn acquired(&self, e: &Eff<'_>, part: &ContinuousEffect, view: &View) -> Vec<AbilityId> {
        let all = Selector::default();
        let (from, different_name, nonmana, loyalty_only): (&Selector, _, _, _) = match part {
            ContinuousEffect::GainCraftActivated => (&all, false, false, false),
            ContinuousEffect::GainActivated {
                from,
                different_name,
                nonmana,
                loyalty_only,
                ..
            } => (
                from,
                *different_name,
                *nonmana || *loyalty_only,
                *loyalty_only,
            ),
            ContinuousEffect::GainLinkedActivated(from)
            | ContinuousEffect::GainTopActivated(from) => (from, false, false, false),
            _ => return Vec::new(),
        };
        let you = self.you(e, view);
        let mut out = Vec::new();
        let mut read = |id: ObjectId, c: &Characteristics| {
            if different_name && view.get(&e.source).is_some_and(|s| s.name == c.name) {
                return;
            }
            if !matches_in(
                self.st,
                from,
                c,
                self.st.object(id),
                e.source,
                you,
                Some(view),
            ) {
                return;
            }
            ActivationGrant {
                nonmana,
                loyalty_only,
                any_color: matches!(
                    part,
                    ContinuousEffect::GainActivated {
                        any_color: true,
                        ..
                    }
                ),
            }
            .append(self.st, id, c, &mut out);
        };
        let mut card = |id| {
            let o = self.st.object(id);
            if !o.is_token && o.face_down.is_none() {
                // D-091. Only objects reached by a cross-zone effect
                // need a layered entry. The others are unchanged.
                match view.get(&id) {
                    Some(c) => read(id, c),
                    None => read(id, &object_base(self.st, o, o.face)),
                }
            }
        };
        match part {
            ContinuousEffect::GainTopActivated(_) => {
                if self.st.hidden_top != Some(you)
                    && let Some(id) = crate::players::library_top(self.st, you)
                {
                    card(id);
                }
            }
            ContinuousEffect::GainCraftActivated => {
                for id in self.st.object(e.source).craft_materials() {
                    if self
                        .st
                        .objects
                        .get(&id)
                        .is_some_and(|o| o.zone == Zone::Exile)
                    {
                        card(id);
                    }
                }
            }
            ContinuousEffect::GainLinkedActivated(_) => {
                for id in self.st.linked_exile(e.source, e.card) {
                    card(id);
                }
            }
            ContinuousEffect::GainActivated {
                graveyards: true, ..
            } => {
                for id in objects_in(self.st, card_model::AffectZone::Graveyard) {
                    card(id);
                }
            }
            _ => {
                for (id, c) in self.permanents(view) {
                    read(id, c);
                }
            }
        }
        out
    }

    /// CR 400.7, 702.167c. Recheck object identity, visibility and
    /// zone. A permanent paid as a creature can now be a noncreature
    /// card. Its other printed abilities can still matter.
    fn craft_cards<'w>(
        &'w self,
        source: ObjectId,
        view: &'w View,
    ) -> impl Iterator<Item = (ObjectId, Characteristics)> + 'w {
        self.st
            .object(source)
            .craft_materials()
            .filter_map(move |id| {
                let o = self.st.objects.get(&id)?;
                if o.zone != Zone::Exile || !crate::copy::is_card(o) || o.face_down.is_some() {
                    return None;
                }
                let c = view
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| object_base(self.st, o, o.face));
                Some((id, c))
            })
    }

    fn craft_power(&self, source: ObjectId, view: &View) -> i32 {
        // CR 107.1b. Sum signed values before limiting the result.
        self.craft_cards(source, view)
            .map(|(id, c)| i64::from(self.card_stats(id, c, view).0))
            .sum::<i64>()
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    }

    fn craft_keywords(
        &self,
        source: ObjectId,
        listed: &[card_model::SharedKeyword],
        view: &View,
    ) -> Vec<Keyword> {
        let mut result = Vec::new();
        for (_, c) in self.craft_cards(source, view) {
            for k in c.keywords {
                if listed.iter().any(|entry| entry.includes(k)) && !result.contains(&k) {
                    result.push(k);
                }
            }
        }
        result
    }

    /// D-1200. CR 607.2a, 607.3. Multiple entries can resolve.
    /// An animated land card is usually no longer a creature.
    fn linked_creature(&self, e: &Eff<'_>, view: &View) -> Option<(ObjectId, Characteristics)> {
        self.st
            .linked_exile(e.source, e.card)
            .filter_map(|id| {
                let o = self.st.object(id);
                if !crate::copy::is_card(o) || o.face_down.is_some() {
                    return None;
                }
                let c = view
                    .get(&id)
                    .cloned()
                    .unwrap_or_else(|| object_base(self.st, o, o.face));
                c.is(CardType::Creature).then_some((id, c))
            })
            .max_by_key(|(id, _)| self.st.object(*id).timestamp)
    }

    fn linked_types(&self, e: &Eff<'_>, view: &View) -> Option<(bool, Vec<String>)> {
        let (_, mut c) = self.linked_creature(e, view)?;
        c.subtypes.retain(|kind| card_model::is_creature_type(kind));
        Some((c.all_creature_types, c.subtypes))
    }

    /// CR 604.3, 613.4b. Read a linked card in exile using this
    /// view. Starting a second layer walk here would recurse.
    fn linked_base(&self, e: &Eff<'_>, view: &View) -> Option<(i32, i32)> {
        let (source, c) = self.linked_creature(e, view)?;
        Some(self.card_stats(source, c, view))
    }

    /// CR 604.3. Evaluate nonbattlefield cards' own characteristic-defining
    /// abilities in this walk, using the card's owner for "you".
    fn card_stats(&self, source: ObjectId, mut c: Characteristics, view: &View) -> (i32, i32) {
        let o = self.st.object(source);
        for &ability in &c.abilities {
            let AbilityDef::Static {
                affected: Affected::This,
                effects,
                ..
            } = self.st.catalog.ability(ability)
            else {
                continue;
            };
            for part in effects {
                if let ContinuousEffect::SetPTBy { power, toughness } = part {
                    let origin = Eff {
                        key: Key::Static { source, ability },
                        source,
                        card: ability.card,
                        controller: o.owner,
                        timestamp: o.timestamp,
                        parts: effects,
                        affected: Aff::Dynamic(&Affected::This),
                        cond: None,
                        held: Some(ability),
                    };
                    if let Some(power) = power {
                        c.power = Some(self.amount(power, &origin, view));
                    }
                    if let Some(toughness) = toughness {
                        c.toughness = Some(self.amount(toughness, &origin, view));
                    }
                }
            }
        }
        apply_stat_counters(&mut c, o);
        (c.power.unwrap_or(0), c.toughness.unwrap_or(0))
    }

    fn apply(&self, e: &Eff<'_>, layer: Layer, set: &[ObjectId], view: &mut View) {
        if let Key::NameSticker { source, index } = e.key {
            if let Some(c) = view.get_mut(&source) {
                let o = self.st.object(source);
                o.name_stickers[index].apply(self.st, o.owner, &mut c.name);
            }
            return;
        }
        let you = self.you(e, view);
        for part in e.parts.iter().filter(|p| layer_of(p) == layer) {
            // "+X/+X for each …" in a static ability: counted now (CR 611.3a: it isn't
            // locked in), before anything is changed.
            let counted;
            let aura_ids;
            let mut keep: &[ObjectId] = &[];
            let part = match part {
                // CR 607.2d, 607.5a. Read the last choice made for this
                // pair. A copy can have the ability without a choice.
                ContinuousEffect::SetAttachedName | ContinuousEffect::SetAttachedCreatureType => {
                    use crate::objects::LinkedValue;
                    let Some(ability) = e.held else { continue };
                    let key = self.st.catalog.printed_ability(ability);
                    if let Some(LinkedValue::EquipmentIdentity { name, kind }) = self
                        .st
                        .object(e.source)
                        .linked_choices
                        .iter()
                        .find(|c| {
                            matches!(c.value, LinkedValue::EquipmentIdentity { .. })
                                && c.matches(key, c.value)
                        })
                        .map(|c| c.value)
                    {
                        for id in set {
                            let Some(c) = view.get_mut(id) else { continue };
                            if matches!(part, ContinuousEffect::SetAttachedName) {
                                if let Some(name) = name {
                                    c.name.clone_from(&self.st.catalog.get(name).name);
                                }
                            } else if c.is(CardType::Creature) || c.is(CardType::Kindred) {
                                apply_part(
                                    self.st,
                                    c,
                                    &ContinuousEffect::LoseCreatureTypes,
                                    you,
                                    &[],
                                    &[],
                                );
                                c.subtypes.push(kind.name().into());
                            }
                        }
                    }
                    continue;
                }
                ContinuousEffect::AddLinkedCreatureTypes => {
                    if let Some((all, types)) = self.linked_types(e, view) {
                        for id in set {
                            if let Some(c) = view.get_mut(id)
                                && (c.is(CardType::Creature) || c.is(CardType::Kindred))
                            {
                                c.all_creature_types |= all;
                                for t in &types {
                                    if !c.subtypes.contains(t) {
                                        c.subtypes.push(t.clone());
                                    }
                                }
                            }
                        }
                    }
                    continue;
                }
                ContinuousEffect::SetCraftPower => {
                    let power = self.craft_power(e.source, view);
                    counted = ContinuousEffect::SetPT(power, power);
                    &counted
                }
                ContinuousEffect::GainCraftKeywords(listed) => {
                    counted =
                        ContinuousEffect::AddKeywords(self.craft_keywords(e.source, listed, view));
                    &counted
                }
                ContinuousEffect::SetLinkedBase => {
                    let Some((power, toughness)) = self.linked_base(e, view) else {
                        continue;
                    };
                    counted = ContinuousEffect::SetPT(power, toughness);
                    &counted
                }
                // CR 613.4a: a characteristic-defining ability sets power and/or toughness.
                ContinuousEffect::SetPTBy { power, toughness } => {
                    let p = power.as_ref().map(|a| self.amount(a, e, view));
                    let t = toughness.as_ref().map(|a| self.amount(a, e, view));
                    for id in set {
                        if let Some(c) = view.get_mut(id) {
                            if let Some(p) = p {
                                c.power = Some(p);
                            }
                            if let Some(t) = t {
                                c.toughness = Some(t);
                            }
                        }
                    }
                    continue;
                }
                ContinuousEffect::LoseGraveyardEnchant => {
                    for id in set {
                        if let Some(c) = view.get_mut(id) {
                            c.abilities.retain(|a| {
                                !matches!(
                                    self.st.catalog.ability(*a),
                                    AbilityDef::Enchant(
                                        card_model::TargetFilter::CardInGraveyard { .. }
                                    )
                                )
                            });
                        }
                    }
                    continue;
                }
                ContinuousEffect::GainActivated { .. }
                | ContinuousEffect::GainCraftActivated
                | ContinuousEffect::GainLinkedActivated(_)
                | ContinuousEffect::GainTopActivated(_)
                | ContinuousEffect::FixedActivations(_) => {
                    let dynamic;
                    let gained = match part {
                        ContinuousEffect::FixedActivations(ids) => ids,
                        _ => {
                            dynamic = self.acquired(e, part, view);
                            &dynamic
                        }
                    };
                    for id in set {
                        if let Some(c) = view.get_mut(id) {
                            c.abilities.extend_from_slice(gained);
                        }
                    }
                    continue;
                }
                // CR 113.2c: the object has the ability (once more, if it had it).
                ContinuousEffect::GrantAbilities(indices) => {
                    for id in set {
                        if let Some(c) = view.get_mut(id) {
                            c.abilities.extend(indices.iter().map(|&index| {
                                let mut grant = AbilityId::granted(e.card, index);
                                if tracks_grantor(self.st.catalog.ability(grant))
                                    || self.st.catalog.get(e.card).abilities.iter().any(|a| {
                                        matches!(a, AbilityDef::Cipher { trigger } if *trigger == index)
                                    })
                                {
                                    grant.gained_from = Some(e.source.0);
                                }
                                grant
                            }));
                        }
                    }
                    continue;
                }
                // CR 607.2d: the type chosen for the effect's source; nothing if none was
                // (CR 607.5a). CR 205.3d: only a creature or kindred can gain it.
                ContinuousEffect::AddChosenType | ContinuousEffect::SetChosenLandType => {
                    let chosen = crate::chosen::of_source(self.st, e.source);
                    if let Some(kind) = chosen.iter().find_map(|c| match c {
                        card_model::Chosen::BasicLand(t) => Some(*t),
                        _ => None,
                    }) {
                        let replace = matches!(part, ContinuousEffect::SetChosenLandType)
                            .then(|| ContinuousEffect::SetLandTypes(alloc::vec![kind]));
                        for id in set {
                            if let Some(c) = view.get_mut(id)
                                && c.is(CardType::Land)
                            {
                                if let Some(effect) = &replace {
                                    apply_part(self.st, c, effect, you, &[], &[]);
                                } else if !c.land_types.contains(&kind) {
                                    c.land_types.push(kind);
                                }
                            }
                        }
                        continue;
                    }
                    if matches!(part, ContinuousEffect::SetChosenLandType) {
                        continue;
                    }
                    if let Some(t) = chosen.iter().find_map(|c| match c {
                        card_model::Chosen::CreatureType(t) => Some(t.name()),
                        card_model::Chosen::Color(_)
                        | card_model::Chosen::CardType(_)
                        | card_model::Chosen::NontraditionalType(_)
                        | card_model::Chosen::Number(_)
                        | card_model::Chosen::BasicLand(_)
                        | card_model::Chosen::Player(_)
                        | card_model::Chosen::TwoPlayers(_)
                        | card_model::Chosen::CardName { .. }
                        | card_model::Chosen::KeywordPair(_)
                        | card_model::Chosen::Word(_) => None,
                    }) {
                        for id in set {
                            if let Some(c) = view.get_mut(id)
                                && (c.is(CardType::Creature) || c.is(CardType::Kindred))
                                && !c.subtypes.iter().any(|s| s == t)
                            {
                                c.subtypes.push(t.into());
                            }
                        }
                    }
                    continue;
                }
                // CR 611.3a, 613.4c. Only read properties settled
                // before this layer. Earlier recipients' new P/T
                // cannot affect the counts of subsequent recipients.
                ContinuousEffect::ModifyEach {
                    power,
                    toughness,
                    per,
                } => {
                    use card_model::AffectedCount::*;
                    for id in set {
                        let Some(c) = view.get(id) else { continue };
                        let n = match per {
                            SharingCreatureType { .. }
                            | SameNameYouControl
                            | LegendaryYouControl => {
                                self.permanents(view)
                                    .filter(|(other, peer)| {
                                        other != id
                                            && peer.is(CardType::Creature)
                                            && match per {
                                                SharingCreatureType { you_control } => {
                                                    (!you_control || peer.controller == you)
                                                        && c.shares_creature_type(peer)
                                                }
                                                SameNameYouControl => {
                                                    peer.controller == you
                                                        && !c.name.is_empty()
                                                        && peer.name == c.name
                                                }
                                                _ => {
                                                    peer.controller == you
                                                        && peer
                                                            .supertypes
                                                            .contains(&Supertype::Legendary)
                                                }
                                            }
                                    })
                                    .count() as i32
                            }
                            // CR 802.2a, 508.4. Include creatures that entered
                            // attacking, with their own defender for each copy.
                            DefenderControls(kind) => self
                                .st
                                .combat
                                .as_ref()
                                .and_then(|combat| {
                                    combat.attackers.iter().find(|a| a.attacker == *id)
                                })
                                .map_or(0, |a| {
                                    self.permanents(view)
                                        .filter(|(_, other)| {
                                            other.controller == a.defender && other.is(*kind)
                                        })
                                        .count() as i32
                                }),
                            Counters(kind) => self.st.object(*id).counters_of(*kind) as i32,
                            AllCounters => {
                                self.st
                                    .object(*id)
                                    .counters
                                    .values()
                                    .copied()
                                    .fold(0u32, u32::saturating_add)
                                    .min(i32::MAX as u32) as i32
                            }
                            Equipment | Aura | AuraOrEquipment => {
                                self.permanents(view)
                                    .filter(|(other, gear)| {
                                        self.st.object(*other).attached_to == Some(*id)
                                            && ((*per != Aura && gear.has_subtype("Equipment"))
                                                || (*per != Equipment && gear.has_subtype("Aura")))
                                    })
                                    .count() as i32
                            }
                            Colors => c.colors.len() as i32,
                            AttacksThisTurn => {
                                c.declarations.attacks_this_turn().min(i32::MAX as u32) as i32
                            }
                            ManaSymbols(color) => c
                                .mana_cost
                                .as_ref()
                                .map_or(0, |cost| cost.devotion(&[*color]) as i32),
                        };
                        let bonus = ContinuousEffect::ModifyPT(
                            n.saturating_mul(*power),
                            n.saturating_mul(*toughness),
                        );
                        if let Some(c) = view.get_mut(id) {
                            apply_part(self.st, c, &bonus, you, &[], &[]);
                        }
                    }
                    continue;
                }
                ContinuousEffect::ModifyPTBy { power, toughness } => {
                    let value = |s: &card_model::Signed| {
                        let n = self.amount(&s.amount, e, view);
                        if s.negative { -n } else { n }
                    };
                    counted = ContinuousEffect::ModifyPT(value(power), value(toughness));
                    &counted
                }
                // CR 613.4b, 613.6. Keep the set selected in
                // earlier layers, even for a type it no longer has.
                ContinuousEffect::SetBaseEqual(value) => {
                    use card_model::StaticBase::*;
                    let creatures = if matches!(value, CreaturesYouControl) {
                        self.permanents(view)
                            .filter(|(_, c)| c.controller == you && c.is(CardType::Creature))
                            .count() as i32
                    } else {
                        0
                    };
                    for id in set {
                        if let Some(c) = view.get_mut(id) {
                            let n = match value {
                                ManaValue => c.mana_value() as i32,
                                Counters(kind) => self.st.object(*id).counters_of(*kind) as i32,
                                // CR 107.1b. Setting to a negative value
                                // keeps it, unlike an ordinary count.
                                LifeTotal => self.st.player(you).life,
                                CreaturesYouControl => creatures,
                            };
                            c.power = Some(n);
                            c.toughness = Some(n);
                        }
                    }
                    continue;
                }
                // D-119: stored with fixed amounts (frames::resolve counts them as the effect
                // begins); anything else is counted here, as `ModifyPTBy` is.
                ContinuousEffect::SetBasePT { power, toughness }
                    if [power, toughness]
                        .into_iter()
                        .flatten()
                        .any(|a| !matches!(**a, Amount::Fixed(_))) =>
                {
                    let fixed = |a: &Option<alloc::boxed::Box<Amount>>| {
                        a.as_ref().map(|a| {
                            alloc::boxed::Box::new(Amount::Fixed(
                                self.amount(a, e, view).max(0) as u32
                            ))
                        })
                    };
                    counted = ContinuousEffect::SetBasePT {
                        power: fixed(power),
                        toughness: fixed(toughness),
                    };
                    &counted
                }
                ContinuousEffect::ChosenKeywordPair(menu) => {
                    let Some(pair) =
                        crate::chosen::of_source(self.st, e.source)
                            .iter()
                            .find_map(|v| match v {
                                card_model::Chosen::KeywordPair(pair) if pair.menu() == *menu => {
                                    Some(pair.selected())
                                }
                                _ => None,
                            })
                    else {
                        continue;
                    };
                    counted = ContinuousEffect::AddKeywords(pair.to_vec());
                    &counted
                }
                // CR 702.16n. All Auras on this host are exempt
                // from this instance. A new attachment still checks
                // ordinary protection before it can get there.
                ContinuousEffect::ProtectionKeepingAuras => {
                    aura_ids = self
                        .st
                        .zones
                        .battlefield
                        .iter()
                        .copied()
                        .filter(|id| {
                            self.st
                                .object(*id)
                                .attached_to
                                .is_some_and(|host| set.contains(&host))
                                && view.get(id).is_some_and(|c| {
                                    crate::attach::kind(c) == crate::attach::Kind::Aura
                                })
                        })
                        .collect::<Vec<_>>();
                    keep = &aura_ids;
                    counted = ContinuousEffect::AddKeywords(color_protection(Color::ALL));
                    &counted
                }
                // CR 109.5, 613.1e–f. Read the source controller's
                // permanents after all control and color effects.
                ContinuousEffect::ProtectionFromControlledColors => {
                    keep = core::slice::from_ref(&e.source);
                    let colors = Color::ALL.into_iter().filter(|color| {
                        self.st
                            .zones
                            .battlefield
                            .iter()
                            .filter_map(|id| view.get(id))
                            .any(|c| c.controller == you && c.colors.contains(color))
                    });
                    counted = ContinuousEffect::AddKeywords(color_protection(colors));
                    &counted
                }
                ContinuousEffect::AuraProtection(_)
                | ContinuousEffect::ProtectionKeepingAttachments => {
                    let quality = if let ContinuousEffect::AuraProtection(q) = part {
                        keep = core::slice::from_ref(&e.source);
                        *q
                    } else {
                        // CR 702.16p. Finish the batch before this grant
                        // can affect a simultaneous Equipment attachment.
                        let Some(ids) = self.st.protected_attachments.get(&e.source) else {
                            continue;
                        };
                        keep = ids;
                        card_model::Quality::ChosenColor
                    };
                    let chosen = crate::chosen::of_source(self.st, e.source);
                    counted = ContinuousEffect::AddKeywords(crate::chosen::bind_keywords(
                        &[Keyword::Protection(quality)],
                        chosen,
                    ));
                    &counted
                }
                // CR 109.5, 702.124c, 903.4a/f. The controller of
                // this static ability can differ from the controller
                // of what gains protection. Use the same fixed color
                // identities as mana production.
                ContinuousEffect::ProtectionOutsideIdentity => {
                    use crate::mana::ManaType;
                    if !self.st.commanders.iter().any(|(owner, _)| *owner == you) {
                        continue;
                    }
                    let identity = crate::frames::cast::identity_mask(self.st, you);
                    let outside = Color::ALL
                        .into_iter()
                        .filter(|&c| identity & (1 << ManaType::from_color(c).index()) == 0);
                    counted = ContinuousEffect::AddKeywords(color_protection(outside));
                    &counted
                }
                // CR 607.2d, 613.1e. Bind once per source. Reuse
                // the ordinary color effects and timestamp order.
                ContinuousEffect::AddChosenColor | ContinuousEffect::SetChosenColor => {
                    let Some(color) =
                        crate::chosen::color(crate::chosen::of_source(self.st, e.source))
                    else {
                        continue;
                    };
                    counted = if matches!(part, ContinuousEffect::SetChosenColor) {
                        ContinuousEffect::SetColors(alloc::vec![color])
                    } else {
                        ContinuousEffect::AddColors(alloc::vec![color])
                    };
                    &counted
                }
                // "Protection from the chosen color" (D-108): the color chosen for the
                // effect's source (CR 607.2d); none chosen, no protection (CR 607.5a).
                ContinuousEffect::AddKeywords(ks)
                    if crate::chosen::keywords_refer_to_chosen(ks) =>
                {
                    let chosen = crate::chosen::of_source(self.st, e.source);
                    counted =
                        ContinuousEffect::AddKeywords(crate::chosen::bind_keywords(ks, chosen));
                    &counted
                }
                // CR 800.4a: "any effects which give that player control of any objects …
                // end" as the player leaves the game (a resolved effect: a static one is gone
                // with its source).
                ContinuousEffect::GainControl if !self.st.in_game(you) => continue,
                // D-557. One control effect can give control to
                // several players. The activator need not be one.
                ContinuousEffect::OwnerControl => {
                    for id in set {
                        if let Some(c) = view.get_mut(id) {
                            c.controller = self.st.object(*id).owner;
                        }
                    }
                    continue;
                }
                other => other,
            };
            for id in set {
                if let Some(c) = view.get_mut(id) {
                    let prohibited = self.prohibited.get(id).map_or(&[][..], Vec::as_slice);
                    apply_part(self.st, c, part, you, prohibited, keep);
                }
            }
        }
    }

    /// Can anything still change whether `a` exists or what it applies to? Not for a
    /// resolved effect (it exists until it ends and its set was locked in, CR 611.2c), nor
    /// for a static effect that began applying in an earlier layer (CR 613.6).
    fn can_depend(&self, a: &Eff<'_>) -> bool {
        (a.held.is_some() || matches!(a.key, Key::FromZone { .. }))
            && !self.started.contains_key(&a.key)
    }

    /// A cheap, conservative pre-check for [`Walk::depends`]: could what `b` does in this
    /// layer change `a`'s existence or the set `a` applies to? `false` only when it
    /// certainly can't — then the full comparison (which copies the whole view) is skipped.
    /// Without this, many effects in one layer cost a copy of the view per pair of them.
    fn could_matter(a: &Eff<'_>, b: &Eff<'_>, layer: Layer) -> bool {
        if matches!(b.key, Key::NameSticker { .. }) || Self::reads_other_objects(a, layer) {
            return true;
        }
        let affected = match a.affected {
            // An attachment test can see type changes on a third object (D-125).
            Aff::Dynamic(Affected::Qualified {
                attachment: Some(_),
                ..
            }) if layer == Layer::L4 => return true,
            Aff::Dynamic(
                Affected::All(sel)
                | Affected::InZones { cards: sel, .. }
                | Affected::Qualified { filter: sel, .. },
            ) => Some(sel),
            // "This" and "enchanted": the set doesn't look at characteristics. Only the
            // ability's existence can change.
            Aff::Dynamic(
                Affected::This | Affected::Enchanted | Affected::Remembered | Affected::Pair,
            ) => None,
            Aff::Locked(_) => return false,
        };
        // Either branch could be affected within this layer. The full
        // comparison below has the source and every qualifying object.
        if matches!(
            a.cond,
            Some(
                Condition::SourceMatches { .. }
                    | Condition::DuringTurn { .. }
                    | Condition::EquippedInCombatWith(_)
            )
        ) {
            return true;
        }
        // The permanents an "as long as" condition counts are looked at the same way.
        let counted = match a.cond {
            Some(
                Condition::Control { what, .. }
                | Condition::ControlAtMost { what, .. }
                | Condition::OpponentControlsMore(what),
            ) => core::slice::from_ref(what),
            Some(Condition::ControlPair(pair)) => pair.as_slice(),
            Some(Condition::Compare { amount, .. }) if counts_in_layer(amount, layer) => {
                return true;
            }
            Some(Condition::Compare { amount, .. }) => counted_selectors(amount),
            _ => &[],
        };
        // D-186. An alternative may inspect a type, color or keyword
        // absent from the outer selector. Use the full dependency test.
        if affected
            .into_iter()
            .chain(counted)
            .any(|s| !s.one_of.is_empty())
        {
            return true;
        }
        // An attachment's controller or type can change without
        // changing the host itself.
        if matches!(layer, Layer::L2 | Layer::L4)
            && affected
                .into_iter()
                .chain(counted)
                .any(Selector::checks_attachments)
        {
            return true;
        }
        // A host's type may change even when the attachment itself does not.
        if layer == Layer::L4
            && affected
                .into_iter()
                .chain(counted)
                .any(|s| matches!(s.attachment, Some(AttachmentFilter::OnType(..))))
        {
            return true;
        }
        b.parts.iter().filter(|p| layer_of(p) == layer).any(|p| {
            affected.into_iter().chain(counted).any(|s| match p {
                // A selector that asks about no type (card type or subtype) can't be changed
                // by a type being added or removed; one that asks only about subtypes, by a
                // card type only (a changeling's creature types follow its card types).
                ContinuousEffect::AddTypes {
                    card_types,
                    subtypes,
                    land_types,
                } => {
                    (s.with_abilities.is_some()
                        && (!land_types.is_empty() || card_types.contains(&CardType::Land)))
                        || (!card_types.is_empty() && (asks_card_types(s) || asks_subtypes(s)))
                        || ((!subtypes.is_empty() || !land_types.is_empty()) && asks_subtypes(s))
                }
                ContinuousEffect::SetTypes { .. } | ContinuousEffect::RemoveTypes(_) => {
                    asks_card_types(s) || asks_subtypes(s) || s.with_abilities.is_some()
                }
                ContinuousEffect::MakeLegendary
                | ContinuousEffect::LoseLegendary
                | ContinuousEffect::LoseSnow => {
                    s.historic.is_some() || !s.supertypes.is_empty() || !s.not_supertypes.is_empty()
                }
                ContinuousEffect::RemoveSubtypes(_) => asks_subtypes(s),
                ContinuousEffect::AddChosenType
                | ContinuousEffect::AddLinkedCreatureTypes
                | ContinuousEffect::AddAllCreatureTypes
                | ContinuousEffect::SetAttachedCreatureType
                | ContinuousEffect::LoseCreatureTypes => asks_subtypes(s),
                ContinuousEffect::SetColors(_)
                | ContinuousEffect::AddColors(_)
                | ContinuousEffect::AddChosenColor
                | ContinuousEffect::SetChosenColor => {
                    !s.colors.is_empty()
                        || !s.not_colors.is_empty()
                        || s.color_count.is_some()
                        || s.chosen == Some(card_model::OfChosen::Color)
                }
                ContinuousEffect::AddKeywords(_)
                | ContinuousEffect::GainCraftKeywords(_)
                | ContinuousEffect::ChosenKeywordPair(_)
                | ContinuousEffect::ProtectionKeepingAuras
                | ContinuousEffect::ProtectionFromControlledColors
                | ContinuousEffect::ProtectionKeepingAttachments
                | ContinuousEffect::AuraProtection(_)
                | ContinuousEffect::HexproofFromOwnColors
                | ContinuousEffect::ProtectionOutsideIdentity
                | ContinuousEffect::LoseKeywords(_)
                | ContinuousEffect::LoseLandwalk
                | ContinuousEffect::LoseProtection
                | ContinuousEffect::LoseWard
                | ContinuousEffect::CantHaveKeywords(_) => {
                    s.with_toxic.is_some()
                        || s.with_abilities.is_some()
                        || s.with_protection.is_some()
                        || !s.keywords.is_empty()
                        || !s.not_keywords.is_empty()
                }
                ContinuousEffect::SetPT(..)
                | ContinuousEffect::SetBaseEqual(_)
                | ContinuousEffect::SetBaseStat { .. }
                | ContinuousEffect::SetLinkedBase
                | ContinuousEffect::SetBasePT { .. }
                | ContinuousEffect::SetPTBy { .. }
                | ContinuousEffect::SetCraftPower
                | ContinuousEffect::ModifyPT(..)
                | ContinuousEffect::ModifyEach { .. }
                | ContinuousEffect::ModifyPTBy { .. }
                | ContinuousEffect::ModifyByControllerCounters { .. }
                | ContinuousEffect::DoublePT { .. }
                | ContinuousEffect::TriplePT { .. }
                | ContinuousEffect::SwitchPT => s.looks_at_pt(),
                ContinuousEffect::LoseAllAbilities
                | ContinuousEffect::SetAttachedName
                | ContinuousEffect::SetName(_)
                | ContinuousEffect::GainControl
                | ContinuousEffect::OwnerControl
                | ContinuousEffect::SetChosenLandType
                | ContinuousEffect::SetLandTypes(_) => true,
                ContinuousEffect::GainActivated { .. }
                | ContinuousEffect::GainCraftActivated
                | ContinuousEffect::GainLinkedActivated(_)
                | ContinuousEffect::GainTopActivated(_)
                | ContinuousEffect::LoseGraveyardEnchant
                | ContinuousEffect::FixedActivations(_)
                | ContinuousEffect::GrantAbilities(_) => s.with_abilities.is_some(),
            }) || matches!(
                p,
                // The ability itself can be removed; whose it is changes "you".
                ContinuousEffect::LoseAllAbilities
                    | ContinuousEffect::GainControl
                    | ContinuousEffect::OwnerControl
                    | ContinuousEffect::SetChosenLandType
                    | ContinuousEffect::SetLandTypes(_)
            )
        })
    }

    fn reads_other_objects(e: &Eff<'_>, layer: Layer) -> bool {
        if layer == Layer::L7a && e.parts.contains(&ContinuousEffect::SetCraftPower) {
            return true;
        }
        if layer == Layer::L4 && e.parts.contains(&ContinuousEffect::AddLinkedCreatureTypes) {
            return true;
        }
        layer == Layer::L6
            && e.parts.iter().any(|p| {
                matches!(
                    p,
                    ContinuousEffect::GainActivated { .. }
                        | ContinuousEffect::GainCraftActivated
                        | ContinuousEffect::GainCraftKeywords(_)
                        | ContinuousEffect::GainLinkedActivated(_)
                        | ContinuousEffect::GainTopActivated(_)
                )
            })
    }

    /// CR 613.8a. A grant of other objects' types or abilities
    /// can change what it does without changing recipients.
    fn grant_changes(&self, e: &Eff<'_>, layer: Layer, before: &View, after: &View) -> bool {
        if layer == Layer::L4 && e.parts.contains(&ContinuousEffect::AddLinkedCreatureTypes) {
            return self.linked_types(e, before) != self.linked_types(e, after);
        }
        if layer == Layer::L7a && e.parts.contains(&ContinuousEffect::SetCraftPower) {
            return self.craft_power(e.source, before) != self.craft_power(e.source, after);
        }
        layer == Layer::L6
            && e.parts.iter().any(|p| {
                if let ContinuousEffect::GainCraftKeywords(listed) = p {
                    return self.craft_keywords(e.source, listed, before)
                        != self.craft_keywords(e.source, listed, after);
                }
                matches!(
                    p,
                    ContinuousEffect::GainActivated { .. }
                        | ContinuousEffect::GainCraftActivated
                        | ContinuousEffect::GainLinkedActivated(_)
                        | ContinuousEffect::GainTopActivated(_)
                ) && self.acquired(e, p, before) != self.acquired(e, p, after)
            })
    }

    /// CR 613.8a. Check existence, recipients and the abilities
    /// transferred. The layer audit checks the shortcuts here.
    fn depends(
        &self,
        (a, a_set): (&Eff<'_>, &[ObjectId]),
        (b, b_set): (&Eff<'_>, &[ObjectId]),
        layer: Layer,
        view: &View,
    ) -> bool {
        if a.key == b.key || !self.can_depend(a) || !Self::could_matter(a, b, layer) {
            return false;
        }
        // Applying `b` changes only the objects it applies to. Unless `a` counts permanents
        // ("as long as"), `b` counts something as it applies, or `b` changes who controls
        // something (`a`'s "you" and so its whole set), `a`'s existence and set can change
        // only through those objects: compare on a copy of them alone, not of the whole
        // view (D-091: the view may hold every card in every library).
        // An attachment can change whether its host qualifies even if the host
        // is neither source and isn't itself changed by b (CR 613.8a).
        let whole = Self::reads_other_objects(a, layer)
            || Self::reads_other_objects(b, layer)
            || a.cond.is_some()
            || matches!(a.affected, Aff::Dynamic(
                Affected::All(sel) | Affected::InZones { cards: sel, .. }
                | Affected::Qualified { filter: sel, .. }
            ) if sel.checks_attachments())
            || matches!(
                a.affected,
                Aff::Dynamic(Affected::Qualified {
                    attachment: Some(_),
                    ..
                })
            )
            || b.parts.iter().filter(|p| layer_of(p) == layer).any(|p| {
                matches!(
                    p,
                    ContinuousEffect::SetPTBy { .. }
                        | ContinuousEffect::SetLinkedBase
                        | ContinuousEffect::SetBaseEqual(_)
                        | ContinuousEffect::ModifyEach { .. }
                        | ContinuousEffect::ModifyPTBy { .. }
                        | ContinuousEffect::SetBasePT { .. }
                        | ContinuousEffect::GainControl
                        | ContinuousEffect::OwnerControl
                )
            });
        if whole {
            let before = (self.exists(a, view), a_set.to_vec());
            let mut after_view = view.clone();
            self.apply(b, layer, b_set, &mut after_view);
            let after = (self.exists(a, &after_view), self.affected(a, &after_view));
            return before != after || self.grant_changes(a, layer, view, &after_view);
        }
        let answer = self.depends_partly(a, a_set, b, b_set, layer, view);
        #[cfg(feature = "layer-audit")]
        {
            audit::PARTIAL.fetch_add(1, audit::ORDER);
            assert_eq!(
                answer,
                self.depends_whole(a, b, layer, view),
                "layer audit (a): the partial dependency check of {:?} on {:?} in {layer:?} \
                 differs from the whole-view one",
                a.key,
                b.key
            );
        }
        answer
    }

    /// [`Walk::depends`] on a copy of the objects `b` changes (and both sources) alone.
    fn depends_partly(
        &self,
        a: &Eff<'_>,
        a_set: &[ObjectId],
        b: &Eff<'_>,
        b_set: &[ObjectId],
        layer: Layer,
        view: &View,
    ) -> bool {
        let mut part: View = b_set
            .iter()
            .chain([&a.source, &b.source])
            .filter_map(|id| view.get(id).map(|c| (*id, c.clone())))
            .collect();
        self.apply(b, layer, b_set, &mut part);
        if self.exists(a, view) != self.exists(a, &part) {
            return true;
        }
        let mut before = a_set.to_vec();
        let mut after: Vec<ObjectId> = before
            .iter()
            .copied()
            .filter(|id| !part.contains_key(id))
            .chain(self.affected(a, &part))
            .collect();
        before.sort_unstable();
        before.dedup();
        after.sort_unstable();
        after.dedup();
        before != after
    }

    /// The slow way, as it was before any shortcut: apply `b` to a copy of the whole view
    /// and compare `a`'s existence and set (the layer audit's reference).
    #[cfg(feature = "layer-audit")]
    fn depends_whole(&self, a: &Eff<'_>, b: &Eff<'_>, layer: Layer, view: &View) -> bool {
        if a.key == b.key || !self.can_depend(a) {
            return false;
        }
        let before = (self.exists(a, view), self.affected(a, view));
        let mut after_view = view.clone();
        let b_set = self.affected(b, view);
        self.apply(b, layer, &b_set, &mut after_view);
        let after = (self.exists(a, &after_view), self.affected(a, &after_view));
        before != after || self.grant_changes(a, layer, view, &after_view)
    }
}

/// The layer audit (D-091; cargo feature `layer-audit`, off by default). The walk takes
/// three shortcuts, each checked against the slow way on every walk when the feature is on:
/// (a) a dependency check on a copy of only the objects the other effect changes
/// ([`Walk::depends`]) is compared with the whole-view check; (b) every pair
/// [`Walk::could_matter`] rules out is checked with the whole-view check, which must find
/// no dependency; (c) a walk that left objects of other zones out (the prefilter in
/// [`compute`]) is done again with all of them, and must give the same characteristics for
/// every object, and an object left out exactly its baseline (`object_base`).
/// A difference panics. Run: `cargo test --workspace --features engine-core/layer-audit`
/// (and the harness soaks with the same `--features`, which print [`audit_counts`]).
#[cfg(feature = "layer-audit")]
mod audit {
    use core::sync::atomic::{AtomicUsize, Ordering};
    pub(super) const ORDER: Ordering = Ordering::Relaxed;
    /// (a) partial dependency checks compared.
    pub(super) static PARTIAL: AtomicUsize = AtomicUsize::new(0);
    /// (b) pairs ruled out by `could_matter` checked.
    pub(super) static NARROWED: AtomicUsize = AtomicUsize::new(0);
    /// (c) walks that left objects out, done again in full.
    pub(super) static WALKS: AtomicUsize = AtomicUsize::new(0);
    /// (c) objects left out, compared with what is printed on them.
    pub(super) static LEFT_OUT: AtomicUsize = AtomicUsize::new(0);
}

/// How many comparisons the layer audit made in this process: (a) partial dependency
/// checks, (b) pairs ruled out by the narrowing, (c) walks redone in full and objects left
/// out of them. `None` without the `layer-audit` feature.
pub fn audit_counts() -> Option<[usize; 4]> {
    #[cfg(feature = "layer-audit")]
    {
        use audit::*;
        Some([
            PARTIAL.load(ORDER),
            NARROWED.load(ORDER),
            WALKS.load(ORDER),
            LEFT_OUT.load(ORDER),
        ])
    }
    #[cfg(not(feature = "layer-audit"))]
    None
}

/// CR 205.1a. Test each subtype against the *resulting* set of
/// card types, including a possible change from creature to kindred.
pub(crate) fn retain_correlated(c: &mut Characteristics) {
    c.subtypes
        .retain(|name| card_model::supports_subtype(&c.card_types, name));
    if !c.is(CardType::Land) {
        c.land_types.clear();
    }
    if !c.is(CardType::Creature) && !c.is(CardType::Kindred) {
        c.all_creature_types = false;
    }
}

fn apply_part(
    st: &GameState,
    c: &mut Characteristics,
    part: &ContinuousEffect,
    you: PlayerId,
    prohibited: &[Keyword],
    keep: &[ObjectId],
) {
    // CR 702.11e. A loss or prohibition of hexproof reaches every variant.
    let excludes = |ks: &[Keyword], kw: &Keyword| {
        ks.iter()
            .any(|&k| Keyword::present(core::slice::from_ref(kw), k))
    };
    fn add<T: PartialEq + Clone>(v: &mut Vec<T>, items: &[T]) {
        for i in items {
            if !v.contains(i) {
                v.push(i.clone());
            }
        }
    }
    match part {
        // Layer 2: "you control [it]".
        ContinuousEffect::GainControl => c.controller = you,
        // CR 612.8. Only the new name remains.
        ContinuousEffect::SetName(name) => c.name.clone_from(name),
        ContinuousEffect::AddTypes {
            card_types,
            subtypes,
            land_types,
        } => {
            add(&mut c.card_types, card_types);
            // CR 205.3d. A returning card may itself have entered
            // as a copy of something without that parent type.
            for t in subtypes {
                if card_model::supports_subtype(&c.card_types, t)
                    && !c
                        .subtypes
                        .iter()
                        .any(|s| s == t || (t == "Urza's" && s == "Urza’s"))
                {
                    c.subtypes.push(t.clone());
                }
            }
            if c.is(CardType::Land) {
                add(&mut c.land_types, land_types);
            }
        }
        // CR 205.3d, 205.3m (2026-11-06). This adds no keyword.
        ContinuousEffect::AddAllCreatureTypes => {
            if c.is(CardType::Creature) || c.is(CardType::Kindred) {
                c.all_creature_types = true;
            }
        }
        ContinuousEffect::AddColors(colors) => {
            add(&mut c.colors, colors);
            c.colors.sort();
        }
        ContinuousEffect::SetColors(colors) => {
            c.colors = colors.clone();
            c.colors.sort();
        }
        // D-1782. Layer 5 is complete. This grant is separate
        // for each current color of each affected permanent.
        ContinuousEffect::HexproofFromOwnColors => {
            for &color in &c.colors {
                let kw = Keyword::HexproofFrom(card_model::Quality::Color(color));
                if !excludes(prohibited, &kw) && !c.keywords.contains(&kw) {
                    c.keywords.push(kw);
                }
            }
        }
        ContinuousEffect::AddKeywords(k) => {
            for kw in k {
                if excludes(prohibited, kw) {
                    continue;
                }
                // CR 702.16m–p. A continuing attachment needs an
                // exception from each instance of this protection.
                if let Keyword::Protection(q) = kw {
                    if c.keywords.contains(kw) {
                        c.aura_exceptions
                            .retain(|(quality, source)| quality != q || keep.contains(source));
                    } else {
                        c.aura_exceptions.extend(keep.iter().map(|&id| (*q, id)));
                    }
                }
                // CR 702.164b: each instance of toxic counts (toxic 1 gained by a creature
                // with toxic 1 makes a total toxic value of 2). CR 702.147a: each
                // instance of decayed triggers separately on attacking.
                if matches!(
                    kw,
                    card_model::Keyword::Toxic(_) | card_model::Keyword::Decayed
                ) || !c.keywords.contains(kw)
                {
                    c.keywords.push(*kw);
                }
            }
        }
        ContinuousEffect::LoseLandwalk => c.keywords.retain(|kw| !kw.is_landwalk()),
        ContinuousEffect::LoseProtection => {
            c.keywords
                .retain(|kw| !matches!(kw, Keyword::Protection(_)));
            c.aura_exceptions.clear();
        }
        ContinuousEffect::LoseWard => c.abilities.retain(|&ability| {
            !matches!(
                st.catalog.ability(ability),
                card_model::AbilityDef::Triggered {
                    when: card_model::Trigger::Ward,
                    ..
                }
            )
        }),
        ContinuousEffect::LoseKeywords(k) | ContinuousEffect::CantHaveKeywords(k) => {
            c.keywords.retain(|kw| !excludes(k, kw));
            c.aura_exceptions
                .retain(|(q, _)| !excludes(k, &Keyword::Protection(*q)));
        }
        ContinuousEffect::LoseAllAbilities => {
            c.keywords.clear();
            c.aura_exceptions.clear();
            c.abilities.clear();
            c.land_abilities_lost = true;
        }
        ContinuousEffect::SetPT(p, t) => {
            c.power = Some(*p);
            c.toughness = Some(*t);
        }
        ContinuousEffect::SetBaseStat { stat, value } => match stat {
            card_model::CreatureStat::Power => c.power = Some(*value),
            card_model::CreatureStat::Toughness => c.toughness = Some(*value),
        },
        // D-119: one or both, with the amounts fixed (`Walk::apply` counts any other).
        ContinuousEffect::SetBasePT { power, toughness } => {
            for (half, set) in [(&mut c.power, power), (&mut c.toughness, toughness)] {
                if let Some(a) = set
                    && let Amount::Fixed(n) = **a
                {
                    *half = Some(n as i32);
                }
            }
        }
        ContinuousEffect::ModifyPT(p, t) => {
            if let (Some(pw), Some(tg)) = (c.power.as_mut(), c.toughness.as_mut()) {
                *pw = pw.saturating_add(*p);
                *tg = tg.saturating_add(*t);
            }
        }
        // Fixed into a `ModifyPT` when the effect began (frames::resolve); never stored.
        ContinuousEffect::ModifyPTBy { .. }
        | ContinuousEffect::ModifyByControllerCounters { .. }
        | ContinuousEffect::TriplePT { .. }
        | ContinuousEffect::DoublePT { .. } => {}
        // Counted by the walk (`Walk::apply`).
        ContinuousEffect::SetPTBy { .. }
        | ContinuousEffect::SetBaseEqual(_)
        | ContinuousEffect::ModifyEach { .. } => {}
        // Done by the walk, which knows the card the abilities are written on — and the
        // effect's source, whose choice it is.
        ContinuousEffect::GrantAbilities(_)
        | ContinuousEffect::FixedActivations(_)
        | ContinuousEffect::OwnerControl
        | ContinuousEffect::GainActivated { .. }
        | ContinuousEffect::GainCraftActivated
        | ContinuousEffect::GainCraftKeywords(_)
        | ContinuousEffect::SetCraftPower
        | ContinuousEffect::GainLinkedActivated(_)
        | ContinuousEffect::GainTopActivated(_)
        | ContinuousEffect::LoseGraveyardEnchant
        | ContinuousEffect::SetChosenLandType
        | ContinuousEffect::AddChosenType
        | ContinuousEffect::AddChosenColor
        | ContinuousEffect::SetChosenColor
        | ContinuousEffect::SetAttachedName
        | ContinuousEffect::SetAttachedCreatureType
        | ContinuousEffect::AddLinkedCreatureTypes
        | ContinuousEffect::SetLinkedBase
        | ContinuousEffect::ChosenKeywordPair(_)
        | ContinuousEffect::ProtectionKeepingAuras
        | ContinuousEffect::ProtectionFromControlledColors
        | ContinuousEffect::ProtectionKeepingAttachments
        | ContinuousEffect::AuraProtection(_)
        | ContinuousEffect::ProtectionOutsideIdentity => {}
        ContinuousEffect::SetTypes {
            card_types,
            subtypes,
        } => {
            c.card_types
                .retain(|t| matches!(t, CardType::Instant | CardType::Sorcery));
            add(&mut c.card_types, card_types);
            // CR 205.1a. Setting an artifact subtype replaces its
            // siblings even if the object was already an artifact.
            let artifact = |s: &str| card_model::supports_subtype(&[CardType::Artifact], s);
            if subtypes.iter().any(|s| artifact(s)) {
                c.subtypes.retain(|s| !artifact(s));
            }
            add(&mut c.subtypes, subtypes);
            retain_correlated(c);
        }
        ContinuousEffect::RemoveTypes(ts) => {
            c.card_types.retain(|t| !ts.contains(t));
            retain_correlated(c);
        }
        ContinuousEffect::RemoveSubtypes(ts) => c.subtypes.retain(|t| !ts.contains(t)),
        ContinuousEffect::SetLandTypes(land_types) => {
            if c.is(CardType::Land) {
                c.subtypes
                    .retain(|t| !card_model::supports_subtype(&[CardType::Land], t));
                c.land_types.clear();
                if !land_types.is_empty() {
                    // CR 305.7. In layer 4 only printed/copied abilities
                    // are present. External grants (including keyword
                    // counters) and explicit ability removal come in L6.
                    c.abilities.clear();
                    c.keywords.clear();
                    add(&mut c.land_types, land_types);
                }
            }
        }
        ContinuousEffect::MakeLegendary => add(&mut c.supertypes, &[Supertype::Legendary]),
        ContinuousEffect::LoseLegendary => c.supertypes.retain(|t| *t != Supertype::Legendary),
        ContinuousEffect::LoseSnow => c.supertypes.retain(|t| *t != card_model::Supertype::Snow),
        // CR 205.1a, 205.1b: the creature types (also "every creature type", CR 613.3: the
        // changeling CDA applied first) go; other subtypes stay.
        ContinuousEffect::LoseCreatureTypes => {
            c.subtypes.retain(|t| !card_model::is_creature_type(t));
            c.all_creature_types = false;
        }
        ContinuousEffect::SwitchPT => {
            if let (Some(p), Some(t)) = (c.power, c.toughness) {
                c.power = Some(t);
                c.toughness = Some(p);
            }
        }
    }
}

/// A kind of keyword counter on a permanent as a layer-6 effect (CR 613.1f): the
/// permanent, the kind, the counters' timestamp, the effect, the set it applies to.
type KeywordCounter = (
    ObjectId,
    CounterKind,
    Timestamp,
    [ContinuousEffect; 1],
    [ObjectId; 1],
);

fn compute(st: &GameState) -> View {
    let view = compute_walk(st, false, None);
    // Layer audit (c): the same walk with every object of the zones reached.
    #[cfg(feature = "layer-audit")]
    {
        let full = compute_walk(st, true, None);
        if full.len() != view.len() {
            audit::WALKS.fetch_add(1, audit::ORDER);
        }
        for (id, c) in &full {
            match view.get(id) {
                Some(v) => assert_eq!(
                    v, c,
                    "layer audit (c): {id:?} differs when every object is in the walk"
                ),
                None => {
                    audit::LEFT_OUT.fetch_add(1, audit::ORDER);
                    let o = st.object(*id);
                    assert_eq!(
                        &object_base(st, o, o.face),
                        c,
                        "layer audit (c): {id:?}, left out of the walk, is changed by it"
                    );
                }
            }
        }
        assert!(view.keys().all(|id| full.contains_key(id)));
    }
    view
}

/// CR 601.3e. Test the grants reaching a proposed face in the
/// current zone, using the same layers, conditions and dependencies
/// as the actual face. The hypothetical view never replaces the cache.
pub(crate) fn proposed_face(st: &GameState, id: ObjectId, face: u8) -> Option<Characteristics> {
    if st.layer_cache.1.get() {
        return None;
    }
    let zone = st.object(id).zone;
    // Avoid a fresh layer walk when there are no cross-zone grants.
    let reaches = |a: &AbilityDef| {
        matches!(a, AbilityDef::Static {
        affected: Affected::InZones { zones, .. }, ..
    } if zones.iter().any(|&z| in_affect_zone(z, zone)))
    };
    if !st.continuous.iter().any(|ci| {
        ci.affected.contains(&id)
            && ci
                .effects
                .iter()
                .any(|e| matches!(e, ContinuousEffect::GrantAbilities(_)))
    }) && !view(st).values().any(|c| {
        c.abilities
            .iter()
            .any(|&id| reaches(st.catalog.ability(id)))
    }) && !st.zones.command.iter().any(|&source| {
        // D-2129. Emblems contribute effects to the layer walk
        // without themselves appearing among the affected objects.
        let o = st.object(source);
        o.emblem.as_ref().is_some_and(|ids| {
            ids.iter().any(|&i| {
                reaches(
                    st.catalog
                        .ability(card_model::AbilityId::granted(o.card, i)),
                )
            })
        })
    }) {
        return None;
    }
    st.layer_cache.1.set(true);
    let mut preview = compute_walk(st, false, Some((id, face)));
    st.layer_cache.1.set(false);
    preview.remove(&id)
}

/// The layer walk. `all`: every object of a zone an effect reaches takes part, not only
/// those the prefilter lets in. The layer audit's reference also always
/// recalculates the next effect rather than sorting resolved effects ahead.
fn compute_walk(st: &GameState, all: bool, proposed: Option<(ObjectId, u8)>) -> View {
    // CR 613.1, 613.2a (layer 1a): every permanent starts from its copiable values — what
    // is printed on it, or what it copied (crate::copy).
    let mut view: View = st
        .zones
        .battlefield
        .iter()
        .map(|&id| {
            let o = st.object(id);
            let mut base = object_base(st, o, o.face);
            // CR 707.2: this object's own attachment, never the copied one's.
            base.attached_to = o.attached_to;
            base.attached_player = o.attached_player;
            // Its own "protection from the chosen color" is the color chosen for it as it
            // entered (CR 607.2d; D-108).
            if crate::chosen::keywords_refer_to_chosen(&base.keywords) {
                base.keywords = crate::chosen::bind_keywords(&base.keywords, &o.chosen);
            }
            (id, base)
        })
        .collect();

    // Every effect that could take part: statics of permanents (existence is checked per
    // layer against the view as computed so far) and resolved effects.
    // CR 122.1b, 613.1f: each kind of keyword counter on a permanent is a layer-6 effect
    // giving it that keyword, with the counters' timestamp (613.7c; one it entered with has
    // the permanent's, 613.7d).
    let keyword_counters: Vec<KeywordCounter> = st
        .zones
        .battlefield
        .iter()
        .flat_map(|&id| {
            let o = st.object(id);
            o.counters
                .iter()
                .filter(|(_, n)| **n > 0)
                .filter_map(move |(&kind, &count)| {
                    let k = kind.keyword()?;
                    let copies = if k == card_model::Keyword::Decayed {
                        count as usize
                    } else {
                        1
                    };
                    let t = o.counter_stamps.get(&kind).copied().unwrap_or(o.timestamp);
                    Some((
                        id,
                        kind,
                        t,
                        [ContinuousEffect::AddKeywords(alloc::vec![k;copies])],
                        [id],
                    ))
                })
        })
        .collect();
    // CR 612.2, 613.1c. Keep the edited selectors alive for this
    // layer walk. Re-evaluate the current copiable base each time.
    let mut edited = BTreeMap::new();
    if st.catalog.has_deferred_filters() {
        for &id in &st.zones.battlefield {
            if let Some(text) = &st.object(id).text_change {
                let ids = text.changed_abilities(&st.catalog, &view[&id].abilities);
                for (ability, definition) in text.edited_statics(&st.catalog, &ids) {
                    edited.insert((id, ability), definition);
                }
            }
        }
    }
    let mut effs: Vec<Eff<'_>> = Vec::new();
    for &id in &st.zones.battlefield {
        let o = st.object(id);
        // CR 613.1b–c. Before layer 3 an original control effect
        // can start applying. Afterwards test for the exchanged
        // abilities instead. Walk::exists checks the live text.
        let original = &view[&id].abilities;
        let wording = o
            .text_change
            .as_ref()
            .map(|text| text.changed_abilities(&st.catalog, original));
        let added = wording.iter().flatten().filter(|a| !original.contains(a));
        for &ability in original.iter().chain(added) {
            if let AbilityDef::Static {
                affected,
                effects,
                only_if,
            } = edited
                .get(&(id, ability))
                .unwrap_or_else(|| st.catalog.ability(ability))
            {
                effs.push(Eff {
                    cond: only_if.as_ref(),
                    key: Key::Static {
                        source: id,
                        ability,
                    },
                    // CR 613.7a: a static ability's effect has its object's timestamp.
                    timestamp: o.timestamp,
                    source: id,
                    controller: o.controller,
                    parts: effects,
                    affected: Aff::Dynamic(affected),
                    card: ability.card,
                    held: Some(ability),
                });
            }
        }
    }
    // CR 113.6b: static abilities of cards in graveyards that work from there ("as long as
    // this card is in your graveyard, …"). Off the battlefield a card has only the
    // abilities printed on it; "you" is its owner.
    for p in 0..st.num_players() {
        for &id in st.zones.list(Zone::Graveyard, PlayerId(p as u8)) {
            let o = st.object(id);
            for (i, a) in st.card_def(id).abilities.iter().enumerate() {
                if let AbilityDef::FromZone {
                    zone: card_model::ActivationZone::Graveyard,
                    ability,
                } = a
                    && let AbilityDef::Static {
                        affected,
                        effects,
                        only_if,
                    } = &**ability
                {
                    effs.push(Eff {
                        cond: only_if.as_ref(),
                        key: Key::FromZone {
                            source: id,
                            index: i as u16,
                        },
                        timestamp: o.timestamp,
                        source: id,
                        controller: o.owner,
                        parts: effects,
                        affected: Aff::Dynamic(affected),
                        card: o.card,
                        held: None,
                    });
                }
            }
        }
    }
    // CR 114.4: static abilities of emblems, which work from the command zone; "you" is the
    // emblem's owner and controller.
    for id in crate::effects::emblems(st) {
        let o = st.object(id);
        for ability in crate::copy::base(st, id, 0, o.owner).abilities {
            if let AbilityDef::Static {
                affected,
                effects,
                only_if,
            } = st.catalog.ability(ability)
            {
                effs.push(Eff {
                    cond: only_if.as_ref(),
                    key: Key::Emblem {
                        source: id,
                        ability,
                    },
                    timestamp: o.timestamp,
                    source: id,
                    controller: o.owner,
                    parts: effects,
                    affected: Aff::Dynamic(affected),
                    card: ability.card,
                    held: None,
                });
            }
        }
    }
    for ci in &st.continuous {
        // CR 702.62a, 601.2i, 613.1f. A spell can already
        // have granted haste on the stack. It is not copiable.
        // D-511. A payment keyword granted to the next
        // spell exists during payment on the stack only.
        let payment = matches!(ci.effects.as_slice(),[ContinuousEffect::AddKeywords(v)] if matches!(v.as_slice(),[Keyword::Improvise|Keyword::Convoke]));
        if (payment || ci.expiry.is_some_and(crate::effects::Expiry::follows_spell))
            && let Some(o) = ci.affected.first().and_then(|id| st.objects.get(id))
            && o.zone == Zone::Stack
        {
            view.entry(o.id)
                .or_insert_with(|| object_base(st, o, o.face));
        }
        // CR 611.2c, 613.1f. Locked grants reach only their original
        // objects, including a spell given a triggered ability (D-1843).
        if ci
            .effects
            .iter()
            .any(|e| matches!(e, ContinuousEffect::GrantAbilities(_)))
        {
            for &id in &ci.affected {
                if let Some(o) = st
                    .objects
                    .get(&id)
                    .filter(|o| matches!(o.zone, Zone::Graveyard | Zone::Exile | Zone::Stack))
                {
                    let face = proposed
                        .filter(|&(card, _)| card == id)
                        .map_or(o.face, |(_, face)| face);
                    view.entry(id).or_insert_with(|| object_base(st, o, face));
                }
            }
        }
        effs.push(resolved(ci));
    }
    // CR 612.9, 123.6. A sticker is a text effect, independent of the
    // object's abilities. It participates in timestamp order with name
    // changes from Auras and Equipment, including on a copied permanent.
    if !st.config.name_sticker_sheets.is_empty() {
        for o in st
            .objects
            .values()
            .filter(|o| !o.name_stickers.is_empty() && o.zone != Zone::PhasedOut)
        {
            let face = proposed
                .filter(|&(id, _)| id == o.id)
                .map_or(o.face, |(_, f)| f);
            view.entry(o.id).or_insert_with(|| object_base(st, o, face));
            for (index, sticker) in o.name_stickers.iter().enumerate() {
                effs.push(Eff {
                    key: Key::NameSticker {
                        source: o.id,
                        index,
                    },
                    timestamp: sticker.timestamp,
                    source: o.id,
                    controller: o.controller,
                    parts: &[],
                    affected: Aff::Locked(core::slice::from_ref(&o.id)),
                    cond: None,
                    card: o.card,
                    held: None,
                });
            }
        }
    }
    for (object, kind, timestamp, parts, set) in &keyword_counters {
        let o = st.object(*object);
        effs.push(Eff {
            key: Key::Counter {
                object: *object,
                kind: *kind,
            },
            timestamp: *timestamp,
            source: *object,
            controller: o.controller,
            parts,
            affected: Aff::Locked(set),
            cond: None,
            card: o.card,
            held: None,
        });
    }
    // D-091: the objects in other zones an effect reaches take part too, starting from what
    // is printed on the face they have there (CR 712.8a) — only those zones, and only when
    // such an effect exists: otherwise the walk is the battlefield's alone.
    let mut reach: Vec<card_model::AffectZone> = Vec::new();
    for e in &effs {
        if let Aff::Dynamic(Affected::InZones { zones, .. }) = e.affected {
            for z in zones {
                if *z != card_model::AffectZone::Battlefield && !reach.contains(z) {
                    reach.push(*z);
                }
            }
        }
    }
    if !reach.is_empty() {
        // Only the objects one of these effects could ever apply to: judged on what is
        // printed, leaving out what such an effect can change there (types, colors,
        // keywords) and, if control can change, whose the effect is. Off the battlefield
        // nothing else changes. A count in a later layer reads anything left out
        // as printed, which is what the walk would have found too.
        let in_zones: Vec<(&Eff<'_>, &Selector, &[card_model::AffectZone])> = effs
            .iter()
            .filter_map(|e| match e.affected {
                Aff::Dynamic(Affected::InZones { cards, zones }) => Some((e, cards, &zones[..])),
                _ => None,
            })
            .collect();
        let changes = |f: &dyn Fn(&ContinuousEffect) -> bool| {
            in_zones.iter().any(|(e, _, _)| e.parts.iter().any(f))
        };
        // Card types such an effect adds: "creature cards" can't come to match by
        // becoming artifacts. Taking types away ("noncreature") or changing subtypes,
        // colors or keywords, any.
        let mut added: Vec<CardType> = Vec::new();
        for (e, _, _) in &in_zones {
            for p in e.parts.iter() {
                if let ContinuousEffect::AddTypes { card_types, .. }
                | ContinuousEffect::SetTypes { card_types, .. } = p
                {
                    added.extend(card_types.iter().copied());
                }
            }
        }
        let removes = changes(&|p| {
            matches!(
                p,
                ContinuousEffect::RemoveTypes(_) | ContinuousEffect::SetTypes { .. }
            )
        });
        let subtypes = !added.is_empty()
            || removes
            || changes(&|p| {
                matches!(p, ContinuousEffect::AddTypes { subtypes, land_types, .. }
                    if !subtypes.is_empty() || !land_types.is_empty())
                    || matches!(
                        p,
                        ContinuousEffect::AddChosenType
                            | ContinuousEffect::AddAllCreatureTypes
                            | ContinuousEffect::LoseCreatureTypes
                            | ContinuousEffect::RemoveSubtypes(_)
                            | ContinuousEffect::SetChosenLandType
                            | ContinuousEffect::SetLandTypes(_)
                    )
            });
        let lose_snow = changes(&|p| matches!(p, ContinuousEffect::LoseSnow));
        let colors = changes(&|p| {
            matches!(
                p,
                ContinuousEffect::SetColors(_)
                    | ContinuousEffect::AddColors(_)
                    | ContinuousEffect::AddChosenColor
                    | ContinuousEffect::SetChosenColor
            )
        });
        let keywords = changes(&|p| {
            matches!(
                p,
                ContinuousEffect::AddKeywords(_)
                    | ContinuousEffect::ChosenKeywordPair(_)
                    | ContinuousEffect::ProtectionKeepingAuras
                    | ContinuousEffect::ProtectionFromControlledColors
                    | ContinuousEffect::ProtectionKeepingAttachments
                    | ContinuousEffect::AuraProtection(_)
                    | ContinuousEffect::HexproofFromOwnColors
                    | ContinuousEffect::ProtectionOutsideIdentity
                    | ContinuousEffect::LoseKeywords(_)
                    | ContinuousEffect::LoseLandwalk
                    | ContinuousEffect::LoseProtection
                    | ContinuousEffect::LoseWard
                    | ContinuousEffect::CantHaveKeywords(_)
                    | ContinuousEffect::LoseAllAbilities
            )
        });
        let control = effs.iter().any(|e| {
            e.parts.iter().any(|p| {
                matches!(
                    p,
                    ContinuousEffect::GainControl | ContinuousEffect::OwnerControl
                )
            })
        });
        let relaxed: Vec<(PlayerId, &Eff<'_>, Selector, &[card_model::AffectZone])> = in_zones
            .iter()
            .map(|(e, sel, zones)| {
                let mut s = crate::chosen::bind_for(st, sel, e.source).into_owned();
                // D-1884. Granting or removing abilities or changing a
                // basic land type can change this test in the full pass.
                s.with_abilities = None;
                // Only the full matches_in pass has the caster's
                // history and the spell's payment.
                if let Some(cast) = &mut s.cast {
                    cast.first_spell = false;
                    cast.first_from = None;
                    cast.artifact_mana = false;
                }
                // D-1599. A layer 4 or 5 change can make a card
                // eligible for an alternative in a layer 6 grant.
                if colors || !added.is_empty() {
                    s.one_of.clear();
                }
                if s.types.iter().any(|t| added.contains(t)) {
                    s.types.clear();
                }
                s.all_types.retain(|t| !added.contains(t));
                if removes {
                    s.not_types.clear();
                }
                if lose_snow {
                    s.not_supertypes
                        .retain(|t| *t != card_model::Supertype::Snow);
                }
                if subtypes {
                    // D-282. A type change (also included in subtypes)
                    // can turn an otherwise excluded card into a match.
                    s.historic = None;
                    s.subtypes.clear();
                    s.not_subtypes.clear();
                }
                if colors {
                    s.colors.clear();
                    s.not_colors.clear();
                    s.color_count = None;
                }
                if keywords {
                    s.keywords.clear();
                    s.not_keywords.clear();
                    s.with_toxic = None;
                    s.with_protection = None;
                }
                if control {
                    s.controller = Who::Any;
                }
                let you = view.get(&e.source).map_or(e.controller, |c| c.controller);
                (you, *e, s, *zones)
            })
            .collect();
        // D-1765. Do not discard a spell solely because its controller
        // differs from its owner. The full pass above checks both.
        let owned_spells = in_zones
            .iter()
            .any(|(_, cards, zones)| cards.includes_owned_spells(zones));
        for z in reach {
            let all = all || (z == card_model::AffectZone::Stack && owned_spells);
            for id in objects_in(st, z) {
                if view.contains_key(&id) {
                    continue;
                }
                let o = st.object(id);
                // Cheap tests first: the zone and whose it is; what is printed only then.
                let near: Vec<_> = relaxed
                    .iter()
                    .filter(|(you, _, s, zones)| {
                        zones.iter().any(|z| in_affect_zone(*z, o.zone))
                            && match s.controller {
                                Who::Any => true,
                                Who::You => o.controller == *you,
                                Who::Opponent => o.controller != *you,
                            }
                    })
                    .collect();
                if near.is_empty() && !all {
                    continue;
                }
                let face = proposed
                    .filter(|&(card, _)| card == id)
                    .map_or(o.face, |(_, face)| face);
                let base = object_base(st, o, face);
                let reached = near.iter().any(|(you, e, s, _)| {
                    matches_parts(
                        s,
                        &base,
                        Facts {
                            id,
                            controller: base.controller,
                            owner: o.owner,
                            is_token: o.is_token,
                            tapped: o.tapped,
                            attacking: false,
                            blocking: false,
                            arrival: Arrival::of(st, o.arrived),
                        },
                        e.source,
                        *you,
                    )
                });
                if reached || all {
                    view.insert(id, base);
                }
            }
        }
    }

    let mut walk = Walk {
        st,
        started: BTreeMap::new(),
        lost: Vec::new(),
        prohibited: BTreeMap::new(),
    };
    let mut granted = 0;
    for layer in LAYERS {
        if layer == Layer::L3 {
            for (&id, c) in &mut view {
                let o = st.object(id);
                if let Some(text) = &o.text_change {
                    replace_text(st, o, c, text);
                }
            }
        }
        let mut pending: Vec<usize> = (0..effs.len())
            .filter(|&i| {
                (layer == Layer::L3 && matches!(effs[i].key, Key::NameSticker { .. }))
                    || effs[i].parts.iter().any(|p| layer_of(p) == layer)
            })
            .collect();
        // CR 611.2c, 613.7–8. When every effect in this layer has
        // resolved, their sets and timestamps are fixed and none can
        // depend on another. Apply in the same order without repeatedly
        // searching the remaining list. Layer 6 can add new abilities.
        if !all
            && layer != Layer::L6
            && pending.len() > 1
            && pending
                .iter()
                .all(|&i| matches!(effs[i].key, Key::Resolved(_)))
        {
            pending.sort_unstable_by_key(|&i| (effs[i].timestamp, effs[i].key));
            for i in pending.drain(..) {
                let e = &effs[i];
                let set = walk.affected(e, &view);
                walk.apply(e, layer, &set, &mut view);
            }
        }
        while !pending.is_empty() {
            let live: Vec<usize> = pending
                .iter()
                .copied()
                .filter(|&i| walk.exists(&effs[i], &view))
                .collect();
            if live.is_empty() {
                break;
            }
            // What each live effect applies to now, worked out once for this round.
            let mut sets: BTreeMap<usize, Vec<ObjectId>> = BTreeMap::new();
            let free: Vec<usize> = if layer == Layer::L7c {
                // Additions commute: dependency can't change the result (see module docs).
                live.clone()
            } else {
                let mut free = Vec::new();
                for &a in &live {
                    // Most effects can't depend on anything (see `can_depend`): only the
                    // others are compared with every live effect.
                    let mut depends = false;
                    if walk.can_depend(&effs[a]) {
                        for &b in &live {
                            if b == a {
                                continue;
                            }
                            if !Walk::could_matter(&effs[a], &effs[b], layer) {
                                #[cfg(feature = "layer-audit")]
                                {
                                    audit::NARROWED.fetch_add(1, audit::ORDER);
                                    assert!(
                                        !walk.depends_whole(&effs[a], &effs[b], layer, &view),
                                        "layer audit (b): {:?} depends on {:?} in {layer:?}, \
                                         which `could_matter` ruled out",
                                        effs[a].key,
                                        effs[b].key
                                    );
                                }
                                continue;
                            }
                            for i in [a, b] {
                                sets.entry(i)
                                    .or_insert_with(|| walk.affected(&effs[i], &view));
                            }
                            if walk.depends(
                                (&effs[a], &sets[&a]),
                                (&effs[b], &sets[&b]),
                                layer,
                                &view,
                            ) {
                                depends = true;
                                break;
                            }
                        }
                    }
                    if !depends {
                        free.push(a);
                    }
                }
                free
            };
            // CR 613.8b: a dependency loop falls back to timestamp order.
            let candidates = if free.is_empty() { &live } else { &free };
            let pick = *candidates
                .iter()
                .min_by_key(|&&i| (effs[i].timestamp, effs[i].key))
                .expect("non-empty");
            let set = sets
                .remove(&pick)
                .unwrap_or_else(|| walk.affected(&effs[pick], &view));
            walk.apply(&effs[pick], layer, &set, &mut view);
            pending.retain(|&i| i != pick);
            if layer == Layer::L6 {
                // Commit prohibitions here, outside the speculative
                // applications used to determine dependency order.
                for part in effs[pick].parts {
                    if let ContinuousEffect::CantHaveKeywords(ks) = part {
                        for &id in &set {
                            walk.prohibited.entry(id).or_default().extend(ks);
                        }
                    }
                }
                let here = |p: &&ContinuousEffect| layer_of(p) == layer;
                // Abilities that were given and are lost before they applied.
                if effs[pick]
                    .parts
                    .iter()
                    .filter(here)
                    .any(|p| matches!(p, ContinuousEffect::LoseAllAbilities))
                {
                    for e in &effs {
                        if matches!(e.key, Key::Granted(_))
                            && set.contains(&e.source)
                            && !walk.started.contains_key(&e.key)
                            && !walk.lost.contains(&e.key)
                        {
                            walk.lost.push(e.key);
                        }
                    }
                }
                // A static ability that was just given starts to work (CR 113.2c). Its
                // parts in earlier layers never apply: the walk is past them.
                let given: Vec<AbilityId> = effs[pick]
                    .parts
                    .iter()
                    .filter(here)
                    .filter_map(|p| match p {
                        ContinuousEffect::GrantAbilities(indices) => Some(indices),
                        _ => None,
                    })
                    .flatten()
                    .map(|&index| AbilityId::granted(effs[pick].card, index))
                    .collect();
                for &ability in &given {
                    let AbilityDef::Static {
                        affected,
                        effects,
                        only_if,
                    } = st.catalog.ability(ability)
                    else {
                        continue;
                    };
                    // (A static ability given to a card elsewhere doesn't work from there.)
                    for &source in set
                        .iter()
                        .filter(|o| view.contains_key(o) && on_battlefield(st, **o))
                    {
                        let o = st.object(source);
                        effs.push(Eff {
                            key: Key::Granted(granted),
                            // CR 613.7a: the later of its object's timestamp and that of
                            // the effect that gave the ability.
                            timestamp: o.timestamp.max(effs[pick].timestamp),
                            source,
                            controller: o.controller,
                            parts: effects,
                            affected: Aff::Dynamic(affected),
                            cond: only_if.as_ref(),
                            card: ability.card,
                            held: Some(ability),
                        });
                        granted += 1;
                        if effects.iter().any(|p| layer_of(p) == layer) {
                            pending.push(effs.len() - 1);
                        }
                    }
                }
            }
            if effs[pick].held.is_some() || matches!(effs[pick].key, Key::FromZone { .. }) {
                walk.started.entry(effs[pick].key).or_insert(set);
            }
        }
        if layer == Layer::L7b {
            // CR 208.4b (2026-11-06). Include characteristic-defining
            // and setting effects, before additions, counters and switches.
            for c in view.values_mut() {
                // CR 208.5. Becoming a creature without printed power or
                // toughness still supplies a base for layer 7c bonuses.
                if c.is(CardType::Creature) {
                    c.power.get_or_insert(0);
                    c.toughness.get_or_insert(0);
                }
                c.different_base_power = c.is(CardType::Creature).then_some(c.power.unwrap_or(0));
                c.different_base_toughness =
                    c.is(CardType::Creature).then_some(c.toughness.unwrap_or(0));
            }
        }
        if layer == Layer::L7c {
            // CR 613.4c / 122.1a. Other zones apply these in cdas.
            for (id, c) in view.iter_mut() {
                let object = st.object(*id);
                if object.zone == Zone::Battlefield {
                    apply_stat_counters(c, object);
                }
            }
        }
    }
    // CR 208.3: "A noncreature permanent has no power or toughness, even if it's a card
    // with a power and toughness printed on it" (a God that isn't a creature).
    let mut attached = Vec::new();
    for (id, c) in view.iter_mut() {
        c.attachments = Attachments::default();
        c.controller_has_story = st.player(c.controller).enduring_story && on_battlefield(st, *id);
        if let Some(host) = c.attached_to {
            attached.push((
                host,
                c.has_subtype("Aura"),
                c.has_subtype("Equipment"),
                c.controller,
            ));
        }
        if !c.is(CardType::Creature) && on_battlefield(st, *id) {
            c.power = None;
            c.toughness = None;
        }
        if c.power == c.different_base_power {
            c.different_base_power = None;
        }
        if c.toughness == c.different_base_toughness {
            c.different_base_toughness = None;
        }
        c.counters = st
            .object(*id)
            .counters
            .iter()
            .map(|(k, n)| (*k, *n))
            .collect();
    }
    // CR 608.2h: record the final counts only after type changes.
    for (host, aura, equipment, controller) in attached {
        if let Some(c) = view.get_mut(&host) {
            c.attachments
                .include(aura, equipment, c.controller == controller);
        }
    }
    view
}

// CR 612.3–5. Preserve the type line. Recompute the type CDAs
// normally folded into printed values before other type effects.
fn replace_text(
    st: &GameState,
    o: &GameObject,
    c: &mut Characteristics,
    text: &crate::effects::RulesText,
) {
    if text.live {
        for &word in &text.words {
            word.change_subtypes(&mut c.subtypes);
            word.change_keywords(&mut c.keywords);
            for ability in &mut c.abilities {
                st.catalog.change_type_word(ability, word);
            }
        }
        return;
    }
    let card = st.catalog.get(crate::copy::of_object(&st.catalog, o).card);
    for &a in &c.abilities {
        match st.catalog.ability(a) {
            AbilityDef::AdditionalCreatureTypes(types) => c.subtypes.retain(|t| {
                card.creature_types.contains(t) || !types.iter().any(|k| k.name() == t)
            }),
            AbilityDef::AllNonbasicLandTypes => c.subtypes.retain(|t| {
                card.creature_types.contains(t) || !card_model::LAND_TYPES.contains(&t.as_str())
            }),
            _ => {}
        }
    }
    for &word in &text.words {
        word.change_subtypes(&mut c.subtypes);
    }
    c.keywords.clone_from(&text.keywords);
    if crate::chosen::keywords_refer_to_chosen(&c.keywords) {
        c.keywords = crate::chosen::bind_keywords(&c.keywords, &o.chosen);
    }
    c.all_creature_types = c.has(Keyword::Changeling);
    c.abilities.clone_from(&text.abilities);
    for &a in &c.abilities {
        match st.catalog.ability(a) {
            AbilityDef::AdditionalCreatureTypes(types) => {
                for t in types {
                    if !c.subtypes.iter().any(|s| s == t.name()) {
                        c.subtypes.push(t.name().into());
                    }
                }
            }
            AbilityDef::AllNonbasicLandTypes => {
                for t in card_model::LAND_TYPES {
                    if BasicLandType::named(t).is_none()
                        && !c
                            .subtypes
                            .iter()
                            .any(|s| s == t || (t == "Urza's" && s == "Urza’s"))
                    {
                        c.subtypes.push(t.into());
                    }
                }
            }
            _ => {}
        }
    }
}

/// Does the selector ask about card types ("creature", "noncreature", "permanent")?
fn asks_card_types(s: &Selector) -> bool {
    s.historic.is_some()
        || s.min_card_types.is_some()
        || !s.types.is_empty()
        || !s.all_types.is_empty()
        || !s.not_types.is_empty()
}

/// Does the selector ask about subtypes ("Elf", "non-Dragon", "of the chosen type")?
fn asks_subtypes(s: &Selector) -> bool {
    s.historic.is_some()
        || !s.subtypes.is_empty()
        || !s.not_subtypes.is_empty()
        || s.chosen.is_some()
}

fn on_battlefield(st: &GameState, id: ObjectId) -> bool {
    st.object(id).zone == Zone::Battlefield
}

/// The objects in zone `z` (not the battlefield) a static ability can reach: spells on the
/// stack, cards in hands, graveyards, libraries and exile, and objects in the command zone
/// that have characteristics (not emblems, CR 114.3).
fn objects_in(st: &GameState, z: card_model::AffectZone) -> Vec<ObjectId> {
    use card_model::AffectZone as Z;
    let per_player = |zone: Zone| -> Vec<ObjectId> {
        (0..st.num_players())
            .flat_map(|p| st.zones.list(zone, PlayerId(p as u8)).iter().copied())
            .collect()
    };
    match z {
        Z::Battlefield => Vec::new(),
        Z::Stack => st
            .stack
            .iter()
            .filter(|s| s.kind == crate::stack::StackKind::Spell)
            .map(|s| s.id)
            .collect(),
        Z::Hand => per_player(Zone::Hand),
        Z::Graveyard => per_player(Zone::Graveyard),
        Z::Library => per_player(Zone::Library),
        Z::Exile => st.zones.exile.clone(),
        Z::Command => st
            .zones
            .command
            .iter()
            .copied()
            .filter(|id| st.object(*id).emblem.is_none())
            .collect(),
    }
}

/// Is an object in `zone` in the zone `z` names?
pub(crate) fn in_affect_zone(z: card_model::AffectZone, zone: Zone) -> bool {
    use card_model::AffectZone as Z;
    matches!(
        (z, zone),
        (Z::Battlefield, Zone::Battlefield)
            | (Z::Stack, Zone::Stack)
            | (Z::Hand, Zone::Hand)
            | (Z::Graveyard, Zone::Graveyard)
            | (Z::Library, Zone::Library)
            | (Z::Exile, Zone::Exile)
            | (Z::Command, Zone::Command)
    )
}

fn resolved(ci: &ContinuousInstance) -> Eff<'_> {
    Eff {
        key: Key::Resolved(ci.id),
        timestamp: ci.timestamp,
        source: ci.source,
        controller: ci.controller,
        parts: &ci.effects,
        affected: Aff::Locked(&ci.affected),
        cond: None,
        card: ci.card,
        held: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CR 205.3i: basic land types are subtypes, so a selector for "Mountains" matches a
    /// land with the type Mountain (and a creature type is still found the usual way).
    #[test]
    fn selectors_treat_basic_land_types_as_subtypes() {
        let you = PlayerId(0);
        let land = Characteristics::printed(
            CardDefId(0),
            &CardDef {
                name: "Test Peak".into(),
                card_types: alloc::vec![CardType::Land],
                land_types: alloc::vec![BasicLandType::Mountain, BasicLandType::Forest],
                ..CardDef::default()
            },
            you,
        );
        assert!(land.has_subtype("Mountain") && land.has_subtype("Forest"));
        assert!(!land.has_subtype("Island") && !land.has_subtype("Elf"));
        let facts = Facts {
            id: ObjectId(1),
            controller: you,
            owner: you,
            is_token: false,
            tapped: false,
            attacking: false,
            blocking: false,
            arrival: Arrival::default(),
        };
        let mountains = Selector {
            subtypes: alloc::vec!["Mountain".into()],
            controller: card_model::Who::You,
            ..Selector::default()
        };
        assert!(matches_parts(&mountains, &land, facts, ObjectId(9), you));
        let non_mountain = Selector {
            not_subtypes: alloc::vec!["Mountain".into()],
            ..Selector::default()
        };
        assert!(!matches_parts(
            &non_mountain,
            &land,
            facts,
            ObjectId(9),
            you
        ));
        let elf = Characteristics::printed(
            CardDefId(1),
            &CardDef {
                name: "Test Elf".into(),
                card_types: alloc::vec![CardType::Creature],
                creature_types: alloc::vec!["Elf".into()],
                ..CardDef::default()
            },
            you,
        );
        assert!(elf.has_subtype("Elf") && !elf.has_subtype("Mountain"));
        assert!(!matches_parts(&mountains, &elf, facts, ObjectId(9), you));
    }
}
