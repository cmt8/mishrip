//! Game objects (CR 109) and their per-object mutable status.

use crate::ids::{CardInstanceId, ObjectId, PlayerId, Timestamp};
use crate::zones::Zone;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use card_model::{CardDefId, Chosen, CounterKind};
use serde::{Deserialize, Serialize};

/// CR 120.3–4. Damage marks can be absent after damage happened.
/// Only a permanent involved in a damage event needs this record.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct DamageHistory {
    pub ever_dealt: bool,
    pub dealt_this_turn: bool,
    pub received_this_turn: bool,
    pub players_this_turn: Vec<PlayerId>,
    /// D-768. Combat damage only. A subset of players_this_turn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub combat_players_this_turn: Vec<PlayerId>,
    /// CR 120.4. Sample each distinct dealer at the hit. A later
    /// change of type or control must not affect a death trigger.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub dealers_this_turn: BTreeSet<DamageDealer>,
    /// D-1865. All actual damage, even if it left no marks.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub amount_received_this_turn: u32,
    /// CR 120.4. For each player, the damage from all sources that
    /// player controlled when they dealt it, including spells.
    #[serde(default)]
    pub by_controller: BTreeMap<PlayerId, u32>,
}

crate::hash::serialize_with_extensions!(DamageHistory {
    fields: [
        ever_dealt, dealt_this_turn, received_this_turn, players_this_turn,
        combat_players_this_turn => !combat_players_this_turn.is_empty(),
        dealers_this_turn => !dealers_this_turn.is_empty(),
        amount_received_this_turn => *amount_received_this_turn != 0,
    ],
    added: [by_controller => !by_controller.is_empty()],
});

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DamageDealer {
    /// Only a public battlefield identity may match "this permanent".
    pub permanent: Option<ObjectId>,
    pub controller: PlayerId,
    pub all_types: bool,
    pub kinds: BTreeSet<card_model::CreatureType>,
}
/// An exile status. A spending permission can follow this
/// spell to the stack for payment of its casting cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpecialExile {
    /// CR 610.3b. Independent of the source of the exiling ability.
    UntilOpponentMonarch { controller: PlayerId },
    /// CR 702.170d. The owner may cast this card for free on a later turn.
    Plotted { turn: u32 },
    /// CR 702.143a,e. This exiled card was foretold on this turn.
    Foretold { turn: u32 },
    /// CR 607.2a, 607.3. Only this source object and the same
    /// printed pair of abilities can refer to this exile.
    Linked {
        source: ObjectId,
        ability: card_model::AbilityId,
    },
    /// D-481. Ordinary play from exile. Retained only on the resulting
    /// spell for cost payment, never through another move.
    SearchGrant { player: PlayerId },
    /// CR 701.65a. Only the owner may use this payment route.
    Airbent,
    /// CR 601.2a, 609.4b. Retained on the stack only for
    /// payment of the spell that just left exile.
    CastAnyColor { player: PlayerId },
    /// D-873. May look at and play this face-down card from exile.
    PrivatePlay {
        player: PlayerId,
        #[serde(default)]
        permission: card_model::ExilePlay,
    },
    /// CR 702.143e. Public status and order, not the printing.
    ForetoldForLess { turn: u32 },
    /// D-1535. Only colorless mana can substitute for a color.
    CastColorlessAsColor { player: PlayerId },
}

impl SpecialExile {
    pub fn foretold(self) -> bool {
        matches!(self, Self::Foretold { .. } | Self::ForetoldForLess { .. })
    }
}

/// CR 607.2d, 607.5. A public choice made for the linked
/// abilities of one permanent, independent of control changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedChoice {
    pub ability: card_model::AbilityId,
    pub value: LinkedValue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinkedValue {
    Permanent(ObjectId),
    Opponent(PlayerId),
    /// CR 702.167c. The material is a particular exile object.
    CraftMaterial(ObjectId),
    /// CR 607.2d. Any player, including the permanent's controller.
    Player(PlayerId),
    /// CR 607.2d. Two independent choices, one attachment event.
    EquipmentIdentity {
        name: Option<card_model::CardDefId>,
        kind: card_model::CreatureType,
    },
    /// CR 607.2e. The latest signed total noted for this pair.
    LifeTotal(i32),
}

impl LinkedChoice {
    pub fn matches(self, ability: card_model::AbilityId, value: LinkedValue) -> bool {
        self.ability.card == ability.card
            && self.ability.gained_from == ability.gained_from
            && !self.ability.granted
            && !ability.granted
            && self.value == value
    }
}

/// CR 713.6. The other physical card of a single permanent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeldPart {
    pub former: ObjectId,
    pub instance: CardInstanceId,
    pub card: CardDefId,
}

/// CR 731.2. A lower component. The permanent itself holds the
/// topmost component and all components have the same owner.
/// A component is never a separate battlefield object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergedPart {
    pub instance: CardInstanceId,
    pub card: CardDefId,
    pub face: u8,
    pub is_token: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_down: Option<card_model::FaceDown>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meld: Option<MeldPart>,
}

impl MergedPart {
    /// The physical top component before a new one is put above it.
    pub fn of(o: &GameObject) -> Self {
        Self {
            instance: o.card_instance,
            card: o.card,
            face: o.face,
            is_token: o.is_token || o.spell_copy,
            face_down: o.face_down,
            meld: o.meld,
        }
    }

    pub fn visible_card(&self) -> CardDefId {
        self.face_down.map_or(self.card, card_model::FaceDown::card)
    }
}

/// A game object. Printed data lives in the catalog (`card`); characteristics are NEVER
/// stored here — always query `layers::chars` (CLAUDE.md invariant 3).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct GameObject {
    pub id: ObjectId,
    pub card_instance: CardInstanceId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meld: Option<MeldPart>,
    /// CR 731.2. Additional components in physical order, top to bottom.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merged: Vec<MergedPart>,
    /// CR 613.2a, 607.2c. History of copy effects that overlap
    /// merges or carry links. This history is not itself copiable.
    #[serde(
        default,
        rename = "merge_copy",
        skip_serializing_if = "Option::is_none"
    )]
    pub copy_history: Option<alloc::boxed::Box<crate::copy::CopyHistory>>,
    pub card: CardDefId,
    pub owner: PlayerId,
    /// Meaningful only on the battlefield and stack (CR 108.4); equals owner elsewhere.
    pub controller: PlayerId,
    pub zone: Zone,
    pub timestamp: Timestamp,
    pub tapped: bool,
    /// D-1473. Includes taps before a change of type or controller.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub tapped_this_turn: bool,
    /// D-1773. Controllers of spells and abilities that targeted this permanent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targeted_by_this_turn: Vec<PlayerId>,
    pub damage_marked: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage_history: Option<alloc::boxed::Box<crate::objects::DamageHistory>>,
    /// CR 302.6 (2026-11-06): true until its controller's next turn begins.
    pub summoning_sick: bool,
    /// CR 122: counters on this object.
    #[serde(with = "crate::counter_map")]
    pub counters: BTreeMap<CounterKind, u32>,
    /// A designation of this permanent, independent of its types
    /// and copiable values. Absent means level one (CR 717.2b, d).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_level: Option<u8>,
    /// CR 709.5c. A permanent can keep these designations while it changes shape.
    #[serde(default, skip_serializing_if = "crate::rooms::Doors::locked")]
    pub doors: crate::rooms::Doors,
    /// CR 720.3b. A permanent stays solved until it leaves the battlefield.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub solved: bool,
    /// CR 701.60b. The designation remains during ability loss.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub suspected: bool,
    /// CR 701.37. The designation and the original number,
    /// independent of how many counters were actually placed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monstrosity: Option<u32>,
    /// CR 702.171b. A designation that expires at cleanup.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub saddled: bool,
    /// CR 702.171c. Each permanent this creature saddled this turn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mounts_saddled: Vec<ObjectId>,
    /// CR 702.122b. The Vehicles this permanent crewed this turn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vehicles_crewed: Vec<ObjectId>,
    /// CR 609.4. The next adapt ignores +1/+1 counters this turn.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub next_adapt: bool,
    /// CR 111: a token (not a card). Its `card` is a token definition in the catalog.
    pub is_token: bool,
    /// CR 704.5h: dealt damage by a source with deathtouch since SBAs were last checked.
    pub deathtouch_damage: bool,
    /// CR 303.4: the object this Aura is attached to.
    pub attached_to: Option<ObjectId>,
    /// CR 303.4b. A player host is distinct from a permanent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attached_player: Option<PlayerId>,
    /// CR 610.3: this card is in exile until this source leaves the battlefield.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exiled_until: Option<ObjectId>,
    /// The layered controller last seen by the engine; a change marks the permanent
    /// summoning sick (CR 302.6). Bookkeeping for `layers::sync_control`.
    pub last_controller: PlayerId,
    /// Which face of a card with several is up (CR 712.6): 0 is the front face, `n` the
    /// card's face `n` (`CardDef::face`). Only ever non-zero on the stack or the
    /// battlefield: anywhere else a double-faced card has only its front face (CR 712.6a).
    #[serde(default, skip_serializing_if = "is_front")]
    pub face: u8,
    /// How many times this permanent has transformed (CR 701.27g: an ability of it that
    /// transforms it does so only if it hasn't transformed since the ability was put on
    /// the stack).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub transforms: u32,
    /// In exile after resolving as an Adventure: the player who may cast it from there
    /// (CR 716.3d). Ends when it leaves exile (a new object).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adventure: Option<PlayerId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub special_exile: Option<SpecialExile>,
    /// CR 406.3. These players retain permission until this card
    /// leaves exile, even if they no longer control the source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) exile_viewers: Vec<PlayerId>,
    /// The alternative cost paid for the spell this permanent was (CR 702.74a "if its
    /// evoke cost was paid"): an ability of its card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cast_with: Option<card_model::AbilityId>,
    /// CR 400.7d, 702.33e. The card whose kicker was paid. Not a
    /// copiable value of the permanent (CR 707.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kicked_with: Option<card_model::CardDefId>,
    /// CR 400.7d. Actual payment for a spell. Retained only by
    /// the permanent that spell becomes when resolving.
    #[serde(default, skip_serializing_if = "crate::mana::ManaPool::is_empty")]
    pub spent_to_cast: crate::mana::ManaPool,
    /// CR 400.7d, 702.175. The card whose offspring cost was paid.
    /// Like kicker, this is a casting decision, not a copiable value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offspring_with: Option<card_model::CardDefId>,
    /// What was chosen for it as it entered the battlefield ("as this enters, choose a
    /// creature type", CR 614.12a): its "chosen type", "chosen color" (CR 607.2d). A new
    /// object has none (CR 400.7). Public.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chosen: Vec<Chosen>,
    /// CR 400.7, 607. Payment notes are tied to this object and the linked pair.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub noted_mana: Vec<(card_model::AbilityId, crate::mana::ManaType)>,
    /// CR 607.2d. Choices made on this specific permanent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_choices: Vec<LinkedChoice>,
    /// CR 310.9. This designation survives type changes on the same
    /// permanent. It is not a copiable value or a change of control.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protector: Option<PlayerId>,
    /// CR 707.2: the copiable values of the copy effect it is under (layer 1a), if it is a
    /// copy — a token copy, a permanent that entered or became a copy, a copy of a spell.
    /// Not carried to a new object (CR 400.7), except that a copy of a permanent spell
    /// stays what it is as it becomes a token (CR 608.3f).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<alloc::boxed::Box<crate::copy::Copiable>>,
    /// CR 612.2–5. Type-word changes and the most recent text exchange.
    /// It remains in force through changes to copiable values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_change: Option<alloc::boxed::Box<crate::effects::RulesText>>,
    /// CR 111.3. The creating effect supplied this token's base
    /// power and toughness. They are copiable values (CR 707.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_pt: Option<(i32, i32)>,
    /// CR 707.10: a copy of a spell — not a card; it ceases to exist anywhere but on the
    /// stack (CR 704.5e).
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub spell_copy: bool,
    /// CR 114: an emblem — in the command zone, neither a card nor a permanent, with no
    /// characteristics but these abilities (indices into `card`'s granted list: the card
    /// whose effect made it, CR 114.3). Its abilities work from the command zone (114.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emblem: Option<alloc::vec::Vec<u16>>,
    /// CR 701.15: the players who goaded it, in the order they did (each once, 701.15d).
    /// A designation, not an ability (701.15b): it ends as that player's next turn begins
    /// (701.15a), and a new object doesn't have it (CR 400.7). Public.
    #[serde(default, skip_serializing_if = "alloc::vec::Vec::is_empty")]
    pub goaded: alloc::vec::Vec<crate::ids::PlayerId>,
    /// When and from where it came into the zone it is in (CR 400.7: every zone change makes
    /// a new object; a change of control is not one). Public: it is what happened this
    /// turn, in the open.
    #[serde(default, skip_serializing_if = "Arrived::is_never")]
    pub arrived: Arrived,
    /// CR 613.7c: the timestamp of its keyword counters of each kind (CR 122.1b), as they
    /// were last put on it — what orders them in layer 6 (613.1f). A kind it entered with
    /// and that wasn't put on since has the object's own timestamp (613.7d).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(with = "crate::counter_map")]
    pub counter_stamps: BTreeMap<CounterKind, Timestamp>,
    /// CR 702.26b: it is phased out (it is then in [`Zone::PhasedOut`]): how, and under whose
    /// control. Public. Serialized only when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phased: Option<Phased>,
    /// CR 704.5k (D-127): when this permanent most recently acquired the world
    /// supertype. Equal for simultaneous entries, independent of layer timestamps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world_since: Option<Timestamp>,
    /// CR 702.30a (D-137): this permanent came under its current controller's
    /// control since the beginning of that player's last actual upkeep.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub new_since_upkeep: bool,
    /// CR 708.2. Public status. The physical card stays in `card` and
    /// is revealed when it leaves. This is independent of copy effects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_down: Option<card_model::FaceDown>,
    /// CR 702.112b. A designation, independent of counters and abilities.
    #[serde(default)]
    pub renowned: bool,
    /// CR 123.5. Retained across public zones, never copied.
    #[serde(default)]
    pub name_stickers: Vec<crate::stickers::NameSticker>,
}

crate::hash::serialize_with_extensions!(GameObject {
    fields: [
        id, card_instance, meld => meld.is_some(), merged => !merged.is_empty(),
        copy_history as "merge_copy" => copy_history.is_some(), card, owner, controller,
        zone, timestamp, tapped, tapped_this_turn => *tapped_this_turn,
        targeted_by_this_turn => !targeted_by_this_turn.is_empty(), damage_marked,
        damage_history => damage_history.is_some(), summoning_sick,
        counters with crate::counter_map::AsCounters,
        class_level => class_level.is_some(),
        doors => !crate::rooms::Doors::locked(doors), solved => *solved,
        suspected => *suspected, monstrosity => monstrosity.is_some(),
        saddled => *saddled, mounts_saddled => !mounts_saddled.is_empty(),
        vehicles_crewed => !vehicles_crewed.is_empty(), next_adapt => *next_adapt,
        is_token, deathtouch_damage, attached_to,
        attached_player => attached_player.is_some(),
        exiled_until => exiled_until.is_some(), last_controller,
        face => !is_front(face), transforms => !is_zero(transforms),
        adventure => adventure.is_some(), special_exile => special_exile.is_some(),
        exile_viewers => !exile_viewers.is_empty(), cast_with => cast_with.is_some(),
        kicked_with => kicked_with.is_some(),
        spent_to_cast => !spent_to_cast.is_empty(),
        offspring_with => offspring_with.is_some(), chosen => !chosen.is_empty(),
        noted_mana => !noted_mana.is_empty(),
        linked_choices => !linked_choices.is_empty(), protector => protector.is_some(),
        copy => copy.is_some(), text_change => text_change.is_some(),
        token_pt => token_pt.is_some(), spell_copy => *spell_copy,
        emblem => emblem.is_some(), goaded => !goaded.is_empty(),
        arrived => !Arrived::is_never(arrived),
        counter_stamps with crate::counter_map::AsCounters => !counter_stamps.is_empty(),
        phased => phased.is_some(), world_since => world_since.is_some(),
        new_since_upkeep => *new_since_upkeep, face_down => face_down.is_some(),
    ],
    added: [renowned => *renowned, name_stickers => !name_stickers.is_empty()],
});

/// How a permanent phased out (CR 702.26a, 702.26g).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phased {
    /// The player who controlled it as it phased out: it phases in during that player's
    /// untap step (CR 702.26a). If that player left the game, the player whose untap step it
    /// waits for instead (CR 702.26n).
    pub by: PlayerId,
    /// It phased out with the permanent it is attached to (CR 702.26g): it phases in with
    /// that permanent, never by itself.
    pub indirectly: bool,
    /// CR 702.26n: untap steps of `by` to let pass before it phases in (a player left the
    /// game during their own turn, so their next turn would have begun only a round later).
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub wait: u8,
    /// CR 610.4a. A second one-shot phase-in instead of the
    /// untap step. Any phase-in consumes the pending return.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<PhaseReturn>,
}

/// CR 610.4. The exact source whose departure causes this phase-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct PhaseReturn {
    pub source: ObjectId,
    pub tap: bool,
    /// CR 610.4. Original instruction's controller for tap watchers.
    #[serde(default)]
    pub(crate) tap_by: Option<PlayerId>,
}

crate::hash::serialize_with_extensions!(PhaseReturn {
    fields: [source, tap],
    added: [tap_by => tap_by.is_some()],
});

fn is_zero_u8(n: &u8) -> bool {
    *n == 0
}

/// When an object came into its zone: the turn number (0: before the game's first turn) and
/// the zone it came from (`None`: created there — a token, a copy of a spell, an emblem).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arrived {
    pub turn: u32,
    /// CR 121.5. Entered this hand via a draw, rather than another move.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub drawn: bool,
    /// CR 702.187. In the graveyard, this card was discarded.
    /// In a hidden zone, it was discarded without a reveal (CR 701.9c).
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub discarded: bool,
    /// CR 701.17c. This object resulted from milling.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub milled: bool,
    pub from: Option<Zone>,
    /// It is a spell that was cast, or the permanent such a spell became as it resolved
    /// (CR 601.2a, 400.7d): who cast it and from where. Not a copy of a spell (CR 707.10)
    /// nor what it became (608.3f); nothing that entered any other way. Serialized only
    /// when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cast: Option<CastBy>,
}

/// Who cast a spell, and from which zone (the card's owner's: CR 601.2a moves the card from
/// where it is).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastBy {
    /// D-1329. Spell that became this permanent. A second copy
    /// of the same card name is a distinct cast.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spell: Option<ObjectId>,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub first_treasure: bool,
    /// D-767. Determined at the end of casting, before
    /// applying continuous effects to the cast spell.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub first_exile: bool,
    /// CR 702.143c. This cast began with a foretold card in exile.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub foretold: bool,
    /// CR 702.133a. Casting permission, independent of the chosen price.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub jump_started: bool,
    pub by: PlayerId,
    pub from: Zone,
    /// CR 707.12, 723.3c. A copy cast as a spell counts as
    /// casting a spell but not as playing a card.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub card_copy: bool,
}

impl Arrived {
    fn is_never(&self) -> bool {
        *self == Arrived::default()
    }
}

fn is_front(face: &u8) -> bool {
    *face == 0
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl GameObject {
    pub(crate) fn noted_life(&self, ability: card_model::AbilityId) -> Option<i32> {
        self.linked_choices
            .iter()
            .find_map(|link| match link.value {
                LinkedValue::LifeTotal(n) if link.matches(ability, link.value) => Some(n),
                _ => None,
            })
    }

    /// CR 607.2d. Acquiring another permanent's ability does not
    /// give it access to a different pair's choice.
    pub(crate) fn linked_player(&self, ability: card_model::AbilityId) -> Option<PlayerId> {
        self.linked_choices
            .iter()
            .find_map(|link| match link.value {
                LinkedValue::Player(player) if link.matches(ability, link.value) => Some(player),
                _ => None,
            })
    }

    pub(crate) fn craft_materials(&self) -> impl Iterator<Item = ObjectId> + '_ {
        self.linked_choices
            .iter()
            .filter_map(|choice| match choice.value {
                LinkedValue::CraftMaterial(id) => Some(id),
                _ => None,
            })
    }

    /// CR 602.5c. A material's activation is independently limited.
    pub(crate) fn craft_grant(&self, ability: card_model::AbilityId) -> bool {
        ability
            .gained_from
            .is_some_and(|donor| self.craft_materials().any(|id| id.0 == donor))
    }

    /// CR 406.3a. Who may inspect a prospective play of this hidden
    /// card. A linked class card also requires its level permission.
    pub(crate) fn private_exile_player(&self) -> Option<PlayerId> {
        match self.special_exile {
            Some(SpecialExile::PrivatePlay { player, .. }) => Some(player),
            Some(SpecialExile::Linked { .. })
                if self.face_down == Some(card_model::FaceDown::Exiled) =>
            {
                self.exile_viewers.first().copied()
            }
            _ => None,
        }
    }

    /// CR 731.2. A pair of meld cards counts as one component here.
    pub(crate) fn components(&self) -> impl Iterator<Item = MergedPart> + '_ {
        core::iter::once(MergedPart::of(self)).chain(self.merged.iter().copied())
    }

    /// CR 713.8, 731.3. Every piece below the primary physical card,
    /// including a possible meld partner, in top-to-bottom order.
    pub(crate) fn remaining_parts(&self) -> impl Iterator<Item = MergedPart> + '_ {
        let partner = |part: MeldPart| MergedPart {
            card: part.card,
            instance: part.instance,
            face: 0,
            face_down: None,
            is_token: false,
            meld: None,
        };
        self.meld.into_iter().map(partner).chain(
            self.merged
                .iter()
                .copied()
                .flat_map(move |p| core::iter::once(p).chain(p.meld.map(partner))),
        )
    }

    /// CR 903.3b–c. Physical membership is independent of which
    /// face, component or copy supplies this permanent's values.
    pub(crate) fn represents(&self, instance: CardInstanceId) -> bool {
        self.card_instance == instance
            || self.meld.is_some_and(|p| p.instance == instance)
            || self
                .merged
                .iter()
                .any(|p| p.instance == instance || p.meld.is_some_and(|m| m.instance == instance))
    }

    /// The card that supplies characteristics absent copy effects.
    /// Never expose a face-down object's printed text through an id.
    pub fn visible_card(&self) -> CardDefId {
        self.face_down.map_or(self.card, card_model::FaceDown::card)
    }

    pub(crate) fn has_level(&self, level: u8, at_least: bool) -> bool {
        let current = self.class_level.unwrap_or(1);
        current == level || (at_least && current > level)
    }

    pub fn counters_of(&self, kind: CounterKind) -> u32 {
        self.counters.get(&kind).copied().unwrap_or(0)
    }

    /// CR 607.2f. Only the entry choice on this object is relevant.
    pub fn chose_word(&self, word: card_model::ChoiceWord) -> bool {
        self.chosen
            .iter()
            .any(|c| matches!(c,Chosen::Word(choice) if choice.word()==word))
    }

    /// Its chosen value of this kind, if one was chosen.
    pub fn chosen(&self, of: card_model::ChoiceOf) -> Option<Chosen> {
        self.chosen.iter().copied().find(|c| match (of, *c) {
            (card_model::ChoiceOf::Number { min, max }, Chosen::Number(n)) => {
                (min..=max).contains(&n)
            }
            (card_model::ChoiceOf::CardType(list), Chosen::CardType(t)) => list.contains(t),
            (card_model::ChoiceOf::CardType(list), Chosen::NontraditionalType(_)) => {
                list.includes_nontraditional()
            }
            _ => c.of() == of,
        })
    }
}
