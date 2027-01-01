//! Transfer control of permanents, spells and players, tracking prior controllers.

use super::*;

pub(super) fn give_control(st: &mut GameState, grants: Vec<(ObjectId, PlayerId)>) -> ActionResult {
    let before = crate::layers::before_control_change(st);
    for (object, controller) in grants {
        install_continuous(
            st,
            object,
            controller,
            alloc::vec![object],
            alloc::vec![ContinuousEffect::GainControl],
            Duration::Game,
            st.face_card(object),
        );
    }
    crate::layers::sync_control(st, before);
    ActionResult::Done
}

pub(super) fn exchange_control(
    st: &mut GameState,
    source: ObjectId,
    card: CardDefId,
    grants: [(ObjectId, PlayerId); 2],
) -> ActionResult {
    let before = crate::layers::before_control_change(st);
    for (object, controller) in grants {
        // D-1740. Both controllers have already been checked.
        // Sync the battlefield only after the spell has changed hands.
        if st.stack_object(object).is_some() {
            gain_spell_control(st, object, controller);
            continue;
        }
        install_continuous(
            st,
            source,
            controller,
            alloc::vec![object],
            alloc::vec![ContinuousEffect::GainControl],
            Duration::Game,
            card,
        );
    }
    crate::layers::sync_control(st, before);
    ActionResult::Done
}

pub(super) fn control_groups(
    st: &mut GameState,
    source: ObjectId,
    card: CardDefId,
    groups: Vec<(PlayerId, Vec<ObjectId>)>,
    haste: bool,
    until_end_of_turn: bool,
) -> ActionResult {
    let before = crate::layers::before_control_change(st);
    for (controller, objects) in groups {
        if !objects.is_empty() {
            let mut effects = alloc::vec![ContinuousEffect::GainControl];
            if haste {
                effects.push(ContinuousEffect::AddKeywords(alloc::vec![
                    card_model::Keyword::Haste
                ]));
            }
            install_continuous(
                st,
                source,
                controller,
                objects,
                effects,
                if until_end_of_turn {
                    Duration::Turn
                } else {
                    Duration::Game
                },
                card,
            );
        }
    }
    crate::layers::sync_control(st, before);
    ActionResult::Done
}

pub(super) fn control_changed(
    st: &mut GameState,
    object: ObjectId,
    controller: PlayerId,
) -> ActionResult {
    // CR 701.54a. Regaining control does not restore the designation.
    for p in &mut st.players {
        if p.id != controller
            && let Some(ring) = &mut p.ring
            && ring.bearer == Some(object)
        {
            ring.bearer = None;
        }
    }
    // CR 406.3, 702.75a. Keep prior permissions to look.
    for id in &st.zones.exile {
        if let Some(o) = st.objects.get_mut(id)
            && o.face_down == Some(card_model::FaceDown::Hideaway)
            && matches!(o.special_exile,Some(crate::objects::SpecialExile::Linked{source,..}) if source==object)
            && !o.exile_viewers.contains(&controller)
        {
            o.exile_viewers.push(controller);
        }
    }
    st.lasting
        .retain(|e| !e.while_controlled || e.source != object || e.controller == controller);
    // CR 611.2b, 702.62a. A later change back does not
    // restore a duration that ended with loss of control.
    st.continuous.retain(|ci| {
        if ci.expiry == WHILE_SOURCE_CONTROLLED && ci.source == object {
            ci.controller == controller
        } else {
            ci.expiry != Some(Expiry::Control) || !ci.affected.contains(&object)
        }
    });
    let o = st.object_mut(object);
    o.last_controller = controller;
    o.summoning_sick = true;
    o.new_since_upkeep = true;
    // CR 506.4: a permanent whose controller changes is removed from combat. (An
    // attacker it was blocking stays blocked, CR 509.1h.)
    if let Some(c) = st.combat.as_mut() {
        c.remove_creature(object);
        st.generation += 1;
    }
    st.emit(Event::ControlChanged { object, controller });
    ActionResult::Done
}

pub(super) fn schedule_control(
    st: &mut GameState,
    player: PlayerId,
    controller: PlayerId,
    extra: bool,
) -> ActionResult {
    if st.in_game(player) {
        if let Some(plan) = st
            .turn
            .combat_control
            .pending
            .iter_mut()
            .find(|plan| plan.player == player)
        {
            plan.newer_turn = true;
        }
        let next = &mut st.turn.next_control;
        if let Some(plan) = next.iter_mut().find(|plan| plan.player == player) {
            plan.controller = controller;
            plan.extra = plan.extra.saturating_add(u32::from(extra));
        } else {
            next.push(crate::turn::TurnControl {
                player,
                controller,
                extra: u32::from(extra),
            });
        }
        st.emit(Event::TurnControlScheduled {
            player,
            controller,
            extra,
        });
    }
    ActionResult::Done
}

/// CR 724.1a. Replace the instruction for this combat alone.
pub(super) fn schedule_combat_control(
    st: &mut GameState,
    player: PlayerId,
    controller: PlayerId,
) -> ActionResult {
    use crate::turn::{CombatControl, CombatControlScope};
    if st.in_game(player) {
        let control = &mut st.turn.combat_control;
        control.pending.retain(|plan| plan.player != player);
        control.pending.push(CombatControl {
            player,
            controller,
            newer_turn: false,
        });
        if player == st.turn.active && control.current == Some(CombatControlScope::Covered) {
            control.current = None;
        }
        st.emit(Event::CombatControlScheduled { player, controller });
    }
    ActionResult::Done
}

/// CR 614.10a. Only an actual beginning of combat consumes an instruction.
pub(super) fn begin_combat_control(st: &mut GameState) -> ActionResult {
    use crate::turn::CombatControlScope;
    let player = st.turn.active;
    let control = &mut st.turn.combat_control;
    let Some(i) = control
        .pending
        .iter()
        .position(|plan| plan.player == player)
    else {
        return ActionResult::Done;
    };
    let plan = control.pending.remove(i);
    if control.current.take().is_none() && st.in_game(plan.controller) {
        st.turn.combat_control.current = Some(CombatControlScope::Active {
            prior: st.turn.controller,
        });
        let controller = (plan.controller != player).then_some(plan.controller);
        set_combat_controller(st, controller);
    }
    ActionResult::Done
}

fn set_combat_controller(st: &mut GameState, controller: Option<PlayerId>) {
    if st.turn.controller != controller {
        st.turn.controller = controller;
        st.emit(Event::CombatControlChanged {
            player: st.turn.active,
            controller,
        });
    }
}

pub(super) fn end_combat_control(st: &mut GameState) {
    if let Some(crate::turn::CombatControlScope::Active { prior }) =
        st.turn.combat_control.current.take()
    {
        set_combat_controller(st, prior.filter(|&p| st.in_game(p)));
    }
}

/// CR 800.4a. Remove both pending and suspended control.
pub(super) fn leave_combat_control(st: &mut GameState, player: PlayerId) {
    use crate::turn::CombatControlScope;
    let control = &mut st.turn.combat_control;
    control
        .pending
        .retain(|plan| plan.player != player && plan.controller != player);
    if player == st.turn.active
        || (control.current == Some(CombatControlScope::Covered)
            && !control
                .pending
                .iter()
                .any(|plan| plan.player == st.turn.active))
    {
        control.current = None;
    } else if st.turn.controller == Some(player) {
        end_combat_control(st);
    } else if control.current
        == Some(CombatControlScope::Active {
            prior: Some(player),
        })
    {
        control.current = Some(CombatControlScope::Active { prior: None });
    }
}

/// Keep the stack and the card in agreement. A spell can be in the
/// layer walk, but a control change here is not a change of permanent
/// control for summoning sickness or attachment bookkeeping.
pub(super) fn gain_spell_control(st: &mut GameState, object: ObjectId, controller: PlayerId) {
    if st.in_game(controller)
        && let Some(so) = st
            .stack
            .iter_mut()
            .find(|s| s.id == object && !s.is_ability())
        && so.controller != controller
    {
        so.previous_controllers.push(so.controller);
        so.controller = controller;
        record_spell_controller(st, object, controller);
    }
}

pub(super) fn record_spell_controller(st: &mut GameState, object: ObjectId, controller: PlayerId) {
    let o = st.object_mut(object);
    o.controller = controller;
    o.last_controller = controller;
    st.emit(Event::ControlChanged { object, controller });
}
