//! Restart the game at the boundary between CR 728 and CR 103.
//!
//! The state constructor is shared with initial setup. Preserve only
//! physical cards, player seats, outside registrations and the engine's
//! replay stream. In particular, there are no old zone-change events,
//! leave triggers, priority passes or resolution continuations.

use super::*;
use crate::events::RestartedCard;
use crate::objects::MergedPart;

pub(super) fn restart(st: &mut GameState, starting: PlayerId, exempt: &[ObjectId]) -> ActionResult {
    // CR 702.143f, 708.9, 728.1. End the old game without
    // assigning a result. Complete its public reveals before
    // replacing any of the objects in the event stream.
    reveal_face_down(st, None);
    let mut next = crate::engine::fresh_state(st.config.clone(), st.catalog.clone(), st.seed);
    next.frames.clear();
    next.turn.starting_player = Some(starting);
    next.turn.active = starting;
    next.turn.restarted_players = Some(st.players_in_game() as u8);
    for seat in &mut next.players {
        seat.has_lost = !st.in_game(seat.id);
        if !seat.has_lost {
            seat.outside_companion = st.player(seat.id).outside_companion;
        }
    }

    // CR 728.1 (2026-11-06). A new game within the same deterministic
    // session. A response, object or timestamp from the first game
    // cannot accidentally refer to something in the second game.
    next.rng = st.rng.clone();
    next.next_object_id = st.next_object_id;
    next.next_card_instance = st.next_card_instance;
    next.next_timestamp = st.next_timestamp;
    next.next_effect_id = st.next_effect_id;
    next.generation = st.generation;
    next.decision_count = st.decision_count;
    next.event_count = st.event_count;
    next.log_hash = st.log_hash;
    next.out = core::mem::take(&mut st.out);

    // CR 728.2, 728.5a, 903.3. Walk the physical components rather
    // than the layer view. Phasing, face-down status, control, copy
    // effects, meld and merging cannot change card membership.
    next.commanders.extend(
        st.commanders
            .iter()
            .copied()
            .filter(|&(owner, _)| st.in_game(owner)),
    );
    for &(_, instance) in &next.commanders {
        next.commander_cards
            .insert(instance, st.commander_cards[&instance]);
    }
    let mut physical = Vec::new();
    for o in st.objects.values() {
        if !st.in_game(o.owner) || (o.zone == Zone::Command && !st.is_commander(o.id)) {
            continue;
        }
        for part in core::iter::once(MergedPart::of(o)).chain(o.remaining_parts()) {
            if part.is_token {
                continue;
            }
            let zone = if exempt.contains(&o.id) {
                Zone::Exile
            } else if next.commander_cards.contains_key(&part.instance) {
                Zone::Command
            } else {
                Zone::Library
            };
            physical.push((o.owner, part, zone));
        }
    }
    // Reissue public objects first. Their IDs cannot encode where
    // hidden cards of either owner used to be.
    physical.sort_by_key(|&(owner, part, zone)| (zone == Zone::Library, owner, part.instance));
    let mut cards = Vec::with_capacity(physical.len());
    for (owner, part, zone) in physical {
        let card = part.card;
        let object = crate::engine::place_card(&mut next, owner, card, zone, part.instance);
        match zone {
            Zone::Exile => next.zones.exile.push(object),
            Zone::Command => next.zones.command.push(object),
            Zone::Library => next.zones.libraries[owner.index()].push(object),
            _ => unreachable!(),
        }
        cards.push(RestartedCard {
            object,
            owner,
            card,
            zone,
        });
    }
    next.emit(Event::GameRestarted { starting, cards });
    *st = next;
    ActionResult::Done
}
