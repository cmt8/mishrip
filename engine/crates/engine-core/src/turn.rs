//! Turn structure (CR 500–514).

use crate::ids::{ObjectId, PlayerId};
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec::Vec;
use card_model::{AddedPhase, PhaseBoundary};
use serde::{Deserialize, Serialize};

/// CR 732.1. The game has neither designation initially.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeOfDay {
    Day,
    Night,
}

/// Steps, and main phases (which have no steps), in turn order (CR 500.1 (2026-11-06)).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Step {
    Untap,
    Upkeep,
    Draw,
    PrecombatMain,
    BeginningOfCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage,
    EndOfCombat,
    PostcombatMain,
    End,
    Cleanup,
}

impl Step {
    /// The following step in the same turn, or `None` after cleanup.
    pub fn next(self) -> Option<Step> {
        use Step::*;
        Some(match self {
            Untap => Upkeep,
            Upkeep => Draw,
            Draw => PrecombatMain,
            PrecombatMain => BeginningOfCombat,
            BeginningOfCombat => DeclareAttackers,
            DeclareAttackers => DeclareBlockers,
            DeclareBlockers => CombatDamage,
            CombatDamage => EndOfCombat,
            EndOfCombat => PostcombatMain,
            PostcombatMain => End,
            End => Cleanup,
            Cleanup => return None,
        })
    }

    pub fn is_main_phase(self) -> bool {
        matches!(self, Step::PrecombatMain | Step::PostcombatMain)
    }
}

/// CR 701.65–67, 702.189. Each kind can occur more than once per turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Bend {
    Air,
    Earth,
    Fire,
    Water,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TurnState {
    /// 0 before the first turn begins.
    pub turn_number: u32,
    pub active: PlayerId,
    pub step: Step,
    /// CR 103.1 (2026-11-06). `None` until chosen.
    pub starting_player: Option<PlayerId>,
    /// CR 500.7. While playing extra turns, resume ordinary turns
    /// after this seat, including if that player leaves the game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_after: Option<PlayerId>,
    /// The next pending turn is last. Store repeated grants compactly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_turns: Vec<ExtraTurns>,
    /// CR 724.1. At most one pending instruction per player.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next_control: Vec<TurnControl>,
    /// CR 724. Control of individual combat phases, with precedence
    /// relative to overlapping whole-turn control.
    #[serde(default)]
    pub combat_control: CombatControls,
    /// The other seat currently making choices for the active player.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controller: Option<PlayerId>,
    /// Original actor of the suspended decision, when redirected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deciding_for: Option<PlayerId>,
    /// CR 500.8–10. Inserted phases and which combat this is.
    #[serde(default, skip_serializing_if = "PhaseSchedule::is_empty")]
    pub phases: PhaseSchedule,
    /// D-195. Active player's draw count immediately before the
    /// current draw step, for "the first card in your draw step".
    #[serde(default)]
    pub draws_before_step: u32,
    /// D-243. Absent until a turn has finished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_casts: Option<PreviousCasts>,
    /// CR 608.2i. Direct player attacks in each player's most recent combat,
    /// in declaration order. A later combat replaces the whole record.
    #[serde(default)]
    pub(crate) last_combat: BTreeMap<PlayerId, Vec<(ObjectId, PlayerId)>>,
    /// CR 508.1d. Multiple instructions can apply to the same object.
    #[serde(default)]
    pub(crate) attack_this_combat: BTreeMap<ObjectId, Vec<PlayerId>>,
    /// D-2425. Recipients in completed turns since each seat's last turn.
    #[serde(default)]
    pub(crate) combat_damage_since_last_turn: alloc::collections::BTreeSet<PlayerId>,
    #[serde(default)]
    pub(crate) bending: BTreeMap<PlayerId, alloc::collections::BTreeSet<Bend>>,
    /// CR 120.4b, 603.4. A later change of zone or creature type
    /// cannot change who dealt damage to another creature.
    #[serde(default)]
    pub(crate) damaged_another_creature: alloc::collections::BTreeSet<ObjectId>,
    /// CR 103.5c, 103.8, 728.1. Keep seat indices stable across
    /// a restart. Later departures do not change the opening rules.
    #[serde(default)]
    pub(crate) restarted_players: Option<u8>,
    /// CR 116.2d. Each exception belongs to a particular object
    /// and ability. The player list is in payment order.
    #[serde(default)]
    pub(crate) ignored_search_bans: Vec<(ObjectId, card_model::AbilityId, Vec<PlayerId>)>,
    /// D-2572. Largest total among this turn's attack declarations.
    #[serde(default)]
    pub(crate) greatest_attack_power: u32,
    /// CR 122.6. The player and object stay fixed through control
    /// changes and departures, even when a final chapter resolves.
    #[serde(default)]
    pub(crate) lore_placements: alloc::collections::BTreeSet<(PlayerId, ObjectId)>,
}

crate::hash::serialize_with_extensions!(TurnState {
    fields: [
        turn_number, active, step,
        starting_player,
        resume_after => resume_after.is_some(),
        extra_turns => !extra_turns.is_empty(),
        next_control => !next_control.is_empty(),
        controller => controller.is_some(),
        deciding_for => deciding_for.is_some(),
        phases => !phases.is_empty(),
        draws_before_step,
        previous_casts => previous_casts.is_some(),
    ],
    added: [
        last_combat => !last_combat.is_empty(),
        attack_this_combat => !attack_this_combat.is_empty(),
        combat_damage_since_last_turn => !combat_damage_since_last_turn.is_empty(),
        bending => !bending.is_empty(),
        damaged_another_creature => !damaged_another_creature.is_empty(),
        restarted_players => restarted_players.is_some(),
        ignored_search_bans => !ignored_search_bans.is_empty(),
        combat_control => !combat_control.is_empty(),
        greatest_attack_power => *greatest_attack_power!=0,
        lore_placements => !lore_placements.is_empty(),
    ],
});

/// Public counts from the turn immediately before this one. CR 502.2
/// uses the active player alone. The older upkeep triggers consider
/// every player separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviousCasts {
    pub active_player: u32,
    pub most_by_one_player: u32,
}

/// CR 724.1a. One pending combat per player. Keep the relative
/// order of the two durations without timestamping older effects.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatControls {
    pub pending: Vec<CombatControl>,
    pub current: Option<CombatControlScope>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatControl {
    pub player: PlayerId,
    pub controller: PlayerId,
    pub newer_turn: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CombatControlScope {
    /// A later whole-turn effect wins only if combat happens this turn.
    Covered,
    /// At the end of combat restore the previous controller, if any.
    Active { prior: Option<PlayerId> },
}

impl CombatControls {
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty() && self.current.is_none()
    }

    pub(crate) fn begin_turn(&mut self, player: PlayerId, has_controller: bool) {
        self.current = None;
        if let Some(plan) = self.pending.iter_mut().find(|p| p.player == player) {
            if plan.newer_turn && has_controller {
                self.current = Some(CombatControlScope::Covered);
            }
            plan.newer_turn = false;
        }
    }
}

/// CR 724.1a. Newer instructions supersede only the controller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnControl {
    pub player: PlayerId,
    pub controller: PlayerId,
    pub extra: u32,
}

/// CR 500.7. A grant of one or more consecutive extra turns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtraTurns {
    pub player: PlayerId,
    pub count: u32,
    pub special: Option<TurnEffect>,
}

/// A replacement or delayed trigger tied to these turns alone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TurnEffect {
    SkipUntap {
        source: ObjectId,
        ability: card_model::AbilityId,
    },
    LoseAtEnd(Box<crate::effects::Delayed>),
}

/// Public turn information in play order. Repeated additions of the
/// same kind by one instruction take one entry.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseSchedule {
    /// CR 508.1c. True only during this particular inserted combat.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub land_combat: bool,
    pub pending: VecDeque<PhaseGrant>,
    /// The ordinary step displaced by the first inserted phase.
    pub resume: Option<Step>,
    /// CR 500.10. Skip the rest of this extra beginning phase.
    pub upkeep_only: bool,
    /// CR 614.10. An added upkeep can still be the first if
    /// the turn's ordinary upkeep never began.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub first_upkeep_deferred: bool,
    /// Even a combat with no attackers counts.
    pub combat_completed: bool,
    /// CR 505.1a–b. Later postcombat main phases don't repeat
    /// "at the beginning of your second main phase" triggers.
    #[serde(default)]
    pub second_main_completed: bool,
    /// D-1296. Grants waiting for the second main phase to begin.
    #[serde(default, skip_serializing_if = "VecDeque::is_empty")]
    pub after_second_main: VecDeque<PhaseGrant>,
    /// CR 611.2c. The restriction active in this combat only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirected: Option<RedirectedAttack>,
}

/// D-1569. Public identities from the combat the spell interrupted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedirectedAttack {
    pub source: ObjectId,
    pub controller: PlayerId,
    pub attackers: Vec<ObjectId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseGrant {
    pub phase: AddedPhase,
    pub count: u32,
    /// D-583. Only this grant releases the delayed trigger.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delayed: Option<u32>,
    /// CR 500.8. Stored on the grant so a newer combat cannot
    /// consume the earlier combat's restrictions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirected: Option<RedirectedAttack>,
}

impl PhaseSchedule {
    pub(crate) fn is_empty(&self) -> bool {
        self.pending.is_empty()
            && self.after_second_main.is_empty()
            && self.redirected.is_none()
            && self.resume.is_none()
            && !self.upkeep_only
            && !self.first_upkeep_deferred
            && !self.land_combat
            && !self.combat_completed
            && !self.second_main_completed
    }

    pub(crate) fn add(
        &mut self,
        deferred: bool,
        phase: AddedPhase,
        count: u32,
        followed_by_main: bool,
        delayed: Option<u32>,
        redirected: Option<RedirectedAttack>,
    ) {
        let queue = if deferred {
            &mut self.after_second_main
        } else {
            &mut self.pending
        };
        if followed_by_main {
            queue.push_front(PhaseGrant {
                phase: AddedPhase::Main,
                count: 1,
                delayed: None,
                redirected: None,
            });
        }
        queue.push_front(PhaseGrant {
            phase,
            count,
            delayed,
            redirected,
        });
    }
}

impl TurnState {
    pub(crate) fn players_ignoring_search_ban(
        &self,
        source: ObjectId,
        ability: card_model::AbilityId,
    ) -> &[PlayerId] {
        self.ignored_search_bans
            .iter()
            .find(|(id, a, _)| *id == source && *a == ability)
            .map_or(&[], |(_, _, players)| players.as_slice())
    }

    pub(crate) fn bent_all(&self, player: PlayerId) -> bool {
        self.bending.get(&player).is_some_and(|b| b.len() == 4)
    }

    pub(crate) fn no_spells_last_turn(&self) -> bool {
        self.previous_casts
            .is_some_and(|c| c.most_by_one_player == 0)
    }

    pub(crate) fn player_cast_two_last_turn(&self) -> bool {
        self.previous_casts
            .is_some_and(|c| c.most_by_one_player >= 2)
    }

    pub(crate) fn at_boundary(&self, after: PhaseBoundary) -> bool {
        match after {
            PhaseBoundary::Main => self.step.is_main_phase(),
            PhaseBoundary::SecondMain => !self.phases.second_main_completed,
            PhaseBoundary::CurrentBeginningStep => matches!(self.step, Step::Upkeep | Step::Draw),
            PhaseBoundary::Upkeep => self.step == Step::Upkeep,
            // D-1058. Every added end step displaces cleanup.
            // Queueing the first addition does not end this step.
            PhaseBoundary::FirstEnd => {
                self.step == Step::End && self.phases.resume != Some(Step::Cleanup)
            }
            PhaseBoundary::Combat | PhaseBoundary::FirstCombat => {
                (Step::BeginningOfCombat..=Step::EndOfCombat).contains(&self.step)
                    && (after != PhaseBoundary::FirstCombat || !self.phases.combat_completed)
            }
        }
    }

    /// CR 500.8–12. Follow the ordinary sequence within each phase.
    /// Insertions after an inserted phase go before the saved remainder.
    /// Also called when a replacement skips an extra upkeep.
    pub(crate) fn next_step(&mut self) -> Option<Step> {
        self.advance_schedule(self.step, false)
    }

    /// CR 725.2d. The combat happened. Skip only the remaining
    /// steps, then use the normal schedule for the next phase.
    pub(crate) fn advance_after_combat(&mut self) {
        self.step = self
            .advance_schedule(Step::EndOfCombat, false)
            .expect("combat precedes the ending phase");
    }

    /// CR 614.10a. Consume only the skipped phase. Later grants,
    /// including an added main after an added combat, stay queued.
    pub(crate) fn skip_phase(&mut self) {
        let last = match self.step {
            Step::BeginningOfCombat => Step::EndOfCombat,
            Step::PrecombatMain | Step::PostcombatMain => self.step,
            _ => unreachable!("only main and combat phase skips"),
        };
        self.step = self
            .advance_schedule(last, true)
            .expect("main and combat precede the ending phase");
    }

    pub(crate) fn begin_second_main(&mut self) {
        if !self.phases.second_main_completed {
            // CR 500.8, 505.1b. The second main might itself be an
            // added phase. Preserve the pending remainder after it.
            while let Some(grant) = self.phases.after_second_main.pop_back() {
                self.phases.pending.push_front(grant);
            }
        }
    }

    fn advance_schedule(&mut self, last: Step, skipped: bool) -> Option<Step> {
        let next = last.next()?;
        let phases = &mut self.phases;
        // D-1059. An upkeep inserted inside an added beginning
        // phase must still reach that phase's draw step before
        // any earlier pending phases or the original resume step.
        let more_upkeep = last == Step::Upkeep
            && phases
                .pending
                .front()
                .is_some_and(|g| g.phase == AddedPhase::Upkeep);
        let before_added_draw = more_upkeep && phases.resume.is_some() && !phases.upkeep_only;
        match last {
            Step::EndOfCombat => {
                phases.land_combat = false;
                phases.combat_completed |= !skipped;
                phases.redirected = None;
            }
            Step::PostcombatMain => phases.second_main_completed |= !skipped,
            Step::Draw | Step::PrecombatMain | Step::End => {}
            Step::Upkeep if phases.upkeep_only || more_upkeep => phases.upkeep_only = false,
            _ => return Some(next),
        }
        let Some(grant) = phases.pending.front_mut() else {
            return Some(phases.resume.take().unwrap_or(next));
        };
        phases.resume.get_or_insert(next);
        let phase = grant.phase;
        phases.redirected = grant.redirected.take();
        grant.count -= 1;
        if grant.count == 0 {
            phases.pending.pop_front();
        }
        Some(match phase {
            AddedPhase::Beginning => Step::Untap,
            AddedPhase::End => Step::End,
            AddedPhase::Combat | AddedPhase::LandCombat => {
                phases.land_combat = phase == AddedPhase::LandCombat;
                Step::BeginningOfCombat
            }
            // CR 505.1a. Only the first main phase is precombat.
            AddedPhase::Main => Step::PostcombatMain,
            AddedPhase::Upkeep => {
                phases.upkeep_only = !before_added_draw;
                Step::Upkeep
            }
        })
    }
}
