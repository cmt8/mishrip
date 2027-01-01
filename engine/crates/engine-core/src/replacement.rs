//! Replacement and prevention effects (CR 614–616 (2026-11-06)).
//! Text: docs/rules-notes/614-616-replacement-prevention.md.
//!
//! Every replaceable game event is first built as a [`Proposed`] event and run through
//! `frames::ApplyFrame` (D-024): the applicable effects are found here, the affected
//! player chooses among them when there is more than one (CR 616.1, `ChooseReplacement`),
//! each effect applies at most once per event (CR 614.5), applicability is re-evaluated after
//! every application (CR 616.1f, 616.2), and only then is the (modified) event performed.

use crate::effects::Bearer;
use crate::events::{DamageTarget, LossReason};
use crate::ids::{ObjectId, PlayerId};
use crate::layers::abilities;
use crate::stack::Target;
use crate::state::GameState;
use crate::zones::{LibraryPosition, Zone};
use alloc::vec::Vec;
use card_model::{
    AbilityDef, AbilityId, CardDefId, CounterKind, DamageTo, ObjFilter, ReplaceWith, Replaces,
};
use serde::{Deserialize, Serialize};

/// Why an object is moving (for events and for "destroy" vs other moves, CR 701.8b).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MoveCause {
    /// A rule moved it (e.g. SBA 704.5f, legend rule).
    Rule,
    /// CR 701.8
    Destroy,
    /// CR 701.21
    Sacrifice,
    /// CR 701.9. A cost or the cleanup action.
    Discard,
    /// CR 701.9c. A replacement revealed a card on its way to a hidden zone.
    RevealedDiscard {
        cycling: bool,
    },
    /// A spell finishing resolution (CR 608.2n) or a permanent spell resolving (608.3a).
    Resolve,
    /// CR 701.6a
    Countered,
    /// CR 608.2b
    Fizzled,
    /// CR 305.1
    PlayLand,
    /// CR 508.4. Choose a defender as this enters unless a
    /// specific defending player was named by the effect.
    EnterAttacking {
        defender: Option<PlayerId>,
    },
    /// CR 702.29c: discarded to pay the cost of its own cycling ability.
    Cycle,
    /// CR 701.8 with 701.19c: destroyed, and it "can't be regenerated" — regeneration
    /// shields aren't applied to this destruction.
    DestroyNoRegen,
    /// CR 701.8b, 704.5g–h: destroyed by the state-based action for lethal damage or
    /// deathtouch damage — not "as the result of an effect" (CR 122.1c).
    DestroyByRule,
    /// CR 610.3. If the card actually reaches exile, it stays there
    /// until this source leaves the battlefield.
    ExileUntilSourceLeaves(ObjectId),
    /// CR 610.3b. Wait for an opponent of this player to become monarch.
    ExileUntilOpponentMonarch(PlayerId),
    /// D-166. Rebound replaced a resolving spell's move to the graveyard.
    /// The trigger remembers the new object ID once the move is committed.
    Rebound {
        upkeep: AbilityId,
    },
    /// CR 701.9c, 701.50d. A discard that counts towards one counter
    /// placement. A replacement may reveal it on the way to a hidden zone.
    Connive {
        permanent: ObjectId,
        revealed: bool,
    },
    /// CR 704.5m, 400.7f (2026-11-06). Separate from moving by another
    /// effect after the enchanted permanent has already left.
    UnattachedAura,
    /// CR 702.62a. This move to exile carries N time counters.
    Suspend {
        n: u32,
    },
    /// CR 702.185b. Exile by warp's delayed trigger.
    Warp {
        source: ObjectId,
        permission: AbilityId,
    },
    /// CR 702.35c, 400.7k. Follow a discarded card only if it wasn't cast.
    MadnessUncast,
    /// CR 702.143a. If the card reaches exile it does so face down.
    Foretell,
    /// CR 702.49c. The defender was fixed on payment.
    Ninjutsu(DamageTarget),
    /// CR 702.110b. A sacrifice for a particular exploit ability.
    /// Include the creature's controller as of that sacrifice (or LKI).
    Exploit {
        source: ObjectId,
        creature_controller: Option<PlayerId>,
    },
    /// CR 702.75a. Conceal only a completed move to exile.
    Hideaway {
        source: ObjectId,
        ability: card_model::AbilityId,
        viewer: PlayerId,
    },
    /// CR 406.3. A private exile without any viewing permission.
    ExileFaceDown,
    /// CR 607.2a. Link only when the move actually reaches exile.
    LinkedExile {
        source: ObjectId,
        ability: card_model::AbilityId,
    },
    /// D-481. The controlling player's chosen exile effect.
    SearchGrant(PlayerId),
    /// CR 701.65a. Only actual moves to exile grant permission.
    Airbend,
    /// CR 305.1. A successful land play grants an ability to that land.
    PlayLandGranted {
        source: ObjectId,
        grant: AbilityId,
    },
    /// D-971. A returning creature gains a +1/+1 counter.
    /// A returning planeswalker gains a loyalty counter.
    CreatureAndLoyaltyCounters {
        source: ObjectId,
    },
    /// CR 614.12. This entry alone carries a conditional counter.
    CounterOnEntryIf {
        as_type: card_model::CardType,
        kind: CounterKind,
        source: ObjectId,
    },
    /// CR 701.17. Keep the cause when the destination changes.
    Mill,
    /// CR 701.9c. Discarded by an effect, including at random.
    EffectDiscard {
        revealed: bool,
    },
    /// CR 303.4f. The effect putting this Aura onto the battlefield
    /// allows only a creature to be enchanted this way.
    EnchantCreature,
    /// CR 400.7j. If a chosen permanent reaches exile, associate
    /// the new card with the activation that paid for it.
    ExileForActivation(ObjectId),
    /// CR 702.99. Bind the resulting card in exile to this bearer.
    Encode {
        bearer: ObjectId,
        trigger: u16,
    },
    /// CR 508.4. A specified player or a walker they control.
    EnterAgainstDefenderOrWalker(PlayerId),
    /// CR 603.11. A land played using a particular linked permission.
    PlayLinkedLand {
        source: ObjectId,
        ability: AbilityId,
    },
    /// D-1543. Retain a single viewer independently of the class.
    ExileLinkedPrivate {
        source: ObjectId,
        ability: AbilityId,
        viewer: PlayerId,
    },
    /// CR 702.167c. Activation paying the price, then the
    /// activation (or copy) whose return actually succeeded.
    CraftMaterial(ObjectId),
    Crafted(ObjectId),
}

impl MoveCause {
    pub(crate) fn effect_discard(self) -> bool {
        matches!(self, Self::EffectDiscard { .. } | Self::Connive { .. })
    }
    pub(crate) fn revealed_discard(self) -> bool {
        matches!(
            self,
            Self::EffectDiscard { revealed: true }
                | Self::Connive { revealed: true, .. }
                | Self::RevealedDiscard { .. }
        )
    }
    /// Is the permanent being destroyed (CR 701.8b)?
    pub fn destroys(self) -> bool {
        matches!(
            self,
            MoveCause::Destroy | MoveCause::DestroyNoRegen | MoveCause::DestroyByRule
        )
    }

    /// Destroyed as the result of an effect ("destroy", CR 122.1c), not by a rule.
    pub fn destroyed_by_effect(self) -> bool {
        matches!(self, MoveCause::Destroy | MoveCause::DestroyNoRegen)
    }
}

fn default_counter_effect() -> bool {
    true
}

/// A game event that hasn't happened yet (CR 614.1: replacement effects watch for events
/// that *would* happen).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Proposed {
    Move {
        object: ObjectId,
        to: Zone,
        position: LibraryPosition,
        controller: Option<PlayerId>,
        cause: MoveCause,
        /// CR 702.35a. Preserve the discard cause (cycling or
        /// conniving) while remembering which replacement applied.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        madness: Option<AbilityId>,
        /// CR 701.9. An opposing spell or ability instructed this
        /// discard. Keep its controller across replacement choices.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        discarded_by: Option<PlayerId>,
        /// CR 723.3a. This permanent will enter prepared.
        #[serde(default, skip_serializing_if = "is_false")]
        prepared: bool,
        /// Enters the battlefield tapped / with counters (CR 614.1c–d, 122.6).
        tapped: bool,
        counters: Vec<(CounterKind, u32)>,
        /// Shuffle its new library afterwards ("shuffle it into its owner's library").
        shuffle: bool,
        /// An Aura or Equipment entering attached to this object
        /// (CR 303.4, 301.5). Equipment may still fail to attach.
        attach_to: Option<Target>,
        /// CR 713. One proposal and one set of replacement effects.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        meld: Option<crate::meld::MeldMove>,
        /// The face it enters the stack or battlefield with (CR 712.9: a land face played);
        /// 0 for the default (`actions::GameAction::MoveZone`).
        #[serde(default, skip_serializing_if = "is_zero")]
        face: u8,
        /// It enters as a copy (CR 707.5, 614.1c): its copiable values.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        copy: Option<alloc::boxed::Box<crate::copy::Copiable>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        entering: Option<alloc::boxed::Box<crate::effects::EnteringEffect>>,
    },
    Damage {
        source: ObjectId,
        deathtouch: bool,
        /// CR 702.15b: the source has lifelink.
        lifelink: bool,
        target: DamageTarget,
        amount: u32,
        combat: bool,
        /// What else the source's damage does (CR 120.3b, d, g): infect, wither, toxic.
        /// Serialized only when it has any.
        #[serde(default, skip_serializing_if = "DamageTraits::is_plain")]
        traits: DamageTraits,
        /// The source as it last existed, when it has left the zone it was in (CR 608.2h,
        /// 113.7a): what protection judges it by (CR 702.16e, D-108). `None` while it is
        /// still there (then it is judged as it is). Serialized only when set.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_lki: Option<alloc::boxed::Box<crate::layers::Characteristics>>,
    },
    Draw {
        player: PlayerId,
    },
    CreateTokens {
        /// CR 122.6a. Each token enters with these counters.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        initial_counters: Vec<(CounterKind, u32)>,
        /// CR 303.4i. The specified host for each legal attachment.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attach_to: Option<Target>,
        /// CR 111.3. Size supplied for tokens of the first kind.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token_pt: Option<(i32, i32)>,
        token: CardDefId,
        count: u32,
        controller: PlayerId,
        /// Other kinds of tokens created by the same event — added or substituted by
        /// replacement effects ("those tokens plus a Food token", "instead create a Clue, a
        /// Food and a Treasure"), so that further effects see one event (CR 616.1f, D-073).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        more: Vec<(CardDefId, u32)>,
        /// "Create a tapped token": all tokens made by this instruction
        /// enter tapped, including extra or substituted tokens.
        #[serde(default, skip_serializing_if = "is_false")]
        tapped: bool,
        /// CR 509.4. The attacker to block, including for additional tokens.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        blocking: Option<ObjectId>,
        /// Only a creature can enter attacking (CR 508.4).
        #[serde(default, skip_serializing_if = "is_false")]
        attacking: bool,
        /// The tokens are copies (CR 707, 111.12): of what, and what comes with them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        copy: Option<alloc::boxed::Box<TokenCopy>>,
    },
    PutCounters {
        /// CR 122.6: who puts them there, distinct from the object's controller.
        /// Absent only on a legacy save with the event already in flight.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<PlayerId>,
        /// CR 614.16: a resolving instruction, or a placement another
        /// replacement has made into an effect. Older saves treated all
        /// placements as effects.
        #[serde(default = "default_counter_effect")]
        from_effect: bool,
        object: ObjectId,
        kind: CounterKind,
        count: u32,
    },
    GainLife {
        player: PlayerId,
        amount: u32,
    },
    LoseLife {
        player: PlayerId,
        amount: u32,
    },
    /// Not replaceable in M2 (no "can't lose" cards yet; CR 704.7 noted).
    LoseGame {
        player: PlayerId,
        reason: LossReason,
    },
    /// Removing counters by an effect (CR 122.1) or a state-based action.
    RemoveCounters {
        object: ObjectId,
        kind: CounterKind,
        n: u32,
    },
    /// CR 704.5d (not replaceable).
    CeaseToExist {
        object: ObjectId,
    },
    /// One token, created by a [`Proposed::CreateTokens`] event whose own replacement
    /// effects have all been applied, entering the battlefield (CR 111.2, 616.1g: entering
    /// is an event contained in creating it). What modifies how a permanent enters applies
    /// to it as to a card moved there (CR 111.6, 614.1c–d, 614.12): judged as the token
    /// would exist on the battlefield (D-073).
    TokenEnters {
        /// CR 111.2. Set only if an entry replacement changed control.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        creator: Option<PlayerId>,
        /// CR 723.3a. Includes token copies of preparation cards.
        #[serde(default, skip_serializing_if = "is_false")]
        prepared: bool,
        /// CR 111.3. Size supplied for tokens of the first kind.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token_pt: Option<(i32, i32)>,
        token: CardDefId,
        controller: PlayerId,
        tapped: bool,
        /// CR 509.4. Check combat membership after all entries.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        blocking: Option<ObjectId>,
        /// It enters attacking (CR 508.4): its controller chooses what it attacks once it is
        /// on the battlefield and a combat is going on.
        #[serde(default, skip_serializing_if = "is_false")]
        attacking: bool,
        counters: Vec<(CounterKind, u32)>,
        /// A token that's a copy (CR 707.2): what it copied, and what comes with it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        copy: Option<alloc::boxed::Box<TokenCopy>>,
        /// The chosen or specified attachment (CR 303.4f, i).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        attach_to: Option<Target>,
        /// Riot can give an entering token haste (CR 702.136).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        entering: Option<alloc::boxed::Box<crate::effects::EnteringEffect>>,
    },
    /// CR 701.19a, 614.8: what a regeneration shield makes of the permanent's destruction —
    /// all damage marked on it is removed, its controller taps it, and if it's an
    /// attacking or blocking creature it is removed from combat.
    Regenerate {
        object: ObjectId,
    },
    /// CR 122.1: `count` counters of `kind` put on (given to) `player` — poison, energy,
    /// experience (CR 614.1a: "if you would get one or more {E}").
    PlayerCounters {
        player: PlayerId,
        kind: CounterKind,
        count: u32,
        /// CR 120.3b,g and 701.34a. The player giving these counters.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<PlayerId>,
    },
    /// CR 122.1c: what a shield counter makes of `object`'s destruction or of damage to it
    /// — a shield counter is removed (once for every such event of one batch: they happen
    /// at once, and the counters are one effect). Not replaceable.
    ShieldCounterUsed {
        object: ObjectId,
        /// No damage was prevented for an unpreventable hit.
        instead_of: Option<crate::events::Instead>,
    },
    /// CR 701.16a: performed with the investigation's replaceable `CreateTokens`.
    /// Its occurrence is independent of how many tokens that event creates.
    Investigated {
        player: PlayerId,
    },
    /// CR 614.10: the active player's untap step would begin.
    UntapStep {
        player: PlayerId,
    },
    /// CR 614.10: the active player's upkeep would begin.
    UpkeepStep {
        player: PlayerId,
    },
    /// CR 726.1. A single player becomes monarch.
    BecomeMonarch {
        player: PlayerId,
    },
    /// CR 122.1, 608.2f. A player loses counters in a batch.
    RemovePlayerCounters {
        player: PlayerId,
        kind: CounterKind,
        n: u32,
    },
    /// CR 702.89a. Clear marked damage in this batch. The Aura's
    /// destruction goes through the replacement queue separately.
    UmbraArmor {
        object: ObjectId,
        aura: ObjectId,
    },
    /// CR 614.10. A specific extra turn would begin.
    ExtraTurn {
        player: PlayerId,
    },
    /// CR 614.10. Occurs before the step's own triggers or draw.
    DrawStep {
        player: PlayerId,
    },
    /// CR 106.12b. Types are fixed before multipliers apply.
    ProduceMana {
        /// Who tapped the permanent, even if another player gets the mana.
        player: PlayerId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        recipient: Option<PlayerId>,
        source: ObjectId,
        /// D-581. Characteristics of a source sacrificed for mana.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source_lki: Option<alloc::boxed::Box<crate::layers::Characteristics>>,
        basic_land: bool,
        units: Vec<crate::mana::ManaType>,
        carried: Option<card_model::AbilityId>,
        chosen: Option<card_model::Chosen>,
        factor: u32,
        /// D-019. The fewest colorless units that still allow payment.
        #[serde(default, skip_serializing_if = "is_zero_u32")]
        min_output: u32,
    },
    /// CR 500.5. A single player's unspent mana, minus any retained
    /// types. A conversion replaces this loss at most once.
    LoseMana {
        player: PlayerId,
        keep: [bool; 6],
        convert: Option<card_model::ManaType>,
    },
    /// CR 701.34a. Modify the count before the first selection.
    Proliferate {
        player: PlayerId,
        times: u32,
    },
    /// CR 701.17a. Replace the amount before individual moves.
    Mill {
        player: PlayerId,
        count: u32,
        order: bool,
    },
    /// CR 702.179a–d. Combine simultaneous state-based actions.
    IncreaseSpeed {
        player: PlayerId,
    },
    /// D-809. CR 120.4c. A loss from this player's simultaneous
    /// damage. Other results may add life in the same event.
    DamageLifeLoss {
        player: PlayerId,
        amount: u32,
        gain: u32,
    },
    /// D-813. Commit the exchange's other side with the life change.
    SetBaseStat {
        object: ObjectId,
        controller: PlayerId,
        card: CardDefId,
        stat: card_model::CreatureStat,
        value: i32,
    },
    /// CR 706.6. One event for the entire instruction. Each extra
    /// die also means one more lowest result to ignore.
    RollDice {
        player: PlayerId,
        k: usize,
        roll: alloc::boxed::Box<card_model::DiceRoll>,
        extra: u32,
    },
    /// CR 121.2a, 121.6b. Only an entire instruction can be replaced
    /// as a group. The remainder waits for each individual draw.
    DrawCards {
        player: PlayerId,
        count: crate::events::DrawCount,
        /// Decision and event counters before the previous draw.
        /// None means the instruction has not yet begun.
        previous: Option<(u64, u64)>,
    },
    /// CR 614.5, 705.2. Each replacement affects each original
    /// flip in the same way. Never pool the alternatives.
    FlipCoins {
        player: PlayerId,
        k: usize,
        count: Option<u32>,
        no_call: bool,
        won_or_heads: alloc::boxed::Box<card_model::Effect>,
        lost_or_tails: alloc::boxed::Box<card_model::Effect>,
        doublers: u32,
    },
    /// CR 118.11, 119.4. Replacement can change the loss without
    /// changing the price paid for the spell, ability or instruction.
    PayLife {
        player: PlayerId,
        price: u32,
        amount: u32,
    },
    /// CR 614.5, 705.2. Keep each original flip paired with its
    /// permanent, even when multiple alternatives must be sampled.
    FlipForDestruction {
        player: PlayerId,
        objects: Vec<ObjectId>,
        doublers: u32,
    },
    /// CR 705.2. The same replacements apply to each successive
    /// flip. Only a win and a decision to continue allow another.
    FlipUntilStop {
        player: PlayerId,
        k: usize,
        rewards: Vec<card_model::Effect>,
        doublers: u32,
    },
    /// CR 614.10. A main or combat phase before any step begins.
    Phase {
        player: PlayerId,
        part: card_model::TurnPart,
    },
    /// CR 705.2. A single called flip with a life stake.
    StakedFlip {
        k: usize,
        player: PlayerId,
        stake: u32,
        doublers: u32,
    },
    /// CR 500.7. A turn added by a replacement to this batch.
    /// Skip effects apply later, when the turn would actually begin.
    GrantExtraTurn {
        player: PlayerId,
    },
}

/// What a source's damage does besides being dealt (CR 120.3), from the source's
/// characteristics as the damage is dealt (or as it last existed, CR 702.90d, 702.80b).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DamageTraits {
    /// CR 702.90b–c: to a player, poison counters instead of loss of life; to a creature,
    /// -1/-1 counters instead of marked damage.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub infect: bool,
    /// CR 702.80a: to a creature, -1/-1 counters instead of marked damage.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub wither: bool,
    /// CR 702.164b–c: the total toxic value; combat damage to a player also gives that many
    /// poison counters.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub toxic: u32,
}

fn is_zero_u32(n: &u32) -> bool {
    *n == 0
}

impl DamageTraits {
    pub fn of(c: &crate::layers::Characteristics) -> DamageTraits {
        DamageTraits {
            infect: c.has(card_model::Keyword::Infect),
            wither: c.has(card_model::Keyword::Wither),
            toxic: card_model::Keyword::total_toxic(&c.keywords),
        }
    }

    pub fn is_plain(&self) -> bool {
        *self == DamageTraits::default()
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// CR 508.4, 702.116a, 702.141a. One simultaneous creation event, with some tokens
/// assigned per opponent and possibly additional tokens made just
/// once for the whole batch (D-224). Keep the distinction across
/// replacements, even if two groups have identical counts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerOpponent {
    /// Eligible defenders, narrowed to one when a token is assigned.
    pub opponents: Vec<PlayerId>,
    /// D-851. The player is specified, excluding planeswalkers.
    #[serde(default, skip_serializing_if = "is_false")]
    pub players_only: bool,
    /// Number assigned per opponent, parallel to [`token_kinds`].
    pub assigned: Vec<u32>,
}

/// Tokens created as copies (CR 707.2): their copiable values, and what else the
/// instruction that creates them says about each of them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenCopy {
    /// CR 702.128b. About this creation event, not a copiable value.
    #[serde(default, skip_serializing_if = "is_false")]
    pub embalmed: bool,
    /// CR 707.2. Only the copies have these values. The same
    /// instruction may create other tokens with their own values.
    pub values: Option<crate::copy::Copiable>,
    pub tapped: bool,
    /// The token copies enter attacking (CR 508.4).
    #[serde(default, skip_serializing_if = "is_false")]
    pub attacking: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(alias = "myriad")]
    pub per_opponent: Option<PerOpponent>,
    /// Not copiable (CR 707.2): keywords each token gains for as long as it is on the
    /// battlefield ("that token gains haste").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gains: Vec<card_model::Keyword>,
    /// The source of the spell or ability that creates them, its controller, and the card
    /// its text is written on (CR 611.2).
    pub source: ObjectId,
    pub controller: PlayerId,
    pub card: CardDefId,
}

impl Proposed {
    /// CR 400.7d, 701.6a. An entry from the stack can be an
    /// uncast entry when a counterspell puts the card into play.
    fn countered(&self) -> bool {
        matches!(
            self,
            Self::Move {
                cause: MoveCause::Countered,
                ..
            }
        )
    }

    pub(crate) fn entering_spell<'a>(
        &self,
        st: &'a GameState,
    ) -> Option<&'a crate::stack::StackObject> {
        match self {
            Self::Move {
                object,
                to: Zone::Battlefield,
                ..
            } if !self.countered() => st.stack_object(*object),
            _ => None,
        }
    }

    pub(crate) fn pay_life(player: PlayerId, price: u32) -> Self {
        Self::PayLife {
            player,
            price,
            amount: price,
        }
    }

    /// CR 121.2. Keep the count compact until each draw is needed.
    pub(crate) fn draws(player: PlayerId, count: u32) -> Option<Self> {
        match count {
            0 => None,
            1 => Some(Self::Draw { player }),
            _ => Some(Self::DrawCards {
                player,
                count: crate::events::DrawCount::Fixed(count),
                previous: None,
            }),
        }
    }

    pub(crate) fn exponential_draws(player: PlayerId, exponent: u32) -> Self {
        match 1u32.checked_shl(exponent) {
            Some(count) => Self::draws(player, count).expect("a power of two is positive"),
            None => Self::DrawCards {
                player,
                count: crate::events::DrawCount::TwoToPower {
                    exponent,
                    completed: 0,
                },
                previous: None,
            },
        }
    }

    /// CR 119.5. Determine the difference now, then handle that
    /// gain or loss through the ordinary replacement pipeline.
    pub(crate) fn set_life(st: &GameState, player: PlayerId, total: i32) -> Option<Self> {
        let current = st.player(player).life;
        let amount = current.abs_diff(total);
        match total.cmp(&current) {
            core::cmp::Ordering::Greater => Some(Self::GainLife { player, amount }),
            core::cmp::Ordering::Less => Some(Self::LoseLife { player, amount }),
            core::cmp::Ordering::Equal => None,
        }
    }

    /// CR 701.9. Only a resolving spell or ability can be this cause.
    pub(crate) fn note_discard_cause(&mut self, st: &GameState, by: PlayerId) {
        if let Proposed::Move {
            object,
            cause,
            discarded_by,
            ..
        } = self
            && (cause.effect_discard() || *cause == MoveCause::Discard)
            && st.object(*object).owner != by
        {
            *discarded_by = Some(by);
        }
    }

    /// A plain move with no entering modifications.
    pub fn moving(object: ObjectId, to: Zone, cause: MoveCause) -> Self {
        Proposed::Move {
            object,
            to,
            position: LibraryPosition::Top,
            controller: None,
            cause,
            meld: None,
            madness: None,
            discarded_by: None,
            prepared: false,
            tapped: false,
            counters: Vec::new(),
            shuffle: false,
            attach_to: None,
            face: 0,
            copy: None,
            entering: None,
        }
    }
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// The face `object` would have up on the battlefield after a move to it with `face`
/// (CR 712.10–712.11): what its own "enters" replacement effects are read from (CR 614.12).
pub(crate) fn entering_face(st: &GameState, object: ObjectId, face: u8) -> u8 {
    let o = st.object(object);
    match face {
        0 if o.zone == Zone::Stack => o.face,
        f => f,
    }
}

/// Identifies one replacement/prevention effect, so it applies at most once per event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RepKey {
    /// Replacement ability `ability` of `source` (a permanent, or the entering object
    /// itself); `nth` tells apart the times `source` has that ability.
    Static {
        source: ObjectId,
        ability: AbilityId,
        nth: u8,
    },
    /// A prevention shield (CR 615.7).
    Shield(u32),
    /// A whole hit from one source (CR 615.8). Never divide this
    /// shield among simultaneous sources as a finite amount.
    Reflect(u32),
    /// Ability `index` of lasting effect `id` (CR 611.2).
    Lasting { id: u32, index: u8 },
    /// CR 903.9b: "If a commander would be put into its owner's hand or library from
    /// anywhere, its owner may put it into the command zone instead." Optional; a rule, not an
    /// ability of any object.
    CommanderReturn,
    /// CR 122.1c: the shield counters on `object`.
    ShieldCounter { object: ObjectId },
    /// CR 122.1h: the finality counters on `object`.
    FinalityCounter { object: ObjectId },
    /// CR 702.16e: the protection of the permanent or player `target` — a prevention effect
    /// that prevents all the damage an event would deal it from a source with a quality it
    /// has protection from (one for all its protection abilities: each prevents all of it).
    Protection { target: Target },
    /// D-1040. A replacement supplied by the return instruction.
    EntryCounter { object: ObjectId, kind: CounterKind },
    /// D-971. A dual-typed entrant receives both together.
    EntryBothCounters { object: ObjectId },
    /// CR 716.3d. Exile this resolving Adventure and allow later play.
    ResolveAdventure { spell: ObjectId },
    /// CR 721.3d. Shuffle this resolving Omen into its owner's library.
    ResolveOmen { spell: ObjectId },
}

impl RepKey {
    /// Optional effects may be declined. For CR 903.9b the commander
    /// owner decides even if another player orders the replacements.
    pub fn optional(self) -> bool {
        matches!(self, RepKey::CommanderReturn)
    }
}

/// A proposed event plus the effects already applied to it (CR 614.5).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub event: Proposed,
    pub applied: Vec<RepKey>,
}

/// CR 616.1: the player who chooses among effects modifying this event — the affected
/// object's controller (its owner if it has no controller), or the affected player.
pub fn affected_player(st: &GameState, ev: &Proposed) -> PlayerId {
    let of = |o: ObjectId| {
        st.objects
            .get(&o)
            .map(|x| match x.zone {
                Zone::Battlefield => crate::layers::controller_of(st, x.id),
                Zone::Stack => x.controller,
                _ => x.owner,
            })
            .unwrap_or(st.turn.active)
    };
    match ev {
        Proposed::Move { object, .. }
        | Proposed::PutCounters { object, .. }
        | Proposed::RemoveCounters { object, .. }
        | Proposed::CeaseToExist { object }
        | Proposed::Regenerate { object }
        | Proposed::UmbraArmor { object, .. }
        | Proposed::SetBaseStat { object, .. }
        | Proposed::ShieldCounterUsed { object, .. } => of(*object),
        Proposed::Damage { target, .. } => match target {
            DamageTarget::Player(p) => *p,
            DamageTarget::Object(o) => of(*o),
        },
        Proposed::Draw { player }
        | Proposed::DrawCards { player, .. }
        | Proposed::Mill { player, .. }
        | Proposed::FlipCoins { player, .. }
        | Proposed::FlipForDestruction { player, .. }
        | Proposed::StakedFlip { player, .. }
        | Proposed::FlipUntilStop { player, .. }
        | Proposed::RollDice { player, .. }
        | Proposed::LoseMana { player, .. }
        | Proposed::Proliferate { player, .. }
        | Proposed::ProduceMana { player, .. }
        | Proposed::Investigated { player }
        | Proposed::UntapStep { player }
        | Proposed::IncreaseSpeed { player }
        | Proposed::BecomeMonarch { player }
        | Proposed::UpkeepStep { player }
        | Proposed::GrantExtraTurn { player }
        | Proposed::ExtraTurn { player }
        | Proposed::DrawStep { player }
        | Proposed::Phase { player, .. }
        | Proposed::RemovePlayerCounters { player, .. }
        | Proposed::PlayerCounters { player, .. }
        | Proposed::GainLife { player, .. }
        | Proposed::DamageLifeLoss { player, .. }
        | Proposed::LoseLife { player, .. }
        | Proposed::PayLife { player, .. }
        | Proposed::LoseGame { player, .. } => *player,
        Proposed::CreateTokens { controller, .. } | Proposed::TokenEnters { controller, .. } => {
            *controller
        }
    }
}

/// CR 611.3, 615.12. A prohibition can cover just one of several
/// simultaneous sources. Use the current abilities and controllers.
pub(crate) fn unpreventable(st: &GameState, ev: &Proposed) -> bool {
    use card_model::Unpreventable;
    let Proposed::Damage {
        source,
        combat,
        source_lki,
        ..
    } = ev
    else {
        return false;
    };
    // CR 611.2, 615.12. An earlier instruction can prohibit prevention
    // for this entire turn, independently of the resolving source.
    if crate::effects::lasting_abilities(st)
        .any(|(_, _, a)| matches!(a, AbilityDef::CantPreventDamage(Unpreventable::All)))
    {
        return true;
    }
    // CR 107.3, 707.10. A copy carries X as well as the spell's text.
    if let Some(spell) = st.stack_object(*source)
        && matches!(spell.kind, crate::stack::StackKind::Spell)
        && abilities(st, *source)
            .into_iter()
            .any(|(_, a)| matches!(a, AbilityDef::CantPreventDamageAtX(n) if spell.x >= *n))
    {
        return true;
    }
    let view = crate::layers::view(st);
    st.zones.battlefield.iter().any(|id| {
        let Some(c) = view.get(id) else { return false };
        c.abilities.iter().any(|&ability| {
            let AbilityDef::CantPreventDamage(scope) = st.catalog.ability(ability) else {
                return false;
            };
            match scope {
                Unpreventable::All => true,
                Unpreventable::ByThis => source == id,
                Unpreventable::Combat => *combat,
                Unpreventable::YourCreaturesCombat => {
                    *combat
                        && view
                            .get(source)
                            .or(source_lki.as_deref())
                            .is_some_and(|dealer| {
                                dealer.is(card_model::CardType::Creature)
                                    && dealer.controller == c.controller
                            })
                }
            }
        })
    })
}

/// CR 616.1f. Each replacement resets the production to one
/// colorless. Spend the smallest multipliers needed to bring the
/// remaining replacements into scope, preserving the largest product.
pub(crate) fn colorless_output(
    count: u32,
    reducers: usize,
    factors: impl Iterator<Item = u32>,
) -> Option<u32> {
    if count == 0 || reducers == 0 {
        return None;
    }
    let mut factors: Vec<_> = factors.collect();
    if count == 1 && factors.is_empty() {
        return None;
    }
    factors.sort_unstable();
    let consumed = reducers - usize::from(count >= 2);
    Some(
        factors
            .into_iter()
            .skip(consumed)
            .fold(1, u32::saturating_mul),
    )
}

/// CR 106.12b. One instance per current replacement, even
/// when the permanent has the same ability twice.
pub(crate) fn land_reducers(st: &GameState) -> Vec<ObjectId> {
    let mut out = Vec::new();
    let view = crate::layers::view(st);
    for &source in &st.zones.battlefield {
        for &ability in &view[&source].abilities {
            if matches!(
                st.catalog.ability(ability),
                AbilityDef::Replacement {
                    replaces: Replaces::LandProducesMultiple,
                    ..
                }
            ) {
                out.push(source);
            }
        }
    }
    out
}

/// D-019. A replacement order chosen mid-payment cannot leave
/// the committed cost impossible. Only needed if some orders
/// yield too little and the effect types do not commute.
fn payable_orders(st: &GameState, pending: &Pending, out: &mut Vec<RepKey>, min: u32) {
    let factor = |key: &RepKey| {
        let RepKey::Static { ability, .. } = key else {
            return None;
        };
        match st.catalog.ability(*ability) {
            AbilityDef::Replacement {
                with: ReplaceWith::Scale(card_model::Calc::Times(n)),
                ..
            } => Some(*n),
            _ => None,
        }
    };
    let spent = pending
        .applied
        .iter()
        .filter(|k| factor(k).is_none())
        .count();
    let reducers = land_reducers(st).len().saturating_sub(spent);
    if reducers == 0 {
        return;
    }
    let all = out.clone();
    out.retain(|key| {
        // A multiplier always leaves at least two. The next
        // reducer resets their count, regardless of its size.
        let scale = factor(key).is_some();
        let left = reducers - usize::from(!scale);
        let remaining = all.iter().filter(|k| *k != key).filter_map(factor);
        let maximum = if left == 0 {
            remaining.fold(1, u32::saturating_mul)
        } else {
            colorless_output(if scale { 2 } else { 1 }, left, remaining).unwrap_or(1)
        };
        maximum >= min
    });
}

fn damage_to_chosen_player(a: &AbilityDef) -> bool {
    matches!(
        a,
        AbilityDef::Replacement {
            replaces: Replaces::Damage {
                to: card_model::DamageTo::ChosenPlayerOrPermanents,
                ..
            },
            ..
        }
    )
}

/// CR 608.2f, 707.2. One copy instruction proposes a separate
/// group for each set of copiable values. Sequential instructions
/// run in separate Apply frames, even with the same source.
pub(crate) fn copy_groups(queue: &[Pending]) -> usize {
    let identity = |p: &Pending| match &p.event {
        Proposed::CreateTokens {
            controller,
            copy: Some(c),
            ..
        } => Some((*controller, c.source, c.card)),
        _ => None,
    };
    let Some(group) = queue.first().and_then(identity) else {
        return 1;
    };
    queue
        .iter()
        .take_while(|p| identity(p) == Some(group) && p.applied == queue[0].applied)
        .count()
}

/// CR 716.3d, 721.3d. The rule modifies only the usual final
/// move on resolution. Countered spells and spells that fail to
/// resolve follow the ordinary graveyard path.
fn resolving_rule(st: &GameState, event: &Proposed) -> Option<RepKey> {
    let Proposed::Move {
        object: spell,
        to: Zone::Graveyard,
        cause: MoveCause::Resolve,
        ..
    } = *event
    else {
        return None;
    };
    let o = st.object(spell);
    if o.zone != Zone::Stack || o.face == 0 {
        return None;
    }
    match st.catalog.get(o.card).layout {
        card_model::Layout::Adventure => Some(RepKey::ResolveAdventure { spell }),
        card_model::Layout::Omen => Some(RepKey::ResolveOmen { spell }),
        _ => None,
    }
}

/// Keep the usual direct move when the rule acts alone. Otherwise
/// present the original event and all applicable replacements together.
pub(crate) fn resolving_destination(st: &mut GameState, event: Proposed) -> Proposed {
    let Some(key) = resolving_rule(st, &event) else {
        return event;
    };
    let pending = Pending {
        event,
        applied: Vec::new(),
    };
    if applicable(st, &pending) == [key] {
        apply(st, key, pending.event).expect("a resolving spell changes destination")
    } else {
        pending.event
    }
}

/// Effects that would modify this event now, in stable order (sources by battlefield
/// order, then the entering object, then shields), minus those already applied.
pub fn applicable(st: &GameState, p: &Pending) -> Vec<RepKey> {
    applicable_with_copies(st, p, &[])
}

/// CR 614.16, 616.1f. A replacement can be ordered first even
/// when it only applies to one of the later token models.
pub(crate) fn applicable_with_copies(
    st: &GameState,
    p: &Pending,
    copies: &[Pending],
) -> Vec<RepKey> {
    let matches_event = |who: Bearer<'_>, player, replaces: &Replaces, with: &ReplaceWith| {
        applies(st, who, player, replaces, with, &p.event)
            || (matches!(replaces, Replaces::Tokens { .. } | Replaces::CreateTokens)
                && copies
                    .iter()
                    .any(|other| applies(st, who, player, replaces, with, &other.event)))
    };
    let mut out = Vec::new();
    // CR 615.12. Omit ineffectual prevention choices but keep
    // ordering independent actions alongside damage replacements.
    let can_prevent = !unpreventable(st, &p.event);
    let relevant = |with: &ReplaceWith| {
        can_prevent
            || !matches!(
                with,
                ReplaceWith::Prevent
                    | ReplaceWith::PreventWithFullParty
                    | ReplaceWith::PreventAmount(_)
                    | ReplaceWith::PreventThen { always: false, .. }
            )
    };
    // Permanents, then emblems (CR 114.4: their abilities work from the command zone).
    let sources: Vec<ObjectId> = st
        .zones
        .battlefield
        .iter()
        .copied()
        .chain(crate::effects::emblems(st))
        .collect();
    for source in sources {
        // CLAUDE.md invariant 4: only abilities the source currently has.
        let has = abilities(st, source);
        for (k, (ability, a)) in has.iter().enumerate() {
            let who = Bearer {
                source,
                controller: crate::layers::controller_of(st, source),
                about: &[],
            };
            let linked_player =
                if matches!(p.event, Proposed::Damage { .. }) && damage_to_chosen_player(a) {
                    st.object(source)
                        .linked_player(st.catalog.printed_ability(*ability))
                } else {
                    None
                };
            if let AbilityDef::Replacement { replaces, with } = a
                && relevant(with)
                && matches_event(who, linked_player, replaces, with)
            {
                // An ability the source was given twice is two effects.
                let nth = has[..k].iter().filter(|(b, _)| b == ability).count() as u8;
                out.push(RepKey::Static {
                    source,
                    ability: *ability,
                    nth,
                });
            }
        }
    }
    // What lasting effects carry: "prevent all combat damage that would be dealt this turn".
    for (e, index, a) in crate::effects::lasting_abilities(st) {
        let who = Bearer {
            source: e.source,
            controller: e.controller,
            about: e.about.as_slice(),
        };
        let matches = match a {
            AbilityDef::Replacement { replaces, with } => {
                relevant(with) && matches_event(who, e.affected_player, replaces, with)
            }
            AbilityDef::SkipNextUntapStep => matches!(
                p.event, Proposed::UntapStep { player } if player == e.controller
            ),
            _ => false,
        };
        if matches {
            out.push(RepKey::Lasting {
                id: e.id,
                index: index as u8,
            });
        }
    }
    // CR 614.12, 707.5. Use the entire prospective ability list.
    // As well as removing printed replacements, a battlefield effect
    // can give the entering permanent additional instances of riot.
    if entering_controller(st, &p.event).is_some()
        && let Some((source, _)) = entering_object(&p.event)
        && may_replace_entry(st, &p.event)
        && let Some((prospective, _)) = as_it_would_exist(st, &p.event)
    {
        let read_ahead = prospective
            .abilities
            .iter()
            .position(|&id| st.catalog.ability(id).is_read_ahead());
        for (k, &ability) in prospective.abilities.iter().enumerate() {
            let AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with,
            } = st.catalog.ability(ability)
            else {
                continue;
            };
            // CR 715.3a-b, 702.155c. Use one choice in place of
            // the intrinsic first lore counter. Keep independent
            // effects that add further counters, even of that kind.
            if let Some(first) = read_ahead {
                match with {
                    ReplaceWith::ReadAhead if k != first => continue,
                    ReplaceWith::EntersWithCounters {
                        kind: CounterKind::LORE,
                        n: 1,
                    } if !ability.granted && ability.index == 0 => continue,
                    _ => {}
                }
            }
            // D-074. Optional "only if you" costs for token copies
            // still need a separate decline branch.
            if source == crate::copy::ENTERING_TOKEN
                && matches!(with, ReplaceWith::EntersOnlyIfYou(act) if !matches!(act,card_model::AsEnters::SacrificeLands{..}))
            {
                continue;
            }
            if !entering_unchanged(st, with, &p.event) {
                // CR 614.5, 702.136b. Two copies of one granter can
                // give the same ability ID to this object twice.
                let nth = prospective.abilities[..k]
                    .iter()
                    .filter(|a| **a == ability)
                    .count() as u8;
                out.push(RepKey::Static {
                    source,
                    ability,
                    nth,
                });
            }
        }
    }
    // CR 113.6b: "if this card would be put into a graveyard from anywhere" works wherever
    // the card is (on the battlefield it is one of the abilities above).
    if let Proposed::Move {
        object,
        to: Zone::Graveyard,
        ..
    } = &p.event
        && st
            .objects
            .get(object)
            .is_some_and(|o| o.zone != Zone::Battlefield)
    {
        // The face it has up there: off the battlefield and stack only its front face
        // (CR 712.6a).
        for (i, a) in st.card_def(*object).abilities.iter().enumerate() {
            if let AbilityDef::Replacement {
                replaces: Replaces::ThisToGraveyard,
                ..
            } = a
            {
                out.push(RepKey::Static {
                    source: *object,
                    ability: AbilityId::printed(st.face_card(*object), i as u16),
                    nth: 0,
                });
            }
        }
    }
    // CR 702.27a. Buyback applies only as this spell resolves, not
    // if countered or if every target has become illegal (CR 608.2b).
    if let Proposed::Move {
        object,
        to: Zone::Graveyard,
        cause: MoveCause::Resolve,
        ..
    } = &p.event
        && st
            .stack_object(*object)
            .is_some_and(|s| s.optional == Some(card_model::OptionalCostKind::Buyback))
        && let Some((ability, _)) = abilities(st, *object).into_iter().find(|(_, a)| {
            matches!(
                a,
                AbilityDef::OptionalCost {
                    kind: card_model::OptionalCostKind::Buyback,
                    ..
                }
            )
        })
    {
        out.push(RepKey::Static {
            source: *object,
            ability,
            nth: 0,
        });
    }
    // CR 702.35a. A mandatory destination change for a discard
    // from hand. A different replacement may already have moved it
    // away from the graveyard (CR 616.1).
    if let Proposed::Move {
        object,
        to: Zone::Graveyard,
        cause:
            MoveCause::Discard
            | MoveCause::EffectDiscard { .. }
            | MoveCause::Cycle
            | MoveCause::Connive { .. },
        ..
    } = &p.event
        && st.objects.get(object).is_some_and(|o| o.zone == Zone::Hand)
        && let Some((ability, _)) = abilities(st, *object)
            .into_iter()
            .find(|(_, a)| a.madness_trigger_index().is_some())
    {
        out.push(RepKey::Static {
            source: *object,
            ability,
            nth: 0,
        });
    }
    // CR 702.88a,c: a spell cast from your hand resolving into your
    // graveyard. Its controller chooses between rebound and any competing
    // replacements. Multiple instances on the same spell are redundant.
    if let Proposed::Move {
        object,
        to: Zone::Graveyard,
        cause: MoveCause::Resolve,
        ..
    } = &p.event
        && let Some(o) = st.objects.get(object)
        && o.zone == Zone::Stack
        && o.arrived.cast.is_some_and(|c| c.from == Zone::Hand)
        && o.owner == o.controller
        && let Some((ability, _)) = abilities(st, *object)
            .into_iter()
            .find(|(_, a)| matches!(a, AbilityDef::Rebound { .. }))
    {
        out.push(RepKey::Static {
            source: *object,
            ability,
            nth: 0,
        });
    }
    // CR 702.127a. Any cast from a graveyard qualifies, even
    // if a different ability granted permission. CR 707.10:
    // a copy put directly onto the stack was never cast.
    if let Proposed::Move { object, to, .. } = &p.event
        && *to != Zone::Exile
        && let Some(o) = st.objects.get(object)
        && o.zone == Zone::Stack
        && !o.spell_copy
        && o.arrived.cast.is_some_and(|c| c.from == Zone::Graveyard)
        && let Some((ability, _)) = abilities(st, *object).into_iter().find(|(_, a)| {
            matches!(a, AbilityDef::Aftermath)
                || (matches!(a, AbilityDef::JumpStart)
                    && o.arrived.cast.is_some_and(|c| c.jump_started))
        })
    {
        out.push(RepKey::Static {
            source: *object,
            ability,
            nth: 0,
        });
    }
    // CR 702.34a: "If the flashback cost was paid, exile this card instead of putting it
    // anywhere else any time it would leave the stack."
    if let Proposed::Move { object, to, .. } = &p.event
        && *to != Zone::Exile
        && let Some(ability) = crate::frames::altcost::exiled_on_leaving(st, *object)
    {
        out.push(RepKey::Static {
            source: *object,
            ability,
            nth: 0,
        });
    }
    if let Proposed::Damage {
        source,
        target,
        amount,
        source_lki,
        ..
    } = &p.event
        && *amount > 0
        && can_prevent
    {
        let t = match target {
            DamageTarget::Player(q) => Target::Player(*q),
            DamageTarget::Object(o) => Target::Object(*o),
        };
        // CR 702.16e: protection from the source's quality prevents it (a prevention effect,
        // CR 615.1, chosen among the others like any, CR 616.1).
        if crate::protection::prevents_damage(st, *source, source_lki.as_deref(), t) {
            out.push(RepKey::Protection { target: t });
        }
        for sh in &st.shields {
            if sh.target == t && sh.remaining > 0 && !sh.regenerate {
                match &sh.reflection {
                    Some(r) if r.chosen == *source => out.push(RepKey::Reflect(sh.id)),
                    Some(_) => {}
                    None => out.push(RepKey::Shield(sh.id)),
                }
            }
        }
    }
    // CR 701.19a, 614.8: a regeneration shield replaces the permanent's destruction —
    // by an effect that says "destroy" or by lethal damage or deathtouch (CR 701.8b) —
    // unless it "can't be regenerated" (CR 701.19c).
    if let Proposed::Move {
        object,
        to: Zone::Graveyard,
        cause: MoveCause::Destroy | MoveCause::DestroyByRule,
        ..
    } = &p.event
        && st
            .objects
            .get(object)
            .is_some_and(|o| o.zone == Zone::Battlefield)
        && can_be_regenerated(st, *object)
    {
        for sh in &st.shields {
            if sh.regenerate && sh.target == Target::Object(*object) && sh.remaining > 0 {
                out.push(RepKey::Shield(sh.id));
            }
        }
    }
    // CR 122.1c: a permanent's shield counters — "If this permanent would be destroyed as
    // the result of an effect, instead remove a shield counter from it" and "If damage would
    // be dealt to this permanent, prevent that damage and remove a shield counter from it".
    let on_battlefield_with = |o: &ObjectId, k: CounterKind| {
        st.objects
            .get(o)
            .is_some_and(|x| x.zone == Zone::Battlefield && x.counters_of(k) > 0)
    };
    match &p.event {
        Proposed::Move {
            object,
            to: Zone::Graveyard,
            cause,
            ..
        } if cause.destroyed_by_effect() && on_battlefield_with(object, CounterKind::SHIELD) => {
            out.push(RepKey::ShieldCounter { object: *object })
        }
        Proposed::Damage {
            target: DamageTarget::Object(object),
            amount,
            ..
        } if *amount > 0 && on_battlefield_with(object, CounterKind::SHIELD) => {
            out.push(RepKey::ShieldCounter { object: *object })
        }
        _ => {}
    }
    // CR 122.1h: "If this permanent would be put into a graveyard from the battlefield, exile
    // it instead."
    if let Proposed::Move {
        object,
        to: Zone::Graveyard,
        ..
    } = &p.event
        && on_battlefield_with(object, CounterKind::FINALITY)
    {
        out.push(RepKey::FinalityCounter { object: *object });
    }
    if let Some(rule) = resolving_rule(st, &p.event) {
        out.push(rule);
    }
    // CR 903.9b
    if let Proposed::Move {
        object,
        to: Zone::Hand | Zone::Library,
        meld,
        ..
    } = &p.event
        && !matches!(meld, Some(crate::meld::MeldMove::CardsExiled { .. }))
        && st.is_commander(*object)
    {
        out.push(RepKey::CommanderReturn);
    }
    // CR 614.12. A type condition on this one move is independent
    // of the entrant's own abilities. Copy choices below have priority.
    if let Proposed::Move {
        object,
        to: Zone::Battlefield,
        cause:
            cause @ (MoveCause::CounterOnEntryIf { .. } | MoveCause::CreatureAndLoyaltyCounters { .. }),
        ..
    } = &p.event
        && !p.applied.iter().any(|k| {
            matches!(
                k,
                RepKey::EntryCounter { .. } | RepKey::EntryBothCounters { .. }
            )
        })
        && let Some((c, _)) = as_it_would_exist(st, &p.event)
    {
        let object = *object;
        match *cause {
            MoveCause::CounterOnEntryIf { as_type, kind, .. } if c.is(as_type) => {
                out.push(RepKey::EntryCounter { object, kind })
            }
            MoveCause::CreatureAndLoyaltyCounters { .. } => {
                match (
                    c.is(card_model::CardType::Creature),
                    c.is(card_model::CardType::Planeswalker),
                ) {
                    (true, true) => out.push(RepKey::EntryBothCounters { object }),
                    (true, false) => out.push(RepKey::EntryCounter {
                        object,
                        kind: CounterKind::PlusOne,
                    }),
                    (false, true) => out.push(RepKey::EntryCounter {
                        object,
                        kind: CounterKind::LOYALTY,
                    }),
                    (false, false) => {}
                }
            }
            _ => {}
        }
    }
    out.retain(|k| !p.applied.contains(k));
    if out.len() > 1
        && let Proposed::ProduceMana {
            min_output: min @ 2..,
            ..
        } = p.event
    {
        payable_orders(st, p, &mut out, min);
    }
    // CR 616.1b. Resolve control before copy effects and other entries.
    let control = |k: &RepKey| matches!(*k,RepKey::Static{ability,..} if matches!(st.catalog.ability(ability),AbilityDef::Replacement{with:ReplaceWith::EntersUnderOpponent,..}));
    if out.iter().any(control) {
        out.retain(control);
        return out;
    }
    // CR 616.1c. Decide whether it enters as a copy before offering
    // e.g. riot. The copy may have a different set of abilities.
    let copy = |k: &RepKey| copy_replacement(st, *k).is_some();
    if out.iter().any(copy) {
        out.retain(copy);
    }
    out
}

/// CR 616.1c. Only entry replacements that make the entrant a copy.
pub(crate) fn copy_replacement(st: &GameState, key: RepKey) -> Option<&ReplaceWith> {
    let ability = match key {
        RepKey::Static { ability, .. } => ability,
        RepKey::Lasting { id, index } => *st
            .lasting
            .iter()
            .find(|e| e.id == id)?
            .abilities
            .get(usize::from(index))?,
        _ => return None,
    };
    match st.catalog.ability(ability) {
        AbilityDef::Replacement {
            with:
                with @ (ReplaceWith::EntersAsCopy { .. }
                | ReplaceWith::CopyUntilTurnedDown { .. }
                | ReplaceWith::EntersAsCopyWithEmbalm { .. }
                | ReplaceWith::ExileTwoToCopy
                | ReplaceWith::EntersAsRememberedCopy),
            ..
        } => Some(with),
        _ => None,
    }
}

/// CR 707.9e. Apply only the last accepted copy effect's extra
/// counters, after all copy choices and before counter replacements.
pub(crate) fn finish_copy(st: &GameState, ev: &mut Proposed, bonus: card_model::CopyCounters) {
    use card_model::CopyCounters;
    let mut additions = Vec::new();
    match bonus {
        CopyCounters::X(kind) => {
            if let Some(spell) = ev.entering_spell(st)
                && spell.x > 0
            {
                additions.push((kind, spell.x));
            }
        }
        CopyCounters::PlusOne(n) => additions.push((CounterKind::PlusOne, n)),
        CopyCounters::IfYouControl(kind) => additions.push((kind, 1)),
        CopyCounters::IfCreatureWithChangeling(n) => {
            // CR 707.9e–f. Test this entrant without the conditional
            // exception. Only the keyword is itself copiable.
            if as_it_would_exist(st, ev).is_some_and(|(c, _)| c.is(card_model::CardType::Creature))
            {
                let copy = match ev {
                    Proposed::Move { copy, .. } => copy.as_deref_mut(),
                    Proposed::TokenEnters { copy: Some(c), .. } => c.values.as_mut(),
                    _ => None,
                };
                if let Some(values) = copy
                    && let Some(source) = values.except.last()
                {
                    values.except.push(crate::copy::Exception {
                        card: source.card,
                        what: card_model::CopyExcept::AddKeywords(alloc::vec![
                            card_model::Keyword::Changeling
                        ]),
                    });
                    additions.push((CounterKind::PlusOne, n));
                }
            }
        }
        CopyCounters::ForTypes(pairs) => {
            // CR 614.12. Use the prospective copy's types, even if its
            // model was animated or had lost a type on the battlefield.
            if let Some((chars, _)) = as_it_would_exist(st, ev) {
                additions.extend(
                    pairs
                        .into_iter()
                        .filter(|(ty, _)| chars.is(*ty))
                        .map(|(_, kind)| (kind, 1)),
                );
            }
        }
    }
    if let Proposed::Move { counters, .. } | Proposed::TokenEnters { counters, .. } = ev {
        counters.extend(additions);
    }
}

/// CR 306.5b, 707.9b. Only the intrinsic replacement reads
/// starting loyalty. Preserve any other "enters with" abilities.
fn copied_starting_loyalty(st: &GameState, ev: &Proposed, ability: AbilityId) -> Option<u32> {
    let values = match ev {
        Proposed::TokenEnters { copy: Some(c), .. } => c.values.as_ref()?,
        Proposed::Move { copy: Some(v), .. } => v,
        Proposed::Move { object, .. } => crate::copy::top_copy(st.objects.get(object)?)?,
        _ => return None,
    };
    if ability.granted || ability.card != values.card {
        return None;
    }
    let loyalty = values.except.iter().rev().find_map(|e| match e.what {
        card_model::CopyExcept::StartingLoyalty(n) => Some(n),
        _ => None,
    })?;
    let card = st.catalog.get(values.card);
    // The compiler puts the intrinsic ability before any others.
    let index = card
        .abilities
        .iter()
        .position(|a| card.intrinsic_loyalty(a))?;
    (usize::from(ability.index) == index).then_some(loyalty)
}

/// The abilities a permanent entering with `ev` will have as it enters (CR 614.12): its
/// own, or — if it enters as a copy — the copiable values' (CR 707.5).
pub fn entering_abilities(st: &GameState, ev: &Proposed) -> Vec<AbilityId> {
    if let Proposed::Move {
        entering: Some(e), ..
    }
    | Proposed::TokenEnters {
        entering: Some(e), ..
    } = ev
        && let Some(text) = &e.text_change
    {
        return text.abilities.clone();
    }
    match ev {
        Proposed::Move {
            object, copy, face, ..
        } => {
            let Some(o) = st.objects.get(object) else {
                return Vec::new();
            };
            match copy {
                Some(v) => crate::copy::characteristics(&st.catalog, v, o.owner).abilities,
                // CR 709.5d. An uncast Room has neither door's text on entry.
                None if st.catalog.get(o.card).is_room()
                    && (ev.countered() || o.zone != Zone::Stack || o.arrived.cast.is_none()) =>
                {
                    Vec::new()
                }
                // The face it will have up there (CR 712.9–712.11).
                None => {
                    let face = entering_face(st, *object, *face);
                    crate::copy::base(st, *object, face, o.owner).abilities
                }
            }
        }
        // CR 111.3, 707.5. A template has its own abilities unless
        // the token actually takes copiable values from another object.
        Proposed::TokenEnters {
            token,
            copy,
            controller,
            ..
        } => match copy.as_ref().and_then(|c| c.values.as_ref()) {
            Some(values) => {
                crate::copy::characteristics(&st.catalog, values, *controller).abilities
            }
            None => crate::layers::printed_abilities(*token, st.catalog.get(*token)),
        },
        _ => Vec::new(),
    }
}

/// Avoid simulating a whole battlefield for ordinary entries. This
/// is only a prefilter. Check every potential source of a grant in
/// the layer walk, even when the grant is currently suppressed.
/// Only the prospective abilities themselves can modify the event.
fn may_replace_entry(st: &GameState, ev: &Proposed) -> bool {
    let changes_entry = |a: &AbilityDef| {
        matches!(
            a,
            AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                ..
            }
        )
    };
    let grants = |card| st.catalog.get(card).granted.iter().any(changes_entry);
    if entering_abilities(st, ev)
        .iter()
        .any(|id| changes_entry(st.catalog.ability(*id)) || grants(id.card))
    {
        return true;
    }
    let entering = match ev {
        Proposed::Move { entering, .. } => entering,
        Proposed::TokenEnters {
            token, entering, ..
        } => {
            if grants(*token) {
                return true;
            }
            entering
        }
        _ => return false,
    };
    entering.as_ref().is_some_and(|e| grants(e.card))
        || st.continuous.iter().any(|e| grants(e.card))
        || st.objects.values().any(|o| {
            matches!(o.zone, Zone::Battlefield | Zone::Command | Zone::Graveyard)
                && (grants(crate::copy::of_object(&st.catalog, o).card)
                    || o.text_change
                        .as_ref()
                        .is_some_and(|text| text.abilities.iter().any(|a| grants(a.card))))
        })
}

/// CR 303.4f: an Aura entering the battlefield other than by resolving as an Aura spell,
/// where the effect doesn't say what it enchants — a card put onto the battlefield from
/// another zone, a permanent entering as a copy of an Aura, a token copy of one: the player
/// it enters under, and what it could enchant (chosen, not targeted: what it can legally
/// enchant, CR 303.4a). `None` for any other event. Both a resolution putting cards onto
/// the battlefield (`Work::Move`) and the replacement pipeline (copies) ask this.
pub(crate) fn aura_hosts(st: &GameState, ev: &Proposed) -> Option<(PlayerId, Vec<Target>)> {
    let unattached = match ev {
        Proposed::Move {
            to: Zone::Battlefield,
            attach_to: None,
            object,
            copy,
            ..
        } => {
            let o = st.objects.get(object)?;
            // As a copy; or a card from anywhere but the stack (an Aura spell resolving
            // says what it enchants: its target).
            copy.is_some() || o.copy.is_some() || !matches!(o.zone, Zone::Battlefield | Zone::Stack)
        }
        Proposed::TokenEnters {
            copy: Some(c),
            attach_to: None,
            ..
        } => c.values.is_some(),
        _ => false,
    };
    if !unattached {
        return None;
    }
    // CR 702.5c: every enchant ability it will have.
    let enchant: Vec<card_model::TargetFilter> = entering_abilities(st, ev)
        .into_iter()
        .filter_map(|a| match st.catalog.ability(a) {
            card_model::AbilityDef::Enchant(f) => Some(f.clone()),
            _ => None,
        })
        .collect();
    if enchant.is_empty() {
        return None;
    }
    let chooser = entering_controller(st, ev)?;
    // The Aura as it would exist on the battlefield (CR 303.4f; 702.16c: nothing with
    // protection from a quality it will have), under the player it enters under.
    let aura = as_it_would_exist(st, ev).map(|(mut c, _)| {
        c.controller = chooser;
        c
    });
    // D-1232. Such an effect can restrict the set even for
    // enchant permanent. Its choice still doesn't target.
    let creature_only = matches!(
        ev,
        Proposed::Move {
            cause: MoveCause::EnchantCreature,
            ..
        }
    );
    if enchant.iter().any(|f| {
        matches!(
            f,
            card_model::TargetFilter::Player | card_model::TargetFilter::Opponent
        )
    }) {
        if creature_only {
            return Some((chooser, Vec::new()));
        }
        let hosts = (0..st.num_players())
            .map(|i| PlayerId(i as u8))
            .filter(|&p| {
                aura.as_ref()
                    .is_some_and(|a| crate::attach::may_enchant_player(st, a, &enchant, p))
            })
            .map(Target::Player)
            .collect();
        return Some((chooser, hosts));
    }
    let graveyard = enchant
        .iter()
        .any(|f| matches!(f, card_model::TargetFilter::CardInGraveyard { .. }));
    let candidates = if graveyard {
        (0..st.num_players())
            .flat_map(|i| {
                st.zones
                    .list(Zone::Graveyard, PlayerId(i as u8))
                    .iter()
                    .copied()
            })
            .filter(|id| !matches!(ev, Proposed::Move { object, .. } if object == id))
            .collect::<Vec<_>>()
    } else {
        st.zones.battlefield.clone()
    };
    let hosts = candidates
        .into_iter()
        .filter(|&id| {
            !creature_only
                || (!graveyard && crate::layers::chars(st, id).is(card_model::CardType::Creature))
        })
        .filter(|&id| match &aura {
            Some(a) => crate::attach::may_enchant(st, None, a, &enchant, id),
            // (Not worked out: the enchant abilities alone.)
            None => enchant.iter().all(|f| {
                crate::targeting::describes(
                    st,
                    f,
                    crate::stack::Target::Object(id),
                    chooser,
                    None,
                    None,
                )
            }),
        })
        .map(Target::Object)
        .collect();
    Some((chooser, hosts))
}

/// The object entering with this event — the card moved, or [`crate::copy::ENTERING_TOKEN`]
/// for a token — and whether it enters tapped so far.
fn entering_object(ev: &Proposed) -> Option<(ObjectId, bool)> {
    match ev {
        Proposed::Move { object, tapped, .. } => Some((*object, *tapped)),
        Proposed::TokenEnters { tapped, .. } => Some((crate::copy::ENTERING_TOKEN, *tapped)),
        _ => None,
    }
}

/// CR 400.7d. Only the incoming permanent spell can supply a
/// payment. A token, an uncast card or a spell copy supplies zero.
fn entering_mana_from(st: &GameState, ev: &Proposed, source: card_model::PaidSource) -> u32 {
    let Some(spell) = ev.entering_spell(st) else {
        return 0;
    };
    spell.facts.paid_from.units(source)
}

/// The player a permanent entering with this event will enter under the control of
/// (CR 110.2, 110.2a): "you" for its own "as this enters" abilities (CR 109.5).
pub fn entering_controller(st: &GameState, ev: &Proposed) -> Option<PlayerId> {
    match ev {
        Proposed::TokenEnters { controller, .. } => Some(*controller),
        Proposed::Move {
            object,
            to: Zone::Battlefield,
            controller,
            ..
        } => st
            .objects
            .get(object)
            .map(|o| controller.unwrap_or(o.owner)),
        _ => None,
    }
}

/// CR 310.9a. Determine the entering battle's controller and type
/// after copy replacements and other changes to the entry. Don't run
/// the prospective layer walk for ordinary nonbattle permanents.
pub(crate) fn battle_entry(st: &GameState, ev: &Proposed) -> Option<(PlayerId, bool)> {
    let _ = entering_controller(st, ev)?;
    if !entering_abilities(st, ev).iter().any(|id| {
        st.catalog
            .get(id.card)
            .has_type(card_model::CardType::Battle)
    }) {
        return None;
    }
    let (c, _) = as_it_would_exist(st, ev)?;
    c.is(card_model::CardType::Battle)
        .then(|| (c.controller, c.has_subtype("Siege")))
}

/// CR 702.44a–b. Whether the ability exists uses the usual
/// prospective layer walk. For the kind of counter alone, ignore
/// type-changing effects but honor any choice to enter as a copy.
fn sunburst(st: &GameState, ev: &Proposed) -> Option<(CounterKind, u32)> {
    let Proposed::Move {
        object,
        to: Zone::Battlefield,
        cause: MoveCause::Resolve,
        face,
        copy,
        ..
    } = ev
    else {
        return None;
    };
    let o = st.objects.get(object)?;
    let n = o.spent_to_cast.colors();
    if o.zone != Zone::Stack || o.spell_copy || n == 0 {
        return None;
    }
    let base = match copy {
        Some(values) => crate::copy::characteristics(&st.catalog, values, o.owner),
        None => crate::copy::base(st, *object, entering_face(st, *object, *face), o.owner),
    };
    let kind = if base.is(card_model::CardType::Creature) {
        CounterKind::PlusOne
    } else {
        CounterKind::CHARGE
    };
    Some((kind, n))
}

/// CR 702.150a. Compleated becomes applicable only after
/// a replacement has put loyalty counters in this entry event.
fn compleated(st: &GameState, ev: &Proposed) -> Option<u32> {
    let Proposed::Move {
        object,
        to: Zone::Battlefield,
        cause: MoveCause::Resolve,
        counters,
        ..
    } = ev
    else {
        return None;
    };
    if !counters
        .iter()
        .any(|&(k, n)| k == CounterKind::LOYALTY && n > 0)
    {
        return None;
    }
    let life = st.stack_object(*object)?.phyrexian_life;
    (life > 0).then_some(life)
}

/// CR 614.12, 616.1. An inapplicable replacement changes nothing.
/// Test what the entering permanent's controller already controls.
fn entering_unchanged(st: &GameState, with: &ReplaceWith, ev: &Proposed) -> bool {
    use card_model::EntryCondition;
    let Some(you) = entering_controller(st, ev) else {
        return false;
    };
    let Some((object, _)) = entering_object(ev) else {
        return false;
    };
    let check =
        |c: &card_model::Condition| crate::triggers::condition_holds(st, Some(c), you, object);
    match with {
        ReplaceWith::StartDay => st.time_of_day.is_some(),
        ReplaceWith::Sunburst => sunburst(st, ev).is_none(),
        ReplaceWith::Compleated => compleated(st, ev).is_none(),
        // CR 707.10. Copies carry the price but were not cast.
        ReplaceWith::EntersWithReturnedManaValue => {
            ev.countered()
                || st.object(object).arrived.cast.is_none()
                || !matches!(
                    st.stack_object(object)
                        .and_then(|so| so.returned_mana_value),
                    Some(1..)
                )
        }
        // CR 702.145b. A double-faced token has the daybound
        // ability, but isn't represented by a double-faced card.
        ReplaceWith::Daybound => {
            let Proposed::Move { face, .. } = ev else {
                return true;
            };
            let o = st.object(object);
            let card = st.catalog.get(o.card);
            st.time_of_day != Some(crate::turn::TimeOfDay::Night)
                || o.is_token
                || o.spell_copy
                || !card.layout.double_faced()
                || card.faces.is_empty()
                || entering_face(st, object, *face) != 0
        }
        ReplaceWith::EntersTappedUnless(cond) => check(cond),
        ReplaceWith::EntersWithIf { test, .. } => !match test {
            EntryCondition::Check(cond) => check(cond),
            EntryCondition::Impending => {
                !ev.countered() && crate::frames::altcost::impending_paid(st, object)
            }
            EntryCondition::Escaped => {
                !ev.countered()
                    && crate::frames::altcost::cast_for(st, object, card_model::AltKindName::Escape)
            }
            EntryCondition::Kicked(paid) => {
                ev.entering_spell(st).is_some_and(|s| s.kicked()) == *paid
            }
            // CR 400.7d, 601.2a. Only the cast spell becoming a
            // permanent has this fact. A spell copy was not cast.
            EntryCondition::CastByYou | EntryCondition::CastFromYourHand => {
                st.objects.get(&object).is_some_and(|o| {
                    !ev.countered()
                        && o.zone == Zone::Stack
                        && !o.spell_copy
                        && o.arrived.cast.is_some_and(|c| {
                            c.by == you
                                && (*test == EntryCondition::CastByYou
                                    || (o.owner == you && c.from == Zone::Hand))
                        })
                })
            }
        },
        _ => false,
    }
}

/// CR 614.13a. All graveyards are public, but other simultaneous
/// zone changes are unavailable for this payment.
pub(crate) fn copy_pair_candidates<'a>(
    st: &'a GameState,
    moving: &'a [ObjectId],
) -> impl Iterator<Item = ObjectId> + 'a {
    st.zones.graveyards.iter().flatten().copied().filter(|&id| {
        !moving.contains(&id)
            && !st.object(id).is_token
            && crate::layers::chars(st, id).is(card_model::CardType::Creature)
    })
}

/// A choice an effect asks for as it is applied (CR 614.12a): "as this enters, you may
/// pay 2 life" / "… reveal an Island card from your hand". `None` when there is nothing to
/// choose — the effect doesn't ask for one, or the player can't do it (CR 118.3, 119.4: too
/// little life; no such card) — and the effect simply applies.
pub fn entry_choice(
    st: &GameState,
    key: RepKey,
    ev: &Proposed,
    moving: &[ObjectId],
) -> Option<(
    PlayerId,
    crate::decision::ChoiceKind,
    Vec<crate::decision::OptionDesc>,
)> {
    use crate::decision::{ChoiceKind, OptionDesc};
    let RepKey::Static {
        source, ability, ..
    } = key
    else {
        return None;
    };
    let act = match st.catalog.ability(ability) {
        AbilityDef::Replacement {
            with: ReplaceWith::ChooseTokensInstead(choices),
            ..
        } => {
            let Proposed::CreateTokens { controller, .. } = *ev else {
                return None;
            };
            let mut options: Vec<_> = choices
                .iter()
                .enumerate()
                .map(|(i, key)| OptionDesc::Instruction {
                    index: i as u8,
                    text: card_model::describe::token_instead(key, &|name| {
                        st.catalog.find(name).map(|id| st.catalog.get(id))
                    }),
                })
                .collect();
            options.push(OptionDesc::Decline);
            return Some((controller, ChoiceKind::ChooseTokensInstead, options));
        }
        AbilityDef::Replacement {
            with: ReplaceWith::FirstTokensAsOtherCreature,
            ..
        } => {
            let Proposed::CreateTokens { controller, .. } = *ev else {
                return None;
            };
            let mut options: Vec<_> = other_copy_models(st, source)
                .map(|card| OptionDesc::Card { card })
                .collect();
            if options.is_empty() {
                return None;
            }
            options.push(OptionDesc::Decline);
            return Some((controller, ChoiceKind::CopyOtherCreatureInstead, options));
        }
        AbilityDef::Replacement {
            with: with @ (ReplaceWith::FirstTokensAsEquipped | ReplaceWith::FirstTokensAsEnchanted),
            ..
        } => {
            let Proposed::CreateTokens { controller, .. } = *ev else {
                return None;
            };
            let card = attached_copy_model(st, source, with)?;
            let choice = if *with == ReplaceWith::FirstTokensAsEnchanted {
                ChoiceKind::CopyEnchantedInstead
            } else {
                ChoiceKind::CopyEquippedInstead
            };
            return Some((
                controller,
                choice,
                alloc::vec![OptionDesc::Card { card }, OptionDesc::Decline],
            ));
        }
        // CR 715.3b. Ask about the Saga as it would enter,
        // including a copy of its printed abilities.
        AbilityDef::Replacement {
            with: ReplaceWith::ReadAhead,
            ..
        } => {
            let (object, tapped) = entering_object(ev)?;
            let last = entering_abilities(st, ev)
                .into_iter()
                .filter_map(|id| crate::sagas::chapter_of(st.catalog.ability(id)))
                .max()?;
            let options = (1..=u8::try_from(last).ok()?)
                .map(|value| OptionDesc::ChosenNumber {
                    value: value.into(),
                })
                .collect();
            return Some((
                entering_controller(st, ev)?,
                ChoiceKind::AsEnters {
                    object,
                    ability,
                    tapped,
                },
                options,
            ));
        }
        AbilityDef::Replacement {
            with: ReplaceWith::EntersUnderOpponent,
            ..
        } => {
            let player = entering_controller(st, ev)?;
            let options: Vec<_> = st
                .opponents(player)
                .into_iter()
                .map(|player| OptionDesc::Player { player })
                .collect();
            return (!options.is_empty()).then_some((player, ChoiceKind::ChoosePlayer, options));
        }
        AbilityDef::Replacement {
            replaces: Replaces::EffectDiscard,
            with: ReplaceWith::OptionalLibraryTop,
        } => {
            let Proposed::Move { object, .. } = *ev else {
                return None;
            };
            // The owner can see even a randomly chosen hand card.
            return Some((
                st.object(object).owner,
                ChoiceKind::DiscardOnTop,
                alloc::vec![OptionDesc::Card { card: object }, OptionDesc::Decline],
            ));
        }
        AbilityDef::Replacement {
            with: ReplaceWith::EntersByRemovingCounters { types, .. },
            ..
        } => {
            let (_, tapped) = entering_object(ev)?;
            let you = entering_controller(st, ev)?;
            let view = crate::layers::view(st);
            let options: Vec<_> = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|id| {
                    !st.object(*id).counters.is_empty()
                        && view.get(id).is_some_and(|c| types.iter().any(|&t| c.is(t)))
                })
                .map(|card| OptionDesc::Card { card })
                .collect();
            if options.is_empty() {
                return None;
            }
            return Some((
                you,
                ChoiceKind::AsEnters {
                    object: source,
                    ability,
                    tapped,
                },
                options,
            ));
        }
        AbilityDef::Replacement {
            with: ReplaceWith::Devour { quality, .. },
            ..
        } => {
            use card_model::{CardType, DevourQuality};
            let (_, tapped) = entering_object(ev)?;
            let you = entering_controller(st, ev)?;
            let mut options = Vec::new();
            for &card in &st.zones.battlefield {
                if moving.contains(&card) {
                    continue;
                }
                let c = crate::layers::chars(st, card);
                if c.controller == you
                    && crate::layers::can_sacrifice(st, card)
                    && match quality {
                        DevourQuality::Creature => c.is(CardType::Creature),
                        DevourQuality::Artifact => c.is(CardType::Artifact),
                        DevourQuality::Food => c.has_subtype("Food"),
                        DevourQuality::Land => c.is(CardType::Land),
                    }
                {
                    options.push(OptionDesc::Card { card });
                }
            }
            if options.is_empty() {
                return None;
            }
            return Some((
                you,
                ChoiceKind::AsEnters {
                    object: source,
                    ability,
                    tapped,
                },
                options,
            ));
        }
        AbilityDef::Replacement {
            with: ReplaceWith::Riot | ReplaceWith::MayEnterTappedForCounters { .. },
            ..
        } => {
            let (_, tapped) = entering_object(ev)?;
            return Some((
                entering_controller(st, ev)?,
                ChoiceKind::AsEnters {
                    object: source,
                    ability,
                    tapped,
                },
                alloc::vec![OptionDesc::Accept, OptionDesc::Decline],
            ));
        }
        AbilityDef::Replacement {
            with: ReplaceWith::EntersTappedUnlessYou(act) | ReplaceWith::EntersOnlyIfYou(act),
            ..
        } => act,
        AbilityDef::Replacement {
            with: ReplaceWith::ExchangeText,
            ..
        } => {
            let player = entering_controller(st, ev)?;
            let (object, tapped) = entering_object(ev)?;
            let mut options: Vec<_> = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| {
                    id != object && crate::layers::chars(st, id).is(card_model::CardType::Creature)
                })
                .map(|card| OptionDesc::Card { card })
                .collect();
            if options.is_empty() {
                return None;
            }
            options.push(OptionDesc::Decline);
            return Some((
                player,
                ChoiceKind::AsEnters {
                    object: source,
                    ability,
                    tapped,
                },
                options,
            ));
        }
        AbilityDef::Replacement {
            with: ReplaceWith::ExileTwoToCopy,
            ..
        } => {
            let player = entering_controller(st, ev)?;
            let (object, tapped) = entering_object(ev)?;
            copy_pair_candidates(st, moving).nth(1)?;
            return Some((
                player,
                ChoiceKind::AsEnters {
                    object,
                    ability,
                    tapped,
                },
                alloc::vec![OptionDesc::Accept, OptionDesc::Decline],
            ));
        }
        // CR 707.5, 614.12a: "you may have this enter as a copy of [a permanent]" — any of
        // those on the battlefield as it is before the permanent enters; "you" is the
        // player it will enter under the control of.
        AbilityDef::Replacement {
            with:
                with @ (ReplaceWith::EntersAsCopy { of, .. }
                | ReplaceWith::CopyUntilTurnedDown { of, .. }
                | ReplaceWith::EntersAsCopyWithEmbalm { of }),
            ..
        } => {
            let player = entering_controller(st, ev)?;
            let (object, tapped) = entering_object(ev)?;
            // CR 400.7d. Bind only the entrant's actual payment.
            // Neither a token nor an uncast card paid any mana.
            let mut filter = of.clone();
            if matches!(
                filter.mana_value_at_most.as_deref(),
                Some(card_model::Amount::CastTotalManaSpent)
            ) {
                filter.mana_value_at_most = None;
                filter.mana_value_max = Some(
                    ev.entering_spell(st)
                        .map_or(0, |_| st.object(object).spent_to_cast.total()),
                );
            }
            // CR 614.12a. Determine this choice before the
            // move, using just the requested public zone.
            let models = if matches!(
                with,
                ReplaceWith::EntersAsCopy {
                    graveyard: true,
                    ..
                }
            ) {
                st.zones
                    .graveyards
                    .iter()
                    .flatten()
                    .copied()
                    .filter(|&id| {
                        id != object
                            && crate::targeting::card_matches_for(
                                st,
                                id,
                                st.object(id).face,
                                &filter,
                                player,
                            )
                    })
                    .collect()
            } else {
                crate::layers::matching(st, &filter, object, player)
            };
            let mut options: Vec<OptionDesc> = models
                .into_iter()
                .filter(|c| *c != object)
                .map(|card| OptionDesc::Card { card })
                .collect();
            if options.is_empty() {
                return None;
            }
            options.push(OptionDesc::Decline);
            return Some((
                player,
                ChoiceKind::AsEnters {
                    object: source,
                    ability,
                    tapped,
                },
                options,
            ));
        }
        // "As this enters, choose a creature type / a color" (CR 614.12a): always asked —
        // by the player it will enter under the control of (CR 109.5).
        AbilityDef::Replacement {
            with:
                with @ (ReplaceWith::Choose(_)
                | ReplaceWith::ChooseCreatureType(_)
                | ReplaceWith::ChooseTypeWithCounters { .. }
                | ReplaceWith::ChooseLandThenPayLife(_)),
            ..
        } => {
            let player = entering_controller(st, ev)?;
            let what = match with {
                ReplaceWith::Choose(what) => *what,
                ReplaceWith::ChooseLandThenPayLife(_) => card_model::ChoiceOf::BasicLand,
                _ => card_model::ChoiceOf::CreatureType,
            };
            if what == card_model::ChoiceOf::TwoPlayers && st.players_in_game() < 2 {
                return None;
            }
            return Some((
                player,
                ChoiceKind::Choose {
                    what,
                    object: source,
                    ability: Some(ability),
                },
                match with {
                    ReplaceWith::ChooseCreatureType(list) => list
                        .iter()
                        .map(|&name| OptionDesc::CreatureType { name })
                        .collect(),
                    _ => crate::chosen::options(st, player, what),
                },
            ));
        }
        _ => return None,
    };
    let player = entering_controller(st, ev)?;
    let (object, tapped) = entering_object(ev)?;
    let (object, tapped) = (&object, &tapped);
    let mut options = match act {
        card_model::AsEnters::SacrificeLands {
            count,
            subtype,
            untapped,
        } => {
            // CR 614.13a. The entered object and every other
            // object moving in this event are unavailable.
            let options = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&card| {
                    if card == *object
                        || moving.contains(&card)
                        || *untapped && st.object(card).tapped
                    {
                        return false;
                    }
                    let c = crate::layers::chars(st, card);
                    c.controller == player
                        && c.is(card_model::CardType::Land)
                        && subtype.is_none_or(|kind| c.has_subtype(kind.name()))
                        && crate::layers::can_sacrifice(st, card)
                })
                .map(|card| OptionDesc::Card { card })
                .collect::<Vec<_>>();
            if options.len() < *count as usize {
                return None;
            }
            return Some((
                player,
                ChoiceKind::AsEnters {
                    object: source,
                    ability,
                    tapped: *tapped,
                },
                options,
            ));
        }
        card_model::AsEnters::PayLife(n) => {
            if !crate::players::can_pay_life(st, player, *n) {
                return None;
            }
            alloc::vec![OptionDesc::Accept]
        }
        card_model::AsEnters::RevealOrControl(kind) => {
            // CR 701.20. Offer a private decline even if none of
            // the available cards have the requested subtype.
            let mut choices = Vec::new();
            for &card in st.zones.list(Zone::Hand, player) {
                if card != *object
                    && !moving.contains(&card)
                    && crate::layers::chars(st, card).has_subtype(kind.name())
                {
                    choices.push(OptionDesc::Card { card });
                }
            }
            choices
        }
        // CR 614.13a: not the card that is becoming the permanent, nor any other card
        // moving at the same time.
        card_model::AsEnters::Reveal(sel) | card_model::AsEnters::Discard(sel) => st
            .zones
            .list(Zone::Hand, player)
            .iter()
            .filter(|&&c| {
                c != *object && !moving.contains(&c) && crate::targeting::card_matches(st, c, sel)
            })
            .map(|&card| OptionDesc::Card { card })
            .collect(),
    };
    let hidden = matches!(act, card_model::AsEnters::RevealOrControl(_))
        && st
            .zones
            .list(Zone::Hand, player)
            .iter()
            .any(|id| id != object && !moving.contains(id));
    if options.is_empty() && !hidden {
        return None;
    }
    options.push(OptionDesc::Decline);
    Some((
        player,
        ChoiceKind::AsEnters {
            object: source,
            ability,
            tapped: *tapped,
        },
        options,
    ))
}

// CR 614.12. Layered changes made on entry are visible to later
// entry replacements and remain for the new permanent's lifetime.
fn grant_on_entry(
    st: &GameState,
    ev: &mut Proposed,
    source: ObjectId,
    ability: AbilityId,
    effect: card_model::ContinuousEffect,
) {
    entry_updates(st, ev, source, ability).effects.push(effect);
}

fn entry_updates<'a>(
    st: &GameState,
    ev: &'a mut Proposed,
    source: ObjectId,
    ability: AbilityId,
) -> &'a mut crate::effects::EnteringEffect {
    let controller = entering_controller(st, ev).expect("an entering permanent");
    let (Proposed::Move { entering, .. } | Proposed::TokenEnters { entering, .. }) = ev else {
        unreachable!("entry grant requires an entering permanent")
    };
    entering.get_or_insert_with(|| {
        alloc::boxed::Box::new(crate::effects::EnteringEffect {
            copiable: Vec::new(),
            temporary: Vec::new(),
            emblems: Vec::new(),
            player_links: Vec::new(),
            text_change: None,
            source,
            controller,
            card: ability.card,
            effects: Vec::new(),
        })
    })
}

/// CR 612.5, 614.12, 701.12h. Change the existing creature now,
/// even if another pending entrant can choose it too. Carry the
/// other half in the proposal, including on a token copy.
fn exchange_text(
    st: &mut GameState,
    ev: &mut Proposed,
    source: ObjectId,
    ability: AbilityId,
    other: ObjectId,
) {
    use crate::actions::{GameAction, execute};
    use crate::effects::{EnteringEffect, RulesText};
    use alloc::boxed::Box;
    let controller = entering_controller(st, ev).expect("entering permanent");
    let o = st.object(other);
    let original = RulesText::from(crate::copy::base(st, other, o.face, o.controller));
    let received = Box::new(match &o.text_change {
        Some(text) => text.snapshot(&st.catalog, original),
        None => original,
    });
    let (entering, base) = match ev {
        Proposed::Move {
            entering,
            copy,
            object,
            face,
            ..
        } => {
            let c = copy.as_deref().map_or_else(
                || crate::copy::base(st, *object, entering_face(st, *object, *face), controller),
                |v| crate::copy::characteristics(&st.catalog, v, controller),
            );
            (entering, c)
        }
        Proposed::TokenEnters {
            entering,
            token,
            copy,
            ..
        } => {
            let c = copy.as_ref().and_then(|c| c.values.as_ref()).map_or_else(
                || {
                    crate::layers::Characteristics::printed(
                        *token,
                        st.catalog.get(*token),
                        controller,
                    )
                },
                |v| crate::copy::characteristics(&st.catalog, v, controller),
            );
            (entering, c)
        }
        _ => unreachable!("only as a permanent enters"),
    };
    let e = entering.get_or_insert_with(|| {
        Box::new(EnteringEffect {
            copiable: Vec::new(),
            temporary: Vec::new(),
            emblems: Vec::new(),
            player_links: Vec::new(),
            source,
            controller,
            card: ability.card,
            effects: Vec::new(),
            text_change: None,
        })
    });
    let text = e
        .text_change
        .replace(received)
        .unwrap_or_else(|| Box::new(RulesText::from(base)));
    execute(
        st,
        GameAction::ChangeText {
            object: other,
            text,
        },
    );
}

/// Apply `key` — an effect that asked for a choice (see [`entry_choice`]) — with the
/// answer. Returns the modified event and the events the answer itself causes: paying life
/// is losing it (CR 119.4), a replaceable event of its own that happens now, before the
/// permanent enters.
pub fn apply_chosen(
    st: &mut GameState,
    key: RepKey,
    ev: Proposed,
    answer: &crate::decision::OptionDesc,
) -> (Proposed, Vec<Proposed>) {
    use crate::decision::OptionDesc;
    let RepKey::Static {
        source, ability, ..
    } = key
    else {
        unreachable!("only an ability asks as it applies")
    };
    if matches!(
        st.catalog.ability(ability),
        AbilityDef::Replacement {
            with: ReplaceWith::EntersUnderOpponent,
            ..
        }
    ) {
        let OptionDesc::Player { player } = answer else {
            unreachable!("entry controller")
        };
        let mut ev = ev;
        match &mut ev {
            Proposed::Move { controller, .. } => *controller = Some(*player),
            Proposed::TokenEnters {
                creator,
                controller,
                ..
            } => {
                creator.get_or_insert(*controller);
                *controller = *player;
            }
            _ => unreachable!("entry controller"),
        }
        return (ev, Vec::new());
    }
    if matches!(
        st.catalog.ability(ability),
        AbilityDef::Replacement {
            with: ReplaceWith::ExchangeText,
            ..
        }
    ) {
        let mut ev = ev;
        if let OptionDesc::Card { card } = answer {
            exchange_text(st, &mut ev, source, ability, *card);
        }
        return (ev, Vec::new());
    }
    if matches!(
        st.catalog.ability(ability),
        AbilityDef::Replacement {
            replaces: Replaces::EffectDiscard,
            with: ReplaceWith::OptionalLibraryTop
        }
    ) {
        let mut ev = ev;
        if let OptionDesc::Card { .. } = answer
            && let Proposed::Move { to, position, .. } = &mut ev
        {
            *to = Zone::Library;
            *position = LibraryPosition::Top;
        }
        return (ev, Vec::new());
    }
    // CR 707.5: it enters as a copy of the chosen permanent — with the copiable values
    // that permanent has now (CR 707.2b), and the exceptions (CR 707.9).
    let copy = match st.catalog.ability(ability) {
        AbilityDef::Replacement {
            with: ReplaceWith::CopyUntilTurnedDown { except, .. },
            ..
        } => Some((except.clone(), false)),
        AbilityDef::Replacement {
            with: ReplaceWith::EntersAsCopy { except, tapped, .. },
            ..
        } => Some((except.clone(), *tapped)),
        AbilityDef::Replacement {
            with: ReplaceWith::ExileTwoToCopy,
            ..
        } => Some((Vec::new(), false)),
        AbilityDef::Replacement {
            with: ReplaceWith::EntersAsCopyWithEmbalm { .. },
            ..
        } => {
            let except = if matches!(&ev,Proposed::TokenEnters {copy:Some(c),..} if c.embalmed) {
                crate::copy::zombie_exceptions(false)
            } else {
                Vec::new()
            };
            Some((except, false))
        }
        _ => None,
    };
    if let Some((except, tapped)) = copy {
        let mut ev = ev;
        if let OptionDesc::Card { card } = answer {
            let values = crate::copy::values(st, *card).with(ability.card, &except);
            match &mut ev {
                Proposed::Move {
                    copy, tapped: t, ..
                } => {
                    *copy = Some(alloc::boxed::Box::new(values));
                    *t |= tapped;
                }
                // CR 707.8a example: a token copy of a Clone becomes a copy of what it
                // chose; what comes with the token stays.
                Proposed::TokenEnters {
                    copy: Some(c),
                    tapped: t,
                    ..
                } => {
                    c.values = Some(values);
                    *t |= tapped;
                }
                _ => {}
            }
            if source != crate::copy::ENTERING_TOKEN {
                st.emit(crate::events::Event::Replaced { source });
            }
        }
        return (ev, Vec::new());
    }
    let (act, otherwise) = match st.catalog.ability(ability).clone() {
        AbilityDef::Replacement {
            with: ReplaceWith::ReadAhead,
            ..
        } => {
            let OptionDesc::ChosenNumber { value } = answer else {
                unreachable!("starting chapter")
            };
            if source != crate::copy::ENTERING_TOKEN {
                st.emit(crate::events::Event::Replaced { source });
            }
            return (
                modify(
                    ev,
                    ReplaceWith::EntersWithCounters {
                        kind: CounterKind::LORE,
                        n: *value,
                    },
                ),
                Vec::new(),
            );
        }
        AbilityDef::Replacement {
            with: ReplaceWith::MayEnterTappedForCounters { kind, n },
            ..
        } => {
            if *answer == OptionDesc::Decline {
                return (ev, Vec::new());
            }
            let player = entering_controller(st, &ev).expect("entering controller");
            if source != crate::copy::ENTERING_TOKEN {
                st.emit(crate::events::Event::Replaced { source });
            }
            return (
                modify(ev, ReplaceWith::EntersTapped),
                alloc::vec![Proposed::PlayerCounters {
                    player,
                    kind,
                    count: n,
                    by: Some(player)
                }],
            );
        }
        AbilityDef::Replacement {
            with: ReplaceWith::Riot,
            ..
        } => {
            if source != crate::copy::ENTERING_TOKEN {
                st.emit(crate::events::Event::Replaced { source });
            }
            if *answer == OptionDesc::Accept {
                let add = ReplaceWith::EntersWithCounters {
                    kind: CounterKind::PlusOne,
                    n: 1,
                };
                return (modify(ev, add), Vec::new());
            }
            // CR 702.136a. The haste is gained indefinitely. It
            // neither comes from the granter nor becomes copiable.
            let mut ev = ev;
            grant_on_entry(
                st,
                &mut ev,
                source,
                ability,
                card_model::ContinuousEffect::AddKeywords(alloc::vec![card_model::Keyword::Haste]),
            );
            return (ev, Vec::new());
        }
        // CR 614.12a, 607.2d. Bind the choice now, while the
        // battlefield still excludes this entire batch of entrants.
        // The Apply frame keeps the same answer for later abilities.
        AbilityDef::Replacement {
            with: ReplaceWith::ChooseTypeWithCounters { kind, count },
            ..
        } => {
            let you = entering_controller(st, &ev).expect("an entering permanent");
            let choice = [crate::chosen::answer(answer)];
            let count = crate::chosen::bind(&count, &choice);
            let n = crate::layers::count_matching(st, &count, source, you, None);
            if source != crate::copy::ENTERING_TOKEN {
                st.emit(crate::events::Event::Replaced { source });
            }
            return (
                modify(ev, ReplaceWith::EntersWithCounters { kind, n }),
                Vec::new(),
            );
        }
        // D-2349. The ordinary answer remains public in ApplyFrame::chosen.
        // Also link the choice to the entry ability for damage replacement.
        AbilityDef::Replacement {
            with: ReplaceWith::Choose(card_model::ChoiceOf::Player),
            ..
        } if st
            .catalog
            .get(ability.card)
            .abilities
            .iter()
            .any(damage_to_chosen_player) =>
        {
            let OptionDesc::Player { player } = answer else {
                unreachable!("entry player")
            };
            let mut ev = ev;
            entry_updates(st, &mut ev, source, ability)
                .player_links
                .push(crate::objects::LinkedChoice {
                    ability: st.catalog.printed_ability(ability),
                    value: crate::objects::LinkedValue::Player(*player),
                });
            if source != crate::copy::ENTERING_TOKEN {
                st.emit(crate::events::Event::Replaced { source });
            }
            return (ev, Vec::new());
        }
        // The choice itself is kept by the Apply frame until the permanent has entered
        // (`ApplyFrame::chosen`); the event is otherwise unchanged.
        AbilityDef::Replacement {
            with: ReplaceWith::Choose(_) | ReplaceWith::ChooseCreatureType(_),
            ..
        } => {
            st.emit(crate::events::Event::Replaced { source });
            return (ev, Vec::new());
        }
        AbilityDef::Replacement {
            with: ReplaceWith::EntersTappedUnlessYou(act),
            ..
        } => (act, ReplaceWith::EntersTapped),
        AbilityDef::Replacement {
            with: ReplaceWith::ChooseLandThenPayLife(n),
            ..
        } => (card_model::AsEnters::PayLife(n), ReplaceWith::EntersTapped),
        AbilityDef::Replacement {
            with: ReplaceWith::EntersOnlyIfYou(act),
            ..
        } => (act.clone(), ReplaceWith::EntersOnlyIfYou(act)),
        _ => unreachable!("only \"as this enters, you may …\" asks"),
    };
    if source != crate::copy::ENTERING_TOKEN {
        st.emit(crate::events::Event::Replaced { source });
    }
    let player = entering_controller(st, &ev).expect("an entering permanent");
    match (act, answer) {
        (card_model::AsEnters::PayLife(n), OptionDesc::Accept) => {
            (ev, alloc::vec![Proposed::pay_life(player, n)])
        }
        (card_model::AsEnters::RevealOrControl(kind), OptionDesc::Decline)
            if controls_subtype(st, player, kind) =>
        {
            (ev, Vec::new())
        }
        (
            card_model::AsEnters::Reveal(_) | card_model::AsEnters::RevealOrControl(_),
            OptionDesc::Card { card },
        ) => {
            // CR 701.20a–b: shown to all players; it stays in the hand.
            st.emit(crate::events::Event::Revealed {
                player,
                cards: alloc::vec![*card],
            });
            (ev, Vec::new())
        }
        // CR 701.9: discarded now, before the permanent enters.
        (card_model::AsEnters::Discard(_), OptionDesc::Card { card }) => (
            ev,
            alloc::vec![Proposed::moving(*card, Zone::Graveyard, MoveCause::Discard)],
        ),
        // If the life payment was impossible the first choice
        // finishes the same replacement, without a second prompt.
        (_, OptionDesc::Decline | OptionDesc::BasicLand { .. }) => {
            (modify(ev, otherwise), Vec::new())
        }
        (_, o) => unreachable!("not an answer to an \"as this enters\" choice: {o:?}"),
    }
}

/// CR 614.12a. This is the second part of a single replacement.
/// Keep its place and history until both choices have been answered.
pub(crate) fn land_payment(
    st: &GameState,
    key: RepKey,
    ev: &Proposed,
) -> Option<crate::decision::ChoiceKind> {
    let RepKey::Static {
        source, ability, ..
    } = key
    else {
        return None;
    };
    let AbilityDef::Replacement {
        with: ReplaceWith::ChooseLandThenPayLife(n),
        ..
    } = st.catalog.ability(ability)
    else {
        return None;
    };
    let (_, tapped) = entering_object(ev)?;
    crate::players::can_pay_life(st, entering_controller(st, ev)?, *n).then_some(
        crate::decision::ChoiceKind::AsEnters {
            object: source,
            ability,
            tapped,
        },
    )
}

/// CR 120.1. A permanent can lose its damageable types after
/// triggering an ability and before the damage instruction.
pub(crate) fn damageable(st: &GameState, o: ObjectId) -> bool {
    use card_model::CardType;
    st.objects.get(&o).is_some_and(|x| {
        x.zone == Zone::Battlefield
            && crate::layers::chars(st, o)
                .card_types
                .iter()
                .any(CardType::can_be_dealt_damage)
    })
}

/// CR 614.9. Check both ends now. The original source, damage
/// amount, combat status and existing replacement history all survive.
fn redirect_target(
    st: &GameState,
    who: Bearer<'_>,
    dest: card_model::DamageRedirect,
    ev: &Proposed,
) -> Option<DamageTarget> {
    use card_model::DamageRedirect as Redirect;
    let Proposed::Damage {
        source,
        target,
        source_lki,
        ..
    } = ev
    else {
        return None;
    };
    let eligible = |t: DamageTarget| match t {
        DamageTarget::Player(p) => st.in_game(p),
        DamageTarget::Object(o) => damageable(st, o),
    };
    if !eligible(*target) {
        return None;
    }
    let new = match dest {
        Redirect::This => DamageTarget::Object(who.source),
        Redirect::Host => DamageTarget::Object(st.objects.get(&who.source)?.attached_to?),
        Redirect::Remembered => {
            let [id] = who.about else { return None };
            DamageTarget::Object(*id)
        }
        Redirect::You => DamageTarget::Player(who.controller),
        Redirect::RecipientController => {
            let DamageTarget::Object(o) = target else {
                return None;
            };
            DamageTarget::Player(crate::layers::controller_of(st, *o))
        }
        Redirect::SourceController => {
            let player = if st.still_there(*source) {
                crate::layers::controller_of(st, *source)
            } else {
                source_lki.as_ref()?.controller
            };
            DamageTarget::Player(player)
        }
    };
    (new != *target && eligible(new)).then_some(new)
}

/// Is `id` — something that deals or is dealt damage — what `filter` says, for `who`?
/// A source that has left is judged as it last existed, if the ability dealing the damage
/// remembers it (CR 608.2h).
fn damage_object_hit(
    st: &GameState,
    filter: &ObjFilter,
    id: ObjectId,
    who: Bearer<'_>,
    known: Option<&crate::layers::Characteristics>,
) -> bool {
    let choices = match filter {
        ObjFilter::This => return id == who.source,
        ObjFilter::Remembered => return who.about.contains(&id),
        ObjFilter::Host => {
            return st.objects.get(&who.source).and_then(|o| o.attached_to) == Some(id);
        }
        ObjFilter::ThisOr(_) if id == who.source => return true,
        ObjFilter::ThisMatching(_) if id != who.source => return false,
        ObjFilter::Matching(sel) | ObjFilter::ThisOr(sel) | ObjFilter::ThisMatching(sel) => {
            core::slice::from_ref(sel)
        }
        ObjFilter::AnyOf(choices) => choices.as_slice(),
        ObjFilter::ThisMatchingOr { this, other } => core::slice::from_ref(if id == who.source {
            this.as_ref()
        } else {
            other.as_ref()
        }),
    };
    // (A phased-out one is judged as it last existed, D-108.)
    let (c, facts) = match st.objects.get(&id).filter(|_| st.still_there(id)) {
        Some(o) => {
            let c = crate::layers::chars(st, id);
            let (attacking, blocking) = crate::layers::combat_role(st, id);
            let facts = crate::layers::Facts {
                id,
                controller: c.controller,
                owner: o.owner,
                is_token: o.is_token,
                tapped: o.tapped,
                attacking,
                blocking,
                arrival: crate::layers::Arrival::of(st, o.arrived),
            };
            (c, facts)
        }
        None => {
            let lki = known.cloned().or_else(|| {
                st.stack.last().and_then(|top| match &top.kind {
                    crate::stack::StackKind::Ability { source, .. } if *source == id => {
                        top.source_lki.clone()
                    }
                    _ => None,
                })
            });
            let Some(c) = lki else { return false };
            let facts = crate::layers::Facts {
                id,
                controller: c.controller,
                owner: c.controller,
                is_token: false,
                tapped: false,
                attacking: false,
                blocking: false,
                arrival: crate::layers::Arrival::default(),
            };
            (c, facts)
        }
    };
    choices.iter().any(|sel| {
        let sel = crate::chosen::bind_for(st, sel, who.source);
        crate::layers::matches_parts(&sel, &c, facts, who.source, who.controller)
    })
}

fn damage_threshold(st: &GameState, source: ObjectId) -> u32 {
    crate::layers::chars(st, source).power.unwrap_or(0).max(0) as u32
}

/// D-809. Only gather combined damage results for a player
/// with a rule that can refer to the resulting life total.
pub(crate) fn checks_damage_life(st: &GameState, player: PlayerId) -> bool {
    let floor = |a: &AbilityDef| {
        matches!(
            a,
            AbilityDef::Replacement {
                replaces: Replaces::DamageLifeLoss { .. },
                ..
            }
        )
    };
    crate::effects::lasting_abilities(st).any(|(e, _, a)| e.controller == player && floor(a))
        || st
            .zones
            .battlefield
            .iter()
            .copied()
            .chain(crate::effects::emblems(st))
            .any(|id| {
                abilities(st, id).iter().any(|(_, a)| floor(a))
                    && crate::layers::controller_of(st, id) == player
            })
}

/// CR 120.4c. A floor accounts for simultaneous gains. Recheck
/// after each other life-loss replacement (CR 616.1).
fn available_above(st: &GameState, player: PlayerId, gain: u32, floor: u32) -> Option<u32> {
    u32::try_from(st.player(player).life)
        .ok()?
        .checked_sub(floor)
        .map(|n| n.saturating_add(gain))
}

fn applies(
    st: &GameState,
    who: Bearer<'_>,
    remembered_player: Option<PlayerId>,
    replaces: &Replaces,
    with: &ReplaceWith,
    ev: &Proposed,
) -> bool {
    let (source, you) = (who.source, who.controller);
    // CR 731.3e. Even a token may have actual card components.
    // Don't redirect the same cards twice under competing effects.
    let has_card = |o: &crate::objects::GameObject| {
        crate::copy::is_card(o)
            || (!matches!(
                ev,
                Proposed::Move {
                    meld: Some(crate::meld::MeldMove::CardsExiled { .. }),
                    ..
                }
            ) && o.merged.iter().any(|part| !part.is_token))
    };
    // CR 614.12. As with any static replacement the source and
    // controller are those of the granting permanent, even when a
    // different player would control the incoming token or card.
    if matches!(replaces, Replaces::OtherEnters(_))
        && let ReplaceWith::EntersWithIf {
            test: card_model::EntryCondition::Check(c),
            ..
        } = with
        && !crate::triggers::condition_holds(st, Some(c), you, source)
    {
        return false;
    }
    if let ReplaceWith::EntersWithSourceMana { source, .. } = with
        && entering_mana_from(st, ev, *source) == 0
    {
        return false;
    }
    if let (
        Replaces::LandProducesMultiple,
        Proposed::ProduceMana {
            source,
            source_lki,
            units,
            factor,
            ..
        },
    ) = (replaces, ev)
    {
        return !units.is_empty()
            && (units.len() >= 2 || *factor >= 2)
            && if st.still_there(*source) {
                crate::layers::chars(st, *source).is(card_model::CardType::Land)
            } else {
                source_lki
                    .as_ref()
                    .is_some_and(|c| c.is(card_model::CardType::Land))
            };
    }
    if let (
        Replaces::ProduceMana { basic_land_only },
        Proposed::ProduceMana {
            player,
            basic_land,
            units,
            ..
        },
    ) = (replaces, ev)
    {
        return *player == you && !units.is_empty() && (!*basic_land_only || *basic_land);
    }
    // CR 122.6a. The placing player remains the same through
    // modifications. An entry with no explicit actor uses its controller.
    if let Replaces::Counters {
        by: Some(actor), ..
    } = replaces
    {
        let by = match ev {
            Proposed::PutCounters { by, .. } | Proposed::PlayerCounters { by, .. } => *by,
            _ => entering_controller(st, ev),
        };
        if !by.is_some_and(|p| crate::triggers::who_matches(*actor, p, you)) {
            return false;
        }
    }
    match (replaces, ev) {
        // CR 615.1a: "prevent all [combat] damage that would be dealt [to …] [by …]".
        (
            Replaces::Damage {
                by,
                by_zone,
                unblocked,
                untapped,
                to,
                combat,
                your_turn,
                delirium,
            },
            Proposed::Damage {
                source: dealer,
                target,
                amount,
                combat: in_combat,
                source_lki,
                ..
            },
        ) => {
            *amount > 0
                && (!matches!(with, ReplaceWith::RaiseDamageToPower)
                    || *amount < damage_threshold(st, source))
                && (!matches!(
                    with,
                    ReplaceWith::DamagePlus(card_model::DamageBonus::Revolt(_))
                ) || st.player(you).permanent_left_this_turn)
                && (!*untapped
                    || st
                        .objects
                        .get(&source)
                        .is_some_and(|o| o.zone == Zone::Battlefield && !o.tapped))
                && by_zone.is_none_or(|z| {
                    // CR 608.2h. When an ability outlives its source,
                    // test that object in its last zone.
                    let zone = st
                        .objects
                        .get(dealer)
                        .filter(|o| o.zone != Zone::PhasedOut)
                        .map(|o| o.zone)
                        .or_else(|| {
                            st.zone_entries
                                .iter()
                                .rev()
                                .find(|e| e.old == Some(*dealer))
                                .and_then(|e| e.from)
                        })
                        .or_else(|| {
                            source_lki
                                .as_ref()?
                                .copiable
                                .as_ref()
                                .map(|_| Zone::Battlefield)
                        });
                    zone.is_some_and(|zone| crate::layers::in_affect_zone(z, zone))
                })
                && (!*unblocked
                    || *in_combat
                        && st.combat.as_ref().is_some_and(|c| {
                            c.attackers
                                .iter()
                                .any(|a| a.attacker == *dealer && !a.blocked)
                        }))
                && !matches!(with,ReplaceWith::Redirect(dest) if redirect_target(st,who,*dest,ev).is_none())
                && your_turn.is_none_or(|yours| st.active_turn_of(you, yours))
                && (!*delirium
                    || crate::layers::count_amount_from(
                        st,
                        &card_model::Amount::types_in_your_graveyard(),
                        source,
                        you,
                        None,
                    ) >= 4)
                && combat.is_none_or(|c| c == *in_combat)
                && by
                    .as_ref()
                    .is_none_or(|f| damage_object_hit(st, f, *dealer, who, source_lki.as_deref()))
                && match (to, target) {
                    // CR 303.4. Follow the current attachment, even
                    // if control of the Aura has changed.
                    (DamageTo::EnchantedPlayer, DamageTarget::Player(p)) => {
                        st.object(source).attached_player == Some(*p)
                    }
                    (DamageTo::Anything, _) => true,
                    // CR 611.2c. The player is fixed. Check the
                    // permanent's current controller for every event.
                    (
                        DamageTo::RememberedPlayerOrPermanents | DamageTo::ChosenPlayerOrPermanents,
                        DamageTarget::Player(p),
                    ) => Some(*p) == remembered_player,
                    (
                        DamageTo::RememberedPlayerOrPermanents | DamageTo::ChosenPlayerOrPermanents,
                        DamageTarget::Object(o),
                    ) => {
                        st.objects
                            .get(o)
                            .is_some_and(|obj| obj.zone == Zone::Battlefield)
                            && Some(crate::layers::controller_of(st, *o)) == remembered_player
                    }
                    (DamageTo::Player(w), DamageTarget::Player(p)) => match w {
                        card_model::Who::Any => true,
                        card_model::Who::You => *p == you,
                        card_model::Who::Opponent => *p != you,
                    },
                    (DamageTo::Permanent(f), DamageTarget::Object(o))
                    | (DamageTo::Either { permanent: f, .. }, DamageTarget::Object(o)) => {
                        damage_object_hit(st, f, *o, who, None)
                    }
                    (DamageTo::Either { player: w, .. }, DamageTarget::Player(p)) => match w {
                        card_model::Who::Any => true,
                        card_model::Who::You => *p == you,
                        card_model::Who::Opponent => *p != you,
                    },
                    _ => false,
                }
                // CR 301.5d, 700.8c. After matching the recipient, use
                // the prevention effect's controller at the damage event.
                && (!matches!(with, ReplaceWith::PreventWithFullParty)
                    || crate::layers::count_amount(st, &card_model::Amount::Party, source, you) == 4)
        }
        (
            Replaces::CreateTokens,
            Proposed::CreateTokens {
                controller,
                count,
                more,
                ..
            },
        ) => {
            *controller == you
                && (*count > 0 || more.iter().any(|(_, n)| *n > 0))
                && match with {
                    ReplaceWith::FirstTokensAsEquipped | ReplaceWith::FirstTokensAsEnchanted => {
                        first_token_creation(st, you)
                            && attached_copy_model(st, source, with).is_some()
                    }
                    ReplaceWith::FirstTokensAsOtherCreature => {
                        st.turn.active == you
                            && first_token_creation(st, you)
                            && other_copy_models(st, source).next().is_some()
                    }
                    _ => true,
                }
        }
        (Replaces::OpponentMills, Proposed::Mill { player, count, .. }) => {
            *player != you && *count > 0
        }
        (
            Replaces::LoseMana,
            Proposed::LoseMana {
                player,
                keep,
                convert: None,
            },
        ) => *player == you && crate::players::loses_mana(st, *player, *keep),
        (
            Replaces::FlipCoin,
            Proposed::FlipCoins { player, .. }
            | Proposed::FlipForDestruction { player, .. }
            | Proposed::StakedFlip { player, .. }
            | Proposed::FlipUntilStop { player, .. },
        ) => *player == you,
        (Replaces::RollDice, Proposed::RollDice { player, .. }) => *player == you,
        (Replaces::Proliferate, Proposed::Proliferate { player, times }) => {
            *player == you && *times > 0
        }
        (Replaces::Untap, Proposed::UntapStep { .. }) => true,
        (Replaces::Upkeep, Proposed::UpkeepStep { .. }) => true,
        (Replaces::ExtraTurn(who), Proposed::ExtraTurn { player }) => {
            crate::triggers::who_matches(*who, *player, you)
        }
        (Replaces::YourDrawStep, Proposed::DrawStep { player }) => *player == you,
        (Replaces::TurnPart(card_model::TurnPart::Draw), Proposed::DrawStep { player }) => {
            remembered_player == Some(*player)
        }
        (Replaces::TurnPart(want), Proposed::Phase { player, part }) => {
            want == part && remembered_player == Some(*player)
        }
        (Replaces::YourGameLoss, Proposed::LoseGame { player, reason }) => {
            *player == you && crate::players::can_lose_game(st, *player, *reason)
        }
        (
            Replaces::DrawWithSmallHand(limit),
            Proposed::Draw { player }
            | Proposed::DrawCards {
                player,
                previous: None,
                ..
            },
        ) => *player == you && st.zones.hands[you.index()].len() <= *limit as usize,
        (
            Replaces::OpponentDrawsMultiple,
            Proposed::DrawCards {
                player,
                previous: None,
                ..
            },
        ) => *player != you,
        (Replaces::Draw(condition), Proposed::Draw { player }) => {
            use card_model::DrawCondition as D;
            // CR 121.2, 121.6. A previously replaced draw (such as
            // dredge) is not a card drawn in this step.
            let first = st.turn.step == crate::turn::Step::Draw
                && st.turn.active == *player
                && st.player(*player).drawn_this_turn == st.turn.draws_before_step;
            match condition {
                D::EmptyLibrary => {
                    *player == you && crate::players::library_top(st, *player).is_none()
                }
                D::EmptyHand => *player == you && st.zones.list(Zone::Hand, *player).is_empty(),
                D::Each => *player == you,
                D::NextOfRemembered => remembered_player == Some(*player),
                D::Extra => *player == you && !first,
                D::OpponentExtra => *player != you && !first,
            }
        }
        // D-458. CR 119.8, 614.17. The loss must be possible.
        (
            Replaces::DamageLifeLoss { needs_creature },
            Proposed::DamageLifeLoss {
                player,
                amount,
                gain,
            },
        ) => {
            *player == you
                && crate::players::can_lose_life(st, you)
                && matches!(with, ReplaceWith::LifeFloor(n)
                    if available_above(st, you, *gain, *n).is_some_and(|limit| *amount > limit))
                && (!*needs_creature
                    || st.zones.battlefield.iter().any(|&id| {
                        let c = crate::layers::chars(st, id);
                        c.controller == you && c.is(card_model::CardType::Creature)
                    }))
        }
        (
            Replaces::OpponentLosesLifeOnYourTurn,
            Proposed::LoseLife { player, amount }
            | Proposed::PayLife { player, amount, .. }
            | Proposed::DamageLifeLoss { player, amount, .. },
        ) => {
            *amount > 0
                && *player != you
                && st.active_turn_of(you, true)
                && crate::players::can_lose_life(st, *player)
        }
        (Replaces::GainLifeAtMost(n), Proposed::GainLife { player, amount }) => {
            *amount > 0
                && *player == you
                && st.player(you).life <= *n
                && crate::players::can_gain_life(st, you)
        }
        // CR 119.10: no event for 0 life.
        (Replaces::GainLife(w), Proposed::GainLife { player, amount }) => {
            *amount > 0
                // CR 119.7 (D-111): a gain that can't happen is replaced by nothing.
                && crate::players::can_gain_life(st, *player)
                && match w {
                    card_model::Who::Any => true,
                    card_model::Who::You => *player == you,
                    card_model::Who::Opponent => *player != you,
                }
        }
        // CR 614.16: at least one token of the event is of a kind the effect is about.
        (
            Replaces::Tokens { token, .. },
            ev @ Proposed::CreateTokens {
                token_pt,
                controller,
                copy,
                ..
            },
        ) => token_kinds(ev).iter().enumerate().any(|(i, &(t, n))| {
            n > 0
                && token_hit(
                    st,
                    t,
                    *controller,
                    token,
                    who,
                    copy_of(copy, i),
                    token_pt.filter(|_| i == 0),
                )
        }),
        (
            Replaces::Counters {
                on,
                kind,
                effect_only,
                ..
            },
            Proposed::PutCounters {
                object,
                kind: k,
                count,
                from_effect,
                ..
            },
        ) => {
            *count > 0
                && (!effect_only || *from_effect)
                && kind.is_none_or(|kind| kind == *k)
                && st.objects.get(object).is_some_and(|o| {
                    o.zone == Zone::Battlefield && {
                        let (attacking, blocking) = crate::layers::combat_role(st, *object);
                        crate::layers::matches_parts(
                            &crate::chosen::bind_for(st, on, source),
                            &crate::layers::chars(st, *object),
                            crate::layers::Facts {
                                id: *object,
                                controller: crate::layers::controller_of(st, *object),
                                owner: o.owner,
                                is_token: o.is_token,
                                tapped: o.tapped,
                                attacking,
                                blocking,
                                arrival: crate::layers::Arrival::of(st, o.arrived),
                            },
                            source,
                            you,
                        )
                    }
                })
        }
        // CR 614.1a, 122.1: "if [you / an opponent] would get one or more [kind] counters".
        (
            Replaces::PlayerCounters { who: w, kind }
            | Replaces::Counters {
                players: Some(w),
                kind,
                ..
            },
            Proposed::PlayerCounters {
                player,
                kind: k,
                count,
                ..
            },
        ) => {
            *count > 0
                && kind.is_none_or(|kind| kind == *k)
                && crate::triggers::who_matches(*w, *player, you)
        }
        // CR 122.6 / 614.12: counters it enters with, matched as it would exist on the
        // battlefield (another permanent's effect only if that one is already there).
        (
            Replaces::Counters { on, kind, .. },
            ev @ (Proposed::Move {
                to: Zone::Battlefield,
                ..
            }
            | Proposed::TokenEnters { .. }),
        ) => {
            entering_counters(ev)
                .iter()
                .any(|(k, n)| *n > 0 && kind.is_none_or(|kind| kind == *k))
                && entering_matches(st, ev, on, source, you)
        }
        // A token entering (CR 111.6): as a card moved onto the battlefield (the arms for
        // `Proposed::Move` below).
        (Replaces::OtherEnters(sel), ev @ Proposed::TokenEnters { .. }) => {
            entering_matches(st, ev, sel, source, you)
        }
        (
            Replaces::PutCountersOnYourPermanents,
            Proposed::TokenEnters {
                controller,
                counters,
                ..
            },
        ) => !counters.is_empty() && *controller == you,
        (Replaces::PutCountersOnYourPermanents, Proposed::PutCounters { object, count, .. }) => {
            *count > 0
                && st.objects.get(object).is_some_and(|o| {
                    o.zone == Zone::Battlefield && crate::layers::controller_of(st, o.id) == you
                })
        }
        // CR 614.16 / 122.6: counters it enters with count too.
        (
            Replaces::PutCountersOnYourPermanents,
            Proposed::Move {
                object,
                to: Zone::Battlefield,
                controller,
                counters,
                ..
            },
        ) => !counters.is_empty() && controller.unwrap_or_else(|| st.object(*object).owner) == you,
        (
            Replaces::EffectDiscard,
            Proposed::Move {
                object,
                to: Zone::Graveyard,
                cause,
                ..
            },
        ) => {
            cause.effect_discard()
                && st
                    .objects
                    .get(object)
                    .is_some_and(|o| o.zone == Zone::Hand && o.owner == you)
        }
        (
            Replaces::UncontrolledOpponentCardToGraveyard,
            Proposed::Move {
                object,
                to: Zone::Graveyard,
                ..
            },
        ) => st.objects.get(object).is_some_and(|o| {
            has_card(o)
                && o.owner != you
                && (!matches!(o.zone, Zone::Stack | Zone::Battlefield)
                    || crate::layers::controller_of(st, *object) != you)
        }),
        // CR 400.3, 614.1a. This is the original object. A copy
        // of a spell on the stack is neither a card nor a token.
        (
            Replaces::ToGraveyard { owner, what },
            Proposed::Move {
                object,
                to: Zone::Graveyard,
                ..
            },
        ) => st.objects.get(object).is_some_and(|o| {
            use card_model::{CardType, GraveyardObject::*};
            if !crate::triggers::who_matches(*owner, o.owner, you) {
                return false;
            }
            match what {
                // D-1531. This replacement explicitly covers spells,
                // including copies. Use the object's current colors.
                EitherColor(colors) => crate::layers::chars(st, *object)
                    .colors
                    .iter()
                    .any(|c| colors.contains(c)),
                _ if o.spell_copy => false,
                CardOrToken => true,
                Card => has_card(o),
                CreatureCard => {
                    has_card(o) && crate::layers::chars(st, *object).is(CardType::Creature)
                }
                InstantOrSorceryCard => {
                    has_card(o) && {
                        let c = crate::layers::chars(st, *object);
                        c.is(CardType::Instant) || c.is(CardType::Sorcery)
                    }
                }
            }
        }),
        (
            Replaces::CardToGraveyard | Replaces::OpponentCardToGraveyard,
            Proposed::Move {
                object,
                to: Zone::Graveyard,
                ..
            },
        ) => st.objects.get(object).is_some_and(|o| {
            has_card(o) && (matches!(replaces, Replaces::CardToGraveyard) || o.owner != you)
        }),
        // CR 701.8b, 702.89a. Includes lethal damage, deathtouch and
        // destruction forbidding regeneration. Sacrifice is not destruction.
        (
            Replaces::EnchantedDestroyed,
            Proposed::Move {
                object,
                to: Zone::Graveyard,
                cause,
                ..
            },
        ) => {
            cause.destroys()
                && st
                    .objects
                    .get(&source)
                    .is_some_and(|o| o.zone == Zone::Battlefield && o.attached_to == Some(*object))
                && crate::layers::chars(st, source).has_subtype("Aura")
                && st.object(*object).zone == Zone::Battlefield
        }
        // CR 106.6. Already qualified when the mana was spent.
        // A spell from hand may have no command-zone casts.
        (
            Replaces::RememberedEnters { per_command_cast },
            Proposed::Move {
                object,
                to: Zone::Battlefield,
                ..
            },
        ) => {
            who.about.contains(object)
                && st.object(*object).zone == Zone::Stack
                && (!per_command_cast || command_casts(st, *object) > 0)
        }
        // CR 700.4. Independent of damage and of the source of the
        // instruction. A different destination is not a death.
        (
            Replaces::RememberedDies,
            Proposed::Move {
                object,
                to: Zone::Graveyard,
                ..
            },
        ) => who.about.contains(object) && st.object(*object).zone == Zone::Battlefield,
        // CR 611.2c. For an actual damaged object, check the
        // optional creature qualification only as it would die.
        (
            Replaces::RememberedDamagedDies { creature_only },
            Proposed::Move {
                object,
                to: Zone::Graveyard,
                ..
            },
        ) => {
            who.about.contains(object)
                && st.object(*object).zone == Zone::Battlefield
                && (!creature_only
                    || crate::layers::chars(st, *object).is(card_model::CardType::Creature))
        }
        // D-2372. Read the spell face still on the stack, including
        // an Adventure, even when the spell failed to resolve.
        (
            Replaces::RememberedInstantOrSorceryToGraveyard,
            Proposed::Move {
                object,
                to: Zone::Graveyard,
                ..
            },
        ) => {
            who.about.contains(object)
                && st.object(*object).zone == Zone::Stack
                && st.object(*object).owner == you
                && {
                    let c = crate::layers::chars(st, *object);
                    c.is(card_model::CardType::Instant) || c.is(card_model::CardType::Sorcery)
                }
        }
        // CR 400.7. A return to hand or library is not replaced.
        (
            Replaces::RememberedSpellToGraveyard,
            Proposed::Move {
                object,
                to: Zone::Graveyard,
                ..
            },
        ) => {
            let resolves = matches!(
                ev,
                Proposed::Move {
                    cause: MoveCause::Resolve,
                    ..
                }
            );
            who.about.contains(object)
                && st.object(*object).zone == Zone::Stack
                && match with {
                    // D-1528. Only a card going to your own graveyard.
                    ReplaceWith::ExileUntilEndStep { .. } => {
                        resolves && st.object(*object).owner == you
                    }
                    // D-2234. Any player's spell, only on successful resolution.
                    ReplaceWith::LinkedExile => resolves,
                    _ => true,
                }
        }
        // CR 614.1a. The ability is on this particular object.
        // A direct move to exile is already the specified move.
        (Replaces::ThisLeaves, Proposed::Move { object, to, .. }) => {
            *object == source
                && !matches!(to, Zone::Battlefield | Zone::Exile)
                && st.object(source).zone == Zone::Battlefield
        }
        // CR 702.84a: the resolution watches the new battlefield object.
        // Exiling it already (e.g. to return it) isn't replaced.
        (Replaces::RememberedLeaves, Proposed::Move { object, to, .. }) => {
            !matches!(to, Zone::Battlefield | Zone::Exile)
                && who.about.contains(object)
                && st.object(*object).zone == Zone::Battlefield
        }
        (
            Replaces::ThisDies,
            Proposed::Move {
                object,
                to: Zone::Graveyard,
                ..
            },
        ) => *object == source && st.object(source).zone == Zone::Battlefield,
        // CR 700.4: "dies" — from the battlefield, judged as it is there now (its last
        // existence on the battlefield).
        (
            Replaces::Dies(sel),
            Proposed::Move {
                object,
                to: Zone::Graveyard,
                ..
            },
        ) => st.objects.get(object).is_some_and(|o| {
            o.zone == Zone::Battlefield && {
                let (attacking, blocking) = crate::layers::combat_role(st, *object);
                crate::layers::matches_parts(
                    &crate::chosen::bind_for(st, sel, source),
                    &crate::layers::chars(st, *object),
                    crate::layers::Facts {
                        id: *object,
                        controller: crate::layers::controller_of(st, *object),
                        owner: o.owner,
                        is_token: o.is_token,
                        tapped: o.tapped,
                        attacking,
                        blocking,
                        arrival: crate::layers::Arrival::of(st, o.arrived),
                    },
                    source,
                    you,
                )
            }
        }),
        // From the battlefield; from anywhere else see `applicable`.
        (
            Replaces::ThisToGraveyard,
            Proposed::Move {
                object,
                to: Zone::Graveyard,
                ..
            },
        ) => *object == source,
        // CR 614.12: checked against the permanent as it would exist on the battlefield.
        (
            Replaces::OtherEnters(sel),
            ev @ Proposed::Move {
                to: Zone::Battlefield,
                ..
            },
        ) => entering_matches(st, ev, sel, source, you),
        _ => false,
    }
}

/// CR 614.12, 614.17. Ask about the would-be permanent only
/// after the entry copy choices have settled.
pub(crate) fn forbidden_entry_counters(st: &GameState, ev: &Proposed) -> Vec<CounterKind> {
    if entering_counters(ev).is_empty() {
        return Vec::new();
    }
    let Some((recipient, _)) = as_it_would_exist(st, ev) else {
        return Vec::new();
    };
    entering_counters(ev)
        .iter()
        .filter_map(|&(kind, _)| {
            (!crate::layers::accepts_counters(st, &recipient, kind)).then_some(kind)
        })
        .collect()
}

/// CR 608.2d, 702.136a. The controller cannot select
/// the counter when that placement is impossible.
pub(crate) fn riot_needs_haste(st: &GameState, key: RepKey, ev: &Proposed) -> bool {
    matches!(key,RepKey::Static{ability,..} if matches!(st.catalog.ability(ability),
        AbilityDef::Replacement{with:ReplaceWith::Riot,..}))
        && as_it_would_exist(st, ev)
            .is_some_and(|(c, _)| !crate::layers::accepts_counters(st, &c, CounterKind::PlusOne))
}

/// The counters a permanent would enter the battlefield with (CR 122.6).
fn entering_counters(ev: &Proposed) -> &[(CounterKind, u32)] {
    match ev {
        Proposed::Move { counters, .. } | Proposed::TokenEnters { counters, .. } => counters,
        _ => &[],
    }
}

/// Does the permanent `ev` would put onto the battlefield match `sel` as it would exist
/// there (CR 614.12), for an ability of `source` controlled by `you`? A card or token
/// moving there from another zone, or a token being created (CR 111.2, 111.6). Never the
/// ability's own source: its own entering is `Replaces::ThisEnters`.
fn entering_matches(
    st: &GameState,
    ev: &Proposed,
    sel: &card_model::Selector,
    source: ObjectId,
    you: PlayerId,
) -> bool {
    match ev {
        Proposed::Move { object, .. } if *object == source => false,
        _ => as_it_would_exist(st, ev).is_some_and(|(c, facts)| {
            // "Of the chosen type": this ability's source's choice (CR 607.2d).
            let sel = crate::chosen::bind_for(st, sel, source);
            crate::layers::matches_parts(&sel, &c, facts, source, you)
        }),
    }
}

/// The permanent `ev` would put onto the battlefield, as it would exist there (CR 614.12):
/// with the counters and tapped state the event has so far, the continuous effects of its
/// own static abilities and those that already exist and would apply to it. Worked out on
/// a copy of the game in which the event has happened (D-073); `None` if `ev` puts no
/// permanent onto the battlefield. Its id is the copy's: never an object of the game.
pub(crate) fn as_it_would_exist(
    st: &GameState,
    ev: &Proposed,
) -> Option<(crate::layers::Characteristics, crate::layers::Facts)> {
    use crate::actions::{ActionResult, GameAction, MoveContext, execute_move};
    let action = match ev {
        Proposed::Move {
            object,
            to: Zone::Battlefield,
            position,
            controller,
            tapped,
            counters,
            face,
            copy,
            entering,
            meld,
            ..
        } => {
            if st.objects.get(object)?.zone == Zone::Battlefield {
                return None;
            }
            // (The face it enters with, as `perform` will move it: CR 712.8–712.11.)
            GameAction::MoveZone {
                object: *object,
                to: Zone::Battlefield,
                position: *position,
                controller: *controller,
                tapped: *tapped,
                counters: counters.clone(),
                face: *face,
                copy: copy.clone(),
                entering: entering.clone(),
                meld: *meld,
            }
        }
        // Its characteristics are those its creator defines (CR 111.3): for a copy, the
        // copiable values (CR 707.2).
        Proposed::TokenEnters {
            creator,
            token,
            controller,
            tapped,
            counters,
            copy,
            token_pt,
            entering,
            ..
        } => GameAction::CreateToken {
            creator: creator.unwrap_or(*controller),
            token_pt: *token_pt,
            entering: entering.clone(),
            token: *token,
            controller: *controller,
            tapped: *tapped,
            counters: counters.clone(),
            copy: copy
                .as_ref()
                .and_then(|c| c.values.clone().map(alloc::boxed::Box::new)),
        },
        _ => return None,
    };
    let mut copy = st.clone();
    let context = MoveContext {
        countered: ev.countered(),
        ..MoveContext::default()
    };
    let ActionResult::Moved(id) = execute_move(&mut copy, action, context) else {
        return None;
    };
    let o = copy.object(id);
    let facts = crate::layers::Facts {
        id,
        controller: crate::layers::controller_of(&copy, id),
        owner: o.owner,
        is_token: o.is_token,
        tapped: o.tapped,
        attacking: false,
        blocking: false,
        arrival: crate::layers::Arrival::of(&copy, o.arrived),
    };
    Some((crate::layers::chars(&copy, id), facts))
}

/// CR 303.4i. An Aura token created attached to a specific permanent
/// cannot be redirected to a different host. Check the prospective
/// Aura before offering any replacements for creating this token.
pub(crate) fn can_create_attached(
    st: &GameState,
    token: CardDefId,
    controller: PlayerId,
    host: ObjectId,
    copy: Option<alloc::boxed::Box<TokenCopy>>,
) -> bool {
    let check_kind = copy.is_some();
    let ev = Proposed::TokenEnters {
        creator: None,
        prepared: false,
        token,
        controller,
        attach_to: Some(Target::Object(host)),
        token_pt: None,
        tapped: false,
        attacking: false,
        blocking: None,
        counters: Vec::new(),
        entering: None,
        copy,
    };
    let Some((aura, _)) = as_it_would_exist(st, &ev) else {
        return false;
    };
    // CR 701.3b. A non-Aura token still enters even when
    // its attachment will be impossible.
    if check_kind && crate::attach::kind(&aura) != crate::attach::Kind::Aura {
        return true;
    }
    let enchant: Vec<_> = aura
        .abilities
        .iter()
        .filter_map(|a| match st.catalog.ability(*a) {
            AbilityDef::Enchant(f) => Some(f.clone()),
            _ => None,
        })
        .collect();
    crate::attach::may_enchant(st, None, &aura, &enchant, host)
}

// CR 111.2, 608.3f. The creator owns the token. A spell copy
// enters from the stack instead of being created.
fn first_token_creation(st: &GameState, you: PlayerId) -> bool {
    !st.zone_entries.iter().any(|e| {
        e.to == Zone::Battlefield && e.old.is_none() && e.lki.is_token && e.lki.owner == you
    })
}

fn other_copy_models(st: &GameState, source: ObjectId) -> impl Iterator<Item = ObjectId> + '_ {
    let view = crate::layers::view(st);
    st.zones.battlefield.iter().copied().filter(move |&id| {
        id != source
            && st.object(id).phased.is_none()
            && view
                .get(&id)
                .is_some_and(|c| c.is(card_model::CardType::Creature))
    })
}

fn attached_copy_model(st: &GameState, source: ObjectId, with: &ReplaceWith) -> Option<ObjectId> {
    let host = st.objects.get(&source)?.attached_to?;
    (st.objects.get(&host)?.zone == Zone::Battlefield
        && (*with == ReplaceWith::FirstTokensAsEnchanted
            || crate::layers::chars(st, host).is(card_model::CardType::Creature)))
    .then_some(host)
}

/// D-1416, D-1340. One replacement choice for this creator, including
/// simultaneous copies of several different originals. Preserve the
/// creation instruction's extras, but replace all copiable values.
pub(crate) fn token_choice(
    st: &mut GameState,
    key: RepKey,
    creator: PlayerId,
    picked: &crate::decision::OptionDesc,
    queue: &mut Vec<Pending>,
) {
    let RepKey::Static {
        source, ability, ..
    } = key
    else {
        unreachable!("static token replacement")
    };
    use crate::decision::OptionDesc;
    let replacement = match picked {
        OptionDesc::Card { card } => {
            let values = crate::copy::token_values(st, *card);
            Some((values.card, Some(values)))
        }
        OptionDesc::Instruction { index, .. } => {
            let AbilityDef::Replacement {
                with: ReplaceWith::ChooseTokensInstead(choices),
                ..
            } = st.catalog.ability(ability)
            else {
                unreachable!("template choice")
            };
            Some((
                st.catalog
                    .find(&choices[usize::from(*index)])
                    .expect("validated template"),
                None,
            ))
        }
        OptionDesc::Decline => None,
        _ => unreachable!("optional token replacement"),
    };
    for pending in queue.iter_mut() {
        let Proposed::CreateTokens {
            controller,
            token,
            count,
            more,
            copy,
            token_pt,
            ..
        } = &mut pending.event
        else {
            continue;
        };
        if *controller != creator {
            continue;
        }
        pending.applied.push(key);
        let Some((template, values)) = &replacement else {
            continue;
        };
        *token = *template;
        *token_pt = None;
        for (_, n) in more.drain(..) {
            *count = count.saturating_add(n);
        }
        // A template needs no copy record unless the event already
        // carries extra instructions such as attacking each opponent.
        if copy.is_none() && values.is_none() {
            continue;
        }
        let data = copy.get_or_insert_with(|| {
            alloc::boxed::Box::new(TokenCopy {
                values: None,
                embalmed: false,
                tapped: false,
                attacking: false,
                per_opponent: None,
                gains: Vec::new(),
                source,
                controller: creator,
                card: ability.card,
            })
        });
        data.values = values.clone();
        if let Some(split) = &mut data.per_opponent {
            split.assigned = alloc::vec![
                split
                    .assigned
                    .iter()
                    .copied()
                    .fold(0u32, u32::saturating_add)
            ];
        }
    }
    if replacement.is_none() {
        return;
    }
    // CR 614.16. A later effect adding a fixed number of extra
    // tokens should see just one group after replacing mixed copies.
    queue.dedup_by(|next, prior| {
        if !prior.applied.contains(&key) || next.applied != prior.applied {
            return false;
        }
        let Proposed::CreateTokens { count: n, .. } = &prior.event else {
            return false;
        };
        let mut candidate = next.event.clone();
        let Proposed::CreateTokens { count, copy, .. } = &mut candidate else {
            return false;
        };
        if copy.as_ref().is_some_and(|c| c.per_opponent.is_some()) {
            return false;
        }
        let extra = core::mem::replace(count, *n);
        if candidate != prior.event {
            return false;
        }
        let Proposed::CreateTokens { count, .. } = &mut prior.event else {
            unreachable!()
        };
        *count = count.saturating_add(extra);
        true
    });
    st.emit(crate::events::Event::Replaced { source });
}

/// Every kind of token an event creates, with how many (CR 616.1f: one event).
pub fn token_kinds(ev: &Proposed) -> Vec<(CardDefId, u32)> {
    match ev {
        Proposed::CreateTokens {
            token, count, more, ..
        } => core::iter::once((*token, *count))
            .chain(more.iter().copied())
            .collect(),
        _ => Vec::new(),
    }
}

/// Is a token of kind `token`, about to be created under `controller`'s control, what
/// `sel` says (for the ability of `who`)? Judged as it would be created: its printed
/// characteristics (CR 111.4).
fn token_hit(
    st: &GameState,
    token: CardDefId,
    controller: PlayerId,
    sel: &card_model::Selector,
    who: Bearer<'_>,
    copy: Option<&crate::copy::Copiable>,
    token_pt: Option<(i32, i32)>,
) -> bool {
    // A token that's a copy has the copiable values (CR 707.2).
    let mut c = match copy {
        Some(v) => crate::copy::characteristics(&st.catalog, v, controller),
        None => crate::layers::Characteristics::printed(token, st.catalog.get(token), controller),
    };
    if let Some((p, t)) = token_pt {
        c.power = Some(p);
        c.toughness = Some(t);
    }
    crate::layers::matches_parts(
        &crate::chosen::bind_for(st, sel, who.source),
        &c,
        crate::layers::Facts {
            // Not an object yet: never the ability's source.
            id: ObjectId(u32::MAX),
            controller,
            owner: controller,
            is_token: true,
            tapped: false,
            attacking: false,
            blocking: false,
            // A token about to be created is, once it is, one that entered this turn.
            arrival: crate::layers::Arrival {
                this_turn: true,
                milled: false,
                from: None,
                cast: None,
            },
        },
        who.source,
        who.controller,
    )
}

/// Only the first group may be copies. An extra token with the same
/// definition has its own characteristics (CR 707.2).
fn copy_of(
    copy: &Option<alloc::boxed::Box<TokenCopy>>,
    group: usize,
) -> Option<&crate::copy::Copiable> {
    copy.as_ref()
        .filter(|_| group == 0)
        .and_then(|c| c.values.as_ref())
}

/// CR 614.5, 614.16. Mark the chosen effect used for the entire
/// creation. A fixed addition occurs once, a per-token modification
/// applies across all matching models. Optional choices use token_choice.
pub(crate) fn replace_copy_groups(st: &mut GameState, key: RepKey, groups: &mut [Pending]) {
    let (who, ability) = match key {
        RepKey::Static {
            source, ability, ..
        } => (
            Bearer {
                source,
                controller: crate::layers::controller_of(st, source),
                about: &[],
            },
            ability,
        ),
        RepKey::Lasting { id, index } => {
            let e = st
                .lasting
                .iter()
                .find(|e| e.id == id)
                .expect("active replacement");
            (
                Bearer {
                    source: e.source,
                    controller: e.controller,
                    about: e.about.as_slice(),
                },
                e.abilities[usize::from(index)],
            )
        }
        _ => unreachable!("token replacement ability"),
    };
    let AbilityDef::Replacement { replaces, with } = st.catalog.ability(ability) else {
        unreachable!("token replacement ability")
    };
    let fixed = matches!(with, ReplaceWith::AddTokens { n: Some(_), .. });
    let mut changed = false;
    for p in groups {
        p.applied.push(key);
        if (fixed && changed) || !applies(st, who, None, replaces, with, &p.event) {
            continue;
        }
        p.event = match (replaces, with) {
            (Replaces::Tokens { token, .. }, _) => {
                replace_tokens(st, p.event.clone(), token, who, with)
            }
            (Replaces::CreateTokens, ReplaceWith::Twice) => {
                modify(p.event.clone(), ReplaceWith::Twice)
            }
            _ => unreachable!("validated token modifier"),
        };
        changed = true;
    }
    st.emit(crate::events::Event::Replaced { source: who.source });
}

/// The event after a token replacement effect — about tokens matching `token` — has
/// modified it. Kinds that end up the same are merged, in first-seen order.
fn replace_tokens(
    st: &GameState,
    ev: Proposed,
    token: &card_model::Selector,
    who: Bearer<'_>,
    with: &ReplaceWith,
) -> Proposed {
    let Proposed::CreateTokens {
        controller,
        token: first,
        token_pt,
        attach_to,
        ref initial_counters,
        ref copy,
        tapped,
        attacking,
        blocking,
        ..
    } = ev
    else {
        unreachable!("a token replacement on {ev:?}")
    };
    let copy = copy.clone();
    let kinds = token_kinds(&ev);
    let hit = |i, t: CardDefId| {
        token_hit(
            st,
            t,
            controller,
            token,
            who,
            copy_of(&copy, i),
            token_pt.filter(|_| i == 0),
        )
    };
    let find = |key: &alloc::string::String| st.catalog.find(key).expect("validated by card-db");
    let replaced = matches!(with, ReplaceWith::ReplaceTokens(_)) && hit(0, first);
    // Keep a surviving group with its own copiable values separate
    // from newly added tokens, even if both use the same template.
    let keep = !replaced && (token_pt.is_some() || copy_of(&copy, 0).is_some());
    let mut out: Vec<(CardDefId, u32, u32)> = Vec::new();
    let assigned = |i: usize| {
        copy.as_ref()
            .and_then(|c| c.per_opponent.as_ref())
            .map_or(0, |m| m.assigned[i])
    };
    let mut add = |t: CardDefId, n: u32, per_opponent: u32| match out
        .iter_mut()
        .skip(usize::from(keep))
        .find(|(k, _, _)| *k == t)
    {
        Some((_, m, a)) => {
            *m = m.saturating_add(n);
            *a = a.saturating_add(per_opponent);
        }
        None => out.push((t, n, per_opponent)),
    };
    match with {
        ReplaceWith::Scale(c) => {
            for (i, (t, n)) in kinds.into_iter().enumerate() {
                let scale = hit(i, t);
                let amount = |x| if scale { c.apply(x) } else { x };
                add(t, amount(n), amount(assigned(i)));
            }
        }
        ReplaceWith::Twice => {
            for (i, (t, n)) in kinds.into_iter().enumerate() {
                let factor = if hit(i, t) { 2 } else { 1 };
                add(
                    t,
                    n.saturating_mul(factor),
                    assigned(i).saturating_mul(factor),
                );
            }
        }
        ReplaceWith::AddTokens { tokens, n } => {
            let those = kinds
                .iter()
                .enumerate()
                .filter(|(i, (t, _))| hit(*i, *t))
                .fold((0u32, 0u32), |(a, b), (i, (_, n))| {
                    (a.saturating_add(*n), b.saturating_add(assigned(i)))
                });
            for (i, (t, n)) in kinds.into_iter().enumerate() {
                add(t, n, assigned(i));
            }
            for key in tokens {
                let (total, each) = n.map_or(those, |fixed| (fixed, 0));
                add(find(key), total, each);
            }
        }
        ReplaceWith::ReplaceTokens(tokens) => {
            for (i, (t, n)) in kinds.into_iter().enumerate() {
                if hit(i, t) {
                    for key in tokens {
                        add(find(key), n, assigned(i));
                    }
                } else {
                    add(t, n, assigned(i));
                }
            }
        }
        w => unreachable!("{w:?} doesn't modify tokens"),
    }
    // Copiable values belong only to the original group. Other
    // instructions still apply to the entire event (D-224).
    let mut copy = copy;
    if replaced && let Some(c) = &mut copy {
        c.values = None;
    }
    if let Some(m) = copy.as_mut().and_then(|c| c.per_opponent.as_mut()) {
        m.assigned = out.iter().map(|t| t.2).collect();
    }
    let (token, count, _) = out.remove(0);
    Proposed::CreateTokens {
        token,
        count,
        controller,
        more: out.into_iter().map(|(t, n, _)| (t, n)).collect(),
        tapped,
        attacking,
        blocking,
        token_pt: token_pt.filter(|_| !replaced),
        initial_counters: initial_counters.clone(),
        attach_to,
        copy,
    }
}

/// The event after a counter replacement effect — about counters of `kind` (any, if
/// `None`) — has modified it: "twice that many", "that many plus one" of each kind.
fn replace_counters(ev: Proposed, kind: Option<CounterKind>, c: card_model::Calc) -> Proposed {
    let ours = |k: CounterKind| kind.is_none_or(|kind| kind == k);
    let mut ev = ev;
    match &mut ev {
        Proposed::PutCounters {
            kind: k,
            count,
            from_effect,
            ..
        } if ours(*k) => {
            *from_effect = true;
            *count = c.apply(*count);
        }
        Proposed::PlayerCounters { kind: k, count, .. } if ours(*k) => *count = c.apply(*count),
        Proposed::Move { counters, .. } | Proposed::TokenEnters { counters, .. } => {
            for (k, n) in counters.iter_mut() {
                if ours(*k) && *n > 0 {
                    *n = c.apply(*n);
                }
            }
        }
        _ => {}
    }
    ev
}

/// CR 601.2i, 903.3, 903.8. Look up the physical commander,
/// independently of other commanders. The cast from the command
/// zone, if any, is recorded before the spell can resolve.
fn command_casts(st: &GameState, object: ObjectId) -> u32 {
    let o = st.object(object);
    st.player(o.owner)
        .commander_casts
        .get(&o.card_instance)
        .copied()
        .unwrap_or(0)
}

/// What a `Replaces` about tokens or counters makes of `with` on `ev`, if that is what
/// it is (D-073); `None` for every other replacement effect.
fn replace_amounts(
    st: &GameState,
    who: Bearer<'_>,
    replaces: &Replaces,
    with: &ReplaceWith,
    ev: &Proposed,
) -> Option<Proposed> {
    match (replaces, with) {
        (
            Replaces::RememberedEnters {
                per_command_cast: true,
            },
            ReplaceWith::EntersWithCounters { kind, .. },
        ) => {
            let Proposed::Move { object, .. } = ev else {
                return None;
            };
            Some(modify(
                ev.clone(),
                ReplaceWith::EntersWithCounters {
                    kind: *kind,
                    n: command_casts(st, *object),
                },
            ))
        }
        (Replaces::Tokens { token, .. }, _) => {
            Some(replace_tokens(st, ev.clone(), token, who, with))
        }
        (Replaces::OpponentMills, ReplaceWith::Scale(c)) => {
            let mut ev = ev.clone();
            if let Proposed::Mill { count, order, .. } = &mut ev {
                *count = c.apply(*count);
                *order = true;
            }
            Some(ev)
        }
        (Replaces::LandProducesMultiple, ReplaceWith::OneColorless) => {
            let mut ev = ev.clone();
            if let Proposed::ProduceMana { units, factor, .. } = &mut ev {
                units.clear();
                units.push(crate::mana::ManaType::Colorless);
                *factor = 1;
            }
            Some(ev)
        }
        (Replaces::ProduceMana { .. }, ReplaceWith::Scale(c)) => {
            let mut ev = ev.clone();
            if let Proposed::ProduceMana { factor, .. } = &mut ev {
                *factor = c.apply(*factor);
            }
            Some(ev)
        }
        (Replaces::Counters { kind, .. }, ReplaceWith::Scale(c)) => {
            Some(replace_counters(ev.clone(), *kind, *c))
        }
        // CR 614.1a, 616.1. Only applicable to damage below the
        // replacing permanent's current power.
        (Replaces::Damage { .. }, ReplaceWith::RaiseDamageToPower) => {
            let mut ev = ev.clone();
            if let Proposed::Damage { amount, .. } = &mut ev {
                *amount = damage_threshold(st, who.source);
            }
            Some(ev)
        }
        // CR 107.1b, 120.4b. Modify the original source's damage
        // to this recipient. A negative power participates in the sum.
        (Replaces::Damage { .. }, ReplaceWith::DamagePlus(value)) => {
            use card_model::DamageBonus;
            let mut ev = ev.clone();
            if let Proposed::Damage { amount, .. } = &mut ev {
                *amount = match value {
                    DamageBonus::Revolt(n) => amount.saturating_add(n.get()),
                    DamageBonus::Power => amount.saturating_add_signed(
                        crate::layers::chars(st, who.source).power.unwrap_or(0),
                    ),
                    DamageBonus::Counters(k) => {
                        amount.saturating_add(st.object(who.source).counters_of(*k))
                    }
                };
            }
            Some(ev)
        }
        // CR 614.1a, 120.4b: "it deals double that damage / that much damage plus 2
        // instead" — to this recipient (each recipient's damage is its own event). Doubled
        // to nothing ("minus one" of 1) is no damage (CR 614.7a): the event stays, with 0,
        // and deals none.
        (Replaces::Damage { .. }, ReplaceWith::Scale(c)) => {
            let mut ev = ev.clone();
            if let Proposed::Damage { amount, .. } = &mut ev {
                *amount = c.apply(*amount);
            }
            Some(ev)
        }
        (Replaces::Damage { .. }, ReplaceWith::Redirect(dest)) => {
            let redirected = redirect_target(st, who, *dest, ev)?;
            let mut ev = ev.clone();
            if let Proposed::Damage { target, .. } = &mut ev {
                *target = redirected;
            }
            Some(ev)
        }
        // CR 120.4b, 614.6. This isn't prevention. The resulting
        // mill is subject to its own replacements (CR 701.17).
        (Replaces::Damage { .. }, ReplaceWith::DamageMill) => {
            let Proposed::Damage {
                target: DamageTarget::Player(player),
                amount,
                ..
            } = *ev
            else {
                return None;
            };
            Some(Proposed::Mill {
                player,
                count: amount,
                order: true,
            })
        }
        // CR 614.1a, 614.16. No damage is dealt or prevented.
        (Replaces::Damage { .. }, ReplaceWith::DamageCounters(kind)) => {
            let Proposed::Damage {
                target: DamageTarget::Object(object),
                amount,
                ..
            } = ev
            else {
                return None;
            };
            Some(Proposed::PutCounters {
                by: Some(who.controller),
                from_effect: true,
                object: *object,
                kind: *kind,
                count: *amount,
            })
        }
        (Replaces::DamageLifeLoss { .. }, ReplaceWith::LifeFloor(floor)) => {
            let Proposed::DamageLifeLoss { player, gain, .. } = *ev else {
                return None;
            };
            Some(Proposed::DamageLifeLoss {
                player,
                gain,
                amount: available_above(st, player, gain, *floor)?,
            })
        }
        (Replaces::OpponentLosesLifeOnYourTurn, ReplaceWith::Scale(c)) => {
            let mut ev = ev.clone();
            if let Proposed::LoseLife { amount, .. }
            | Proposed::PayLife { amount, .. }
            | Proposed::DamageLifeLoss { amount, .. } = &mut ev
            {
                *amount = c.apply(*amount);
            }
            Some(ev)
        }
        // CR 614.6, 616.1 (2026-11-06). Continue checking the
        // modified event for loss replacements before performing it.
        (Replaces::GainLife(_) | Replaces::GainLifeAtMost(_), ReplaceWith::LoseLifeInstead) => {
            let Proposed::GainLife { player, amount } = *ev else {
                return None;
            };
            Some(Proposed::LoseLife { player, amount })
        }
        // "You gain twice that much life instead."
        (Replaces::GainLife(_) | Replaces::GainLifeAtMost(_), ReplaceWith::Scale(c)) => {
            let mut ev = ev.clone();
            if let Proposed::GainLife { amount, .. } = &mut ev {
                *amount = c.apply(*amount);
            }
            Some(ev)
        }
        (Replaces::Counters { kind, .. }, ReplaceWith::Twice) => Some(replace_counters(
            ev.clone(),
            *kind,
            card_model::Calc::Times(2),
        )),
        (Replaces::PlayerCounters { kind, .. }, ReplaceWith::Scale(c)) => {
            Some(replace_counters(ev.clone(), *kind, *c))
        }
        (Replaces::PlayerCounters { kind, .. }, ReplaceWith::Twice) => Some(replace_counters(
            ev.clone(),
            *kind,
            card_model::Calc::Times(2),
        )),
        _ => None,
    }
}

/// CR 701.19c: can a regeneration shield be applied to the permanent's destruction? Not if
/// a static ability of a permanent, or a rule a lasting effect carries, says it "can't be
/// regenerated".
pub fn can_be_regenerated(st: &GameState, object: ObjectId) -> bool {
    use card_model::Affected;
    let affects = |affected: &Affected, who: Bearer<'_>| match affected {
        Affected::This => object == who.source,
        Affected::Pair => st
            .paired_with(who.source)
            .is_some_and(|other| object == who.source || object == other),
        Affected::Remembered => who.about.contains(&object),
        Affected::InZones { .. } | Affected::Qualified { .. } => false,
        Affected::Enchanted => {
            st.objects.get(&who.source).and_then(|o| o.attached_to) == Some(object)
        }
        Affected::All(sel) => crate::layers::matches(
            st,
            sel,
            &crate::layers::chars(st, object),
            st.object(object),
            who.source,
            who.controller,
        ),
    };
    for &source in &st.zones.battlefield {
        for (_, a) in abilities(st, source) {
            if let AbilityDef::CantBeRegenerated(affected) = a
                && affects(
                    affected,
                    Bearer {
                        source,
                        controller: crate::layers::controller_of(st, source),
                        about: &[],
                    },
                )
            {
                return false;
            }
        }
    }
    for (e, _, a) in crate::effects::lasting_abilities(st) {
        if let AbilityDef::CantBeRegenerated(affected) = a
            && affects(
                affected,
                Bearer {
                    source: e.source,
                    controller: e.controller,
                    about: e.about.as_slice(),
                },
            )
        {
            return false;
        }
    }
    true
}

/// CR 615.7 (2026-11-06): apply up to `share` points of the shield to
/// this source. Return whether there is damage left to deal.
pub(crate) fn prevent(st: &mut GameState, id: u32, event: &mut Proposed, share: u32) -> bool {
    let Proposed::Damage { target, amount, .. } = event else {
        unreachable!("prevention shields only apply to damage")
    };
    let n = share.min(*amount);
    if n > 0 {
        crate::actions::execute(st, crate::actions::GameAction::ConsumeShield { id, n });
        st.emit(crate::events::Event::DamagePrevented {
            target: *target,
            amount: n,
        });
        *amount -= n;
    }
    *amount > 0
}

/// Apply `key` to `ev`. `None` = the event no longer happens (e.g. all damage prevented,
/// CR 614.7a). Shield use is recorded through the action chokepoint.
pub fn apply(st: &mut GameState, key: RepKey, mut ev: Proposed) -> Option<Proposed> {
    match key {
        // CR 702.16e: all of it is prevented.
        RepKey::Protection { .. } | RepKey::Reflect(_) => {
            if let Proposed::Damage { target, amount, .. } = ev {
                if let RepKey::Reflect(id) = key {
                    crate::actions::execute(
                        st,
                        crate::actions::GameAction::ConsumeShield { id, n: 1 },
                    );
                }
                st.emit(crate::events::Event::DamagePrevented { target, amount });
            }
            None
        }
        // CR 122.1c: "instead remove a shield counter from it" / "prevent that damage and
        // remove a shield counter from it".
        RepKey::ShieldCounter { object } => match ev {
            Proposed::Damage {
                source,
                target,
                amount,
                ..
            } => {
                st.emit(crate::events::Event::DamagePrevented { target, amount });
                Some(Proposed::ShieldCounterUsed {
                    object,
                    instead_of: Some(crate::events::Instead::Damage { source, amount }),
                })
            }
            _ => Some(Proposed::ShieldCounterUsed {
                object,
                instead_of: Some(crate::events::Instead::Destroyed),
            }),
        },
        RepKey::EntryCounter { .. } | RepKey::EntryBothCounters { .. } => {
            if let Proposed::Move {
                cause:
                    MoveCause::CounterOnEntryIf { source, .. }
                    | MoveCause::CreatureAndLoyaltyCounters { source },
                ..
            } = &ev
            {
                st.emit(crate::events::Event::Replaced { source: *source });
            }
            let add = |event, kind| modify(event, ReplaceWith::EntersWithCounters { kind, n: 1 });
            Some(match key {
                RepKey::EntryCounter { kind, .. } => add(ev, kind),
                _ => add(add(ev, CounterKind::PlusOne), CounterKind::LOYALTY),
            })
        }
        // CR 122.1h: "exile it instead".
        RepKey::FinalityCounter { object } => {
            let mut ev = ev;
            if let Proposed::Move {
                to,
                position,
                shuffle,
                ..
            } = &mut ev
            {
                *to = Zone::Exile;
                *position = LibraryPosition::Top;
                *shuffle = false;
            }
            st.emit(crate::events::Event::CounterInstead {
                object,
                kind: CounterKind::FINALITY,
                instead_of: crate::events::Instead::PutIntoGraveyard,
            });
            Some(ev)
        }
        // CR 701.19a: the shield is used up, and the destruction becomes regeneration.
        RepKey::Shield(id) if st.shields.iter().any(|s| s.id == id && s.regenerate) => {
            let Proposed::Move { object, .. } = ev else {
                unreachable!("a regeneration shield only applies to destruction")
            };
            crate::actions::execute(st, crate::actions::GameAction::ConsumeShield { id, n: 1 });
            Some(Proposed::Regenerate { object })
        }
        RepKey::Shield(id) => {
            let mut event = ev;
            let remaining = st
                .shields
                .iter()
                .find(|s| s.id == id)
                .expect("live shield")
                .remaining;
            prevent(st, id, &mut event, remaining).then_some(event)
        }
        RepKey::ResolveAdventure { spell } => {
            // CR 716.3d. A competing exile does not grant permission.
            let player = st.stack_object(spell).expect("resolving spell").controller;
            crate::actions::execute(
                st,
                crate::actions::GameAction::SendOnAdventure { spell, player },
            );
            if let Proposed::Move { to, .. } = &mut ev {
                *to = Zone::Exile;
            }
            Some(ev)
        }
        RepKey::ResolveOmen { .. } => {
            if let Proposed::Move { to, shuffle, .. } = &mut ev {
                *to = Zone::Library;
                *shuffle = true;
            }
            Some(ev)
        }
        RepKey::CommanderReturn => {
            let mut ev = ev;
            if let Proposed::Move {
                object,
                meld,
                to,
                position,
                shuffle,
                counters,
                tapped,
                attach_to,
                ..
            } = &mut ev
            {
                let composite =
                    st.object(*object).meld.is_some() || !st.object(*object).merged.is_empty();
                if composite {
                    *meld = Some(crate::meld::MeldMove::Command {
                        other_to: *to,
                        position: *position,
                    });
                }
                // CR 903.9c. Other components can still enter that library.
                *shuffle &= *to == Zone::Library && composite;
                *to = Zone::Command;
                *position = LibraryPosition::Top;
                counters.clear();
                *tapped = false;
                *attach_to = None;
            }
            Some(ev)
        }
        RepKey::Lasting { id, index } => {
            let e = st
                .lasting
                .iter()
                .find(|e| e.id == id)
                .expect("a lasting effect in force");
            let source = e.source;
            let ability = st.catalog.ability(e.abilities[index as usize]);
            if redirect_merged_cards(st, &mut ev, ability) {
                st.emit(crate::events::Event::Replaced { source });
                return Some(ev);
            }
            // D-1323. Keep control, status, counters and separate grants.
            // Copying changes the token's values, not its creation event.
            if matches!(
                ability,
                AbilityDef::Replacement {
                    with: ReplaceWith::EntersAsRememberedCopy,
                    ..
                }
            ) {
                let values = e
                    .about
                    .map(|id| crate::copy::values(st, id))
                    .or_else(|| e.copy_lki.as_deref().cloned())
                    .expect("a public model or its last values");
                match &mut ev {
                    Proposed::Move { copy, .. } => *copy = Some(alloc::boxed::Box::new(values)),
                    Proposed::TokenEnters {
                        copy,
                        token_pt,
                        controller,
                        ..
                    } => {
                        *token_pt = None;
                        let c = copy.get_or_insert_with(|| {
                            alloc::boxed::Box::new(TokenCopy {
                                values: None,
                                embalmed: false,
                                tapped: false,
                                attacking: false,
                                per_opponent: None,
                                gains: Vec::new(),
                                source,
                                controller: *controller,
                                card: e.abilities[index as usize].card,
                            })
                        });
                        c.values = Some(values);
                    }
                    _ => unreachable!("entry replacement"),
                }
                st.emit(crate::events::Event::Replaced { source });
                return Some(ev);
            }
            // CR 614.10a: only the chosen effect is consumed.
            if matches!(ability, AbilityDef::SkipNextUntapStep) {
                crate::actions::execute(st, crate::actions::GameAction::SkipUntapStep { id });
                st.emit(crate::events::Event::Replaced { source });
                return None;
            }
            let AbilityDef::Replacement { with, replaces } = ability else {
                unreachable!()
            };
            let who = Bearer {
                source,
                controller: e.controller,
                about: e.about.as_slice(),
            };
            if let Some(ev) = replace_amounts(st, who, replaces, with, &ev) {
                st.emit(crate::events::Event::Replaced { source });
                return Some(ev);
            }
            if let ReplaceWith::EntersWithCountersForTypes(_)
            | ReplaceWith::EntersWithCountersFromSource(_)
            | ReplaceWith::EntersWithCountersFromSpellValue { .. } = with
                && let Some(n) = e.fixed_count
            {
                st.emit(crate::events::Event::Replaced { source });
                return Some(modify(
                    ev,
                    ReplaceWith::EntersWithCounters {
                        kind: CounterKind::PlusOne,
                        n,
                    },
                ));
            }
            if let ReplaceWith::EntersWithCountersAndKeyword { n, keyword } = with {
                let grant = crate::effects::EntryKeyword {
                    source,
                    controller: e.controller,
                    card: e.abilities[index as usize].card,
                    keyword: *keyword,
                };
                let mut ev = modify(
                    ev,
                    ReplaceWith::EntersWithCounters {
                        kind: CounterKind::PlusOne,
                        n: *n,
                    },
                );
                let Proposed::Move { entering, .. } = &mut ev else {
                    unreachable!("the remembered spell enters")
                };
                entering
                    .get_or_insert_with(|| {
                        alloc::boxed::Box::new(crate::effects::EnteringEffect {
                            copiable: Vec::new(),
                            text_change: None,
                            source,
                            controller: e.controller,
                            card: grant.card,
                            effects: Vec::new(),
                            temporary: Vec::new(),
                            emblems: Vec::new(),
                            player_links: Vec::new(),
                        })
                    })
                    .temporary
                    .push(grant);
                st.emit(crate::events::Event::Replaced { source });
                return Some(ev);
            }
            let with = with.clone();
            st.emit(crate::events::Event::Replaced { source });
            replace(st, ev, with)
        }
        RepKey::Static {
            source, ability, ..
        } => {
            // CR 702.27a, 702.34a, 702.88a. Re-evaluate other
            // replacements against the resulting destination.
            let a = st.catalog.ability(ability);
            if redirect_merged_cards(st, &mut ev, a) {
                st.emit(crate::events::Event::Replaced { source });
                return Some(ev);
            }
            let destination = match a {
                AbilityDef::Aftermath
                | AbilityDef::JumpStart
                | AbilityDef::AlternativeCost(_)
                | AbilityDef::Rebound { .. } => Some(Zone::Exile),
                AbilityDef::OptionalCost {
                    kind: card_model::OptionalCostKind::Buyback,
                    ..
                } => Some(Zone::Hand),
                _ => None,
            };
            if let Some(destination) = destination {
                let mut ev = ev;
                if let Proposed::Move {
                    to,
                    position,
                    shuffle,
                    controller,
                    cause,
                    madness,
                    ..
                } = &mut ev
                {
                    if let Some(trigger) = a.madness_trigger_index() {
                        *madness = Some(AbilityId::granted(ability.card, trigger));
                    }
                    if let AbilityDef::Rebound { upkeep } = a {
                        *cause = MoveCause::Rebound {
                            upkeep: AbilityId::granted(ability.card, *upkeep),
                        };
                    }
                    *to = destination;
                    *position = LibraryPosition::Top;
                    *shuffle = false;
                    *controller = None;
                }
                st.emit(crate::events::Event::Replaced { source });
                return Some(ev);
            }
            let AbilityDef::Replacement { with, replaces } = st.catalog.ability(ability) else {
                unreachable!()
            };
            // (A permanent's ability, or an emblem's, CR 114.4.)
            if st
                .objects
                .get(&source)
                .is_some_and(|o| o.zone == Zone::Battlefield || o.emblem.is_some())
            {
                let who = Bearer {
                    source,
                    controller: crate::layers::controller_of(st, source),
                    about: &[],
                };
                if let (ReplaceWith::PreventAmount(n), Proposed::Damage { amount, target, .. }) =
                    (with, &mut ev)
                {
                    use card_model::PreventionAmount;
                    let limit = match n {
                        PreventionAmount::Fixed(n) => *n,
                        PreventionAmount::HalfUp => amount.div_ceil(2),
                        PreventionAmount::AllBut(n) => amount.saturating_sub(*n),
                        PreventionAmount::Count(sel) => {
                            let sel = crate::chosen::bind_for(st, sel, source);
                            st.zones
                                .battlefield
                                .iter()
                                .filter(|&&id| {
                                    crate::layers::matches(
                                        st,
                                        &sel,
                                        &crate::layers::chars(st, id),
                                        st.object(id),
                                        source,
                                        who.controller,
                                    )
                                })
                                .count() as u32
                        }
                    };
                    // CR 615.10. A new allowance for each damage
                    // event, including simultaneous different sources.
                    let prevented = limit.min(*amount);
                    if prevented > 0 {
                        *amount -= prevented;
                        st.emit(crate::events::Event::Replaced { source });
                        st.emit(crate::events::Event::DamagePrevented {
                            target: *target,
                            amount: prevented,
                        });
                    }
                    return (*amount > 0).then_some(ev);
                }
                if let Some(ev) = replace_amounts(st, who, replaces, with, &ev) {
                    st.emit(crate::events::Event::Replaced { source });
                    return Some(ev);
                }
            }
            if *with == ReplaceWith::UmbraArmor
                && let Proposed::Move { object, .. } = ev
            {
                st.emit(crate::events::Event::Replaced { source });
                return Some(Proposed::UmbraArmor {
                    object,
                    aura: source,
                });
            }
            let mut with = with.clone();
            if matches!(
                with,
                ReplaceWith::EntersWithCounters {
                    kind: CounterKind::LOYALTY,
                    ..
                } | ReplaceWith::EntersWithCounted {
                    kind: CounterKind::LOYALTY,
                    amount: card_model::Amount::X
                }
            ) && let Some(n) = copied_starting_loyalty(st, &ev, ability)
            {
                with = ReplaceWith::EntersWithCounters {
                    kind: CounterKind::LOYALTY,
                    n,
                };
            }
            if with == ReplaceWith::NoteLife {
                let player = entering_controller(st, &ev).expect("an entering permanent");
                let note = crate::objects::LinkedChoice {
                    ability: st.catalog.printed_ability(ability),
                    value: crate::objects::LinkedValue::LifeTotal(st.player(player).life),
                };
                entry_updates(st, &mut ev, source, ability)
                    .player_links
                    .push(note);
                if source != crate::copy::ENTERING_TOKEN {
                    st.emit(crate::events::Event::Replaced { source });
                }
                return Some(ev);
            }
            if matches!(with, ReplaceWith::EntersEmblem { .. }) {
                let owner = entering_controller(st, &ev).expect("an entering permanent");
                entry_updates(st, &mut ev, source, ability)
                    .emblems
                    .push((owner, ability));
                if source != crate::copy::ENTERING_TOKEN {
                    st.emit(crate::events::Event::Replaced { source });
                }
                return Some(ev);
            }
            if with == ReplaceWith::Sunburst {
                let Some((kind, n)) = sunburst(st, &ev) else {
                    return Some(ev);
                };
                with = ReplaceWith::EntersWithCounters { kind, n };
            }
            if let ReplaceWith::EntersAsCreature(values) = with {
                entry_updates(st, &mut ev, source, ability)
                    .copiable
                    .push(crate::copy::Exception {
                        card: ability.card,
                        what: card_model::CopyExcept::EntryCreature(values),
                    });
                st.emit(crate::events::Event::Replaced { source });
                return Some(ev);
            }
            if let ReplaceWith::EntersWithPowerAndSubtype(subtype) = &with {
                let n = crate::layers::chars(st, source).power.unwrap_or(0).max(0) as u32;
                grant_on_entry(
                    st,
                    &mut ev,
                    source,
                    ability,
                    card_model::ContinuousEffect::AddTypes {
                        card_types: Vec::new(),
                        subtypes: alloc::vec![subtype.clone()],
                        land_types: Vec::new(),
                    },
                );
                with = ReplaceWith::EntersWithCounters {
                    kind: CounterKind::PlusOne,
                    n,
                };
            }
            // D-2005. Already tested by applies. Don't test a second
            // time from the perspective of the incoming permanent.
            if matches!(replaces, Replaces::OtherEnters(_))
                && let ReplaceWith::EntersWithIf { kind, n, .. } = with
            {
                with = ReplaceWith::EntersWithCounters { kind, n };
            }
            if with == ReplaceWith::EntersWithReturnedManaValue {
                let n = st
                    .stack_object(source)
                    .and_then(|so| so.returned_mana_value)
                    .unwrap_or(0);
                with = ReplaceWith::EntersWithCounters {
                    kind: CounterKind::PlusOne,
                    n,
                };
            }
            // D-1545. Query the actual linked objects at entry, before
            // changing zones. Ordinary counter replacements apply next.
            if with == ReplaceWith::EntersWithDelvedSpells {
                let n = st
                    .linked_exile(source, ability.card)
                    .filter(|&id| {
                        let c = crate::layers::chars(st, id);
                        c.is(card_model::CardType::Instant) || c.is(card_model::CardType::Sorcery)
                    })
                    .count() as u32;
                with = ReplaceWith::EntersWithCounters {
                    kind: CounterKind::PlusOne,
                    n,
                };
            }
            if let ReplaceWith::EntersWithCountersByManaValue {
                kind,
                cmp,
                threshold,
                then,
                otherwise,
            } = with
            {
                let Some((incoming, _)) = as_it_would_exist(st, &ev) else {
                    return Some(ev);
                };
                let n = if cmp.holds(incoming.mana_value(), threshold) {
                    then
                } else {
                    otherwise
                };
                with = ReplaceWith::EntersWithCounters { kind, n };
            }
            if let ReplaceWith::EntersWithSourceMana { kind, source } = with {
                with = ReplaceWith::EntersWithCounters {
                    kind,
                    n: entering_mana_from(st, &ev, source),
                };
            }
            // "…for each …": counted now, before the permanent has entered.
            if let ReplaceWith::EntersWithCounted { kind, amount } = &with {
                let you = match (&ev, st.objects.get(&source).map(|o| o.zone)) {
                    (_, Some(Zone::Battlefield)) => crate::layers::controller_of(st, source),
                    // Its own "enters with": whoever will control it.
                    (Proposed::Move { controller, .. }, _) => {
                        controller.unwrap_or(st.object(source).owner)
                    }
                    (Proposed::TokenEnters { controller, .. }, _) => *controller,
                    _ => st.object(source).owner,
                };
                // CR 107.3m, 400.7d. Only the source's own
                // resolution carries the spell's X and payment.
                let spell = ev.entering_spell(st).filter(|s| s.id == source);
                let n = match amount {
                    card_model::Amount::X => spell.map_or(0, |so| so.x),
                    card_model::Amount::Calc(base, op) if **base == card_model::Amount::X => {
                        op.apply(spell.map_or(0, |so| so.x))
                    }
                    // CR 614.12. For another permanent's entry the
                    // source is already in play with its current stats.
                    card_model::Amount::SourcePower | card_model::Amount::SourceToughness => {
                        let current = crate::layers::chars(st, source);
                        let value = if matches!(amount, card_model::Amount::SourcePower) {
                            current.power
                        } else {
                            current.toughness
                        };
                        value.unwrap_or(0).max(0) as u32
                    }
                    card_model::Amount::TimesKicked => spell.map_or(0, |so| so.multikicker()),
                    amount => crate::layers::count_amount(st, amount, source, you),
                };
                with = ReplaceWith::EntersWithCounters { kind: *kind, n };
            }
            // "Enters tapped unless …" whose condition has come to hold meanwhile; "you may
            // have this enter as a copy" with nothing on the battlefield to copy.
            if entering_unchanged(st, &with, &ev)
                || matches!(
                    with,
                    ReplaceWith::Devour { .. } | ReplaceWith::EntersByRemovingCounters { .. }
                )
                || matches!(
                    with,
                    ReplaceWith::ExchangeText
                        | ReplaceWith::EntersUnderOpponent
                        | ReplaceWith::EntersAsCopy { .. }
                        | ReplaceWith::CopyUntilTurnedDown { .. }
                        | ReplaceWith::EntersAsCopyWithEmbalm { .. }
                        | ReplaceWith::ExileTwoToCopy
                )
            {
                return Some(ev);
            }
            if source != crate::copy::ENTERING_TOKEN {
                st.emit(crate::events::Event::Replaced { source });
            }
            replace(st, ev, with)
        }
    }
}

/// CR 731.3e. A card-only replacement on a token with actual cards
/// sends just those cards to exile. The permanent and token pieces
/// still have a graveyard move open to other replacements.
fn redirect_merged_cards(st: &GameState, ev: &mut Proposed, a: &AbilityDef) -> bool {
    use card_model::GraveyardObject;
    let Proposed::Move {
        object,
        to: Zone::Graveyard,
        meld,
        ..
    } = ev
    else {
        return false;
    };
    let o = st.object(*object);
    if !o.is_token || o.merged.is_empty() {
        return false;
    }
    let AbilityDef::Replacement {
        replaces:
            Replaces::CardToGraveyard
            | Replaces::OpponentCardToGraveyard
            | Replaces::UncontrolledOpponentCardToGraveyard
            | Replaces::ToGraveyard {
                what:
                    GraveyardObject::Card
                    | GraveyardObject::CreatureCard
                    | GraveyardObject::InstantOrSorceryCard,
                ..
            },
        with,
    } = a
    else {
        return false;
    };
    let counter = match with {
        ReplaceWith::ExileWithCounter(kind) => Some(*kind),
        ReplaceWith::Exile | ReplaceWith::LinkedExile => None,
        _ => return false,
    };
    *meld = Some(crate::meld::MeldMove::CardsExiled { counter });
    true
}

/// CR 614.12. Only permanents already present can satisfy the condition.
fn controls_subtype(st: &GameState, player: PlayerId, kind: card_model::CreatureType) -> bool {
    st.zones.battlefield.iter().any(|&id| {
        let c = crate::layers::chars(st, id);
        c.controller == player && c.has_subtype(kind.name())
    })
}

/// The event as `with` changes it; `None` if it no longer happens (CR 615.1a: prevented
/// damage isn't dealt).
fn replace(st: &mut GameState, ev: Proposed, with: ReplaceWith) -> Option<Proposed> {
    // D-1835. A token copy without the required lands has
    // no card that can instead move to a graveyard.
    if matches!(ev, Proposed::TokenEnters { .. })
        && matches!(
            with,
            ReplaceWith::EntersOnlyIfYou(card_model::AsEnters::SacrificeLands { .. })
        )
    {
        return None;
    }
    // D-1047. Empty hand, so entry_choice didn't need to ask.
    if let ReplaceWith::EntersTappedUnlessYou(card_model::AsEnters::RevealOrControl(kind)) = with
        && let Some(player) = entering_controller(st, &ev)
        && controls_subtype(st, player, kind)
    {
        return Some(ev);
    }
    if with == ReplaceWith::Compleated
        && let Some(life) = compleated(st, &ev)
    {
        return Some(replace_counters(
            ev,
            Some(CounterKind::LOYALTY),
            card_model::Calc::Minus(life),
        ));
    }
    if with == ReplaceWith::StartDay {
        if st.time_of_day.is_none() {
            crate::day_night::change(st, card_model::DayNightChange::Day);
        }
        return Some(ev);
    }
    if with == ReplaceWith::Daybound {
        let mut ev = ev;
        if let Proposed::Move {
            object,
            face,
            cause,
            ..
        } = &mut ev
        {
            // CR 701.27j. A double-faced spell entering as a copy
            // can have an instant or sorcery back underneath.
            let back = st.catalog.get(st.catalog.face(st.object(*object).card, 1));
            if back.has_type(card_model::CardType::Instant)
                || back.has_type(card_model::CardType::Sorcery)
            {
                return Some(Proposed::moving(*object, Zone::Graveyard, *cause));
            }
            *face = 1;
        }
        return Some(ev);
    }
    if with == ReplaceWith::Skip {
        let action = match ev {
            Proposed::UntapStep { .. } => crate::actions::GameAction::SkipUntap,
            Proposed::UpkeepStep { .. } => crate::actions::GameAction::SkipUpkeep,
            Proposed::DrawStep { .. } => crate::actions::GameAction::SkipDrawStep,
            Proposed::Phase { .. } => crate::actions::GameAction::SkipPhase,
            Proposed::ExtraTurn { player } => crate::actions::GameAction::SkipExtraTurn { player },
            _ => unreachable!("only step, phase and extra turn skips pass card validation"),
        };
        crate::actions::execute(st, action);
        return None;
    }
    // CR 701.20a: shown to all players first.
    if with == ReplaceWith::RevealShuffleIntoLibrary
        && let Proposed::Move { object, .. } = &ev
    {
        let player = st.object(*object).owner;
        st.emit(crate::events::Event::Revealed {
            player,
            cards: alloc::vec![*object],
        });
    }
    if with == ReplaceWith::HealOtherDamage {
        // CR 120.4, 701.69. Replacement processing precedes all
        // marks in this batch, even with multiple simultaneous sources.
        if let Proposed::Damage {
            target: DamageTarget::Object(object),
            ..
        } = &ev
            && st.object(*object).damage_marked > 0
        {
            crate::actions::execute(
                st,
                crate::actions::GameAction::RemoveDamage { object: *object },
            );
        }
        return Some(ev);
    }
    if matches!(
        with,
        ReplaceWith::Prevent | ReplaceWith::PreventWithFullParty | ReplaceWith::PreventThen { .. }
    ) {
        // CR 615.12a. ApplyFrame recorded the independent instruction.
        // Keep the damage, carrying this effect in its applied history.
        if unpreventable(st, &ev) {
            return Some(ev);
        }
        if let Proposed::Damage { target, amount, .. } = &ev {
            st.emit(crate::events::Event::DamagePrevented {
                target: *target,
                amount: *amount,
            });
        }
        return None;
    }
    Some(modify(ev, with))
}

fn modify(mut ev: Proposed, with: ReplaceWith) -> Proposed {
    match (&mut ev, &with) {
        (
            Proposed::FlipCoins { doublers, .. }
            | Proposed::FlipForDestruction { doublers, .. }
            | Proposed::StakedFlip { doublers, .. }
            | Proposed::FlipUntilStop { doublers, .. },
            ReplaceWith::DoubleCoins,
        ) => *doublers = doublers.saturating_add(1),
        (Proposed::RollDice { extra, .. }, ReplaceWith::ExtraDie) => {
            *extra = extra.saturating_add(1)
        }
        (Proposed::LoseMana { convert, .. }, ReplaceWith::ConvertMana(mana)) => {
            *convert = Some(*mana)
        }
        (Proposed::Proliferate { times, .. }, ReplaceWith::Twice) => {
            *times = times.saturating_mul(2)
        }
        (
            Proposed::CreateTokens {
                count, more, copy, ..
            },
            ReplaceWith::Twice,
        ) => {
            if let Some(m) = copy.as_mut().and_then(|c| c.per_opponent.as_mut()) {
                for n in &mut m.assigned {
                    *n = n.saturating_mul(2);
                }
            }
            *count = count.saturating_mul(2);
            for (_, n) in more.iter_mut() {
                *n = n.saturating_mul(2);
            }
        }
        (
            Proposed::PutCounters {
                count, from_effect, ..
            },
            ReplaceWith::Twice,
        ) => {
            *from_effect = true;
            *count = count.saturating_mul(2)
        }
        (
            Proposed::Move { counters, .. } | Proposed::TokenEnters { counters, .. },
            ReplaceWith::Twice,
        ) => {
            for (_, n) in counters.iter_mut() {
                *n = n.saturating_mul(2);
            }
        }
        // A token entering (CR 111.6): another permanent's "[these] enter tapped / with
        // counters" (its own "this enters …" can't be on a token: card-db, D-073).
        (
            Proposed::Move { tapped, .. } | Proposed::TokenEnters { tapped, .. },
            ReplaceWith::EntersUntapped,
        ) => *tapped = false,
        (
            Proposed::Move {
                tapped, counters, ..
            }
            | Proposed::TokenEnters {
                tapped, counters, ..
            },
            ReplaceWith::EntersTappedWithCounters { kind, n },
        ) => {
            *tapped = true;
            counters.push((*kind, *n));
        }
        (
            Proposed::TokenEnters { tapped, .. },
            ReplaceWith::EntersTapped
            | ReplaceWith::EntersTappedUnless(_)
            | ReplaceWith::EntersTappedUnlessYou(_),
        ) => *tapped = true,
        (
            Proposed::TokenEnters { counters, .. },
            ReplaceWith::EntersWithCounters { kind, n } | ReplaceWith::EntersWithIf { kind, n, .. },
        ) => {
            if *n > 0 {
                counters.push((*kind, *n))
            }
        }
        (
            Proposed::Move {
                to,
                position,
                tapped,
                counters,
                shuffle,
                attach_to,
                cause,
                ..
            },
            ReplaceWith::Exile
            | ReplaceWith::ExileUntilEndStep { .. }
            | ReplaceWith::ExileThenTrigger { .. }
            | ReplaceWith::ExileAndTakeExtraTurn
            | ReplaceWith::ExileAndCreateToken(_)
            | ReplaceWith::LinkedExile
            | ReplaceWith::LinkedExileGainLife(_)
            | ReplaceWith::ExileWithCounter(_)
            | ReplaceWith::ShuffleIntoLibrary
            | ReplaceWith::RevealShuffleIntoLibrary,
        ) => {
            if with == ReplaceWith::RevealShuffleIntoLibrary {
                match cause {
                    MoveCause::Connive { revealed, .. } | MoveCause::EffectDiscard { revealed } => {
                        *revealed = true
                    }
                    MoveCause::Discard | MoveCause::Cycle => {
                        *cause = MoveCause::RevealedDiscard {
                            cycling: *cause == MoveCause::Cycle,
                        };
                    }
                    _ => {}
                }
            }
            let library = matches!(
                with,
                ReplaceWith::ShuffleIntoLibrary | ReplaceWith::RevealShuffleIntoLibrary
            );
            *to = if library { Zone::Library } else { Zone::Exile };
            *position = LibraryPosition::Top;
            *tapped = false;
            counters.clear();
            if let ReplaceWith::ExileWithCounter(kind) = with {
                counters.push((kind, 1));
            }
            *shuffle = library;
            *attach_to = None;
        }
        // "If you don't, put it into its owner's graveyard" (reached only when nothing was
        // done instead).
        (
            Proposed::Move {
                to,
                position,
                tapped,
                counters,
                shuffle,
                attach_to,
                ..
            },
            ReplaceWith::EntersOnlyIfYou(_),
        ) => {
            *to = Zone::Graveyard;
            *position = LibraryPosition::Top;
            *tapped = false;
            counters.clear();
            *shuffle = false;
            *attach_to = None;
        }
        // (Reached only when the condition doesn't hold / nothing was paid or revealed.)
        (
            Proposed::Move { tapped, .. },
            ReplaceWith::EntersTapped
            | ReplaceWith::EntersTappedUnless(_)
            | ReplaceWith::EntersTappedUnlessYou(_),
        ) => *tapped = true,
        (
            Proposed::Move { prepared, .. } | Proposed::TokenEnters { prepared, .. },
            ReplaceWith::EntersPrepared,
        ) => *prepared = true,
        // The choice is kept by the Apply frame (`entry_choice`, `apply_chosen`).
        (Proposed::Move { .. }, ReplaceWith::Choose(_) | ReplaceWith::ChooseCreatureType(_)) => {}
        (
            Proposed::Move { counters, .. },
            ReplaceWith::EntersWithCounters { kind, n } | ReplaceWith::EntersWithIf { kind, n, .. },
        ) => {
            if *n > 0 {
                counters.push((*kind, *n))
            }
        }
        (e, w) => unreachable!("{w:?} can't modify {e:?} (applicability checked)"),
    }
    ev
}

/// CR 101.2, 608.2h, 707.10. Spells and abilities on the stack,
/// including their last known state for an earlier trigger. This
/// does not restrict targeting or copying a card in exile.
pub(crate) fn stack_copy_prohibited(st: &GameState, id: ObjectId) -> bool {
    let Some((entry, object)) = st.stack_with_lki(id) else {
        return false;
    };
    if let crate::stack::StackKind::Ability {
        ability, triggered, ..
    } = entry.kind
    {
        return !triggered && st.catalog.ability(ability).uncopyable_activation();
    }
    let Some(object) = object else { return false };
    if st.stack_object(id).is_some() {
        return abilities(st, id)
            .into_iter()
            .any(|(_, a)| matches!(a, AbilityDef::CantCopyThisSpell));
    }
    // Only a printed ability is supported on a departed spell.
    let card = crate::copy::of_object(&st.catalog, object).card;
    st.catalog
        .get(card)
        .abilities
        .iter()
        .any(|a| matches!(a, AbilityDef::CantCopyThisSpell))
}

/// D-2470. CR 614.5, 616.1f–g. The only supported replacements
/// for this event are identical mandatory draws by the same player.
/// Examine current abilities again after each draw resolves.
pub(crate) fn connive_draw(
    st: &GameState,
    controller: PlayerId,
    applied: &[RepKey],
) -> Option<RepKey> {
    for &source in &st.zones.battlefield {
        if crate::layers::controller_of(st, source) != controller {
            continue;
        }
        let has = abilities(st, source);
        for (i, (ability, a)) in has.iter().enumerate() {
            if matches!(a, AbilityDef::DrawBeforeConnive) {
                let nth = has[..i].iter().filter(|(b, _)| b == ability).count() as u8;
                let key = RepKey::Static {
                    source,
                    ability: *ability,
                    nth,
                };
                if !applied.contains(&key) {
                    return Some(key);
                }
            }
        }
    }
    None
}

/// D-2305. CR 614.5, 616.1. Only identical replacements doubling
/// a creature's exploration are supported. Each can replace both
/// events produced by the previous replacement, once per branch.
pub(crate) fn extra_explorations(st: &GameState, controller: PlayerId) -> u32 {
    st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| crate::layers::controller_of(st, id) == controller)
        .flat_map(|id| abilities(st, id))
        .filter(|(_, a)| matches!(a, AbilityDef::DoubleExplore))
        .fold(0u32, |extra, _| extra.saturating_mul(2).saturating_add(1))
}

/// D-625. CR 614.5, 614.7, 707.10. One event for the whole
/// instruction. All supported replacements add a single identical
/// copy, so their order cannot affect the result. Only the player
/// making the copies must control the replacement.
pub(crate) fn extra_spell_copies(
    st: &GameState,
    copier: PlayerId,
    original: ObjectId,
    count: u32,
) -> u32 {
    if count == 0
        || !st
            .stack_with_lki(original)
            .is_some_and(|(s, _)| s.kind == crate::stack::StackKind::Spell)
    {
        return 0;
    }
    st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| crate::layers::controller_of(st, id) == copier)
        .flat_map(|id| abilities(st, id))
        .filter(|(_, a)| matches!(a, AbilityDef::AdditionalSpellCopy))
        .count() as u32
}

/// D-1300. CR 611.2c. Check the controller of the protected
/// object and the colors of the acting spell at the time of the action.
/// A spell can also be proposed in its original zone (CR 601.3e).
pub(crate) fn spell_color_restricted(
    st: &GameState,
    protected: PlayerId,
    actor: Option<ObjectId>,
    ability_source: Option<ObjectId>,
) -> bool {
    let Some(id) = actor else {
        return false;
    };
    if st.lasting.is_empty()
        || st
            .stack_object(id)
            .map_or(ability_source.is_some(), |so| so.is_ability())
    {
        return false;
    }
    crate::effects::lasting_abilities(st).any(|(e, _, a)| {
        let AbilityDef::CantCounterOrTargetWithSpells(colors) = a else {
            return false;
        };
        e.controller == protected
            && crate::protection::targeting_source(st, Some(id), ability_source)
                .is_some_and(|c| c.colors.iter().any(|color| colors.contains(color)))
    })
}

/// CR 101.2, 701.6a, 614.17. Read the active prohibitions when the
/// counter instruction resolves. They do not restrict targeting.
pub fn cant_be_countered(st: &GameState, id: ObjectId) -> bool {
    let Some(so) = st.stack_object(id) else {
        return false;
    };
    // D-936. Abilities on the stack have no card object.
    if matches!(so.kind, crate::stack::StackKind::Ability { .. }) {
        return st.zones.battlefield.iter().any(|&source| {
            abilities(st, source)
                .into_iter()
                .any(|(_, a)| matches!(a, AbilityDef::SpellsAndAbilitiesCantBeCountered))
        });
    }
    let spell = id;
    let Some(o) = st.objects.get(&spell) else {
        return false;
    };
    if o.zone != Zone::Stack {
        return false;
    }
    // CR 106.6, 611.2. A mana rider or next-spell effect applied at cast time.
    if so.uncounterable {
        return true;
    }
    let own = abilities(st, spell).into_iter().any(|(_, a)| {
        matches!(a, AbilityDef::CantBeCountered { spells: None })
            || matches!(a, AbilityDef::CantBeCounteredAtX(n) if so.x >= *n)
    });
    // CR 611.2c. A restriction on countering applies to spells
    // already on the stack and new spells while it lasts.
    let temporary = crate::effects::lasting_abilities(st).any(|(e, _, a)| {
        let AbilityDef::CantBeCountered { spells: Some(sel) } = a else {
            return false;
        };
        let c = crate::layers::chars(st, spell);
        crate::layers::matches(st, sel, &c, o, e.source, e.controller)
    });
    own || temporary
        || st.zones.battlefield.iter().any(|&source| {
            abilities(st, source).into_iter().any(|(_, a)| {
                let AbilityDef::CantBeCountered { spells: Some(sel) } = a else {
                    return matches!(a, AbilityDef::SpellsAndAbilitiesCantBeCountered);
                };
                let c = crate::layers::chars(st, spell);
                // "Creature spells of the chosen type can't be countered" (CR 607.2d).
                crate::layers::matches_parts(
                    &crate::chosen::bind_for(st, sel, source),
                    &c,
                    crate::layers::Facts {
                        id: spell,
                        controller: c.controller,
                        owner: o.owner,
                        is_token: false,
                        tapped: false,
                        attacking: false,
                        blocking: false,
                        arrival: crate::layers::Arrival::of(st, o.arrived),
                    },
                    source,
                    crate::layers::controller_of(st, source),
                )
            })
        })
}
