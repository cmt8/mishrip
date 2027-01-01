//! Triggered abilities (CR 603 (2026-11-06)). Text: docs/rules-notes/603-triggered-abilities.md.
//!
//! Triggers are detected from events that were actually **performed** — after the
//! replacement pipeline (CR 603.2g) — and queued in `GameState::pending_triggers`. They go
//! on the stack the next time a player would receive priority (CR 603.3), via
//! `frames::PutTriggersFrame`.
//!
//! - Enters-the-battlefield triggers are checked after a whole simultaneous batch, against
//!   every permanent including the newcomers (CR 603.6a).
//! - "Dies" triggers look back in time (CR 603.10a): the dying object and any other objects
//!   that left in the same batch are seen as they last existed (`Lki`).

use crate::events::{DamageTarget, Event};
use crate::ids::{ObjectId, PlayerId};
use crate::layers::{Characteristics, Facts, abilities, chars, count_matching, matches_parts};
use crate::state::GameState;
use crate::turn::Step;
use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;
use card_model::{
    AbilityDef, AbilityId, CardDefId, Condition, DamagePer, DamageTo, ObjFilter, Selector, Trigger,
    TriggerCause, TriggerStep, Who,
};
use serde::{Deserialize, Serialize};

/// D-596, D-1109. A public permanent identified by a zone change, with
/// its last known copiable values only if it left the battlefield.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenToCopy {
    pub object: ObjectId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<crate::copy::Copiable>,
}

/// A triggered ability that has triggered but isn't on the stack yet (CR 603.3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingTrigger {
    /// CR 603.3a: the player who controlled the source when it triggered.
    pub controller: PlayerId,
    pub source: ObjectId,
    pub source_card: CardDefId,
    /// The triggered ability: of `source_card`, or of the card that gave it to the source.
    pub ability: AbilityId,
    /// The source as it last existed, if it had already left the battlefield (look-back
    /// triggers, CR 603.10a; LKI for "its power", CR 608.2h).
    pub source_lki: Option<Characteristics>,
    /// The object whose event triggered it (what entered, died or attacked), and — if it
    /// had already left the battlefield — that object as it last existed.
    #[serde(default)]
    pub subject: Option<ObjectId>,
    #[serde(default)]
    pub subject_lki: Option<Characteristics>,
    /// What else the triggering event carries ("that player", "that much").
    #[serde(default)]
    pub facts: EventFacts,
    /// Objects remembered by a delayed trigger (CR 603.7c), or
    /// the group of public cards a zone change moved (CR 603.6).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remembered: Vec<ObjectId>,
    /// D-596. The tokens that entered in one event (CR 603.6a).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub token_group: Vec<crate::triggers::TokenToCopy>,
}

/// D-1073. The public event sequence number uniquely identifies
/// an occurrence even before modes and targets are announced.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerLink {
    Original(u64),
    Listener(u64),
}

/// What a triggering event carries besides its object, for the ability to refer to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct EventFacts {
    /// CR 603.3b. A trigger in the second pass refers to one
    /// particular occurrence from the first pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trigger_link: Option<TriggerLink>,
    /// "That player": the player it happened to (the player dealt damage).
    pub player: Option<PlayerId>,
    /// D-1140. Payment for an activation that will note the type on resolution.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activation_mana: Option<crate::mana::ManaType>,
    /// D-1086. One bit per recipient, across at most eight seats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damaged_players: Option<u8>,
    /// CR 508.3. Players directly attacked by matching creatures,
    /// fixed at declaration even when the combat has since changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attacked_players: Option<u8>,
    /// CR 608.2h. For a group of damage sources, one bit for
    /// each controller that a departed member had when it left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub departed_dealer_controllers: Option<u8>,
    /// "That much": damage dealt, or the distinct player count for a group.
    /// D-2326. A delayed token payment accumulates the mana value
    /// of departed members here until it resolves.
    /// On a crew activation, the count of creatures tapped for this payment.
    pub amount: u32,
    /// What the permanent that left the battlefield became in the zone it went to
    /// ("return it to its owner's hand"), a card entering the
    /// graveyard or the public object of a discard cost (CR 400.7j).
    #[serde(default)]
    pub moved: Option<ObjectId>,
    /// CR 107.3a,e,m. Nonzero X of the spell for its own cast
    /// or entry trigger, of cycling, of monstrosity for its own
    /// trigger, or the toughness fixed for a reflexive penalty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_x: Option<u32>,
    /// CR 400.7f: the triggering Aura's card in its owner's graveyard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aura_card: Option<ObjectId>,
    /// CR 110.5, 608.2h. Status is separate from characteristics.
    /// Recorded on departure alongside the source's last known information.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_tapped: Option<bool>,
    /// D-1781. A token copy can have the same copiable values as a card.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub source_token: bool,
    /// D-934. An attacking source may have entered combat
    /// without ever being declared as an attacker.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub source_attacking: bool,
    /// CR 607.2d, 608.2h. A linked choice retained when a
    /// permanent leaves before this trigger reaches the stack.
    /// D-1396. For a pair this is the seat other than the recipient.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_chosen_player: Option<PlayerId>,
    /// CR 115.9c, 707.10d. The one permanent the spell targeted
    /// when cast, even after later redirection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cast_target: Option<ObjectId>,
    /// D-204. On a cast or copy, the triggering spell's mana value
    /// on the stack. Independent of the number of earlier casts.
    #[serde(default)]
    pub spell_mana_value: u32,
    /// D-1089. Preserve the paid-for commander through stack departure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_commander: Option<crate::ids::CardInstanceId>,
    /// D-290. A spell can be countered before its cast trigger
    /// resolves. Keep its actual payment with that event.
    #[serde(default, skip_serializing_if = "crate::mana::ManaPool::is_empty")]
    pub spell_payment: crate::mana::ManaPool,
    /// CR 601.2h–i. Survives a spell leaving the stack.
    #[serde(default, skip_serializing_if = "crate::mana::PaidFrom::is_empty")]
    pub paid_from: crate::mana::PaidFrom,
    /// CR 506.4, 508.4, 603.10a. Status immediately before leaving,
    /// including tokens that entered the battlefield attacking.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub departed_attacking: bool,
    /// D-602. Independent of how many creatures died (amount).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dying_group_power: Option<u32>,
    /// CR 603.8, 707.10. Only the original state trigger
    /// suppresses another instance while on the stack.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub state_trigger: bool,
    /// D-849. The directly attacked player for a group of
    /// attackers, independent of the player who attacked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attacked_opponent: Option<PlayerId>,
    /// CR 610.3b. From triggering until resolution, including the
    /// time this ability waited to be put on the stack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monarch_changes: Option<MonarchChanges>,
    /// CR 701.27g, 701.28a. Count at creation of the delayed
    /// ability, even if it triggers after another transformation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delayed_transforms: Option<u32>,
    /// CR 608.2h. Only for a trigger that reads this group. Current
    /// graveyard objects stay in the trigger's remembered set.
    #[serde(default)]
    pub departed_graveyard_types: Option<GraveyardTypes>,
    /// CR 701.24c. Remember the owner only for triggers that
    /// shuffle their source, even if the source subsequently leaves.
    #[serde(default)]
    pub source_owner: Option<PlayerId>,
}

crate::hash::serialize_with_extensions!(EventFacts {
    fields: [
        trigger_link => trigger_link.is_some(), player,
        activation_mana => activation_mana.is_some(),
        damaged_players => damaged_players.is_some(),
        attacked_players => attacked_players.is_some(),
        departed_dealer_controllers => departed_dealer_controllers.is_some(),
        amount, moved,
        entry_x => entry_x.is_some(),
        aura_card => aura_card.is_some(),
        source_tapped => source_tapped.is_some(),
        source_token => *source_token,
        source_attacking => *source_attacking,
        source_chosen_player => source_chosen_player.is_some(),
        cast_target => cast_target.is_some(),
        spell_mana_value,
        paid_commander => paid_commander.is_some(),
        spell_payment => !spell_payment.is_empty(),
        paid_from => !paid_from.is_empty(),
        departed_attacking => *departed_attacking,
        dying_group_power => dying_group_power.is_some(),
        state_trigger => *state_trigger,
        attacked_opponent => attacked_opponent.is_some(),
        monarch_changes => monarch_changes.is_some(),
        delayed_transforms => delayed_transforms.is_some(),
    ],
    added: [departed_graveyard_types => departed_graveyard_types.is_some(), source_owner => source_owner.is_some()],
});

/// CR 205.2. A group can contain several copies of each card type.
/// Use the existing serialized order of CardType for one bit per type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GraveyardTypes(u16);

impl GraveyardTypes {
    pub(crate) fn include(&mut self, types: &[card_model::CardType]) {
        for &kind in types {
            self.0 |= 1 << kind as u8;
        }
    }

    pub(crate) fn count(self) -> u32 {
        self.0.count_ones()
    }
}

/// D-969. In free-for-all play two distinct monarchs include an
/// opponent of any player, even if control of the ability changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MonarchChanges {
    One(PlayerId),
    Several,
}

impl EventFacts {
    /// CR 202.3e, 608.2h. Preserve the announced X if the spell
    /// leaves the stack before its trigger resolves.
    pub(crate) fn spell_value(&self, st: &GameState, subject: Option<ObjectId>) -> u32 {
        subject
            .and_then(|id| {
                st.stack_object(id)
                    .map(|spell| crate::layers::chars(st, id).mana_value_with_x(spell.x))
            })
            .unwrap_or(self.spell_mana_value)
    }

    /// CR 603.4, 608.2a. The same player, updated history.
    pub(crate) fn life_shortfall(&self, st: &GameState, threshold: u32) -> u32 {
        self.player.filter(|&p| st.in_game(p)).map_or(0, |p| {
            threshold.saturating_sub(st.player(p).life_lost_this_turn)
        })
    }

    pub(crate) fn mana_shortfall(&self, st: &GameState, subject: Option<ObjectId>) -> u32 {
        self.spell_value(st, subject)
            .saturating_sub(self.spell_payment.total())
    }

    /// CR 120.9. Membership survives a subsequent change to the game.
    pub fn was_dealt_damage(&self, player: PlayerId) -> bool {
        self.damaged_players
            .is_some_and(|mask| player.0 < 8 && mask & (1 << player.0) != 0)
    }

    pub(crate) fn note_monarch(&mut self, player: PlayerId) {
        self.monarch_changes = Some(match self.monarch_changes {
            None => MonarchChanges::One(player),
            Some(MonarchChanges::One(p)) if p == player => MonarchChanges::One(p),
            Some(_) => MonarchChanges::Several,
        });
    }

    pub(crate) fn opponent_became_monarch(self, controller: PlayerId) -> bool {
        match self.monarch_changes {
            None => false,
            Some(MonarchChanges::One(p)) => p != controller,
            Some(MonarchChanges::Several) => true,
        }
    }
}

/// Last known information about an object that left the battlefield (CR 113.7a, 608.2h),
/// captured before the batch that moved it (CR 704.8).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lki {
    pub card: CardDefId,
    pub chars: Characteristics,
    pub controller: PlayerId,
    pub owner: PlayerId,
    pub is_token: bool,
    pub tapped: bool,
    /// Whether it was an attacking / a blocking creature ("whenever an attacking creature
    /// dies").
    #[serde(default)]
    pub attacking: bool,
    #[serde(default)]
    pub blocking: bool,
    /// CR 603.10a. Include static rules that may leave with this combatant.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub goaded_in_combat: bool,
    /// What was chosen for it as it entered (CR 607.2d).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chosen: Vec<card_model::Chosen>,
    /// CR 603.10a. A chosen object and its source can leave together.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_choices: Vec<crate::objects::LinkedChoice>,
    /// When and from where it came into the zone it was in (for "entered this turn").
    #[serde(default)]
    pub arrived: crate::objects::Arrived,
}

pub(crate) fn snapshot(st: &GameState, id: ObjectId) -> Lki {
    let o = st.object(id);
    let (attacking, blocking) = crate::layers::combat_role(st, id);
    Lki {
        card: st.face_card(id),
        chars: crate::copy::snapshot(st, id),
        controller: crate::layers::controller_of(st, id),
        owner: o.owner,
        is_token: o.is_token,
        tapped: o.tapped,
        attacking,
        blocking,
        goaded_in_combat: (attacking || blocking) && crate::frames::is_goaded(st, id),
        chosen: o.chosen.clone(),
        linked_choices: o.linked_choices.clone(),
        arrived: o.arrived,
    }
}

/// Does the object `id` (seen as `c` / `facts`) satisfy a trigger's object filter, for an
/// ability whose source is `source`, controlled by `controller`?
/// `host`: the permanent the source is attached to ("enchanted creature"); `chosen`: what
/// was chosen for the source ("of the chosen type").
#[allow(clippy::too_many_arguments)]
fn filter_hit(
    filter: &ObjFilter,
    id: ObjectId,
    c: &Characteristics,
    facts: Facts,
    source: ObjectId,
    controller: PlayerId,
    host: Option<ObjectId>,
    chosen: &[card_model::Chosen],
    remembered: &[ObjectId],
) -> bool {
    // "Of the chosen type": the source's choice (CR 607.2d).
    let matches = |sel: &Selector| {
        crate::layers::matches_with_host(
            &crate::chosen::bind(sel, chosen),
            c,
            facts,
            source,
            controller,
            host,
        )
    };
    match filter {
        ObjFilter::This => id == source,
        // "When this land enters untapped", "… if you cast it" (D-111): judged as the event
        // happens, on the object as it is then (CR 603.10).
        ObjFilter::ThisMatching(sel) => id == source && matches(sel),
        ObjFilter::ThisMatchingOr { this, other } => {
            matches(if id == source { this } else { other })
        }
        ObjFilter::Matching(sel) => matches(sel),
        ObjFilter::AnyOf(choices) => choices.iter().any(matches),
        // "This or another X": the source whatever it is, or a different object that is X.
        ObjFilter::ThisOr(sel) => id == source || matches(sel),
        ObjFilter::Host => host == Some(id),
        // What a delayed triggered ability with a duration is about (D-106).
        ObjFilter::Remembered => remembered.contains(&id),
    }
}

/// CR 603.4, 608.2h. At both checks of an intervening if, use the
/// source as it last existed if it left the battlefield or phased out.
/// A step trigger may also test the permanent's tapped status (D-183).
pub(crate) fn trigger_condition_holds(
    st: &GameState,
    cond: Option<&Condition>,
    controller: PlayerId,
    (source, printed): (ObjectId, CardDefId),
    old: Option<&Characteristics>,
    facts: &EventFacts,
    subject: (Option<ObjectId>, Option<&Characteristics>),
) -> bool {
    // CR 729.1, 603.4. Check the active player as the ability
    // triggered, even if a different player controls a copy.
    if printed == CardDefId::RADIATION {
        return facts.player.is_some_and(|p| {
            st.in_game(p) && st.player(p).counters_of(card_model::CounterKind::RAD) > 0
        });
    }
    // CR 603.4, 608.2a. Recheck the original player's current hand.
    if let Some(Condition::Compare {
        amount: card_model::Amount::HandOf(card_model::PlayerRef::TriggeringPlayer),
        cmp,
        n,
    }) = cond
    {
        // CR 800.4i. A specific player's last count can still
        // affect someone else after that player leaves the game.
        return facts
            .player
            .is_some_and(|p| cmp.holds(st.current_or_last_hand_size(p), *n));
    }
    // D-1865. Both checks on this death refer to the same
    // permanent as it last existed, even if the card returns.
    if let Some(Condition::Compare {
        amount: card_model::Amount::SourceDamageReceivedThisTurn,
        cmp,
        n,
    }) = cond
    {
        return old.is_some_and(|c| cmp.holds(c.damage_received_this_turn(), *n));
    }
    // CR 107.3m and 603.4. The same entry supplies X at both
    // checks, even if the permanent has since left the battlefield.
    if let Some(Condition::Compare {
        amount: card_model::Amount::X,
        cmp,
        n,
    }) = cond
    {
        return cmp.holds(facts.entry_x.unwrap_or(0), *n);
    }
    // CR 601.2h–i, 603.4, 608.2h. The payment belongs to the cast
    // event, even after the spell has been countered.
    if let Some(Condition::Compare {
        amount: card_model::Amount::TriggeringSpellManaSpent,
        cmp,
        n,
    }) = cond
    {
        return cmp.holds(facts.spell_payment.total(), *n);
    }
    if let Some(Condition::Compare {
        amount: card_model::Amount::TriggeringPlayerLifeShortfall(threshold),
        cmp,
        n,
    }) = cond
    {
        return cmp.holds(facts.life_shortfall(st, *threshold), *n);
    }
    if let Some(Condition::Compare {
        amount: card_model::Amount::TriggeringSpellManaShortfall,
        cmp,
        n,
    }) = cond
    {
        return cmp.holds(facts.mana_shortfall(st, subject.0), *n);
    }
    // CR 603.4, 608.2h (2026-11-06). Use current information
    // for an attacker still on the battlefield, even if it left
    // combat. Only a departed object uses its last attack.
    if let Some(Condition::DeclaredAttackingYouOrWalker { at_least }) = cond {
        return st.combat.as_ref().is_some_and(|combat| {
            combat
                .declared
                .iter()
                .filter(|d| {
                    d.defender == controller
                        && d.battle.is_none()
                        && if st.objects.contains_key(&d.attacker) {
                            combat
                                .attackers
                                .iter()
                                .any(|a| a.attacker == d.attacker && a.has_destination(st))
                        } else {
                            d.left_attacking
                        }
                })
                .count()
                >= *at_least as usize
        });
    }
    // CR 603.4, 800.4i. Keep the original attacked player.
    if matches!(cond, Some(Condition::AttackedOpponentMoreLife)) {
        return facts.attacked_opponent.is_some_and(|defender| {
            defender != controller
                && st.players.iter().any(|p| {
                    !p.has_lost
                        && p.id != defender
                        && p.id != controller
                        && p.life < st.player(defender).life
                })
        });
    }
    // CR 603.4, 508.4, 508.7a. The original player remains
    // fixed. Include later arrivals, ignoring attacks on permanents.
    if matches!(cond, Some(Condition::NoOtherAttackerAtPlayer)) {
        return facts
            .player
            .zip(subject.0)
            .is_some_and(|(defender, original)| {
                st.combat.as_ref().is_none_or(|combat| {
                    !combat.attackers.iter().any(|a| {
                        a.attacker != original
                            && a.defender == defender
                            && a.attacks_player()
                            && a.has_destination(st)
                    })
                })
            });
    }
    // CR 603.4, 800.4i. The attacked player is fixed by the
    // declaration. Recheck life totals, even after combat changes.
    if matches!(cond, Some(Condition::AttackedOpponentHighestLife)) {
        return facts.player.is_some_and(|defender| {
            defender != controller
                && st
                    .players
                    .iter()
                    .all(|p| p.has_lost || p.id == controller || p.life <= st.player(defender).life)
        });
    }
    // CR 508.5. If the attacker left combat, use its last
    // defender, including when the attacker changed controllers.
    if let Some(check @ (Condition::DefendingThisAttack | Condition::DefenderControlsMore(_))) =
        cond
    {
        let defender = subject
            .0
            .and_then(|id| st.combat.as_ref()?.defending_player(id))
            .or(facts.player);
        if let Condition::DefenderControlsMore(kind) = check {
            let Some(player) = defender.filter(|p| st.in_game(*p)) else {
                return false;
            };
            let of = Selector {
                controller: Who::You,
                types: alloc::vec![*kind],
                ..Selector::default()
            };
            return count_matching(st, &of, source, player, old)
                > count_matching(st, &of, source, controller, old);
        }
        return defender == Some(controller);
    }
    if matches!(cond, Some(Condition::CanPair)) {
        // CR 702.95a,c. Check live creatures, never their last known values.
        return st.can_pair(controller, source)
            && subject.0.is_some_and(|entrant| {
                if entrant == source {
                    st.zones
                        .battlefield
                        .iter()
                        .any(|&id| id != source && st.can_pair(controller, id))
                } else {
                    st.can_pair(controller, entrant)
                }
            });
    }
    if matches!(cond, Some(Condition::TargetsAnotherYouControl)) {
        return !crate::targeting::other_spell_targets(st, subject.0, source, controller)
            .is_empty();
    }
    // CR 603.4, 607.2a. Both checks refer to the printed pair
    // that triggered, even after the permanent leaves play.
    if let Some(Condition::Compare {
        amount: card_model::Amount::LinkedCardCount,
        cmp,
        n,
    }) = cond
    {
        return cmp.holds(crate::layers::linked_card_count(st, source, printed), *n);
    }
    if matches!(cond, Some(Condition::SharesCardTypeWithLinkedExile)) {
        // CR 603.4, 607.2a, 607.3, 608.2h. The subject can leave
        // before resolution. A linked card must still be in exile.
        let (Some(id), last) = subject else {
            return false;
        };
        let live = st.still_there(id).then(|| chars(st, id));
        let Some(played) = live.as_ref().or(last) else {
            return false;
        };
        return st.linked_exile(source, printed).any(|exile| {
            let card = st.object(exile);
            card.face_down.is_none()
                && crate::copy::is_card(card)
                && played.shares_card_type(&chars(st, exile))
        });
    }
    if matches!(cond, Some(Condition::HasLinkedExile)) {
        return st.linked_exile(source, printed).next().is_some();
    }
    if matches!(cond, Some(Condition::CastWithManaFromThis)) {
        return facts.paid_from.from_this;
    }
    if matches!(cond, Some(Condition::CastTreasureMana)) {
        return facts.paid_from.treasure > 0;
    }
    if let Some(Condition::CastCreatureMana(n)) = cond {
        return facts.paid_from.creature >= *n;
    }
    if matches!(
        cond,
        Some(Condition::CastPaymentExceedsPower | Condition::Increment)
    ) {
        // CR 603.4, 608.2h. The payment remains fixed,
        // while the bearer can change power between checks.
        let current = st.still_there(source).then(|| chars(st, source));
        return current.as_ref().or(old).is_some_and(|bearer| {
            let spent = i64::from(facts.spell_payment.total());
            if matches!(cond, Some(Condition::Increment)) {
                // CR 702.191a. Either comparison can succeed at
                // either check, but the bearer must be a creature.
                let less = |n| i64::from(n) < spent;
                bearer.is(card_model::CardType::Creature)
                    && (bearer.power.is_some_and(less) || bearer.toughness.is_some_and(less))
            } else {
                spent > i64::from(bearer.power.unwrap_or(0))
            }
        });
    }
    if matches!(cond, Some(Condition::Evolve)) {
        // CR 702.100a,c, 603.4. A different comparison can
        // succeed at the second check. Keep signed values.
        let (Some(id), last) = subject else {
            return false;
        };
        let current = st.still_there(id).then(|| chars(st, id));
        let this = st.still_there(source).then(|| chars(st, source));
        let (Some(entered), Some(bearer)) = (current.as_ref().or(last), this.as_ref().or(old))
        else {
            return false;
        };
        return entered.is(card_model::CardType::Creature)
            && bearer.is(card_model::CardType::Creature)
            && (entered.power.zip(bearer.power).is_some_and(|(a, b)| a > b)
                || entered
                    .toughness
                    .zip(bearer.toughness)
                    .is_some_and(|(a, b)| a > b));
    }
    if let Some(Condition::ControlExceptEntering { what, at_least }) = cond {
        // CR 603.4, 603.6a, 400.7. Exclude only the object that
        // entered. If it left, do not subtract from the new count.
        let Some(entered) = subject.0 else {
            return false;
        };
        return crate::layers::matching(st, what, source, controller)
            .into_iter()
            .filter(|id| *id != entered)
            .count()
            >= *at_least as usize;
    }
    if matches!(cond, Some(Condition::EnteringNameUnique)) {
        // CR 201.2a, 603.4, 608.2h (2026-11-06). A new object
        // represented by the same physical card can match the old name.
        let (Some(id), last) = subject else {
            return false;
        };
        let current = st.still_there(id).then(|| chars(st, id));
        let Some(entered) = current.as_ref().or(last) else {
            return false;
        };
        if entered.name.is_empty() {
            return true;
        }
        let same = |other| {
            let c = chars(st, other);
            c.is(card_model::CardType::Creature) && c.name == entered.name
        };
        return !st.zones.battlefield.iter().copied().any(|other| {
            other != id && crate::layers::controller_of(st, other) == controller && same(other)
        }) && !st.zones.graveyards[controller.index()]
            .iter()
            .copied()
            .any(|other| !st.object(other).is_token && same(other));
    }
    // CR 603.4, 608.2a (2026-11-06). Use the original step
    // player or controller at entry, even in multiplayer.
    if let Some(Condition::TriggeringPlayerControlsMore(of)) = cond {
        let Some(player) = facts.player.filter(|p| st.in_game(*p)) else {
            return false;
        };
        let mut own = of.clone();
        own.controller = Who::You;
        return count_matching(st, &own, source, player, old)
            > count_matching(st, &own, source, controller, old);
    }
    // D-455, D-1149. Compare the original drawer or caster to this turn's
    // active player even if that player has since left.
    if matches!(cond, Some(Condition::TriggeringPlayerNotActive)) {
        return facts.player.is_some_and(|p| p != st.turn.active);
    }
    if let Some(Condition::TriggeringPlayerCount { permanents, cmp, n }) = cond {
        let Some(player) = facts.player.filter(|p| st.in_game(*p)) else {
            return false;
        };
        let count = match permanents {
            Some(s) => {
                let mut of = s.clone();
                of.controller = Who::You;
                count_matching(st, &of, source, player, old)
            }
            None => st.zones.hands[player.index()].len() as u32,
        };
        return cmp.holds(count, *n);
    }
    let tapped = facts.source_tapped;
    if let Some(Condition::SourceMatches {
        what,
        or_control: None,
    }) = cond
        && !st.still_there(source)
    {
        return old.is_some_and(|c| {
            let facts = Facts {
                id: source,
                controller: c.controller,
                owner: c.controller,
                is_token: facts.source_token,
                tapped: tapped.unwrap_or(false),
                attacking: facts.source_attacking,
                blocking: false,
                // D-2145. Even after departure, the turn record
                // identifies this particular permanent's arrival.
                arrival: crate::layers::Arrival {
                    this_turn: what.entered.is_some()
                        && st
                            .zone_entries
                            .iter()
                            .any(|e| e.to == crate::zones::Zone::Battlefield && e.new == source),
                    ..Default::default()
                },
            };
            (what.tapped.is_none() || tapped.is_some())
                && matches_parts(what, c, facts, source, controller)
        });
    }
    condition_holds_from(st, cond, controller, source, old)
}

/// CR 508.1, 603.4. Reevaluate the actual attacks, including any
/// changes to the attackers and their destinations since declaration.
pub(crate) fn poisoned_player_under_attack(st: &GameState) -> bool {
    st.combat.as_ref().is_some_and(|combat| {
        combat.attackers.iter().any(|a| {
            a.attacks_player()
                && st.in_game(a.defender)
                && st
                    .player(a.defender)
                    .counters_of(card_model::CounterKind::POISON)
                    > 0
        })
    })
}

/// CR 603.4: an intervening "if" clause, for the ability's controller.
pub(crate) fn condition_holds(
    st: &GameState,
    cond: Option<&Condition>,
    controller: PlayerId,
    source: ObjectId,
) -> bool {
    condition_holds_from(st, cond, controller, source, None)
}

/// CR 603.4, 608.2h: the intervening condition may refer to a source
/// that left in the triggering event, or before resolution.
fn condition_holds_from(
    st: &GameState,
    cond: Option<&Condition>,
    controller: PlayerId,
    source: ObjectId,
    lki: Option<&Characteristics>,
) -> bool {
    let lki = lki.filter(|_| !st.still_there(source));
    let life = st.player(controller).life;
    match cond {
        None => true,
        Some(Condition::SourceMatches { what, or_control }) => crate::layers::source_matches(
            st,
            &crate::layers::view(st),
            what,
            or_control.as_deref(),
            source,
            controller,
        ),
        Some(Condition::OpponentControlsMore(of)) => crate::layers::opponent_controls_more(
            st,
            &crate::layers::view(st),
            of,
            source,
            controller,
        ),
        Some(Condition::OpponentHasMoreLife) => {
            crate::layers::opponent_has_more_life(st, controller)
        }
        Some(Condition::LifeAtMost(n)) => life <= *n,
        Some(Condition::LifeAtLeast(n)) => life >= *n,
        Some(Condition::ControlPair(pair)) => pair
            .iter()
            .all(|what| count_matching(st, what, source, controller, lki) > 0),
        Some(Condition::Control { what, at_least }) => {
            count_matching(st, what, source, controller, lki) >= *at_least
        }
        Some(Condition::CardsInGraveyard { cards, at_least }) => {
            st.zones
                .list(crate::zones::Zone::Graveyard, controller)
                .iter()
                .filter(|&&id| {
                    let o = st.object(id);
                    !o.is_token
                        && !o.spell_copy
                        && crate::targeting::card_matches(
                            st,
                            id,
                            &crate::chosen::bind_for(st, cards, source),
                        )
                })
                .count()
                >= *at_least as usize
        }
        Some(Condition::ManaSpent { colors, paid }) => {
            let payment = st
                .objects
                .get(&source)
                .map(|o| o.spent_to_cast)
                .or_else(|| lki.map(|c| c.spent_to_cast))
                .unwrap_or_default();
            // CR 601.2h, 603.4. Repeated symbols consume separate
            // units even if spent toward a generic or alternative cost.
            let mut left = payment.amounts;
            colors.iter().all(|&c| {
                let n = &mut left[card_model::ManaType::from_color(c).index()];
                if *n == 0 {
                    return false;
                }
                *n -= 1;
                true
            }) == *paid
        }
        // CR 107.1b, 613.4. A tied pair prefers our creature.
        Some(Condition::ControlGreatestPower | Condition::ControlGreatestToughness) => {
            let toughness = matches!(cond, Some(Condition::ControlGreatestToughness));
            let view = crate::layers::view(st);
            st.zones
                .battlefield
                .iter()
                .filter_map(|id| {
                    let c = view.get(id)?;
                    let stat = if toughness { c.toughness } else { c.power };
                    c.is(card_model::CardType::Creature)
                        .then_some((stat.unwrap_or(0), c.controller == controller))
                })
                .max()
                .is_some_and(|(_, ours)| ours)
        }
        // D-450. Compare the current battlefield at each check.
        // A tied pair prefers our object. An empty group has no maximum.
        Some(Condition::ControlGreatestManaValue(kind)) => {
            let view = crate::layers::view(st);
            st.zones
                .battlefield
                .iter()
                .filter_map(|id| {
                    let c = view.get(id)?;
                    c.is(*kind)
                        .then(|| (c.mana_value(), c.controller == controller))
                })
                .max()
                .is_some_and(|(_, ours)| ours)
        }
        // Requires an event, handled by trigger_condition_holds or ResolveFrame.
        Some(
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
            | Condition::EquippedInCombatWith(_)
            | Condition::EnteringPowerLessThanSource
            | Condition::RollBeatsDamageOrEquals(_)
            | Condition::SourceCountersOrHand { .. }
            | Condition::SourceSaddled(_)
            | Condition::TargetsAnotherYouControl
            | Condition::HasLinkedExile
            | Condition::SharesCardTypeWithLinkedExile
            | Condition::CanPair
            | Condition::CastWithManaFromThis
            | Condition::CastTreasureMana
            | Condition::CastCreatureMana(_)
            | Condition::EnteringNameUnique
            | Condition::EnteringPowerGreater,
        ) => false,
        Some(Condition::SourceOnBattlefield) => st.zones.battlefield.contains(&source),
        Some(Condition::SourceInYourGraveyard) => st
            .zones
            .list(crate::zones::Zone::Graveyard, controller)
            .contains(&source),
        Some(Condition::SourceInCommand) => st.zones.command.contains(&source),
        Some(Condition::SourceInCommandOrBattlefield) => {
            st.zones.battlefield.contains(&source) || st.zones.command.contains(&source)
        }
        Some(Condition::Harnessed) => st.still_there(source) && st.harnessed.contains(&source),
        Some(Condition::Unprepared) => st.still_there(source) && !st.prepared.contains_key(&source),
        Some(Condition::ChosenWord(word)) => {
            st.still_there(source) && st.object(source).chose_word(*word)
        }
        Some(Condition::Solved) => st.still_there(source) && st.object(source).solved,
        Some(Condition::ToSolveWithoutSuspected(kind)) => {
            // CR 603.4, 720.3a. Both checks see the current controllers
            // and creature types of all suspected permanents.
            st.objects
                .get(&source)
                .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield && !o.solved)
                && !st.zones.battlefield.iter().copied().any(|id| {
                    if !st.object(id).suspected {
                        return false;
                    }
                    let c = crate::layers::chars(st, id);
                    c.controller == controller && c.has_subtype(kind.name())
                })
        }
        Some(Condition::ToSolve { count, threshold }) => {
            st.objects
                .get(&source)
                .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield && !o.solved)
                && crate::layers::count_amount_from(st, count, source, controller, lki)
                    >= *threshold
        }
        Some(Condition::MeldPartner {
            kind,
            name,
            graveyard_lands,
        }) => {
            crate::meld::enough_land_cards(st, controller, *graveyard_lands)
                && !crate::meld::candidates(st, source, controller, *kind, name).is_empty()
        }
        Some(Condition::ClassLevel { level, at_least }) => {
            st.still_there(source) && st.object(source).has_level(*level, *at_least)
        }
        // D-587. CR 702.105, 603.4. An intervening condition
        // needs the attack as it is now, including removal from
        // combat. Dethrone itself checks only at declaration.
        Some(Condition::AttackingHighestLifePlayer) => st
            .attacked_player(source)
            .is_some_and(|p| has_most_life(st, p)),
        Some(Condition::DuringTurn { yours, other }) => {
            (st.turn.active == controller) == *yours
                && condition_holds_from(st, Some(other), controller, source, lki)
        }
        Some(Condition::MaxSpeed(max)) => (st.player(controller).speed == 4) == *max,
        Some(Condition::IncompleteTomb) => !st.player(controller).completed_tomb,
        Some(Condition::CompletedDungeon) => st.player(controller).completed_dungeons > 0,
        Some(Condition::HasInitiative) => st.initiative == Some(controller),
        Some(Condition::PoisonedPlayerUnderAttack) => poisoned_player_under_attack(st),
        Some(Condition::OpponentHitByLegendaryCreature) => st
            .combat_damage_types_this_turn
            .legendary_hit_opponent(controller),
        Some(Condition::CombatDamageBy(kind)) => st.combat_damage_types_this_turn.contains(*kind),
        Some(Condition::ActivePlayerAttackedYou) => !st
            .player(controller)
            .attacked_by_this_turn
            .is_disjoint(&st.player(st.turn.active).attackers_declared_this_turn),
        Some(Condition::AttackedWithToken) => st.player(controller).attacked_with_token_this_turn,
        Some(Condition::OpponentPermanentExcess) => st.opponent_permanent_excess(controller),
        Some(Condition::SourceDamagedAnotherCreature) => {
            st.turn.damaged_another_creature.contains(&source)
        }
        Some(Condition::SourceMonstrous) => st.is_monstrous(source),
        Some(Condition::PutLoreOnSourceThisTurn) => {
            st.turn.lore_placements.contains(&(controller, source))
        }
        Some(Condition::SourceReceivedCounterThisTurn) => st.received_counter_this_turn(source),
        Some(Condition::DescendedThisTurn) => st.player(controller).descended_this_turn,
        Some(Condition::OpponentSearchedOwnLibrary) => {
            st.opponent_searched_library_this_turn(controller)
        }
        Some(Condition::YourEndStep) => {
            st.turn.active == controller && st.turn.step == crate::turn::Step::End
        }
        Some(Condition::YourTurn) => st.turn.active == controller,
        Some(Condition::DuringCombat) => st.turn.at_boundary(card_model::PhaseBoundary::Combat),
        Some(Condition::YourMainPhase) => {
            st.turn.active == controller && st.turn.step.is_main_phase()
        }
        Some(Condition::ExtraTurn) => st.turn.resume_after.is_some(),
        Some(Condition::NotYourTurn) => st.turn.active != controller,
        Some(Condition::GainedAndLostLife) => {
            let player = st.player(controller);
            player.life_gained_this_turn > 0 && player.life_lost_this_turn > 0
        }
        Some(Condition::PlayedOutsideHandThisTurn) => {
            st.player(controller).played_outside_hand_this_turn()
        }
        Some(Condition::BentAllThisTurn) => st.turn.bent_all(controller),
        Some(Condition::GraveyardDepartures {
            minimum,
            or_sacrificed,
        }) => st
            .player(controller)
            .graveyard_departures_met(*minimum, *or_sacrificed),
        Some(Condition::NoCombatDamageSinceLastTurn) => {
            !st.took_combat_damage_since_last_turn(controller)
        }
        Some(Condition::AnotherCreatureEnteredLastTurn) => {
            st.another_creature_entered_last_turn(controller, source)
        }
        Some(Condition::NoSpellsLastTurn) => st.turn.no_spells_last_turn(),
        Some(Condition::OpponentCastAtLeast(n)) => st.opponent_cast_at_least(controller, *n),
        Some(Condition::PlayerCastTwoLastTurn) => st.turn.player_cast_two_last_turn(),
        Some(Condition::OpponentsTurn) => st.active_turn_of(controller, false),
        Some(Condition::ControlAtMost { what, at_most }) => {
            count_matching(st, what, source, controller, lki) <= *at_most
        }
        Some(Condition::HandAtMost(n)) => st.zones.hands[controller.index()].len() <= *n as usize,
        Some(Condition::Compare { amount, cmp, n }) => cmp.holds(
            crate::layers::count_amount_from(st, amount, source, controller, lki),
            *n,
        ),
        // CR 903.3d: a permanent on the battlefield that is a commander.
        Some(Condition::ControlCommander { own }) => st.zones.battlefield.iter().any(|&id| {
            st.is_commander(id)
                && crate::layers::controller_of(st, id) == controller
                && (!own || st.object(id).owner == controller)
        }),
        Some(Condition::CastFor(kind)) => crate::frames::altcost::cast_for(st, source, *kind),
        Some(Condition::Impending) => crate::frames::altcost::impending(st, source),
        // D-119: about one object, judged only where an instruction of a resolving spell or
        // ability is reached (`frames::resolve`); card-db refuses it anywhere else.
        Some(Condition::PlayerComparison(test)) => {
            crate::layers::compare_players(st, controller, *test)
        }
        Some(
            Condition::Is { .. }
            | Condition::TargetAtMost { .. }
            | Condition::CreatureDiedOtherThanTarget
            | Condition::ControlExceptTarget(_)
            | Condition::TriggeringPlayerOwnsMarkedExile { .. }
            | Condition::TriggeringPlayerLifeAtMost(_)
            | Condition::TriggeringPlayerMost(_)
            | Condition::FromHandAndAnotherNamed(_)
            | Condition::SpellWasCast { .. },
        ) => false,
    }
}

pub(crate) fn who_matches(who: Who, player: PlayerId, controller: PlayerId) -> bool {
    match who {
        Who::Any => true,
        Who::You => player == controller,
        Who::Opponent => player != controller,
    }
}

/// Queue a trigger (engine bookkeeping, recorded in the event log so it is hashed).
fn queue(st: &mut GameState, t: PendingTrigger) {
    st.emit(Event::Triggered {
        source: t.source,
        controller: t.controller,
        ability: t.ability,
    });
    st.pending_triggers.push(t);
}

/// CR 726.2, 729.1, 702.179d. These abilities belong to a player.
/// No source exists and no permanent's multiplier applies.
fn queue_inherent(
    st: &mut GameState,
    player: PlayerId,
    ability: AbilityId,
    creature: Option<ObjectId>,
    subject_lki: Option<Characteristics>,
) {
    queue_for_player(st, player, ability, player, creature, subject_lki);
}

fn queue_for_player(
    st: &mut GameState,
    player: PlayerId,
    ability: AbilityId,
    recipient: PlayerId,
    creature: Option<ObjectId>,
    subject_lki: Option<Characteristics>,
) {
    queue(
        st,
        PendingTrigger {
            token_group: Vec::new(),
            controller: player,
            source: ObjectId::NO_SOURCE,
            source_card: ability.card,
            ability,
            source_lki: None,
            subject: creature,
            subject_lki,
            facts: EventFacts {
                player: Some(recipient),
                ..EventFacts::default()
            },
            remembered: Vec::new(),
        },
    );
}

pub(crate) fn took_initiative(st: &mut GameState, player: PlayerId) {
    queue_inherent(st, player, AbilityId::INITIATIVE_TAKEN, None, None);
}

/// CR 603.12: a reflexive triggered ability, triggered as it is created during a
/// resolution (D-106).
pub(crate) fn queue_reflexive(st: &mut GameState, t: PendingTrigger) {
    if !st.in_game(t.controller) {
        return;
    }
    // CR 603.4, 603.12. Check now, before any target is chosen.
    // Resolution rechecks the same condition independently.
    if let AbilityDef::Triggered {
        intervening_if: Some(test),
        ..
    } = st.catalog.ability(t.ability)
        && !trigger_condition_holds(
            st,
            Some(test),
            t.controller,
            (t.source, t.ability.card),
            t.source_lki.as_ref(),
            &t.facts,
            (t.subject, t.subject_lki.as_ref()),
        )
    {
        return;
    }
    queue(st, t);
}

/// CR 106.6, 603.7a (D-110): the delayed triggered ability `ability` that a unit of mana `r`
/// carried triggers upon spending the mana (CR 601.2h, 602.2b). Its source is the
/// mana's source (CR 603.7e; as it last existed if it has left). Remember the paid
/// spell or activated ability, except for mana abilities (CR 605.3b).
pub(crate) fn queue_mana_spent(
    st: &mut GameState,
    controller: PlayerId,
    r: &crate::state::CarriedMana,
    ability: AbilityId,
    paid_for: Option<ObjectId>,
) {
    let Some(source) = r.source else {
        debug_assert!(false, "a unit with a delayed ability keeps its source");
        return;
    };
    let gone = !st.still_there(source);
    let t = PendingTrigger {
        token_group: Vec::new(),
        controller,
        source,
        source_card: if gone {
            ability.card
        } else {
            st.face_card(source)
        },
        ability,
        source_lki: if gone { r.source_lki.clone() } else { None },
        subject: paid_for,
        subject_lki: None,
        facts: EventFacts {
            paid_commander: paid_for
                .filter(|_| {
                    matches!(st.catalog.ability(ability),AbilityDef::Triggered{ when,.. }
                if when.spent_on_your_commander())
                })
                .map(|spell| st.object(spell).card_instance),
            ..Default::default()
        },
        remembered: Vec::new(),
    };
    if st.in_game(controller) {
        queue(st, t);
    }
}

/// A potential trigger source, including objects an event looks back at.
struct Source<'a> {
    id: ObjectId,
    card: CardDefId,
    controller: PlayerId,
    abilities: Vec<(AbilityId, &'a AbilityDef)>,
    lki: Option<Characteristics>,
    /// What it is attached to (as it last existed for a source that left).
    host: Option<ObjectId>,
    /// What was chosen for it as it entered (CR 607.2d), as it last existed.
    chosen: Vec<card_model::Chosen>,
    /// A delayed triggered ability with a duration (D-106): the objects it is about
    /// (`ObjFilter::Remembered`, "those cards").
    remembered: Vec<ObjectId>,
    /// D-487. An actual player ID fixed when the listener was created.
    watched_player: Option<PlayerId>,
}

/// CR 603.7d–e. The delayed ability has its original controller
/// and source even if the source has since left the battlefield.
fn delayed_source<'a>(st: &'a GameState, d: &crate::effects::Delayed) -> Source<'a> {
    Source {
        id: d.source,
        card: d.source_card,
        controller: d.controller,
        abilities: alloc::vec![(d.ability, st.catalog.ability(d.ability))],
        lki: if st.still_there(d.source) {
            None
        } else {
            d.source_lki.clone()
        },
        host: None,
        chosen: Vec::new(),
        remembered: d.objects.clone(),
        watched_player: d.facts.player,
    }
}

fn battlefield_source(st: &GameState, id: ObjectId) -> Source<'_> {
    Source {
        watched_player: None,
        id,
        card: st.face_card(id),
        controller: crate::layers::controller_of(st, id),
        abilities: abilities(st, id),
        lki: None,
        host: st.object(id).attached_to,
        chosen: st.object(id).chosen.clone(),
        remembered: if st.object(id).card == CardDefId::RING {
            let owner = st.object(id).owner;
            st.ring_bearer(owner)
                .filter(|b| crate::layers::controller_of(st, *b) == owner)
                .into_iter()
                .collect()
        } else {
            Vec::new()
        },
    }
}

/// Every object whose triggered abilities work now: permanents, then emblems (CR 114.4: in
/// the command zone), then the delayed triggered abilities that trigger every time for a
/// while (CR 603.7b, D-106), in the order they were made: on no object, "this" is their
/// source (603.7d–e; as it last existed if it is gone, CR 113.7a) and "you" their
/// controller.
fn battlefield_sources(st: &GameState) -> Vec<Source<'_>> {
    let turn = st.turn.turn_number;
    st.zones
        .battlefield
        .iter()
        .copied()
        .chain(crate::effects::emblems(st))
        .map(|id| battlefield_source(st, id))
        .chain(
            st.delayed
                .iter()
                .filter(|d| d.every_time && d.from_turn <= turn && st.in_game(d.controller))
                .map(|d| delayed_source(st, d)),
        )
        .collect()
}

/// CR 113.6m. Returning its own card makes the ability work from
/// the graveyard. No other printed ability gains that permission.
fn graveyard_sources(st: &GameState, matches_event: impl Fn(&Trigger) -> bool) -> Vec<Source<'_>> {
    card_zone_sources(st, crate::zones::Zone::Graveyard, matches_event)
}

/// CR 108.4a, 113.6m, 406.3a. The owner controls a face-up
/// card's own trigger in its permitted zone.
fn card_zone_sources(
    st: &GameState,
    zone: crate::zones::Zone,
    matches_event: impl Fn(&Trigger) -> bool,
) -> Vec<Source<'_>> {
    let mut sources = Vec::new();
    // CR 113.6b. A card's other abilities do not start working
    // from the command zone just because one of them does.
    let watches = |a: &AbilityDef| {
        matches!(a,AbilityDef::Triggered{when,intervening_if,..} if matches_event(when) &&
        (zone!=crate::zones::Zone::Command || matches!(intervening_if,Some(
            Condition::SourceInCommand | Condition::SourceInCommandOrBattlefield))))
    };
    // CR 611.2c. A grant on a particular exile object need not
    // occur in its printed abilities. Inspect the locked sets once.
    let mut granted = alloc::collections::BTreeSet::new();
    if zone == crate::zones::Zone::Exile && !st.zones.exile.is_empty() {
        for ci in &st.continuous {
            if ci
                .effects
                .iter()
                .any(|e| matches!(e, card_model::ContinuousEffect::GrantAbilities(_)))
            {
                granted.extend(ci.affected.iter().copied());
            }
        }
    }
    for owner in st.apnap_order() {
        for &id in st.zones.list(zone, owner) {
            let o = st.object(id);
            if o.owner != owner
                || o.face_down.is_some()
                || o.is_token
                || o.spell_copy
                || !(st.card_def(id).abilities.iter().any(watches) || granted.contains(&id))
            {
                continue;
            }
            let abilities = abilities(st, id)
                .into_iter()
                .filter(|(_, a)| watches(a))
                .collect();
            sources.push(Source {
                watched_player: None,
                id,
                card: st.face_card(id),
                controller: owner,
                abilities,
                lki: None,
                host: None,
                chosen: Vec::new(),
                remembered: Vec::new(),
            });
        }
    }
    sources
}

fn queue_matching(st: &mut GameState, found: Vec<PendingTrigger>, conds: Vec<Option<Condition>>) {
    let causes = alloc::vec![Cause::Other; found.len()];
    queue_caused(st, found, conds, causes, &BTreeMap::new(), None);
}

/// What made a triggered ability trigger, as far as an effect that makes abilities trigger
/// an additional time can ask (CR 603.2d, `AbilityDef::AdditionalTrigger`).
#[derive(Clone, Debug)]
pub(crate) enum Cause {
    /// Anything else (a step beginning, …).
    Other,
    /// CR 603.2d. The matching members of this event, identified
    /// by their battlefield objects. Each departure records whether
    /// it went to a graveyard. Look back only for triggers that do.
    ZoneChange {
        entered: Vec<ObjectId>,
        left: Vec<(ObjectId, bool)>,
        looks_back: bool,
    },
    /// A sacrifice looks back too, but does not require a death.
    Sacrificed,
    /// CR 603.10d. A transfer without a change of zones.
    LostControl,
    /// These creatures being declared as attackers.
    Attacked(Vec<ObjectId>),
    /// CR 715.2b. Only actual chapter triggers carry a chapter number.
    Chapter(u32),
    /// D-1628. The damage events contributing to this trigger.
    Damage(Vec<Dealt>),
    /// D-2120. The actual draw event, independent of who drew.
    Draw,
    /// The spell that was cast or copied and the caster or copier.
    CastOrCopy { spell: ObjectId, player: PlayerId },
}

/// Queue triggered abilities whose intervening "if" holds (CR 603.4), each as many times
/// as it triggers (CR 603.2d): once, plus once for each effect that makes it trigger an
/// additional time. `lki`: what left the battlefield in the batch, for causes and sources
/// that look back in time (CR 603.10a).
fn queue_caused(
    st: &mut GameState,
    found: Vec<PendingTrigger>,
    conds: Vec<Option<Condition>>,
    causes: Vec<Cause>,
    lki: &BTreeMap<ObjectId, Lki>,
    before: Option<&crate::layers::View>,
) {
    for ((mut t, c), cause) in found.into_iter().zip(conds).zip(causes) {
        if let Cause::Attacked(hits) = &cause
            && !t.ability.granted
            && t.remembered.is_empty()
            && st
                .catalog
                .ability(t.ability)
                .declared_attackers_bonus()
                .is_some()
        {
            // D-1087. Capture before additional triggers, ordering,
            // removal from combat or another creature entering attacking.
            t.remembered = hits.clone();
        }
        // CR 603.4: the intervening "if" must be true when the trigger event occurs.
        if trigger_condition_holds(
            st,
            c.as_ref(),
            t.controller,
            (t.source, t.ability.card),
            t.source_lki.as_ref(),
            &t.facts,
            (t.subject, t.subject_lki.as_ref()),
        ) {
            // CR 603.2h. Until the choice is made, this event can
            // trigger more than once, including additional occurrences.
            if st.catalog.ability(t.ability).action_once_each_turn()
                && st.actions_taken_this_turn.contains(&(
                    t.source,
                    st.catalog.printed_ability(t.ability),
                    t.controller,
                ))
            {
                continue;
            }
            // D-112: "This ability triggers only once each turn" — counted as it triggers
            // (after its intervening "if"), per object and ability; with an effect that
            // makes it trigger an additional time (CR 603.2d) its own "only once" wins (CR
            // 101.2; Forge's reading too).
            let once = matches!(
                st.catalog.ability(t.ability),
                AbilityDef::Triggered {
                    once_each_turn: true,
                    ..
                }
            );
            if once {
                if st
                    .triggered_this_turn
                    .contains(&(t.source, st.catalog.printed_ability(t.ability)))
                {
                    continue;
                }
                crate::actions::execute(
                    st,
                    crate::actions::GameAction::NoteTriggered {
                        source: t.source,
                        ability: t.ability,
                    },
                );
                queue_occurrence(st, t, &cause);
                continue;
            }
            let times = 1 + additional_times(st, &t, &cause, lki, before);
            for _ in 1..times {
                queue_occurrence(st, t.clone(), &cause);
            }
            queue_occurrence(st, t, &cause);
        }
    }
}

/// CR 603.2c–d. Observe the actual trigger after checking its
/// conditions and limits. Capturing this now preserves the sources
/// and controllers even when a state-based action removes one.
fn queue_occurrence(st: &mut GameState, mut t: PendingTrigger, cause: &Cause) {
    enum Observed {
        Creature { entering: bool },
        Chapter(u32),
    }
    let observed = match cause {
        Cause::ZoneChange {
            entered,
            looks_back: false,
            ..
        } if entered.contains(&t.source) => Observed::Creature { entering: true },
        Cause::Attacked(attackers) if attackers.contains(&t.source) => {
            Observed::Creature { entering: false }
        }
        Cause::Chapter(n) => Observed::Chapter(*n),
        _ => return queue(st, t),
    };
    if !st.still_there(t.source) {
        return queue(st, t);
    }
    let source = chars(st, t.source);
    // Exclude delayed triggers referring to this permanent as
    // their source but not belonging to it.
    let qualifies = match observed {
        Observed::Creature { .. } => source.is(card_model::CardType::Creature),
        Observed::Chapter(n) => is_final_chapter(st, &source, n),
    };
    if !qualifies || !source.abilities.contains(&t.ability) {
        return queue(st, t);
    }
    let key = st.event_count;
    let (found, conds): (Vec<_>, Vec<_>) =
        find_occurrences(st, battlefield_sources(st), |_, src, when| {
            let watches = match (&observed, when) {
                (
                    Observed::Creature { entering },
                    Trigger::CreatureAbilityTriggered {
                        entering: entry,
                        by,
                    },
                ) => entering == entry && who_matches(*by, source.controller, src.controller),
                (Observed::Chapter(_), Trigger::FinalChapterTriggered) => {
                    source.controller == src.controller
                }
                _ => false,
            };
            if !watches {
                return Vec::new();
            }
            let facts = EventFacts {
                trigger_link: Some(TriggerLink::Listener(key)),
                ..EventFacts::default()
            };
            alloc::vec![(None, facts, None)]
        })
        .into_iter()
        .unzip();
    if found.is_empty() {
        return queue(st, t);
    }
    t.facts.trigger_link = Some(TriggerLink::Original(key));
    queue(st, t);
    // CR 603.3b. Reuse the second APNAP pass, even if the
    // first ability lacks a legal target when put on the stack.
    queue_matching(st, found, conds);
}

/// How many effects make `t` trigger an additional time (CR 603.2d): abilities of
/// permanents on the battlefield — and, when what made it trigger is a permanent leaving
/// (a look-back trigger, CR 603.10a), of those that left with it, as they last existed.
fn additional_times(
    st: &GameState,
    t: &PendingTrigger,
    cause: &Cause,
    lki: &BTreeMap<ObjectId, Lki>,
    before: Option<&crate::layers::View>,
) -> usize {
    // D-384, D-1379. Spells and emblems are eligible only
    // where the multiplier explicitly includes that zone.
    let on_stack = matches!(cause, Cause::CastOrCopy { spell, .. } if *spell == t.source);
    let emblem = st
        .objects
        .get(&t.source)
        .filter(|o| o.zone == crate::zones::Zone::Command && o.emblem.is_some());
    let looks_back = matches!(
        cause,
        Cause::ZoneChange {
            looks_back: true,
            ..
        } | Cause::Sacrificed
            | Cause::LostControl
    );
    let before = before.filter(|_| looks_back);
    let layered = |id| {
        before
            .and_then(|v| v.get(&id))
            .cloned()
            .unwrap_or_else(|| chars(st, id))
    };
    let seen = |id: ObjectId| -> Option<(Characteristics, Facts)> {
        if let Some(o) = st.objects.get(&id)
            && (o.zone == crate::zones::Zone::Battlefield
                || (on_stack && id == t.source && o.zone == crate::zones::Zone::Stack)
                || (id == t.source && emblem.is_some()))
        {
            let c = layered(id);
            let (attacking, blocking) = crate::layers::combat_role(st, id);
            let facts = Facts {
                id,
                controller: c.controller,
                owner: o.owner,
                is_token: o.is_token,
                tapped: o.tapped,
                attacking,
                blocking,
                arrival: crate::layers::Arrival::of(st, o.arrived),
            };
            return Some((c, facts));
        }
        let l = lki.get(&id)?;
        Some((
            l.chars.clone(),
            Facts {
                id,
                controller: l.controller,
                owner: l.owner,
                is_token: l.is_token,
                tapped: l.tapped,
                attacking: l.attacking,
                blocking: l.blocking,
                arrival: crate::layers::Arrival::of(st, l.arrived),
            },
        ))
    };
    let Some((source_chars, source_facts)) = seen(t.source) else {
        return 0;
    };
    // CR 603.2d: "refers only to triggered abilities that object has, not to any delayed or
    // reflexive triggered abilities … that may be created by abilities the object has" — a
    // delayed ability whose source is this permanent is not one of its abilities (D-106).
    if !source_chars.abilities.contains(&t.ability) {
        return 0;
    }
    // (With what was chosen for each as it entered: "of the chosen type", CR 607.2d.)
    type Static = (
        ObjectId,
        PlayerId,
        Option<ObjectId>,
        Vec<AbilityId>,
        bool,
        Vec<card_model::Chosen>,
    );
    let mut statics: Vec<Static> = st
        .zones
        .battlefield
        .iter()
        .filter(|id| before.is_none_or(|v| v.contains_key(id)))
        .map(|&id| {
            let c = layered(id);
            (
                id,
                c.controller,
                c.attached_to,
                c.abilities,
                c.controller_has_story,
                st.object(id).chosen.clone(),
            )
        })
        .collect();
    if looks_back {
        for (&id, l) in lki {
            statics.push((
                id,
                l.controller,
                l.chars.attached_to,
                l.chars.abilities.clone(),
                l.chars.controller_has_story,
                l.chosen.clone(),
            ));
        }
    }
    let mut n = 0;
    for &(id, controller, host, ref abilities, has_story, ref chosen) in &statics {
        for &a in abilities {
            let AbilityDef::AdditionalTrigger {
                sources,
                cause: wants,
                requires_story,
                include_spells,
                include_emblems,
            } = st.catalog.ability(a)
            else {
                continue;
            };
            if *requires_story && !has_story {
                continue;
            }
            if on_stack && !include_spells {
                continue;
            }
            if let Some(o) = emblem {
                if !include_emblems || o.owner != controller {
                    continue;
                }
            } else if !filter_hit(
                sources,
                t.source,
                &source_chars,
                source_facts,
                id,
                controller,
                host,
                chosen,
                &[],
            ) {
                continue;
            }
            let hit = |sel: &Selector, x: ObjectId| {
                let sel = crate::chosen::bind(sel, chosen);
                seen(x).is_some_and(|(c, f)| matches_parts(&sel, &c, f, id, controller))
            };
            let caused = match (wants, cause) {
                (None, _) => true,
                // CR 603.2d, 603.10a. Count all eligible permanents,
                // including the grantor itself and simultaneous departures.
                (Some(TriggerCause::WhileYouControl { what, at_least }), _) => {
                    statics
                        .iter()
                        .filter(|s| hit(what, s.0))
                        .take(*at_least as usize)
                        .count()
                        >= *at_least as usize
                }
                // (For "one or more", once if any of them is: CR 603.2d — the effect doesn't
                // invoke itself repeatedly.)
                (Some(TriggerCause::Draw), Cause::Draw) => true,
                (Some(TriggerCause::Enters(sel)), Cause::ZoneChange { entered, .. }) => {
                    entered.iter().any(|x| hit(sel, *x))
                }
                (Some(TriggerCause::Dies(sel)), Cause::ZoneChange { left, .. }) => {
                    left.iter().any(|&(x, died)| died && hit(sel, x))
                }
                (
                    Some(TriggerCause::Leaves { what, also_enters }),
                    Cause::ZoneChange { entered, left, .. },
                ) => {
                    left.iter().any(|&(x, _)| hit(what, x))
                        || *also_enters && entered.iter().any(|x| hit(what, *x))
                }
                (Some(TriggerCause::CombatDamageToPlayer(sel)), Cause::Damage(hits)) => {
                    hits.iter().any(|d| {
                        d.combat
                            && matches!(d.target, DamageTarget::Player(_))
                            && hit(sel, d.source)
                    })
                }
                (Some(TriggerCause::Damaged(sel)), Cause::Damage(hits)) => hits
                    .iter()
                    .any(|d| matches!(d.target, DamageTarget::Object(o) if hit(sel, o))),
                (Some(TriggerCause::Attacks(sel)), Cause::Attacked(xs)) => {
                    xs.iter().any(|x| hit(sel, *x))
                }
                (
                    Some(TriggerCause::CastOrCopy { by, types }),
                    Cause::CastOrCopy { spell, player },
                ) => {
                    let c = chars(st, *spell);
                    who_matches(*by, *player, controller) && types.iter().any(|ty| c.is(*ty))
                }
                _ => false,
            };
            if caused {
                n += 1;
            }
        }
    }
    n
}

/// What "another" is other than, for an ability of `source`: the source itself — or, once
/// it has left the battlefield and triggered on doing so (`subject` is the source), the
/// card it became there (`moved`). "When this creature dies, return another target
/// creature card from your graveyard" can't return the dying creature (CR 603.10a: the
/// ability looks back to the object that left; CR 400.7 makes its card a new object).
pub(crate) fn this_card(
    st: &GameState,
    source: ObjectId,
    subject: Option<ObjectId>,
    moved: Option<ObjectId>,
) -> ObjectId {
    match moved {
        Some(card) if subject == Some(source) && !st.objects.contains_key(&source) => card,
        _ => source,
    }
}

/// D-153: a positive counter addition, after all applicable replacements.
/// The public event does not distinguish placers, nor can it tell us whether
/// the receiving permanent had already received these counters this turn.
pub(crate) struct CounterPlacement {
    pub object: ObjectId,
    pub kind: card_model::CounterKind,
    pub count: u32,
    pub by: Option<PlayerId>,
    pub previous: u32,
    pub first: bool,
    /// D-994. The first placement of any kind on this object.
    pub first_any: bool,
}

/// CR 603.2c. Keep the placer for players too. Player
/// placements of different counter kinds can be added here.
#[derive(Default)]
pub(crate) struct CounterPlacements {
    pub objects: Vec<CounterPlacement>,
    pub players: BTreeMap<(PlayerId, PlayerId), u32>,
}

/// The objects that left each public zone in this batch (CR 603.10a).
#[derive(Default)]
pub(crate) struct Departures {
    /// D-1379. Pre-batch static abilities, including on survivors.
    pub before: Option<alloc::sync::Arc<crate::layers::View>>,
    pub battlefield: BTreeMap<ObjectId, Lki>,
    /// D-1186. The prohibition before these moves (CR 603.10a).
    pub suppress_deaths: bool,
    /// D-597. A dealer that had already left before this batch.
    pub dealers: BTreeMap<ObjectId, Characteristics>,
    /// D-1634. Positive excess amounts in this damage batch.
    pub excess: BTreeMap<ObjectId, u32>,
    pub graveyard: BTreeMap<ObjectId, Lki>,
    /// CR 701.9c. Cards revealed by discard replacements in this batch.
    pub revealed_discards: Vec<ObjectId>,
    /// D-1328. Only permanents destroyed by resolving spells or abilities.
    pub destroyed_by: BTreeMap<ObjectId, PlayerId>,
}

/// CR 400.7d. Decisions of the resolving spell, for its own entry.
#[derive(Clone, Default)]
pub(crate) struct EntryChoices {
    /// CR 702.175b. Only triggers still present in layer six can match.
    pub offspring: Vec<AbilityId>,
    pub x: u32,
    pub multikicker: u32,
    /// CR 702.33f. Keep the subset alongside its positive count.
    pub paired_kicker: Option<card_model::KickerPayment>,
    /// CR 607, 702.157. Only for this spell's own squad ability.
    pub squad: Option<(CardDefId, u32)>,
    /// CR 400.7d, 702.174. The promise is linked to this spell.
    pub gift: Option<(CardDefId, PlayerId)>,
}

pub(crate) fn suppress_creature_deaths(st: &GameState) -> bool {
    st.zones.battlefield.iter().any(|&source| {
        abilities(st, source)
            .iter()
            .any(|(_, a)| matches!(a, AbilityDef::SuppressCreatureDeathTriggers))
    })
}

/// D-585. Test the entrant and the permanent bearing the ability
/// independently. A delayed ability has a source, but isn't an
/// ability on that permanent (CR 603.7d).
fn entry_prevented(
    st: &GameState,
    limits: &[(PlayerId, card_model::EntryTriggerLimit)],
    src: &Source<'_>,
    ability: AbilityId,
    entrant: ObjectId,
) -> bool {
    use card_model::{CardType, EntryTriggerLimit};
    limits.iter().any(|&(controller, limit)| match limit {
        EntryTriggerLimit::Creatures => chars(st, entrant).is(CardType::Creature),
        EntryTriggerLimit::ArtifactsOrCreatures => {
            let c = chars(st, entrant);
            c.is(CardType::Artifact) || c.is(CardType::Creature)
        }
        EntryTriggerLimit::OpposingPermanents => {
            src.controller != controller
                && st.zones.battlefield.contains(&src.id)
                && abilities(st, src.id).iter().any(|(id, _)| *id == ability)
        }
    })
}

/// Previous gain/loss flags and individual cost payments in this
/// batch. Public life deltas alone cannot distinguish these causes.
pub(crate) struct LifeBatch {
    pub before: Vec<(bool, bool)>,
    pub payments: Vec<(PlayerId, u32)>,
}

/// Detect triggers from a batch of performed events.
pub(crate) fn detect_events(
    st: &mut GameState,
    events: &[Event],
    departures: &Departures,
    sacrifices: Vec<Occurrence>,
    life: &LifeBatch,
    mut placements: CounterPlacements,
    entry_choices: &BTreeMap<ObjectId, EntryChoices>,
) {
    let lki = &departures.battlefield;
    let graveyard = &departures.graveyard;
    let mut entered: Vec<ObjectId> = Vec::new();
    let mut died: Vec<ObjectId> = Vec::new();
    // Everything that left the battlefield, for any zone (CR 603.6c).
    let mut left: Vec<ObjectId> = Vec::new();
    // What each of them became where it went (CR 400.7).
    let mut became: BTreeMap<ObjectId, ObjectId> = BTreeMap::new();
    let dealt: Vec<Dealt> = events
        .iter()
        .filter_map(|e| match e {
            Event::DamageDealt {
                source,
                target,
                amount,
                combat,
            } => Some(Dealt {
                source: *source,
                target: *target,
                amount: *amount,
                combat: *combat,
            }),
            _ => None,
        })
        .collect();
    if !dealt.is_empty() {
        detect_damage(st, &dealt, lki, &departures.dealers, &departures.excess);
    }
    detect_player_events(st, events, life, &departures.revealed_discards);
    detect_tokens_created(st, events);
    for e in events {
        // CR 709.5h. All simultaneous entrants are present now.
        if let Event::DoorUnlocked {
            player,
            object,
            door,
        } = e
        {
            detect_unlocked(st, *player, *object, *door);
        }
        if let Event::ZoneChange {
            old,
            new,
            from: crate::zones::Zone::Battlefield,
            ..
        } = e
            && lki.contains_key(old)
        {
            left.push(*old);
            became.insert(*old, *new);
        }
        if let Event::Cycled { player, card } = e {
            // CR 107.3e,k. The activated ability on the stack
            // still names its source as it was in hand. Match
            // this discard even when a replacement diverted it.
            let x=events.iter().find_map(|event|{
                let Event::ZoneChange{old,new,from:crate::zones::Zone::Hand,..}=event else{return None;};
                if new!=card{return None;}
                st.stack.iter().rev().find_map(|so|{
                    matches!(so.kind,crate::stack::StackKind::Ability{source,ability,triggered:false,..}
                        if source==*old && matches!(st.catalog.ability(ability),AbilityDef::Activated{cycling:true,..}))
                    .then_some(so.x)
                })
            }).unwrap_or(0);
            detect_cycled(st, *player, *card, x);
        }
    }
    // CR 603.10a (2026-11-06). Keep only the actual sacrifices.
    // A replacement can send the card to a different destination.
    if !sacrifices.is_empty() {
        let mut found = Vec::new();
        let mut conds = Vec::new();
        for (mut t, cond) in sacrifices {
            let sacrificed = |id: &ObjectId| {
                became
                    .get(id)
                    .filter(|new| {
                        events.iter().any(
                            |e| matches!(e, Event::Sacrificed { object, .. } if object == *new),
                        )
                    })
                    .copied()
            };
            // D-1277. A group has no single subject. Confirm that at
            // least one matching Food was actually sacrificed, even
            // when a replacement changed the destination of another.
            let hit = if let Some(id) = t.subject {
                t.facts.moved = sacrificed(&id);
                if t.facts.moved.is_some()
                    && st.catalog.ability(t.ability).delays_sacrifice_or_arrival()
                {
                    t.remembered = separated_cards(events, id);
                }
                t.facts.moved.is_some()
            } else {
                lki.iter().any(|(id, old)| {
                    old.controller == t.controller
                        && old.chars.has_subtype("Food")
                        && sacrificed(id).is_some()
                })
            };
            if hit {
                if let Some(old) = lki.get(&t.source) {
                    t.source_lki = Some(old.chars.clone());
                }
                found.push(t);
                conds.push(cond);
            }
        }
        let causes = vec![Cause::Sacrificed; found.len()];
        queue_caused(st, found, conds, causes, lki, departures.before.as_deref());
    }
    for e in events {
        match e {
            Event::ZoneChange {
                new,
                to: crate::zones::Zone::Battlefield,
                ..
            }
            | Event::TokenCreated { object: new, .. } => entered.push(*new),
            Event::ZoneChange {
                old,
                from: crate::zones::Zone::Battlefield,
                to: crate::zones::Zone::Graveyard,
                ..
            } if lki.contains_key(old) => died.push(*old),
            _ => {}
        }
    }
    let mut found = Vec::new();
    let mut conds = Vec::new();
    let mut causes = Vec::new();
    // CR 122.6a: initial counters are put there by the entering permanent's
    // controller in all entry forms implemented here. Include tokens too.
    for id in &entered {
        if let Some(o) = st
            .objects
            .get(id)
            .filter(|o| o.zone == crate::zones::Zone::Battlefield)
        {
            for (&kind, &count) in &o.counters {
                if count > 0 {
                    placements.objects.push(CounterPlacement {
                        object: *id,
                        kind,
                        count,
                        by: Some(crate::layers::controller_of(st, *id)),
                        previous: 0,
                        first: true,
                        first_any: true,
                    });
                }
            }
        }
    }
    if !placements.objects.is_empty() || !placements.players.is_empty() {
        detect_counters(st, &placements);
    }
    let mut entry_limits = Vec::new();
    if !entered.is_empty() {
        // CR 603.6a. A restriction can itself have entered in this
        // batch. Apply it before grouping or using trigger limits.
        for &source in &st.zones.battlefield {
            for (_, a) in abilities(st, source) {
                if let AbilityDef::SuppressEntryTriggers(limit) = a {
                    entry_limits.push((crate::layers::controller_of(st, source), *limit));
                }
            }
        }
        // CR 603.6a: every permanent on the battlefield, including the newcomers.
        for src in battlefield_sources(st)
            .into_iter()
            .chain(graveyard_sources(st, |t| {
                matches!(t, Trigger::EntersWhileInGraveyard(_)) || t.graveyard_entry_or_attack()
            }))
            // D-2311, CR 603.6a. Count the post-entry source only
            // in its current zone, even if it entered in this batch.
            .chain(
                (!st.zones.command.is_empty())
                    .then(|| {
                        card_zone_sources(st, crate::zones::Zone::Command, |t| {
                            matches!(t, Trigger::Enters(_))
                        })
                    })
                    .into_iter()
                    .flatten(),
            )
            // D-1758. An exile entry trigger exists only as a grant.
            .chain(
                (!st.continuous.is_empty() && !st.zones.exile.is_empty())
                    .then(|| {
                        card_zone_sources(st, crate::zones::Zone::Exile, |t| {
                            matches!(t, Trigger::EntersWhileInExile(_))
                        })
                    })
                    .into_iter()
                    .flatten(),
            )
        {
            for &(ability, a) in &src.abilities {
                let AbilityDef::Triggered {
                    when,
                    intervening_if,
                    ..
                } = a
                else {
                    continue;
                };
                // CR 607, 702.157. A spell copy carries this decision.
                // A copy of a permanent never does (CR 707.2).
                let squad = if *when == Trigger::EntersSquad {
                    entry_choices
                        .get(&src.id)
                        .and_then(|choice| choice.squad)
                        .filter(|(card, _)| *card == ability.card)
                        .map(|(_, n)| n)
                } else {
                    None
                };
                let gift = if matches!(when, Trigger::EntersGift(_) | Trigger::EntersIfGiftPromised)
                {
                    entry_choices
                        .get(&src.id)
                        .and_then(|choice| choice.gift)
                        .filter(|(card, _)| *card == ability.card)
                        .map(|(_, recipient)| recipient)
                } else {
                    None
                };
                // CR 603.2c: one trigger for each object, however many of the ability's
                // events it matches ("whenever a creature or an artifact enters").
                let mut seen: Vec<ObjectId> = Vec::new();
                for filter in when
                    .events_at(|time| crate::players::within_restriction(st, src.controller, time))
                    .into_iter()
                    .filter_map(|t| match t {
                        Trigger::Enters(f) => Some(f),
                        Trigger::EntersSquad if squad.is_some() => Some(&ObjFilter::This),
                        Trigger::EntersGift(_) | Trigger::EntersIfGiftPromised
                            if gift.is_some() =>
                        {
                            Some(&ObjFilter::This)
                        }
                        Trigger::EntersDuringDeclareAttackers
                            if st.turn.step == crate::turn::Step::DeclareAttackers =>
                        {
                            Some(&ObjFilter::This)
                        }
                        // D-584. For entry instructions Resolve suspends
                        // immediately below Apply. Compare both the original
                        // source object and the particular printed ability.
                        Trigger::EntersNotByThisAbility(f)
                            if !matches!(
                                st.frames.last(), Some(crate::frames::Frame::Resolve(parent))
                                if parent.source==src.id && parent.ability==Some(ability)
                            ) =>
                        {
                            Some(f)
                        }
                        Trigger::EntersWhileInExile(f)
                            if st.object(src.id).zone == crate::zones::Zone::Exile =>
                        {
                            Some(f)
                        }
                        Trigger::EntersWhileInGraveyard(f)
                            if st.object(src.id).zone == crate::zones::Zone::Graveyard =>
                        {
                            Some(f)
                        }
                        // CR 702.175a, 603.4. The payment for this
                        // instance is fixed as it enters.
                        Trigger::EntersOffspring => {
                            let paid = if ability.granted {
                                entry_choices
                                    .get(&src.id)
                                    .is_some_and(|entry| entry.offspring.contains(&ability))
                            } else {
                                st.object(src.id).offspring_with == Some(ability.card)
                            };
                            paid.then_some(&ObjFilter::This)
                        }
                        // CR 702.33d–e, 603.4. Kicker is fixed for this
                        // object. Check the linked cost at entry, even if the
                        // creature leaves before its ability resolves.
                        Trigger::EntersKicker(required)
                            if st.object(src.id).kicked_with == Some(ability.card)
                                && entry_choices
                                    .get(&src.id)
                                    .and_then(|entry| entry.paired_kicker)
                                    .is_some_and(|paid| paid.includes(*required)) =>
                        {
                            Some(&ObjFilter::This)
                        }
                        Trigger::EntersKicked(paid)
                            if (st.object(src.id).kicked_with == Some(ability.card)) == *paid =>
                        {
                            Some(&ObjFilter::This)
                        }
                        _ => None,
                    })
                {
                    for &e in &entered {
                        if !st.objects.contains_key(&e)
                            || seen.contains(&e)
                            || entry_prevented(st, &entry_limits, &src, ability, e)
                        {
                            continue;
                        }
                        let o = st.object(e);
                        let c = chars(st, e);
                        let (attacking, blocking) = crate::layers::combat_role(st, e);
                        let facts = Facts {
                            id: e,
                            controller: c.controller,
                            owner: o.owner,
                            is_token: o.is_token,
                            tapped: o.tapped,
                            attacking,
                            blocking,
                            arrival: crate::layers::Arrival::of(st, o.arrived),
                        };
                        let enchanted = filter.enchanted_player_controls();
                        let hit = match filter {
                            ObjFilter::Matching(s) if enchanted => {
                                crate::layers::matches(st, s, &c, o, src.id, src.controller)
                            }
                            _ => filter_hit(
                                filter,
                                e,
                                &c,
                                facts,
                                src.id,
                                src.controller,
                                src.host,
                                &src.chosen,
                                &src.remembered,
                            ),
                        };
                        if hit {
                            found.push(PendingTrigger {
                                token_group: Vec::new(),
                                remembered: src.remembered.clone(),
                                controller: src.controller,
                                source: src.id,
                                source_card: src.card,
                                ability,
                                source_lki: src.lki.clone(),
                                // CR 303.4m. Keep the host's LKI if it leaves
                                // before the Aura's entry trigger resolves.
                                subject: if a.host_deals_damage() {
                                    src.host
                                } else {
                                    Some(e)
                                },
                                subject_lki: None,
                                facts: EventFacts {
                                    // D-388. The player under whose control it
                                    // entered, even after a control change.
                                    player: if matches!(when, Trigger::EntersGift(_)) {
                                        gift
                                    } else if a.entrant_owner_loses_life() {
                                        // CR 108.3. This trigger refers to the
                                        // owner, even when someone else cast it.
                                        Some(o.owner)
                                    } else {
                                        (enchanted
                                            || a.asks_entrant_to_tap()
                                            || a.entrant_chooses_exchange()
                                            || matches!(
                                                intervening_if,
                                                Some(Condition::TriggeringPlayerControlsMore(_))
                                            ))
                                        .then_some(c.controller)
                                    },
                                    entry_x: entry_choices
                                        .get(&e)
                                        .filter(|choice| e == src.id && choice.x > 0)
                                        .map(|choice| choice.x),
                                    // Linked additional payments survive removal.
                                    amount: squad.unwrap_or_else(|| {
                                        entry_choices
                                            .get(&e)
                                            .filter(|_| {
                                                e == src.id && o.kicked_with == Some(ability.card)
                                            })
                                            .map_or(0, |choice| choice.multikicker)
                                    }),
                                    ..EventFacts::default()
                                },
                            });
                            seen.push(e);
                            conds.push(intervening_if.clone());
                            causes.push(Cause::ZoneChange {
                                entered: alloc::vec![e],
                                left: Vec::new(),
                                looks_back: false,
                            });
                        }
                    }
                }
            }
        }
    }
    if !left.is_empty() {
        let prevented = |id: &ObjectId| {
            departures.suppress_deaths
                && died.contains(id)
                && lki[id].chars.is(card_model::CardType::Creature)
        };
        // CR 603.10a: look back in time — current permanents plus everything that left in
        // this batch, as it last existed.
        let mut sources = battlefield_sources(st);
        for (&id, l) in lki {
            sources.push(left_source(st, id, l));
        }
        // D-609. CR 603.10a. Only cards in a graveyard
        // immediately before the deaths can watch from there.
        if !died.is_empty() {
            let watches = |t: &Trigger| matches!(t, Trigger::DiesWhileInGraveyard(_));
            sources.extend(graveyard_sources(st, watches).into_iter().filter(|src| {
                !events
                    .iter()
                    .any(|e| matches!(e,Event::ZoneChange{new,..} if *new==src.id))
            }));
            for (&id, l) in graveyard {
                if l.is_token {
                    continue;
                }
                let mut src = left_source(st, id, l);
                src.abilities
                    .retain(|(_, a)| matches!(a,AbilityDef::Triggered{when,..} if watches(when)));
                if !src.abilities.is_empty() {
                    sources.push(src);
                }
            }
        }
        // D-276. A single-use ability about one battlefield object
        // can see just one death of that object (CR 400.7, 603.7c).
        // Include it in the same look-back pass, keeping the object
        // it became and who last controlled it, even for tokens.
        let mut fired = Vec::new();
        for d in &st.delayed {
            if !d.every_time
                && d.from_turn <= st.turn.turn_number
                && st.in_game(d.controller)
                && match st.catalog.ability(d.ability) {
                    AbilityDef::Triggered {
                        when:
                            Trigger::Dies(ObjFilter::Remembered) | Trigger::RememberedToYourGraveyard,
                        ..
                    } => {
                        // CR 400.7. A move to any other zone also
                        // ends a watch on this particular permanent.
                        if d.until_turn.is_none()
                            && matches!(d.objects.as_slice(), [id] if left.contains(id) && !died.contains(id))
                        {
                            fired.push(d.id);
                        }
                        matches!(d.objects.as_slice(), [id] if died.contains(id))
                    }
                    // D-700. A doubled token creation still sets
                    // up only one delayed triggered ability.
                    AbilityDef::Triggered {
                        when: Trigger::Leaves(ObjFilter::Remembered),
                        ..
                    } => d.objects.iter().any(|id| left.contains(id)),
                    // CR 603.7c. The source leaves, the remembered
                    // creature is the object of the sacrifice.
                    AbilityDef::Triggered {
                        when: Trigger::Leaves(ObjFilter::This),
                        ..
                    } => left.contains(&d.source),
                    _ => false,
                }
            {
                let mut src = delayed_source(st, d);
                if matches!(
                    st.catalog.ability(d.ability),
                    AbilityDef::Triggered {
                        when: Trigger::Leaves(ObjFilter::Remembered),
                        ..
                    }
                ) {
                    // CR 603.7b. Match one departure even if several
                    // left at once. Remaining tokens stay in play.
                    let first = d
                        .objects
                        .iter()
                        .find(|id| left.contains(id) && !prevented(id));
                    // A suppressed departure cannot use up the single
                    // trigger while another member remains to be watched.
                    if first.is_none()
                        && d.objects.iter().any(|id| {
                            st.objects
                                .get(id)
                                .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield)
                        })
                    {
                        continue;
                    }
                    src.remembered.retain(|id| {
                        Some(id) == first
                            || st
                                .objects
                                .get(id)
                                .is_some_and(|o| o.zone == crate::zones::Zone::Exile)
                    });
                }
                sources.push(src);
                fired.push(d.id);
            }
        }
        for src in &sources {
            // CR 603.10: looking back uses the abilities that existed just before the event:
            // a permanent this same event put onto the battlefield doesn't see what left.
            if entered.contains(&src.id) {
                continue;
            }
            for &(ability, a) in &src.abilities {
                let AbilityDef::Triggered {
                    when,
                    intervening_if,
                    ..
                } = a
                else {
                    continue;
                };
                // CR 603.2c: once for each object (dying is leaving, too).
                let mut seen: Vec<ObjectId> = Vec::new();
                enum Departure<'a> {
                    Matching(&'a ObjFilter, Option<&'a card_model::CounterTest>),
                    GoadedCombatant,
                    RememberedToYourGraveyard,
                    ChosenCreature,
                    OpponentDestroysNoncreature,
                }
                for (filter, gone) in when
                    .events_at(|time| crate::players::within_restriction(st, src.controller, time))
                    .into_iter()
                    .filter_map(|t| match t {
                        Trigger::Dies(f) => Some((Departure::Matching(f, None), &died)),
                        Trigger::RememberedToYourGraveyard => {
                            Some((Departure::RememberedToYourGraveyard, &died))
                        }
                        Trigger::GoadedCombatantDies => Some((Departure::GoadedCombatant, &died)),
                        Trigger::OpponentDestroysNoncreature => {
                            Some((Departure::OpponentDestroysNoncreature, &left))
                        }
                        Trigger::DiesWhileInGraveyard(f)
                            if graveyard.contains_key(&src.id)
                                || st
                                    .objects
                                    .get(&src.id)
                                    .is_some_and(|o| o.zone == crate::zones::Zone::Graveyard) =>
                        {
                            Some((Departure::Matching(f, None), &died))
                        }
                        Trigger::DiesWithCounters { what, test } => {
                            Some((Departure::Matching(what, Some(test)), &died))
                        }
                        Trigger::ChosenCreatureLeaves => Some((Departure::ChosenCreature, &left)),
                        Trigger::Leaves(f) => Some((Departure::Matching(f, None), &left)),
                        _ => None,
                    })
                {
                    for d in gone {
                        if seen.contains(d) || prevented(d) {
                            continue;
                        }
                        let l = &lki[d];
                        let mut causer = None;
                        let hit = match filter {
                            Departure::OpponentDestroysNoncreature => {
                                causer = departures.destroyed_by.get(d).copied();
                                l.controller == src.controller
                                    && !l.chars.is(card_model::CardType::Creature)
                                    && causer.is_some_and(|player| player != src.controller)
                            }
                            Departure::ChosenCreature => {
                                let links = lki
                                    .get(&src.id)
                                    .map(|l| &l.linked_choices)
                                    .or_else(|| st.objects.get(&src.id).map(|o| &o.linked_choices));
                                links.is_some_and(|links| {
                                    links.iter().any(|link| {
                                        link.matches(
                                            st.catalog.printed_ability(ability),
                                            crate::objects::LinkedValue::Permanent(*d),
                                        )
                                    })
                                })
                            }
                            // CR 400.3. A stolen permanent still moves
                            // to its owner's graveyard. The type and
                            // controller at departure do not matter.
                            Departure::RememberedToYourGraveyard => {
                                l.owner == src.controller && src.remembered.contains(d)
                            }
                            Departure::GoadedCombatant => {
                                l.goaded_in_combat && l.chars.is(card_model::CardType::Creature)
                            }
                            Departure::Matching(filter @ ObjFilter::Matching(sel), None)
                                if filter.enchanted_player_controls() =>
                            {
                                let enchanted = lki.get(&src.id).map_or_else(
                                    || st.objects.get(&src.id).and_then(|o| o.attached_player),
                                    |aura| aura.chars.attached_player,
                                );
                                crate::layers::matches_enchanted_controller(
                                    sel,
                                    &l.chars,
                                    lki_facts(st, *d, l),
                                    src.id,
                                    src.controller,
                                    enchanted,
                                )
                            }
                            Departure::Matching(f, counters) => {
                                // D-160, CR 603.4, 704.8. Even counters
                                // canceled in this batch were present then.
                                counters.is_none_or(|test| test.holds_on(&l.chars.counters))
                                    && filter_hit(
                                        f,
                                        *d,
                                        &l.chars,
                                        lki_facts(st, *d, l),
                                        src.id,
                                        src.controller,
                                        src.host,
                                        &src.chosen,
                                        &src.remembered,
                                    )
                            }
                        };
                        if hit {
                            // CR 713.8c, 731.3c. One death and one choice
                            // even when several cards can be returned.
                            let remembered =
                                if ability.granted && *a == AbilityDef::token_exile_return() {
                                    // CR 607.1d. A later copy of this
                                    // token has the same text but no link.
                                    let link = crate::objects::LinkedChoice {
                                        ability: st.catalog.printed_ability(ability),
                                        value: crate::objects::LinkedValue::Permanent(*d),
                                    };
                                    st.zones
                                        .exile
                                        .iter()
                                        .copied()
                                        .filter(|&id| st.object(id).linked_choices.contains(&link))
                                        .collect()
                                } else if a.returns_death_components()
                                    || a.puts_death_components_in_library()
                                    || a.targets_lesser_graveyard_creature()
                                    || a.targets_by_dying_power()
                                    || a.tracks_cards_for_death_exile()
                                {
                                    events
                                        .iter()
                                        .filter_map(|event| match event {
                                            Event::MeldSeparated {
                                                old,
                                                new,
                                                to: crate::zones::Zone::Graveyard,
                                                ..
                                            }
                                            | Event::MergedSeparated {
                                                old,
                                                new,
                                                to: crate::zones::Zone::Graveyard,
                                                ..
                                            } if old == d => Some(*new),
                                            _ => None,
                                        })
                                        .collect()
                                } else {
                                    src.remembered.clone()
                                };
                            found.push(PendingTrigger {
                                token_group: Vec::new(),
                                remembered,
                                controller: src.controller,
                                source: src.id,
                                source_card: src.card,
                                ability,
                                source_lki: src.lki.clone(),
                                subject: Some(*d),
                                subject_lki: Some(l.chars.clone()),
                                facts: EventFacts {
                                    moved: became.get(d).copied(),
                                    player: causer.or_else(|| {
                                        (a.departed_owner_loses_game()
                                            || a.departed_owner_shuffles()
                                            || a.departed_owner_draws()
                                            || a.departed_owner_creates_tokens()
                                            || a.departed_owner_loses_life())
                                        .then_some(l.owner)
                                    }),
                                    departed_attacking: l.attacking,
                                    ..EventFacts::default()
                                },
                            });
                            seen.push(*d);
                            conds.push(intervening_if.clone());
                            // Leaving for a graveyard is dying (CR 700.4).
                            causes.push(Cause::ZoneChange {
                                entered: Vec::new(),
                                left: alloc::vec![(*d, died.contains(d))],
                                looks_back: true,
                            });
                        }
                    }
                }
            }
        }
        for id in fired {
            crate::actions::execute(st, crate::actions::GameAction::RemoveDelayed { id });
        }
    }
    detect_changes_zone(
        st,
        events,
        departures,
        &entry_limits,
        &mut found,
        &mut conds,
        &mut causes,
    );
    for (t, chapter) in chapters(st, events, &entered) {
        found.push(t);
        conds.push(None);
        causes.push(Cause::Chapter(chapter));
    }
    queue_caused(st, found, conds, causes, lki, departures.before.as_deref());
}

/// A permanent that left the battlefield in this batch, as a trigger source that looks back
/// (CR 603.10a): its abilities as it last existed.
fn left_source<'a>(st: &'a GameState, id: ObjectId, l: &Lki) -> Source<'a> {
    Source {
        watched_player: None,
        id,
        card: l.card,
        controller: l.controller,
        abilities: l
            .chars
            .abilities
            .iter()
            .map(|&a| (a, st.catalog.ability(a)))
            .collect(),
        lki: Some(l.chars.clone()),
        // CR 603.10a (2026-11-06): a host can leave in the same batch.
        host: l.chars.attached_to,
        chosen: l.chosen.clone(),
        remembered: Vec::new(),
    }
}

/// What a selector asks of an object as it last existed (`l`).
fn lki_facts(st: &GameState, id: ObjectId, l: &Lki) -> Facts {
    Facts {
        id,
        controller: l.controller,
        owner: l.owner,
        is_token: l.is_token,
        tapped: l.tapped,
        attacking: l.attacking,
        blocking: l.blocking,
        arrival: crate::layers::Arrival::of(st, l.arrived),
    }
}

/// An object as it is now, wherever it is.
fn live(st: &GameState, id: ObjectId) -> Option<(Characteristics, Facts)> {
    let o = st.objects.get(&id)?;
    let c = chars(st, id);
    let (attacking, blocking) = crate::layers::combat_role(st, id);
    let facts = Facts {
        id,
        controller: c.controller,
        owner: o.owner,
        is_token: o.is_token,
        tapped: o.tapped,
        attacking,
        blocking,
        arrival: crate::layers::Arrival::of(st, o.arrived),
    };
    Some((c, facts))
}

/// One object one event moved (CR 603.6): a zone change, or a token created (it comes from
/// no zone).
struct Moved {
    old: Option<ObjectId>,
    new: ObjectId,
    from: Option<crate::zones::Zone>,
    to: crate::zones::Zone,
    /// Check the permanent before leaving, even for an arrival
    /// trigger that checks the card after the move.
    creature_died: bool,
}

/// Is `zone` one of `zones` (empty: any zone)? A created token comes from no zone: only
/// "anywhere" includes it.
fn zone_in(zones: &[card_model::AffectZone], zone: Option<crate::zones::Zone>) -> bool {
    zones.is_empty() || zone.is_some_and(|z| zones.contains(&z.affect()))
}

/// CR 713.8c, 731.3c. Components additional to the main
/// zone change, each identified in its first public destination.
fn separated_cards(events: &[Event], departing: ObjectId) -> Vec<ObjectId> {
    use crate::zones::Zone;
    events
        .iter()
        .filter_map(|event| match event {
            Event::MeldSeparated {
                old,
                new,
                to: Zone::Graveyard | Zone::Exile,
                ..
            }
            | Event::MergedSeparated {
                old,
                new,
                to: Zone::Graveyard | Zone::Exile,
                ..
            } if *old == departing => Some(*new),
            _ => None,
        })
        .collect()
}

/// D-112: `Trigger::ChangesZone` — zone-change triggers by their zones, for the objects
/// this batch moved. A trigger that looks back (CR 603.10a: leaving the battlefield) judges
/// each object as it last existed and is watched also by what left in this event; any other
/// judges it where it went, and is watched by what exists now (603.6a: the newcomers too).
/// "One or more" triggers once for the event however many objects matched (CR 603.2c); an
/// ability with several such events triggers once for each object (or once, for "one or
/// more") even if several of them match it (603.2c: one event, one trigger).
fn detect_changes_zone(
    st: &mut GameState,
    events: &[Event],
    departures: &Departures,
    entry_limits: &[(PlayerId, card_model::EntryTriggerLimit)],
    found: &mut Vec<PendingTrigger>,
    conds: &mut Vec<Option<Condition>>,
    causes: &mut Vec<Cause>,
) {
    use crate::zones::Zone;
    let lki = &departures.battlefield;
    let graveyard = &departures.graveyard;
    let creature_died = |id: &ObjectId, to: &Zone| {
        *to == Zone::Graveyard
            && lki
                .get(id)
                .is_some_and(|l| l.chars.is(card_model::CardType::Creature))
    };
    let moved: Vec<Moved> = events
        .iter()
        .filter_map(|e| match e {
            // CR 400.8. The object identity changed in exile, but
            // the card did not move from one zone to another.
            Event::ZoneChange {
                from: Zone::Exile,
                to: Zone::Exile,
                ..
            } => None,
            Event::ZoneChange {
                old, new, from, to, ..
            } => Some(Moved {
                old: Some(*old),
                new: *new,
                from: Some(*from),
                to: *to,
                creature_died: creature_died(old, to),
            }),
            Event::MeldSeparated { old, new, to, .. }
            | Event::MergedSeparated { old, new, to, .. } => Some(Moved {
                old: None,
                new: *new,
                from: Some(Zone::Battlefield),
                to: *to,
                creature_died: creature_died(old, to),
            }),
            Event::TokenCreated { object, .. } => Some(Moved {
                creature_died: false,
                old: None,
                new: *object,
                from: None,
                to: Zone::Battlefield,
            }),
            _ => None,
        })
        .collect();
    if moved.is_empty() {
        return;
    }
    // CR 603.6c. Graveyard arrivals from anywhere do not look
    // back. Check the prohibition again after the move.
    let mut sources = battlefield_sources(st);
    let suppress_now = moved.iter().any(|m| m.creature_died)
        && sources.iter().any(|src| {
            src.abilities
                .iter()
                .any(|(_, a)| matches!(a, AbilityDef::SuppressCreatureDeathTriggers))
        });
    if !st.zones.exile.is_empty() && moved.iter().any(|m| m.to == Zone::Graveyard) {
        sources.extend(card_zone_sources(st, Zone::Exile, |t| {
            matches!(
                t,
                Trigger::WhileSuspended(card_model::SuspendedEvent::OpponentGraveyardMayRemove)
            )
        }));
    }
    // D-588. CR 603.6c. A card put in a graveyard from
    // anywhere can itself have this ability. Check just that
    // ability on the new object. Its old controller is immaterial.
    for m in moved.iter().filter(|m| m.to == Zone::Graveyard) {
        let id = m.new;
        let Some(o) = st.objects.get(&id) else {
            continue;
        };
        let watches = |a: &AbilityDef| matches!(a, AbilityDef::Triggered { when, .. } if when.own_graveyard_entry());
        if !st.in_game(o.owner) || !st.card_def(id).abilities.iter().any(watches) {
            continue;
        }
        sources.push(Source {
            watched_player: None,
            id,
            card: st.face_card(id),
            controller: o.owner,
            abilities: abilities(st, id)
                .into_iter()
                .filter(|(_, a)| watches(a))
                .collect(),
            lki: None,
            host: None,
            chosen: Vec::new(),
            remembered: Vec::new(),
        });
    }
    let now = sources.len();
    for (&id, l) in lki {
        sources.push(left_source(st, id, l));
    }
    // D-299. A single-use delayed trigger about exactly one land
    // sees its last battlefield characteristics, just like the
    // leaving sources above. Retire it even on a bounce. Nothing can
    // cause that incarnation to leave the battlefield again (400.7).
    let mut expired = Vec::new();
    for d in &st.delayed {
        if !d.every_time
            && let [id] = d.objects.as_slice()
            && moved
                .iter()
                .any(|m| m.old == Some(*id) && m.from == Some(Zone::Battlefield))
            && matches!(st.catalog.ability(d.ability), AbilityDef::Triggered { when, .. }
                if when.watches_departure())
        {
            if d.from_turn <= st.turn.turn_number
                && d.until_turn.is_none_or(|t| st.turn.turn_number <= t)
                && st.in_game(d.controller)
            {
                sources.push(delayed_source(st, d));
            }
            expired.push(d.id);
        }
    }
    // What this event put onto the battlefield didn't exist just before it: it doesn't see
    // what looks back (CR 603.10: "the existence of those abilities … immediately prior").
    let newcomers: Vec<ObjectId> = moved
        .iter()
        .filter(|m| m.to == Zone::Battlefield)
        .map(|m| m.new)
        .collect();
    for (i, src) in sources.iter().enumerate() {
        let gone = i >= now;
        let newcomer = !gone && newcomers.contains(&src.id);
        for &(ability, a) in &src.abilities {
            let AbilityDef::Triggered {
                when,
                intervening_if,
                ..
            } = a
            else {
                continue;
            };
            // The objects it triggers for, one by one; and those of its "one or more" events.
            // (Each object with whether the event that matched it looks back.)
            let mut each: Vec<(usize, bool)> = Vec::new();
            let mut batch: Vec<usize> = Vec::new();
            let mut batch_looks_back = false;
            for t in
                when.events_at(|time| crate::players::within_restriction(st, src.controller, time))
            {
                use card_model::AffectZone as Z;
                let (from, to, what, one_or_more) = match t {
                    Trigger::ChangesZone {
                        from,
                        to,
                        what,
                        one_or_more,
                    } => (from.as_slice(), to.as_slice(), what, one_or_more),
                    Trigger::WhileSuspended(
                        card_model::SuspendedEvent::OpponentGraveyardMayRemove,
                    ) => {
                        // CR 603.6c. Count actual cards after the move,
                        // including several arriving together.
                        if !gone && suspend_condition(st, src.id, false) {
                            for (k, m) in moved.iter().enumerate() {
                                if m.to == Zone::Graveyard
                                    && !(suppress_now && m.creature_died)
                                    && st.objects.get(&m.new).is_some_and(|o| {
                                        o.owner != src.controller && crate::copy::is_card(o)
                                    })
                                {
                                    each.push((k, false));
                                }
                            }
                        }
                        continue;
                    }
                    Trigger::FirstGraveyardLand => {
                        // CR 603.6c. Check after the event. The stored
                        // object identifies the first qualifying batch.
                        if !gone
                            && let Some(id) =
                                st.player(src.controller).first_graveyard_land_this_turn
                            && moved.iter().any(|m| m.new == id)
                            && let Some(k) = moved.iter().position(|m| {
                                // A second land in the same first batch
                                // may still be a permitted cause.
                                if !suppress_now {
                                    return m.new == id;
                                }
                                !m.creature_died
                                    && m.to == Zone::Graveyard
                                    && st.objects.get(&m.new).is_some_and(|o| {
                                        o.owner == src.controller
                                            && crate::copy::is_card(o)
                                            && chars(st, m.new).is(card_model::CardType::Land)
                                    })
                            })
                            && !batch.contains(&k)
                        {
                            batch.push(k);
                        }
                        continue;
                    }
                    Trigger::EntersExceptFrom { what, .. } => {
                        (&[][..], &[Z::Battlefield][..], what, &false)
                    }
                    // CR 603.6c, 603.10. This checks the destination
                    // and the counters after the simultaneous event.
                    Trigger::GraveyardGroupWhileCounters {
                        what,
                        kind,
                        at_least,
                    } if st.objects.get(&src.id).is_some_and(|o| {
                        o.zone == Zone::Battlefield && o.counters_of(*kind) >= at_least.get()
                    }) =>
                    {
                        (&[][..], &[Z::Graveyard][..], what, &true)
                    }
                    Trigger::GraveyardEntryGroup(what)
                    | Trigger::UnplayedLandGroup(what)
                    | Trigger::NoManaEntryGroup(what) => {
                        (&[][..], &[Z::Battlefield][..], what, &true)
                    }
                    Trigger::LeavesWithoutDying { what, one_or_more } => (
                        &[Z::Battlefield][..],
                        &[Z::Exile, Z::Hand, Z::Library, Z::Command][..],
                        what,
                        one_or_more,
                    ),
                    _ => continue,
                };
                let back = Trigger::looks_back(from, to);
                // What left in this event sees only what looks back to before it; what
                // arrived with it, only what is judged after it.
                if (gone && !back) || (newcomer && back) {
                    continue;
                }
                let prevent_death = if back {
                    departures.suppress_deaths
                } else {
                    suppress_now && !t.own_graveyard_entry()
                };
                for (k, m) in moved.iter().enumerate() {
                    if !zone_in(from, m.from) || !zone_in(to, Some(m.to)) {
                        continue;
                    }
                    // CR 603.6a. A new token has no prior zone, so
                    // complementing a positive list would exclude it.
                    if let Trigger::EntersExceptFrom { excluded, .. } = t
                        && m.from.is_some_and(|z| excluded.contains(&z.affect()))
                    {
                        continue;
                    }
                    // D-607. CR 305.4. Check the actual entry
                    // event, independent of the land's prior zone.
                    if matches!(t, Trigger::UnplayedLandGroup(_))
                        && events
                            .iter()
                            .any(|e| matches!(e,Event::LandPlayed{land,..} if *land==m.new))
                    {
                        continue;
                    }
                    if m.creature_died && prevent_death {
                        continue;
                    }
                    if m.to == Zone::Battlefield
                        && st.still_there(m.new)
                        && entry_prevented(st, entry_limits, src, ability, m.new)
                    {
                        continue;
                    }
                    let seen = if back {
                        // As it last existed where it was: a permanent (D-026) or a card in
                        // a graveyard (CR 603.10a).
                        let was = if m.from == Some(Zone::Battlefield) {
                            lki
                        } else {
                            graveyard
                        };
                        m.old.and_then(|old| {
                            was.get(&old)
                                .map(|l| (old, l.chars.clone(), lki_facts(st, old, l)))
                        })
                    } else {
                        live(st, m.new).map(|(c, f)| (m.new, c, f))
                    };
                    let Some((id, c, facts)) = seen else {
                        continue;
                    };
                    // A copied spell in a graveyard is not a card.
                    if (t.your_graveyard_permanent()
                        || t.graveyard_card_from_anywhere()
                        || matches!(t, Trigger::GraveyardGroupWhileCounters { .. }))
                        && !crate::copy::is_card(st.object(id))
                    {
                        continue;
                    }
                    // D-1109. Keep only the eligible subset of a mixed
                    // event. A spell normally enters from the stack.
                    if matches!(t, Trigger::GraveyardEntryGroup(_))
                        && m.from != Some(Zone::Graveyard)
                        && facts.arrival.cast.is_none_or(|c| c.from != Zone::Graveyard)
                    {
                        continue;
                    }
                    if !filter_hit(
                        what,
                        id,
                        &c,
                        facts,
                        src.id,
                        src.controller,
                        src.host,
                        &src.chosen,
                        &src.remembered,
                    ) {
                        continue;
                    }
                    if *one_or_more {
                        batch_looks_back |= back;
                        if !batch.contains(&k) {
                            batch.push(k);
                        }
                    } else if !each.iter().any(|(x, _)| *x == k) {
                        each.push((k, back));
                    }
                }
            }
            // D-1134. CR 400.7d, 603.4. Inspect the entire group
            // after filtering. A spell cast for zero paid mana
            // qualifies alongside permanents that were not cast.
            if matches!(when, Trigger::NoManaEntryGroup(_))
                && batch
                    .iter()
                    .any(|&k| !st.object(moved[k].new).spent_to_cast.is_empty())
            {
                continue;
            }
            let cause_of = |ks: &[usize], looks_back| {
                let left = ks
                    .iter()
                    .filter(|&&k| moved[k].from == Some(Zone::Battlefield))
                    .filter_map(|&k| Some((moved[k].old?, moved[k].to == Zone::Graveyard)))
                    .collect();
                let entered: Vec<ObjectId> = ks
                    .iter()
                    .filter(|&&k| moved[k].to == Zone::Battlefield)
                    .map(|&k| moved[k].new)
                    .collect();
                Cause::ZoneChange {
                    entered,
                    left,
                    looks_back,
                }
            };
            let pending = |subject: Option<ObjectId>,
                           subject_lki: Option<Characteristics>,
                           facts: EventFacts| PendingTrigger {
                token_group: Vec::new(),
                remembered: src.remembered.clone(),
                controller: src.controller,
                source: src.id,
                source_card: src.card,
                ability,
                source_lki: src.lki.clone(),
                subject,
                subject_lki,
                facts,
            };
            for &(k, back) in &each {
                let m = &moved[k];
                let was = |old: &ObjectId| lki.get(old).or_else(|| graveyard.get(old));
                let back = m.old.filter(|old| back && was(old).is_some());
                let mut trigger = match back {
                    // "It" is the object that left, as it last existed; "that card" what it
                    // became (CR 400.7e).
                    Some(old) => pending(
                        Some(old),
                        was(&old).map(|l| l.chars.clone()),
                        EventFacts {
                            moved: Some(m.new),
                            ..EventFacts::default()
                        },
                    ),
                    // D-454. "That player" keeps the owner of the card
                    // put into a graveyard even if it leaves in response.
                    None => {
                        // CR 603.6c, 608.2h. Snapshot just a copy trigger's
                        // new graveyard card. Copiable values in this zone
                        // are fixed for the lifetime of the new object.
                        let model = a.copies_graveyard_card().then(|| {
                            let mut c = chars(st, m.new);
                            c.copiable =
                                Some(alloc::boxed::Box::new(crate::copy::values(st, m.new)));
                            c
                        });
                        let moved = (model.is_some()
                            || when.your_graveyard_permanent()
                            || a.returns_graveyard_card()
                            || a.delays_sacrifice_or_arrival())
                        .then_some(m.new);
                        pending(
                            Some(m.new),
                            model,
                            EventFacts {
                                moved,
                                player: (m.to == Zone::Graveyard).then(|| st.object(m.new).owner),
                                ..EventFacts::default()
                            },
                        )
                    }
                };
                // CR 713.8c, 731.3c. One trigger, even when the
                // departing permanent left multiple cards behind.
                if let Some(departing) = back
                    && a.returns_departure_to_hand()
                {
                    trigger.remembered = separated_cards(events, departing);
                }
                found.push(trigger);
                conds.push(intervening_if.clone());
                causes.push(cause_of(&[k], back.is_some()));
            }
            if !batch.is_empty() {
                // "That many": how many objects the event moved that match.
                let mut trigger = pending(
                    None,
                    None,
                    EventFacts {
                        amount: batch.len() as u32,
                        // CR 603.10a, 107.1b. Use only the creatures
                        // matching this event. Add signed values before
                        // flooring the final result.
                        dying_group_power: when.grouped_creature_deaths().then(|| {
                            crate::layers::nonnegative_total(
                                batch
                                    .iter()
                                    .filter_map(|&k| lki.get(&moved[k].old?)?.chars.power),
                            )
                        }),
                        ..EventFacts::default()
                    },
                );
                if a.drains_for_library_group() {
                    trigger.remembered = batch.iter().map(|&k| moved[k].new).collect();
                    trigger.facts.departed_graveyard_types = Some(GraveyardTypes::default());
                }
                // D-595. "Those cards" are the new objects in
                // the graveyard, after all replacements. The
                // normal remembered-card lookup drops any that
                // leave again (CR 603.6).
                if let AbilityDef::Triggered {
                    when:
                        Trigger::ChangesZone {
                            from,
                            to,
                            one_or_more: true,
                            ..
                        },
                    body: card_model::Body::Effect(card_model::Mode { effect, .. }),
                    ..
                } = a
                    && from == &[card_model::AffectZone::Library]
                    && to == &[card_model::AffectZone::Graveyard]
                    && match effect {
                        card_model::Effect::PutInto {
                            what: card_model::ObjRef::Noted,
                            ..
                        } => true,
                        card_model::Effect::ChooseCards {
                            from: card_model::CardZone::Graveyard,
                            cards,
                            ..
                        } => matches!(cards.as_slice(), [s] if s.noted == Some(true)),
                        _ => false,
                    }
                {
                    trigger.remembered = batch.iter().map(|&k| moved[k].new).collect();
                }
                if matches!(
                    a,
                    AbilityDef::Triggered {
                        body: card_model::Body::Effect(card_model::Mode {
                            effect: card_model::Effect::CopyPermanent {
                                what: card_model::CopyWhat::EnteringTokens
                                    | card_model::CopyWhat::OneEntrant,
                                ..
                            },
                            ..
                        }),
                        ..
                    }
                ) {
                    trigger.token_group = batch
                        .iter()
                        .map(|&k| TokenToCopy {
                            object: moved[k].new,
                            last: None,
                        })
                        .collect();
                }
                found.push(trigger);
                conds.push(intervening_if.clone());
                causes.push(cause_of(&batch, batch_looks_back));
            }
        }
    }
    for id in expired {
        crate::actions::execute(st, crate::actions::GameAction::RemoveDelayed { id });
    }
}

/// CR 603.10f. Losses look back before the batch, including
/// a source owned by a losing player but controlled by a survivor.
pub(crate) fn before_losses(st: &GameState, losing: &[PlayerId]) -> Vec<Occurrence> {
    if losing.is_empty() {
        return Vec::new();
    }
    find_by_ability(st, battlefield_sources(st), |st, src, ability, t| {
        if !matches!(t, Trigger::ChosenOpponentLoses | Trigger::PlayerLoses(_))
            || losing.contains(&src.controller)
        {
            return Vec::new();
        }
        losing
            .iter()
            .copied()
            .filter(|&player| match t {
                Trigger::PlayerLoses(card_model::LosingPlayer::Any) => true,
                Trigger::PlayerLoses(card_model::LosingPlayer::Opponent) => {
                    player != src.controller
                }
                // CR 603.4, 608.2i. Historical and immutable once
                // this defender has left the game.
                Trigger::PlayerLoses(card_model::LosingPlayer::AttackedBy(kind)) => st
                    .player(src.controller)
                    .attacked_with_types
                    .get(&player)
                    .is_some_and(|types| types.as_ref().is_none_or(|types| types.contains(kind))),
                Trigger::PlayerLoses(card_model::LosingPlayer::Enchanted) => {
                    st.object(src.id).attached_player == Some(player)
                }
                Trigger::ChosenOpponentLoses => {
                    st.object(src.id).linked_choices.iter().any(|link| {
                        link.matches(
                            st.catalog.printed_ability(ability),
                            crate::objects::LinkedValue::Opponent(player),
                        )
                    })
                }
                _ => false,
            })
            .map(|player| {
                (
                    None,
                    EventFacts {
                        player: Some(player),
                        ..EventFacts::default()
                    },
                    None,
                )
            })
            .collect()
    })
}

pub(crate) fn after_losses(st: &mut GameState, occurrences: Vec<Occurrence>) {
    let (found, conds) = occurrences.into_iter().unzip();
    queue_matching(st, found, conds);
}

/// D-598. CR 603.6c. A phased-in permanent leaves
/// without dying when its owner leaves the game. Capture
/// control and abilities before the player objects are removed.
pub(crate) fn leaving_with_player(st: &mut GameState, objects: &[ObjectId]) {
    if objects.is_empty() {
        return;
    }
    detect_unattached(st, |id, host| {
        objects.contains(&id) || objects.contains(&host)
    });
    let lki = BTreeMap::new();
    let (found, conds) = find_by_ability(st, battlefield_sources(st), |st, src, ability, t| {
        if matches!(t, Trigger::ChosenCreatureLeaves) {
            return objects
                .iter()
                .copied()
                .filter(|&id| {
                    st.object(id).zone == crate::zones::Zone::Battlefield
                        && st.object(src.id).linked_choices.iter().any(|link| {
                            link.matches(
                                st.catalog.printed_ability(ability),
                                crate::objects::LinkedValue::Permanent(id),
                            )
                        })
                })
                .map(|id| {
                    (
                        Some(id),
                        EventFacts::default(),
                        Some(crate::copy::snapshot(st, id)),
                    )
                })
                .collect();
        }
        let Trigger::LeavesWithoutDying { what, one_or_more } = t else {
            return Vec::new();
        };
        let matches = objects.iter().copied().filter(|id| {
            st.objects
                .get(id)
                .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield)
                && object_hit(st, &lki, what, *id, src)
        });
        if *one_or_more {
            let amount = matches.count() as u32;
            if amount == 0 {
                return Vec::new();
            }
            vec![(
                None,
                EventFacts {
                    amount,
                    ..EventFacts::default()
                },
                None,
            )]
        } else {
            matches
                .map(|id| {
                    (
                        Some(id),
                        EventFacts::default(),
                        Some(crate::copy::snapshot(st, id)),
                    )
                })
                .collect()
        }
    })
    .into_iter()
    .unzip();
    queue_matching(st, found, conds);
}

/// D-112: a card that left a graveyard by being cast (CR 601.2a moves it to the stack; casting
/// is no replaceable event, so no `Apply` batch performs it — like "becomes tapped", D-080):
/// "whenever a creature card leaves your graveyard" looks back at it as it was there (CR
/// 603.10a). `was`: the card as it was in the graveyard; `events`: what the move emitted.
pub(crate) fn detect_left_graveyard(st: &mut GameState, was: (ObjectId, Lki), events: &[Event]) {
    let graveyard: BTreeMap<ObjectId, Lki> = [was].into_iter().collect();
    let (mut found, mut conds, mut causes) = (Vec::new(), Vec::new(), Vec::new());
    detect_changes_zone(
        st,
        events,
        &Departures {
            graveyard,
            ..Departures::default()
        },
        &[],
        &mut found,
        &mut conds,
        &mut causes,
    );
    queue_caused(st, found, conds, causes, &BTreeMap::new(), None);
}

/// CR 715.2b: chapter abilities of permanents lore counters were put on in this batch —
/// by an effect or a cost, or as the permanent entered (CR 122.6) — whose chapter number
/// the count passed from below.
fn chapters(st: &GameState, events: &[Event], entered: &[ObjectId]) -> Vec<(PendingTrigger, u32)> {
    let lore = card_model::CounterKind::LORE;
    // (Lore counters put on, taken off) in the batch, for each permanent.
    let mut moved: BTreeMap<ObjectId, (u32, u32)> = BTreeMap::new();
    for e in events {
        match e {
            Event::CountersPut { object, kind, n } if *kind == lore => {
                moved.entry(*object).or_default().0 += n
            }
            Event::CountersRemoved { object, kind, n } if *kind == lore => {
                moved.entry(*object).or_default().1 += n
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for &id in &st.zones.battlefield {
        let now = st.object(id).counters_of(lore);
        let before = if entered.contains(&id) {
            0
        } else {
            match moved.get(&id) {
                Some(&(put, removed)) if put > 0 => (now + removed).saturating_sub(put),
                _ => continue,
            }
        };
        if now <= before {
            continue;
        }
        let controller = crate::layers::controller_of(st, id);
        let abilities = abilities(st, id);
        // CR 702.155a. Check every batch on the entry turn, using
        // the actual total after replacement effects.
        let exact = st.object(id).arrived.turn == st.turn.turn_number
            && abilities.iter().any(|(_, a)| a.is_read_ahead());
        for (ability, a) in abilities {
            if let Some(n) = crate::sagas::chapter_of(a)
                && before < n
                && n <= now
                && (!exact || n == now)
            {
                out.push((
                    PendingTrigger {
                        token_group: Vec::new(),
                        controller,
                        source: id,
                        source_card: st.face_card(id),
                        ability,
                        source_lki: None,
                        subject: Some(id),
                        subject_lki: None,
                        facts: EventFacts::default(),
                        remembered: Vec::new(),
                    },
                    n,
                ));
            }
        }
    }
    out
}

/// CR 603.2c, 702.62a. Each removed counter is an occurrence.
/// Only one of them can be the last. These triggers are independent
/// of suspend and survive casting the card before they resolve.
pub(crate) fn detect_exile_time_removal(
    st: &mut GameState,
    card: ObjectId,
    n: u32,
    last_time: bool,
) {
    if st.object(card).face_down.is_some() {
        return;
    }
    let triggers: Vec<_> = abilities(st, card)
        .into_iter()
        .filter_map(|(id, a)| {
            let AbilityDef::Triggered {
                when: Trigger::TimeRemovedInExile { last },
                ..
            } = a
            else {
                return None;
            };
            Some((id, if *last { u32::from(last_time) } else { n }))
        })
        .collect();
    for (id, count) in triggers {
        for _ in 0..count {
            queue_card_trigger(st, card, id);
        }
    }
}

/// CR 702.170a. Only this card's own abilities in exile.
pub(crate) fn detect_plotted(st: &mut GameState, card: ObjectId) {
    let triggers: Vec<_> = abilities(st, card)
        .into_iter()
        .filter_map(|(id, a)| {
            matches!(
                a,
                AbilityDef::Triggered {
                    when: Trigger::BecomesPlotted,
                    ..
                }
            )
            .then_some(id)
        })
        .collect();
    for id in triggers {
        queue_card_trigger(st, card, id);
    }
}

/// CR 603.3a, 702.35a, 702.94a, 702.170a. These triggers on
/// cards in hand or exile belong to their owner.
pub(crate) fn queue_card_trigger(st: &mut GameState, card: ObjectId, ability: AbilityId) {
    let controller = st.object(card).owner;
    let trigger = PendingTrigger {
        token_group: Vec::new(),
        source: card,
        source_card: st.face_card(card),
        controller,
        ability,
        source_lki: None,
        subject: None,
        subject_lki: None,
        facts: EventFacts::default(),
        remembered: Vec::new(),
    };
    queue_matching(st, vec![trigger], vec![None]);
}

/// D-1743. Check the card in the resulting zone after all moves.
pub(crate) fn detect_opposing_discard(st: &mut GameState, card: ObjectId, by: PlayerId) {
    let controller = st.object(card).owner;
    let mut found = Vec::new();
    let mut conds = Vec::new();
    for (ability, def) in abilities(st, card) {
        if let AbilityDef::Triggered {
            when: Trigger::DiscardedByOpponent,
            intervening_if,
            ..
        } = def
        {
            found.push(PendingTrigger {
                token_group: Vec::new(),
                source: card,
                source_card: st.face_card(card),
                controller,
                ability,
                source_lki: None,
                subject: None,
                subject_lki: None,
                facts: EventFacts {
                    player: Some(by),
                    ..Default::default()
                },
                remembered: Vec::new(),
            });
            conds.push(intervening_if.clone());
        }
    }
    if !found.is_empty() {
        queue_matching(st, found, conds);
    }
}

/// CR 702.62a. Suspend on a printed card includes the hand action.
/// A grant in exile consists of just the two triggered abilities.
fn suspend_ability(printed: AbilityId, a: &AbilityDef, last: bool) -> Option<AbilityId> {
    match a {
        AbilityDef::Suspend {
            upkeep, last: play, ..
        } => Some(AbilityId::granted(
            printed.card,
            if last { *play } else { *upkeep },
        )),
        AbilityDef::Triggered {
            when: Trigger::Suspend { last: play },
            ..
        } if printed.card == card_model::CardDefId::SUSPEND && last == *play => Some(printed),
        _ => None,
    }
}

pub(crate) fn has_suspend(st: &GameState, id: ObjectId) -> bool {
    abilities(st, id)
        .into_iter()
        .any(|(ability, a)| suspend_ability(ability, a, false).is_some())
}

/// CR 702.62a–b, 603.4. The upkeep trigger checks all three parts
/// of "suspended". The play trigger only rechecks that same exile object.
pub(crate) fn suspend_condition(st: &GameState, id: ObjectId, last: bool) -> bool {
    st.objects.get(&id).is_some_and(|o| {
        o.zone == crate::zones::Zone::Exile
            && (last
                || (o
                    .counters
                    .get(&card_model::CounterKind::TIME)
                    .copied()
                    .unwrap_or_default()
                    > 0
                    && has_suspend(st, id)))
    })
}

/// CR 702.62a. Ordinary triggers of a card in exile, controlled by
/// its owner (CR 603.3a). Last-counter removal may occur at any time.
pub(crate) fn detect_suspend(st: &mut GameState, id: ObjectId, last: bool) {
    if !suspend_condition(st, id, last) {
        return;
    }
    let controller = st.object(id).owner;
    let found = abilities(st, id)
        .into_iter()
        .filter_map(|(printed, a)| {
            let ability = suspend_ability(printed, a, last)?;
            Some(PendingTrigger {
                token_group: Vec::new(),
                controller,
                source: id,
                source_card: st.face_card(id),
                ability,
                source_lki: None,
                subject: None,
                subject_lki: None,
                facts: EventFacts::default(),
                remembered: Vec::new(),
            })
        })
        .collect::<Vec<_>>();
    let conditions = vec![None; found.len()];
    queue_matching(st, found, conditions);
}

/// D-612. CR 603.8. Check state between instructions, including
/// while a spell is resolving. A trigger can be waiting, in APNAP
/// ordering, or on the stack. Continue to suppress it throughout.
pub(crate) fn detect_state(st: &mut GameState) {
    use crate::{frames::Frame, stack::StackKind};
    // Avoid computing the layered battlefield between instructions in
    // games whose catalog cannot supply this kind of triggered ability.
    if !*st.has_state_triggers.get_or_init(|| {
        st.catalog.defs.iter().any(|d| {
            d.abilities.iter().chain(&d.granted).any(|a| {
                matches!(
                    a,
                    AbilityDef::Triggered {
                        when: Trigger::NoCounters(_)
                            | Trigger::CounterThreshold { .. }
                            | Trigger::ControlsNone(_)
                            | Trigger::ControlThreshold { .. },
                        ..
                    }
                )
            })
        })
    }) {
        return;
    }
    let view = crate::layers::view(st);
    for i in 0..st.zones.battlefield.len() {
        let id = st.zones.battlefield[i];
        let c = &view[&id];
        for &ability in &c.abilities {
            let AbilityDef::Triggered { when, .. } = st.catalog.ability(ability) else {
                continue;
            };
            let holds = match when {
                Trigger::NoCounters(kind) => st.object(id).counters_of(*kind) == 0,
                Trigger::ControlsNone(what) => {
                    crate::layers::permanents_matching(st, &view, what, id, c.controller)
                        .next()
                        .is_none()
                }
                Trigger::ControlThreshold { what, at_least } => {
                    crate::layers::permanents_matching(st, &view, what, id, c.controller)
                        .take(*at_least as usize)
                        .count()
                        == *at_least as usize
                }
                Trigger::CounterThreshold { kind, at_least } => {
                    st.object(id).counters_of(*kind) >= *at_least
                }
                _ => continue,
            };
            let same = |t: &PendingTrigger| {
                t.source == id
                    && st.catalog.printed_ability(t.ability) == st.catalog.printed_ability(ability)
            };
            if !holds
                || !st.in_game(c.controller)
                || st.pending_triggers.iter().any(same)
                || st.frames.iter().any(|frame| match frame {
                    Frame::PutTriggers(batch) => batch
                        .holding
                        .iter()
                        .chain(&batch.asking)
                        .chain(&batch.ready)
                        .any(same),
                    Frame::Cast(cast) => {
                        matches!(&cast.source, crate::frames::CastSource::Trigger(t) if same(t))
                    }
                    _ => false,
                })
                || st.stack.iter().any(|so| {
                    so.facts.state_trigger
                        && matches!(so.kind,StackKind::Ability{source,ability:a,..}
                        if source==id && st.catalog.printed_ability(a)==st.catalog.printed_ability(ability))
                })
            {
                continue;
            }
            queue(
                st,
                PendingTrigger {
                    source: id,
                    source_card: st.face_card(id),
                    ability,
                    controller: c.controller,
                    subject: None,
                    subject_lki: None,
                    source_lki: None,
                    remembered: Vec::new(),
                    token_group: Vec::new(),
                    facts: EventFacts {
                        state_trigger: true,
                        ..EventFacts::default()
                    },
                },
            );
        }
    }
}

/// CR 310.12b. Obtain the current trigger from the layered abilities.
/// Adding counters afterward does not cancel an ability already waiting.
pub(crate) fn detect_defeat(st: &mut GameState, object: ObjectId) {
    // CR 310.12b. A type-changing effect can remove the subtype.
    if !crate::layers::chars(st, object).has_subtype("Siege") {
        return;
    }
    detect_with(st, |_, src, trigger| {
        if src.id == object && matches!(trigger, Trigger::SiegeDefeated) {
            vec![(None, EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    });
}

/// CR 702.100b. One event per successful evolve instruction even
/// if a replacement effect increases the number of counters.
pub(crate) fn detect_evolved(st: &mut GameState, object: ObjectId) {
    detect_with(st, |_, src, trigger| {
        if src.id == object && matches!(trigger, Trigger::Evolves) {
            vec![(Some(object), EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    });
}

/// CR 603.2c. This event only watches the permanent itself. Read its
/// current abilities once, then queue each counter's trigger separately.
pub(crate) fn detect_counter_removal(
    st: &mut GameState,
    object: ObjectId,
    kind: card_model::CounterKind,
    removed: u32,
) {
    let source = battlefield_source(st, object);
    let (found, conds) = find_occurrences(st, [source], |_, _, trigger| {
        if matches!(trigger, Trigger::CounterRemovedFromThis(k) if *k == kind) {
            vec![(Some(object), EventFacts::default(), None); removed as usize]
        } else {
            Vec::new()
        }
    })
    .into_iter()
    .unzip();
    queue_matching(st, found, conds);
}

/// CR 702.63. Removing the last counter triggers sacrifice from
/// any cause, without a second counter test at resolution.
pub(crate) fn detect_vanishing(st: &mut GameState, object: ObjectId) {
    detect_with(st, |_, src, trigger| {
        if src.id == object && matches!(trigger, Trigger::Vanishing) {
            vec![(None, EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    });
}

/// CR 309.7. Both a state-based action and an immediate venture
/// can complete the visit. Both go through the same removal.
pub(crate) fn detect_dungeon_completed(st: &mut GameState, player: PlayerId) {
    detect_with(st, |_, src, t| {
        if src.controller == player && matches!(t, Trigger::DungeonCompleted) {
            vec![(
                None,
                EventFacts {
                    player: Some(player),
                    ..Default::default()
                },
                None,
            )]
        } else {
            Vec::new()
        }
    });
}

/// CR 702.143c. The action itself, not the later cast.
pub(crate) fn detect_foretell(st: &mut GameState, player: PlayerId) {
    detect_with(st, |_, src, t| {
        if src.controller == player && matches!(t, Trigger::Foretell) {
            vec![(None, EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    });
}

/// CR 701.61a. Both routes are the same action.
pub(crate) fn detect_foraged(st: &mut GameState, player: PlayerId) {
    st.emit(Event::Foraged { player });
    detect_with(st, |_, src, t| {
        if src.controller == player && matches!(t, Trigger::Foraged) {
            vec![(None, EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    });
}

/// CR 603.2b: "at the beginning of" triggers, when a step begins.
pub(crate) fn detect_step(st: &mut GameState, step: Step) {
    let active = st.turn.active;
    if step == Step::Upkeep && st.in_game(active) {
        for id in st.zones.exile.clone() {
            if st.object(id).owner == active {
                detect_suspend(st, id, false);
            }
        }
    }
    if step == Step::PrecombatMain
        && st.in_game(active)
        && st.player(active).counters_of(card_model::CounterKind::RAD) > 0
    {
        queue_inherent(st, active, AbilityId::RADIATION, None, None);
    }
    if step == Step::Upkeep && st.initiative == Some(active) && st.in_game(active) {
        queue_inherent(st, active, AbilityId::INITIATIVE_UPKEEP, None, None);
    }
    if step == Step::End && st.monarch == Some(active) && st.in_game(active) {
        queue_inherent(st, active, AbilityId::MONARCH_DRAW, None, None);
    }
    let mut found = Vec::new();
    let mut conds = Vec::new();
    let mut sources = battlefield_sources(st);
    if !st.zones.command.is_empty() && matches!(step, Step::Upkeep | Step::BeginningOfCombat) {
        sources.extend(card_zone_sources(
            st,
            crate::zones::Zone::Command,
            |t| matches!(t,Trigger::BeginningOf {step:ts,..} if step_matches(st,*ts,step)),
        ));
    }
    if matches!(
        step,
        Step::Upkeep | Step::PrecombatMain | Step::BeginningOfCombat | Step::End
    ) {
        sources.extend(graveyard_sources(st, |t| {
            matches!(t,
                Trigger::StepWhileInGraveyard { step: ts, .. } if step_matches(st, *ts, step)
            )
        }));
    }
    for src in sources {
        for &(ability, a) in &src.abilities {
            let AbilityDef::Triggered {
                when,
                intervening_if,
                ..
            } = a
            else {
                continue;
            };
            for t in
                when.events_at(|time| crate::players::within_restriction(st, src.controller, time))
            {
                let hit = match t {
                    Trigger::MainBeforeMana => {
                        matches!(step, Step::PrecombatMain | Step::PostcombatMain)
                            && active == src.controller
                            && !st.actions_taken_this_turn.contains(&(
                                src.id,
                                st.catalog.printed_ability(ability),
                                active,
                            ))
                    }
                    Trigger::BeginningOf { step: ts, whose } => {
                        step_matches(st, *ts, step) && who_matches(*whose, active, src.controller)
                    }
                    Trigger::StepWhileInGraveyard { step: ts, whose } => {
                        st.object(src.id).zone == crate::zones::Zone::Graveyard
                            && step_matches(st, *ts, step)
                            && who_matches(*whose, active, src.controller)
                    }
                    // CR 303.4e,m. Even if this Aura is under
                    // someone else's control. A card it enchants
                    // in a graveyard has no permanent controller.
                    Trigger::EnchantedUpkeep => {
                        step == Step::Upkeep
                            && src.host.is_some_and(|id| {
                                st.objects
                                    .get(&id)
                                    .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield)
                                    && crate::layers::controller_of(st, id) == active
                            })
                    }
                    Trigger::EnchantedPlayerStep { step: ts, opponent } => {
                        step_matches(st, *ts, step)
                            && (!opponent || active != src.controller)
                            && st.objects.get(&src.id).and_then(|o| o.attached_player)
                                == Some(active)
                    }
                    Trigger::EnchantedFirstUpkeep => {
                        step == Step::Upkeep
                            && (st.turn.phases.resume.is_none()
                                || st.turn.phases.first_upkeep_deferred)
                            && st.objects.get(&src.id).and_then(|o| o.attached_player)
                                == Some(active)
                    }
                    // CR 702.30a, 603.4, 608.2i (2026-11-06): the intervening
                    // condition is historical. An acquisition in this interval
                    // stays true for this trigger even if control changes again.
                    Trigger::Echo => {
                        step == Step::Upkeep
                            && active == src.controller
                            && st.objects.get(&src.id).is_some_and(|o| {
                                o.zone == crate::zones::Zone::Battlefield && o.new_since_upkeep
                            })
                    }
                    _ => false,
                };
                if hit {
                    found.push(PendingTrigger {
                        token_group: Vec::new(),
                        remembered: src.remembered.clone(),
                        controller: src.controller,
                        source: src.id,
                        source_card: src.card,
                        ability,
                        source_lki: src.lki.clone(),
                        subject: if *t == Trigger::EnchantedUpkeep || a.step_copies_host() {
                            src.host
                        } else {
                            None
                        },
                        subject_lki: None,
                        // CR 800.4j. A later step can begin without
                        // an active player. No new player is identified.
                        facts: EventFacts {
                            player: st.in_game(active).then_some(active),
                            ..EventFacts::default()
                        },
                    });
                    conds.push(intervening_if.clone());
                }
            }
        }
    }
    // CR 603.7: delayed triggered abilities waiting for this step. Each triggers once
    // (603.7c); one whose controller has left the game never does (CR 800.4a).
    let turn = st.turn.turn_number;
    let mut fired = Vec::new();
    for d in &st.delayed {
        if d.every_time || d.from_turn > turn || !st.in_game(d.controller) {
            continue;
        }
        // CR 603.7. Do not let an earlier inserted phase trigger an
        // ability waiting for the combat created alongside it. The
        // phase schedule pops its grant as that combat begins.
        if st
            .turn
            .phases
            .pending
            .iter()
            .chain(&st.turn.phases.after_second_main)
            .any(|g| g.delayed == Some(d.id))
        {
            continue;
        }
        let AbilityDef::Triggered { when, .. } = st.catalog.ability(d.ability) else {
            continue;
        };
        let hit = when
            .events_at(|time| crate::players::within_restriction(st, d.controller, time))
            .into_iter()
            .any(|t| {
                matches!(t, Trigger::BeginningOf { step: ts, whose }
                if step_matches(st, *ts, step) && who_matches(*whose, active, d.controller))
                    || (*t == Trigger::EndStepIfStillExiled && step == Step::End)
                    || (matches!(
                        t,
                        Trigger::ExiledCardOwnerEndStep | Trigger::ChosenOpponentEndStep
                    ) && step == Step::End
                        && d.facts.player == Some(active))
            });
        if hit {
            fired.push(d.id);
            // CR 603.4. The next end step has passed whether or not
            // the condition was true. A new exile has a new ID.
            if *when == Trigger::EndStepIfStillExiled && !any_still_exiled(st, &d.objects) {
                continue;
            }
            found.push(PendingTrigger {
                token_group: Vec::new(),
                remembered: d.objects.clone(),
                controller: d.controller,
                source: d.source,
                source_card: d.source_card,
                ability: d.ability,
                source_lki: if st.still_there(d.source) {
                    None
                } else {
                    d.source_lki.clone()
                },
                subject: None,
                subject_lki: d.subject_lki.as_deref().cloned(),
                // "That player": the one it remembers, else the player whose step it is.
                facts: EventFacts {
                    player: d.facts.player.or(Some(active)),
                    ..d.facts
                },
            });
            conds.push(None);
        }
    }
    for id in fired {
        crate::actions::execute(st, crate::actions::GameAction::RemoveDelayed { id });
    }
    queue_matching(st, found, conds);
}

/// CR 603.4. Intervening condition for delayed effects on cards in exile.
pub(crate) fn any_still_exiled(st: &GameState, objects: &[ObjectId]) -> bool {
    objects.iter().any(|id| {
        st.objects
            .get(id)
            .is_some_and(|o| o.zone == crate::zones::Zone::Exile)
    })
}

/// Does a trigger's step name this step?
fn step_matches(st: &GameState, ts: TriggerStep, step: Step) -> bool {
    if ts == TriggerStep::EndFirstCombat {
        return step == Step::EndOfCombat && !st.turn.phases.combat_completed;
    }
    if ts == TriggerStep::SecondMain {
        return step == Step::PostcombatMain && !st.turn.phases.second_main_completed;
    }
    matches!(
        (ts, step),
        (TriggerStep::Upkeep, Step::Upkeep)
            | (TriggerStep::DrawStep, Step::Draw)
            | (TriggerStep::EndStep, Step::End)
            | (TriggerStep::Cleanup, Step::Cleanup)
            | (TriggerStep::BeginCombat, Step::BeginningOfCombat)
            | (TriggerStep::EndCombat, Step::EndOfCombat)
            | (
                TriggerStep::EachMain,
                Step::PrecombatMain | Step::PostcombatMain
            )
            | (TriggerStep::PrecombatMain, Step::PrecombatMain)
            | (TriggerStep::PostcombatMain, Step::PostcombatMain)
    )
}

/// D-587, D-1672. The comparison includes the attacker and ties.
fn has_most_life(st: &GameState, p: PlayerId) -> bool {
    st.in_game(p)
        && st
            .players
            .iter()
            .all(|other| other.has_lost || other.life <= st.player(p).life)
}

/// CR 508.1b, 508.5 (2026-11-06): the defending player can be the same
/// whether the creature attacks that player or their planeswalker.
fn attacked(
    st: &GameState,
    id: ObjectId,
    defender: card_model::Attacked,
    controller: PlayerId,
) -> bool {
    use card_model::Attacked;
    st.combat
        .as_ref()
        .and_then(|combat| combat.attackers.iter().find(|a| a.attacker == id))
        .is_some_and(|a| match defender {
            _ if a.battle.is_some() => false,
            Attacked::HighestLifePlayer => a.attacks_player() && has_most_life(st, a.defender),
            Attacked::PlayerWithLands(n) => {
                a.attacks_player() && crate::players::lands_controlled(st, a.defender) >= n
            }
            Attacked::Player(_) if a.planeswalker.is_some() => false,
            Attacked::Planeswalker(_) if a.planeswalker.is_none() => false,
            Attacked::Player(w) | Attacked::Planeswalker(w) | Attacked::PlayerOrPlaneswalker(w) => {
                who_matches(w, a.defender, controller)
            }
        })
}

/// CR 508.1m, 508.4, 608.2i (D-128). Use the declaration itself. The
/// combat may also include creatures put onto the battlefield attacking.
fn attack_check(
    st: &GameState,
    src: &Source<'_>,
    check: &card_model::AttackCheck,
    id: ObjectId,
    attackers: &[ObjectId],
    repeated: &[ObjectId],
    previous_power: u32,
) -> bool {
    use card_model::AttackCheck;
    match check {
        AttackCheck::SourceOrYourCommander => {
            id == src.id || (st.is_commander(id) && st.object(id).owner == src.controller)
        }
        AttackCheck::Saddled => st.object(id).saddled,
        AttackCheck::Goaded => crate::frames::is_goaded(st, id),
        AttackCheck::FirstAttack => !repeated.contains(&id),
        AttackCheck::FirstCombat { alone } => {
            !st.turn.phases.combat_completed && (!alone || attackers.len() == 1)
        }
        AttackCheck::ControllerHasMostLife => has_most_life(st, src.controller),
        AttackCheck::Against(d) => attacked(st, id, *d, src.controller),
        AttackCheck::BetweenAuraPlayers => st
            .objects
            .get(&src.id)
            .and_then(|o| o.attached_player)
            .is_some_and(|player| {
                let defender = if st.turn.active == src.controller {
                    player
                } else if st.turn.active == player {
                    src.controller
                } else {
                    return false;
                };
                attacked(
                    st,
                    id,
                    card_model::Attacked::PlayerOrPlaneswalker(Who::You),
                    defender,
                )
            }),
        AttackCheck::AgainstEnchantedPlayer => st
            .objects
            .get(&src.id)
            .and_then(|o| o.attached_player)
            .is_some_and(|player| attacked(st, id, card_model::Attacked::Player(Who::You), player)),
        AttackCheck::AgainstYouAsMonarch => {
            st.monarch == Some(src.controller)
                && attacked(
                    st,
                    id,
                    card_model::Attacked::Player(Who::You),
                    src.controller,
                )
        }
        AttackCheck::AgainstYouAtLeast(_) => attacked(
            st,
            id,
            card_model::Attacked::Player(Who::You),
            src.controller,
        ),
        AttackCheck::While(c) => condition_holds(st, Some(c), src.controller, src.id),
        AttackCheck::FirstWithTotalPower { at_least } => {
            previous_power < *at_least && st.turn.greatest_attack_power >= *at_least
        }
        AttackCheck::WithTotalPower { at_least } => {
            crate::layers::total_power(st, attackers) >= *at_least
        }
        // CR 702.149a. Test the whole declaration exactly once.
        // There is no intervening condition to recheck.
        AttackCheck::WithGreaterPower => chars(st, id).power.is_some_and(|power| {
            attackers
                .iter()
                .any(|&other| other != id && chars(st, other).power.is_some_and(|p| p > power))
        }),
        AttackCheck::WithOthers { what, at_least } => {
            attackers
                .iter()
                .filter(|&&a| {
                    a != id
                        && crate::layers::matches(
                            st,
                            what,
                            &chars(st, a),
                            st.object(a),
                            src.id,
                            src.controller,
                        )
                })
                .count()
                >= *at_least as usize
        }
    }
}

/// CR 508.1m: "whenever [a creature] attacks" triggers, as attackers are declared.
pub(crate) fn detect_attacks(
    st: &mut GameState,
    attackers: &[ObjectId],
    repeated: &[ObjectId],
    previous_power: u32,
) {
    let mut found = Vec::new();
    let mut conds = Vec::new();
    let mut causes = Vec::new();
    // CR 603.7b,d–e. A delayed trigger can outlive its source.
    // Use the scan that supplied the ability, never a lookup of
    // the original spell or permanent to infer its current zone.
    let graveyard = graveyard_sources(st, |t| {
        matches!(
            t,
            Trigger::AttacksWhileInGraveyard(_)
                | Trigger::PlayerAttacksWhileInGraveyard(_)
                | Trigger::AttackCountWhileInGraveyard(_)
        ) || t.graveyard_entry_or_attack()
    });
    for (src, in_graveyard) in battlefield_sources(st)
        .into_iter()
        .map(|s| (s, false))
        .chain(graveyard.into_iter().map(|s| (s, true)))
    {
        for &(ability, a) in &src.abilities {
            let AbilityDef::Triggered {
                when,
                intervening_if,
                ..
            } = a
            else {
                continue;
            };
            for t in
                when.events_at(|time| crate::players::within_restriction(st, src.controller, time))
            {
                let (filter, check) = match t {
                    Trigger::Attacks(f) => (f, None),
                    Trigger::AttacksWhileInGraveyard(f) if in_graveyard => (f, None),
                    // CR 702.83b: the only creature declared as an attacker.
                    Trigger::AttacksAlone(f) if attackers.len() == 1 => (f, None),
                    Trigger::AttacksWhen { attacker, check } => (attacker, Some(check.as_ref())),
                    Trigger::PlayerAttacksWhen { .. }
                    | Trigger::PlayersAttackedBy(_)
                    | Trigger::PlayerAttacksWhileInGraveyard(_)
                    | Trigger::AttackCountWhileInGraveyard(_)
                    | Trigger::AttackEachPlayer { .. }
                    | Trigger::OpponentOrWalkerAttacked
                    | Trigger::OpponentAttacked(_) => {
                        let mut groups =
                            BTreeMap::<(PlayerId, Option<ObjectId>), Vec<ObjectId>>::new();
                        let mut attacked_players = None;
                        let minimum = match t {
                            Trigger::PlayersAttackedBy(kind)
                                if st.turn.active == src.controller =>
                            {
                                let Some(combat) = st.combat.as_ref() else {
                                    continue;
                                };
                                let mut mask = 0u8;
                                for a in &combat.attackers {
                                    if !a.attacks_player() || !attackers.contains(&a.attacker) {
                                        continue;
                                    }
                                    let c = chars(st, a.attacker);
                                    if c.controller == src.controller && c.has_subtype(kind.name())
                                    {
                                        // CR 508.3e. Keep one trigger, including when
                                        // the attackers attacked different players.
                                        groups
                                            .entry((st.turn.active, None))
                                            .or_default()
                                            .push(a.attacker);
                                        mask |= 1 << a.defender.0;
                                    }
                                }
                                attacked_players = Some(mask);
                                1
                            }
                            Trigger::OpponentOrWalkerAttacked => {
                                let Some(combat) = st.combat.as_ref() else {
                                    continue;
                                };
                                for a in &combat.attackers {
                                    if a.battle.is_none()
                                        && a.defender != src.controller
                                        && attackers.contains(&a.attacker)
                                    {
                                        groups
                                            .entry((a.defender, a.planeswalker))
                                            .or_default()
                                            .push(a.attacker);
                                    }
                                }
                                1
                            }
                            Trigger::OpponentAttacked(by)
                                if who_matches(*by, st.turn.active, src.controller) =>
                            {
                                let Some(combat) = st.combat.as_ref() else {
                                    continue;
                                };
                                for a in &combat.attackers {
                                    if a.attacks_player()
                                        && a.defender != src.controller
                                        && attackers.contains(&a.attacker)
                                    {
                                        groups
                                            .entry((a.defender, None))
                                            .or_default()
                                            .push(a.attacker);
                                    }
                                }
                                1
                            }
                            Trigger::AttackEachPlayer { with, at_least }
                                if st.turn.active == src.controller =>
                            {
                                // D-616. The creatures attacking one player have
                                // no bearing on the group attacking another.
                                let Some(combat) = st.combat.as_ref() else {
                                    continue;
                                };
                                for a in &combat.attackers {
                                    if a.attacks_player()
                                        && attackers.contains(&a.attacker)
                                        && crate::layers::matches(
                                            st,
                                            with,
                                            &chars(st, a.attacker),
                                            st.object(a.attacker),
                                            src.id,
                                            src.controller,
                                        )
                                    {
                                        groups
                                            .entry((a.defender, None))
                                            .or_default()
                                            .push(a.attacker);
                                    }
                                }
                                *at_least as usize
                            }
                            // D-1872. One declaration across all defenders.
                            // Creatures put onto the battlefield attacking
                            // later cannot increase this event's count.
                            Trigger::AttackCountWhileInGraveyard(n)
                                if in_graveyard && st.turn.active == src.controller =>
                            {
                                groups.insert((st.turn.active, None), attackers.to_vec());
                                *n as usize
                            }
                            Trigger::PlayerAttacksWhileInGraveyard(s)
                                if in_graveyard && st.turn.active == src.controller =>
                            {
                                // CR 508.3c. Group matching attackers even
                                // if they attack different opponents.
                                groups.insert(
                                    (st.turn.active, None),
                                    attackers
                                        .iter()
                                        .copied()
                                        .filter(|&a| {
                                            crate::layers::matches(
                                                st,
                                                s,
                                                &chars(st, a),
                                                st.object(a),
                                                src.id,
                                                src.controller,
                                            )
                                        })
                                        .collect(),
                                );
                                1
                            }
                            Trigger::PlayerAttacksWhen { by, check }
                                if who_matches(*by, st.turn.active, src.controller) =>
                            {
                                // CR 508.3b–e: one trigger for the whole declaration.
                                groups.insert(
                                    (st.turn.active, None),
                                    attackers
                                        .iter()
                                        .copied()
                                        .filter(|&a| {
                                            // D-1683. WithOthers on a player declaration
                                            // means the source and at least N companions.
                                            if matches!(
                                                check.as_ref(),
                                                card_model::AttackCheck::WithOthers { .. }
                                            ) && a != src.id
                                            {
                                                return false;
                                            }
                                            attack_check(
                                                st,
                                                &src,
                                                check,
                                                a,
                                                attackers,
                                                repeated,
                                                previous_power,
                                            )
                                        })
                                        .collect(),
                                );
                                match check.as_ref() {
                                    card_model::AttackCheck::AgainstYouAtLeast(n) => *n as usize,
                                    _ => 1,
                                }
                            }
                            _ => continue,
                        };
                        for ((defender, _), hits) in
                            groups.into_iter().filter(|(_, hits)| hits.len() >= minimum)
                        {
                            found.push(PendingTrigger {
                                token_group: Vec::new(),
                                remembered: src.remembered.clone(),
                                controller: src.controller,
                                source: src.id,
                                source_card: src.card,
                                ability,
                                source_lki: src.lki.clone(),
                                subject: None,
                                subject_lki: None,
                                facts: EventFacts {
                                    attacked_players,
                                    attacked_opponent:matches!(t,Trigger::OpponentAttacked(_)|Trigger::AttackEachPlayer{..}).then_some(defender),
                                    // D-702. "That player" refers to the
                                    // defender even if the Aura later leaves.
                                    player:if matches!(t,Trigger::PlayerAttacksWhen{check,..} if **check==card_model::AttackCheck::AgainstEnchantedPlayer){
                                        st.object(src.id).attached_player
                                    }else{Some(st.turn.active)},
                                    amount: hits.len() as u32,
                                    ..EventFacts::default()
                                },
                            });
                            conds.push(intervening_if.clone());
                            causes.push(Cause::Attacked(hits));
                        }
                        continue;
                    }
                    _ => continue,
                };
                for &attacker in attackers {
                    if !st.objects.contains_key(&attacker) {
                        continue;
                    }
                    let o = st.object(attacker);
                    let c = chars(st, attacker);
                    let facts = Facts {
                        id: attacker,
                        controller: c.controller,
                        owner: o.owner,
                        is_token: o.is_token,
                        tapped: o.tapped,
                        attacking: true,
                        blocking: false,
                        arrival: crate::layers::Arrival::of(st, o.arrived),
                    };
                    // CR 605.1–2. Testing for a mana ability needs
                    // the catalog as well as the attacker's current
                    // ability IDs. A snapshot of type and status
                    // alone cannot classify those abilities.
                    let hit = match filter {
                        ObjFilter::Matching(sel)
                            if sel.mana_test == Some(card_model::ManaTest::HasManaAbility) =>
                        {
                            crate::layers::matches(st, sel, &c, o, src.id, src.controller)
                        }
                        _ => filter_hit(
                            filter,
                            attacker,
                            &c,
                            facts,
                            src.id,
                            src.controller,
                            src.host,
                            &src.chosen,
                            &src.remembered,
                        ),
                    };
                    if hit
                        && check.is_none_or(|c| {
                            attack_check(st, &src, c, attacker, attackers, repeated, previous_power)
                        })
                    {
                        // "Defending player" (CR 506.2): the player it attacks.
                        let defender = st.combat.as_ref().and_then(|c| {
                            c.attackers
                                .iter()
                                .find(|a| a.attacker == attacker)
                                .map(|a| a.defender)
                        });
                        found.push(PendingTrigger {
                            token_group: Vec::new(),
                            remembered: src.remembered.clone(),
                            controller: src.controller,
                            source: src.id,
                            source_card: src.card,
                            ability,
                            source_lki: src.lki.clone(),
                            subject: Some(attacker),
                            subject_lki: None,
                            facts: EventFacts {
                                player: defender,
                                ..EventFacts::default()
                            },
                        });
                        conds.push(intervening_if.clone());
                        causes.push(Cause::Attacked(alloc::vec![attacker]));
                    }
                }
            }
        }
    }
    queue_caused(st, found, conds, causes, &BTreeMap::new(), None);
    detect_player_attacks(st, attackers);
}

/// CR 502.3–4, 603.2c,e, 603.10. Match every occurrence in the
/// final position. Untap-step triggers wait for priority as usual.
pub(crate) fn detect_untapped(st: &mut GameState, objects: &[ObjectId], active_count: u32) {
    let none = BTreeMap::new();
    detect_with(st, |st, src, t| match t {
        // CR 502.3–4. Check the actual change now. The trigger
        // waits with other pending abilities until priority.
        Trigger::UntapsDuringYourUntap
            if st.turn.step == Step::Untap
                && src.controller == st.turn.active
                && objects.contains(&src.id) =>
        {
            alloc::vec![(Some(src.id), EventFacts::default(), None)]
        }
        Trigger::YourUntapGroup if active_count > 0 && src.controller == st.turn.active => {
            alloc::vec![(
                None,
                EventFacts {
                    amount: active_count,
                    ..EventFacts::default()
                },
                None
            )]
        }
        Trigger::BecomesUntapped(f) => objects
            .iter()
            .copied()
            .filter(|&id| object_hit(st, &none, f, id, src))
            .map(|object| (Some(object), EventFacts::default(), None))
            .collect(),
        _ => Vec::new(),
    });
}

/// CR 605.1–4. The ability is done, including any instructions after
/// production. A sacrificed source cannot have this ability now.
pub(crate) fn mana_resolved(st: &mut GameState, source: ObjectId, amount: u32) {
    // This event only has a self trigger. Avoid scanning the battlefield
    // for every mana ability in games without a matching grant.
    if !st
        .objects
        .get(&source)
        .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield)
    {
        return;
    }
    let (found, conds): (Vec<_>, Vec<_>) =
        find_occurrences(st, [battlefield_source(st, source)], |_, _, t| {
            if *t == Trigger::ManaAbilityResolves {
                alloc::vec![(
                    None,
                    EventFacts {
                        amount,
                        ..Default::default()
                    },
                    None
                )]
            } else {
                Vec::new()
            }
        })
        .into_iter()
        .unzip();
    let causes = alloc::vec![Cause::Other; found.len()];
    queue_caused(st, found, conds, causes, &BTreeMap::new(), None);
}

/// CR 106.12a. Detect once for the resolving mana ability,
/// after production. A tap or an individual mana unit isn't the event.
pub(crate) fn tapped_for_mana(
    st: &mut GameState,
    source: ObjectId,
    player: PlayerId,
    last: Option<&Characteristics>,
) {
    use card_model::{CardType, ManaProducer, Supertype};
    let current = st.still_there(source).then(|| chars(st, source));
    let Some(c) = current.as_ref().or(last) else {
        return;
    };
    let producer = |kind| match kind {
        ManaProducer::Land => c.is(CardType::Land),
        ManaProducer::NonbasicLand => {
            c.is(CardType::Land) && !c.supertypes.contains(&Supertype::Basic)
        }
        ManaProducer::LandType(ty) => c.is(CardType::Land) && c.land_types.contains(&ty),
        ManaProducer::Artifact => c.is(CardType::Artifact),
    };
    detect_with(st, |st, src, t| match t {
        Trigger::TappedForMana { what, by, off_turn }
            if producer(*what)
                && who_matches(*by, player, src.controller)
                && (!*off_turn || player != st.turn.active) =>
        {
            alloc::vec![(
                Some(source),
                EventFacts {
                    player: Some(player),
                    ..EventFacts::default()
                },
                if current.is_none() {
                    last.cloned()
                } else {
                    None
                }
            )]
        }
        Trigger::TapThisForMana if src.id == source && src.controller == player => {
            alloc::vec![(Some(source), EventFacts::default(), None)]
        }
        _ => Vec::new(),
    });
}

/// CR 701.65b, 701.66b, 701.67c, 702.189b. Repetitions
/// trigger again even when this kind is already in the turn record.
pub(crate) fn detect_bend(st: &mut GameState, player: PlayerId) {
    detect_with(st, |_, src, t| match t {
        Trigger::YouBend if src.controller == player => {
            alloc::vec![(None, EventFacts::default(), None)]
        }
        _ => Vec::new(),
    });
}

/// CR 701.22d, 701.25d. One event per player after the moves,
/// even if there were fewer cards to look at than instructed.
pub(crate) fn detect_scry(st: &mut GameState, player: PlayerId, count: u32, surveil: bool) {
    detect_with(st, |_, src, t| match t {
        Trigger::Scry | Trigger::Surveil
            if src.controller == player && matches!(t, Trigger::Surveil) == surveil =>
        {
            alloc::vec![(
                None,
                EventFacts {
                    amount: count,
                    ..EventFacts::default()
                },
                None
            )]
        }
        _ => Vec::new(),
    });
}

/// CR 701.30d. Either participant can win. Ties never reach this point.
pub(crate) fn detect_clash_win(st: &mut GameState, winner: PlayerId) {
    detect_with(st, |_, src, t| match t {
        Trigger::WinsClash if src.controller == winner => {
            alloc::vec![(None, EventFacts::default(), None)]
        }
        _ => Vec::new(),
    });
}

/// CR 700.14. The paying cast frame is executing now, so only
/// earlier spells are in the history. Abilities and copies do not pay
/// spell costs. Test the whole interval rather than exact equality.
pub(crate) fn detect_expend(st: &mut GameState, player: PlayerId, spent: u32) {
    let before = st.mana_spent_on_spells_this_turn(player);
    let after = before.saturating_add(spent);
    detect_with(st, |_, src, t| match t {
        Trigger::Expend(n) if src.controller == player && before < *n && *n <= after => {
            alloc::vec![(None, EventFacts::default(), None)]
        }
        _ => Vec::new(),
    });
}

/// CR 603.2e, 701.26a. Each permanent that became tapped, including
/// each one in a cost paid by tapping several together (D-239).
pub(crate) fn detect_tapped(
    st: &mut GameState,
    objects: &[ObjectId],
    cause: crate::events::TapCause,
    by: &dyn Fn(ObjectId) -> Option<PlayerId>,
) {
    let none = BTreeMap::new();
    detect_with(st, |st, src, t| match t {
        // CR 508.1f, 603.4. The creature can be tapped by some
        // other cost or effect while it is attacking. A declaration
        // has always finished by the time a trigger can resolve.
        Trigger::TappedOutsideDeclaration(_) if cause == crate::events::TapCause::Attack => {
            Vec::new()
        }
        Trigger::TappedGroup(sel)
            if objects.iter().any(|&id| {
                crate::layers::matches(
                    st,
                    sel,
                    &chars(st, id),
                    st.object(id),
                    src.id,
                    src.controller,
                )
            }) =>
        {
            alloc::vec![(None, EventFacts::default(), None)]
        }
        Trigger::YouTapOpponentCreature { one_or_more } => {
            let mut hits = objects.iter().copied().filter(|&id| {
                by(id) == Some(src.controller) && {
                    let c = chars(st, id);
                    c.controller != src.controller && c.is(card_model::CardType::Creature)
                }
            });
            if *one_or_more {
                hits.next()
                    .map(|_| (None, EventFacts::default(), None))
                    .into_iter()
                    .collect()
            } else {
                hits.map(|object| (Some(object), EventFacts::default(), None))
                    .collect()
            }
        }
        Trigger::FirstTapThisTurn(f) => objects
            .iter()
            .copied()
            .filter(|&id| !st.object(id).tapped_this_turn && object_hit(st, &none, f, id, src))
            .map(|object| (Some(object), EventFacts::default(), None))
            .collect(),
        Trigger::BecomesTapped(f) | Trigger::TappedOutsideDeclaration(f) => objects
            .iter()
            .copied()
            .filter(|&id| object_hit(st, &none, f, id, src))
            .map(|object| (Some(object), EventFacts::default(), None))
            .collect(),
        _ => Vec::new(),
    });
}

/// CR 732.1a, 113.6m. A graveyard return can trigger only from
/// that zone, even if the same card has a battlefield ability.
pub(crate) fn detect_day_night_switch(st: &mut GameState) {
    let sources = battlefield_sources(st)
        .into_iter()
        .chain(graveyard_sources(st, |t| {
            *t == Trigger::DayNightSwitchWhileInGraveyard
        }));
    let (found, conds) = find_occurrences(st, sources, |st, src, t| {
        let hit = match t {
            Trigger::DayNightSwitch => true,
            Trigger::DayNightSwitchWhileInGraveyard => st
                .objects
                .get(&src.id)
                .is_some_and(|o| o.zone == crate::zones::Zone::Graveyard),
            _ => false,
        };
        if hit {
            vec![(None, EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    })
    .into_iter()
    .unzip();
    queue_matching(st, found, conds);
}

/// CR 701.27f. Both listeners and subjects use the resulting
/// battlefield, including the other faces in this simultaneous group.
pub(crate) fn detect_transformed(st: &mut GameState, objects: &[ObjectId]) {
    let none = BTreeMap::new();
    detect_with(st, |st, src, t| match t {
        Trigger::Transformed(f) => objects
            .iter()
            .copied()
            .filter(|&id| object_hit(st, &none, f, id, src))
            .map(|id| (Some(id), EventFacts::default(), None))
            .collect(),
        _ => Vec::new(),
    });
}

/// CR 603.10, 708.8. Check the permanent as it is now, with all
/// its newly visible abilities. A face-up event never means entry.
pub(crate) fn detect_turned_up(st: &mut GameState, object: ObjectId) {
    let none = BTreeMap::new();
    let sources = battlefield_sources(st)
        .into_iter()
        .chain(graveyard_sources(st, |t| {
            *t == Trigger::TurnedFaceUpWhileInGraveyard
        }));
    let (found, conds) = find_occurrences(st, sources, |st, src, t| {
        let hit = match t {
            Trigger::TurnedFaceUp(f) => object_hit(st, &none, f, object, src),
            Trigger::TurnedFaceUpWhileInGraveyard => {
                st.objects
                    .get(&src.id)
                    .is_some_and(|o| o.zone == crate::zones::Zone::Graveyard)
                    && crate::layers::controller_of(st, object) == src.controller
            }
            _ => false,
        };
        if hit {
            vec![(Some(object), EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    })
    .into_iter()
    .unzip();
    queue_matching(st, found, conds);
}

/// CR 701.44b–c. Check the explorer as it is now or as it last
/// existed on the battlefield. A revealed card's type was fixed before
/// it moved. An empty library satisfies neither land nor nonland.
pub(crate) fn detect_explored(
    st: &mut GameState,
    object: ObjectId,
    explorer: &Characteristics,
    land: Option<bool>,
) {
    detect_creature_action(st, object, explorer, |t| match t {
        Trigger::Explores { who, land: filter } if filter.is_none() || *filter == land => {
            Some(*who)
        }
        _ => None,
    });
}

/// CR 701.50b, d–f. Once on completion, even if a draw or discard
/// was impossible. Conniving zero never reaches this point.
pub(crate) fn detect_connived(st: &mut GameState, object: ObjectId, actor: &Characteristics) {
    detect_creature_action(st, object, actor, |t| match t {
        Trigger::Connives { who } => Some(*who),
        _ => None,
    });
}

/// CR 701.43d, 607.2h (2026-11-06). A particular cost can
/// trigger its own linked ability and any number of ordinary watchers.
pub(crate) fn detect_exerted(
    st: &mut GameState,
    player: PlayerId,
    object: ObjectId,
    linked: Option<AbilityId>,
) {
    if let Some(ability) = linked {
        let trigger = PendingTrigger {
            token_group: Vec::new(),
            controller: player,
            source: object,
            source_card: st.face_card(object),
            ability,
            source_lki: None,
            subject: None,
            subject_lki: None,
            facts: EventFacts::default(),
            remembered: Vec::new(),
        };
        queue_matching(st, vec![trigger], vec![None]);
    }
    let actor = chars(st, object);
    if actor.controller == player {
        detect_creature_action(st, object, &actor, |t| {
            matches!(t, Trigger::Exerted).then_some(Who::You)
        });
    }
}

/// CR 603.2c, 706.2 (2026-11-06). Test individual results or
/// report one occurrence for the whole group. For the latter the
/// highest modified result answers "if any result was N or higher".
pub(crate) fn detect_dice(
    st: &mut GameState,
    player: PlayerId,
    sides: u16,
    natural: &[u32],
    modifier: i64,
) {
    use card_model::DieFilter;
    let hit = |amount| {
        (
            None,
            EventFacts {
                player: Some(player),
                amount,
                ..Default::default()
            },
            None,
        )
    };
    detect_with(st, |_, src, t| match t {
        Trigger::RolledDiceResult { who }
            if !natural.is_empty() && who_matches(*who, player, src.controller) =>
        {
            let total = natural.iter().fold(0u32, |sum, face| {
                sum.saturating_add(crate::events::die_result(*face, modifier))
            });
            alloc::vec![hit(total)]
        }
        Trigger::RolledDice { who } if who_matches(*who, player, src.controller) => natural
            .iter()
            .max()
            .map(|n| hit(crate::events::die_result(*n, modifier)))
            .into_iter()
            .collect(),
        Trigger::RolledDie {
            who,
            sides: which,
            natural: raw,
            result,
        } if who_matches(*who, player, src.controller) && which.is_none_or(|s| s == sides) => {
            natural
                .iter()
                .filter_map(|&face| {
                    let total = crate::events::die_result(face, modifier);
                    let value = if *raw { face } else { total };
                    let matches = match result {
                        None => true,
                        Some(DieFilter::Highest) => value == u32::from(sides),
                        Some(DieFilter::Compare(c, n)) => c.holds(value, *n),
                    };
                    matches.then(|| hit(total))
                })
                .collect()
        }
        _ => Vec::new(),
    });
}

/// CR 701.6a, 707.10. The spell may be a copy with no caster.
/// Neither a failed attempt nor a countered ability arrives here.
pub(crate) fn detect_spell_countered(st: &mut GameState, spell: ObjectId, by: PlayerId) {
    let cast = st.object(spell).arrived.cast;
    detect_with(st, |_, src, t| match t {
        Trigger::SpellCountered {
            by: who,
            cast_by_you,
        } if who_matches(*who, by, src.controller)
            && (!cast_by_you || cast.is_some_and(|c| c.by == src.controller)) =>
        {
            vec![(Some(spell), EventFacts::default(), None)]
        }
        _ => Vec::new(),
    });
}

/// CR 701.23a–b. Look once, even when no card will be found.
/// The searcher is known to everyone, the library stays private.
pub(crate) fn detect_own_search(st: &mut GameState, player: PlayerId) {
    detect_with(st, |_, src, t| match t {
        Trigger::SearchesOwnLibrary(who) if who_matches(*who, player, src.controller) => {
            vec![(
                None,
                EventFacts {
                    player: Some(player),
                    ..Default::default()
                },
                None,
            )]
        }
        _ => Vec::new(),
    });
}

/// CR 700.13. Multiple targets still make one crime.
pub(crate) fn detect_crime(st: &mut GameState, player: PlayerId) {
    let sources = battlefield_sources(st)
        .into_iter()
        .chain(graveyard_sources(st, |t| {
            *t == Trigger::CrimeWhileInGraveyard
        }));
    let (found, conds) = find_occurrences(st, sources, |st, src, t| {
        let hit = match t {
            Trigger::CommitsCrime(who) => who_matches(*who, player, src.controller),
            Trigger::CrimeWhileInGraveyard => {
                src.controller == player
                    && st
                        .objects
                        .get(&src.id)
                        .is_some_and(|o| o.zone == crate::zones::Zone::Graveyard)
            }
            _ => false,
        };
        if hit {
            vec![(
                None,
                EventFacts {
                    player: Some(player),
                    ..Default::default()
                },
                None,
            )]
        } else {
            Vec::new()
        }
    })
    .into_iter()
    .unzip();
    queue_matching(st, found, conds);
}

/// CR 602.2b. The subject is the ability itself. It
/// can still be copied after the original source left.
pub(crate) fn detect_activation(st: &mut GameState, player: PlayerId, ability: ObjectId) {
    let Some(so) = st.stack_object(ability) else {
        return;
    };
    let crate::stack::StackKind::Ability {
        source,
        ability: activated,
        ..
    } = so.kind
    else {
        return;
    };
    let definition = st.catalog.ability(activated);
    let ninjutsu = definition.is_ninjutsu();
    // D-2154. Check the loyalty symbol, independent of source type.
    let loyalty = matches!(
        definition,
        AbilityDef::Activated {
            timing: card_model::Timing::Loyalty,
            ..
        }
    );
    // A loyalty symbol or a nonmana variable cost is not the {X} mana symbol.
    let has_x = matches!(definition,AbilityDef::Activated{cost,..}
        if cost.mana.as_ref().is_some_and(|m|m.has_x()));
    // CR 109.2, 113.7a. The permanent that paid a sacrifice
    // cost still supplies its type. A card in a graveyard or
    // hand is not a permanent. A lost attachment stays lost.
    let present = st
        .objects
        .get(&source)
        .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield);
    let current = if present {
        Some(chars(st, source))
    } else {
        None
    };
    let permanent = current
        .as_ref()
        .or_else(|| so.source_lki.as_ref().filter(|c| c.copiable.is_some()));
    let types = permanent.map(|c| &c.card_types);
    // CR 603.7b, 605.3b. A mana ability used while paying for
    // this activation can already have installed a one-shot listener.
    let mut fired = Vec::new();
    let waiting = st
        .delayed
        .iter()
        .filter(|d| {
            (has_x || loyalty)
                && !d.every_time
                && d.controller == player
                && st.in_game(player)
                && d.from_turn <= st.turn.turn_number
                && matches!(st.catalog.ability(d.ability), AbilityDef::Triggered { when, .. }
                    if (has_x && matches!(when, Trigger::NextCastOrActivateWithX))
                    || (loyalty && when.watches_spell_or_loyalty()))
        })
        .map(|d| {
            fired.push(d.id);
            delayed_source(st, d)
        });
    let sources = battlefield_sources(st).into_iter().chain(waiting);
    let (found, conds) = find_occurrences(st, sources, |_, src, t| match t {
        Trigger::ActivateEquipped
            if present
                && src.host == Some(source)
                && types
                    .as_ref()
                    .is_some_and(|types| types.contains(&card_model::CardType::Creature)) =>
        {
            vec![(Some(ability), EventFacts::default(), None)]
        }
        Trigger::ActivatePermanent { by, .. } | Trigger::ActivateAnyPermanent(by)
            if who_matches(*by, player, src.controller)
                && types.is_some_and(|types| match t {
                    Trigger::ActivatePermanent { of, .. } => of.iter().any(|ty| types.contains(ty)),
                    _ => true,
                }) =>
        {
            vec![(
                Some(ability),
                EventFacts {
                    player: Some(player),
                    ..Default::default()
                },
                None,
            )]
        }
        Trigger::CastOrActivateWithX | Trigger::NextCastOrActivateWithX
            if has_x && src.controller == player =>
        {
            vec![(Some(ability), EventFacts::default(), None)]
        }
        Trigger::ActivateLoyalty if loyalty && src.controller == player => {
            vec![(Some(ability), EventFacts::default(), None)]
        }
        Trigger::ActivateNinjutsu if ninjutsu && src.controller == player => {
            vec![(Some(ability), EventFacts::default(), None)]
        }
        Trigger::ActivateNonmana if src.controller == player => {
            vec![(Some(ability), EventFacts::default(), None)]
        }
        _ => Vec::new(),
    })
    .into_iter()
    .unzip();
    for id in fired {
        crate::actions::execute(st, crate::actions::GameAction::RemoveDelayed { id });
    }
    queue_matching(st, found, conds);
}

/// CR 701.54a, d. The creature actually chosen may be the
/// previous bearer. No choice still completes the temptation.
pub(crate) fn detect_tempted(st: &mut GameState, player: PlayerId, chosen: Option<ObjectId>) {
    let sources = battlefield_sources(st)
        .into_iter()
        .chain(graveyard_sources(st, |t| {
            *t == Trigger::RingTemptedWhileInGraveyard
        }));
    let (found, conds) = find_occurrences(st, sources, |st, src, t| {
        if src.controller != player {
            return Vec::new();
        }
        let subject = match t {
            Trigger::RingTemptedWhileInGraveyard
                if st
                    .objects
                    .get(&src.id)
                    .is_some_and(|o| o.zone == crate::zones::Zone::Graveyard) =>
            {
                None
            }
            Trigger::RingTempted => None,
            Trigger::ChoosesRingBearer { other }
                if chosen.is_some_and(|id| !other || id != src.id) =>
            {
                chosen
            }
            _ => return Vec::new(),
        };
        alloc::vec![(
            subject,
            EventFacts {
                player: Some(player),
                ..Default::default()
            },
            None
        )]
    })
    .into_iter()
    .unzip();
    queue_matching(st, found, conds);
}

/// CR 701.34a. Even an empty choice completes one proliferation.
pub(crate) fn detect_proliferated(st: &mut GameState, player: PlayerId) {
    let sources = battlefield_sources(st)
        .into_iter()
        .chain(graveyard_sources(st, |t| {
            *t == Trigger::ProliferatesWhileInGraveyard
        }));
    let (found, conds) = find_occurrences(st, sources, |st, src, t| {
        let hit = match t {
            Trigger::Proliferates(who) => who_matches(*who, player, src.controller),
            Trigger::ProliferatesWhileInGraveyard => {
                src.controller == player
                    && st
                        .objects
                        .get(&src.id)
                        .is_some_and(|o| o.zone == crate::zones::Zone::Graveyard)
            }
            _ => false,
        };
        if !hit {
            return Vec::new();
        }
        vec![(
            None,
            EventFacts {
                player: Some(player),
                ..Default::default()
            },
            None,
        )]
    })
    .into_iter()
    .unzip();
    queue_matching(st, found, conds);
}

/// CR 701.57b. One discovery even when no match was found. Its
/// value is the announced N, independent of any exiled card's cost.
pub(crate) fn detect_discovered(st: &mut GameState, player: PlayerId, amount: u32) {
    detect_with(st, |_, src, t| match t {
        Trigger::Discovers(who) if who_matches(*who, player, src.controller) => {
            alloc::vec![(
                None,
                EventFacts {
                    player: Some(player),
                    amount,
                    ..Default::default()
                },
                None
            )]
        }
        _ => Vec::new(),
    });
}

/// CR 603.2c, 705.2 (2026-11-06). One event per called flip.
pub(crate) fn detect_coin_flip(st: &mut GameState, player: PlayerId, won: bool) {
    detect_with(st, |_, src, t| {
        if let Trigger::FlippedCoin { who, won: expected } = t
            && won == *expected
            && who_matches(*who, player, src.controller)
        {
            alloc::vec![(
                None,
                EventFacts {
                    player: Some(player),
                    amount: 1,
                    ..Default::default()
                },
                None
            )]
        } else {
            Vec::new()
        }
    });
}

/// CR 717.2c. Detect after applying the new level so its own
/// newly granted trigger can see the event (CR 603.10).
pub(crate) fn detect_class_level(st: &mut GameState, object: ObjectId, level: u8) {
    detect_with(st, |_, src, t| {
        if src.id == object && *t == Trigger::ClassLevelReached(level) {
            alloc::vec![(Some(object), EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    });
}

/// CR 709.5h–i. Only called for a newly gained designation. The
/// other door may now have the same trigger, but it did not unlock.
pub(crate) fn detect_unlocked(
    st: &mut GameState,
    player: PlayerId,
    object: ObjectId,
    door: crate::rooms::Door,
) {
    let Some(o) = st.objects.get(&object) else {
        return;
    };
    let Some(card) = o.room(&st.catalog) else {
        return;
    };
    let half = st.catalog.face(card, door.face());
    let fully =
        o.doors.left && o.doors.right && crate::layers::chars(st, object).has_subtype("Room");
    let (found, conds) = find_by_ability(st, battlefield_sources(st), |_, src, ability, t| {
        let hit = match t {
            Trigger::UnlockThisDoor => {
                src.id == object && st.catalog.printed_text(ability.card) == half
            }
            Trigger::FullyUnlockRoom => fully,
            _ => false,
        };
        if hit && src.controller == player {
            alloc::vec![(Some(object), EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    })
    .into_iter()
    .unzip();
    queue_matching(st, found, conds);
}

/// CR 715.2d–e. Check the chapter abilities the Saga has at the
/// observed event. Its last known abilities can matter on resolution.
fn is_final_chapter(st: &GameState, saga: &Characteristics, chapter: u32) -> bool {
    saga.has_subtype("Saga")
        && saga
            .abilities
            .iter()
            .filter_map(|&a| crate::sagas::chapter_of(st.catalog.ability(a)))
            .max()
            == Some(chapter)
}

/// CR 608.2p, 707.10b, 715.2d–e. Check the Saga just after
/// resolution, including a chapter copy or a departed Saga. Keep
/// this object as subject for current or last known values.
pub(crate) fn detect_chapter_resolved(
    st: &mut GameState,
    source: ObjectId,
    chapter: u32,
    last: Option<Characteristics>,
) {
    let current = st
        .objects
        .get(&source)
        .filter(|o| o.zone == crate::zones::Zone::Battlefield)
        .map(|_| chars(st, source));
    let Some(saga) = current.as_ref().or(last.as_ref()) else {
        return;
    };
    if !is_final_chapter(st, saga, chapter) {
        return;
    }
    let controller = saga.controller;
    detect_with(st, |_, src, t| {
        if *t == Trigger::FinalChapterResolves && src.controller == controller {
            alloc::vec![(Some(source), EventFacts::default(), last.clone())]
        } else {
            Vec::new()
        }
    });
}

/// CR 702.122e. A crew ability just resolved. Use the current
/// controller and abilities, including when already a creature.
pub(crate) fn detect_crewed(st: &mut GameState, object: ObjectId, count: u32) {
    detect_with(st, |st, src, t| {
        if src.id != object {
            return Vec::new();
        }
        let matches = match t {
            Trigger::BecomesCrewed => true,
            Trigger::FirstCrewedBy(n) if *n == count => {
                // CR 702.122e. NoteResolved includes this resolution.
                // Other crew abilities of the same permanent count too.
                let mut resolved=st.resolved_this_turn.iter().filter(|r| r.source==object
                    && matches!(st.catalog.ability(r.ability),AbilityDef::Activated{cost,..} if cost.crew.is_some()));
                resolved.next().is_some_and(|r| r.times == 1) && resolved.next().is_none()
            }
            _ => false,
        };
        if matches {
            alloc::vec![(Some(object), EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    });
}

/// CR 702.140d, 603.10. Check all abilities of the resulting
/// permanent, including its new component and repeated instances.
pub(crate) fn detect_mutated(st: &mut GameState, object: ObjectId) {
    detect_with(st, |_, src, t| {
        if src.id == object && *t == Trigger::Mutates {
            alloc::vec![(Some(object), EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    });
}

/// CR 702.112b. Becoming renowned is separate from receiving counters.
pub(crate) fn detect_renowned(st: &mut GameState, object: ObjectId) {
    let none = BTreeMap::new();
    detect_with(st, |st, src, t| {
        if let Trigger::BecomesRenowned(filter) = t
            && object_hit(st, &none, filter, object, src)
        {
            alloc::vec![(Some(object), EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    });
}

/// CR 701.37c, 603.10. Remember the original number,
/// including when placement was replaced or prohibited.
pub(crate) fn detect_monstrous(st: &mut GameState, object: ObjectId, amount: u32) {
    detect_with(st, |_, src, t| {
        if src.id == object && *t == Trigger::BecomesMonstrous {
            let facts = EventFacts {
                entry_x: Some(amount),
                ..EventFacts::default()
            };
            alloc::vec![(Some(object), facts, None)]
        } else {
            Vec::new()
        }
    });
}

fn detect_creature_action(
    st: &mut GameState,
    object: ObjectId,
    actor: &Characteristics,
    matching: impl Fn(&Trigger) -> Option<Who>,
) {
    if !actor.is(card_model::CardType::Creature) {
        return;
    }
    detect_with(st, |st, src, t| {
        if matching(t).is_some_and(|who| who_matches(who, actor.controller, src.controller)) {
            let lki = (!st.still_there(object)).then(|| actor.clone());
            alloc::vec![(Some(object), EventFacts::default(), lki)]
        } else {
            Vec::new()
        }
    });
}

/// One occurrence of a trigger event: its object ("it"), what else it carries, and the
/// object as it last existed if it is gone.
type Hit = (Option<ObjectId>, EventFacts, Option<Characteristics>);

/// CR 603.2c, 701.17. Make one group for a simultaneous mill,
/// even if the affected players order their graveyards separately.
pub(crate) fn detect_milled(st: &mut GameState, cards: &[ObjectId]) {
    use card_model::{CardType, MillFilter, MillGroup};
    if cards.is_empty() {
        return;
    }
    let milled: Vec<_> = cards
        .iter()
        .filter_map(|&id| {
            let o = st.objects.get(&id)?;
            let c = crate::layers::chars(st, id);
            Some((o.owner, c.is(CardType::Land), c.is(CardType::Creature)))
        })
        .collect();
    let sources = battlefield_sources(st)
        .into_iter()
        .chain(graveyard_sources(st, |t| {
            matches!(t, Trigger::MilledWhileInGraveyard { .. })
        }));
    let (found, conds) = find_occurrences(st, sources, |st, src, t| {
        let (who, cards, group) = match t {
            Trigger::Milled { who, cards, group } => (who, cards, group),
            Trigger::MilledWhileInGraveyard { who, cards }
                if st
                    .objects
                    .get(&src.id)
                    .is_some_and(|o| o.zone == crate::zones::Zone::Graveyard) =>
            {
                (who, cards, &MillGroup::Card)
            }
            _ => return Vec::new(),
        };
        let hit = |player, amount| {
            (
                None,
                EventFacts {
                    player,
                    amount,
                    ..EventFacts::default()
                },
                None,
            )
        };
        let mut out = Vec::new();
        let mut groups = BTreeMap::<PlayerId, u32>::new();
        let mut count = 0;
        for &(player, land, creature) in &milled {
            if !who_matches(*who, player, src.controller)
                || (*cards == MillFilter::Nonland && land)
                || (*cards == MillFilter::Creature && !creature)
            {
                continue;
            }
            match group {
                MillGroup::Card => out.push(hit(Some(player), 1)),
                MillGroup::Player => *groups.entry(player).or_default() += 1,
                MillGroup::Batch => count += 1,
            }
        }
        out.extend(groups.into_iter().map(|(p, n)| hit(Some(p), n)));
        if count > 0 {
            out.push(hit(None, count));
        }
        out
    })
    .into_iter()
    .unzip();
    queue_matching(st, found, conds);
}

/// Queue every ability of a permanent for each occurrence `hits` reports of one of its
/// trigger events: the occurrence's object ("it") and what else it carries.
fn detect_with(
    st: &mut GameState,
    hits: impl FnMut(&GameState, &Source<'_>, &Trigger) -> Vec<Hit>,
) {
    detect_with_cause(st, Cause::Other, hits);
}

/// [`detect_with`], for events that all have the same cause (CR 603.2d).
fn detect_with_cause(
    st: &mut GameState,
    cause: Cause,
    hits: impl FnMut(&GameState, &Source<'_>, &Trigger) -> Vec<Hit>,
) {
    let (found, conds): (Vec<_>, Vec<_>) = find_occurrences(st, battlefield_sources(st), hits)
        .into_iter()
        .unzip();
    let causes = alloc::vec![cause; found.len()];
    queue_caused(st, found, conds, causes, &BTreeMap::new(), None);
}

type Occurrence = (PendingTrigger, Option<Condition>);

/// Read a snapshot of abilities without queuing them. Most events use
/// the current battlefield. Sacrifice uses the one before the batch.
fn find_occurrences<'a>(
    st: &'a GameState,
    sources: impl IntoIterator<Item = Source<'a>>,
    mut hits: impl FnMut(&GameState, &Source<'_>, &Trigger) -> Vec<Hit>,
) -> Vec<Occurrence> {
    find_by_ability(st, sources, |st, src, _, t| hits(st, src, t))
}

fn find_by_ability<'a>(
    st: &'a GameState,
    sources: impl IntoIterator<Item = Source<'a>>,
    hits: impl FnMut(&GameState, &Source<'_>, AbilityId, &Trigger) -> Vec<Hit>,
) -> Vec<Occurrence> {
    find_caused(st, sources, |_| {}, hits)
}

/// D-2120. Report the matching branch once per retained occurrence.
/// Inspecting the ability afterward would lose this for "A or B".
fn find_caused<'a>(
    st: &'a GameState,
    sources: impl IntoIterator<Item = Source<'a>>,
    mut matched: impl FnMut(&Trigger),
    mut hits: impl FnMut(&GameState, &Source<'_>, AbilityId, &Trigger) -> Vec<Hit>,
) -> Vec<Occurrence> {
    let mut found = Vec::new();
    for src in sources {
        for &(ability, a) in &src.abilities {
            let AbilityDef::Triggered {
                when,
                intervening_if,
                ..
            } = a
            else {
                continue;
            };
            // CR 603.2c: an occurrence that two of the ability's events report triggers it
            // once (each event's own occurrences all count: two lifelinkers, two gains).
            // (Only events of one kind can report the same occurrence: a life gain and a
            // life loss of the same amount are two.)
            let mut union: Vec<(core::mem::Discriminant<Trigger>, Hit)> = Vec::new();
            let events =
                when.events_at(|time| crate::players::within_restriction(st, src.controller, time));
            for &t in &events {
                let kind = match t {
                    // D-151: the same gain or loss can also be the first.
                    Trigger::ActiveOpponentGainsLife(_)
                    | Trigger::FirstLife { gained: true, .. } => {
                        core::mem::discriminant(&Trigger::GainsLife(Who::Any))
                    }
                    Trigger::ActiveOpponentDraws(_) | Trigger::EnchantedPlayerDraws => {
                        core::mem::discriminant(&Trigger::Draws {
                            who: Who::Any,
                            nth: None,
                        })
                    }
                    Trigger::FirstLife { gained: false, .. } => {
                        core::mem::discriminant(&Trigger::LosesLife(Who::Any))
                    }
                    _ => core::mem::discriminant(t),
                };
                let mine = hits(st, &src, ability, t);
                let kept = if events.len() == 1 {
                    // The common case needs no union (and can have many equal
                    // occurrences when triggering once per individual counter).
                    mine
                } else {
                    let mut kept = Vec::new();
                    for (k, h) in mine.iter().enumerate() {
                        // The nth report of an occurrence by this event is new only if the
                        // earlier events of its kind reported it fewer than n times.
                        let nth = mine[..=k].iter().filter(|x| *x == h).count();
                        if union.iter().filter(|(d, x)| *d == kind && x == h).count() < nth {
                            kept.push(h.clone());
                        }
                    }
                    union.extend(kept.iter().map(|h| (kind, h.clone())));
                    kept
                };
                for (subject, facts, subject_lki) in kept {
                    matched(t);
                    found.push((
                        PendingTrigger {
                            token_group: Vec::new(),
                            remembered: src.remembered.clone(),
                            controller: src.controller,
                            source: src.id,
                            source_card: src.card,
                            ability,
                            source_lki: src.lki.clone(),
                            subject,
                            subject_lki,
                            facts,
                        },
                        intervening_if.clone(),
                    ));
                }
            }
        }
    }
    found
}

/// CR 603.10d. A control effect may reveal a printed ability as it
/// expires. Use the old abilities and controller for this event.
pub(crate) fn detect_lost_control(
    st: &mut GameState,
    id: ObjectId,
    now: PlayerId,
    before: &crate::layers::View,
) {
    let Some(old) = before.get(&id) else {
        // A permanent entering under another player's control
        // did not first exist under its owner's control.
        return;
    };
    if old.controller != st.object(id).last_controller || !st.in_game(old.controller) {
        return;
    }
    // D-2823. Even if the watcher changes controller in this same
    // batch, read its abilities and controller before any transfer.
    let opponent_gained = now != old.controller && st.in_game(now);
    let sources = before.iter().filter_map(|(&watcher, prior)| {
        if prior.controller != old.controller {
            return None;
        }
        let abilities: Vec<_> = prior
            .abilities
            .iter()
            .filter_map(|&ability| {
                let def = st.catalog.ability(ability);
                matches!(def,AbilityDef::Triggered{when,..} if
                    (watcher==id && when.watches_control_loss())
                    || (opponent_gained && matches!(when, Trigger::OpponentGainsControlFromYou))
                )
                .then_some((ability, def))
            })
            .collect();
        // A departed watcher no longer has a live face. The printed
        // ability still identifies the card supplying the trigger.
        let &(first, _) = abilities.first()?;
        let live = st.objects.get(&watcher);
        Some(Source {
            id: watcher,
            card: live.map_or(first.card, |_| st.face_card(watcher)),
            controller: prior.controller,
            abilities,
            lki: Some(prior.clone()),
            host: prior.attached_to,
            chosen: live.map(|o| o.chosen.clone()).unwrap_or_default(),
            remembered: Vec::new(),
            watched_player: None,
        })
    });
    let (found, conds): (Vec<_>, _) = find_occurrences(st, sources, |_, src, when| match when {
        Trigger::ControlChangedFromYou if src.id == id => vec![(None, EventFacts::default(), None)],
        Trigger::OpponentGainsControlFromYou if opponent_gained => vec![(
            Some(id),
            EventFacts {
                player: Some(now),
                ..Default::default()
            },
            Some(old.clone()),
        )],
        _ => Vec::new(),
    })
    .into_iter()
    .unzip();
    let causes = vec![Cause::LostControl; found.len()];
    queue_caused(st, found, conds, causes, &BTreeMap::new(), Some(before));
}

/// CR 603.10c, 701.3d. Read the trigger, controller, host and
/// additional triggers before the attachment ends. A host leaving
/// has already triggered this when state-based actions later clean
/// up the stale link. Phasing does not enter this path.
pub(crate) fn detect_unattached(st: &mut GameState, ends: impl Fn(ObjectId, ObjectId) -> bool) {
    if !st.zones.battlefield.iter().any(|&id| {
        st.object(id).attached_to.is_some_and(|host| {
            ends(id, host)
                && st
                    .objects
                    .get(&host)
                    .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield)
        })
    }) {
        return;
    }
    detect_with(st, |st, src, t| {
        if matches!(t, Trigger::BecomesUnattached)
            && let Some(host) = src.host
            && ends(src.id, host)
            && st
                .objects
                .get(&host)
                .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield)
        {
            vec![(
                Some(host),
                EventFacts::default(),
                Some(crate::copy::snapshot(st, host)),
            )]
        } else {
            Vec::new()
        }
    });
}

/// CR 603.10a: a source can see its own sacrifice and others in the same
/// batch. It may lose the ability or change controllers during that event.
pub(crate) fn before_sacrifices(
    st: &GameState,
    objects: &[(ObjectId, crate::replacement::MoveCause)],
    lki: &BTreeMap<ObjectId, Lki>,
) -> Vec<Occurrence> {
    if objects.is_empty() {
        return Vec::new();
    }
    find_occurrences(st, battlefield_sources(st), |st, src, t| {
        if matches!(t, Trigger::SacrificedFoodGroup) {
            let hit = objects.iter().any(|(id, _)| {
                lki.get(id).is_some_and(|old| {
                    old.controller == src.controller && old.chars.has_subtype("Food")
                })
            });
            return if hit {
                vec![(None, EventFacts::default(), None)]
            } else {
                Vec::new()
            };
        }
        if !matches!(t, Trigger::Sacrifices { .. } | Trigger::Exploited { .. }) {
            return Vec::new();
        }
        objects
            .iter()
            .filter_map(|&(id, cause)| {
                let old = lki.get(&id)?;
                let hit = match (t, cause) {
                    (Trigger::Sacrifices { who, what }, _) => {
                        who_matches(*who, old.controller, src.controller)
                            && object_hit(st, lki, what, id, src)
                    }
                    (
                        Trigger::Exploited {
                            your_creatures,
                            nontoken,
                        },
                        crate::replacement::MoveCause::Exploit {
                            source,
                            creature_controller,
                        },
                    ) => {
                        let by = if *your_creatures {
                            creature_controller == Some(src.controller)
                        } else {
                            source == src.id
                        };
                        by && (!*nontoken || !old.is_token)
                    }
                    _ => false,
                };
                if !hit {
                    return None;
                }
                Some((
                    Some(id),
                    EventFacts {
                        player: Some(old.controller),
                        amount: 1,
                        ..Default::default()
                    },
                    Some(old.chars.clone()),
                ))
            })
            .collect()
    })
}

/// CR 603.2c, 603.10, 122.6: match immediately after the whole placement
/// event, ahead of state-based actions (including opposite counters canceling).
fn detect_counters(st: &mut GameState, batch: &CounterPlacements) {
    let placements = &batch.objects;
    use card_model::{CounterHistory::*, CounterTrigger};
    // CR 122.6, 603.10. Sample all recipients together, before any
    // updated history can change a permanent's characteristics.
    let mut lore = Vec::new();
    let mut totals = Vec::new();
    for p in placements {
        if !st
            .objects
            .get(&p.object)
            .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield)
        {
            continue;
        }
        if p.kind == card_model::CounterKind::LORE
            && p.count > 0
            && let Some(by) = p.by
        {
            lore.push((by, p.object));
        }
        let recipient = chars(st, p.object);
        let plus = p.kind == card_model::CounterKind::PlusOne;
        if plus {
            totals.push((recipient.controller, PlusOnYourPermanents, p.count));
        }
        if let Some(by) = p.by
            && recipient.is(card_model::CardType::Creature)
        {
            totals.push((by, AnyOnCreatures, p.count));
            if plus {
                totals.push((by, PlusOnCreatures, p.count));
                if by == recipient.controller {
                    totals.push((by, PlusOnYourCreatures, p.count));
                }
            }
        }
    }
    if !lore.is_empty() && st.tracks_lore_placements() {
        crate::actions::execute(st, crate::actions::GameAction::RecordLorePlacements(lore));
    }
    if !totals.is_empty() {
        crate::actions::execute(st, crate::actions::GameAction::RecordCounterTotals(totals));
    }
    let lki = BTreeMap::new();
    detect_with(st, |st, src, t| {
        let mut out = Vec::new();
        if let Trigger::YouPutCounters { on } = t {
            let mut totals = BTreeMap::<ObjectId, u32>::new();
            for p in placements {
                if p.by == Some(src.controller)
                    && on
                        .as_ref()
                        .is_none_or(|filter| object_hit(st, &lki, filter, p.object, src))
                {
                    let total = totals.entry(p.object).or_default();
                    *total = total.saturating_add(p.count);
                }
            }
            for (object, amount) in totals {
                out.push((
                    Some(object),
                    EventFacts {
                        amount,
                        ..EventFacts::default()
                    },
                    None,
                ));
            }
            if on.is_none() {
                for (&(by, player), &amount) in &batch.players {
                    if by == src.controller {
                        out.push((
                            None,
                            EventFacts {
                                player: Some(player),
                                amount,
                                ..EventFacts::default()
                            },
                            None,
                        ));
                    }
                }
            }
            return out;
        }
        let Trigger::CountersPlaced {
            what,
            kind,
            by_you,
            how,
        } = t
        else {
            return out;
        };
        // Separate damage sources can put counters on the same recipient
        // simultaneously. Sum only the placements by the specified player.
        let mut recipients: BTreeMap<ObjectId, (u32, bool)> = BTreeMap::new();
        for p in placements {
            if kind.is_some_and(|k| p.kind != k)
                || (*by_you && p.by != Some(src.controller))
                || !object_hit(st, &lki, what, p.object, src)
            {
                continue;
            }
            let hit = || (Some(p.object), EventFacts::default(), None);
            match how {
                CounterTrigger::Group => {
                    out.push((None, EventFacts::default(), None));
                    break;
                }
                CounterTrigger::Each => out.extend((0..p.count).map(|_| hit())),
                CounterTrigger::Reaches(n) => {
                    if p.previous < *n && *n <= p.previous.saturating_add(p.count) {
                        out.push(hit());
                    }
                }
                CounterTrigger::OneOrMore | CounterTrigger::First => {
                    let (n, first) = recipients.entry(p.object).or_default();
                    *n = n.saturating_add(p.count);
                    *first |= if kind.is_some() { p.first } else { p.first_any };
                }
            }
        }
        for (id, (amount, first)) in recipients {
            if first || *how != CounterTrigger::First {
                out.push((
                    Some(id),
                    EventFacts {
                        amount,
                        ..EventFacts::default()
                    },
                    None,
                ));
            }
        }
        out
    });
}

/// CR 607.1, 701.20c. Reveal once for each applicable rule, even
/// when no ability matches. Each linked trigger observes its own
/// reveal only. A merged permanent can have several distinct rules.
pub(crate) fn reveal_first_draw(st: &mut GameState, player: PlayerId, card: ObjectId) {
    use card_model::{CardType, PlayerRule, RevealedDraw, Supertype};
    let own = player == st.turn.active;
    let applies = |a: &AbilityDef| {
        matches!(a, AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::RevealFirstDraw { own_turn },
            only_if: None,
        } if !own_turn || own)
    };
    let mut reveals = 0;
    let sources: Vec<_> = battlefield_sources(st)
        .into_iter()
        .filter(|src| {
            if src.controller != player {
                return false;
            }
            let count = src.abilities.iter().filter(|(_, a)| applies(a)).count();
            reveals += count;
            count > 0
        })
        .collect();
    if reveals == 0 {
        return;
    }
    let c = chars(st, card);
    let (found, conds) = find_by_ability(st, sources, |_, src, id, t| {
        let Trigger::RevealsFirstDraw(kind) = t else {
            return Vec::new();
        };
        let matches = match kind {
            RevealedDraw::Creature => c.is(CardType::Creature),
            RevealedDraw::BasicLand => {
                c.is(CardType::Land) && c.supertypes.contains(&Supertype::Basic)
            }
            RevealedDraw::Land => c.is(CardType::Land),
            RevealedDraw::Nonland => !c.is(CardType::Land),
        };
        if matches
            && src.abilities.iter().any(|(link, a)| {
                link.card == id.card && link.gained_from == id.gained_from && applies(a)
            })
        {
            vec![(None, EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    })
    .into_iter()
    .unzip();
    for _ in 0..reveals {
        st.emit(Event::Revealed {
            player,
            cards: vec![card],
        });
    }
    queue_matching(st, found, conds);
}

/// Things that happened to players in a batch: life gained and lost, cards drawn and
/// discarded, investigations.
fn detect_player_events(
    st: &mut GameState,
    events: &[Event],
    life: &LifeBatch,
    revealed_discards: &[ObjectId],
) {
    let relevant = events.iter().any(|e| {
        matches!(
            e,
            Event::LifeChanged { .. }
                | Event::BecameMonarch { .. }
                | Event::PlayerCountersPut { .. }
                | Event::Drew { .. }
                | Event::LandPlayed { .. }
                | Event::Discarded { .. }
                | Event::Investigated { .. }
        )
    });
    if !relevant && life.payments.is_empty() {
        return;
    }
    // CR 702.179d. Observe actual loss, including loss while
    // paying a cost. Damage that causes no life loss is irrelevant.
    let player = st.turn.active;
    if st.in_game(player)
        && (1..4).contains(&st.player(player).speed)
        && !st.player(player).speed_triggered_this_turn
        && events
            .iter()
            .any(|e| matches!(e,Event::LifeChanged{player:p,delta,..} if *p!=player&&*delta<0))
    {
        crate::actions::execute(st, crate::actions::GameAction::MarkSpeedTrigger { player });
        queue_inherent(st, player, AbilityId::SPEED_TRIGGER, None, None);
    }
    // Which card of the turn each draw was: the count is already past this batch.
    let mut ordinals: Vec<(PlayerId, u32)> = Vec::new();
    for e in events.iter().rev() {
        if let Event::Drew { player, .. } = e {
            let later = ordinals.iter().filter(|(p, _)| p == player).count() as u32;
            ordinals.push((*player, st.player(*player).drawn_this_turn - later));
        }
    }
    ordinals.reverse();
    let mut causes = Vec::new();
    let record = |event: &Trigger| {
        causes.push(match event {
            Trigger::DrawWhileInGraveyard { .. }
            | Trigger::Draws { .. }
            | Trigger::EnchantedPlayerDraws
            | Trigger::ActiveDraw(_)
            | Trigger::DrawStepCard { .. }
            | Trigger::ActiveOpponentDraws(_) => Cause::Draw,
            _ => Cause::Other,
        });
    };
    let mut sources = battlefield_sources(st);
    if !ordinals.is_empty() {
        sources.extend(graveyard_sources(st, |t| {
            matches!(t, Trigger::DrawWhileInGraveyard { .. })
        }));
    }
    let (found, conds) = find_caused(st, sources, record, |st, src, ability, t| {
        let amount = |amount: u32, player: PlayerId| EventFacts {
            player: Some(player),
            amount,
            ..EventFacts::default()
        };
        let mut out = Vec::new();
        match t {
            Trigger::PlayerCountersAdded { kind, own_turn } => {
                if !own_turn || src.controller == st.turn.active {
                    let n = events
                        .iter()
                        .filter_map(|e| match e {
                            Event::PlayerCountersPut { player, kind: k, n }
                                if *player == src.controller && k == kind =>
                            {
                                Some(*n)
                            }
                            _ => None,
                        })
                        .fold(0u32, u32::saturating_add);
                    if n > 0 {
                        out.push((None, amount(n, src.controller), None));
                    }
                }
            }
            Trigger::BecomesMonarch { who, began } => {
                if began.is_none_or(|w| {
                    st.monarch_at_turn_start
                        .is_some_and(|p| who_matches(w, p, src.controller))
                }) {
                    for e in events {
                        if let Event::BecameMonarch { player } = e
                            && who_matches(*who, *player, src.controller)
                        {
                            out.push((None, amount(1, *player), None));
                        }
                    }
                }
            }
            Trigger::OpponentsLoseLife => {
                if events.iter().any(|e| {
                    matches!(e, Event::LifeChanged { player, delta, .. }
                    if *delta < 0 && who_matches(Who::Opponent, *player, src.controller))
                }) {
                    out.push((None, EventFacts::default(), None));
                }
            }
            Trigger::OpponentsLoseExactly(n) => {
                // CR 119.2, 120.4, 603.2c. Several simultaneous
                // damage sources may produce one player's loss.
                // A simultaneous gain doesn't offset that loss.
                let mut losses = BTreeMap::<PlayerId, u32>::new();
                for e in events {
                    if let Event::LifeChanged { player, delta, .. } = e
                        && *delta < 0
                        && who_matches(Who::Opponent, *player, src.controller)
                    {
                        let total = losses.entry(*player).or_default();
                        *total = total.saturating_add(delta.unsigned_abs());
                    }
                }
                if losses.values().any(|loss| loss == n) {
                    out.push((None, EventFacts::default(), None));
                }
            }
            Trigger::PaysLife(who) => {
                for &(player, price) in &life.payments {
                    if who_matches(*who, player, src.controller) {
                        out.push((None, amount(price, player), None));
                    }
                }
            }
            Trigger::GainsLife(who) | Trigger::LosesLife(who) | Trigger::FirstLife { who, .. } => {
                let gain = matches!(
                    t,
                    Trigger::GainsLife(_) | Trigger::FirstLife { gained: true, .. }
                );
                let mut seen = Vec::new();
                for e in events {
                    if let Event::LifeChanged { player, delta, .. } = e
                        && (*delta > 0) == gain
                        && *delta != 0
                        && who_matches(*who, *player, src.controller)
                    {
                        if let Trigger::FirstLife { own_turn, .. } = t {
                            // Multiple simultaneous lifelinkers can give a player
                            // multiple gains (CR 119.9), but only one is first.
                            let (gained, lost) = life.before[player.index()];
                            let earlier = if gain { gained } else { lost };
                            if earlier
                                || (*own_turn && st.turn.active != *player)
                                || seen.contains(player)
                            {
                                continue;
                            }
                            seen.push(*player);
                        }
                        out.push((None, amount(delta.unsigned_abs(), *player), None));
                    }
                }
            }
            Trigger::Investigates { who, first_only } => {
                for e in events {
                    if let Event::Investigated {
                        player,
                        first_this_turn,
                    } = e
                        && (!first_only || *first_this_turn)
                        && who_matches(*who, *player, src.controller)
                    {
                        out.push((None, amount(1, *player), None));
                    }
                }
            }
            Trigger::PlaysLand {
                by,
                land: what,
                from,
            } => {
                for e in events {
                    if let Event::LandPlayed { player, land } = e
                        && who_matches(*by, *player, src.controller)
                        && let Some(o) = st.objects.get(land)
                        && from.is_none_or(|z| {
                            o.arrived.from == Some(crate::zones::Zone::from_affect(z))
                        })
                        && crate::layers::matches(
                            st,
                            what,
                            &chars(st, *land),
                            o,
                            src.id,
                            src.controller,
                        )
                    {
                        out.push((Some(*land), amount(1, *player), None));
                    }
                }
            }
            Trigger::ActiveOpponentDraws(what) | Trigger::ActiveOpponentGainsLife(what) => {
                // CR 603.2c. A player qualification applies once
                // per event, regardless of how many permanents match.
                let active = st.turn.active;
                if st.active_turn_of(src.controller, false) {
                    for e in events {
                        let n = match (t, e) {
                            (Trigger::ActiveOpponentDraws(_), Event::Drew { player, .. })
                                if *player == active =>
                            {
                                1
                            }
                            (
                                Trigger::ActiveOpponentGainsLife(_),
                                Event::LifeChanged { player, delta, .. },
                            ) if *player == active && *delta > 0 => delta.unsigned_abs(),
                            _ => continue,
                        };
                        if out.is_empty()
                            && !crate::layers::matching(st, what, src.id, src.controller)
                                .iter()
                                .any(|&id| crate::layers::controller_of(st, id) == active)
                        {
                            break;
                        }
                        out.push((None, amount(n, active), None));
                    }
                }
            }
            Trigger::EnchantedPlayerDraws => {
                // CR 113.7a, 121.2 (2026-11-06). The event fixes the
                // player even if the Aura later leaves the battlefield.
                if let Some(attached) = st.objects.get(&src.id).and_then(|o| o.attached_player) {
                    for &(player, _) in &ordinals {
                        if player == attached {
                            out.push((None, amount(1, player), None));
                        }
                    }
                }
            }
            Trigger::Draws { .. } | Trigger::DrawWhileInGraveyard { .. } => {
                // D-2469. Only this card's own graveyard return
                // watches from there. Count earlier draws normally.
                let (who, nth) = match t {
                    Trigger::Draws { who, nth } => (who, *nth),
                    Trigger::DrawWhileInGraveyard { who, nth }
                        if st
                            .objects
                            .get(&src.id)
                            .is_some_and(|o| o.zone == crate::zones::Zone::Graveyard) =>
                    {
                        (who, Some(*nth))
                    }
                    _ => return out,
                };
                for (player, ordinal) in &ordinals {
                    if who_matches(*who, *player, src.controller)
                        && nth.is_none_or(|n| n == *ordinal)
                    {
                        out.push((None, amount(1, *player), None));
                    }
                }
            }
            Trigger::ActiveDraw(n) => {
                for &(player, ordinal) in &ordinals {
                    if st.active_turn_of(player, true) && *n == ordinal {
                        out.push((None, amount(1, player), None));
                    }
                }
            }
            Trigger::DrawStepCard { who, first } => {
                for &(player, ordinal) in &ordinals {
                    let first_in_step = st.turn.step == Step::Draw
                        && player == st.turn.active
                        && ordinal.checked_sub(st.turn.draws_before_step) == Some(1);
                    if who_matches(*who, player, src.controller) && first_in_step == *first {
                        out.push((None, amount(1, player), None));
                    }
                }
            }
            Trigger::DiscardsMatching {
                who,
                types,
                not_types,
                subtypes,
                other,
                one_or_more,
                first,
            } => {
                use crate::zones::Zone;
                let mut groups = BTreeMap::<PlayerId, u32>::new();
                for e in events {
                    let Event::Discarded { player, card } = e else {
                        continue;
                    };
                    if !who_matches(*who, *player, src.controller) || *other && *card == src.id {
                        continue;
                    }
                    let hidden = matches!(st.object(*card).zone, Zone::Library | Zone::Hand);
                    if !types.is_empty() || !not_types.is_empty() || !subtypes.is_empty() {
                        // CR 701.9c. Undefined characteristics cannot
                        // satisfy even a negative type comparison.
                        if hidden && !revealed_discards.contains(card) {
                            continue;
                        }
                        let c = chars(st, *card);
                        if (!types.is_empty() && !types.iter().any(|ty| c.is(*ty)))
                            || not_types.iter().any(|ty| c.is(*ty))
                            || (!subtypes.is_empty() && !subtypes.iter().any(|t| c.has_subtype(t)))
                        {
                            continue;
                        }
                    }
                    if *one_or_more {
                        *groups.entry(*player).or_default() += 1;
                    } else {
                        // CR 608.2h. A copy instruction can outlive
                        // the card in its discard destination. Store
                        // only a model the event made public.
                        let last = st
                            .catalog
                            .ability(ability)
                            .copies_discarded_creature()
                            .then(|| {
                                let mut c = chars(st, *card);
                                c.copiable = Some(alloc::boxed::Box::new(
                                    crate::copy::token_values(st, *card),
                                ));
                                c
                            });
                        out.push(((!hidden).then_some(*card), amount(1, *player), last));
                    }
                }
                for (player, count) in groups {
                    if *first {
                        let p = st.player(player);
                        let total = if not_types.is_empty() {
                            p.discarded_this_turn
                        } else {
                            p.nonlands_discarded_this_turn
                        };
                        if total != count {
                            continue;
                        }
                    }
                    out.push((None, amount(count, player), None));
                }
            }
            Trigger::Discards(who) => {
                for e in events {
                    if let Event::Discarded { player, card } = e
                        && who_matches(*who, *player, src.controller)
                    {
                        let public = !matches!(
                            st.object(*card).zone,
                            crate::zones::Zone::Library | crate::zones::Zone::Hand
                        );
                        out.push((public.then_some(*card), amount(1, *player), None));
                    }
                }
            }
            _ => {}
        }
        out
    })
    .into_iter()
    .map(|(mut trigger, condition)| {
        // CR 400.7, 701.9. The event names the new object. Keep
        // only this player's matching public graveyard cards.
        if let AbilityDef::Triggered {
            when: Trigger::DiscardsMatching {
                one_or_more: true, ..
            },
            body: card_model::Body::Effect(mode),
            ..
        } = st.catalog.ability(trigger.ability)
            && mode.exile_discard_rule().is_some()
        {
            trigger.remembered = events
                .iter()
                .filter_map(|e| {
                    let Event::Discarded { player, card } = e else {
                        return None;
                    };
                    (*player == trigger.controller
                        && st.object(*card).zone == crate::zones::Zone::Graveyard
                        && !chars(st, *card).is(card_model::CardType::Land))
                    .then_some(*card)
                })
                .collect();
        }
        (trigger, condition)
    })
    .unzip();
    queue_caused(st, found, conds, causes, &BTreeMap::new(), None);
}

/// D-112: "whenever [who] create(s) a token / one or more tokens" — the tokens this batch
/// created (CR 111.2: their creator is the player they entered under), judged as they are on
/// the battlefield. Not a token a permanent spell's copy became (CR 111.13, 608.3f: it is
/// moved there, not created).
fn detect_tokens_created(st: &mut GameState, events: &[Event]) {
    let made: Vec<(ObjectId, PlayerId)> = events
        .iter()
        .filter_map(|e| match e {
            Event::TokenCreated {
                object, controller, ..
            } => Some((*object, *controller)),
            _ => None,
        })
        .collect();
    if made.is_empty() {
        return;
    }
    let none = BTreeMap::new();
    detect_with(st, |st, src, t| {
        let Trigger::TokensCreated {
            by,
            what,
            one_or_more,
        } = t
        else {
            return Vec::new();
        };
        let hits: Vec<(ObjectId, PlayerId)> = made
            .iter()
            .copied()
            .filter(|&(token, creator)| {
                who_matches(*by, creator, src.controller) && object_hit(st, &none, what, token, src)
            })
            .collect();
        if *one_or_more {
            match hits.first() {
                // "That many"; "that player" when one player made them all.
                Some(&(_, p)) => vec![(
                    None,
                    EventFacts {
                        player: hits.iter().all(|h| h.1 == p).then_some(p),
                        amount: hits.len() as u32,
                        ..EventFacts::default()
                    },
                    None,
                )],
                None => Vec::new(),
            }
        } else {
            hits.into_iter()
                .map(|(token, creator)| {
                    (
                        Some(token),
                        EventFacts {
                            player: Some(creator),
                            amount: 1,
                            ..EventFacts::default()
                        },
                        None,
                    )
                })
                .collect()
        }
    });
}

/// CR 509.1h–i: blockers were declared — `pairs` of (blocker, attacker). "Blocks" and
/// "becomes blocked" trigger once for a creature; "blocks [a creature]" once for each
/// pair; "attacks and isn't blocked" for each attacker left without a blocker.
pub(crate) fn detect_blocks(
    st: &mut GameState,
    defender: Option<PlayerId>,
    pairs: &[(ObjectId, ObjectId)],
) {
    detect_block_changes(st, defender, pairs, None);
}

/// CR 509.3c–d. A new pair can cause "becomes blocked by". Only
/// a previously unblocked attacker "becomes blocked" this way.
pub(crate) fn detect_entered_blockers(
    st: &mut GameState,
    pairs: &[(ObjectId, ObjectId)],
    new: &[ObjectId],
) {
    detect_block_changes(st, None, pairs, Some(new));
}

/// CR 603.2c, 701.14. A fight happens even if it deals no damage.
/// Simultaneous fights are one occurrence per matching ability.
pub(crate) fn detect_fights(st: &mut GameState, controllers: &[PlayerId]) {
    detect_with(st, |_, src, t| {
        if matches!(t, Trigger::YourCreaturesFight) && controllers.contains(&src.controller) {
            vec![(None, EventFacts::default(), None)]
        } else {
            Vec::new()
        }
    });
}

fn detect_block_changes(
    st: &mut GameState,
    defender: Option<PlayerId>,
    pairs: &[(ObjectId, ObjectId)],
    entered: Option<&[ObjectId]>,
) {
    // CR 802.4. Other defenders may have already declared, or may
    // still be about to declare. Neither group triggers here.
    let declaring = |player| entered.is_none() && defender.is_none_or(|d| d == player);
    let unblocked: Vec<ObjectId> = st
        .combat
        .as_ref()
        .map(|c| {
            c.attackers
                .iter()
                .filter(|a| declaring(a.defender) && a.blockers.is_empty())
                .map(|a| a.attacker)
                .collect()
        })
        .unwrap_or_default();
    let none = BTreeMap::new();
    let mut sources = battlefield_sources(st);
    if !unblocked.is_empty() && !st.zones.exile.is_empty() {
        sources.extend(card_zone_sources(st, crate::zones::Zone::Exile, |t| {
            matches!(t, Trigger::UnblockedWhileInExile(_))
        }));
    }
    let (found, conds) = find_occurrences(st, sources, |st, src, t| {
        let hit = |f: &ObjFilter, id: ObjectId| object_hit(st, &none, f, id, src);
        let each = |ids: &mut dyn Iterator<Item = ObjectId>, f: &ObjFilter| {
            let mut seen: Vec<ObjectId> = Vec::new();
            for id in ids {
                if !seen.contains(&id) && hit(f, id) {
                    seen.push(id);
                }
            }
            seen.into_iter()
                .map(|id| (Some(id), EventFacts::default(), None))
                .collect::<Vec<_>>()
        };
        // "Defending player" (CR 506.2): the player an attacker attacks.
        let defending = |hits: Vec<Hit>| -> Vec<Hit> {
            hits.into_iter()
                .map(|(it, mut facts, lki)| {
                    facts.player = it.and_then(|a| {
                        st.combat.as_ref().and_then(|c| {
                            c.attackers
                                .iter()
                                .find(|x| x.attacker == a)
                                .map(|x| x.defender)
                        })
                    });
                    (it, facts, lki)
                })
                .collect()
        };
        match t {
            // CR 509.3a,d. A creature entering blocking can
            // cause a becomes-blocked-by event. It wasn't declared
            // as a blocker, so it doesn't trigger its own blocks event.
            Trigger::EquippedBlocksOrBlockedByGroup => src
                .host
                .filter(|host| {
                    pairs.iter().any(|(blocker, attacker)| {
                        attacker == host || (entered.is_none() && blocker == host)
                    })
                })
                .map(|host| (Some(host), EventFacts::default(), None))
                .into_iter()
                .collect(),
            Trigger::Blocks(f) if entered.is_none() => each(&mut pairs.iter().map(|(b, _)| *b), f),
            Trigger::YourCreaturesBecomeBlocked
                if pairs.iter().any(|(_, a)| {
                    entered.is_none_or(|new| new.contains(a))
                        && chars(st, *a).controller == src.controller
                }) =>
            {
                vec![(None, EventFacts::default(), None)]
            }
            Trigger::BecomesBlocked(f) => defending(each(
                &mut pairs
                    .iter()
                    .map(|(_, a)| *a)
                    .filter(|a| entered.is_none_or(|new| new.contains(a))),
                f,
            )),
            Trigger::Unblocked(f) => defending(each(&mut unblocked.iter().copied(), f)),
            // CR 509.3g. Include creatures that entered attacking.
            // The defender must be the attacked player personally.
            Trigger::UnblockedAgainstPlayer(f) => defending(each(
                &mut st
                    .combat
                    .iter()
                    .flat_map(|c| &c.attackers)
                    .filter(|a| declaring(a.defender) && a.attacks_player() && !a.blocked)
                    .map(|a| a.attacker),
                f,
            )),
            Trigger::UnblockedWhileInExile(f)
                if st
                    .objects
                    .get(&src.id)
                    .is_some_and(|o| o.zone == crate::zones::Zone::Exile) =>
            {
                defending(each(&mut unblocked.iter().copied(), f))
            }
            // D-459, CR 509.3g. Include creatures put onto the
            // battlefield attacking but exclude planeswalker attacks.
            Trigger::UnblockedAttackOnYou
                if declaring(src.controller)
                    && st.active_turn_of(src.controller, false)
                    && st.combat.as_ref().is_some_and(|c| {
                        c.attackers.iter().any(|a| {
                            a.defender == src.controller && a.attacks_player() && !a.blocked
                        })
                    }) =>
            {
                vec![(
                    None,
                    EventFacts {
                        player: Some(st.turn.active),
                        ..EventFacts::default()
                    },
                    None,
                )]
            }
            // D-1737. "That creature" is the subject, whichever side
            // attacks. Entering blocking is only a becomes-blocked event.
            Trigger::BlocksOrBecomesBlockedByThis(other) => pairs
                .iter()
                .filter_map(|&(b, a)| {
                    let it = if hit(&ObjFilter::This, b) {
                        a
                    } else if entered.is_none() && hit(&ObjFilter::This, a) {
                        b
                    } else {
                        return None;
                    };
                    hit(other, it).then_some((Some(it), EventFacts::default(), None))
                })
                .collect(),
            Trigger::BlockedBy { attacker, blocker }
                if entered.is_none()
                    || !matches!(
                        blocker,
                        ObjFilter::This | ObjFilter::Host | ObjFilter::ThisMatching(_)
                    ) =>
            {
                pairs
                    .iter()
                    .filter(|(b, a)| hit(blocker, *b) && hit(attacker, *a))
                    .map(|(b, a)| {
                        // "It": the other creature.
                        let about_blocker = matches!(blocker, ObjFilter::This | ObjFilter::Host);
                        let it = if about_blocker { *a } else { *b };
                        (Some(it), EventFacts::default(), None)
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    })
    .into_iter()
    .map(|(mut trigger, condition)| {
        if let Some(host) = trigger.subject
            && matches!(
                st.catalog.ability(trigger.ability),
                AbilityDef::Triggered {
                    when: Trigger::EquippedBlocksOrBlockedByGroup,
                    ..
                }
            )
        {
            // CR 603.2c, 608.2d. A single trigger carries every
            // opposing creature in this occurrence to resolution.
            for &(blocker, attacker) in pairs {
                let id = if attacker == host {
                    blocker
                } else if blocker == host {
                    attacker
                } else {
                    continue;
                };
                if !trigger.remembered.contains(&id) {
                    trigger.remembered.push(id);
                }
            }
        }
        (trigger, condition)
    })
    .unzip();
    queue_matching(st, found, conds);
}

/// Damage that was dealt (one source, one recipient).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Dealt {
    source: ObjectId,
    target: DamageTarget,
    amount: u32,
    combat: bool,
}

/// Does the object `id` — a permanent, a spell, or something that left the battlefield in
/// this batch — satisfy `filter` for an ability of `src`?
fn object_hit(
    st: &GameState,
    lki: &BTreeMap<ObjectId, Lki>,
    filter: &ObjFilter,
    id: ObjectId,
    src: &Source<'_>,
) -> bool {
    let (c, facts) = if let Some(l) = lki.get(&id) {
        (
            l.chars.clone(),
            Facts {
                id,
                controller: l.controller,
                owner: l.owner,
                is_token: l.is_token,
                tapped: l.tapped,
                attacking: l.attacking,
                blocking: l.blocking,
                arrival: crate::layers::Arrival::of(st, l.arrived),
            },
        )
    } else if let Some(o) = st.objects.get(&id) {
        let c = chars(st, id);
        let (attacking, blocking) = crate::layers::combat_role(st, id);
        let facts = Facts {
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
    } else {
        // Nothing is known about it any more: only "this" and "the enchanted permanent"
        // can still be told.
        return match filter {
            ObjFilter::This | ObjFilter::ThisOr(_) => id == src.id,
            ObjFilter::Host => src.host == Some(id),
            ObjFilter::Remembered => src.remembered.contains(&id),
            ObjFilter::ThisMatchingOr { .. }
            | ObjFilter::Matching(_)
            | ObjFilter::ThisMatching(_)
            | ObjFilter::AnyOf(_) => false,
        };
    };
    // Only a permanent is "a creature you control" (a creature spell deals no damage, but
    // an instant must not match "a permanent").
    let on_battlefield = lki.contains_key(&id)
        || st
            .objects
            .get(&id)
            .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield);
    match filter {
        ObjFilter::ThisMatchingOr { .. } | ObjFilter::Matching(_) | ObjFilter::AnyOf(_)
            if !on_battlefield =>
        {
            false
        }
        ObjFilter::Matching(s)
            if s.combat_relation == Some(card_model::CombatRelation::RequiredToAttack) =>
        {
            if !st
                .combat
                .as_ref()
                .is_some_and(|combat| combat.required_attackers.contains(&id))
            {
                return false;
            }
            let mut plain = crate::chosen::bind(s, &src.chosen);
            plain.to_mut().combat_relation = None;
            crate::layers::matches_with_host(&plain, &c, facts, src.id, src.controller, src.host)
        }
        _ => filter_hit(
            filter,
            id,
            &c,
            facts,
            src.id,
            src.controller,
            src.host,
            &src.chosen,
            &src.remembered,
        ),
    }
}

/// CR 603.2c, 615.6. Use each player's total actually prevented
/// in this batch, including a batch where no damage was dealt.
pub(crate) fn detect_prevented(st: &mut GameState, prevented: &BTreeMap<PlayerId, u32>) {
    detect_with(st, |_, src, t| {
        if matches!(t, Trigger::DamagePreventedToYou)
            && let Some(&amount) = prevented.get(&src.controller)
            && amount > 0
        {
            vec![(
                None,
                EventFacts {
                    amount,
                    ..Default::default()
                },
                None,
            )]
        } else {
            Vec::new()
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum DamageGroup {
    Together,
    Controller(PlayerId),
}

/// CR 109.2, 608.2h. A permanent that has left can still deal
/// damage. Its old characteristics identify its controller and type.
fn damage_group(
    st: &GameState,
    id: ObjectId,
    by: card_model::GroupDealer,
    you: PlayerId,
    lki: &BTreeMap<ObjectId, Lki>,
    dealers: &BTreeMap<ObjectId, Characteristics>,
) -> Option<DamageGroup> {
    use card_model::GroupDealer;
    if by == GroupDealer::Any {
        return Some(DamageGroup::Together);
    }
    let fits = |c: &Characteristics| match by {
        GroupDealer::Any => Some(DamageGroup::Together),
        GroupDealer::YourCreatures(kind) => (c.controller == you
            && c.is(card_model::CardType::Creature)
            && kind.is_none_or(|t| c.has_subtype(t.name())))
        .then_some(DamageGroup::Together),
        GroupDealer::CreaturesOfType(t) => (c.is(card_model::CardType::Creature)
            && c.has_subtype(t.name()))
        .then_some(DamageGroup::Together),
        GroupDealer::YourPermanents(t) => {
            (c.controller == you && c.has_subtype(t.name())).then_some(DamageGroup::Together)
        }
        GroupDealer::OpponentsCreatures => (c.controller != you
            && c.is(card_model::CardType::Creature))
        .then_some(DamageGroup::Controller(c.controller)),
    };
    if let Some(last) = lki.get(&id) {
        fits(&last.chars)
    } else if st
        .objects
        .get(&id)
        .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield)
    {
        fits(&chars(st, id))
    } else {
        dealers
            .get(&id)
            .filter(|c| c.copiable.is_some())
            .and_then(fits)
    }
}

/// Damage triggers (CR 120, 510.3a), from all the damage one batch dealt — simultaneously
/// (CR 510.2).
fn detect_damage(
    st: &mut GameState,
    dealt: &[Dealt],
    lki: &BTreeMap<ObjectId, Lki>,
    dealers: &BTreeMap<ObjectId, Characteristics>,
    excess: &BTreeMap<ObjectId, u32>,
) {
    // CR 727.2. One trigger per controller in this batch, even if
    // several creatures they control hit the holder simultaneously.
    if let Some(holder) = st.initiative {
        let mut seen = Vec::new();
        for d in dealt {
            if !d.combat || d.amount == 0 || d.target != DamageTarget::Player(holder) {
                continue;
            }
            let current = st.still_there(d.source).then(|| chars(st, d.source));
            if let Some(c) = dealers
                .get(&d.source)
                .or_else(|| lki.get(&d.source).map(|x| &x.chars))
                .or(current.as_ref())
                && c.is(card_model::CardType::Creature)
                && !seen.contains(&c.controller)
            {
                let player = c.controller;
                seen.push(player);
                queue_for_player(
                    st,
                    holder,
                    AbilityId::INITIATIVE_TRANSFER,
                    player,
                    None,
                    None,
                );
            }
        }
    }
    // CR 726.2, 120.9. Once per creature actually dealing combat damage
    // to the monarch in this batch (including damage that doesn't cost life).
    if let Some(monarch) = st.monarch {
        let mut seen = Vec::new();
        for d in dealt {
            if !d.combat
                || d.amount == 0
                || d.target != DamageTarget::Player(monarch)
                || seen.contains(&d.source)
            {
                continue;
            }
            let gone = lki.get(&d.source).map(|l| l.chars.clone());
            let creature = gone.as_ref().map_or_else(
                || {
                    st.still_there(d.source)
                        && chars(st, d.source).is(card_model::CardType::Creature)
                },
                |c| c.is(card_model::CardType::Creature),
            );
            if creature {
                seen.push(d.source);
                queue_inherent(
                    st,
                    monarch,
                    AbilityId::MONARCH_TRANSFER,
                    Some(d.source),
                    gone,
                );
            }
        }
    }
    let mut found = Vec::new();
    let mut conds = Vec::new();
    let mut causes = Vec::new();
    let mut sources = battlefield_sources(st);
    // CR 113.6m. Search the graveyard only for qualifying combat events.
    if dealt
        .iter()
        .any(|d| d.combat && d.amount > 0 && matches!(d.target, DamageTarget::Player(_)))
    {
        sources.extend(graveyard_sources(st, |t| {
            matches!(t, Trigger::CombatDamageWhileInGraveyard { .. })
        }));
    }
    for src in sources {
        for &(ability, a) in &src.abilities {
            let AbilityDef::Triggered {
                when,
                intervening_if,
                ..
            } = a
            else {
                continue;
            };
            for t in
                when.events_at(|time| crate::players::within_restriction(st, src.controller, time))
            {
                if let Trigger::PlayersDamaged {
                    by,
                    opponents_only,
                    combat,
                } = t
                {
                    let mut groups =
                        BTreeMap::<DamageGroup, (u8, Vec<ObjectId>, Vec<Dealt>)>::new();
                    for d in dealt {
                        if let DamageTarget::Player(p) = d.target
                            && d.amount > 0
                            && (!opponents_only || p != src.controller)
                            && combat.is_none_or(|c| c == d.combat)
                            && let Some(group) =
                                damage_group(st, d.source, *by, src.controller, lki, dealers)
                        {
                            let (players, sources, hits) = groups.entry(group).or_default();
                            hits.push(*d);
                            *players |= 1 << p.0;
                            if group != DamageGroup::Together && !sources.contains(&d.source) {
                                sources.push(d.source);
                            }
                        }
                    }
                    for (group, (players, sources, hits)) in groups {
                        causes.push(Cause::Damage(hits));
                        let (remembered, departed_dealer_controllers) = match group {
                            DamageGroup::Together => (src.remembered.clone(), None),
                            DamageGroup::Controller(p) => {
                                let left = sources.iter().any(|id| !st.objects.contains_key(id));
                                (sources, Some(if left { 1 << p.0 } else { 0 }))
                            }
                        };
                        found.push(PendingTrigger {
                            token_group: Vec::new(),
                            remembered,
                            controller: src.controller,
                            source: src.id,
                            source_card: src.card,
                            ability,
                            source_lki: src.lki.clone(),
                            subject: None,
                            subject_lki: None,
                            facts: EventFacts {
                                damaged_players: Some(players),
                                departed_dealer_controllers,
                                amount: players.count_ones(),
                                ..EventFacts::default()
                            },
                        });
                        conds.push(intervening_if.clone());
                    }
                    continue;
                }
                // CR 120.9. The same grouping as DamageDone.
                // Keep the damage source as the subject this time.
                let dealer = matches!(t, Trigger::DamagedBySource | Trigger::OpponentSourceDamage);
                let simple = match t {
                    Trigger::OpponentDealsDamageToYou => Some(Trigger::Damage {
                        by: None,
                        to: DamageTo::Player(Who::You),
                        combat: None,
                        per: DamagePer::Each,
                    }),
                    Trigger::OpponentSourceDamage => Some(Trigger::Damage {
                        by: None,
                        to: DamageTo::Either {
                            player: Who::You,
                            permanent: ObjFilter::Matching(Selector {
                                controller: Who::You,
                                ..Selector::default()
                            }),
                        },
                        combat: None,
                        per: DamagePer::Each,
                    }),
                    Trigger::CombatDamageWhileInGraveyard { by, per }
                        if st
                            .objects
                            .get(&src.id)
                            .is_some_and(|o| o.zone == crate::zones::Zone::Graveyard) =>
                    {
                        Some(Trigger::combat_damage_to_player(by, *per))
                    }
                    Trigger::DamagedBySource => Some(Trigger::Damage {
                        by: None,
                        to: DamageTo::Permanent(ObjFilter::This),
                        combat: None,
                        per: DamagePer::Each,
                    }),
                    Trigger::ControlledSourceDamage(_) => Some(Trigger::Damage {
                        by: None,
                        to: DamageTo::Anything,
                        combat: None,
                        per: DamagePer::Source,
                    }),
                    Trigger::SourceDamage { to, combat, .. } => Some(Trigger::Damage {
                        by: None,
                        to: to.map_or(DamageTo::Anything, DamageTo::Player),
                        combat: *combat,
                        per: DamagePer::Each,
                    }),
                    _ => None,
                };
                let Trigger::Damage {
                    by,
                    to,
                    combat,
                    per,
                } = simple.as_ref().unwrap_or(t)
                else {
                    continue;
                };
                // D-1396. An acquired ability has no linked choice.
                // Capture the other seat now, before either player or
                // the source can leave during state-based actions.
                let pair = if *to == DamageTo::OneOfChosenPlayers && ability.gained_from.is_none() {
                    st.objects
                        .get(&src.id)
                        .and_then(|o| o.chosen(card_model::ChoiceOf::TwoPlayers))
                } else {
                    None
                };
                let other = |p: PlayerId| match pair {
                    Some(card_model::Chosen::TwoPlayers([a, b])) if p.0 == a => Some(PlayerId(b)),
                    Some(card_model::Chosen::TwoPlayers([a, b])) if p.0 == b => Some(PlayerId(a)),
                    _ => None,
                };
                // CR 608.2h. The dealer may no longer exist. Do not
                // substitute the controller of the resolving ability.
                let controller_of = |d: &Dealt| {
                    lki.get(&d.source)
                        .map(|l| l.controller)
                        .or_else(|| dealers.get(&d.source).map(|c| c.controller))
                        .or_else(|| {
                            st.objects
                                .get(&d.source)
                                .filter(|o| {
                                    matches!(
                                        o.zone,
                                        crate::zones::Zone::Battlefield | crate::zones::Zone::Stack
                                    ) || o.emblem.is_some()
                                })
                                .map(|_| crate::layers::controller_of(st, d.source))
                        })
                };
                // CR 201.5a. Multiple spells can grant the same trigger
                // to a permanent, each with a different caster.
                let granting_caster = if *to == DamageTo::GrantingCaster {
                    ability.gained_from.and_then(|source| {
                        st.continuous
                            .iter()
                            .filter(|e| {
                                e.source == ObjectId(source) && e.affected.contains(&src.id)
                            })
                            .find_map(|e| e.granting_caster)
                    })
                } else {
                    None
                };
                let hits = dealt.iter().filter(|d| {
                    if matches!(per, DamagePer::Excess { .. })
                        && !matches!(d.target,DamageTarget::Object(o) if excess.contains_key(&o))
                    {
                        return false;
                    }
                    if matches!(t, Trigger::SourceDamage { other: true, .. }) && d.source == src.id
                    {
                        return false;
                    }
                    let required = match t {
                        Trigger::OpponentSourceDamage | Trigger::OpponentDealsDamageToYou => {
                            Who::Opponent
                        }
                        Trigger::ControlledSourceDamage(_) => Who::You,
                        Trigger::SourceDamage { by, .. } => *by,
                        _ => Who::Any,
                    };
                    if required != Who::Any
                        && !controller_of(d)
                            .is_some_and(|player| who_matches(required, player, src.controller))
                    {
                        return false;
                    }
                    // CR 120.8, 608.2h. Use the same source identity as
                    // the controller check, including a departed dealer.
                    if let Trigger::ControlledSourceDamage(color) = t {
                        let colors = lki
                            .get(&d.source)
                            .map(|l| &l.chars)
                            .or_else(|| dealers.get(&d.source));
                        return d.amount > 0
                            && colors.map_or_else(
                                || {
                                    st.still_there(d.source)
                                        && chars(st, d.source).colors.contains(color)
                                },
                                |c| c.colors.contains(color),
                            );
                    }
                    combat.is_none_or(|c| c == d.combat)
                        && by.as_ref().is_none_or(|f| {
                            // CR 608.2h. A sacrificed creature can
                            // deal damage. Its characteristics alone
                            // establish the type, not battlefield
                            // status, ownership or combat conditions.
                            object_hit(st, lki, f, d.source, &src)
                            || dealers.get(&d.source).is_some_and(|c| {
                                // D-597, D-1193. Only battlefield LKI
                                // identifies a permanent (CR 109.2).
                                c.copiable.is_some()
                                    && matches!(f, ObjFilter::Matching(s)
                                    if *s == Selector::default()
                                        || (c.is(card_model::CardType::Creature)
                                            && *s == Selector {
                                                types: alloc::vec![card_model::CardType::Creature],
                                                ..Selector::default()
                                            }))
                            })
                        })
                        && match (to, d.target) {
                            (DamageTo::Anything, _) => true,
                            (DamageTo::OneOfChosenPlayers, DamageTarget::Player(p)) => {
                                other(p).is_some()
                            }
                            (DamageTo::EnchantedPlayer, DamageTarget::Player(p)) => {
                                st.objects.get(&src.id).and_then(|o| o.attached_player) == Some(p)
                            }
                            (DamageTo::GrantingCaster, DamageTarget::Player(p)) => {
                                granting_caster == Some(p)
                            }
                            (DamageTo::RememberedPlayer, DamageTarget::Player(p)) => {
                                src.watched_player == Some(p)
                            }
                            (DamageTo::PlayerWithMoreLands, DamageTarget::Player(p)) => {
                                // CR 603.2. Part of the triggering event,
                                // so compare now only, for this recipient.
                                let lands = Selector {
                                    controller: Who::You,
                                    types: alloc::vec![card_model::CardType::Land],
                                    ..Selector::default()
                                };
                                count_matching(st, &lands, src.id, p, None)
                                    > count_matching(st, &lands, src.id, src.controller, None)
                            }
                            (DamageTo::Player(w), DamageTarget::Player(p)) => {
                                who_matches(*w, p, src.controller)
                            }
                            (DamageTo::Permanent(f), DamageTarget::Object(o))
                            | (DamageTo::Either { permanent: f, .. }, DamageTarget::Object(o)) => {
                                object_hit(st, lki, f, o, &src)
                            }
                            (DamageTo::Either { player: w, .. }, DamageTarget::Player(p)) => {
                                who_matches(*w, p, src.controller)
                            }
                            _ => false,
                        }
                });
                // One trigger for each source and recipient, for each recipient, or for
                // each source; "that much" is the damage of the sources asked for
                // (CR 120.9). `None`: several different ones.
                struct Group {
                    source: ObjectId,
                    controller: Option<PlayerId>,
                    one_source: bool,
                    sources: Vec<ObjectId>,
                    hits: Vec<Dealt>,
                    target: Option<DamageTarget>,
                    amount: u32,
                }
                let mut groups: Vec<Group> = Vec::new();
                for d in hits {
                    // "That player" is the opponent at the hit.
                    // Keep individual sources separate even if the
                    // same player controls several of them.
                    let controller = if *per == DamagePer::SourceController
                        || matches!(t, Trigger::OpponentDealsDamageToYou)
                    {
                        let Some(controller) = controller_of(d) else {
                            continue;
                        };
                        Some(controller)
                    } else {
                        None
                    };
                    let same = |g: &Group| match per {
                        DamagePer::SourceController => g.controller == controller,
                        DamagePer::Each => g.source == d.source && g.target == Some(d.target),
                        DamagePer::Excess { together: true } => true,
                        DamagePer::Excess { together: false }
                        | DamagePer::Recipient
                        | DamagePer::RecipientWithSources => g.target == Some(d.target),
                        DamagePer::Source => g.source == d.source,
                    };
                    match groups.iter_mut().find(|g| same(g)) {
                        Some(g) => {
                            g.amount += d.amount;
                            g.one_source &= g.source == d.source;
                            g.hits.push(*d);
                            if *per == DamagePer::RecipientWithSources
                                && !g.sources.contains(&d.source)
                            {
                                g.sources.push(d.source);
                            }
                            if g.target != Some(d.target) {
                                g.target = None;
                            }
                        }
                        None => groups.push(Group {
                            source: d.source,
                            controller,
                            one_source: true,
                            hits: vec![*d],
                            sources: if *per == DamagePer::RecipientWithSources {
                                vec![d.source]
                            } else {
                                Vec::new()
                            },
                            target: Some(d.target),
                            amount: d.amount,
                        }),
                    }
                }
                for g in groups {
                    if let Trigger::SourceDamage {
                        amount: Some((cmp, n)),
                        ..
                    } = t
                        && !cmp.holds(g.amount, *n)
                    {
                        continue;
                    }
                    causes.push(Cause::Damage(g.hits));
                    let amount = match (per, g.target) {
                        (DamagePer::Excess { together: true }, _) => 0,
                        (DamagePer::Excess { together: false }, Some(DamageTarget::Object(o))) => {
                            excess[&o]
                        }
                        _ => g.amount,
                    };
                    // "It": the permanent dealt damage; for damage to a player, the
                    // source (if there was just one).
                    let (subject, player) = match g.target {
                        // D-1026. A trigger grouped by source
                        // identifies that dealer even when it hit
                        // a single permanent and no player.
                        _ if matches!(per, DamagePer::Excess { together: true }) => (None, None),
                        _ if dealer => (Some(g.source), None),
                        _ if g.controller.is_some() => (None, g.controller),
                        Some(DamageTarget::Object(_)) if *per == DamagePer::Source => {
                            (Some(g.source), None)
                        }
                        Some(DamageTarget::Object(o)) => (Some(o), None),
                        Some(DamageTarget::Player(p)) => {
                            (g.one_source.then_some(g.source), Some(p))
                        }
                        None => (Some(g.source), None),
                    };
                    found.push(PendingTrigger {
                        token_group: Vec::new(),
                        remembered: if *per == DamagePer::RecipientWithSources {
                            g.sources
                        } else {
                            src.remembered.clone()
                        },
                        controller: src.controller,
                        source: src.id,
                        source_card: src.card,
                        ability,
                        source_lki: src.lki.clone(),
                        subject,
                        // CR 608.2h. A permanent can change hands
                        // before resolution. Its departure supplies
                        // LKI normally. A spell finishes resolving
                        // before the trigger can go on the stack.
                        subject_lki: subject.and_then(|id| {
                            if dealer {
                                dealers
                                    .get(&id)
                                    .cloned()
                                    .or_else(|| lki.get(&id).map(|l| l.chars.clone()))
                                    .or_else(|| {
                                        st.objects
                                            .get(&id)
                                            .filter(|o| o.zone != crate::zones::Zone::Battlefield)
                                            .map(|_| chars(st, id))
                                    })
                            } else {
                                dealers.get(&id).filter(|c| c.copiable.is_some()).cloned()
                            }
                        }),
                        facts: EventFacts {
                            player,
                            source_chosen_player: player.and_then(other),
                            source_owner: if matches!(a, AbilityDef::Triggered {
                                body: card_model::Body::Effect(mode), ..
                            } if mode.marked_exile_loss().is_some())
                            {
                                st.objects
                                    .get(&src.id)
                                    .map(|o| o.owner)
                                    .or_else(|| lki.get(&src.id).map(|l| l.owner))
                            } else {
                                None
                            },
                            amount,
                            ..EventFacts::default()
                        },
                    });
                    conds.push(intervening_if.clone());
                }
            }
        }
    }
    queue_caused(st, found, conds, causes, lki, None);
}

/// "Whenever [a player] attacks [with N or more creatures]" (CR 508.1): once for the
/// declaration.
fn detect_player_attacks(st: &mut GameState, attackers: &[ObjectId]) {
    if attackers.is_empty() {
        return;
    }
    let active = st.turn.active;
    let none = BTreeMap::new();
    // CR 603.7b. A one-shot "when you next attack" is consumed as
    // the nonempty declaration occurs, before any response or counter.
    let mut fired = Vec::new();
    let waiting = st
        .delayed
        .iter()
        .filter(|d| {
            !d.every_time
                && d.from_turn <= st.turn.turn_number
                && d.controller == active
                && matches!(
                    st.catalog.ability(d.ability),
                    AbilityDef::Triggered {
                        when: Trigger::PlayerAttacks {
                            by: Who::You,
                            with: None,
                            at_least: 1
                        },
                        ..
                    }
                )
        })
        .map(|d| {
            fired.push(d.id);
            delayed_source(st, d)
        });
    let mut sources = battlefield_sources(st);
    if !st.zones.command.is_empty() {
        // CR 113.6b, 508.3c. Include only abilities that explicitly
        // watch a declaration from the command zone, once per attack.
        sources.extend(card_zone_sources(st, crate::zones::Zone::Command, |t| {
            matches!(t, Trigger::PlayerAttacks { .. })
        }));
    }
    let sources = sources.into_iter().chain(waiting);
    let mut groups = BTreeMap::new();
    let (mut found, conds): (Vec<_>, Vec<_>) =
        find_by_ability(st, sources, |st, src, ability, t| {
            let Trigger::PlayerAttacks { by, with, at_least } = t else {
                return Vec::new();
            };
            let mut group = Vec::new();
            // CR 508.3c. Preserve a filtered group for both the
            // trigger's instructions and the cause of any extra triggers.
            let keep = with.is_some();
            let counted = attackers
                .iter()
                .filter(|&&a| {
                    with.as_ref().is_none_or(|s| {
                        // CR 303.4e, 508.3c (2026-11-06). A count of
                        // attachments alone cannot tell who controls them.
                        if matches!(
                            s.attachment,
                            Some(card_model::AttachmentFilter::EnchantedBy { .. })
                        ) {
                            crate::layers::matches(
                                st,
                                s,
                                &chars(st, a),
                                st.object(a),
                                src.id,
                                src.controller,
                            )
                        } else {
                            object_hit(st, &none, &ObjFilter::Matching(s.clone()), a, src)
                        }
                    })
                })
                .inspect(|&&id| {
                    if keep {
                        group.push(id);
                    }
                })
                .count() as u32;
            if who_matches(*by, active, src.controller) && counted >= (*at_least).max(1) {
                if keep {
                    groups.insert((src.id, ability), group);
                }
                vec![(
                    None,
                    EventFacts {
                        player: Some(active),
                        amount: counted,
                        ..EventFacts::default()
                    },
                    None,
                )]
            } else {
                Vec::new()
            }
        })
        .into_iter()
        .unzip();
    for id in fired {
        crate::actions::execute(st, crate::actions::GameAction::RemoveDelayed { id });
    }
    let causes = found
        .iter_mut()
        .map(|trigger| {
            let attackers = groups
                .get(&(trigger.source, trigger.ability))
                .map_or(attackers, Vec::as_slice);
            if st
                .catalog
                .ability(trigger.ability)
                .measures_declared_attackers()
            {
                trigger.remembered = attackers.to_vec();
            }
            Cause::Attacked(attackers.to_vec())
        })
        .collect();
    queue_caused(st, found, conds, causes, &BTreeMap::new(), None);
}

/// CR 702.29c: `player` cycled `card` (now wherever the discard put it). "Whenever [a
/// player] cycles a card" is watched from the battlefield; "when you cycle this card"
/// triggers from the zone the card went to.
fn detect_cycled(st: &mut GameState, player: PlayerId, card: ObjectId, x: u32) {
    let mut sources = battlefield_sources(st);
    if st.objects.contains_key(&card) {
        sources.push(Source {
            watched_player: None,
            id: card,
            card: st.face_card(card),
            controller: player,
            abilities: abilities(st, card),
            lki: None,
            host: None,
            chosen: st.object(card).chosen.clone(),
            remembered: Vec::new(),
        });
    }
    let mut found = Vec::new();
    let mut conds = Vec::new();
    for src in sources {
        for &(ability, a) in &src.abilities {
            let AbilityDef::Triggered {
                when,
                intervening_if,
                ..
            } = a
            else {
                continue;
            };
            for t in
                when.events_at(|time| crate::players::within_restriction(st, src.controller, time))
            {
                let hit = match t {
                    Trigger::Cycles { this: true, .. } => src.id == card,
                    Trigger::Cycles { by, this: false } => {
                        src.id != card && who_matches(*by, player, src.controller)
                    }
                    _ => false,
                };
                if hit {
                    found.push(PendingTrigger {
                        token_group: Vec::new(),
                        remembered: src.remembered.clone(),
                        controller: src.controller,
                        source: src.id,
                        source_card: src.card,
                        ability,
                        source_lki: src.lki.clone(),
                        subject: Some(card),
                        subject_lki: None,
                        facts: EventFacts {
                            entry_x: (src.id == card && x > 0).then_some(x),
                            ..Default::default()
                        },
                    });
                    conds.push(intervening_if.clone());
                }
            }
        }
    }
    queue_matching(st, found, conds);
}

/// CR 603.11. Check the source when the play completes. In particular,
/// a permanent sacrificed to cast the spell no longer has this trigger.
pub(crate) fn detect_linked_play(
    st: &mut GameState,
    source: ObjectId,
    permission: AbilityId,
    player: PlayerId,
) {
    let sources = battlefield_sources(st)
        .into_iter()
        .filter(|s| s.id == source);
    let occurrences = find_by_ability(st, sources, |st, _, id, t| {
        if matches!(t, Trigger::PlayedLinkedCard)
            && st.catalog.printed_text(id.card) == st.catalog.printed_text(permission.card)
        {
            alloc::vec![(
                None,
                EventFacts {
                    player: Some(player),
                    ..EventFacts::default()
                },
                None
            )]
        } else {
            Vec::new()
        }
    });
    let (found, conds) = occurrences.into_iter().unzip();
    queue_matching(st, found, conds);
}

/// "Whenever [a player] casts a spell" triggers (at CR 601.2i), and the spell's own "when
/// you cast this spell" (storm, CR 702.40a).
pub(crate) fn detect_cast(
    st: &mut GameState,
    caster: PlayerId,
    spell: ObjectId,
    paid_from: crate::mana::PaidFrom,
    paid_sources: &[ObjectId],
) {
    detect_spell(st, caster, spell, false, paid_from, paid_sources);
}

/// "Whenever you cast or copy [a spell]": `player` put `copy`, a copy of a spell, on the
/// stack (CR 707.10; a copy isn't cast, so nothing else triggers).
pub(crate) fn detect_copy(st: &mut GameState, player: PlayerId, copy: ObjectId) {
    detect_spell(st, player, copy, true, Default::default(), &[]);
}

/// "Whenever this permanent becomes the target of a spell or ability" (ward, CR 702.21a):
/// the spell or ability `stack` was put on the stack with these targets, or has them as new
/// targets (D-089). One event per permanent, however many times it is targeted (CR 603.2c).
pub(crate) fn detect_becomes_target(
    st: &mut GameState,
    stack: ObjectId,
    targets: &[crate::stack::Target],
) {
    let Some(so) = st.stack_object(stack) else {
        return;
    };
    let (by_player, spell) = (so.controller, so.kind == crate::stack::StackKind::Spell);
    let activated = matches!(
        so.kind,
        crate::stack::StackKind::Ability {
            triggered: false,
            ..
        }
    );
    let mut seen: Vec<ObjectId> = Vec::new();
    let mut targeted_spells = Vec::new();
    let mut found = Vec::new();
    let mut conds = Vec::new();
    for t in targets {
        let crate::stack::Target::Object(id) = *t else {
            continue;
        };
        if !st
            .objects
            .get(&id)
            .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield)
        {
            if st
                .stack_object(id)
                .is_some_and(|s| s.kind == crate::stack::StackKind::Spell)
                && !targeted_spells.contains(&id)
            {
                targeted_spells.push(id);
            }
            continue;
        }
        if seen.contains(&id) {
            continue;
        }
        seen.push(id);
        let controller = crate::layers::controller_of(st, id);
        for (ability, a) in abilities(st, id) {
            let AbilityDef::Triggered {
                when,
                intervening_if,
                ..
            } = a
            else {
                continue;
            };
            let hit = when
                .events_at(|time| crate::players::within_restriction(st, controller, time))
                .iter()
                .any(|e| match e {
                    Trigger::Ward => {
                        by_player != controller
                            && !(crate::players::creature_ward_disabled(st, controller)
                                && chars(st, id).is(card_model::CardType::Creature))
                    }
                    Trigger::FirstTargetThisTurn { valiant } => {
                        let prior = &st.object(id).targeted_by_this_turn;
                        if *valiant {
                            by_player == controller && !prior.contains(&controller)
                        } else {
                            prior.is_empty()
                        }
                    }
                    Trigger::BecomesTarget { by, only_spells } => {
                        (!*only_spells || spell) && who_matches(*by, by_player, controller)
                    }
                    _ => false,
                });
            if hit {
                found.push(PendingTrigger {
                    token_group: Vec::new(),
                    remembered: Vec::new(),
                    controller,
                    source: id,
                    source_card: st.face_card(id),
                    ability,
                    source_lki: None,
                    // "That spell or ability".
                    subject: Some(stack),
                    subject_lki: None,
                    // "That player": its controller.
                    facts: EventFacts {
                        player: Some(by_player),
                        ..EventFacts::default()
                    },
                });
                conds.push(intervening_if.clone());
            }
        }
    }
    if !seen.is_empty()
        || !targeted_spells.is_empty()
        || targets
            .iter()
            .any(|t| matches!(t, crate::stack::Target::Player(_)))
    {
        // CR 601.2c, 603.2c. Use the same distinct new targets
        // as ward. D-1078 also watches the player controlling the ability.
        let none = BTreeMap::new();
        for (pending, condition) in find_occurrences(st, battlefield_sources(st), |st, src, t| {
            if matches!(t, Trigger::YourAbilityTargetsPlayerOrPermanent) {
                // CR 115.1c-d, 603.2c, 603.2e and 707.10. Include copies,
                // deduplicating players as well as battlefield objects.
                if spell || by_player != src.controller {
                    return Vec::new();
                }
                let players = st
                    .players
                    .iter()
                    .filter(|p| targets.contains(&crate::stack::Target::Player(p.id)))
                    .count();
                return alloc::vec![(None, EventFacts::default(), None); seen.len()+players];
            }
            if matches!(t, Trigger::CreaturesTargetedByActivation) {
                // CR 603.2c, 707.10. A copy is still an activated
                // ability. Only newly acquired targets participate.
                if activated
                    && seen.iter().any(|&id| {
                        let c = chars(st, id);
                        c.controller == src.controller && c.is(card_model::CardType::Creature)
                    })
                {
                    return alloc::vec![(None, EventFacts::default(), None)];
                }
                return Vec::new();
            }
            // CR 603.2c, 603.2e. A spell is its own targetable
            // object. An ability of a creature is not a creature spell.
            if matches!(t, Trigger::OpponentTargetsCreatureOrSpell) {
                if src.controller == by_player {
                    return Vec::new();
                }
                let count = seen
                    .iter()
                    .chain(&targeted_spells)
                    .filter(|&&id| {
                        let c = chars(st, id);
                        c.controller == src.controller && c.is(card_model::CardType::Creature)
                    })
                    .count();
                return alloc::vec![(Some(stack), EventFacts {player:Some(by_player),..EventFacts::default()}, None);count];
            }
            if let Trigger::OpponentTargets { what, also_you } = t {
                if src.controller == by_player {
                    return Vec::new();
                }
                let you =
                    *also_you && targets.contains(&crate::stack::Target::Player(src.controller));
                let count = seen
                    .iter()
                    .filter(|&&id| object_hit(st, &none, what, id, src))
                    .count()
                    + usize::from(you);
                return alloc::vec![(Some(stack), EventFacts {player:Some(by_player),..EventFacts::default()}, None);count];
            }
            let Trigger::PermanentTargeted { what, by, source } = t else {
                return Vec::new();
            };
            use card_model::TargetingSource;
            let matches_source = match source {
                TargetingSource::SpellOrAbility => true,
                TargetingSource::Spell => spell,
                TargetingSource::InstantOrSorcery => {
                    spell && {
                        let c = chars(st, stack);
                        c.is(card_model::CardType::Instant) || c.is(card_model::CardType::Sorcery)
                    }
                }
            };
            if !matches_source || !who_matches(*by, by_player, src.controller) {
                return Vec::new();
            }
            seen.iter()
                .copied()
                .filter(|&id| object_hit(st, &none, what, id, src))
                .map(|id| {
                    (
                        Some(id),
                        EventFacts {
                            player: Some(by_player),
                            ..EventFacts::default()
                        },
                        None,
                    )
                })
                .collect()
        }) {
            found.push(pending);
            conds.push(condition);
        }
    }
    // D-1773. Count the event even if no ability saw it.
    // Partial or abandoned target choices never reach this point.
    for object in seen {
        if !st.object(object).targeted_by_this_turn.contains(&by_player) {
            crate::actions::execute(
                st,
                crate::actions::GameAction::NoteTargeted {
                    object,
                    by: by_player,
                },
            );
        }
    }
    queue_matching(st, found, conds);
}

fn detect_spell(
    st: &mut GameState,
    caster: PlayerId,
    spell: ObjectId,
    copied: bool,
    paid_from: crate::mana::PaidFrom,
    paid_sources: &[ObjectId],
) {
    let spell_chars = chars(st, spell);
    let mut found = Vec::new();
    let mut conds = Vec::new();
    // One-shot cast triggers are consumed when found, before
    // priority. They do not see copies put directly on the stack.
    let mut fired = Vec::new();
    let waiting = st
        .delayed
        .iter()
        .filter(|d| {
            !copied
                && !d.every_time
                && d.from_turn <= st.turn.turn_number
                && st.in_game(d.controller)
                && matches!(st.catalog.ability(d.ability), AbilityDef::Triggered { when, .. }
                    if matches!(when, Trigger::Cast { .. } | Trigger::CastRememberedCard
                        | Trigger::NextCastOrActivateWithX)
                    || when.watches_spell_or_loyalty())
        })
        .map(|d| (delayed_source(st, d), Some(d)));
    // D-1299. By the time the event occurs a card being cast is
    // on the stack, so only other spells can cause the trigger.
    let command = if copied || st.zones.command.is_empty() {
        Vec::new()
    } else {
        card_zone_sources(st, crate::zones::Zone::Command, |t| {
            matches!(t, Trigger::Cast { .. })
        })
    };
    let suspended = if copied || st.zones.exile.is_empty() {
        Vec::new()
    } else {
        card_zone_sources(st, crate::zones::Zone::Exile, |t| {
            matches!(
                t,
                Trigger::WhileSuspended(
                    card_model::SuspendedEvent::OpponentCastRemove
                        | card_model::SuspendedEvent::OpponentCastMayAdd
                )
            )
        })
    };
    // CR 601.2i, 702.85a. Read the spell's actual abilities
    // (including grants). Multiple instances are still one cast.
    let on_spell = if copied {
        Vec::new()
    } else {
        abilities(st, spell)
    };
    let graveyard = if copied {
        Vec::new()
    } else {
        graveyard_sources(st, |t| matches!(t, Trigger::CastWhileInGraveyard(_)))
    };
    let ordinary = battlefield_sources(st)
        .into_iter()
        .chain(command)
        .chain(graveyard)
        .chain(suspended)
        .map(|src| (src, None));
    for (src, delayed) in ordinary.chain(waiting) {
        for &(ability, a) in &src.abilities {
            let AbilityDef::Triggered {
                when,
                intervening_if,
                ..
            } = a
            else {
                continue;
            };
            for t in
                when.events_at(|time| crate::players::within_restriction(st, src.controller, time))
            {
                let mut target_count = None;
                let (by, types, spells, nth): (_, &[card_model::CardType], &[Selector], _) = match t
                {
                    Trigger::WhileSuspended(
                        card_model::SuspendedEvent::OpponentCastRemove
                        | card_model::SuspendedEvent::OpponentCastMayAdd,
                    ) if !copied && suspend_condition(st, src.id, false) => {
                        (&Who::Opponent, &[], &[], None)
                    }
                    // CR 601.2i, 603.7e. An independent watch for each
                    // resolution. A spell copy or a different caster
                    // cannot consume it.
                    Trigger::CastRememberedCard
                        if !copied && delayed.is_some_and(|d| d.objects == [spell]) =>
                    {
                        (&Who::You, &[], &[], None)
                    }
                    Trigger::CastWhileInGraveyard(kind)
                        if !copied
                            && src.controller == caster
                            && st
                                .objects
                                .get(&src.id)
                                .is_some_and(|o| o.zone == crate::zones::Zone::Graveyard) =>
                    {
                        use card_model::{CardType, GraveyardCast as Cast, Supertype};
                        let card = st.object(spell);
                        let pass = match kind {
                            Cast::Cascade => {
                                on_spell.iter().any(|(_, a)| **a == card_model::cascade())
                            }
                            Cast::ColorlessManaValueAtLeast(n) => {
                                spell_chars.colors.is_empty() && spell_chars.mana_value() >= *n
                            }
                            Cast::Multicolored => {
                                card_model::Color::ALL
                                    .iter()
                                    .filter(|c| spell_chars.colors.contains(c))
                                    .count()
                                    > 1
                            }
                            Cast::Creature | Cast::SecondCreature => {
                                spell_chars.is(CardType::Creature)
                            }
                            Cast::Noncreature => !spell_chars.is(CardType::Creature),
                            Cast::Historic => {
                                spell_chars.supertypes.contains(&Supertype::Legendary)
                                    || spell_chars.is(CardType::Artifact)
                                    || spell_chars.has_subtype("Saga")
                            }
                            Cast::Planeswalker => spell_chars.is(CardType::Planeswalker),
                            Cast::YourCommander => card.owner == caster && spell_chars.is_commander,
                            Cast::OutsideYourHand => card.arrived.cast.is_some_and(|cast| {
                                cast.from != crate::zones::Zone::Hand || card.owner != caster
                            }),
                        };
                        if !pass {
                            continue;
                        }
                        if *kind == Cast::SecondCreature {
                            (&Who::You, &[CardType::Creature], &[], Some(2))
                        } else {
                            (&Who::You, &[], &[], None)
                        }
                    }
                    Trigger::ChosenPlayerCasts
                        if !copied
                            && src.chosen.contains(&card_model::Chosen::Player(caster.0)) =>
                    {
                        (&Who::Any, &[], &[], None)
                    }
                    Trigger::OpponentCastChosenNumber { include_stats } if !copied => {
                        let Some(value) = src.chosen.iter().find_map(|c| match c {
                            card_model::Chosen::Number(n) => Some(*n),
                            _ => None,
                        }) else {
                            continue;
                        };
                        let x = st.stack_object(spell).expect("spell on stack").x;
                        let matches_size = *include_stats
                            && i32::try_from(value).is_ok_and(|n| {
                                [spell_chars.power, spell_chars.toughness].contains(&Some(n))
                            });
                        if !matches_size && spell_chars.mana_value_with_x(x) != value {
                            continue;
                        }
                        (&Who::Opponent, &[], &[], None)
                    }
                    Trigger::EnchantedPlayerCasts { noncreature }
                        if !copied
                            && (!*noncreature
                                || !spell_chars.is(card_model::CardType::Creature))
                            && st.objects.get(&src.id).and_then(|o| o.attached_player)
                                == Some(caster) =>
                    {
                        (&Who::Any, &[], &[], None)
                    }
                    Trigger::CastUnowned(by) if !copied && caster != st.object(spell).owner => {
                        (by, &[], &[], None)
                    }
                    Trigger::CastDuringCombat
                        if !copied && st.turn.at_boundary(card_model::PhaseBoundary::Combat) =>
                    {
                        (&Who::You, &[], &[], None)
                    }
                    Trigger::CastWhileAttacking
                        if !copied && crate::layers::combat_role(st, src.id).0 =>
                    {
                        (&Who::You, &[], &[], None)
                    }
                    Trigger::FirstCastOfEach { subtype } if !copied && caster == src.controller => {
                        // CR 601.2i. The current cast is the last record.
                        // Test each category separately but trigger only once.
                        let Some((_, prior)) = st.player(caster).cast_this_turn.split_last() else {
                            continue;
                        };
                        let source_cast = st
                            .objects
                            .get(&src.id)
                            .and_then(|o| o.arrived.cast)
                            .and_then(|a| a.spell);
                        let first_type =
                            |ty| spell_chars.is(ty) && !prior.iter().any(|old| old.chars.is(ty));
                        let first_subtype = spell_chars.has_subtype(subtype)
                            && !prior.iter().any(|old| {
                                old.chars.has_subtype(subtype)
                                    && !(source_cast.is_some()
                                        && source_cast == old.arrived.cast.and_then(|a| a.spell))
                            });
                        if !(first_type(card_model::CardType::Instant)
                            || first_type(card_model::CardType::Sorcery)
                            || first_subtype)
                        {
                            continue;
                        }
                        (&Who::You, &[], &[], None)
                    }
                    Trigger::CastSharingCreatureType
                        if !copied
                            && caster == src.controller
                            && st.still_there(src.id)
                            && spell_chars.shares_creature_type(&chars(st, src.id)) =>
                    {
                        (&Who::You, &[], &[], None)
                    }
                    // CR 800.4j. If the active player has left,
                    // it isn't any remaining player's own turn.
                    Trigger::OutsideOwnTurnCast if !copied && !st.active_turn_of(caster, true) => {
                        (&Who::Any, &[], &[], None)
                    }
                    Trigger::CastPermanentWithX
                    | Trigger::CastOrActivateWithX
                    | Trigger::NextCastOrActivateWithX
                        if !copied
                            && spell_chars.mana_cost.as_ref().is_some_and(|m| m.has_x())
                            && match t {
                                Trigger::NextCastOrActivateWithX => true,
                                Trigger::CastPermanentWithX => spell_chars.is_permanent_type(),
                                _ => {
                                    spell_chars.is(card_model::CardType::Instant)
                                        || spell_chars.is(card_model::CardType::Sorcery)
                                }
                            } =>
                    {
                        (&Who::You, &[], &[], None)
                    }
                    Trigger::WatchedPlayerCasts
                        if !copied && src.watched_player == Some(caster) =>
                    {
                        (&Who::Any, &[], &[], None)
                    }
                    Trigger::SpellCopied(by) if copied => (by, &[], &[], None),
                    Trigger::CastWithTargets(by) if !copied => {
                        // CR 115.9a, 601.2i. Count all occurrences,
                        // including a player chosen by separate clauses.
                        let n = st
                            .stack_object(spell)
                            .map_or(0, |s| s.all_targets().count());
                        if n == 0 {
                            continue;
                        }
                        target_count = Some(n as u32);
                        (by, &[], &[], None)
                    }
                    Trigger::CastAfterFirst { by, kind } if !copied => {
                        (by, kind.as_slice(), &[], None)
                    }
                    Trigger::ActiveCast(n) if !copied && st.active_turn_of(caster, true) => {
                        (&Who::Any, &[], &[], Some(*n))
                    }
                    Trigger::Cast {
                        by,
                        types,
                        spells,
                        nth,
                        copies,
                    } if !copied || *copies => (by, types, spells, *nth),
                    Trigger::CastTargeting {
                        by,
                        types,
                        spells,
                        targets,
                        only,
                    } if !copied
                        && crate::targeting::targets_match(
                            st,
                            spell,
                            targets,
                            *only,
                            src.id,
                            src.controller,
                        ) =>
                    {
                        (by, types, spells, None)
                    }
                    _ => continue,
                };
                // D-383, CR 603.2. Compare once, after all costs
                // have been paid, before putting triggers on the stack.
                // A later change to the source cannot undo the event.
                let bound;
                let spells = if let [s] = spells
                    && let Some(test) = s.mana_value_test.as_deref()
                {
                    use card_model::{Amount, ManaValueTest};
                    let mut s = s.clone();
                    s.mana_value_test = None;
                    let value = match test {
                        ManaValueTest::GreaterThan(Amount::PlayerCounters {
                            players: Who::You,
                            kind,
                            highest: false,
                        }) => st.player(src.controller).counters_of(*kind),
                        ManaValueTest::Exactly(Amount::CountersOnThis(kind)) => {
                            st.object(src.id).counters_of(*kind)
                        }
                        ManaValueTest::Exactly(Amount::SourcePower)
                        | ManaValueTest::LessThan(Amount::SourcePower) => {
                            let Ok(power) = u32::try_from(chars(st, src.id).power.unwrap_or(0))
                            else {
                                continue;
                            };
                            power
                        }
                        _ => unreachable!("validated cast comparison"),
                    };
                    if matches!(test, ManaValueTest::Exactly(_)) {
                        s.mana_value_min = Some(value);
                        s.mana_value_max = Some(value);
                    } else if matches!(test, ManaValueTest::GreaterThan(_)) {
                        let Some(min) = value.checked_add(1) else {
                            continue;
                        };
                        s.mana_value_min = Some(min);
                    } else {
                        let Some(max) = value.checked_sub(1) else {
                            continue;
                        };
                        s.mana_value_max = Some(max);
                    }
                    bound = [s];
                    &bound[..]
                } else {
                    spells
                };
                if !who_matches(*by, caster, src.controller)
                    || !((types.is_empty() && spells.is_empty())
                        || types.iter().any(|t| spell_chars.is(*t))
                        || spells.iter().any(|s| {
                            // "A creature spell of the chosen type" (CR 607.2d).
                            let s = crate::chosen::bind(s, &src.chosen);
                            crate::targeting::card_matches_for(
                                st,
                                spell,
                                st.object(spell).face,
                                &s,
                                src.controller,
                            )
                        }))
                {
                    continue;
                }
                // The spells of this kind the caster cast this turn, this one included, each
                // judged as it was cast (a copy was never cast: none).
                let kind = |l: &Lki| {
                    (types.is_empty() && spells.is_empty())
                        || types.iter().any(|t| l.chars.is(*t))
                        || spells.iter().any(|s| {
                            let s = crate::chosen::bind(s, &src.chosen);
                            crate::layers::matches_parts(
                                &s,
                                &l.chars,
                                Facts {
                                    id: spell,
                                    controller: l.controller,
                                    owner: l.owner,
                                    is_token: l.is_token,
                                    tapped: false,
                                    attacking: false,
                                    blocking: false,
                                    arrival: crate::layers::Arrival::of(st, l.arrived),
                                },
                                src.id,
                                src.controller,
                            )
                        })
                };
                let cast = if copied {
                    0
                } else {
                    st.player(caster)
                        .cast_this_turn
                        .iter()
                        .filter(|l| kind(l))
                        .count()
                };
                // "Their first noncreature spell each turn": this one is the nth of its
                // kind they cast this turn.
                if matches!(t, Trigger::CastAfterFirst { .. }) && cast < 2 {
                    continue;
                }
                if nth.is_some_and(|n| copied || cast != n as usize) {
                    continue;
                }
                if let Some(d) = delayed {
                    fired.push(d.id);
                }
                let cast_target = if matches!(t, Trigger::CastTargeting { only: true, .. }) {
                    match st.stack_object(spell).and_then(|s| s.all_targets().next()) {
                        Some(crate::stack::Target::Object(id)) => Some(*id),
                        _ => None,
                    }
                } else {
                    None
                };
                // D-1400. Track LKI for the permanent being copied.
                // Spell-copy effects still follow the spell itself.
                let subject = if matches!(
                    a,
                    AbilityDef::Triggered {
                        body: card_model::Body::Effect(card_model::Mode {
                            effect: card_model::Effect::CopyPermanent {
                                what: card_model::CopyWhat::OriginalCastTarget,
                                ..
                            },
                            ..
                        }),
                        ..
                    }
                ) {
                    cast_target
                } else {
                    Some(spell)
                };
                // CR 115.9b, 601.2i. The trigger refers to the
                // permanents targeted when the spell became cast. Its
                // own resolution need not find the spell on the stack.
                let remembered = if matches!(
                    a,
                    AbilityDef::Triggered {
                        body: card_model::Body::Effect(card_model::Mode {
                            effect: card_model::Effect::GainControlOfCastTargets,
                            ..
                        }),
                        ..
                    }
                ) {
                    let mut seen = alloc::collections::BTreeSet::new();
                    st.stack_object(spell)
                        .expect("spell being cast")
                        .all_targets()
                        .filter_map(|t| {
                            let crate::stack::Target::Object(id) = t else {
                                return None;
                            };
                            (st.objects
                                .get(id)
                                .is_some_and(|o| o.zone == crate::zones::Zone::Battlefield)
                                && seen.insert(*id))
                            .then_some(*id)
                        })
                        .collect()
                } else {
                    src.remembered.clone()
                };
                found.push(PendingTrigger {
                    token_group: Vec::new(),
                    remembered,
                    controller: src.controller,
                    source: src.id,
                    source_card: src.card,
                    ability,
                    source_lki: src.lki.clone(),
                    subject,
                    subject_lki: delayed.and_then(|d| d.subject_lki.as_deref().cloned()),
                    // "That player" is the caster. The amount is
                    // the target count here or the number of earlier
                    // spells of the specified kind for cast ordinals.
                    facts: EventFacts {
                        player: Some(caster),
                        amount: target_count.unwrap_or(cast.saturating_sub(1) as u32),
                        // D-1502. A one-shot spell-copy trigger carries
                        // the original spell's X, never the next one's.
                        entry_x: delayed.map(|d| d.facts.amount).filter(|&x| {
                            x != 0
                                && matches!(
                                    a,
                                    AbilityDef::Triggered {
                                        body: card_model::Body::Effect(card_model::Mode {
                                            effect: card_model::Effect::CopySpell {
                                                count: card_model::Amount::X,
                                                ..
                                            },
                                            ..
                                        }),
                                        ..
                                    }
                                )
                        }),
                        cast_target,
                        // CR 202.3e, 707.10. A copy also has the
                        // original spell's announced X.
                        paid_from: crate::mana::PaidFrom {
                            from_this: matches!(
                                intervening_if,
                                Some(Condition::CastWithManaFromThis)
                            ) && paid_sources.contains(&src.id),
                            ..paid_from
                        },
                        spell_payment: spell_chars.spent_to_cast,
                        spell_mana_value: spell_chars
                            .mana_value_with_x(st.stack_object(spell).expect("spell on stack").x),
                        ..EventFacts::default()
                    },
                });
                conds.push(intervening_if.clone());
            }
        }
    }
    // CR 702.40a: "when you cast this spell" — from the spell on the stack. "That much":
    // the spells every player cast this turn before it.
    if !copied {
        let before = st
            .players
            .iter()
            .map(|p| p.cast_this_turn.len())
            .sum::<usize>()
            .saturating_sub(1) as u32;
        let card = st.face_card(spell);
        let cast = st.stack_object(spell).expect("cast spell");
        let printed_replicate = match cast.optional {
            Some(card_model::OptionalCostKind::Replicate(n)) => n,
            _ => 0,
        };
        // CR 702.56b. Read the grants still active after payment.
        // A grant lost while paying cannot transfer its count to
        // any other grant, even one from a permanent of the same name.
        let mut grants = cast.replicate_grants.clone();
        let mut casualties = cast.casualty_grants.clone();
        for (ability, a) in on_spell {
            let replicate = if ability.granted {
                grants
                    .iter()
                    .position(|(id, _)| *id == ability)
                    .map_or(0, |i| grants.remove(i).1)
            } else if ability.card == card {
                printed_replicate
            } else {
                0
            };
            if let AbilityDef::Triggered {
                when,
                intervening_if,
                ..
            } = a
                && when
                    .events_at(|time| crate::players::within_restriction(st, caster, time))
                    .iter()
                    .any(|t| match t {
                        Trigger::CastThis => true,
                        Trigger::CastThisSacrificed => ability.card == card && cast.x > 0,
                        Trigger::CastThisReplicate => replicate != 0,
                        // CR 702.153b. A paid grant must still be on
                        // the spell after paying, including sacrifices.
                        Trigger::CastThisCasualty if ability.granted => {
                            if let Some(i) = casualties.iter().position(|id| *id == ability) {
                                casualties.remove(i);
                                true
                            } else {
                                false
                            }
                        }
                        Trigger::CastThisCasualty => {
                            ability.card == card
                                && matches!(
                                    cast.optional,
                                    Some(card_model::OptionalCostKind::Casualty(_))
                                )
                        }
                        Trigger::CastThisKicker(required) => {
                            ability.card == card
                                && cast
                                    .paired_kicker()
                                    .is_some_and(|paid| paid.includes(*required))
                        }
                        Trigger::CastThisKicked(paid) => {
                            ability.card == card && cast.kicked() == *paid
                        }
                        _ => false,
                    })
            {
                // D-171. Keep the initial threshold for old saves. D-1271
                // uses the current or last mana value if X changes.
                let amount = if *when == Trigger::CastThisReplicate {
                    replicate
                } else if matches!(
                    a,
                    AbilityDef::Triggered {
                        body: card_model::Body::Effect(card_model::Mode {
                            effect: card_model::Effect::Cascade,
                            ..
                        }),
                        ..
                    }
                ) {
                    crate::layers::chars(st, spell).mana_value_with_x(cast.x)
                } else {
                    before
                };
                found.push(PendingTrigger {
                    token_group: Vec::new(),
                    remembered: Vec::new(),
                    controller: caster,
                    source: spell,
                    source_card: card,
                    ability,
                    // CR 608.2h. Ripple compares names, and D-2152
                    // checks mana spent, even after the spell leaves.
                    source_lki: (a.ripple_count().is_some()
                        || matches!(
                            intervening_if,
                            Some(Condition::Compare {
                                amount: card_model::Amount::CastManaType(_),
                                ..
                            })
                        ))
                    .then(|| spell_chars.clone()),
                    subject: Some(spell),
                    subject_lki: None,
                    facts: EventFacts {
                        player: Some(caster),
                        amount,
                        entry_x: (cast.x != 0).then_some(cast.x),
                        paid_from,
                        spell_payment: spell_chars.spent_to_cast,
                        spell_mana_value: spell_chars.mana_value_with_x(cast.x),
                        ..EventFacts::default()
                    },
                });
                conds.push(intervening_if.clone());
            }
        }
    }
    for id in fired {
        crate::actions::execute(st, crate::actions::GameAction::RemoveDelayed { id });
    }
    let causes = vec![
        Cause::CastOrCopy {
            spell,
            player: caster
        };
        found.len()
    ];
    queue_caused(st, found, conds, causes, &BTreeMap::new(), None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use card_model::CardDef;

    /// "This creature or another Zombie": the source counts whatever it is; anything else
    /// has to match.
    #[test]
    fn this_or_another_matches_the_source_itself_and_other_matching_objects() {
        let you = PlayerId(0);
        let chars_of = |types: &[&str]| {
            Characteristics::printed(
                CardDefId(0),
                &CardDef {
                    name: "Test".into(),
                    creature_types: types
                        .iter()
                        .map(|t| alloc::string::String::from(*t))
                        .collect(),
                    ..CardDef::default()
                },
                you,
            )
        };
        let facts = |id: u32| Facts {
            id: ObjectId(id),
            controller: you,
            owner: you,
            is_token: false,
            tapped: false,
            attacking: false,
            blocking: false,
            arrival: crate::layers::Arrival::default(),
        };
        let filter = ObjFilter::ThisOr(Selector {
            subtypes: alloc::vec!["Zombie".into()],
            ..Selector::default()
        });
        let source = ObjectId(1);
        let hit = |id: u32, types: &[&str]| {
            filter_hit(
                &filter,
                ObjectId(id),
                &chars_of(types),
                facts(id),
                source,
                you,
                None,
                &[],
                &[],
            )
        };
        assert!(hit(1, &["Elf"]), "the source, though it isn't a Zombie");
        assert!(hit(2, &["Zombie"]), "another Zombie");
        assert!(!hit(2, &["Elf"]), "another creature that isn't one");
        // The plain filters, for contrast.
        let only = ObjFilter::Matching(Selector {
            subtypes: alloc::vec!["Zombie".into()],
            ..Selector::default()
        });
        assert!(!filter_hit(
            &only,
            source,
            &chars_of(&["Elf"]),
            facts(1),
            source,
            you,
            None,
            &[],
            &[],
        ));
        assert!(filter_hit(
            &ObjFilter::This,
            source,
            &chars_of(&["Elf"]),
            facts(1),
            source,
            you,
            None,
            &[],
            &[],
        ));
        assert!(!filter_hit(
            &ObjFilter::This,
            ObjectId(2),
            &chars_of(&["Zombie"]),
            facts(2),
            source,
            you,
            None,
            &[],
            &[],
        ));
    }
}
