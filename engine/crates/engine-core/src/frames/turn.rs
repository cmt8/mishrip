//! The turn driver (CR 500–514 (2026-11-06)).

use super::{
    ApplyFrame, CombatDamageFrame, DeclareAttackersFrame, DeclareBlockersFrame, Flow, Frame, Input,
    PriorityFrame, StateCheckFrame,
};
use crate::actions::{GameAction, execute};
use crate::decision::{ChoiceKind, OptionDesc, Primitive};
use crate::events::Event;
use crate::ids::{ObjectId, PlayerId};
use crate::replacement::{MoveCause, Proposed};
use crate::state::GameState;
use crate::triggers;
use crate::turn::Step;
use crate::zones::Zone;
use alloc::collections::BTreeSet;
use alloc::vec;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepStage {
    /// The step begins: turn-based actions.
    Begin,
    /// The active player receives priority.
    Priority,
    /// CR 514.2–514.3a, after the cleanup discard.
    AfterCleanupDiscard,
    /// CR 514.3a, after the state check.
    CleanupChecked,
    /// The step ends. `repeat_cleanup`: CR 514.3a "another cleanup step begins".
    End { repeat_cleanup: bool },
    /// CR 500.5. Resume after any replacement choices for pool loss.
    AfterMana { repeat_cleanup: bool },
    /// After replacing an extra turn, try the next scheduled turn.
    Advance,
    /// CR 725.1d. Finish the current step and phase after state checks.
    FinishEarly,
    /// CR 725.1d. Start a new cleanup step, including from cleanup.
    JumpToCleanup,
    /// CR 725.2d. End combat after state-based actions.
    FinishCombatEarly,
    /// CR 725.2d–f. Resume the schedule after emptying pools.
    AdvanceAfterCombat,
}

/// CR 103.8: begin the first turn.
pub(crate) fn begin_turn(st: &mut GameState, active: PlayerId) {
    start_turn(st, active, vec![active]);
}

/// CR 614.10, 616.1. Test the next actual turn before any turn
/// boundary, including installation of a turn-specific delayed loss.
fn next_turn(st: &mut GameState) -> Flow {
    if let Some(grant) = st
        .turn
        .extra_turns
        .iter()
        .rev()
        .find(|g| st.in_game(g.player))
    {
        let frame = ApplyFrame::new(
            st,
            vec![Proposed::ExtraTurn {
                player: grant.player,
            }],
        );
        if !crate::replacement::applicable(st, &frame.queue[0]).is_empty() {
            return Flow::Continue(vec![Frame::Step(StepStage::Advance), Frame::Apply(frame)]);
        }
    }
    advance_turn(st);
    Flow::then(Frame::Step(StepStage::Begin))
}

/// CR 500.7, 800.4j–m (2026-11-06). Take the last turn inserted
/// first. Do not cross seats in ordinary turn order until returning
/// to that order. Turns belonging to departed players do not begin.
fn advance_turn(st: &mut GameState) {
    use crate::turn::TurnEffect;
    let mut ending = Vec::new();
    while let Some(mut grant) = st.turn.extra_turns.pop() {
        let player = grant.player;
        ending.push(player);
        if !st.in_game(player) {
            continue;
        }
        if grant.count > 1 {
            grant.count -= 1;
            st.turn.extra_turns.push(grant.clone());
        }
        st.turn.resume_after.get_or_insert(st.turn.active);
        start_turn(st, player, ending);
        // Each effect belongs to this turn, even if another spell
        // inserted one or more turns before it.
        match grant.special {
            Some(TurnEffect::SkipUntap { source, ability }) => {
                // CR 614.10a, 616.1. Compete with other skips normally.
                // This effect expires if another one causes the skip.
                execute(
                    st,
                    GameAction::AddLasting {
                        fixed_count: None,
                        affected_player: None,
                        spell_name: None,
                        source,
                        controller: player,
                        abilities: vec![ability],
                        about: None,
                        objects: Vec::new(),
                        until_end_of_turn: true,
                        while_source: false,
                        until_your_next_turn: false,
                        until_your_turn_begins: false,
                        until_your_next_end_step: false,
                        until_end_of_combat: false,
                        while_controlled: false,
                        while_counter: None,
                    },
                );
            }
            Some(TurnEffect::LoseAtEnd(mut delayed)) => {
                delayed.from_turn = st.turn.turn_number;
                delayed.until_turn = Some(st.turn.turn_number);
                execute(st, GameAction::AddDelayed { delayed: *delayed });
            }
            None => {}
        }
        return;
    }
    // CR 701.15a, 800.4m. Also expire goads and effects of players
    // whose ordinary turns would have begun on the way to the next seat.
    let previous = st.turn.resume_after.take().unwrap_or(st.turn.active);
    let active = st.next_in_turn_order(previous);
    for offset in 1..=st.players.len() {
        let seat = PlayerId(((previous.index() + offset) % st.players.len()) as u8);
        ending.push(seat);
        if seat == active {
            break;
        }
    }
    start_turn(st, active, ending);
}

fn start_turn(st: &mut GameState, active: PlayerId, ending: Vec<PlayerId>) {
    st.monarch_at_turn_start = st.monarch;
    // CR 601.2i, 707.10, 800.4i (2026-11-06). Completed casts by
    // every player, including players who left. Take the snapshot
    // before switching seats or clearing this turn's cast records.
    st.turn.previous_casts = (st.turn.turn_number != 0).then(|| crate::turn::PreviousCasts {
        active_player: st.player(st.turn.active).cast_this_turn.len() as u32,
        most_by_one_player: st
            .players
            .iter()
            .map(|p| p.cast_this_turn.len() as u32)
            .max()
            .unwrap_or(0),
    });
    // D-1523. The previous turn is global, even across extra turns.
    // Use the snapshot at entry, including departed creatures and tokens.
    st.creatures_entered_last_turn.clear();
    if st.turn.turn_number != 0 {
        st.creatures_entered_last_turn.extend(
            st.zone_entries
                .iter()
                .filter(|e| {
                    e.to == Zone::Battlefield && e.lki.chars.is(card_model::CardType::Creature)
                })
                .map(|e| (e.lki.controller, e.new)),
        );
    }
    // CR 608.2i. Rotate the outgoing player's record, including
    // on consecutive turns and turns without any attacks.
    if st.turn.turn_number != 0 {
        let directly_attacked = st
            .players
            .iter()
            .filter(|p| !p.attacked_by_this_turn.is_empty())
            .map(|p| p.id)
            .collect();
        let p = st.player_mut(st.turn.active);
        p.players_attacked_last_turn = directly_attacked;
        p.attackers_last_turn = core::mem::take(&mut p.attackers_declared_this_turn);
    }
    // CR 500.7, 603.4, 614.10. Only the outgoing active player
    // starts a fresh interval. Extra turns end one in exactly the
    // same way, and skipped turns never reach this boundary.
    if st.turn.turn_number != 0 {
        let outgoing = st.turn.active;
        st.turn.combat_damage_since_last_turn.remove(&outgoing);
        let mut hit = st
            .players
            .iter()
            .filter(|p| p.id != outgoing && p.took_combat_damage_this_turn)
            .map(|p| p.id)
            .peekable();
        if hit.peek().is_some() && st.needs_combat_damage_since_last_turn() {
            st.turn.combat_damage_since_last_turn.extend(hit);
        }
    }
    // D-457. CR 103.8, 500.7, 614.10. Both ordinary and extra
    // turns come through here after any skip replacements.
    st.player_mut(active).turns_started += 1;
    st.turn.turn_number += 1;
    st.turn.active = active;
    st.turn.step = Step::Untap;
    st.turn.phases = Default::default();
    st.turn.draws_before_step = 0;
    st.turn.bending.clear();
    st.turn.damaged_another_creature.clear();
    st.turn.lore_placements.clear();
    st.turn.greatest_attack_power = 0;
    // "During your turn, …": static abilities can look at whose turn it is.
    st.generation += 1;
    // CR 606.3: loyalty abilities are counted per turn.
    st.loyalty_activated.clear();
    // "This turn" looks back only as far as the turn that is beginning (CR 400.7, 608.2i).
    st.zone_entries.clear();
    st.resolved_this_turn.clear();
    st.triggered_this_turn.clear();
    st.actions_taken_this_turn.clear();
    st.modes_this_turn.clear();
    st.counters_placed_this_turn.clear();
    st.combat_damage_types_this_turn = Default::default();
    st.void_this_turn = false;
    // D-119 (CR 602.5b): "activate only once each turn".
    st.activated_this_turn.clear();
    st.used_play_rules.clear();
    for p in &mut st.players {
        p.lands_played_this_turn = 0;
        p.played_land_outside_hand = false;
        p.drawn_this_turn = 0;
        p.discarded_this_turn = 0;
        p.nonlands_discarded_this_turn = 0;
        p.energy_removed_this_turn = 0;
        p.searched_own_library_this_turn = false;
        p.creature_or_walker_dealt_excess_this_turn = false;
        p.counter_totals_this_turn.clear();
        p.investigated_this_turn = false;
        p.permanent_left_this_turn = false;
        p.cast_this_turn.clear();
        p.attackers_declared_this_turn.clear();
        p.attacked_with_token_this_turn = false;
        p.repeat_attacks_this_turn.clear();
        p.blockers_declared_this_turn.clear();
        p.attacked_by_this_turn.clear();
        p.attacked_with_types.clear();
        p.exerted_this_turn.clear();
        p.life_gained_this_turn = 0;
        p.life_lost_this_turn = 0;
        p.damage_received_this_turn = 0;
        p.noncombat_damage_received_this_turn = 0;
        p.took_combat_damage_this_turn = false;
        p.enabled_freerunning_this_turn = false;
        p.noncombat_damage_by_color.clear();
        p.speed_triggered_this_turn = false;
        p.descended_this_turn = false;
        p.additional_descents_this_turn = 0;
        p.first_graveyard_land_this_turn = None;
        p.sacrifices_this_turn.clear();
        p.graveyard_departures_this_turn = 0;
        p.activated_equip_this_turn = false;
        p.activated_artifact_this_turn = false;
        p.activated_targeting_creature = false;
        p.planeswalker_activations.clear();
    }
    // CR 302.6: permanents the active player has controlled continuously since their most
    // recent turn began are no longer summoning sick. CR 702.26d: phasing doesn't interrupt
    // that history, so a phased-out one counts too (it may phase in this untap step).
    let permanents: Vec<_> = st
        .zones
        .battlefield
        .iter()
        .chain(&st.zones.phased_out)
        .copied()
        .collect();
    for id in permanents {
        let o = st.object_mut(id);
        o.tapped_this_turn = false;
        o.targeted_by_this_turn.clear();
        // D-214. Regeneration and cleanup don't erase the
        // occurrence. Reset turn facts even on phased-out permanents.
        if let Some(history) = &mut o.damage_history {
            if history.ever_dealt {
                history.dealt_this_turn = false;
                history.received_this_turn = false;
                history.amount_received_this_turn = 0;
                history.players_this_turn.clear();
                history.combat_players_this_turn.clear();
                history.dealers_this_turn.clear();
                history.by_controller.clear();
            } else {
                o.damage_history = None;
            }
        }
        if o.last_controller == active {
            o.summoning_sick = false;
        }
    }
    st.turn.controller = None;
    st.emit(Event::TurnBegan {
        turn: st.turn.turn_number,
        active,
    });
    let mut turn_control = false;
    // CR 724.1. Both regular and extra turns arrive here only
    // once any skip replacements have been applied.
    if let Some(i) = st
        .turn
        .next_control
        .iter()
        .position(|plan| plan.player == active)
    {
        let plan = st.turn.next_control.remove(i);
        turn_control = st.in_game(plan.controller);
        if plan.controller != active && turn_control {
            st.turn.controller = Some(plan.controller);
            st.emit(Event::TurnControlBegan {
                player: active,
                controller: plan.controller,
            });
        }
        if plan.extra != 0 {
            execute(
                st,
                GameAction::GrantExtraTurns(crate::turn::ExtraTurns {
                    player: active,
                    count: plan.extra,
                    special: None,
                }),
            );
        }
    }
    st.turn.combat_control.begin_turn(active, turn_control);
    if st
        .zones
        .battlefield
        .iter()
        .any(|id| st.object(*id).goaded.iter().any(|p| ending.contains(p)))
    {
        crate::actions::execute(
            st,
            crate::actions::GameAction::EndGoads { by: ending.clone() },
        );
    }
    // D-109 (CR 500.4, 800.4m): "until your next turn" ends now, the same way.
    if st
        .zones
        .battlefield
        .iter()
        .chain(&st.zones.phased_out)
        .any(|&id| {
            st.object(id)
                .copy_history
                .as_ref()
                .is_some_and(|h| h.expires(&ending))
        })
        || st.delayed.iter().any(|d| {
            (d.until_your_turn && ending.contains(&d.controller))
                || d.through_next_turn_of
                    .is_some_and(|p| ending.contains(&p) && !st.in_game(p))
        })
        || st.lasting.iter().any(|e| {
            (e.until_your_turn_begins
                || (e.until_next_turn_after.is_some() && !st.in_game(e.controller)))
                && ending.contains(&e.controller)
        })
        || st.continuous.iter().any(|ci| {
            ci.expiry
                == Some(crate::effects::Expiry::Boundary(
                    card_model::EffectBoundary::YourNextTurn,
                ))
                && ending.contains(&ci.controller)
                || ci.expiry
                    == Some(crate::effects::Expiry::Boundary(
                        card_model::EffectBoundary::EndOfYourNextTurn,
                    ))
                    && ci.controller == active
        })
    {
        crate::actions::execute(
            st,
            crate::actions::GameAction::EndUntilYourTurn { of: ending },
        );
    }
}

/// CR 502.3 (D-179). Use the static abilities the permanents actually
/// have after phasing. Determine the whole set before any untaps, even
/// if one of them will change the power of another.
fn static_untap_sets(
    st: &GameState,
    blocked: &mut BTreeSet<crate::ids::ObjectId>,
) -> BTreeSet<crate::ids::ObjectId> {
    use card_model::{AbilityDef, UntapSubject};
    // D-1306. Unlike a next-step restriction, this rule is not
    // consumed at untap. Check the affected object's controller.
    for (effect, _, ability) in crate::effects::lasting_abilities(st) {
        if matches!(ability, AbilityDef::DoesntUntapDuringStep)
            && let Some(id) = effect.about
            && st.object(id).zone == Zone::Battlefield
            && crate::layers::controller_of(st, id) == st.turn.active
        {
            blocked.insert(id);
        }
    }
    let mut extra = BTreeSet::new();
    for source in st
        .zones
        .battlefield
        .iter()
        .copied()
        .chain(crate::effects::emblems(st))
    {
        for (_, a) in crate::layers::abilities(st, source) {
            let (what, only_if, other) = match a {
                AbilityDef::DoesntUntap { what, only_if } => (what, only_if, false),
                AbilityDef::UntapOtherPlayer { what, only_if } => (what, only_if, true),
                _ => continue,
            };
            let controller = crate::layers::controller_of(st, source);
            if (other && controller == st.turn.active)
                || !triggers::condition_holds(st, only_if.as_deref(), controller, source)
            {
                continue;
            }
            let set = if other { &mut extra } else { &mut *blocked };
            match what {
                UntapSubject::This => {
                    set.insert(source);
                }
                UntapSubject::Enchanted { unless_monarch } => {
                    if let Some(host) = st.object(source).attached_to
                        && (!*unless_monarch
                            || st.monarch != Some(crate::layers::controller_of(st, host)))
                    {
                        set.insert(host);
                    }
                }
                UntapSubject::Equipped => {
                    if let Some(host) = st.object(source).attached_to
                        && crate::layers::chars(st, host).is(card_model::CardType::Creature)
                    {
                        set.insert(host);
                    }
                }
                UntapSubject::AttackedLastTurn(scope) => {
                    // CR 502.3. During the active player's untap,
                    // restrictions only govern the permanents that
                    // player controls. Check the current attachment.
                    use card_model::PriorAttacker;
                    for &id in &st.player(st.turn.active).attackers_last_turn {
                        if !st.zones.battlefield.contains(&id) {
                            continue;
                        }
                        let applies = match scope {
                            PriorAttacker::This => id == source,
                            PriorAttacker::Enchanted => {
                                st.object(source).attached_to == Some(id)
                                    && crate::layers::chars(st, id)
                                        .is(card_model::CardType::Creature)
                            }
                            PriorAttacker::Creature => {
                                crate::layers::chars(st, id).is(card_model::CardType::Creature)
                            }
                        };
                        if applies {
                            set.insert(id);
                        }
                    }
                }
                UntapSubject::Matching(what) => {
                    let what = crate::chosen::bind_for(st, what, source);
                    set.extend(st.zones.battlefield.iter().copied().filter(|&id| {
                        crate::layers::matches(
                            st,
                            &what,
                            &crate::layers::chars(st, id),
                            st.object(id),
                            source,
                            controller,
                        )
                    }));
                }
            }
        }
    }
    extra
}

/// CR 502.3, 611.2c. The target player's next step fixes this
/// group after phasing. Consume the rule even with no matches.
fn opponent_untap_rules(
    st: &GameState,
    restrictions: &mut BTreeSet<u32>,
    blocked: &mut BTreeSet<ObjectId>,
) {
    use card_model::{AbilityDef, UntapSubject};
    let player = st.turn.active;
    for (effect, _, ability) in crate::effects::lasting_abilities(st) {
        if effect.affected_player == Some(player)
            && let AbilityDef::DoesntUntap {
                what: UntapSubject::Matching(s),
                only_if: None,
            } = ability
        {
            restrictions.insert(effect.id);
            blocked.extend(st.zones.battlefield.iter().copied().filter(|&id| {
                crate::layers::matches(
                    st,
                    s,
                    &crate::layers::chars(st, id),
                    st.object(id),
                    effect.source,
                    player,
                )
            }));
        }
    }
}

/// D-134: the effect follows the permanent, including through a change of control.
fn untap_restrictions(
    st: &GameState,
    active: PlayerId,
) -> impl Iterator<Item = (u32, crate::ids::ObjectId)> {
    crate::effects::lasting_abilities(st).filter_map(move |(e, _, a)| {
        let object = e.about?;
        // CR 702.26f. Expire a player-relative restriction even
        // if its permanent is now phased out or controlled by a
        // different player. Other players' steps leave it intact.
        if matches!(a, card_model::AbilityDef::DoesntUntapAtTargetStep) {
            return (e.affected_player == Some(active)).then_some((e.id, object));
        }
        (matches!(a, card_model::AbilityDef::DoesntUntapNext)
            && st.object(object).zone == Zone::Battlefield
            && crate::layers::controller_of(st, object) == active)
            .then_some((e.id, object))
    })
}

/// D-1113. The eligible set and all limits are fixed before
/// any attempts to untap. Preserve battlefield order for the action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimitedUntap {
    eligible: Vec<ObjectId>,
    chosen: BTreeSet<ObjectId>,
    limits: Vec<(BTreeSet<ObjectId>, usize)>,
    restrictions: BTreeSet<u32>,
}

impl LimitedUntap {
    fn begin(st: &mut GameState, eligible: Vec<ObjectId>, restrictions: BTreeSet<u32>) -> Flow {
        let mut limits = Vec::new();
        for rule in crate::players::in_force(st) {
            let card_model::PlayerRule::UntapLimit { what, count } = rule.rule else {
                continue;
            };
            if !rule.about(st.turn.active) || eligible.len() <= *count as usize {
                continue;
            }
            let group: BTreeSet<_> = eligible
                .iter()
                .copied()
                .filter(|&id| {
                    let c = crate::layers::chars(st, id);
                    c.controller == st.turn.active
                        && crate::layers::matches(
                            st,
                            what,
                            &c,
                            st.object(id),
                            rule.source,
                            rule.controller,
                        )
                })
                .collect();
            if group.len() > *count as usize {
                limits.push((group, *count as usize));
            }
        }
        Self {
            eligible,
            chosen: BTreeSet::new(),
            limits,
            restrictions,
        }
        .run(st, None)
    }

    pub(crate) fn run(mut self, st: &mut GameState, input: Option<Input>) -> Flow {
        if let Some(answer) = input {
            let Some(OptionDesc::Card { card }) = answer.picked_one() else {
                unreachable!("validated untap choice");
            };
            self.chosen.insert(*card);
            // A land creature uses a slot in both a land limit and
            // a creature limit. Remove all excluded cards first.
            for (group, count) in &self.limits {
                if group.intersection(&self.chosen).count() == *count {
                    self.eligible
                        .retain(|id| !group.contains(id) || self.chosen.contains(id));
                }
            }
        }
        let mut contested = BTreeSet::new();
        for (group, count) in &self.limits {
            if self.eligible.iter().filter(|id| group.contains(id)).count() > *count {
                contested.extend(group.difference(&self.chosen).copied());
            }
        }
        let active = st.turn.active;
        if !contested.is_empty() {
            let options = self
                .eligible
                .iter()
                .copied()
                .filter(|id| contested.contains(id))
                .map(|card| OptionDesc::Card { card })
                .collect();
            return Flow::ask_one(
                Frame::LimitedUntap(alloc::boxed::Box::new(self)),
                active,
                ChoiceKind::ChooseUntap,
                options,
            );
        }
        // CR 122.1d. Stun can replace the attempt only now.
        if !self.eligible.is_empty() {
            execute(
                st,
                GameAction::UntapTogether {
                    objects: self.eligible,
                    cause: crate::events::TapCause::UntapStep,
                },
            );
        }
        if !self.restrictions.is_empty() {
            execute(
                st,
                GameAction::EndUntapRestrictions {
                    ids: self.restrictions,
                },
            );
        }
        if !st.player(active).exerted_until_untap.is_empty() {
            execute(st, GameAction::EndExert { player: active });
        }
        // CR 502.4. No priority during this step.
        Flow::then(Frame::Step(StepStage::End {
            repeat_cleanup: false,
        }))
    }
}

pub(super) fn end_turn(st: &mut GameState) -> Flow {
    finish_early(st, StepStage::FinishEarly)
}

/// CR 725.2g. Elsewhere the instruction has no effect, including
/// on the rest of the stack and pending triggers.
pub(super) fn end_combat_phase(st: &mut GameState) -> Option<Flow> {
    (Step::BeginningOfCombat..=Step::EndOfCombat)
        .contains(&st.turn.step)
        .then(|| finish_early(st, StepStage::FinishCombatEarly))
}

/// CR 725.1a–c, 725.2a–c. Discard normal continuations. Spells leave
/// in one event, subject to ordinary replacements. Ability objects
/// have no associated cards and are removed directly.
fn finish_early(st: &mut GameState, after: StepStage) -> Flow {
    use crate::{events::StackExit, stack::StackKind};
    execute(st, GameAction::ForgetWaitingTriggers);
    st.frames.clear();
    let mut spells = Vec::new();
    let mut abilities = Vec::new();
    for object in &st.stack {
        match object.kind {
            StackKind::Spell => {
                spells.push(Proposed::moving(object.id, Zone::Exile, MoveCause::Rule))
            }
            StackKind::Ability { .. } => abilities.push(object.id),
        }
    }
    for ability in abilities {
        execute(
            st,
            GameAction::RemoveAbility {
                ability,
                reason: StackExit::Exiled,
            },
        );
    }
    let mut frames = vec![
        Frame::Step(after),
        Frame::StateCheck(StateCheckFrame {
            defer_triggers: true,
            ..StateCheckFrame::new()
        }),
    ];
    if !spells.is_empty() {
        frames.push(Frame::Apply(ApplyFrame::new(st, spells)));
    }
    Flow::Continue(frames)
}

fn empty_mana_pools(st: &GameState, next: Frame) -> Flow {
    // CR 500.5, 616.1. Each pool empties as a single event.
    // Snapshot retention before changing any of the pools.
    let losses: Vec<_> = st
        .apnap_order()
        .into_iter()
        .filter_map(|player| {
            let p = st.player(player);
            (!p.mana_pool.is_empty() || !p.restricted_mana.is_empty()).then(|| Proposed::LoseMana {
                player,
                keep: crate::players::keep_mana(st, player),
                convert: None,
            })
        })
        .collect();
    if losses.is_empty() {
        return Flow::then(next);
    }
    Flow::Continue(vec![next, Frame::Apply(ApplyFrame::new(st, losses))])
}

/// CR 514.2. Determine all removals before any change. A phased-out
/// permanent still loses its damage but contributes no static abilities.
fn damage_to_clear(st: &GameState) -> Vec<ObjectId> {
    let mut marked: Vec<_> = st
        .zones
        .battlefield
        .iter()
        .chain(&st.zones.phased_out)
        .copied()
        .filter(|&id| st.object(id).damage_marked > 0)
        .collect();
    if marked.is_empty() {
        return marked;
    }
    let view = crate::layers::view(st);
    let mut rules = Vec::new();
    for (&id, source) in view.iter() {
        for &ability in &source.abilities {
            if let card_model::AbilityDef::KeepMarkedDamage { creatures } =
                st.catalog.ability(ability)
            {
                rules.push((id, source.controller, *creatures));
            }
        }
    }
    marked.retain(|id| {
        !rules
            .iter()
            .any(|&(source, controller, creatures)| match creatures {
                None => source == *id,
                Some(who) => view.get(id).is_some_and(|c| {
                    c.is(card_model::CardType::Creature)
                        && triggers::who_matches(who, c.controller, controller)
                }),
            })
    });
    marked
}

impl StepStage {
    pub(crate) fn run(self, st: &mut GameState, input: Option<Input>) -> Flow {
        debug_assert!(input.is_none(), "step driver never suspends");
        let step = st.turn.step;
        let ap = st.turn.active;
        match self {
            StepStage::Begin => {
                // CR 103.8a,c and 614.7. The two-player opening
                // turn has no ordinary draw step. This leaves no
                // beginning, replacement event or priority. An added
                // beginning phase still includes its own draw step.
                if step == Step::Draw
                    && st.turn.turn_number == 1
                    && st.turn.phases.resume.is_none()
                    && !st.began_multiplayer()
                    && Some(ap) == st.turn.starting_player
                {
                    execute(st, GameAction::SkipDrawStep);
                    return Flow::then(Frame::Step(StepStage::Begin));
                }
                // CR 614.10, 616.1: replace a step before even its beginning.
                // Apply advances to the next step on a skip. Competing skips
                // give the active player a replacement choice.
                let event = match step {
                    Step::Untap => Some(Proposed::UntapStep { player: ap }),
                    Step::Upkeep => Some(Proposed::UpkeepStep { player: ap }),
                    Step::Draw => Some(Proposed::DrawStep { player: ap }),
                    Step::PrecombatMain | Step::PostcombatMain | Step::BeginningOfCombat => {
                        let part = if step.is_main_phase() {
                            card_model::TurnPart::Main
                        } else {
                            card_model::TurnPart::Combat
                        };
                        crate::effects::lasting_abilities(st)
                            .any(|(e, _, a)| {
                                e.affected_player == Some(ap)
                                    && matches!(a, card_model::AbilityDef::Replacement {
                                        replaces: card_model::Replaces::TurnPart(want), ..
                                    } if *want == part)
                            })
                            .then_some(Proposed::Phase { player: ap, part })
                    }
                    _ => None,
                };
                if let Some(event) = event {
                    let frame = ApplyFrame::new(st, vec![event]);
                    if !crate::replacement::applicable(st, &frame.queue[0]).is_empty() {
                        return Flow::Continue(vec![
                            Frame::Step(StepStage::Begin),
                            Frame::Apply(frame),
                        ]);
                    }
                }
                // A skipped main phase never counts as the second main (CR 505.1b).
                if step == Step::PostcombatMain && !st.turn.phases.after_second_main.is_empty() {
                    execute(st, GameAction::BeginSecondMain);
                }
                if step == Step::Draw {
                    // Record the boundary even if the turn-based draw
                    // is later replaced (CR 504.1, 614.6).
                    st.turn.draws_before_step = st.player(ap).drawn_this_turn;
                }
                if step == Step::End
                    && st
                        .lasting
                        .iter()
                        .any(|e| e.until_your_next_end_step && e.controller == ap)
                {
                    execute(st, GameAction::BeginEndStep { active: ap });
                }
                if step == Step::BeginningOfCombat && !st.turn.combat_control.pending.is_empty() {
                    execute(st, GameAction::BeginCombatControl);
                }
                st.emit(Event::StepBegan { step });
                // CR 603.2b / 500.6: "at the beginning of" triggers trigger now; they go on
                // the stack the next time a player would receive priority (502.4 for untap).
                triggers::detect_step(st, step);
                // CR 702.30a: clear only after every echo instance saw the
                // same interval and only for an upkeep that actually began.
                if step == Step::Upkeep {
                    execute(st, GameAction::BeginUpkeep { active: ap });
                }
                match step {
                    Step::Untap => {
                        // CR 502.1, 702.26a (D-108): first, at once, the active player's
                        // permanents with phasing phase out and those that phased out under
                        // their control phase in. CR 702.26n: one waiting for a round more.
                        // CR 702.26f: one about to phase out still reached its
                        // controller's untap step. Also include those phasing in below.
                        let (mut restrictions, mut blocked): (BTreeSet<_>, BTreeSet<_>) =
                            untap_restrictions(st, ap).unzip();
                        let phase_in: Vec<_> = st
                            .zones
                            .phased_out
                            .iter()
                            .copied()
                            .filter(|&id| {
                                st.object(id).phased.is_some_and(|p| {
                                    p.by == ap && !p.indirectly && p.until.is_none() && p.wait == 0
                                })
                            })
                            .collect();
                        let phase_out: Vec<_> = st
                            .zones
                            .battlefield
                            .iter()
                            .copied()
                            .filter(|&id| {
                                crate::layers::controller_of(st, id) == ap
                                    && crate::layers::chars(st, id)
                                        .has(card_model::Keyword::Phasing)
                            })
                            .collect();
                        for id in st.zones.phased_out.clone() {
                            if let Some(p) = st.object_mut(id).phased.as_mut()
                                && p.by == ap
                                && p.wait > 0
                            {
                                p.wait -= 1;
                            }
                        }
                        let phases = !phase_in.is_empty() || !phase_out.is_empty();
                        if !phase_out.is_empty() {
                            execute(st, GameAction::PhaseOut { objects: phase_out });
                        }
                        if !phase_in.is_empty() {
                            execute(st, GameAction::PhaseIn { objects: phase_in });
                        }
                        // CR 502.2. Phasing is complete, nothing has untapped,
                        // and a skipped step never reaches this point.
                        crate::day_night::untap_check(st);
                        // CR 502.3 (2026-11-06): determine the whole set, then untap.
                        // A restricted permanent doesn't try, so a stun counter stays
                        // (122.1d). Even if already untapped, the restriction expires.
                        if phases {
                            for (effect, object) in untap_restrictions(st, ap) {
                                restrictions.insert(effect);
                                blocked.insert(object);
                            }
                        }
                        opponent_untap_rules(st, &mut restrictions, &mut blocked);
                        // D-196, D-2024. The one-step restrictions
                        // already selected the step they bar, including
                        // extra untaps. The remaining static prohibitions
                        // apply only during each controller's own step.
                        let mut own_step = BTreeSet::new();
                        let extra = static_untap_sets(st, &mut own_step);
                        let untap: Vec<_> = st
                            .zones
                            .battlefield
                            .iter()
                            .copied()
                            .filter(|id| {
                                st.object(*id).tapped
                                    // CR 701.43a. The player who exerted it matters,
                                    // even if someone else now controls it.
                                    && !st.player(ap).exerted_until_untap.contains(id)
                                    && !blocked.contains(id)
                                    && (extra.contains(id)
                                        || (!own_step.contains(id)
                                            && crate::layers::controller_of(st, *id) == ap))
                            })
                            .collect();
                        LimitedUntap::begin(st, untap, restrictions)
                    }
                    Step::Draw => {
                        // CR 800.4j: no draw if the active player has left the game.
                        if !st.in_game(ap) {
                            return Flow::then(Frame::Step(StepStage::Priority));
                        }
                        // CR 121.2c, 504.1, 614.11. One turn-based
                        // action with individual replaceable draws.
                        let mut draws = vec![Proposed::Draw { player: ap }];
                        let emblems = crate::effects::emblems(st);
                        if !emblems.is_empty() {
                            for player in st.apnap_order().into_iter().skip(1) {
                                for &id in &emblems {
                                    if st.object(id).controller == player {
                                        draws.extend(crate::layers::abilities(st,id).iter().filter_map(|(_,a)|
                                            matches!(a,card_model::AbilityDef::DrawDuringOpponentsDrawSteps)
                                                .then_some(Proposed::Draw{player})
                                        ));
                                    }
                                }
                            }
                        }
                        let draw = ApplyFrame::new(st, draws);
                        Flow::Continue(vec![Frame::Step(StepStage::Priority), Frame::Apply(draw)])
                    }
                    Step::DeclareAttackers => Flow::Continue(vec![
                        Frame::Step(StepStage::Priority),
                        Frame::DeclareAttackers(DeclareAttackersFrame::new(st)),
                    ]),
                    Step::DeclareBlockers => Flow::Continue(vec![
                        Frame::Step(StepStage::Priority),
                        Frame::DeclareBlockers(DeclareBlockersFrame::new(st)),
                    ]),
                    Step::CombatDamage => Flow::Continue(vec![
                        Frame::Step(StepStage::Priority),
                        Frame::CombatDamage(CombatDamageFrame::default()),
                    ]),
                    Step::Cleanup => Flow::Continue(vec![
                        Frame::Step(StepStage::AfterCleanupDiscard),
                        Frame::CleanupDiscard { player: ap },
                    ]),
                    // CR 505.4, 715.3c: a lore counter on each of the active player's Sagas,
                    // then priority (505.6). (No Archenemy or Attraction actions: 505.3,
                    // 505.5.)
                    Step::PrecombatMain => {
                        let lore = crate::sagas::lore_as_main_phase_begins(st, ap);
                        if lore.is_empty() {
                            return Flow::then(Frame::Step(StepStage::Priority));
                        }
                        Flow::Continue(vec![
                            Frame::Step(StepStage::Priority),
                            Frame::Apply(ApplyFrame::new(st, lore)),
                        ])
                    }
                    // CR 503.1, 507 (FFA: all opponents are defending players), 511.1, 513.1.
                    Step::Upkeep
                    | Step::BeginningOfCombat
                    | Step::EndOfCombat
                    | Step::PostcombatMain
                    | Step::End => Flow::then(Frame::Step(StepStage::Priority)),
                }
            }
            // CR 117.3a (CR 800.4j: the next player if the active player has left).
            StepStage::Priority => Flow::Continue(vec![
                Frame::Step(StepStage::End {
                    repeat_cleanup: false,
                }),
                Frame::Priority(PriorityFrame::new(st.first_priority_player(), 0)),
            ]),
            StepStage::AfterCleanupDiscard => {
                // CR 514.2: simultaneously, all marked damage is removed (from phased-out
                // permanents too) and "until end of turn" / "this turn" effects end.
                for object in damage_to_clear(st) {
                    execute(st, GameAction::RemoveDamage { object });
                }
                execute(st, GameAction::ExpireEndOfTurn);
                // CR 514.3a / 704.3: check SBAs and triggers.
                Flow::Continue(vec![
                    Frame::Step(StepStage::CleanupChecked),
                    Frame::StateCheck(StateCheckFrame::new()),
                ])
            }
            StepStage::CleanupChecked => {
                if st.is_over() {
                    return Flow::done();
                }
                // CR 514.3a: if SBAs were performed or triggers put on the stack, the active
                // player gets priority, and then another cleanup step begins.
                if st.last_check_acted {
                    Flow::Continue(vec![
                        Frame::Step(StepStage::End {
                            repeat_cleanup: true,
                        }),
                        Frame::Priority(PriorityFrame::new(st.first_priority_player(), 0)),
                    ])
                } else {
                    Flow::then(Frame::Step(StepStage::End {
                        repeat_cleanup: false,
                    }))
                }
            }
            StepStage::Advance => next_turn(st),
            StepStage::End { repeat_cleanup } => {
                empty_mana_pools(st, Frame::Step(StepStage::AfterMana { repeat_cleanup }))
            }
            StepStage::FinishEarly | StepStage::FinishCombatEarly => {
                if st.combat.is_some()
                    || (Step::BeginningOfCombat..=Step::EndOfCombat).contains(&step)
                {
                    execute(st, GameAction::EndCombat);
                }
                let next = if self == StepStage::FinishCombatEarly {
                    StepStage::AdvanceAfterCombat
                } else {
                    StepStage::JumpToCleanup
                };
                empty_mana_pools(st, Frame::Step(next))
            }
            StepStage::AdvanceAfterCombat => {
                st.turn.advance_after_combat();
                Flow::then(Frame::Step(StepStage::Begin))
            }
            StepStage::JumpToCleanup => {
                st.turn.phases = Default::default();
                st.turn.step = Step::Cleanup;
                Flow::then(Frame::Step(StepStage::Begin))
            }
            StepStage::AfterMana { repeat_cleanup } => {
                // CR 510.4: after a first-strike damage step comes a second damage step.
                if step == Step::CombatDamage
                    && let Some(c) = st.combat.as_mut()
                    && c.extra_damage_step
                    && c.damage_step == 0
                {
                    c.damage_step = 1;
                    return Flow::then(Frame::Step(StepStage::Begin));
                }
                if step == Step::EndOfCombat {
                    // CR 511.3: all creatures are removed from combat.
                    execute(st, GameAction::EndCombat);
                }
                if repeat_cleanup {
                    return Flow::then(Frame::Step(StepStage::Begin));
                }
                let next = match step {
                    // CR 508.8. Skip only when nothing was declared
                    // or put onto the battlefield attacking.
                    Step::DeclareAttackers
                        if st.combat.as_ref().is_none_or(|c| {
                            c.attackers.is_empty() && c.declared.is_empty() && !c.entered_attacking
                        }) =>
                    {
                        Some(Step::EndOfCombat)
                    }
                    _ => st.turn.next_step(),
                };
                match next {
                    Some(s) => st.turn.step = s,
                    None => return next_turn(st),
                }
                Flow::then(Frame::Step(StepStage::Begin))
            }
        }
    }
}

/// CR 514.1: the active player discards down to their maximum hand size (CR 402.2: which
/// rules may change, or take away).
pub(crate) fn cleanup_discard(st: &mut GameState, player: PlayerId, input: Option<Input>) -> Flow {
    let hand: Vec<_> = st.zones.hands[player.index()].clone();
    let excess = match crate::players::max_hand_size(st, player) {
        Some(max) => hand.len().saturating_sub(max as usize),
        None => 0,
    };
    if let Some(inp) = input {
        // CR 701.9a: discarded cards go to the graveyard (replaceable, e.g. "exile instead").
        let moves = inp
            .picked()
            .into_iter()
            .map(|o| match o {
                OptionDesc::Card { card } => {
                    Proposed::moving(*card, Zone::Graveyard, MoveCause::Discard)
                }
                _ => unreachable!(),
            })
            .collect();
        return Flow::then(Frame::Apply(ApplyFrame::new(st, moves)));
    }
    if excess == 0 {
        return Flow::done();
    }
    let options = hand
        .into_iter()
        .map(|card| OptionDesc::Card { card })
        .collect();
    Flow::ask(
        Frame::CleanupDiscard { player },
        player,
        ChoiceKind::Discard,
        Primitive::PickN {
            min: excess,
            max: excess,
        },
        options,
    )
}
