//! CR 702.145, 732 (2026-11-06). A public game designation.
//! See docs/rules-notes/d244-day-night.md.

use crate::actions::{GameAction, execute};
use crate::state::GameState;
use crate::turn::TimeOfDay::{Day, Night};
use alloc::vec::Vec;
use card_model::Keyword;

/// CR 502.2, 732.2a–c. After phasing and before untapping.
/// Only the preceding turn's active player matters.
pub(crate) fn untap_check(st: &mut GameState) {
    // CR 702.26. A permanent can have just phased in.
    sync(st);
    crate::ascend::sync(st);
    let Some(casts) = st.turn.previous_casts else {
        return;
    };
    let next = match st.time_of_day {
        Some(Day) if casts.active_player == 0 => Night,
        Some(Night) if casts.active_player >= 2 => Day,
        _ => return,
    };
    execute(st, GameAction::SetTimeOfDay(next));
}

/// CR 732.1. A switch from an unmarked game makes it night.
pub(crate) fn change(st: &mut GameState, change: card_model::DayNightChange) {
    use card_model::DayNightChange;
    let next = match change {
        DayNightChange::Day => Day,
        DayNightChange::Night => Night,
        DayNightChange::Switch if st.time_of_day == Some(Night) => Day,
        DayNightChange::Switch => Night,
    };
    execute(st, GameAction::SetTimeOfDay(next));
}

/// CR 702.145c–g. These rules act immediately, without a state
/// check or priority. Use the layered abilities: a permanent can
/// lose or regain one, or acquire it by becoming a copy.
pub(crate) fn sync(st: &mut GameState) {
    while st.transforming.is_none() {
        let view = crate::layers::view(st);
        let mut has_day = false;
        let mut has_night = false;
        let mut flip = Vec::new();
        for &id in &st.zones.battlefield {
            let c = &view[&id];
            let day = c.has(Keyword::Daybound);
            let night = c.has(Keyword::Nightbound);
            has_day |= day;
            has_night |= night;
            let expected = match st.time_of_day {
                Some(Night) if day => Some(0),
                Some(Day) if night => Some(1),
                _ => None,
            };
            if expected.is_some_and(|face| {
                crate::copy::turning(&st.catalog, st.object(id)).any(|(_, p)| p.face == face)
            }) {
                flip.push(id);
            }
        }
        if st.time_of_day.is_none() && (has_day || has_night) {
            // CR 702.145d,g. Day wins a simultaneous appearance.
            execute(
                st,
                GameAction::SetTimeOfDay(if has_day { Day } else { Night }),
            );
            continue;
        }
        if flip.is_empty() {
            return;
        }
        // Snapshot the entire set before transforming any. The new
        // faces may expose further abilities. Each object can change
        // only once while the designation stays the same.
        execute(st, GameAction::TransformTogether(flip));
    }
}
