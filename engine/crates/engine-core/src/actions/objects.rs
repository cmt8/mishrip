//! Change the state of permanents, linked choices and exiled cards.

use super::*;

pub(super) fn encode(
    st: &mut GameState,
    card: ObjectId,
    bearer: ObjectId,
    trigger: u16,
) -> ActionResult {
    let owner = st.object(card).owner;
    let def = st.face_card(card);
    install_continuous(
        st,
        card,
        owner,
        alloc::vec![bearer],
        alloc::vec![ContinuousEffect::GrantAbilities(alloc::vec![trigger])],
        Duration::Until(Expiry::Encoded),
        def,
    );
    ActionResult::Done
}

pub(super) fn choose_linked(
    st: &mut GameState,
    source: ObjectId,
    player: PlayerId,
    mut choice: crate::objects::LinkedChoice,
) -> ActionResult {
    choice.ability = st.catalog.printed_ability(choice.ability);
    if let Some(o) = st.objects.get_mut(&source)
        && o.zone == Zone::Battlefield
        && !o.linked_choices.contains(&choice)
    {
        if matches!(
            choice.value,
            crate::objects::LinkedValue::EquipmentIdentity { .. }
        ) {
            o.linked_choices.retain(|old| {
                !matches!(
                    old.value,
                    crate::objects::LinkedValue::EquipmentIdentity { .. }
                ) || !old.matches(choice.ability, old.value)
            });
        }
        if matches!(choice.value, crate::objects::LinkedValue::LifeTotal(_)) {
            o.linked_choices.retain(|old| {
                !matches!(old.value, crate::objects::LinkedValue::LifeTotal(_))
                    || !old.matches(choice.ability, old.value)
            });
        }
        o.linked_choices.push(choice);
        st.layer_cache.invalidate();
    }
    st.emit(Event::LinkedChoice {
        player,
        source,
        value: choice.value,
    });
    ActionResult::Done
}

pub(super) fn link_death_copy(
    st: &mut GameState,
    card: ObjectId,
    token: ObjectId,
    ability: AbilityId,
) -> ActionResult {
    // The exile remains addressable even after a token
    // leaves. Moving the card itself drops all its links.
    let link = crate::objects::LinkedChoice {
        ability: st.catalog.printed_ability(ability),
        value: crate::objects::LinkedValue::Permanent(token),
    };
    if let Some(o) = st.objects.get_mut(&card)
        && o.zone == Zone::Exile
        && !o.linked_choices.contains(&link)
    {
        o.linked_choices.push(link);
    }
    ActionResult::Done
}

pub(super) fn set_next_adapt(st: &mut GameState, object: ObjectId, active: bool) -> ActionResult {
    if st
        .objects
        .get(&object)
        .is_some_and(|o| o.zone == Zone::Battlefield && o.next_adapt != active)
    {
        st.object_mut(object).next_adapt = active;
        st.emit(Event::AdaptPermission { object, active });
    }
    ActionResult::Done
}

pub(super) fn become_monstrous(st: &mut GameState, object: ObjectId, amount: u32) -> ActionResult {
    if st
        .objects
        .get(&object)
        .is_some_and(|o| o.zone == Zone::Battlefield && o.monstrosity.is_none())
    {
        st.object_mut(object).monstrosity = Some(amount);
        st.emit(Event::BecameMonstrous { object, amount });
        crate::triggers::detect_monstrous(st, object, amount);
    }
    ActionResult::Done
}

pub(super) fn solve_case(st: &mut GameState, object: ObjectId) -> ActionResult {
    if st
        .objects
        .get(&object)
        .is_some_and(|o| o.zone == Zone::Battlefield && !o.solved)
    {
        st.object_mut(object).solved = true;
        st.emit(Event::CaseSolved { object });
    }
    ActionResult::Done
}

pub(super) fn set_class_level(st: &mut GameState, object: ObjectId, level: u8) -> ActionResult {
    // A copy may have resolved first. The same level is no
    // change (CR 603.2e). Use the new abilities for the event.
    if st.still_there(object) && !st.object(object).has_level(level, false) {
        st.object_mut(object).class_level = Some(level);
        st.emit(Event::ClassLevelChanged { object, level });
        crate::triggers::detect_class_level(st, object, level);
    }
    ActionResult::Done
}

pub(super) fn link_exile(
    st: &mut GameState,
    object: ObjectId,
    source: ObjectId,
    ability: AbilityId,
    viewer: Option<PlayerId>,
) -> ActionResult {
    let controller = viewer
        .and_then(|_| st.objects.get(&source))
        .filter(|o| o.zone == Zone::Battlefield)
        .map(|_| crate::layers::controller_of(st, source));
    let o = st.object_mut(object);
    if let Some(player) = viewer {
        o.exile_viewers.push(player);
        if let Some(other) = controller.filter(|&c| c != player) {
            o.exile_viewers.push(other);
        }
    }
    debug_assert_eq!(o.zone, Zone::Exile);
    o.special_exile = Some(crate::objects::SpecialExile::Linked { source, ability });
    // D-567. The link itself may alter abilities in layer six.
    st.generation += 1;
    st.layer_cache.invalidate();
    ActionResult::Done
}

pub(super) fn lock_door(
    st: &mut GameState,
    player: PlayerId,
    object: crate::ObjectId,
    door: crate::rooms::Door,
) -> ActionResult {
    if let Some(o) = st.objects.get_mut(&object)
        && o.zone == Zone::Battlefield
        && o.doors.unlocked(door)
    {
        o.doors.lock(door);
        st.layer_cache.invalidate();
        st.emit(Event::DoorLocked {
            player,
            object,
            door,
        });
    }
    ActionResult::Done
}

pub(super) fn unlock_door(
    st: &mut GameState,
    player: PlayerId,
    object: crate::ObjectId,
    door: crate::rooms::Door,
) -> ActionResult {
    if let Some(o) = st.objects.get_mut(&object)
        && o.zone == Zone::Battlefield
        && !o.doors.unlocked(door)
    {
        o.doors.unlock(door);
        st.layer_cache.invalidate();
        st.emit(Event::DoorUnlocked {
            player,
            object,
            door,
        });
        crate::triggers::detect_unlocked(st, player, object, door);
    }
    ActionResult::Done
}

pub(super) fn mark_plotted(st: &mut GameState, object: ObjectId) -> ActionResult {
    let turn = st.turn.turn_number;
    let o = st.objects.get_mut(&object).expect("plotted card in exile");
    debug_assert_eq!(o.zone, Zone::Exile);
    o.special_exile = Some(crate::objects::SpecialExile::Plotted { turn });
    st.emit(Event::Plotted { object });
    crate::triggers::detect_plotted(st, object);
    ActionResult::Done
}

pub(super) fn follow_madness(st: &mut GameState, old: ObjectId, new: ObjectId) -> ActionResult {
    // CR 400.7k, 702.35c. Only an ability referring to
    // the discard (including cycling) may use this exception.
    // A target or another madness trigger cannot follow it.
    let follows = |ability| {
        matches!(st.catalog.ability(ability),
        AbilityDef::Triggered{when,..} if when.events().iter().any(|t|
            matches!(t,card_model::Trigger::Discards(_)|card_model::Trigger::DiscardsMatching{..}|card_model::Trigger::Cycles{..})))
    };
    for so in &mut st.stack {
        if let StackKind::Ability {
            ability, triggered, ..
        } = so.kind
            && ((so.subject == Some(old) && follows(ability))
                || (!triggered
                    && so.facts.moved == Some(old)
                    && st.catalog.ability(ability).shuffles_discarded_source()))
        {
            so.facts.moved = Some(new);
        }
    }
    for t in &mut st.pending_triggers {
        if t.subject == Some(old) && follows(t.ability) {
            t.facts.moved = Some(new);
        }
    }
    ActionResult::Done
}

pub(super) fn note_loyalty(
    st: &mut GameState,
    source: ObjectId,
    player: PlayerId,
    permission: crate::state::LoyaltyUse,
) -> ActionResult {
    if let crate::state::LoyaltyUse::Specific(ability) = permission {
        st.player_mut(player)
            .loyalty_uses_left
            .retain_mut(|(id, ab, remaining)| {
                if *id == source && *ab == ability {
                    *remaining -= 1;
                }
                *remaining > 0
            });
    }
    if crate::layers::chars(st, source).is(card_model::CardType::Planeswalker) {
        st.player_mut(player)
            .planeswalker_activations
            .push((source, permission));
        st.layer_cache.invalidate();
    }
    st.loyalty_activated.push(source);
    ActionResult::Done
}

pub(super) fn regenerate(st: &mut GameState, object: ObjectId) -> ActionResult {
    if st.objects.get(&object).is_some_and(|o| o.damage_marked > 0) {
        execute(st, GameAction::RemoveDamage { object });
    }
    if !st.object(object).tapped {
        execute(
            st,
            GameAction::Tap {
                object,
                cause: crate::events::TapCause::Effect,
            },
        );
    }
    if crate::layers::combat_role(st, object) != (false, false) {
        execute(st, GameAction::RemoveFromCombat { object });
    }
    st.emit(Event::Regenerated { object });
    ActionResult::Done
}

pub(super) fn set_chosen(
    st: &mut GameState,
    object: ObjectId,
    player: PlayerId,
    chosen: card_model::Chosen,
) -> ActionResult {
    let o = st.object_mut(object);
    // One choice of each kind: a second ability choosing the same kind would be
    // a second linked pair, which nothing compiled has.
    o.chosen.retain(|c| c.of() != chosen.of());
    o.chosen.push(chosen);
    st.generation += 1;
    st.emit(Event::Chose {
        player,
        object,
        chosen,
    });
    ActionResult::Done
}

/// CR 603.2e, 603.10. Detect ordinary triggers after the whole set
/// changes. Only the tap symbol of a mana ability has cause Mana.
/// A missing actor denotes a tap by the permanent's own controller.
pub(super) fn tap(
    st: &mut GameState,
    objects: &[ObjectId],
    cause: crate::events::TapCause,
    by: &dyn Fn(ObjectId) -> Option<PlayerId>,
) {
    for (i, &object) in objects.iter().enumerate() {
        if i != 0 {
            st.generation += 1;
        }
        let o = st.object_mut(object);
        debug_assert!(!o.tapped, "tapping a tapped permanent");
        o.tapped = true;
        st.emit(Event::Tapped { object, cause });
    }
    crate::triggers::detect_tapped(st, objects, cause, by);
    // D-1473. Detection sees the previous tap history for the
    // whole batch. Store the event even if nothing watched it.
    for &object in objects {
        st.object_mut(object).tapped_this_turn = true;
    }
}

/// CR 502.3, 701.26b, 122.1d. Work from the selected set. The only
/// replacement here is removing a stun counter (D-101). All changes
/// precede the check for "becomes untapped" triggers (CR 603.10).
pub(super) fn untap(
    st: &mut GameState,
    objects: impl IntoIterator<Item = ObjectId>,
    cause: crate::events::TapCause,
) {
    // D-1131. CR 502.3. Keep the controller when the untap
    // set was determined. Another player may be untapping too.
    let before = (cause == crate::events::TapCause::UntapStep).then(|| crate::layers::view(st));
    let mut changed = Vec::new();
    for (i, object) in objects.into_iter().enumerate() {
        // Invalidate the snapshot above and any layer view built by
        // a replacement. Otherwise execute_in_batch bumped the first one.
        if i != 0 || before.is_some() {
            st.generation += 1;
        }
        let Some(o) = st
            .objects
            .get(&object)
            .filter(|o| o.zone == Zone::Battlefield && o.tapped)
        else {
            continue;
        };
        if o.counters_of(CounterKind::STUN) > 0 {
            // CR 614.6. The untap is still replaced when the
            // resulting instruction cannot remove a counter.
            if crate::layers::can_remove_counters(st, object, CounterKind::STUN) {
                execute(
                    st,
                    GameAction::RemoveCounters {
                        object,
                        kind: CounterKind::STUN,
                        n: 1,
                    },
                );
            }
            st.emit(Event::CounterInstead {
                object,
                kind: CounterKind::STUN,
                instead_of: crate::events::Instead::Untap(cause),
            });
        } else {
            st.object_mut(object).tapped = false;
            st.emit(Event::Untapped { object, cause });
            changed.push(object);
        }
    }
    if !changed.is_empty() {
        let active_count = before.map_or(0, |view| {
            changed
                .iter()
                .filter(|id| view[*id].controller == st.turn.active)
                .count() as u32
        });
        crate::triggers::detect_untapped(st, &changed, active_count);
    }
}
