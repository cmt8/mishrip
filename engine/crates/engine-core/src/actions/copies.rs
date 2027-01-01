//! Handle copies and face changes, including day and night transitions.

use super::*;

pub(super) fn change_type_word(
    st: &mut GameState,
    player: PlayerId,
    object: ObjectId,
    word: card_model::TypeWord,
) -> ActionResult {
    if let Some(o) = st.objects.get_mut(&object)
        && o.zone == Zone::Battlefield
    {
        let text = o.text_change.get_or_insert_with(|| {
            Box::new(crate::effects::RulesText {
                live: true,
                ..Default::default()
            })
        });
        text.change(&st.catalog, word);
        st.emit(Event::TypeWordChanged {
            player,
            object,
            word,
        });
    }
    ActionResult::Done
}

pub(super) fn change_text(
    st: &mut GameState,
    object: ObjectId,
    mut text: Box<crate::effects::RulesText>,
) -> ActionResult {
    let o = st.object_mut(object);
    if let Some(previous) = o.text_change.take() {
        text.words = previous.words;
    }
    o.text_change = Some(text);
    st.emit(Event::TextChanged { object });
    ActionResult::Done
}

/// Entry decisions arrive in replacement order. Apply the same
/// duration stack as a turn-up copy over a temporary copy.
pub(super) fn register_entry_copy(
    st: &mut GameState,
    object: ObjectId,
    prior: Option<Box<crate::copy::Copiable>>,
    until_turned_down: bool,
) -> ActionResult {
    use crate::copy::CopyDeadline;
    let o = st.object_mut(object);
    let history = o.copy_history.get_or_insert_default();
    history.remember_copy(
        o.controller,
        prior,
        if until_turned_down {
            CopyDeadline::TurnedDown
        } else {
            CopyDeadline::Cleanup
        },
    );
    ActionResult::Done
}

pub(super) fn copy_while_turning_up(
    st: &mut GameState,
    object: ObjectId,
    values: crate::copy::Copiable,
) -> ActionResult {
    let before_cleanup = st.temporary_copies.remove(&object);
    let card = values.card;
    let o = st.object_mut(object);
    let prior = o.copy.replace(Box::new(values));
    let history = o.copy_history.get_or_insert_default();
    if let Some(saved) = before_cleanup {
        history.lift_cleanup(o.controller, saved);
    }
    history.remember_copy(o.controller, prior, crate::copy::CopyDeadline::TurnedDown);
    history.start_copy(false, None);
    update_world(st, object, None);
    st.emit(Event::BecameCopy { object, card });
    ActionResult::Done
}

pub(super) fn become_copy(
    st: &mut GameState,
    object: ObjectId,
    origin: Option<ObjectId>,
    values: crate::copy::Copiable,
    end: crate::copy::CopyEnd,
) -> ActionResult {
    use crate::copy::CopyEnd;
    let card = values.card;
    let grant = origin.filter(|_| crate::copy::grants_link(&st.catalog, &values));
    let prior = st.object_mut(object).copy.replace(Box::new(values));
    match end {
        // CR 611.2a. A face-down deadline can fall on either
        // side of cleanup. Keep both layers on the same stack.
        CopyEnd::Ordinary {
            until_end_of_turn: true,
        } if st
            .object(object)
            .copy_history
            .as_ref()
            .is_some_and(|h| h.tracks_cleanup()) =>
        {
            let o = st.object_mut(object);
            let history = o.copy_history.get_or_insert_default();
            history.remember_copy(o.controller, prior, crate::copy::CopyDeadline::Cleanup);
            history.start_copy(false, grant);
        }
        CopyEnd::Ordinary { until_end_of_turn } => {
            let save = until_end_of_turn && !st.temporary_copies.contains_key(&object);
            let history = &mut st.object_mut(object).copy_history;
            if grant.is_some() || history.is_some() {
                let history = history.get_or_insert_default();
                if !until_end_of_turn {
                    history.supersede_turn_copies();
                }
                history.start_copy(save, grant);
            }
            if until_end_of_turn {
                // All effects ending this turn expire together.
                st.temporary_copies.entry(object).or_insert(prior);
            } else {
                st.temporary_copies.remove(&object);
            }
        }
        CopyEnd::NextTurn(controller) => {
            // Cleanup necessarily precedes the next turn. A hidden
            // end-of-turn effect cannot resume after this copy.
            let before_cleanup = st.temporary_copies.remove(&object);
            let history = st.object_mut(object).copy_history.get_or_insert_default();
            let underlying = if let Some(earlier) = before_cleanup {
                history.cleanup();
                earlier
            } else {
                prior
            };
            history.remember_until_turn(controller, underlying);
            history.start_copy(false, grant);
        }
    }
    update_world(st, object, None);
    st.emit(Event::BecameCopy { object, card });
    ActionResult::Done
}

pub(super) fn face_down(
    st: &mut GameState,
    object: ObjectId,
    how: card_model::FaceDown,
) -> ActionResult {
    // CR 713.7. Entry face down is legal. Turning a meld card
    // already on the battlefield face down is not.
    let o = st.object(object);
    if o.zone == Zone::Battlefield
        && (o
            .components()
            .any(|p| !p.is_token && st.catalog.get(p.card).layout == card_model::Layout::Meld)
            || crate::copy::double_faced_parts(&st.catalog, o)
                .next()
                .is_some())
    {
        return ActionResult::Done;
    }
    // CR 731.2f,j. Already concealed components stay concealed.
    let o = st.object_mut(object);
    for p in &mut o.merged {
        p.face_down.get_or_insert(how);
    }
    o.face_down = Some(how);
    if o.zone == Zone::Battlefield {
        let expired = o
            .copy_history
            .as_mut()
            .is_some_and(|h| h.expire_at(crate::copy::CopyDeadline::TurnedDown, &[], &mut o.copy));
        update_world(st, object, None);
        if expired {
            st.emit(Event::CopyEffectEnded { object });
        }
    }
    st.emit(Event::FaceDown { object, how });
    ActionResult::Done
}

pub(super) fn reveal_in_exile(st: &mut GameState, object: ObjectId) -> ActionResult {
    let o = st.object_mut(object);
    debug_assert_eq!(o.zone, Zone::Exile);
    debug_assert!(matches!(
        o.face_down,
        Some(
            card_model::FaceDown::Foretell
                | card_model::FaceDown::Hideaway
                | card_model::FaceDown::Exiled
        )
    ));
    let player = o.private_exile_player().unwrap_or(o.owner);
    o.face_down = None;
    st.emit(Event::Revealed {
        player,
        cards: alloc::vec![object],
    });
    ActionResult::Done
}

pub(super) fn turn_face_up(st: &mut GameState, object: ObjectId) -> ActionResult {
    if st.still_there(object) && st.object(object).face_down.is_some() {
        if st.object(object).components().any(|p| {
            let card = st.catalog.get(p.card);
            card.has_type(card_model::CardType::Instant)
                || card.has_type(card_model::CardType::Sorcery)
        }) {
            // CR 701.40g, 701.58g, 731.2g. It stays face down.
            reveal_components(st, object);
            st.emit(Event::Revealed {
                player: crate::layers::controller_of(st, object),
                cards: alloc::vec![object],
            });
            return ActionResult::Done;
        }
        let o = st.object_mut(object);
        o.face_down = None;
        for part in &mut o.merged {
            part.face_down = None;
        }
        update_world(st, object, None);
        st.emit(Event::TurnedFaceUp { object });
    }
    ActionResult::Done
}

pub(super) fn copy_face_up_exile(
    st: &mut GameState,
    original: ObjectId,
    player: PlayerId,
) -> ActionResult {
    let Some(o) = st
        .objects
        .get(&original)
        .filter(|o| o.zone == Zone::Exile && o.face_down.is_none() && !o.spell_copy)
    else {
        return ActionResult::Done;
    };
    let card = o.card;
    copy_in_exile(st, original, player, card)
}

pub(super) fn set_time_of_day(st: &mut GameState, now: crate::turn::TimeOfDay) -> ActionResult {
    let previous = st.time_of_day.replace(now);
    if previous != Some(now) {
        st.emit(Event::TimeOfDayChanged { previous, now });
        // CR 732.1a. The initial designation is not a switch.
        if previous.is_some() {
            finish_day_night_switch(st);
        }
    }
    ActionResult::Done
}

pub(super) fn choose_transform_opponent(st: &mut GameState, opponent: PlayerId) -> ActionResult {
    let mut batch = st.transforming.take().expect("transformation pending");
    let (player, source, ability) = batch.choices.remove(0);
    execute(
        st,
        GameAction::ChooseLinked {
            player,
            source,
            choice: crate::objects::LinkedChoice {
                ability,
                value: crate::objects::LinkedValue::Opponent(opponent),
            },
        },
    );
    if batch.choices.is_empty() {
        finish_transform(st, &batch.objects);
        if batch.day_night_switch {
            finish_day_night_switch(st);
        }
    } else {
        st.transforming = Some(batch);
    }
    ActionResult::Done
}

/// CR 701.27, 701.28. Turn all the eligible components before
/// checking the new faces for as-transform effects or triggers.
pub(super) fn transform(st: &mut GameState, objects: &[ObjectId]) {
    let mut changed = Vec::new();
    for &object in objects {
        let o = st.object(object);
        let turns: Vec<_> = crate::copy::turning(&st.catalog, o)
            .map(|(i, _)| i)
            .collect();
        if turns.is_empty() {
            continue;
        }
        // CR 701.27a: turn it over; CR 613.7g: a new timestamp; CR 701.27c: the same
        // object, with its counters, damage and attachments.
        let timestamp = st.alloc_timestamp();
        let o = st.object_mut(object);
        for i in turns {
            let face = if i == 0 {
                &mut o.face
            } else {
                &mut o.merged[i - 1].face
            };
            *face = u8::from(*face == 0);
        }
        o.transforms += 1;
        o.timestamp = timestamp;
        changed.push(object);
    }
    // CR 701.27i. Look at actual abilities after turning every
    // component. A lost ability cannot prompt a choice.
    let mut choices = Vec::new();
    for &object in &changed {
        for (id, ability) in crate::layers::abilities(st, object) {
            if matches!(ability, AbilityDef::AsTransformsChooseOpponent) {
                let player = crate::layers::controller_of(st, object);
                if st.in_game(player) && st.players.iter().any(|p| !p.has_lost && p.id != player) {
                    choices.push((player, object, id));
                }
            }
        }
    }
    if choices.is_empty() {
        finish_transform(st, &changed);
    } else {
        let order = st.apnap_order();
        choices.sort_by_key(|(player, ..)| order.iter().position(|p| p == player));
        st.transforming = Some(Box::new(crate::frames::Transforming {
            day_night_switch: false,
            objects: changed,
            choices,
        }));
    }
}

/// CR 603.10, 702.145. The watchers are the resulting permanents.
/// If a transformation requires a choice, defer detection until every
/// face change and its linked choices are complete.
fn finish_day_night_switch(st: &mut GameState) {
    crate::day_night::sync(st);
    if let Some(batch) = &mut st.transforming {
        batch.day_night_switch = true;
    } else {
        crate::triggers::detect_day_night_switch(st);
    }
}

fn finish_transform(st: &mut GameState, changed: &[ObjectId]) {
    for &object in changed {
        let face = st.object(object).face;
        let timestamp = st.object(object).timestamp;
        update_world(st, object, Some(timestamp));
        // CR 701.27i. Use the characteristics with the new face up.
        // This is part of transforming, never an enters or a trigger.
        let emblems: Vec<_> = crate::layers::abilities(st, object)
            .into_iter()
            .filter_map(|(id, a)| match a {
                AbilityDef::AsTransformsEmblem { abilities } => Some((id.card, abilities.clone())),
                _ => None,
            })
            .collect();
        if !emblems.is_empty() {
            let owner = crate::layers::controller_of(st, object);
            for (card, abilities) in emblems {
                execute(
                    st,
                    GameAction::CreateEmblem {
                        owner,
                        card,
                        abilities,
                    },
                );
            }
        }
        st.emit(Event::Transformed { object, face });
    }
    if !changed.is_empty() {
        crate::triggers::detect_transformed(st, changed);
    }
}

pub(super) fn copy_in_exile(
    st: &mut GameState,
    original: ObjectId,
    player: PlayerId,
    card: CardDefId,
) -> ActionResult {
    let copy = st.alloc_object_id();
    let object = spell_copy(st, copy, card, player, Zone::Exile);
    st.objects.insert(copy, object);
    st.zones.exile.push(copy);
    st.emit(Event::CopiedInExile {
        original,
        copy,
        player,
        card,
    });
    ActionResult::Moved(copy)
}

/// CR 112.2, 707.10, 723.3c. A spell copy has its own identity,
/// but no physical card. A prepare copy starts in exile.
fn spell_copy(
    st: &mut GameState,
    id: ObjectId,
    card: CardDefId,
    controller: PlayerId,
    zone: Zone,
) -> GameObject {
    let timestamp = st.alloc_timestamp();
    let card_instance = crate::ids::CardInstanceId(st.next_card_instance);
    st.next_card_instance += 1;
    GameObject {
        id,
        card_instance,
        meld: None,
        merged: Vec::new(),
        copy_history: None,
        card,
        owner: controller,
        controller,
        zone,
        timestamp,
        tapped: false,
        damage_marked: 0,
        tapped_this_turn: false,
        targeted_by_this_turn: Vec::new(),
        damage_history: None,
        summoning_sick: false,
        new_since_upkeep: false,
        face_down: None,
        class_level: None,
        doors: Default::default(),
        solved: false,
        monstrosity: None,
        renowned: false,
        name_stickers: Vec::new(),
        suspected: false,
        saddled: false,
        mounts_saddled: Vec::new(),
        vehicles_crewed: Vec::new(),
        next_adapt: false,
        counters: Default::default(),
        is_token: false,
        deathtouch_damage: false,
        counter_stamps: Default::default(),
        phased: None,
        world_since: None,
        attached_to: None,
        attached_player: None,
        exiled_until: None,
        last_controller: controller,
        protector: None,
        face: 0,
        transforms: 0,
        adventure: None,
        special_exile: None,
        exile_viewers: alloc::vec::Vec::new(),
        cast_with: None,
        kicked_with: None,
        spent_to_cast: Default::default(),
        noted_mana: Vec::new(),
        linked_choices: Vec::new(),
        offspring_with: None,
        chosen: Vec::new(),
        copy: None,
        text_change: None,
        token_pt: None,
        spell_copy: true,
        goaded: Vec::new(),
        emblem: None,
        arrived: Arrived {
            turn: st.turn.turn_number,
            drawn: false,
            discarded: false,
            milled: false,
            from: None,
            cast: None,
        },
    }
}

/// CR 723.2b, 723.3c. Use only the inset of the copiable card.
/// Other copy exceptions (types, P/T, abilities, etc.) don't apply.
pub(super) fn prepare_copy(st: &mut GameState, object: ObjectId) {
    if !st
        .objects
        .get(&object)
        .is_some_and(|o| o.zone == Zone::Battlefield)
    {
        return;
    }
    let front = crate::copy::text_card(st, object);
    let def = st.catalog.get(front);
    if def.layout != card_model::Layout::Prepare || def.faces.is_empty() {
        return;
    }
    let card = st.catalog.face(front, 1);
    let player = crate::layers::controller_of(st, object);
    let spell = st.alloc_object_id();
    let copy = spell_copy(st, spell, card, player, Zone::Exile);
    st.objects.insert(spell, copy);
    st.zones.exile.push(spell);
    st.prepared.insert(object, Some(spell));
    st.emit(Event::Prepared {
        object,
        spell,
        card,
        player,
    });
}

/// CR 723.3c. Once announced, a prepare spell is independent of
/// the source even if the source leaves as part of the cost.
pub(super) fn expire_prepare_copy(st: &mut GameState, object: ObjectId) {
    if let Some(&Some(spell)) = st.prepared.get(&object)
        && st.object(spell).zone == Zone::Exile
    {
        execute(st, GameAction::CeaseToExist { object: spell });
    }
}

/// CR 707.10: put a copy of the spell or ability `original` on the stack under
/// `controller`'s control — of what it is there, or of what it last was (CR 608.2h).
pub(super) fn copy_stack_object(
    st: &mut GameState,
    original: ObjectId,
    controller: PlayerId,
    exceptions: Option<(&[card_model::CopyExcept], card_model::CardDefId)>,
    target: Option<Target>,
) -> ActionResult {
    let Some((so, obj)) = st.stack_with_lki(original) else {
        return ActionResult::Done;
    };
    if crate::replacement::stack_copy_prohibited(st, original) {
        return ActionResult::Done;
    }
    let (mut so, obj) = (so.clone(), obj.cloned());
    if let Some(target) = target {
        // CR 707.10d. The copy has only the specified target
        // from its creation, even across multiple chosen modes.
        for slot in so.targets.iter_mut().flatten() {
            *slot = target;
        }
        so.departed_targets.clear();
    }
    let id = st.alloc_object_id();
    if let (StackKind::Spell, Some(o)) = (&so.kind, obj) {
        // CR 707.10: a spell, with no card; owned and controlled by the player who put it
        // on the stack. Its copiable values are the original's (CR 707.2), with the
        // exceptions of the effect that copied it (CR 707.9).
        let mut spell = spell_copy(st, id, o.visible_card(), controller, Zone::Stack);
        spell.face = o.face;
        spell.cast_with = o.cast_with;
        spell.copy = if let Some((except, written_on)) = exceptions
            && !except.is_empty()
        {
            Some(Box::new(
                crate::copy::of_object(&st.catalog, &o).with(written_on, except),
            ))
        } else {
            o.copy.clone()
        };
        st.objects.insert(id, spell);
    }
    st.stack.push(StackObject {
        previous_controllers: Vec::new(),
        id,
        controller,
        // D-166. A delayed trigger's copy still refers to the same
        // objects (CR 603.7c, 707.10). Keep its remembered IDs.
        // CR 707.10 (D-110): an effect of the mana spent on the original is not a
        // characteristic or a decision; no mana is spent on a copy.
        // D-612. A copy on the stack wasn't triggered.
        facts: crate::triggers::EventFacts {
            trigger_link: None,
            state_trigger: false,
            // CR 707.10. A copied trigger still refers to the same
            // cast. No mana is spent on a copied spell or activation.
            paid_from: if matches!(
                so.kind,
                StackKind::Ability {
                    triggered: true,
                    ..
                }
            ) {
                so.facts.paid_from
            } else {
                Default::default()
            },
            ..so.facts
        },
        uncounterable: false,
        phyrexian_life: 0,
        reveals_hand_source: false,
        // CR 707.10. Copy choices, not the revelation.
        spliced: so.spliced.iter().map(|(id, _)| (*id, None)).collect(),
        ..so
    });
    st.generation += 1;
    st.emit(Event::CopiedOnStack {
        copy: id,
        original,
        controller,
    });
    ActionResult::Moved(id)
}
