//! Set up extra phases and turns, including skipped steps.

use super::*;

pub(super) fn skip_extra_turn(st: &mut GameState, player: PlayerId) -> ActionResult {
    // Grants for departed seats remain until the turn driver
    // handles expiration across those seats (CR 800.4m).
    let grants = &mut st.turn.extra_turns;
    let i = grants
        .iter()
        .rposition(|g| g.player == player)
        .expect("scheduled extra turn");
    grants[i].count -= 1;
    if grants[i].count == 0 {
        grants.remove(i);
    }
    ActionResult::Done
}

pub(super) fn begin_upkeep(st: &mut GameState, active: PlayerId) -> ActionResult {
    st.turn.phases.first_upkeep_deferred = false;
    // CR 702.26d: phasing doesn't interrupt control history. A
    // phased-out permanent didn't trigger, but the upkeep happened.
    for o in st.objects.values_mut() {
        if o.new_since_upkeep && o.last_controller == active {
            o.new_since_upkeep = false;
        }
    }
    ActionResult::Done
}

pub(super) fn grant_extra_phases(
    st: &mut GameState,
    after: card_model::PhaseBoundary,
    phase: card_model::AddedPhase,
    count: u32,
    followed_by_main: bool,
    delayed: Option<u32>,
    redirected: Option<crate::turn::RedirectedAttack>,
) -> ActionResult {
    if count > 0 {
        let deferred = after == card_model::PhaseBoundary::SecondMain
            && st.turn.step != crate::turn::Step::PostcombatMain;
        st.turn.phases.add(
            deferred,
            phase,
            count,
            followed_by_main,
            delayed,
            redirected,
        );
        st.emit(Event::ExtraPhasesGranted {
            phase,
            count,
            followed_by_main,
        });
    }
    ActionResult::Done
}

pub(super) fn grant_extra_turns(
    st: &mut GameState,
    grant: crate::turn::ExtraTurns,
) -> ActionResult {
    if grant.count > 0 && st.in_game(grant.player) {
        st.emit(Event::ExtraTurnsGranted {
            player: grant.player,
            count: grant.count,
            skip_untap: matches!(
                grant.special,
                Some(crate::turn::TurnEffect::SkipUntap { .. })
            ),
            lose_at_end: matches!(grant.special, Some(crate::turn::TurnEffect::LoseAtEnd(_))),
        });
        st.turn.extra_turns.push(grant);
    }
    ActionResult::Done
}
