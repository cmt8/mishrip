//! Apply counter changes and remember totals for this turn.

use super::*;

pub(super) fn put_counters(
    st: &mut GameState,
    object: ObjectId,
    kind: CounterKind,
    n: u32,
) -> ActionResult {
    if n > 0 {
        // CR 613.7c: a keyword counter's timestamp, renewed for every counter of its
        // kind (it orders the keyword in layer 6, 613.1f).
        if kind.keyword().is_some() {
            let t = st.alloc_timestamp();
            st.object_mut(object).counter_stamps.insert(kind, t);
        }
        let have = st.object_mut(object).counters.entry(kind).or_default();
        *have = have.saturating_add(n);
        st.counters_placed_this_turn.insert((object, kind));
        st.emit(Event::CountersPut { object, kind, n });
    }
    ActionResult::Done
}

pub(super) fn remove_player_counters(
    st: &mut GameState,
    player: PlayerId,
    kind: CounterKind,
    n: u32,
) -> ActionResult {
    let p = st.player_mut(player);
    let have = p.counters.entry(kind).or_default();
    let n = n.min(*have);
    *have -= n;
    if *have == 0 {
        p.counters.remove(&kind);
    }
    if n > 0 {
        if kind == card_model::CounterKind::ENERGY {
            p.energy_removed_this_turn = p.energy_removed_this_turn.saturating_add(n);
        }
        st.emit(Event::PlayerCountersRemoved { player, kind, n });
    }
    ActionResult::Done
}

pub(super) fn remove_counters(
    st: &mut GameState,
    object: ObjectId,
    kind: CounterKind,
    n: u32,
) -> ActionResult {
    let o = st.object_mut(object);
    let have = o.counters.entry(kind).or_default();
    let n = n.min(*have);
    *have -= n;
    if *have == 0 {
        o.counters.remove(&kind);
        o.counter_stamps.remove(&kind);
    }
    if n > 0 {
        let zone = o.zone;
        let last_time = kind == CounterKind::TIME && !o.counters.contains_key(&kind);
        let defeated = zone == Zone::Battlefield
            && kind == CounterKind::DEFENSE
            && !o.counters.contains_key(&kind);
        // Check on removal, even when the next instruction
        // puts another such counter on it (CR 611.2b).
        if !o.counters.contains_key(&kind) {
            end_counter_durations(st, object, Some(kind));
        }
        st.emit(Event::CountersRemoved { object, kind, n });
        if zone == Zone::Battlefield {
            crate::triggers::detect_counter_removal(st, object, kind, n);
        }
        if defeated {
            crate::triggers::detect_defeat(st, object);
        }
        if zone == Zone::Exile && kind == CounterKind::TIME {
            crate::triggers::detect_exile_time_removal(st, object, n, last_time);
        }
        if last_time {
            match zone {
                Zone::Exile => crate::triggers::detect_suspend(st, object, true),
                Zone::Battlefield => crate::triggers::detect_vanishing(st, object),
                _ => {}
            }
        }
    }
    ActionResult::Done
}

pub(super) fn record_counter_totals(
    st: &mut GameState,
    totals: Vec<(PlayerId, card_model::CounterHistory, u32)>,
) -> ActionResult {
    for (player, kind, count) in totals {
        let n = st
            .player_mut(player)
            .counter_totals_this_turn
            .entry(kind)
            .or_default();
        *n = n.saturating_add(count);
    }
    ActionResult::Done
}
