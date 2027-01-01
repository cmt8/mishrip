//! The complete game state. `Clone + Serialize`: cloning or round-tripping a state at any
//! suspension point and feeding it the same responses reproduces the same events.

use crate::config::GameConfig;
use crate::decision::PendingDecision;
use crate::effects::{ContinuousInstance, Shield};
use crate::events::Event;
use crate::frames::Frame;
use crate::hash::{StableHasher, stable_hash};
use crate::ids::{CardInstanceId, ObjectId, PlayerId};
use crate::mana::ManaPool;
use crate::objects::GameObject;
use crate::rng::GameRng;
use crate::stack::{StackKind, StackObject};
use crate::triggers::PendingTrigger;
use crate::turn::TurnState;
use crate::zones::{Zone, ZoneIndex};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use card_model::{CardCatalog, CardDef, CounterKind};
use serde::{Deserialize, Serialize};

pub(crate) fn is_zero(amount: &u32) -> bool {
    *amount == 0
}

/// CR 309.4. The command-zone dungeon and current venture marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DungeonVisit {
    pub object: ObjectId,
    pub room: card_model::DungeonRoom,
}
pub type Undercity = DungeonVisit;

/// CR 701.54. The emblem survives the loss of a bearer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RingState {
    pub emblem: ObjectId,
    pub times: u32,
    pub bearer: Option<ObjectId>,
}

/// D-954. Which permission was used to activate a loyalty ability?
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoyaltyUse {
    Ordinary,
    Additional,
    Specific(card_model::AbilityId),
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PlayerState {
    pub id: PlayerId,
    pub life: i32,
    pub has_lost: bool,
    /// CR 800.4i. The life total already stays on this state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) last_counts: Option<PlayerCounts>,
    pub mana_pool: ManaPool,
    /// D-457. Every turn this player has begun, including the
    /// current turn if active. A skipped turn never begins.
    #[serde(default)]
    pub turns_started: u32,
    pub lands_played_this_turn: u32,
    /// CR 704.5b: attempted to draw from an empty library since SBAs were last checked.
    pub drew_from_empty_library: bool,
    /// CR 903.10a / 704.6c: combat damage dealt to this player by each commander (keyed by
    /// the commander *card*, CR 903.3).
    pub commander_damage: BTreeMap<CardInstanceId, u32>,
    /// CR 903.8: how many times this player has cast each commander from the command zone.
    pub commander_casts: BTreeMap<CardInstanceId, u32>,
    /// CR 106.6: unspent mana that can only be spent in certain ways, in the order it was
    /// added. Not part of `mana_pool`.
    #[serde(default)]
    pub restricted_mana: Vec<CarriedMana>,
    /// CR 106.6 (D-110): units of `mana_pool` that carry what spending them does (the mana
    /// ability that made them has riders but no restriction): never more of a type than
    /// `mana_pool` has. Spent only when chosen or when nothing else pays (`PayMana`).
    /// Serialized only when not empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rider_mana: Vec<CarriedMana>,
    /// D-509. Ordinary units other than riders from a
    /// creature or a Treasure. Part of mana_pool.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub origin_mana: Vec<crate::mana::OriginUnits>,
    /// Cards drawn this turn ("whenever you draw your second card each turn").
    #[serde(default)]
    pub drawn_this_turn: u32,
    /// CR 701.9. Public count only, including hidden discards.
    #[serde(default, skip_serializing_if = "crate::state::is_zero")]
    pub discarded_this_turn: u32,
    /// CR 701.9c. A hidden discard without a reveal has no known type.
    #[serde(default, skip_serializing_if = "crate::state::is_zero")]
    pub nonlands_discarded_this_turn: u32,
    /// CR 107.14. Includes energy lost without a payment.
    #[serde(default, skip_serializing_if = "crate::state::is_zero")]
    pub energy_removed_this_turn: u32,
    /// CR 701.23. A search of that player's own library, even if nothing was found.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub searched_own_library_this_turn: bool,
    /// CR 120.10. This player controlled the creature or
    /// planeswalker when it was dealt excess damage.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub creature_or_walker_dealt_excess_this_turn: bool,
    /// CR 122.6. Public placement counts, including since-departed permanents.
    #[serde(
        default,
        skip_serializing_if = "alloc::collections::BTreeMap::is_empty"
    )]
    pub counter_totals_this_turn: alloc::collections::BTreeMap<card_model::CounterHistory, u32>,
    /// The spells this player has cast this turn, each as it was when it became cast (CR
    /// 601.2i): "their first noncreature spell each turn". Serialized only when not empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cast_this_turn: Vec<crate::triggers::Lki>,
    /// D-586, CR 601.2i. One count per distinct public spell name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub named_casts: BTreeMap<String, u32>,
    /// D-339. Each list protects the next spell matching any of its
    /// types this turn. An empty inner list matches every spell.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protect_next_spell: Vec<Vec<card_model::CardType>>,
    /// D-1696. Each type's first matching cast uses its permission.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next_flash: Vec<NextFlash>,
    /// CR 601.2a,g–i. All grants affect a single next spell.
    #[serde(
        default,
        rename = "next_tap_payments",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub(crate) next_spell_grants: Vec<NextSpellGrant>,
    /// CR 122.1: counters on this player — poison (CR 122.1f), energy (107.14),
    /// experience. Serialized only when there are some.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    #[serde(with = "crate::counter_map")]
    pub counters: BTreeMap<CounterKind, u32>,
    /// The life this player really gained this turn (CR 119.9, after replacement effects;
    /// gains and losses are not netted) and really lost (CR 119.3, 119.4, 120.3a; damage
    /// from a source with infect causes none, CR 120.3b). Public. Cleared as each turn begins.
    #[serde(default)]
    pub life_gained_this_turn: u32,
    #[serde(default)]
    pub life_lost_this_turn: u32,
    /// CR 120.3a–b. All damage actually dealt to this player this turn,
    /// including damage without loss of life.
    #[serde(default)]
    pub damage_received_this_turn: u32,
    /// CR 120.4. The noncombat portion of that damage.
    #[serde(default, skip_serializing_if = "crate::state::is_zero")]
    pub noncombat_damage_received_this_turn: u32,
    /// D-768. Remains true if this player lost the game this turn.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub took_combat_damage_this_turn: bool,
    /// CR 702.173a. This player controlled an Assassin creature or
    /// commander that dealt combat damage to a player this turn.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub enabled_freerunning_this_turn: bool,
    /// D-830. Noncombat damage dealt this turn by sources
    /// this player controlled, counted for each source color.
    #[serde(
        default,
        skip_serializing_if = "alloc::collections::BTreeMap::is_empty"
    )]
    pub noncombat_damage_by_color: alloc::collections::BTreeMap<card_model::Color, u32>,
    /// CR 702.179. Zero means the player has no speed.
    #[serde(default)]
    pub speed: u8,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub speed_triggered_this_turn: bool,
    /// CR 700.11. A permanent card entered this graveyard this turn.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub descended_this_turn: bool,
    /// D-1853. Keep the first occurrence in the original save field.
    #[serde(default, skip_serializing_if = "crate::state::is_zero")]
    pub additional_descents_this_turn: u32,
    /// D-1085. The event containing this new object was the
    /// first land-card entry into this graveyard this turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_graveyard_land_this_turn: Option<ObjectId>,
    /// CR 701.21a. Public counts, without the identities of former objects.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sacrifices_this_turn: BTreeMap<card_model::SacrificeKind, u32>,
    /// CR 702.6. Recorded even before a permission becomes active.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub activated_equip_this_turn: bool,
    /// D-1333. Activations count even in the absence of a discount.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub activated_artifact_this_turn: bool,
    /// D-1430. An activation during your turn targeted a creature you controlled.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub activated_targeting_creature: bool,
    /// D-954. Keep only activations of planeswalkers, even if the
    /// activating player or object later loses that permission.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub planeswalker_activations: Vec<(ObjectId, LoyaltyUse)>,
    /// CR 606.3. Extra uses of a specific ability of a single object until cleanup.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) loyalty_uses_left: Vec<(ObjectId, card_model::AbilityId, u32)>,
    /// CR 701.16a, 608.2i: this player investigated at least once this turn.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub investigated_this_turn: bool,
    /// CR 508.1k, 608.2i: distinct declared attackers, even after leaving combat
    /// or the battlefield. A returned card has a new ObjectId (CR 400.7).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub attackers_declared_this_turn: BTreeSet<ObjectId>,
    /// CR 508.1, 508.4. A token declared at any destination,
    /// even if that token later left combat or ceased to exist.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub attacked_with_token_this_turn: bool,
    /// D-583. Second and subsequent declarations of the same creature.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub repeat_attacks_this_turn: BTreeMap<ObjectId, u32>,
    /// CR 509.1g. Blockers, across all combats and changes of control.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub blockers_declared_this_turn: BTreeSet<ObjectId>,
    /// CR 508.1b,k. Creatures declared against this player directly
    /// this turn. Attacks on their planeswalkers don't count.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub attacked_by_this_turn: BTreeSet<ObjectId>,
    /// D-1727. For this attacker's controller, the types declared
    /// against each player this turn. None means every creature type.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) attacked_with_types: BTreeMap<PlayerId, Option<BTreeSet<card_model::CreatureType>>>,
    /// CR 608.2i. The attackers from this player's own previous
    /// completed turn. Kept until that player finishes another turn.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub attackers_last_turn: BTreeSet<ObjectId>,
    /// CR 508.1b, 608.2i. Players attacked directly during
    /// this player's most recent completed turn.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub players_attacked_last_turn: BTreeSet<PlayerId>,
    /// CR 701.43. "Hasn't been exerted this turn" and "won't
    /// untap during your next untap step" end at different times.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub exerted_this_turn: BTreeSet<ObjectId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub exerted_until_untap: BTreeSet<ObjectId>,
    /// CR 603.6c, 608.2i. A permanent this player controlled
    /// left the battlefield this turn (revolt).
    #[serde(default)]
    pub permanent_left_this_turn: bool,
    /// CR 702.131c. This designation lasts for the rest of the game.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub citys_blessing: bool,
    /// CR 702.195. Independent of other players and permanent once obtained.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub enduring_story: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring: Option<RingState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// CR 309.3. The original field name is retained for callers
    /// and saves. Ordinary ventures and initiative share this visit.
    pub undercity: Option<DungeonVisit>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub completed_dungeons: u32,
    /// CR 309.7. Completion of a particular dungeon is public.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub completed_tomb: bool,
    /// CR 123.2c. Indices into this player's immutable registration.
    #[serde(default)]
    pub selected_sticker_sheets: Option<[u32; 3]>,
    /// CR 103.2b, 728. A private registration can be offered again
    /// on a restart, unless the physical card has entered the game.
    #[serde(default)]
    pub(crate) outside_companion: Option<card_model::CardDefId>,
    /// CR 305.2a, 305.4. This land play happened outside the player's
    /// own hand, regardless of where the land is now.
    #[serde(default)]
    pub(crate) played_land_outside_hand: bool,
    /// D-2494. Each actual card move counts, including a repeat
    /// departure by the same physical card.
    #[serde(default)]
    pub(crate) graveyard_departures_this_turn: u32,
}

crate::hash::serialize_with_extensions!(PlayerState {
    fields: [
        id, life, has_lost, last_counts => last_counts.is_some(), mana_pool, turns_started,
        lands_played_this_turn, drew_from_empty_library, commander_damage, commander_casts,
        restricted_mana, rider_mana => !rider_mana.is_empty(),
        origin_mana => !origin_mana.is_empty(), drawn_this_turn,
        discarded_this_turn => *discarded_this_turn != 0,
        nonlands_discarded_this_turn => *nonlands_discarded_this_turn != 0,
        energy_removed_this_turn => *energy_removed_this_turn != 0,
        searched_own_library_this_turn => *searched_own_library_this_turn,
        creature_or_walker_dealt_excess_this_turn => *creature_or_walker_dealt_excess_this_turn,
        counter_totals_this_turn => !counter_totals_this_turn.is_empty(),
        cast_this_turn => !cast_this_turn.is_empty(), named_casts => !named_casts.is_empty(),
        protect_next_spell => !protect_next_spell.is_empty(),
        next_flash => !next_flash.is_empty(),
        next_spell_grants as "next_tap_payments" => !next_spell_grants.is_empty(),
        counters with crate::counter_map::AsCounters => !counters.is_empty(),
        life_gained_this_turn, life_lost_this_turn, damage_received_this_turn,
        noncombat_damage_received_this_turn => *noncombat_damage_received_this_turn != 0,
        took_combat_damage_this_turn => *took_combat_damage_this_turn,
        enabled_freerunning_this_turn => *enabled_freerunning_this_turn,
        noncombat_damage_by_color => !noncombat_damage_by_color.is_empty(), speed,
        speed_triggered_this_turn => *speed_triggered_this_turn,
        descended_this_turn => *descended_this_turn,
        additional_descents_this_turn => *additional_descents_this_turn != 0,
        first_graveyard_land_this_turn => first_graveyard_land_this_turn.is_some(),
        sacrifices_this_turn => !sacrifices_this_turn.is_empty(),
        activated_equip_this_turn => *activated_equip_this_turn,
        activated_artifact_this_turn => *activated_artifact_this_turn,
        activated_targeting_creature => *activated_targeting_creature,
        planeswalker_activations => !planeswalker_activations.is_empty(),
        loyalty_uses_left => !loyalty_uses_left.is_empty(),
        investigated_this_turn => *investigated_this_turn,
        attackers_declared_this_turn => !attackers_declared_this_turn.is_empty(),
        attacked_with_token_this_turn => *attacked_with_token_this_turn,
        repeat_attacks_this_turn => !repeat_attacks_this_turn.is_empty(),
        blockers_declared_this_turn => !blockers_declared_this_turn.is_empty(),
        attacked_by_this_turn => !attacked_by_this_turn.is_empty(),
        attacked_with_types => !attacked_with_types.is_empty(),
        attackers_last_turn => !attackers_last_turn.is_empty(),
        players_attacked_last_turn => !players_attacked_last_turn.is_empty(),
        exerted_this_turn => !exerted_this_turn.is_empty(),
        exerted_until_untap => !exerted_until_untap.is_empty(), permanent_left_this_turn,
        citys_blessing => *citys_blessing, enduring_story => *enduring_story,
        ring => ring.is_some(), undercity => undercity.is_some(),
        completed_dungeons => !is_zero(completed_dungeons), completed_tomb => *completed_tomb,
    ],
    added: [
        selected_sticker_sheets => selected_sticker_sheets.is_some(),
        outside_companion => outside_companion.is_some(),
        played_land_outside_hand => *played_land_outside_hand,
        graveyard_departures_this_turn => *graveyard_departures_this_turn!=0,
    ],
});

/// D-847. Retain only public counts when a player leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PlayerCounts {
    hand: u32,
    lands: u32,
}

impl PlayerCounts {
    pub(crate) fn current(st: &GameState, player: PlayerId) -> Self {
        Self {
            hand: st.zones.hands[player.index()].len() as u32,
            lands: Self::lands(st, player),
        }
    }

    fn lands(st: &GameState, player: PlayerId) -> u32 {
        let view = crate::layers::view(st);
        st.zones
            .battlefield
            .iter()
            .filter(|id| {
                view.get(id)
                    .is_some_and(|c| c.controller == player && c.is(card_model::CardType::Land))
            })
            .count() as u32
    }
}

impl PlayerState {
    pub(crate) fn graveyard_departures_met(
        &self,
        minimum: u32,
        or_sacrificed: Option<card_model::SacrificeKind>,
    ) -> bool {
        self.graveyard_departures_this_turn >= minimum
            || or_sacrificed
                .is_some_and(|kind| self.sacrifices_this_turn.get(&kind).is_some_and(|&n| n > 0))
    }

    pub(crate) fn cast_history(
        &self,
        origin: Option<card_model::CastOrigin>,
    ) -> impl Iterator<Item = &crate::triggers::Lki> {
        self.cast_this_turn.iter().filter(move |spell| {
            origin.is_none_or(|origin| {
                spell.arrived.cast.is_some_and(|cast| {
                    cast.by == self.id && cast.from.matches_origin(spell.owner == self.id, origin)
                })
            })
        })
    }

    pub(crate) fn casts_this_turn_from(&self, origin: card_model::CastOrigin) -> u32 {
        self.cast_history(Some(origin)).count() as u32
    }

    pub(crate) fn played_outside_hand_this_turn(&self) -> bool {
        self.played_land_outside_hand
            || self.casts_this_turn_from(card_model::CastOrigin::OutsideYourHand) != 0
    }

    pub fn descents_this_turn(&self) -> u32 {
        u32::from(self.descended_this_turn).saturating_add(self.additional_descents_this_turn)
    }

    /// How many `kind` counters the player has.
    pub fn counters_of(&self, kind: CounterKind) -> u32 {
        self.counters.get(&kind).copied().unwrap_or(0)
    }
}

/// CR 609.4. Public timing permission with the type already bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NextFlash {
    CardType(card_model::CardType),
    CreatureType(card_model::CreatureType),
}

impl NextFlash {
    pub(crate) fn matches(self, spell: &crate::layers::Characteristics) -> bool {
        match self {
            Self::CardType(t) => spell.is(t),
            Self::CreatureType(t) => spell.has_subtype(t.name()),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::CardType(t) => card_model::describe::card_type(t),
            Self::CreatureType(t) => t.name(),
        }
    }
}

/// CR 611.2c. Grants with the same lifetime apply together. Preserve
/// the D-511 wire format for existing payment grants and saved games.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub(crate) enum NextSpellGrant {
    Payment(NextTapPayment),
    Cascade {
        source: ObjectId,
        card: card_model::CardDefId,
        trigger: u16,
    },
}

impl NextSpellGrant {
    pub(crate) fn payment(&self) -> Option<card_model::Keyword> {
        match self {
            Self::Payment(grant) => Some(grant.keyword),
            Self::Cascade { .. } => None,
        }
    }
}

/// D-511. Keep the instruction independent of its source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextTapPayment {
    pub source: ObjectId,
    pub card: card_model::CardDefId,
    pub keyword: card_model::Keyword,
}

/// CR 106.6: mana that carries what mana ability `ability` says about it — a spending
/// restriction (its `spend`) and/or what spending it does (its `riders`, D-110). Units
/// alike in everything here are one entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarriedMana {
    #[serde(default, skip_serializing_if = "crate::mana::ManaOrigin::is_empty")]
    pub origin: crate::mana::ManaOrigin,
    /// CR 500.5, 514.2. This unit stays in the pool across
    /// step and phase boundaries until cleanup or end of combat.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub persistent: bool,
    pub mana: crate::mana::ManaType,
    pub amount: u32,
    pub ability: card_model::AbilityId,
    /// What was chosen for the mana's source as it made it, if the restriction says "of
    /// the chosen type" (CR 607.2d): two such units are alike only if this is too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chosen: Option<card_model::Chosen>,
    /// The mana's source, for a haste grant or delayed triggered ability
    /// (`ManaRiders::when_spent`: its source, CR 603.7e, 106.3) — and the source as it last
    /// existed once it has left the battlefield (CR 113.7a).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ObjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_lki: Option<crate::layers::Characteristics>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttackInfo {
    pub attacker: ObjectId,
    /// CR 508.5. The player attacked, a planeswalker's controller, or a battle's protector.
    pub defender: PlayerId,
    /// CR 509.1h: stays true even if every blocker is removed from combat.
    pub blocked: bool,
    /// Blockers still in combat, in declaration order.
    pub blockers: Vec<ObjectId>,
    /// CR 506.3, 508.1b: the planeswalker it attacks (controlled by `defender` when it was
    /// declared), if it attacks one rather than a player.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planeswalker: Option<ObjectId>,
    /// CR 310.9d. A battle is defended by its protector.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battle: Option<ObjectId>,
    /// CR 506.4c. Once a destination leaves combat it cannot rejoin the
    /// attack by phasing back in or regaining a type or controller.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub destination_left: bool,
}

/// CR 508.1b, 508.7. A defending player need not be the object of the attack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttackDestination {
    Player(PlayerId),
    Planeswalker(ObjectId),
    Battle(ObjectId),
}

impl AttackDestination {
    fn from_parts(defender: PlayerId, walker: Option<ObjectId>, battle: Option<ObjectId>) -> Self {
        if let Some(id) = battle {
            Self::Battle(id)
        } else if let Some(id) = walker {
            Self::Planeswalker(id)
        } else {
            Self::Player(defender)
        }
    }
}

impl AttackInfo {
    pub(crate) fn destination(&self) -> AttackDestination {
        AttackDestination::from_parts(self.defender, self.planeswalker, self.battle)
    }

    /// CR 506.4c. An attacking creature may have no remaining destination.
    pub(crate) fn has_destination(&self, st: &GameState) -> bool {
        if self.attacks_player() {
            st.in_game(self.defender)
        } else {
            self.permanent_in_combat(st).is_some()
        }
    }
    pub fn attacks_player(&self) -> bool {
        self.planeswalker.is_none() && self.battle.is_none()
    }
    pub fn permanent_in_combat(&self, st: &GameState) -> Option<ObjectId> {
        if self.destination_left {
            return None;
        }
        if let Some(id) = self.battle {
            return st
                .objects
                .get(&id)
                .is_some_and(|o| {
                    o.zone == crate::zones::Zone::Battlefield
                        && crate::layers::chars(st, id).is(card_model::CardType::Battle)
                })
                .then_some(id);
        }
        self.planeswalker_in_combat(st)
    }

    /// CR 506.4, 506.4c, 510.1b: the planeswalker it attacks, while that is still in combat —
    /// on the battlefield, a planeswalker, controlled by the defending player. `None` for
    /// an attack on a player.
    pub fn planeswalker_in_combat(&self, st: &GameState) -> Option<ObjectId> {
        if self.destination_left {
            return None;
        }
        let pw = self.planeswalker?;
        st.objects
            .get(&pw)
            .is_some_and(|o| {
                o.zone == crate::zones::Zone::Battlefield
                    && crate::layers::chars(st, pw).is(card_model::CardType::Planeswalker)
                    && crate::layers::controller_of(st, pw) == self.defender
            })
            .then_some(pw)
    }
}

/// CR 508.1b,k, 608.2h–i. An attacker from this declaration, even
/// if it has left combat. A creature put into combat never appears here.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DeclaredAttack {
    pub attacker: ObjectId,
    pub defender: PlayerId,
    pub planeswalker: Option<ObjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battle: Option<ObjectId>,
    /// The original object left while still attacking this destination.
    pub left_attacking: bool,
    /// CR 608.2h. Last known power if this attacker left or phased out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_power: Option<i32>,
    /// CR 508.5, 508.7. Remember a changed defending player even if
    /// the attacker leaves combat, preserving the original declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_defender: Option<PlayerId>,
    /// CR 508.7, 608.2h. On departure only, if the declaration and
    /// latest defending player cannot reconstruct the destination.
    #[serde(default)]
    pub(crate) last_destination: Option<AttackDestination>,
}

crate::hash::serialize_with_extensions!(DeclaredAttack {
    fields: [
        attacker, defender, planeswalker, battle => battle.is_some(), left_attacking,
        last_power => last_power.is_some(), changed_defender => changed_defender.is_some(),
    ],
    added: [last_destination => last_destination.is_some()],
});

impl DeclaredAttack {
    /// The destination implied by the declaration and any change
    /// of defending player. Permanent changes need a separate snapshot.
    pub(crate) fn inferred_destination(&self) -> AttackDestination {
        AttackDestination::from_parts(
            self.changed_defender.unwrap_or(self.defender),
            self.planeswalker,
            self.battle,
        )
    }

    pub fn attacks_player(&self) -> bool {
        self.planeswalker.is_none() && self.battle.is_none()
    }
}

/// CR 509.1c. The ability's source need not be the attacker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockRequirement {
    pub source: ObjectId,
    pub blocker: ObjectId,
    pub attacker: ObjectId,
    pub this_combat: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatState {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declared: Vec<DeclaredAttack>,
    pub attackers: Vec<AttackInfo>,
    /// 0 = the (first) combat damage step, 1 = the second one (CR 510.4).
    pub damage_step: u8,
    /// CR 510.4: a creature had first or double strike as the first damage step began.
    pub extra_damage_step: bool,
    pub first_strikers: Vec<ObjectId>,
    /// CR 509.1g and 510.1d. A blocker whose last attacker has
    /// left remains blocking, but has no damage recipient.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocking_without_attacker: Vec<ObjectId>,
    /// CR 508.8. A creature put onto the battlefield attacking
    /// counts even if it leaves combat before blockers.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub entered_attacking: bool,
    /// CR 508.1d. The creature had a requirement when declared.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_attackers: Vec<ObjectId>,
}

impl CombatState {
    /// CR 508.5. The current defender, or the last before removal.
    pub(crate) fn defending_player(&self, attacker: ObjectId) -> Option<PlayerId> {
        self.attackers
            .iter()
            .find(|a| a.attacker == attacker)
            .map(|a| a.defender)
            .or_else(|| {
                self.declared
                    .iter()
                    .find(|d| d.attacker == attacker)
                    .map(|d| d.changed_defender.unwrap_or(d.defender))
            })
    }

    pub fn is_blocking(&self, id: ObjectId) -> bool {
        self.blocking_without_attacker.contains(&id)
            || self.attackers.iter().any(|a| a.blockers.contains(&id))
    }

    /// CR 506.4 and 509.1g–h. Changing either end of a block
    /// preserves the other creature's blocked or blocking status.
    pub(crate) fn remove_creature(&mut self, id: ObjectId) {
        if let Some(i) = self.attackers.iter().position(|a| a.attacker == id) {
            for blocker in self.attackers.remove(i).blockers {
                if !self.is_blocking(blocker) {
                    self.blocking_without_attacker.push(blocker);
                }
            }
        }
        self.blocking_without_attacker.retain(|&b| b != id);
        for a in &mut self.attackers {
            a.blockers.retain(|&b| b != id);
            if a.battle == Some(id) || a.planeswalker == Some(id) {
                a.destination_left = true;
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameResult {
    /// `None` = draw (CR 104.4a).
    pub winner: Option<PlayerId>,
}

/// D-2400. The same source may qualify under several types after
/// successive combats. None represents all creature types.
type CombatSources = BTreeMap<ObjectId, Option<BTreeSet<card_model::CreatureType>>>;

/// CR 608.2i. The public creature types of sources that dealt
/// combat damage to a player. Keep changeling compact in saves.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct CombatDamageTypes {
    // The common case needs only the active player's types.
    all: bool,
    kinds: BTreeSet<card_model::CreatureType>,
    /// CR 702.76a. Other controllers are independent. None
    /// inside the map represents all creature types.
    #[serde(default)]
    others: BTreeMap<PlayerId, Option<BTreeSet<card_model::CreatureType>>>,
    /// Keep the recipient even after they leave the game (CR 800.4i).
    #[serde(default)]
    pub(crate) legendary_recipients: BTreeSet<PlayerId>,
    #[serde(default)]
    combat_sources: BTreeMap<PlayerId, CombatSources>,
}

crate::hash::serialize_with_extensions!(CombatDamageTypes {
    fields: [
        all, kinds,
        others => !others.is_empty(),
        legendary_recipients => !legendary_recipients.is_empty(),
    ],
    added: [combat_sources => !combat_sources.is_empty()],
});

impl CombatDamageTypes {
    pub fn legendary_hit_opponent(&self, you: PlayerId) -> bool {
        self.legendary_recipients.iter().any(|&p| p != you)
    }
    pub fn contains(&self, kind: card_model::CreatureType) -> bool {
        self.all
            || self.kinds.contains(&kind)
            || self
                .others
                .values()
                .any(|types| types.as_ref().is_none_or(|kinds| kinds.contains(&kind)))
    }
    pub fn is_empty(&self) -> bool {
        !self.all
            && self.kinds.is_empty()
            && self.others.is_empty()
            && self.legendary_recipients.is_empty()
            && self.combat_sources.is_empty()
    }

    /// CR 510.4, 608.2i. A second strike can add a type, never
    /// a second source with the same battlefield identity.
    pub(crate) fn record_source(
        &mut self,
        recipient: PlayerId,
        source: ObjectId,
        kinds: Option<BTreeSet<card_model::CreatureType>>,
    ) {
        let seen = self
            .combat_sources
            .entry(recipient)
            .or_default()
            .entry(source)
            .or_insert_with(|| Some(BTreeSet::new()));
        if let Some(kinds) = kinds {
            if let Some(set) = seen {
                set.extend(kinds);
            }
        } else {
            *seen = None;
        }
    }

    /// Only queried by catalogs that record distinct sources.
    pub(crate) fn source_count(
        &self,
        recipient: PlayerId,
        kind: card_model::CreatureType,
    ) -> usize {
        self.combat_sources.get(&recipient).map_or(0, |sources| {
            sources
                .values()
                .filter(|types| types.as_ref().is_none_or(|set| set.contains(&kind)))
                .count()
        })
    }
    /// CR 702.76a. The controller at the time of damage must
    /// match the caster, even after that source leaves play.
    pub fn enables_prowl(
        &self,
        active: PlayerId,
        caster: PlayerId,
        spell: &crate::layers::Characteristics,
    ) -> bool {
        let shares = |types: &BTreeSet<card_model::CreatureType>| {
            types.iter().any(|t| spell.has_subtype(t.name()))
        };
        let any = || {
            spell.all_creature_types
                || spell
                    .subtypes
                    .iter()
                    .any(|s| card_model::is_creature_type(s))
        };
        if caster == active {
            if self.all { any() } else { shares(&self.kinds) }
        } else {
            self.others
                .get(&caster)
                .is_some_and(|types| types.as_ref().map_or_else(any, shares))
        }
    }
    pub(crate) fn record(
        &mut self,
        active: PlayerId,
        controller: PlayerId,
        all: bool,
        kinds: impl IntoIterator<Item = card_model::CreatureType>,
    ) {
        if controller == active {
            if all {
                self.all = true;
                self.kinds.clear();
            } else if !self.all {
                self.kinds.extend(kinds);
            }
        } else if all {
            self.others.insert(controller, None);
        } else {
            for kind in kinds {
                if let Some(set) = self
                    .others
                    .entry(controller)
                    .or_insert_with(|| Some(BTreeSet::new()))
                {
                    set.insert(kind);
                }
            }
        }
    }
    pub(crate) fn merge(&mut self, active: PlayerId, other: Self) {
        self.legendary_recipients.extend(other.legendary_recipients);
        for (recipient, sources) in other.combat_sources {
            for (source, types) in sources {
                self.record_source(recipient, source, types);
            }
        }
        self.record(active, active, other.all, other.kinds);
        for (controller, types) in other.others {
            self.record(
                active,
                controller,
                types.is_none(),
                types.unwrap_or_default(),
            );
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameState {
    pub config: GameConfig,
    pub seed: u64,
    /// Card definitions for this game, serialized once (D-005).
    pub catalog: Arc<CardCatalog>,
    /// Types of mana sources whose identity affects the public
    /// rules catalog. Independent of the contents of every zone.
    #[serde(
        default,
        skip_serializing_if = "crate::mana::ObservedOrigins::is_empty"
    )]
    pub(crate) observed_mana_origins: crate::mana::ObservedOrigins,
    /// The ONLY randomness source (CLAUDE.md invariant 1).
    pub rng: GameRng,
    pub next_object_id: u32,
    pub next_card_instance: u32,
    pub next_timestamp: u64,
    pub objects: BTreeMap<ObjectId, GameObject>,
    /// CR 514.2, 707.4. Underlying copy values (or printed face)
    /// for the objects whose current copy effect expires this turn.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub temporary_copies: BTreeMap<ObjectId, Option<alloc::boxed::Box<crate::copy::Copiable>>>,
    /// CR 723.3. Designated permanents and the copy made for each.
    /// Phase-out retains the designation only. An announced spell
    /// keeps the link through cost payment until CR 601.2i.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub prepared: BTreeMap<ObjectId, Option<ObjectId>>,
    /// CR 701.64b. A designation of individual permanents,
    /// independent of copiable values and control.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub harnessed: BTreeSet<ObjectId>,
    /// CR 702.95. Controller and both objects for each active pairing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) pairs: Vec<(PlayerId, [ObjectId; 2])>,
    pub players: Vec<PlayerState>,
    pub zones: ZoneIndex,
    /// The stack (CR 405); last = top. See `stack.rs`.
    pub stack: Vec<StackObject>,
    /// CR 401.5. The top changed while announcing or paying.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) hidden_top: Option<PlayerId>,
    /// Continuous effects from resolved spells/abilities (CR 611.2).
    pub continuous: Vec<ContinuousInstance>,
    /// Prevention shields (CR 615.7).
    pub shields: Vec<Shield>,
    pub next_effect_id: u32,
    /// CR 903.3: the commander cards (owner, card), in seat order.
    pub commanders: Vec<(PlayerId, CardInstanceId)>,
    /// CR 702.139. Revealed companions still outside the game.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub companions: BTreeMap<PlayerId, card_model::CardDefId>,
    /// The card definition of each commander (it stays known after the card leaves the game).
    pub commander_cards: BTreeMap<CardInstanceId, card_model::CardDefId>,
    /// CR 903.9a: commanders put into a graveyard or exile since SBAs were last checked.
    pub commander_moved: Vec<ObjectId>,
    /// CR 701.27i. New faces up, awaiting choices before the
    /// transformation completes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) transforming: Option<alloc::boxed::Box<crate::frames::Transforming>>,
    /// Triggered abilities waiting to be put on the stack (CR 603.3).
    pub pending_triggers: Vec<PendingTrigger>,
    /// Whether the last state check (CR 704.3) performed any SBA or put any trigger on the
    /// stack. Read by the cleanup step (CR 514.3a).
    pub last_check_acted: bool,
    /// Memoized layer view (CR 613), keyed by `generation`. Derived; never serialized.
    #[serde(skip)]
    pub(crate) layer_cache: crate::layers::LayerCache,
    /// D-612. The immutable game catalog can supply state triggers.
    /// Derived once per game or load, never part of a snapshot or hash.
    #[serde(skip)]
    pub(crate) has_state_triggers: core::cell::OnceCell<bool>,
    /// D-1662. Like the state-trigger cache, this is a catalog property.
    #[serde(skip)]
    pub(crate) has_control_triggers: core::cell::OnceCell<bool>,
    /// D-1720. The catalog can supply a continuous hand reveal.
    #[serde(skip)]
    pub(crate) has_hand_reveal: core::cell::OnceCell<bool>,
    /// D-2112. A catalog property, like the hand reveal cache.
    #[serde(skip)]
    pub(crate) has_attachment_protection: core::cell::OnceCell<bool>,
    /// CR 702.16p. Qualifying attachments when each grant began.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) protected_attachments: BTreeMap<ObjectId, Vec<ObjectId>>,
    /// D-1727. A loss trigger may need the attack history even
    /// when its source was absent at declaration.
    #[serde(skip)]
    pub(crate) tracks_attack_types: core::cell::OnceCell<bool>,
    /// D-2348. Derived only from the catalog, including currently absent sources.
    #[serde(skip)]
    pub(crate) tracks_last_combat: core::cell::OnceCell<bool>,
    /// D-2425. Physical cards with a face that checks this history.
    #[serde(skip)]
    pub(crate) combat_history_cards: core::cell::OnceCell<BTreeSet<card_model::CardDefId>>,
    #[serde(skip)]
    pub(crate) attack_power_history_cards: core::cell::OnceCell<BTreeSet<card_model::CardDefId>>,
    #[serde(skip)]
    pub(crate) bend_history_cards: core::cell::OnceCell<BTreeSet<card_model::CardDefId>>,
    #[serde(skip)]
    pub(crate) graveyard_history_cards: core::cell::OnceCell<BTreeSet<card_model::CardDefId>>,
    #[serde(skip)]
    pub(crate) tap_history_cards: core::cell::OnceCell<BTreeSet<card_model::CardDefId>>,
    #[serde(skip)]
    pub(crate) damage_history_cards: core::cell::OnceCell<BTreeSet<card_model::CardDefId>>,
    #[serde(skip)]
    pub(crate) creature_hit_history_cards: core::cell::OnceCell<BTreeSet<card_model::CardDefId>>,
    #[serde(skip)]
    pub(crate) lore_history_cards: core::cell::OnceCell<BTreeSet<card_model::CardDefId>>,
    #[serde(skip)]
    pub(crate) land_origin_cards: core::cell::OnceCell<BTreeSet<card_model::CardDefId>>,
    pub turn: TurnState,
    pub combat: Option<CombatState>,
    /// Explicit continuation stack (spec's `ResolutionFrame`s); last = top. Everything that
    /// can suspend for a decision lives here as plain data (D-002).
    pub frames: Vec<Frame>,
    /// The decision the engine is suspended on. `None` only before `start` or after game over.
    pub pending: Option<PendingDecision>,
    pub result: Option<GameResult>,
    /// Bumped by every performed action; future layer-cache key (spec §8.3).
    pub generation: u64,
    /// Rolling FNV-1a hash of every event emitted so far (D-007).
    pub log_hash: u64,
    pub event_count: u64,
    /// Number of responses accepted so far.
    pub decision_count: u64,
    /// Events emitted during the current `step` call. Always empty at a suspension point.
    #[serde(skip)]
    pub(crate) out: Vec<Event>,
    /// Abilities that work for a while on no object (CR 611.2): see [`Lasting`].
    #[serde(default)]
    pub lasting: Vec<crate::effects::Lasting>,
    /// Delayed triggered abilities waiting for their event (CR 603.7).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub delayed: Vec<crate::effects::Delayed>,
    /// The spells and abilities that left the stack while it wasn't empty, as they last
    /// were there (CR 608.2h): "copy that spell" once it has been countered. Forgotten
    /// when the stack is empty (nothing on it can refer to them any more).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_stack: Vec<(StackObject, Option<GameObject>)>,
    /// CR 606.3: one entry per loyalty activation this turn, including repeated sources
    /// (cleared as each turn begins; a permanent that changes zones is a new object).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loyalty_activated: Vec<ObjectId>,
    /// Every zone change of this turn (and of the setup before it), in order: what "creatures
    /// that died this turn" counts. Cleared as each turn begins. Written only by the actions
    /// that change zones. Never part of a view: what it names is what the players saw happen,
    /// and a client has its events.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zone_entries: Vec<ZoneEntry>,
    /// D-1523. Only the entry controller and identity of each
    /// creature are needed once the old turn's zone records expire.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) creatures_entered_last_turn: Vec<(PlayerId, ObjectId)>,
    /// How many times each ability of each object has resolved this turn ("if this is the
    /// second time this ability has resolved this turn"): the ability's source object and
    /// the ability, in the order they first resolved. Written when a resolution begins
    /// (`GameAction::NoteResolved`), cleared as each turn begins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resolved_this_turn: Vec<ResolvedTimes>,
    /// D-112: the abilities "this ability triggers only once each turn" that have triggered
    /// this turn — the object and the ability (a new object after a zone change, CR 400.7).
    /// Written as such an ability triggers (`GameAction::NoteTriggered`), cleared as each
    /// turn begins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggered_this_turn: Vec<(ObjectId, card_model::AbilityId)>,
    /// CR 603.2h. Accepted actions, distinguished by source,
    /// printed ability and the player who made the choice.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions_taken_this_turn: Vec<(ObjectId, card_model::AbilityId, PlayerId)>,
    /// D-337. Modes announced for a particular instance of an ability.
    /// Copies of the ability keep their modes and never add another choice.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub modes_this_turn: BTreeSet<(ObjectId, card_model::AbilityId, u8)>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub modes_this_game: BTreeSet<(ObjectId, card_model::AbilityId, u8)>,
    /// D-153: a permanent has received this kind of counter this turn, even
    /// if all have since been removed or there was no watching ability yet.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub counters_placed_this_turn: BTreeSet<(ObjectId, CounterKind)>,
    #[serde(default, skip_serializing_if = "CombatDamageTypes::is_empty")]
    pub combat_damage_types_this_turn: CombatDamageTypes,
    /// D-1836. Catalog-declared names only. Recipients persist across
    /// turns and changes of control, even before an ability is gained.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) named_combat_damage: BTreeMap<String, BTreeSet<PlayerId>>,
    /// CR 603.6c, 702.185c. A nonland permanent left or a spell was warped.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub void_this_turn: bool,
    /// CR 702.141, 508.1d. Attack one of the assigned opponents if
    /// able in each declare attackers step of this turn.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub attack_this_turn: BTreeMap<ObjectId, Vec<PlayerId>>,
    /// D-688. A pair may have multiple independent requirements.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub block_requirements: Vec<BlockRequirement>,
    /// D-119 (CR 602.5b): how many times each limited activated ability ("activate only once
    /// each turn") of each object has been activated this turn — the object (a new object
    /// after a zone change, CR 400.7) and the ability as written on its card (CR 602.5c).
    /// Only abilities with a limit are counted. Written as an activation completes
    /// (`GameAction::NoteActivated`), cleared as each turn begins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub activated_this_turn: Vec<ResolvedTimes>,
    /// D-412, D-517. Which once-per-turn casting prices
    /// and play allowances on these objects have been used.
    #[serde(
        default,
        rename = "graveyard_plays",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub used_play_rules: Vec<(ObjectId, card_model::AbilityId)>,
    /// D-119: the same for abilities limited for the whole game ("activate only once"):
    /// never cleared.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub activated_this_game: Vec<ResolvedTimes>,
    /// CR 726.1–3. Only a player can hold the designation, never a card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monarch: Option<PlayerId>,
    /// CR 727.3. Independent of the dungeon each player owns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initiative: Option<PlayerId>,
    /// CR 608.2i. Who was monarch as this turn began.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monarch_at_turn_start: Option<PlayerId>,
    /// CR 732.1. Once set, the designation persists for the rest of the game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_of_day: Option<crate::turn::TimeOfDay>,
}

/// An ability of an object and how often it has resolved (or, for
/// [`GameState::activated_this_turn`], been activated) this turn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedTimes {
    pub source: ObjectId,
    pub ability: card_model::AbilityId,
    pub times: u32,
}

/// An object that came into a zone: see [`GameState::zone_entries`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneEntry {
    /// The object it was (`None`: it was created in `to`).
    pub old: Option<ObjectId>,
    /// The object it became.
    pub new: ObjectId,
    pub from: Option<crate::zones::Zone>,
    pub to: crate::zones::Zone,
    /// As it last existed before the move, or — entering the battlefield — as it entered
    /// (CR 603.6a, 608.2h): what its filters ("creature", "you control") are judged on.
    pub lki: crate::triggers::Lki,
}

impl GameState {
    /// CR 506.4c, 508.7, 608.2h. A surviving creature needs a live
    /// attack. A departed one must have still been attacking a player
    /// or permanent when it left. The destination may have changed.
    pub(crate) fn attack_destination(&self, attacker: ObjectId) -> Option<AttackDestination> {
        let combat = self.combat.as_ref()?;
        if self.objects.contains_key(&attacker) {
            return combat
                .attackers
                .iter()
                .find(|a| a.attacker == attacker && a.has_destination(self))
                .map(AttackInfo::destination);
        }
        let d = combat
            .declared
            .iter()
            .find(|d| d.attacker == attacker && d.left_attacking)?;
        Some(
            d.last_destination
                .unwrap_or_else(|| d.inferred_destination()),
        )
    }

    pub(crate) fn attacked_player(&self, attacker: ObjectId) -> Option<PlayerId> {
        match self.attack_destination(attacker)? {
            AttackDestination::Player(p) if self.in_game(p) => Some(p),
            _ => None,
        }
    }

    pub(crate) fn took_combat_damage_since_last_turn(&self, you: PlayerId) -> bool {
        self.player(you).took_combat_damage_this_turn
            || self.turn.combat_damage_since_last_turn.contains(&you)
    }

    pub(crate) fn needs_combat_damage_since_last_turn(&self) -> bool {
        use card_model::{AbilityDef, Condition};
        self.has_history_watcher(&self.combat_history_cards, |ability| {
            matches!(
                ability,
                AbilityDef::Triggered {
                    intervening_if: Some(Condition::NoCombatDamageSinceLastTurn),
                    ..
                }
            )
        })
    }

    pub(crate) fn needs_graveyard_departures(&self) -> bool {
        use card_model::{AbilityDef, Condition};
        self.has_history_watcher(&self.graveyard_history_cards, |ability| {
            matches!(
                ability,
                AbilityDef::Triggered {
                    intervening_if: Some(Condition::GraveyardDepartures { .. }),
                    ..
                } | AbilityDef::Activated {
                    only_if: Some(Condition::GraveyardDepartures { .. }),
                    ..
                }
            )
        })
    }

    pub(crate) fn needs_bend_history(&self) -> bool {
        self.has_history_watcher(&self.bend_history_cards, |ability| {
            matches!(ability, card_model::AbilityDef::Triggered { when, .. }
                if when.events().iter().any(|t| matches!(t,card_model::Trigger::YouBend)))
        })
    }

    /// A damaged object can copy the watcher later this turn. Look
    /// for physical cards in any zone before deciding to omit totals.
    pub(crate) fn needs_damage_by_controller(&self) -> bool {
        use card_model::{AbilityDef, Amount, Body, Effect, Mode};
        self.has_history_watcher(&self.damage_history_cards, |ability| {
            matches!(ability, AbilityDef::Triggered {
                body: Body::Effect(Mode {effect: Effect::Draw { amount: Amount::PerPlayer(inner), .. },..}), ..
            } if **inner == Amount::SourceDamageByYouThisTurn)
        })
    }

    /// CR 305.1–4. Both special actions and plays during resolution
    /// consume a land play before the resulting move is processed.
    pub(crate) fn record_land_play(&mut self, player: PlayerId, card: ObjectId) {
        let land = self.object(card);
        let outside = land.zone.matches_origin(
            land.owner == player,
            card_model::CastOrigin::OutsideYourHand,
        ) && self.has_history_watcher(&self.land_origin_cards, |ability| {
            matches!(
                ability,
                card_model::AbilityDef::Triggered {
                    intervening_if: Some(card_model::Condition::PlayedOutsideHandThisTurn),
                    ..
                }
            )
        });
        let seat = self.player_mut(player);
        seat.lands_played_this_turn += 1;
        seat.played_land_outside_hand |= outside;
    }

    /// D-2277. The dealer can gain the ability later this turn.
    pub(crate) fn needs_creature_hits(&self) -> bool {
        self.has_history_watcher(&self.creature_hit_history_cards, |ability| {
            matches!(
                ability,
                card_model::AbilityDef::Triggered {
                    intervening_if: Some(card_model::Condition::SourceDamagedAnotherCreature),
                    ..
                }
            )
        })
    }

    pub(crate) fn needs_attack_power_history(&self) -> bool {
        self.has_history_watcher(&self.attack_power_history_cards, |ability|{
            matches!(ability,card_model::AbilityDef::Triggered{when,..} if when.events().iter().any(|event|
                matches!(event,card_model::Trigger::PlayerAttacksWhen{check,..}
                    if matches!(check.as_ref(),card_model::AttackCheck::FirstWithTotalPower{..}))))
        })
    }

    pub(crate) fn needs_tap_actor(&self) -> bool {
        self.has_history_watcher(&self.tap_history_cards, |ability| {
            matches!(ability, card_model::AbilityDef::Triggered { when, .. }
                if when.events().iter().any(|t| matches!(t,card_model::Trigger::YouTapOpponentCreature {..})))
        })
    }

    /// CR 715.3a,c. Check the whole deck, including grants. A
    /// permanent can gain the chapter after the placement.
    pub(crate) fn tracks_lore_placements(&self) -> bool {
        self.has_history_watcher(&self.lore_history_cards, |ability| {
            matches!(
                ability,
                card_model::AbilityDef::PlayerRule {
                    only_if: Some(card_model::Condition::PutLoreOnSourceThisTurn),
                    ..
                }
            )
        })
    }

    /// D-2425. Inspect every face once. A source still in the library
    /// may enter later in this interval. An unused catalog definition
    /// alone must not change which games serialize the history.
    fn has_history_watcher(
        &self,
        cache: &core::cell::OnceCell<BTreeSet<card_model::CardDefId>>,
        watches: fn(&card_model::AbilityDef) -> bool,
    ) -> bool {
        use card_model::CardDefId;
        let ids = cache.get_or_init(|| {
            self.catalog
                .defs
                .iter()
                .enumerate()
                .filter(|(_, def)| def.abilities.iter().chain(&def.granted).any(watches))
                .map(|(index, _)| self.catalog.card_of(CardDefId(index as u32)))
                .collect()
        });
        !ids.is_empty()
            && self.objects.values().any(|o| {
                ids.contains(&o.card)
                    || o.merged.iter().any(|part| ids.contains(&part.card))
                    || o.copy
                        .as_ref()
                        .is_some_and(|c| ids.contains(&self.catalog.card_of(c.card)))
            })
    }

    pub(crate) fn another_creature_entered_last_turn(
        &self,
        you: PlayerId,
        source: ObjectId,
    ) -> bool {
        self.creatures_entered_last_turn
            .iter()
            .any(|&(p, id)| p == you && id != source)
    }

    /// CR 701.37b. Zero is a valid value of a monstrous permanent's X.
    pub(crate) fn is_monstrous(&self, source: ObjectId) -> bool {
        self.objects
            .get(&source)
            .is_some_and(|o| o.monstrosity.is_some())
    }

    /// CR 122.6. This history includes departed objects. Its keys
    /// are ordered by object then kind, beginning with PlusOne.
    pub(crate) fn received_counter_this_turn(&self, object: ObjectId) -> bool {
        self.counters_placed_this_turn
            .range((object, CounterKind::PlusOne)..)
            .next()
            .is_some_and(|&(id, _)| id == object)
    }

    pub fn object(&self, id: ObjectId) -> &GameObject {
        self.objects
            .get(&id)
            .unwrap_or_else(|| panic!("no object {id:?}"))
    }

    pub(crate) fn prepared_source(&self, spell: ObjectId) -> Option<ObjectId> {
        self.prepared
            .iter()
            .find_map(|(&id, copy)| (*copy == Some(spell)).then_some(id))
    }

    pub(crate) fn object_mut(&mut self, id: ObjectId) -> &mut GameObject {
        self.objects
            .get_mut(&id)
            .unwrap_or_else(|| panic!("no object {id:?}"))
    }

    /// The catalog entry of the face of `id` that is up (CR 712.6): the card's own entry
    /// unless a back face is up on the stack or battlefield.
    pub fn face_card(&self, id: ObjectId) -> card_model::CardDefId {
        let o = self.object(id);
        self.catalog.face(o.visible_card(), o.face)
    }

    /// Printed card data of the face that is up. Engine code must not use this for objects
    /// on the battlefield or stack; use `layers::chars` (CLAUDE.md invariant 3).
    pub fn card_def(&self, id: ObjectId) -> &CardDef {
        self.catalog.get(self.face_card(id))
    }

    /// CR 400.7, 607.2a. A zone change creates a new object without
    /// the link. Only one printed pair per definition is supported.
    pub(crate) fn linked_exile(
        &self,
        source: ObjectId,
        printed: card_model::CardDefId,
    ) -> impl Iterator<Item = ObjectId> + '_ {
        self.zones.exile.iter().copied().filter(move |&id| {
            matches!(self.object(id).special_exile,
                Some(crate::objects::SpecialExile::Linked{source:s,ability})
                if s==source && self.catalog.printed_text(ability.card)==self.catalog.printed_text(printed) && !ability.granted)
        })
    }

    /// CR 702.95b–e. A creature can have at most one partner.
    pub fn paired_with(&self, id: ObjectId) -> Option<ObjectId> {
        self.pairs.iter().find_map(|&(_, [a, b])| {
            if a == id {
                Some(b)
            } else if b == id {
                Some(a)
            } else {
                None
            }
        })
    }

    pub(crate) fn can_pair(&self, player: PlayerId, id: ObjectId) -> bool {
        if self.paired_with(id).is_some()
            || !self
                .objects
                .get(&id)
                .is_some_and(|o| o.zone == Zone::Battlefield)
        {
            return false;
        }
        let c = crate::layers::chars(self, id);
        c.controller == player && c.is(card_model::CardType::Creature)
    }

    pub fn ring_bearer(&self, p: PlayerId) -> Option<ObjectId> {
        self.player(p).ring?.bearer.filter(|id| {
            self.objects
                .get(id)
                .is_some_and(|o| o.zone == Zone::Battlefield)
        })
    }

    pub fn player(&self, p: PlayerId) -> &PlayerState {
        &self.players[p.index()]
    }

    /// CR 700.14. Completed casts keep their own payment even when
    /// the spell has left the stack. Include a spell currently paying
    /// other costs until its cast is recorded (CR 601.2h–i).
    pub fn mana_spent_on_spells_this_turn(&self, p: PlayerId) -> u32 {
        let earlier = self
            .player(p)
            .cast_this_turn
            .iter()
            .map(|cast| cast.chars.spent_to_cast.total());
        let pending = self.frames.iter().filter_map(|frame| {
            let Frame::Cast(cast) = frame else {
                return None;
            };
            if cast.player != p || !matches!(cast.source, crate::frames::CastSource::Card(_)) {
                return None;
            }
            self.objects
                .get(&cast.object?)
                .map(|spell| spell.spent_to_cast.total())
        });
        earlier.chain(pending).fold(0, u32::saturating_add)
    }

    pub(crate) fn player_mut(&mut self, p: PlayerId) -> &mut PlayerState {
        &mut self.players[p.index()]
    }

    pub fn num_players(&self) -> usize {
        self.players.len()
    }

    pub fn in_game(&self, p: PlayerId) -> bool {
        !self.players[p.index()].has_lost
    }

    /// Is the object `id` still there to be looked at as it is — it exists and isn't a
    /// phased-out permanent, which is treated as though it doesn't exist (CR 702.26b)? Where
    /// it isn't, its last known information is what counts (CR 608.2h, 113.7a; D-108).
    pub fn still_there(&self, id: ObjectId) -> bool {
        self.objects
            .get(&id)
            .is_some_and(|o| o.zone != Zone::PhasedOut)
    }

    /// CR 800.4j. When the player whose turn it is has left the
    /// game, the remaining turn has no active player. Neither "your
    /// turn" nor "an opponent's turn" is true for a remaining player.
    pub(crate) fn active_turn_of(&self, controller: PlayerId, yours: bool) -> bool {
        self.in_game(self.turn.active) && (self.turn.active == controller) == yours
    }

    /// CR 800.4i. The hand size of a specific player can still be
    /// needed after their objects have left the game.
    pub(crate) fn current_or_last_hand_size(&self, player: PlayerId) -> u32 {
        self.player(player).last_counts.map_or_else(
            || self.zones.hands[player.index()].len() as u32,
            |counts| counts.hand,
        )
    }

    /// CR 800.4i. Compare a named player using last known
    /// information if needed. Others are still in the game.
    pub(crate) fn player_most(&self, player: PlayerId, what: card_model::PlayerMeasure) -> bool {
        use card_model::PlayerMeasure;
        let value = |p: &PlayerState| match what {
            PlayerMeasure::Life => i64::from(p.life),
            PlayerMeasure::HandSize => i64::from(self.current_or_last_hand_size(p.id)),
            PlayerMeasure::Lands => i64::from(
                p.last_counts
                    .map_or_else(|| PlayerCounts::lands(self, p.id), |c| c.lands),
            ),
        };
        let named = value(self.player(player));
        self.players
            .iter()
            .filter(|p| !p.has_lost && p.id != player)
            .all(|p| named > value(p))
    }

    pub(crate) fn began_multiplayer(&self) -> bool {
        self.turn
            .restarted_players
            .map_or_else(|| self.config.is_multiplayer(), |n| n > 2)
    }

    pub fn players_in_game(&self) -> usize {
        self.players.iter().filter(|p| !p.has_lost).count()
    }

    /// Next player in turn order (clockwise = ascending seat) who is still in the game.
    pub fn next_in_turn_order(&self, p: PlayerId) -> PlayerId {
        let n = self.num_players();
        for k in 1..=n {
            let q = PlayerId(((p.index() + k) % n) as u8);
            if self.in_game(q) {
                return q;
            }
        }
        p
    }

    /// Players in turn order starting from `first`, skipping players who left.
    pub fn turn_order_from(&self, first: PlayerId) -> Vec<PlayerId> {
        let n = self.num_players();
        (0..n)
            .map(|k| PlayerId(((first.index() + k) % n) as u8))
            .filter(|q| self.in_game(*q))
            .collect()
    }

    /// CR 101.4 (2026-11-06): active player, then nonactive players in turn order. If the
    /// active player has left the game (CR 800.4j) the order starts with the next player.
    pub fn apnap_order(&self) -> Vec<PlayerId> {
        self.turn_order_from(self.turn.active)
    }

    /// Who receives priority when "the active player" would (CR 117.3a–b): the active
    /// player, or — if they have left the game during their turn — the next player in turn
    /// order (CR 800.4j (2026-11-06)).
    pub fn first_priority_player(&self) -> PlayerId {
        let ap = self.turn.active;
        if self.in_game(ap) {
            ap
        } else {
            self.next_in_turn_order(ap)
        }
    }

    /// CR 903.3: is this object a commander (its card is)?
    pub fn is_commander(&self, id: ObjectId) -> bool {
        self.commander_instance(id).is_some()
    }

    /// CR 903.3b–c. Identify the physical commander, including
    /// when another card or a token is on top.
    pub(crate) fn commander_instance(&self, id: ObjectId) -> Option<CardInstanceId> {
        let object = self.objects.get(&id)?;
        self.commanders
            .iter()
            .map(|(_, c)| *c)
            .find(|c| object.represents(*c))
    }

    /// CR 103.6b. Each opening reveal creates one delayed trigger.
    /// Other opening actions can move the card out of the hand.
    pub(crate) fn opening_reveals(&self) -> impl Iterator<Item = ObjectId> + '_ {
        let waiting = if self.turn.turn_number == 0 {
            self.delayed.as_slice()
        } else {
            &[]
        };
        waiting.iter().filter_map(|d| {
            let source = self.objects.get(&d.source)?;
            if source.zone != crate::zones::Zone::Hand {
                return None;
            }
            let card = self.catalog.get(d.source_card);
            card.abilities
                .iter()
                .any(|a| {
                    matches!(a,card_model::AbilityDef::RevealOpening{trigger}
                    if d.ability==card_model::AbilityId::granted(d.source_card,*trigger))
                })
                .then_some(d.source)
        })
    }

    /// CR 702.94b. An ordering decision can suspend putting
    /// abilities on the stack, including a miracle trigger.
    pub(crate) fn pending_miracles(&self) -> impl Iterator<Item = ObjectId> + '_ {
        self.pending_triggers
            .iter()
            .chain(
                self.frames
                    .iter()
                    .filter_map(|f| match f {
                        crate::frames::Frame::PutTriggers(p) => {
                            Some(p.holding.iter().chain(&p.asking).chain(&p.ready))
                        }
                        _ => None,
                    })
                    .flatten(),
            )
            .filter_map(|t| {
                (t.ability.granted
                    && self
                        .objects
                        .get(&t.source)
                        .is_some_and(|o| o.zone == crate::zones::Zone::Hand)
                    && matches!(
                        self.catalog.ability(t.ability),
                        card_model::AbilityDef::Triggered {
                            when: card_model::Trigger::Miracle,
                            ..
                        }
                    ))
                .then_some(t.source)
            })
    }

    pub(crate) fn revealed_in_hand(&self, id: ObjectId) -> bool {
        self.stack
            .iter()
            .any(|so| so.revealed_cards().any(|c| c == id))
            || self.pending_miracles().any(|card| card == id)
            || self.opening_reveals().any(|card| card == id)
            || self.objects.get(&id).is_some_and(|obj| {
                obj.zone == crate::zones::Zone::Hand
                    && crate::players::revealed_hands(self) & (1u8 << obj.owner.0) != 0
            })
    }

    pub fn stack_object(&self, id: ObjectId) -> Option<&StackObject> {
        self.stack.iter().find(|s| s.id == id)
    }

    /// CR 608.2h. For an instruction that refers to a particular
    /// spell or ability, never to legalize a departed target.
    pub(crate) fn stack_with_lki(
        &self,
        id: ObjectId,
    ) -> Option<(&StackObject, Option<&GameObject>)> {
        self.stack_object(id)
            .map(|s| (s, self.objects.get(&id)))
            .or_else(|| {
                self.left_stack
                    .iter()
                    .rev()
                    .find(|(so, _)| so.id == id)
                    .map(|(s, o)| (s, o.as_ref()))
            })
    }

    /// CR 608.2i, 800.4i. Use the controller at the damage
    /// event, even after a departure or a change of control.
    pub(crate) fn opponent_permanent_excess(&self, p: PlayerId) -> bool {
        self.players
            .iter()
            .any(|q| q.id != p && q.creature_or_walker_dealt_excess_this_turn)
    }

    /// D-460, CR 800.4i. A player who left can still have cast
    /// spells. Never pool the histories of different opponents.
    pub(crate) fn opponent_cast_at_least(&self, p: PlayerId, n: u32) -> bool {
        self.players
            .iter()
            .any(|q| q.id != p && q.cast_this_turn.len() >= n as usize)
    }

    /// CR 800.4i. Include past actions by opponents who have since left.
    pub(crate) fn opponent_searched_library_this_turn(&self, p: PlayerId) -> bool {
        self.players
            .iter()
            .any(|q| q.id != p && q.searched_own_library_this_turn)
    }

    pub fn opponents(&self, p: PlayerId) -> Vec<PlayerId> {
        self.turn_order_from(p)
            .into_iter()
            .filter(|q| *q != p)
            .collect()
    }

    pub fn is_over(&self) -> bool {
        self.result.is_some()
    }

    /// Stable hash of the entire serialized state (D-007).
    pub fn state_hash(&self) -> u64 {
        stable_hash(self)
    }

    pub(crate) fn emit(&mut self, e: Event) {
        let mut h = StableHasher::resume(self.log_hash);
        h.update(&e);
        self.log_hash = h.finish();
        self.event_count += 1;
        self.out.push(e);
    }

    pub(crate) fn alloc_object_id(&mut self) -> ObjectId {
        assert!(
            self.next_object_id < ObjectId::NO_SOURCE.0,
            "object id overflow"
        );
        let id = ObjectId(self.next_object_id);
        self.next_object_id += 1;
        id
    }

    pub(crate) fn alloc_timestamp(&mut self) -> crate::ids::Timestamp {
        let t = crate::ids::Timestamp(self.next_timestamp);
        self.next_timestamp += 1;
        t
    }

    /// Structural invariants (spec §10.4): every object is in exactly one zone list, that
    /// list matches its `zone`/`owner`, and no zone lists a missing object.
    pub fn check_invariants(&self) -> Result<(), String> {
        for source in &self.harnessed {
            if !self
                .objects
                .get(source)
                .is_some_and(|o| matches!(o.zone, Zone::Battlefield | Zone::PhasedOut))
            {
                return Err(format!(
                    "harnessed {source:?} is missing or no longer a permanent"
                ));
            }
        }
        for (&source, copy) in &self.prepared {
            if !self
                .objects
                .get(&source)
                .is_some_and(|o| matches!(o.zone, Zone::Battlefield | Zone::PhasedOut))
            {
                return Err(format!(
                    "prepared {source:?} is missing or no longer a permanent"
                ));
            }
            if let Some(spell) = copy
                && (!self
                    .objects
                    .get(spell)
                    .is_some_and(|o| o.spell_copy && matches!(o.zone, Zone::Exile | Zone::Stack))
                    || self.prepared_source(*spell) != Some(source))
            {
                return Err(format!("invalid prepare copy {spell:?} for {source:?}"));
            }
        }
        let mut seen: BTreeMap<ObjectId, Zone> = BTreeMap::new();
        for (zone, owner, list) in self.zones.all_lists() {
            for id in list {
                if let Some(prev) = seen.insert(*id, zone) {
                    return Err(format!("{id:?} listed in {prev:?} and {zone:?}"));
                }
                let Some(obj) = self.objects.get(id) else {
                    return Err(format!("{id:?} in {zone:?} has no object"));
                };
                if obj.zone != zone {
                    return Err(format!(
                        "{id:?} listed in {zone:?} but obj.zone={:?}",
                        obj.zone
                    ));
                }
                if let Some(o) = owner
                    && obj.owner != o
                {
                    return Err(format!(
                        "{id:?} in {o:?}'s {zone:?} but owned by {:?}",
                        obj.owner
                    ));
                }
            }
        }
        for so in &self.stack {
            match so.kind {
                StackKind::Spell => {
                    let Some(obj) = self.objects.get(&so.id) else {
                        return Err(format!("stack spell {:?} has no object", so.id));
                    };
                    if obj.zone != Zone::Stack {
                        return Err(format!("stack spell {:?} has zone {:?}", so.id, obj.zone));
                    }
                    if seen.insert(so.id, Zone::Stack).is_some() {
                        return Err(format!("{:?} listed twice", so.id));
                    }
                }
                StackKind::Ability { .. } => {
                    if self.objects.contains_key(&so.id) {
                        return Err(format!("stack ability {:?} is also a card object", so.id));
                    }
                }
            }
        }
        if seen.len() != self.objects.len() {
            return Err(format!(
                "{} objects but {} listed in zones",
                self.objects.len(),
                seen.len()
            ));
        }
        if !self.out.is_empty() && self.pending.is_some() {
            return Err("undrained events at a suspension point".into());
        }
        // D-110: noted rider units are units of the pool; no empty entries.
        for pl in &self.players {
            if pl
                .restricted_mana
                .iter()
                .chain(&pl.rider_mana)
                .any(|r| r.amount == 0)
                || pl
                    .origin_mana
                    .iter()
                    .any(|r| r.amount == 0 || r.origin.is_empty())
            {
                return Err(format!("{:?} has an empty carried-mana entry", pl.id));
            }
            for t in crate::mana::ManaType::ALL {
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
                if noted > pl.mana_pool.amounts[t.index()] {
                    return Err(format!(
                        "{:?}: {noted} noted {t:?} units but {} in the pool",
                        pl.id,
                        pl.mana_pool.amounts[t.index()]
                    ));
                }
            }
        }
        // CR 731.2. A component can't simultaneously be an independent
        // object, a member of another permanent, or present twice.
        if self.objects.values().any(|o| !o.merged.is_empty()) {
            let mut instances = BTreeSet::new();
            for o in self.objects.values() {
                if !o.merged.is_empty()
                    && (!matches!(o.zone, Zone::Battlefield | Zone::PhasedOut) || o.spell_copy)
                {
                    return Err(format!("merged object outside play {:?}", o.id));
                }
                let top = crate::objects::MergedPart::of(o);
                for part in core::iter::once(&top).chain(&o.merged) {
                    if !instances.insert(part.instance)
                        || part.meld.is_some_and(|m| !instances.insert(m.instance))
                    {
                        return Err(format!("duplicate merged component {:?}", part.instance));
                    }
                }
            }
        }
        // CR 702.26 (D-108): a phased-out permanent, and only one, is phased out; it is in no
        // combat; nothing on the battlefield is attached to it; what phased out indirectly is
        // attached to something phased out.
        for o in self.objects.values() {
            if let Some(part) = o.meld {
                let first = self.catalog.get(o.card);
                let second = self.catalog.get(part.card);
                if !matches!(o.zone, Zone::Battlefield | Zone::PhasedOut)
                    || o.is_token
                    || o.spell_copy
                    || o.face_down.is_some()
                    || o.face != 1
                    || first.layout != card_model::Layout::Meld
                    || second.layout != card_model::Layout::Meld
                    || first.meld_partner.as_ref() != Some(&second.name)
                    || second.meld_partner.as_ref() != Some(&first.name)
                    || self.objects.contains_key(&part.former)
                    || self.objects.values().any(|card| {
                        card.card_instance == part.instance
                            || (card.id != o.id
                                && card.meld.is_some_and(|m| m.instance == part.instance))
                    })
                {
                    return Err(format!("invalid melded permanent {:?}", o.id));
                }
            } else if o.face != 0 && self.catalog.get(o.card).layout == card_model::Layout::Meld {
                return Err(format!("unpaired meld face {:?}", o.id));
            }
            if (o.zone == Zone::PhasedOut) != o.phased.is_some() {
                return Err(format!(
                    "{:?} in {:?} with phased {:?}",
                    o.id, o.zone, o.phased
                ));
            }
            if o.zone == Zone::Battlefield
                && let Some(host) = o.attached_to
                && self
                    .objects
                    .get(&host)
                    .is_some_and(|h| h.zone == Zone::PhasedOut)
            {
                return Err(format!("{:?} is attached to phased-out {host:?}", o.id));
            }
            // (One whose permanent left the game with its owner stays phased out: it phases
            // in only with that permanent, CR 702.26g.)
            if o.phased.is_some_and(|p| p.indirectly)
                && o.attached_to
                    .and_then(|h| self.objects.get(&h))
                    .is_none_or(|h| h.zone != Zone::PhasedOut)
                && o.attached_to.is_none_or(|h| self.objects.contains_key(&h))
            {
                return Err(format!("{:?} phased out indirectly with nothing", o.id));
            }
        }
        if let Some(c) = &self.combat {
            for a in &c.attackers {
                // (A planeswalker attacked may have phased out: 506.4c.)
                let ids = core::iter::once(a.attacker).chain(a.blockers.iter().copied());
                for id in ids {
                    if self
                        .objects
                        .get(&id)
                        .is_some_and(|o| o.zone == Zone::PhasedOut)
                    {
                        return Err(format!("phased-out {id:?} is in combat"));
                    }
                }
            }
        }
        Ok(())
    }
}
