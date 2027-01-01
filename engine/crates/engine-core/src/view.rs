//! `PlayerView`: a redacted, per-seat projection of the game (spec §5, D-092). Agents (AI and
//! UI) only ever see this, never `GameState` (CLAUDE.md invariant 6). For a player,
//! opponents' hands and all libraries are counts only; a spectator sees public information
//! only; `Seat::Everyone` (replays) sees everything.

use crate::client::Seat;
use crate::decision::{OptionDesc, PendingDecision};
use crate::frames::Frame;
use crate::ids::CardInstanceId;
use crate::ids::{ObjectId, PlayerId};
use crate::layers::chars;
use crate::mana::ManaPool;
use crate::stack::{StackKind, Target};
use crate::state::{CombatState, GameResult, GameState};
use crate::turn::Step;
use crate::zones::Zone;
use alloc::string::String;
use alloc::vec::Vec;
use card_model::{CardType, CounterKind, Keyword};
use serde::{Deserialize, Serialize};

/// CR 731.2, 708.5. Visible information for one merged component.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComponentView {
    pub card: card_model::CardDefId,
    pub face: u8,
    pub is_token: bool,
    pub is_commander: bool,
    pub face_down: Option<card_model::FaceDown>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underneath: Option<card_model::CardDefId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ObjectView {
    /// All components, top first, only for a merged permanent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<ComponentView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub special_exile: Option<crate::objects::SpecialExile>,
    /// CR 723.3. Public designation, including during cost payment.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub prepared: bool,
    /// CR 701.64. Public designation, never a copiable value.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub harnessed: bool,
    /// CR 723.3c. Identify which permanent gives access to this copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepared_by: Option<ObjectId>,
    /// CR 708.6. Public reason, separate from the nameless characteristics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_down: Option<card_model::FaceDown>,
    /// CR 708.5, 708.9. Inspect this card only if the seat may see it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underneath: Option<card_model::CardDefId>,
    pub id: ObjectId,
    /// The card's definition (public card text; the AI reads it from the catalog).
    pub card: card_model::CardDefId,
    pub name: String,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub card_types: Vec<CardType>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    /// CR 510.1a. When present, use this amount in place of
    /// power to assign combat damage, before replacement effects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub combat_damage_override: Option<u32>,
    /// CR 509.1b. Additional restrictions on how many creatures
    /// can block this one. The defending player resolves "all".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocker_limits: Vec<card_model::BlockerLimit>,
    /// CR 701.43a. Players whose next untap step this object misses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exerted_by: Vec<PlayerId>,
    pub tapped: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub tapped_this_turn: bool,
    /// D-1773. Controllers of spells and abilities that targeted this permanent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targeted_by_this_turn: Vec<PlayerId>,
    pub damage_marked: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage_history: Option<alloc::boxed::Box<crate::objects::DamageHistory>>,
    #[serde(default, skip_serializing_if = "crate::layers::Declarations::empty")]
    pub declarations: crate::layers::Declarations,
    pub summoning_sick: bool,
    /// CR 702.30a: control acquired since that controller's last upkeep.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub new_since_upkeep: bool,
    pub keywords: Vec<Keyword>,
    pub mana_value: u32,
    /// D-887. Life added to every current mana activation of this object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_life_tax: Option<core::num::NonZeroU32>,
    /// CR 601.2h. Public colors and quantities actually spent to cast.
    #[serde(default, skip_serializing_if = "ManaPool::is_empty")]
    pub spent_to_cast: ManaPool,
    pub counters: Vec<(CounterKind, u32)>,
    /// A battlefield Class starts at one. A designated level stays
    /// visible even if this permanent changes type (CR 717.2b, d).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_level: Option<u8>,
    /// CR 709.5. Both halves remain visible to everyone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doors: Option<crate::rooms::Doors>,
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
    /// D-153: which kinds have been put on this permanent already this turn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counters_placed_this_turn: Vec<CounterKind>,
    /// CR 903.3: a commander (public information).
    pub is_commander: bool,
    pub card_instance: CardInstanceId,
    pub attached_to: Option<ObjectId>,
    /// CR 702.95. The other object in a current pair.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paired_with: Option<ObjectId>,
    /// CR 303.4b. A player host is distinct from a permanent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attached_player: Option<PlayerId>,
    /// CR 610.3: this card is in exile until this source leaves the battlefield.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exiled_until: Option<ObjectId>,
    /// CR 702.99. The permanent bearing this public card in exile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoded_on: Option<ObjectId>,
    /// CR 610.4. The public condition for a return from phasing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phased_until: Option<crate::objects::PhaseReturn>,
    /// Abilities it has that aren't printed on its card: given to it by other objects or
    /// effects (public: the text is the giving card's).
    #[serde(default)]
    pub granted: Vec<card_model::AbilityId>,
    /// CR 612.2–5. Current non-granted abilities on a permanent with
    /// edited text. An empty list means it has none of those abilities.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_text: Option<Vec<card_model::AbilityId>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed_words: Vec<card_model::TypeWord>,
    /// Which face of `card` is up (CR 712.6; 0 = the front face): its text and picture are
    /// those of `catalog.face(card, face)`. Players may look at both faces (CR 712.4).
    #[serde(default)]
    pub face: u8,
    /// What was chosen for it as it entered ("chosen type: Elf", CR 607.2d; public).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chosen: Vec<card_model::Chosen>,
    /// D-1140. Public mana types noted by the permanent's current abilities.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub noted_mana: Vec<(card_model::AbilityId, crate::mana::ManaType)>,
    /// CR 607.2d. Current public choices on this object.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_choices: Vec<crate::objects::LinkedValue>,
    /// CR 310.9. Only this player can defend the battle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protector: Option<PlayerId>,
    /// A copy (CR 707): `card` is then the card it copies (its picture and text), and
    /// this is the card or token it is itself ("Test Clone"). Public (CR 707.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printed: Option<card_model::CardDefId>,
    /// CR 514.2. The current copy effect lasts until end of turn.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub copy_until_cleanup: bool,
    /// CR 114: an emblem (in the command zone): its abilities are `granted` (written on
    /// `card`, the card whose effect made it); it has no other characteristics. Public.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub emblem: bool,
    /// CR 111.1: a token (a token copy of a card included). Public.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub token: bool,
    /// CR 701.15: players goading it by one-shot or continuous effects. Public.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub goaded: Vec<PlayerId>,
    /// CR 702.141. Must attack one of these players this turn if able.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attack_this_turn: Vec<PlayerId>,
    /// Its subtypes and colors as they are now (types a static ability adds, "creature cards
    /// you own are Elves", colors it sets: D-091), wherever the viewer sees it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtypes: Vec<String>,
    /// In addition to explicit subtypes, it has every creature type
    /// in CR 205.3m. This can hold without changeling, or vice versa.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub all_creature_types: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<card_model::Color>,
    /// CR 704.5k. For a world permanent, the number of public worlds (including
    /// phased-out ones) that acquired world before it. Equal for simultaneous
    /// acquisitions. Only the relative order is public, never the internal clock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub older_worlds: Option<u32>,
    /// CR 612.2. Only sparse edits not represented by the printed
    /// catalog. Use ability() to read either kind of definition.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edited_statics: Vec<(card_model::AbilityId, card_model::AbilityDef)>,
    /// CR 702.112b. This stays public even if the permanent loses its abilities.
    #[serde(default)]
    pub renowned: bool,
    /// CR 123.5. Each index refers to the owner's selected sheets.
    #[serde(default)]
    pub name_stickers: Vec<crate::stickers::NameSticker>,
    /// CR 508.1d. Requirements lasting for this combat alone.
    #[serde(default)]
    pub attack_this_combat: Vec<PlayerId>,
}

crate::hash::serialize_with_extensions!(ObjectView {
    fields: [
        components => !components.is_empty(), special_exile => special_exile.is_some(),
        prepared => *prepared, harnessed => *harnessed,
        prepared_by => prepared_by.is_some(), face_down => face_down.is_some(),
        underneath => underneath.is_some(), id, card, name, owner, controller,
        card_types, power, toughness,
        combat_damage_override => combat_damage_override.is_some(),
        blocker_limits => !blocker_limits.is_empty(),
        exerted_by => !exerted_by.is_empty(), tapped,
        tapped_this_turn => *tapped_this_turn,
        targeted_by_this_turn => !targeted_by_this_turn.is_empty(), damage_marked,
        damage_history => damage_history.is_some(),
        declarations => !crate::layers::Declarations::empty(declarations),
        summoning_sick, new_since_upkeep => *new_since_upkeep, keywords, mana_value,
        mana_life_tax => mana_life_tax.is_some(),
        spent_to_cast => !spent_to_cast.is_empty(), counters,
        class_level => class_level.is_some(), doors => doors.is_some(),
        solved => *solved, suspected => *suspected,
        monstrosity => monstrosity.is_some(), saddled => *saddled,
        mounts_saddled => !mounts_saddled.is_empty(),
        vehicles_crewed => !vehicles_crewed.is_empty(), next_adapt => *next_adapt,
        counters_placed_this_turn => !counters_placed_this_turn.is_empty(),
        is_commander, card_instance, attached_to, paired_with => paired_with.is_some(),
        attached_player => attached_player.is_some(),
        exiled_until => exiled_until.is_some(), encoded_on => encoded_on.is_some(),
        phased_until => phased_until.is_some(), granted,
        changed_text => changed_text.is_some(),
        changed_words => !changed_words.is_empty(), face, chosen => !chosen.is_empty(),
        noted_mana => !noted_mana.is_empty(),
        linked_choices => !linked_choices.is_empty(), protector => protector.is_some(),
        printed => printed.is_some(), copy_until_cleanup => *copy_until_cleanup,
        emblem => *emblem, token => *token, goaded => !goaded.is_empty(),
        attack_this_turn => !attack_this_turn.is_empty(),
        subtypes => !subtypes.is_empty(), all_creature_types => *all_creature_types,
        colors => !colors.is_empty(), older_worlds => older_worlds.is_some(),
        edited_statics => !edited_statics.is_empty(),
    ],
    added: [renowned => *renowned, attack_this_combat => !attack_this_combat.is_empty(),
        name_stickers => !name_stickers.is_empty()],
});

impl ObjectView {
    /// The definition visible on this object, including edited
    /// static filters and received rules text.
    pub fn ability<'a>(
        &'a self,
        catalog: &'a card_model::CardCatalog,
        id: card_model::AbilityId,
    ) -> &'a card_model::AbilityDef {
        self.edited_statics
            .iter()
            .find_map(|(a, def)| (*a == id).then_some(def))
            .unwrap_or_else(|| catalog.ability(id))
    }
}

/// CR 702.139. A publicly revealed card still outside the game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionInfo {
    pub owner: PlayerId,
    pub card: card_model::CardDefId,
    pub name: String,
}

/// A commander designation (CR 903.3): public for the whole game, wherever the card is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderInfo {
    pub owner: PlayerId,
    pub card_instance: CardInstanceId,
    pub card: card_model::CardDefId,
    pub name: String,
}

/// A spell or ability on the stack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackView {
    /// CR 708.6. Public reason, separate from the nameless characteristics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_down: Option<card_model::FaceDown>,
    /// CR 708.5, 708.9. Inspect this card only if the seat may see it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underneath: Option<card_model::CardDefId>,
    pub id: ObjectId,
    pub controller: PlayerId,
    /// The source of an activated or triggered ability. None for a spell
    /// or for an inherent ability without a source (CR 702.179d, 726.2).
    /// HIDDEN for a copied activation after the reveal has ended.
    pub ability_of: Option<ObjectId>,
    /// The spell's name, or the name of the ability's source card.
    pub name: String,
    /// The spell's card, the ability's source card, or a synthetic ID
    /// for a rule ability without a source.
    pub card: card_model::CardDefId,
    /// For abilities: the ability's text (of `card`, or of the card that gave it).
    pub ability: Option<card_model::AbilityId>,
    pub modes: Vec<u8>,
    pub x: u32,
    /// CR 601.2h. Public colors and quantities actually spent to cast.
    #[serde(default, skip_serializing_if = "ManaPool::is_empty")]
    pub spent_to_cast: ManaPool,
    /// D-728. Public payment choice for Phyrexian symbols.
    #[serde(default)]
    pub phyrexian_life: u32,
    pub targets: Vec<Target>,
    /// D-292. Printed mode and slot of each actual target when an
    /// earlier optional group was skipped, both zero based.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub target_slots: Vec<(u8, usize)>,
    /// CR 601.2d: announced shares in the same order as targets. Empty
    /// without a division, zero on slots outside the divided groups.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shares: Vec<u32>,
    /// The face of the spell's card that is up (CR 712.8): `catalog.face(card, face)`.
    #[serde(default)]
    pub face: u8,
    /// The public object this spell or ability refers to, such as a
    /// permanent chosen for a cost or the spell a ward trigger would counter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<ObjectId>,
    /// D-1087. Only members of this public attack group which
    /// are still on the battlefield. These are not targets.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attackers: Vec<ObjectId>,
    /// CR 106.6, 611.2. Mana or the next-spell effect protects this spell.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub uncounterable: bool,
    /// D-164: the public characteristics of the permanents sacrificed
    /// to pay for this spell or ability, including any effects on them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sacrifices: Vec<crate::layers::Characteristics>,
    /// An optional additional cost chosen for this spell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optional: Option<card_model::OptionalCostKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spliced: Vec<String>,
    /// CR 702.49c. A defender fixed as a cost was paid, not a target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ninjutsu_defender: Option<crate::events::DamageTarget>,
    /// CR 702.190b. The public defender fixed by the sneak payment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sneak_defender: Option<crate::events::DamageTarget>,
    /// Public identities of the creatures that convoked the spell.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub convokers: Vec<ObjectId>,
}

/// Floating mana that carries what the mana ability `ability` says about it (D-110).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarriedManaView {
    #[serde(default, skip_serializing_if = "crate::mana::ManaOrigin::is_empty")]
    pub origin: crate::mana::ManaOrigin,
    /// CR 500.5, 514.2. This unit stays in the pool across
    /// step and phase boundaries until cleanup.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub persistent: bool,
    pub mana: crate::mana::ManaType,
    pub amount: u32,
    pub ability: card_model::AbilityId,
    /// It can only be spent in certain ways (it is counted in `restricted_mana`).
    pub restricted: bool,
    /// What was chosen for its source as it made it ("of the chosen type", CR 607.2d).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chosen: Option<card_model::Chosen>,
    /// The source of the delayed ability it carries, if it carries one (CR 603.7e).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ObjectId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PlayerPublic {
    pub id: PlayerId,
    pub life: i32,
    /// The life really gained and lost this turn (public; CR 119.9): "gained 3 this turn".
    #[serde(default)]
    pub life_gained_this_turn: u32,
    #[serde(default)]
    pub life_lost_this_turn: u32,
    /// CR 500.7, 614.10. This player's actual turns, including extras.
    #[serde(default)]
    pub turns_started: u32,
    /// CR 601.2i, 708.2. Face-down spells have no public name.
    #[serde(
        default,
        skip_serializing_if = "alloc::collections::BTreeMap::is_empty"
    )]
    pub named_casts: alloc::collections::BTreeMap<String, u32>,
    /// CR 700.14. All mana spent by this player to cast spells this turn.
    #[serde(default)]
    pub mana_spent_on_spells_this_turn: u32,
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
    /// The arrival is public. Never identify a card that moved again.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub land_entered_graveyard_this_turn: bool,
    /// D-1136. Public counts by controller at sacrifice.
    #[serde(
        default,
        skip_serializing_if = "alloc::collections::BTreeMap::is_empty"
    )]
    pub sacrifices_this_turn: alloc::collections::BTreeMap<card_model::SacrificeKind, u32>,
    /// Draw events are public. Card identities still follow visibility.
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
    /// Public instructions protecting this player's next matching spell.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protect_next_spell: Vec<Vec<CardType>>,
    /// CR 609.4. Timing permissions from resolved spells or abilities.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next_flash: Vec<crate::state::NextFlash>,
    /// CR 701.16a: even a player who no longer controls a Clue may have investigated.
    #[serde(default)]
    pub investigated_this_turn: bool,
    /// Number of creatures this player attacked with this turn, a public count.
    #[serde(default)]
    pub attackers_declared_this_turn: u32,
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
    pub ring: Option<crate::state::RingState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// CR 309.3. The original field name is retained for callers
    /// and saves. Ordinary ventures and initiative share this visit.
    pub undercity: Option<crate::state::DungeonVisit>,
    #[serde(default, skip_serializing_if = "crate::state::is_zero")]
    pub completed_dungeons: u32,
    /// CR 309.7. Completion of a particular dungeon is public.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub completed_tomb: bool,
    pub has_lost: bool,
    pub hand_size: usize,
    pub library_size: usize,
    /// All unspent mana, restricted or not.
    pub mana_pool: ManaPool,
    /// How much of `mana_pool` can only be spent in certain ways (CR 106.6).
    #[serde(default)]
    pub restricted_mana: [u32; 6],
    /// The mana of `mana_pool` that carries something (CR 106.6, D-110): a restriction
    /// and/or what spending it does, as the ability that made it says — the restricted
    /// mana, then the plain-spendable mana with riders. Public (CR 106.4b).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub carried_mana: Vec<CarriedManaView>,
    /// CR 106.4. Origin of otherwise plain pool units.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub origin_mana: Vec<crate::mana::OriginUnits>,
    /// CR 601.2. Keywords granted to the next spell this turn.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next_tap_payments: Vec<card_model::Keyword>,
    /// CR 702.85c. Each granted instance triggers independently.
    #[serde(default)]
    pub next_cascades: usize,
    pub graveyard: Vec<ObjectView>,
    /// CR 903.10a: combat damage taken from each commander card.
    pub commander_damage: Vec<(CardInstanceId, u32)>,
    /// CR 903.8: casts from the command zone, per commander card.
    pub commander_casts: Vec<(CardInstanceId, u32)>,
    /// The top card of the player's library, if the viewer may see it (CR 401.5): the
    /// player plays with it revealed, or it is the viewer's and they may look at it.
    #[serde(default)]
    pub library_top: Option<ObjectView>,
    /// Rules about the player in force (CR 613.10), for showing: "no maximum hand size",
    /// "may play an additional land", "hexproof".
    #[serde(default)]
    pub rules: Vec<card_model::PlayerRule>,
    /// The player's emblems (CR 114, public), in the order they got them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub emblems: Vec<EmblemView>,
    /// The whole hand for [`Seat::Everyone`] (D-092) and a player controlling this
    /// seat's current search (CR 724.4), or for everyone while this player
    /// plays with their hand revealed (CR 701.20). The viewer's own hand
    /// is always in [`PlayerView::hand`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hand: Option<Vec<ObjectView>>,
    /// The player's library, bottom to top — only in the view of [`Seat::Everyone`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<Vec<ObjectView>>,
    /// CR 122.1: the counters on the player (poison, energy, experience), by kind. Public.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counters: Vec<(CounterKind, u32)>,
    /// CR 123.2c. In the same order used by sticker choices.
    #[serde(default)]
    pub name_sticker_sheets: Option<alloc::boxed::Box<[card_model::NameStickerSheet; 3]>>,
}

crate::hash::serialize_with_extensions!(PlayerPublic {
    fields: [
        id, life, life_gained_this_turn, life_lost_this_turn, turns_started,
        named_casts => !named_casts.is_empty(), mana_spent_on_spells_this_turn,
        damage_received_this_turn,
        noncombat_damage_received_this_turn => *noncombat_damage_received_this_turn != 0,
        took_combat_damage_this_turn => *took_combat_damage_this_turn,
        enabled_freerunning_this_turn => *enabled_freerunning_this_turn,
        noncombat_damage_by_color => !noncombat_damage_by_color.is_empty(), speed,
        speed_triggered_this_turn => *speed_triggered_this_turn,
        descended_this_turn => *descended_this_turn,
        additional_descents_this_turn => *additional_descents_this_turn != 0,
        land_entered_graveyard_this_turn => *land_entered_graveyard_this_turn,
        sacrifices_this_turn => !sacrifices_this_turn.is_empty(), drawn_this_turn,
        discarded_this_turn => *discarded_this_turn != 0,
        nonlands_discarded_this_turn => *nonlands_discarded_this_turn != 0,
        energy_removed_this_turn => *energy_removed_this_turn != 0,
        searched_own_library_this_turn => *searched_own_library_this_turn,
        creature_or_walker_dealt_excess_this_turn => *creature_or_walker_dealt_excess_this_turn,
        counter_totals_this_turn => !counter_totals_this_turn.is_empty(),
        protect_next_spell => !protect_next_spell.is_empty(),
        next_flash => !next_flash.is_empty(), investigated_this_turn,
        attackers_declared_this_turn, permanent_left_this_turn, citys_blessing => *citys_blessing,
        enduring_story => *enduring_story, ring => ring.is_some(),
        undercity => undercity.is_some(), completed_dungeons => *completed_dungeons != 0,
        completed_tomb => *completed_tomb, has_lost, hand_size, library_size, mana_pool,
        restricted_mana, carried_mana => !carried_mana.is_empty(),
        origin_mana => !origin_mana.is_empty(),
        next_tap_payments => !next_tap_payments.is_empty(), next_cascades, graveyard,
        commander_damage, commander_casts, library_top, rules, emblems => !emblems.is_empty(),
        hand => hand.is_some(), library => library.is_some(), counters => !counters.is_empty(),
    ],
    added: [name_sticker_sheets => name_sticker_sheets.is_some()],
});

/// An emblem (CR 114): an object in its owner's command zone with abilities and nothing
/// else. Public, to every seat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmblemView {
    pub id: ObjectId,
    /// The card whose effect made it (its abilities are written on that card).
    pub card: card_model::CardDefId,
    /// That card's name ("an emblem from Elspeth, Sun's Champion"; the emblem has none).
    pub from: String,
    pub abilities: Vec<card_model::AbilityId>,
    /// What each ability says, in the order of `abilities`.
    pub text: Vec<String>,
}

/// An effect that holds for a while without being on any object (CR 611.2; public):
/// "target creature can't be blocked this turn".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastingView {
    pub id: u32,
    pub controller: PlayerId,
    /// What it does: abilities written on the card that made it.
    pub abilities: Vec<card_model::AbilityId>,
    /// The object it is about, if it is about one.
    pub about: Option<ObjectId>,
    pub until_end_of_turn: bool,
    /// D-103: the cards it is about ("you may play those cards"), those still where it
    /// found them (each is a public card in exile or a graveyard).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<ObjectId>,
    /// "Until the end of your next turn".
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub until_your_next_turn: bool,
    /// "Until your next turn" (D-109): it ends as its controller's next turn begins.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub until_your_turn_begins: bool,
    /// CR 500.4, 611.2a. Ends as the controller's next end step begins.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub until_your_next_end_step: bool,
    /// D-216. Expires as the end of combat step ends.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub until_end_of_combat: bool,
    /// D-662. Ends on loss of control, phasing or departure of the source.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub while_controlled: bool,
    /// CR 611.2b. Expires when the last counter of this kind
    /// leaves the object in `about`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub while_counter: Option<card_model::CounterKind>,
    /// D-770. A single affected player, independent of the
    /// controller whose turn determines when the effect ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affected_player: Option<PlayerId>,
    /// D-870. The restriction tracks a public name, never a card in hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spell_name: Option<String>,
    /// D-1323. The old battlefield values, never the new object's identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_lki: Option<alloc::boxed::Box<crate::copy::Copiable>>,
}

/// A delayed triggered ability waiting for its event (CR 603.7; D-106): public — it was
/// made by a public spell or ability. `ability` is its text (`catalog.ability`); "you" is
/// `controller`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelayedView {
    pub id: u32,
    pub controller: PlayerId,
    pub ability: card_model::AbilityId,
    /// Its source (CR 603.7d–e), while that object is still in a public zone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<ObjectId>,
    /// CR 603.7b: it triggers every time until it ends, not only once.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub every_time: bool,
    /// It ends at the cleanup (CR 514.2) of the one turn it waits in (this turn, or with
    /// `from_next_turn` the next); otherwise when it triggers (once), or with the game
    /// (every time).
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub until_end_of_turn: bool,
    /// It can trigger only from the next turn on ("at the beginning of the next turn's
    /// upkeep").
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub from_next_turn: bool,
    /// The duration ends before the controller's next turn.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub until_your_turn: bool,
    /// CR 603.7b, 514.2. The first subsequent cleanup of this player ends the watch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through_next_turn_of: Option<PlayerId>,
    /// CR 511.3. This duration expires with combat.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub until_end_of_combat: bool,
    /// The objects it is about (CR 603.7c), those still in a public zone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<ObjectId>,
}

/// What one seat may see of the game now (D-090, D-092): with the catalog, the seat's
/// [`crate::client::EventView`] stream and the [`PendingDecision`] (in `decision`), all a
/// client gets. Built for every kind of seat by [`seat_view`], so a player's, a spectator's
/// and a replay's views can't drift apart.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PlayerView {
    /// Whose view this is: a player, a spectator, or everything (D-092). The player, if it
    /// is one, is [`PlayerView::viewer`].
    pub seat: Seat,
    pub turn_number: u32,
    /// Public choices of one optional action per turn (CR 603.2h).
    #[serde(default)]
    pub actions_taken_this_turn: Vec<(ObjectId, card_model::AbilityId, PlayerId)>,
    #[serde(default)]
    pub combat_damage_types_this_turn: crate::state::CombatDamageTypes,
    /// D-1836. Only actual public combat hits, never a watch list.
    #[serde(default)]
    pub named_combat_damage: Vec<(String, PlayerId)>,
    /// CR 603.6c, 702.185c. A nonland permanent left or a spell was warped.
    #[serde(default)]
    pub void_this_turn: bool,
    /// During extra turns, the last regular seat.
    #[serde(default)]
    pub resume_after: Option<PlayerId>,
    /// CR 500.7. In the order in which they will be taken.
    #[serde(default)]
    pub extra_turns: Vec<ExtraTurnsView>,
    /// CR 724.1. Pending instructions, and who controls this turn.
    #[serde(default)]
    pub next_control: Vec<crate::turn::TurnControl>,
    #[serde(default)]
    pub turn_controller: Option<PlayerId>,
    /// Whose choices the current decision represents, if redirected.
    #[serde(default)]
    pub deciding_for: Option<PlayerId>,
    /// CR 500.8–10. Phase schedule, next addition first.
    #[serde(default)]
    pub phases: crate::turn::PhaseSchedule,
    /// D-243. Spell counts known to all seats.
    #[serde(default)]
    pub previous_casts: Option<crate::turn::PreviousCasts>,
    pub active: PlayerId,
    pub step: Step,
    pub players: Vec<PlayerPublic>,
    /// CR 726.1. A public designation.
    #[serde(default)]
    pub monarch: Option<PlayerId>,
    #[serde(default)]
    pub initiative: Option<PlayerId>,
    /// CR 732.1. Known to every player and spectator.
    #[serde(default)]
    pub time_of_day: Option<crate::turn::TimeOfDay>,
    /// The viewer's own hand.
    pub hand: Vec<ObjectView>,
    pub battlefield: Vec<ObjectView>,
    /// The phased-out permanents (CR 702.26b, D-108), in the order they phased out: public,
    /// as they were when they phased out. They are treated as though they don't exist, so
    /// they are not in `battlefield`; they phase in during the untap step of the player who
    /// controlled them as they phased out (CR 702.26a; `Event::PhasedOut` says when).
    #[serde(default)]
    pub phased_out: Vec<ObjectView>,
    /// Bottom to top. Everything on the stack is public.
    pub stack: Vec<StackView>,
    pub exile: Vec<ObjectView>,
    /// The command zone (public).
    pub command: Vec<ObjectView>,
    /// CR 903.3: every commander in the game (public): owner, card, name.
    pub commanders: Vec<CommanderInfo>,
    #[serde(default)]
    pub companions: Vec<CompanionInfo>,
    pub combat: Option<CombatState>,
    /// The pending decision, if it is the viewer's.
    pub decision: Option<PendingDecision>,
    /// CR 101.4b. Earlier public choices in the same instruction.
    /// The cards are still in graveyards or on the battlefield.
    #[serde(default)]
    pub public_choices: Vec<(PlayerId, Vec<ObjectId>)>,
    /// CR 101.4b. Pending transfers during a prevention effect.
    #[serde(default)]
    pub public_transfers: Vec<(ObjectId, PlayerId)>,
    /// CR 701.38. Earlier public ballots in this vote, in turn order.
    #[serde(default)]
    pub public_votes: Vec<(PlayerId, crate::decision::Ballot)>,
    /// D-467. Discard choices expose only the decision to discard.
    #[serde(default)]
    pub public_payments: Vec<(PlayerId, PublicPayment)>,
    /// Cards in hidden zones that the viewer is looking at for the pending decision (CR
    /// 701.20e): the cards it offers that aren't otherwise in this view, and the rest of
    /// what the effect lets the player see — the library being searched (CR 701.23a), the
    /// cards a scry looks at. Also includes cards publicly revealed
    /// in hand for a pending activation (CR 702.49b).
    #[serde(default)]
    pub revealed: Vec<ObjectView>,
    /// The effects in force that are on no object (CR 611.2).
    #[serde(default)]
    pub lasting: Vec<LastingView>,
    /// Who the game is waiting for, and for what kind of decision — public, to every seat
    /// (D-090). Its options are only in `decision`, for the player deciding: they may name
    /// cards in that player's hidden zones.
    #[serde(default)]
    pub waiting: Option<(PlayerId, crate::decision::ChoiceKind)>,
    /// How many decisions have been answered so far: it changes with every decision, so a
    /// client can tell two decisions apart (and that its own came back unchanged after an
    /// illegal response). Public: every seat is told who decides each time (`waiting`).
    #[serde(default)]
    pub decision_count: u64,
    /// How the game ended, once it has (CR 104): `winner` is `None` for a draw.
    #[serde(default)]
    pub result: Option<GameResult>,
    /// While `decision` is a declaration of attackers or blockers (asked one creature at a
    /// time, spec §8.5): every creature still to be asked about in it — the one asked now
    /// first — in the order they will be asked, each with the options it may still take
    /// (D-093, D-094).
    ///
    /// What it promises (CR 508.1c–d, 509.1b–c; docs/rules-notes/508.1cd-509.1bc-701.15-
    /// requirements.md): nothing changes the game between the questions, and every option
    /// listed is part of at least one legal declaration that agrees with the answers given so
    /// far. A later creature's options when it is asked are the ones listed or fewer: with
    /// requirements and restrictions on the whole declaration ("attacks if able", goad,
    /// "can't attack alone", menace, "blocks if able"), an answer can narrow what the creatures
    /// after it may do ("no" stops being offered when a requirement needs it). Every option
    /// offered when asked leads to a legal declaration, so a declaration is never refused or
    /// undone. To plan the whole declaration at once, read `declaration_rules`. Empty for
    /// every other decision and every other seat; blockers with nothing to block are never
    /// asked and aren't listed.
    #[serde(default)]
    pub declaration: Vec<crate::frames::DeclarationAsk>,
    /// CR 509.1d. Show the payer the proposed blocks before accepting.
    #[serde(default)]
    pub proposed_blocks: Vec<(ObjectId, ObjectId)>,
    /// CR 508.1a–b. Group and public destination prices, when the
    /// attacking group is decided separately from destinations.
    #[serde(default)]
    pub proposed_attackers: Vec<crate::frames::DeclarationAsk>,
    /// The rules the declaration being asked is judged by, and the answers given so far
    /// (D-094): each creature's choices with how many requirements each obeys, its duties
    /// (attacks if able, goaded by, can't attack alone, blocks if able), each attacker's
    /// menace and "must be blocked". Use `rules.legal_next` for sequential questions.
    /// `rules.legal`, `rules.judge` and `rules.example` plan
    /// and check a whole declaration exactly as the engine does. `None` unless the seat is
    /// deciding a declaration.
    #[serde(default)]
    pub declaration_rules: Option<crate::frames::InProgress>,
    /// The delayed triggered abilities waiting for their events (CR 603.7, D-106), in the
    /// order they were made.
    #[serde(default)]
    pub delayed: Vec<DelayedView>,
    /// Public prevention and regeneration shields still in force, in creation
    /// order. `OptionDesc::Shield` identifies one of these by id.
    #[serde(default)]
    pub shields: Vec<crate::effects::Shield>,
    /// D-2327. Fixed results by permanent while choosing the remaining coin faces.
    /// True means heads.
    #[serde(default)]
    pub public_coin_faces: Vec<(ObjectId, bool)>,
    /// CR 724.1a. Public pending and active combat instructions.
    #[serde(default)]
    pub combat_control: crate::turn::CombatControls,
}

// Old views retain the previous field order and optional-field markers.
// Combat control is visible only when a scheduled or active effect exists.
crate::hash::serialize_with_extensions!(PlayerView {
    fields: [
        seat, turn_number,
        actions_taken_this_turn => !actions_taken_this_turn.is_empty(),
        combat_damage_types_this_turn => !combat_damage_types_this_turn.is_empty(),
        named_combat_damage => !named_combat_damage.is_empty(),
        void_this_turn => *void_this_turn, resume_after => resume_after.is_some(),
        extra_turns => !extra_turns.is_empty(),
        next_control => !next_control.is_empty(),
        turn_controller => turn_controller.is_some(),
        deciding_for => deciding_for.is_some(), phases => !phases.is_empty(),
        previous_casts => previous_casts.is_some(), active, step, players,
        monarch => monarch.is_some(), initiative => initiative.is_some(),
        time_of_day => time_of_day.is_some(), hand, battlefield,
        phased_out => !phased_out.is_empty(), stack, exile, command, commanders,
        companions => !companions.is_empty(), combat, decision,
        public_choices => !public_choices.is_empty(),
        public_transfers => !public_transfers.is_empty(),
        public_votes => !public_votes.is_empty(),
        public_payments => !public_payments.is_empty(), revealed, lasting, waiting,
        decision_count, result => result.is_some(),
        declaration => !declaration.is_empty(),
        proposed_blocks => !proposed_blocks.is_empty(),
        proposed_attackers => !proposed_attackers.is_empty(),
        declaration_rules => declaration_rules.is_some(),
        delayed => !delayed.is_empty(), shields => !shields.is_empty(),
        public_coin_faces => !public_coin_faces.is_empty(),
    ],
    added: [combat_control => !combat_control.is_empty()],
});

/// Public part of an opponent's earlier choice this iteration (CR 101.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PublicPayment {
    LoseLife,
    Discard,
    Sacrifice(ObjectId),
    /// CR 101.4a. Announce how many cards, never their identities.
    DiscardMany(u32),
}

impl PlayerView {
    /// The hand to act from. A turn controller still has their
    /// own hand in `hand` when choosing for another player.
    pub fn acting_hand(&self) -> &[ObjectView] {
        self.deciding_for
            .filter(|_| self.decision.is_some())
            .and_then(|p| self.players.get(p.index()))
            .and_then(|p| p.hand.as_deref())
            .unwrap_or(&self.hand)
    }

    /// The player whose view this is, or `None` for a spectator's or everyone's (D-093): a
    /// view that is no player's has no "me".
    pub fn viewer(&self) -> Option<PlayerId> {
        match self.seat {
            Seat::Player(p) => Some(p),
            Seat::Spectator | Seat::Everyone => None,
        }
    }
}

/// CR 724.4. A player can make decisions for the active player
/// and, independently, for an opponent during a search.
fn controlled_by(st: &GameState, seat: Seat) -> impl Iterator<Item = PlayerId> {
    let turn = st
        .turn
        .controller
        .filter(|&p| seat == Seat::Player(p))
        .map(|_| st.turn.active);
    let search = st.pending.as_ref().and_then(|d| {
        let actor = st.turn.deciding_for.unwrap_or(d.player);
        if seat == Seat::Player(d.player) || seat == Seat::Player(actor) {
            d.kind.controlled_search()
        } else {
            None
        }
    });
    turn.into_iter().chain(search)
}

fn underneath(st: &GameState, seat: Seat, id: ObjectId) -> Option<card_model::CardDefId> {
    let o = st.objects.get(&id)?;
    if o.face_down?.private_exile() {
        return (seat == Seat::Everyone
            || controlled_by(st, seat).any(|p| o.exile_viewers.contains(&p))
            || matches!(seat,Seat::Player(p) if o.exile_viewers.contains(&p)))
        .then_some(o.card);
    }
    let controller = if o.zone == Zone::Exile {
        o.owner
    } else if o.zone == Zone::PhasedOut {
        o.last_controller
    } else {
        crate::layers::controller_of(st, id)
    };
    (seat == Seat::Everyone
        || seat == Seat::Player(controller)
        || controlled_by(st, seat).any(|p| p == controller)
        || st.is_over())
    .then_some(o.card)
}

fn object_view(st: &GameState, seat: Seat, id: ObjectId) -> ObjectView {
    let o = st.object(id);
    let c = chars(st, id);
    let mana_value = c.mana_value();
    let class_level = o
        .class_level
        .or_else(|| (o.zone == Zone::Battlefield && c.has_subtype("Class")).then_some(1));
    ObjectView {
        components: if o.merged.is_empty() {
            Vec::new()
        } else {
            let can_look = seat == Seat::Everyone
                || seat == Seat::Player(c.controller)
                || controlled_by(st, seat).any(|p| p == c.controller)
                || st.is_over();
            core::iter::once(crate::objects::MergedPart::of(o))
                .chain(o.merged.iter().copied())
                .map(|part| ComponentView {
                    card: part.visible_card(),
                    face: if part.face_down.is_some() {
                        0
                    } else {
                        part.face
                    },
                    is_token: part.is_token,
                    is_commander: st.commanders.iter().any(|(_, c)| {
                        *c == part.instance || part.meld.is_some_and(|m| m.instance == *c)
                    }),
                    face_down: part.face_down,
                    underneath: (part.face_down.is_some() && can_look).then_some(part.card),
                })
                .collect()
        },
        special_exile: o.special_exile,
        prepared: st.prepared.contains_key(&id),
        harnessed: st.harnessed.contains(&id),
        prepared_by: st.prepared_source(id),
        face_down: o.face_down,
        underneath: underneath(st, seat, id),
        class_level,
        doors: o.room(&st.catalog).map(|_| o.doors),
        solved: o.solved,
        suspected: o.suspected,
        monstrosity: o.monstrosity,
        renowned: o.renowned,
        name_stickers: o.name_stickers.clone(),
        saddled: o.saddled,
        mounts_saddled: o.mounts_saddled.clone(),
        vehicles_crewed: o.vehicles_crewed.clone(),
        next_adapt: o.next_adapt,
        id,
        copy_until_cleanup: st.temporary_copies.contains_key(&id),
        // A copy shows the card it copies (CR 707.2).
        // (A double-faced token copy shows its own two faces, CR 707.8a.)
        card: crate::copy::top_copy(o)
            .filter(|v| !v.faces && o.face_down.is_none())
            .map_or(o.visible_card(), |v| v.card),
        mana_life_tax: core::num::NonZeroU32::new(c.mana_life_tax(st)),
        name: c.name,
        owner: o.owner,
        controller: crate::layers::controller_of(st, id),
        card_types: c.card_types.to_vec(),
        power: c.power,
        toughness: c.toughness,
        combat_damage_override: None,
        blocker_limits: Vec::new(),
        exerted_by: st
            .players
            .iter()
            .filter(|p| p.exerted_until_untap.contains(&id) && st.in_game(p.id))
            .map(|p| p.id)
            .collect(),
        tapped: o.tapped,
        tapped_this_turn: o.tapped_this_turn,
        targeted_by_this_turn: o.targeted_by_this_turn.clone(),
        damage_marked: o.damage_marked,
        damage_history: o.damage_history.clone(),
        declarations: c.declarations,
        summoning_sick: o.summoning_sick,
        new_since_upkeep: o.new_since_upkeep,
        mana_value,
        spent_to_cast: o.spent_to_cast,
        keywords: c.keywords,
        counters: o.counters.iter().map(|(k, n)| (*k, *n)).collect(),
        counters_placed_this_turn: st
            .counters_placed_this_turn
            .iter()
            .filter_map(|&(object, kind)| (object == id).then_some(kind))
            .collect(),
        is_commander: st.is_commander(id),
        // A physical id could link it to a card in an earlier zone.
        // Commander designations remain public (CR 903.3).
        card_instance: if o.face_down.is_some() && !st.is_commander(id) && seat != Seat::Everyone {
            CardInstanceId(u32::MAX)
        } else {
            st.commander_instance(id).unwrap_or(o.card_instance)
        },
        attached_to: o.attached_to,
        paired_with: st.paired_with(id),
        attached_player: o.attached_player,
        exiled_until: o.exiled_until,
        encoded_on: if o.zone == crate::zones::Zone::Exile {
            st.continuous
                .iter()
                .find(|ci| ci.source == id && ci.expiry == Some(crate::effects::Expiry::Encoded))
                .and_then(|ci| ci.affected.first().copied())
        } else {
            None
        },
        // The tap actor is retained only in catalogs with a watcher.
        phased_until: o
            .phased
            .and_then(|p| p.until)
            .map(|u| crate::objects::PhaseReturn { tap_by: None, ..u }),
        edited_statics: o
            .text_change
            .as_ref()
            .map(|text| text.edited_statics(&st.catalog, &c.abilities))
            .unwrap_or_default(),
        changed_text: o.text_change.as_ref().map(|_| {
            c.abilities
                .iter()
                .copied()
                .filter(|a| !a.granted && a.gained_from.is_none())
                .collect()
        }),
        changed_words: o
            .text_change
            .as_ref()
            .map(|t| t.words.clone())
            .unwrap_or_default(),
        granted: c
            .abilities
            .iter()
            .copied()
            .filter(|a| a.granted || a.gained_from.is_some())
            .collect(),
        face: if crate::copy::top_copy(o).is_some_and(|v| !v.faces) {
            0
        } else {
            o.face
        },
        chosen: o.chosen.clone(),
        linked_choices: o
            .linked_choices
            .iter()
            .map(|link| link.value)
            .filter(|value| match value {
                crate::objects::LinkedValue::Permanent(id)
                | crate::objects::LinkedValue::CraftMaterial(id) => st.still_there(*id),
                crate::objects::LinkedValue::Opponent(_)
                | crate::objects::LinkedValue::LifeTotal(_)
                | crate::objects::LinkedValue::EquipmentIdentity { .. }
                | crate::objects::LinkedValue::Player(_) => true,
            })
            .collect(),
        noted_mana: o
            .noted_mana
            .iter()
            .copied()
            .filter(|(a, _)| {
                c.abilities
                    .iter()
                    .any(|&id| st.catalog.printed_ability(id) == *a)
            })
            .collect(),
        protector: o.protector,
        printed: crate::copy::top_copy(o)
            .filter(|_| o.face_down.is_none())
            .map(|_| o.card),
        emblem: o.emblem.is_some(),
        token: o.is_token,
        goaded: o.goaded.clone(),
        attack_this_turn: st.attack_this_turn.get(&o.id).cloned().unwrap_or_default(),
        attack_this_combat: st
            .turn
            .attack_this_combat
            .get(&o.id)
            .cloned()
            .unwrap_or_default(),
        subtypes: c.subtypes.clone(),
        all_creature_types: c.all_creature_types,
        colors: c.colors.clone(),
        older_worlds: o.world_since.map(|since| {
            st.zones
                .battlefield
                .iter()
                .chain(&st.zones.phased_out)
                .filter(|&&other| st.object(other).world_since.is_some_and(|t| t < since))
                .count() as u32
        }),
    }
}

/// An emblem as every seat sees it, with what its abilities say ("this" in them is the
/// emblem, CR 114.4).
pub fn emblem_view(st: &GameState, id: ObjectId) -> EmblemView {
    let o = st.object(id);
    let def = st.catalog.get(o.card);
    let abilities = chars(st, id).abilities;
    let text = abilities
        .iter()
        .map(|a| {
            card_model::describe::ability_text(def, st.catalog.ability(*a))
                .replace("this permanent", "this emblem")
                .replace("This permanent", "This emblem")
        })
        .collect();
    EmblemView {
        id,
        card: o.card,
        from: def.name.clone(),
        abilities,
        text,
    }
}

pub(crate) fn declared_attackers(
    st: &GameState,
    ability: card_model::AbilityId,
    remembered: &[ObjectId],
) -> Vec<ObjectId> {
    if remembered.is_empty()
        || ability.granted
        || (st
            .catalog
            .ability(ability)
            .declared_attackers_bonus()
            .is_none()
            && !st.catalog.ability(ability).measures_declared_attackers())
    {
        return Vec::new();
    }
    remembered
        .iter()
        .copied()
        .filter(|id| {
            st.objects
                .get(id)
                .is_some_and(|o| o.zone == Zone::Battlefield)
        })
        .collect()
}

fn views(st: &GameState, seat: Seat, ids: &[ObjectId]) -> Vec<ObjectView> {
    ids.iter().map(|&id| object_view(st, seat, id)).collect()
}

/// What `viewer` may see of the game now (D-090): every public zone, their own hand, the
/// counts of hidden ones, the cards their own pending decision lets them look at, their own
/// decision with its options, and — for everyone — who the game waits for and for what kind
/// of decision (`waiting`). Never another player's hand, a library's cards (but a top card
/// the viewer may see, CR 401.5), or another player's options. With the viewer's redacted
/// events (`client::EventView`) it is all a client needs; agents get nothing else.
pub fn player_view(st: &GameState, viewer: PlayerId) -> PlayerView {
    seat_view(st, Seat::Player(viewer))
}

/// What `seat` may see of the game now (D-092), by one piece of code for every seat:
/// - `Seat::Player(p)`: [`player_view`] — public zones, `p`'s own hand, the top card of a
///   library `p` may see, `p`'s own decision and the hidden cards it shows them.
/// - `Seat::Spectator`: public information only — no private hand, no decision (`waiting` still
///   says who decides and what kind of decision), a library's top card only if it is
///   revealed to everyone (CR 401.5).
/// - `Seat::Everyone` (a replay, a referee): everything — every hand and library
///   (`PlayerPublic::hand`/`library`), and the pending decision whoever's it is.
pub fn seat_view(st: &GameState, seat: Seat) -> PlayerView {
    let rules = crate::players::in_force(st);
    let me = match seat {
        Seat::Player(p) => Some(p),
        Seat::Spectator | Seat::Everyone => None,
    };
    let all = seat == Seat::Everyone;
    let decider = st.pending.as_ref().map(|d| d.player);
    // Whose decision (and the hidden cards it shows) this seat gets.
    let decides = match seat {
        Seat::Player(p) => decider.filter(|d| *d == p),
        Seat::Spectator => None,
        Seat::Everyone => decider,
    };
    PlayerView {
        seat,
        combat_control: st.turn.combat_control.clone(),
        next_control: st.turn.next_control.clone(),
        combat_damage_types_this_turn: st.combat_damage_types_this_turn.clone(),
        named_combat_damage: st
            .named_combat_damage
            .iter()
            .flat_map(|(name, hits)| hits.iter().map(move |p| (name.clone(), *p)))
            .collect(),
        void_this_turn: st.void_this_turn,
        turn_controller: st.turn.controller,
        deciding_for: st.turn.deciding_for,
        proposed_attackers: match st.frames.last() {
            Some(Frame::DeclareAttackers(f))
                if decides.is_some()
                    && st.pending.as_ref().is_some_and(|d| {
                        matches!(
                            d.kind,
                            crate::ChoiceKind::ChooseAttacker { .. }
                                | crate::ChoiceKind::AttackDestination { .. }
                        )
                    }) =>
            {
                f.proposed_attackers(st)
            }
            _ => Vec::new(),
        },
        proposed_blocks: match st.frames.last() {
            Some(Frame::DeclareBlockers(f))
                if decides.is_some()
                    && st.pending.as_ref().is_some_and(|d| {
                        matches!(d.kind, crate::ChoiceKind::AcceptBlockCost { .. })
                    }) =>
            {
                f.chosen.clone()
            }
            _ => Vec::new(),
        },
        declaration: match decides {
            Some(_) => crate::frames::declaration_preview(st),
            None => Vec::new(),
        },
        declaration_rules: decides.and_then(|_| crate::frames::in_progress(st)),
        decision_count: st.decision_count,
        result: st.result.clone(),
        monarch: st.monarch,
        initiative: st.initiative,
        time_of_day: st.time_of_day,
        turn_number: st.turn.turn_number,
        actions_taken_this_turn: st.actions_taken_this_turn.clone(),
        resume_after: st.turn.resume_after,
        phases: st.turn.phases.clone(),
        previous_casts: st.turn.previous_casts,
        extra_turns: st
            .turn
            .extra_turns
            .iter()
            .rev()
            .filter(|g| st.in_game(g.player))
            .map(|g| ExtraTurnsView {
                player: g.player,
                count: g.count,
                skip_untap: matches!(g.special, Some(crate::turn::TurnEffect::SkipUntap { .. })),
                lose_at_end: matches!(g.special, Some(crate::turn::TurnEffect::LoseAtEnd(_))),
            })
            .collect(),
        active: st.turn.active,
        step: st.turn.step,
        players: st
            .players
            .iter()
            .map(|p| PlayerPublic {
                id: p.id,
                life: p.life,
                life_gained_this_turn: p.life_gained_this_turn,
                life_lost_this_turn: p.life_lost_this_turn,
                turns_started: p.turns_started,
                named_casts: p.named_casts.clone(),
                mana_spent_on_spells_this_turn: st.mana_spent_on_spells_this_turn(p.id),
                damage_received_this_turn: p.damage_received_this_turn,
                noncombat_damage_received_this_turn: p.noncombat_damage_received_this_turn,
                took_combat_damage_this_turn: p.took_combat_damage_this_turn,
                enabled_freerunning_this_turn: p.enabled_freerunning_this_turn,
                noncombat_damage_by_color: p.noncombat_damage_by_color.clone(),
                speed: p.speed,
                speed_triggered_this_turn: p.speed_triggered_this_turn,
                descended_this_turn: p.descended_this_turn,
                additional_descents_this_turn: p.additional_descents_this_turn,
                land_entered_graveyard_this_turn: p.first_graveyard_land_this_turn.is_some(),
                sacrifices_this_turn: p.sacrifices_this_turn.clone(),
                drawn_this_turn: p.drawn_this_turn,
                discarded_this_turn: p.discarded_this_turn,
                nonlands_discarded_this_turn: p.nonlands_discarded_this_turn,
                energy_removed_this_turn: p.energy_removed_this_turn,
                searched_own_library_this_turn: p.searched_own_library_this_turn,
                creature_or_walker_dealt_excess_this_turn: p
                    .creature_or_walker_dealt_excess_this_turn,
                counter_totals_this_turn: p.counter_totals_this_turn.clone(),
                protect_next_spell: p.protect_next_spell.clone(),
                next_flash: p.next_flash.clone(),
                investigated_this_turn: p.investigated_this_turn,
                attackers_declared_this_turn: p.attackers_declared_this_turn.len() as u32,
                permanent_left_this_turn: p.permanent_left_this_turn,
                citys_blessing: p.citys_blessing,
                enduring_story: p.enduring_story,
                undercity: p.undercity,
                completed_dungeons: p.completed_dungeons,
                completed_tomb: p.completed_tomb,
                name_sticker_sheets: crate::stickers::active(st, p.id)
                    .map(|s| alloc::boxed::Box::new(s.map(Clone::clone))),
                ring: p.ring.map(|mut r| {
                    r.bearer = st.ring_bearer(p.id);
                    r
                }),
                has_lost: p.has_lost,
                hand_size: st.zones.hands[p.id.index()].len(),
                library_size: crate::players::library_size(st, p.id),
                mana_pool: {
                    let mut pool = p.mana_pool;
                    for r in &p.restricted_mana {
                        pool.add(r.mana, r.amount);
                    }
                    pool
                },
                restricted_mana: {
                    let mut a = [0u32; 6];
                    for r in &p.restricted_mana {
                        a[r.mana.index()] += r.amount;
                    }
                    a
                },
                origin_mana: p.origin_mana.clone(),
                next_tap_payments: p
                    .next_spell_grants
                    .iter()
                    .filter_map(|g| g.payment())
                    .collect(),
                next_cascades: p
                    .next_spell_grants
                    .iter()
                    .filter(|g| matches!(g, crate::state::NextSpellGrant::Cascade { .. }))
                    .count(),
                carried_mana: p
                    .restricted_mana
                    .iter()
                    .map(|r| (r, true))
                    .chain(p.rider_mana.iter().map(|r| (r, false)))
                    .map(|(r, restricted)| CarriedManaView {
                        origin: r.origin,
                        persistent: r.persistent,
                        mana: r.mana,
                        amount: r.amount,
                        ability: r.ability,
                        restricted,
                        chosen: r.chosen,
                        source: r.source,
                    })
                    .collect(),
                graveyard: views(st, seat, &st.zones.graveyards[p.id.index()]),
                commander_damage: p.commander_damage.iter().map(|(c, n)| (*c, *n)).collect(),
                commander_casts: p.commander_casts.iter().map(|(c, n)| (*c, *n)).collect(),
                counters: p.counters.iter().map(|(k, n)| (*k, *n)).collect(),
                library_top: crate::players::library_top(st, p.id)
                    .filter(|_| {
                        all || crate::players::library_top_seen_by(st, me, p.id)
                            || controlled_by(st, seat)
                                .any(|q| crate::players::library_top_seen_by(st, Some(q), p.id))
                    })
                    .map(|id| object_view(st, seat, id)),
                rules: rules
                    .iter()
                    .filter(|r| r.about(p.id))
                    .map(|r| match r.rule {
                        card_model::PlayerRule::Protection(q) => {
                            card_model::PlayerRule::Protection(r.bind_player(*q))
                        }
                        card_model::PlayerRule::AdditionalSpellLimit(_) => {
                            card_model::PlayerRule::AdditionalSpellLimit(r.remaining_casts(st))
                        }
                        card_model::PlayerRule::AdditionalLandPlaysX => {
                            card_model::PlayerRule::AdditionalLandPlays(r.fixed_count.unwrap_or(0))
                        }
                        card_model::PlayerRule::ChosenNameBan { action, .. } => {
                            card_model::PlayerRule::ChosenNameBan {
                                action: *action,
                                name: r.spell_name.map(String::from),
                            }
                        }
                        card_model::PlayerRule::CantCastNamed(None) => {
                            card_model::PlayerRule::CantCastNamed(r.spell_name.map(String::from))
                        }
                        rule => rule.clone(),
                    })
                    .collect(),
                emblems: crate::effects::emblems(st)
                    .into_iter()
                    .filter(|&id| st.object(id).owner == p.id)
                    .map(|id| emblem_view(st, id))
                    .collect(),
                hand: (all
                    || controlled_by(st, seat).any(|q| q == p.id)
                    || rules.iter().any(|r| {
                        r.about(p.id) && matches!(r.rule, card_model::PlayerRule::HandRevealed)
                    }))
                .then(|| views(st, seat, &st.zones.hands[p.id.index()])),
                library: all.then(|| {
                    crate::players::library_cards(st, p.id)
                        .rev()
                        .map(|id| object_view(st, seat, id))
                        .collect()
                }),
            })
            .collect(),
        hand: match me {
            Some(p) => views(st, seat, &st.zones.hands[p.index()]),
            None => Vec::new(),
        },
        battlefield: {
            let mut permanents = views(st, seat, &st.zones.battlefield);
            crate::frames::show_combat_rules(st, &mut permanents);
            permanents
        },
        phased_out: views(st, seat, &st.zones.phased_out),
        stack: st
            .stack
            .iter()
            .map(|so| StackView {
                phyrexian_life: so.phyrexian_life,
                spent_to_cast: match so.kind {
                    StackKind::Spell => st.object(so.id).spent_to_cast,
                    StackKind::Ability { .. } => ManaPool::default(),
                },
                face_down: st.objects.get(&so.id).and_then(|o| o.face_down),
                underneath: underneath(st, seat, so.id),
                id: so.id,
                controller: so.controller,
                ability_of: match so.kind {
                    StackKind::Spell => None,
                    // CR 702.49b, 707.10. A copy can outlast the
                    // original. The announced ability stays public,
                    // but the hand is hidden again.
                    StackKind::Ability { source, .. }
                        if !all
                            && st.objects.get(&source).is_some_and(|o| {
                                o.zone == Zone::Hand
                                    && seat != Seat::Player(o.owner)
                                    && !controlled_by(st, seat).any(|q| q == o.owner)
                            })
                            && !st.revealed_in_hand(source) =>
                    {
                        Some(crate::client::HIDDEN)
                    }
                    StackKind::Ability { source, .. } => {
                        (source != ObjectId::NO_SOURCE).then_some(source)
                    }
                },
                card: match &so.kind {
                    StackKind::Spell => st.object(so.id).visible_card(),
                    StackKind::Ability { source_card, .. } => *source_card,
                },
                ability: match &so.kind {
                    StackKind::Spell => None,
                    StackKind::Ability { ability, .. } => Some(*ability),
                },
                name: match &so.kind {
                    StackKind::Spell if !st.object(so.id).name_stickers.is_empty() => {
                        chars(st, so.id).name
                    }
                    StackKind::Spell => st.card_def(so.id).name.clone(),
                    StackKind::Ability { source_card, .. } => {
                        st.catalog.get(*source_card).name.clone()
                    }
                },
                modes: so.modes.clone(),
                x: so.x,
                targets: so.all_targets().copied().collect(),
                target_slots: if so.target_gaps.is_empty() {
                    Vec::new()
                } else {
                    so.targets
                        .iter()
                        .enumerate()
                        .flat_map(|(k, ts)| {
                            (0..ts.len()).map(move |i| (so.modes[k], so.target_gaps.slot(k, i)))
                        })
                        .collect()
                },
                shares: so.divided_shares(),
                face: match so.kind {
                    StackKind::Spell => st.object(so.id).face,
                    StackKind::Ability { .. } => 0,
                },
                // What a triggered ability is about, where everyone can see it: the spell
                // or ability a ward trigger would counter, a permanent that entered.
                attackers: match so.kind {
                    StackKind::Ability { ability, .. } => {
                        declared_attackers(st, ability, &so.remembered)
                    }
                    _ => Vec::new(),
                },
                about: so.subject.filter(|id| {
                    st.stack_object(*id).is_some()
                        || st.objects.get(id).is_some_and(|o| {
                            matches!(
                                o.zone,
                                Zone::Battlefield | Zone::Graveyard | Zone::Exile | Zone::Stack
                            )
                        })
                }),
                uncounterable: so.uncounterable,
                sacrifices: so.sacrifices.clone(),
                convokers: so.convokers.iter().map(|(id, _)| *id).collect(),
                optional: so.optional,
                spliced: so
                    .spliced
                    .iter()
                    .map(|&(id, _)| st.catalog.get(id).name.clone())
                    .collect(),
                ninjutsu_defender: so.ninjutsu.and_then(|n| n.defender),
                sneak_defender: so.sneak_defender,
            })
            .collect(),
        exile: views(st, seat, &st.zones.exile),
        command: views(st, seat, &st.zones.command),
        companions: st
            .companions
            .iter()
            .map(|(&owner, &card)| CompanionInfo {
                owner,
                card,
                name: st.catalog.get(card).name.clone(),
            })
            .collect(),
        commanders: st
            .commanders
            .iter()
            .map(|&(owner, card_instance)| {
                let card = st
                    .commander_cards
                    .get(&card_instance)
                    .copied()
                    .unwrap_or(card_model::CardDefId(0));
                CommanderInfo {
                    owner,
                    card_instance,
                    card,
                    name: st.catalog.get(card).name.clone(),
                }
            })
            .collect(),
        combat: st.combat.clone(),
        decision: st.pending.clone().filter(|d| Some(d.player) == decides),
        public_payments: match st.frames.last() {
            Some(Frame::Resolve(f)) if st.pending.is_some() => f.public_payments(st),
            _ => Vec::new(),
        },
        public_transfers: match st.frames.last() {
            Some(Frame::Apply(f)) if st.pending.is_some() => f.public_transfers(),
            _ => Vec::new(),
        },
        public_coin_faces: match st.frames.last() {
            Some(Frame::Resolve(f))
                if matches!(
                    st.pending.as_ref().map(|d| d.kind),
                    Some(crate::ChoiceKind::ChooseTails)
                ) =>
            {
                f.public_coin_faces()
            }
            _ => Vec::new(),
        },
        public_votes: match st.frames.last() {
            Some(Frame::Resolve(f)) if st.pending.is_some() => f.public_votes(),
            _ => Vec::new(),
        },
        public_choices: match st.frames.last() {
            Some(Frame::Resolve(f)) if st.pending.is_some() => f.public_choices(st),
            _ => Vec::new(),
        },
        waiting: st.pending.as_ref().map(|d| {
            let mut kind = d.kind;
            // CR 400.2, 701.40a, 701.58a. A granted entry choice
            // (e.g. riot) may refer to the still hidden hand or
            // library object. Spectators may learn the choice type
            // without being able to link the old card to its new id.
            if decides.is_none()
                && let crate::decision::ChoiceKind::AsEnters { object, .. } = &mut kind
                && st.objects.get(object).is_some_and(|o| {
                    o.face_down.is_some() && matches!(o.zone, Zone::Hand | Zone::Library)
                })
            {
                *object = crate::client::HIDDEN;
            }
            if decides.is_none()
                && let crate::decision::ChoiceKind::GrantSearch { card, .. } = &mut kind
            {
                *card = crate::client::HIDDEN;
            }
            (d.player, kind)
        }),
        revealed: {
            let actor = me.filter(|p| Some(*p) == st.turn.deciding_for);
            let mut shown = decides.or(actor).map_or_else(Vec::new, |p| shown_to(st, p));
            if let Some(owner) = st.pending.as_ref().and_then(|d| d.kind.controlled_search())
                && (me == Some(owner) || decides.is_some() || actor.is_some())
            {
                // Neither seat learns the order of the library. Include
                // the whole hand even when the search doesn't cover it.
                let mut more = crate::players::searched_library(st, owner, owner);
                if decides.is_some() || actor.is_some() {
                    more.extend_from_slice(&st.zones.hands[owner.index()]);
                }
                more.retain(|id| !shown.contains(id));
                more.sort_by(|a, b| (&st.card_def(*a).name, *a).cmp(&(&st.card_def(*b).name, *b)));
                shown.extend(more);
            }
            for frame in &st.frames {
                let Frame::Resolve(f) = frame else { continue };
                for &card in f.revealed_hands() {
                    if !shown.contains(&card)
                        && st.objects.get(&card).is_some_and(|o| o.zone == Zone::Hand)
                    {
                        shown.push(card);
                    }
                }
                // The deciding player's ordering options are only a
                // subset. Keep the reveal in the same order at every seat.
                let public = f.revealed_piles();
                if public.is_empty() {
                    continue;
                }
                shown.retain(|id| !public.contains(id));
                for &card in public {
                    if st
                        .objects
                        .get(&card)
                        .is_some_and(|o| o.zone == Zone::Library)
                    {
                        shown.push(card);
                    }
                }
            }
            for card in st
                .stack
                .iter()
                .flat_map(crate::stack::StackObject::revealed_cards)
                .chain(st.pending_miracles())
                .chain(st.opening_reveals())
            {
                if !shown.contains(&card)
                    && st.objects.get(&card).is_some_and(|o| o.zone == Zone::Hand)
                {
                    shown.push(card);
                }
            }
            views(st, seat, &shown)
        },
        lasting: st
            .lasting
            .iter()
            .filter(|e| e.live(st))
            .map(|e| LastingView {
                id: e.id,
                controller: e.controller,
                abilities: e.abilities.clone(),
                about: e.about,
                until_end_of_turn: e.until_end_of_turn,
                objects: e
                    .objects
                    .iter()
                    .copied()
                    .filter(|o| {
                        st.objects
                            .get(o)
                            .is_some_and(|x| matches!(x.zone, Zone::Exile | Zone::Graveyard))
                    })
                    .collect(),
                until_your_next_turn: e.until_next_turn_after.is_some(),
                until_your_turn_begins: e.until_your_turn_begins,
                until_your_next_end_step: e.until_your_next_end_step,
                until_end_of_combat: e.until_end_of_combat,
                while_controlled: e.while_controlled,
                while_counter: e.while_counter,
                affected_player: e.affected_player,
                spell_name: e.spell_name.clone(),
                copy_lki: e.copy_lki.clone(),
            })
            .collect(),
        shields: st
            .shields
            .iter()
            .filter(|s| match s.target {
                Target::Player(p) => st.in_game(p),
                Target::Object(o) => st
                    .objects
                    .get(&o)
                    .is_some_and(|o| matches!(o.zone, Zone::Battlefield | Zone::PhasedOut)),
            })
            .map(|s| {
                let mut public = s.clone();
                if let Some(r) = &mut public.reflection {
                    r.characteristics = None;
                    if st
                        .objects
                        .get(&r.chosen)
                        .is_some_and(|o| matches!(o.zone, Zone::Library | Zone::Hand))
                    {
                        r.chosen = crate::client::HIDDEN;
                    }
                }
                public
            })
            .collect(),
        delayed: {
            let public = |o: &ObjectId| {
                st.objects.get(o).is_some_and(|x| {
                    matches!(
                        x.zone,
                        Zone::Battlefield
                            | Zone::Graveyard
                            | Zone::Exile
                            | Zone::Stack
                            | Zone::Command
                    )
                })
            };
            let turn = st.turn.turn_number;
            st.delayed
                .iter()
                .filter(|d| st.in_game(d.controller))
                .map(|d| DelayedView {
                    id: d.id,
                    controller: d.controller,
                    ability: d.ability,
                    source: Some(d.source).filter(public),
                    every_time: d.every_time,
                    until_end_of_turn: d.until_turn.is_some(),
                    from_next_turn: d.from_turn > turn,
                    until_your_turn: d.until_your_turn,
                    through_next_turn_of: d.through_next_turn_of,
                    until_end_of_combat: d.until_end_of_combat,
                    objects: d.objects.iter().copied().filter(public).collect(),
                })
                .collect()
        },
    }
}

/// Cards that the current decision shows to its actor and decider.
fn shown_to(st: &GameState, viewer: PlayerId) -> Vec<ObjectId> {
    let Some(d) = st
        .pending
        .as_ref()
        .filter(|d| d.player == viewer || st.turn.deciding_for == Some(viewer))
    else {
        return Vec::new();
    };
    // A controlled player's hand is already available in full to
    // their controller. Both seats learn the same additional cards.
    let viewer = st.turn.deciding_for.unwrap_or(viewer);
    let hidden = |id: &ObjectId| {
        st.objects.get(id).is_some_and(|o| match o.zone {
            Zone::Library => true,
            Zone::Hand => o.owner != viewer,
            _ => false,
        })
    };
    let mut out: Vec<ObjectId> = d
        .options
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Card { card } => Some(*card),
            // A card a rule lets them play from a hidden zone (the top of their library):
            // they know what they are offered.
            OptionDesc::PlayLand { card }
            | OptionDesc::ExileChoiceLand { card, .. }
            | OptionDesc::CastSpell { card }
            | OptionDesc::Foretell { card }
            | OptionDesc::Plot { card, .. }
            | OptionDesc::Suspend { card, .. }
            | OptionDesc::LimitedCast { card, .. }
            | OptionDesc::ZoneCast { card, .. }
            | OptionDesc::GraveyardPlay { card, .. }
            | OptionDesc::CastJumpStart { card, .. }
            | OptionDesc::CastRetrace { card, .. }
            | OptionDesc::CastWithLifeAndDiscard { card, .. }
            | OptionDesc::CastRemovingCounters { card, .. }
            | OptionDesc::CastWith { card, .. } => Some(*card),
            _ => None,
        })
        .filter(hidden)
        .collect();
    if let Some(Frame::Resolve(f)) = st.frames.last() {
        let mut more = f.shown(st);
        more.retain(|id| hidden(id) && !out.contains(id));
        // D-691. The private look shows the current top cards in order.
        // An unordered search must not reveal a library's order.
        if !matches!(d.kind, crate::ChoiceKind::PayToLookAgain) {
            more.sort_by(|a, b| (&st.card_def(*a).name, *a).cmp(&(&st.card_def(*b).name, *b)));
        }
        out.extend(more);
    }
    out
}

/// A public grant. The engine keeps the source and its last
/// characteristics private until the delayed ability is created.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtraTurnsView {
    pub player: PlayerId,
    pub count: u32,
    pub skip_untap: bool,
    pub lose_at_end: bool,
}
