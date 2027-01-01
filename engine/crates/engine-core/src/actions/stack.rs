//! Put abilities on the stack and update pending stack and trigger information.

use super::*;

pub(super) fn add_delayed(
    st: &mut GameState,
    mut delayed: crate::effects::Delayed,
) -> ActionResult {
    // CR 701.27g. Creation precedes the stack check.
    delayed.facts.delayed_transforms = st
        .objects
        .get(&delayed.source)
        .filter(|o| {
            o.zone == Zone::Battlefield
                && crate::copy::double_faced_parts(&st.catalog, o)
                    .next()
                    .is_some()
        })
        .map(|o| o.transforms);
    delayed.id = st.next_effect_id;
    st.next_effect_id += 1;
    st.emit(Event::DelayedCreated {
        id: delayed.id,
        controller: delayed.controller,
        source: delayed.source,
        ability: delayed.ability,
        objects: delayed.objects.clone(),
        every_time: delayed.every_time,
        until_end_of_turn: delayed.until_turn.is_some(),
        from_next_turn: delayed.from_turn > st.turn.turn_number,
        until_your_turn: delayed.until_your_turn,
        through_next_turn_of: delayed.through_next_turn_of,
        until_end_of_combat: delayed.until_end_of_combat,
    });
    let id = delayed.id;
    st.delayed.push(delayed);
    ActionResult::Delayed(id)
}

pub(super) fn add_reflection(
    st: &mut GameState,
    player: PlayerId,
    reflection: Box<crate::effects::Reflection>,
) -> ActionResult {
    let id = st.next_effect_id;
    st.next_effect_id += 1;
    let timestamp = st.alloc_timestamp();
    st.shields.push(Shield {
        id,
        timestamp,
        target: Target::Player(player),
        remaining: 1,
        regenerate: false,
        reflection: Some(reflection),
    });
    ActionResult::Done
}

pub(super) fn note_resolved(
    st: &mut GameState,
    source: ObjectId,
    ability: AbilityId,
) -> ActionResult {
    let ability = st.catalog.printed_ability(ability);
    match st
        .resolved_this_turn
        .iter_mut()
        .find(|r| r.source == source && r.ability == ability)
    {
        Some(r) => r.times += 1,
        None => st.resolved_this_turn.push(crate::state::ResolvedTimes {
            source,
            ability,
            times: 1,
        }),
    }
    ActionResult::Done
}

pub(super) fn forget_waiting_triggers(st: &mut GameState) -> ActionResult {
    let shown: Vec<_> = st.pending_miracles().collect();
    st.pending_triggers.clear();
    let cards: Vec<_> = shown
        .into_iter()
        .filter(|&id| !st.revealed_in_hand(id))
        .collect();
    if !cards.is_empty() {
        st.emit(Event::NoLongerRevealed { cards });
    }
    ActionResult::Done
}

pub(super) fn set_ability_subject(
    st: &mut GameState,
    ability: ObjectId,
    object: ObjectId,
) -> ActionResult {
    let so = st
        .stack
        .iter_mut()
        .find(|s| s.id == ability)
        .expect("spell or activation on the stack");
    so.subject = Some(object);
    ActionResult::Done
}

pub(super) fn set_division(
    st: &mut GameState,
    object: ObjectId,
    choice: crate::stack::DivisionChoice,
) -> ActionResult {
    let so = st
        .stack
        .iter_mut()
        .find(|s| s.id == object)
        .expect("choosing on the stack");
    let first = so
        .target_gaps
        .before(choice.mode, usize::from(choice.first));
    let targets = so.targets[choice.mode][first..first + choice.shares.len()].to_vec();
    let shares = choice.shares.clone();
    so.divisions.push(choice);
    st.emit(Event::DivisionChosen {
        object,
        targets,
        shares,
    });
    ActionResult::Done
}

pub(super) struct StackAbility {
    pub(super) controller: PlayerId,
    pub(super) source: ObjectId,
    pub(super) source_card: CardDefId,
    pub(super) ability: AbilityId,
    pub(super) triggered: bool,
    pub(super) source_lki: Option<Characteristics>,
    pub(super) subject: Option<ObjectId>,
    pub(super) subject_lki: Option<Characteristics>,
    pub(super) facts: crate::triggers::EventFacts,
    pub(super) remembered: Vec<ObjectId>,
    pub(super) token_group: Vec<crate::triggers::TokenToCopy>,
}

pub(super) fn put_ability_on_stack(st: &mut GameState, details: StackAbility) -> ActionResult {
    let StackAbility {
        controller,
        source,
        source_card,
        ability,
        triggered,
        source_lki,
        subject,
        subject_lki,
        facts,
        remembered,
        token_group,
    } = details;
    let id = st.alloc_object_id();
    // D-794. A fixed player for this activation alone.
    // A copy of it needs the same original source owner.
    let mut facts = facts;
    if !triggered
        && (st.catalog.ability(ability).shuffles_source_and_graveyard()
            || st.catalog.ability(ability).owner_draws_after_controller())
    {
        facts.player = Some(st.object(source).owner);
    }
    // CR 607.2d, 607.5. A choice made as the permanent
    // entered isn't linked to an acquired activation.
    let chosen = st
        .objects
        .get(&source)
        .filter(|_| ability.gained_from.is_none())
        .map(|o| o.chosen.clone())
        .unwrap_or_else(|| {
            facts
                .source_chosen_player
                .map(|p| card_model::Chosen::Player(p.0))
                .into_iter()
                .collect()
        });
    st.stack.push(StackObject {
        previous_controllers: Vec::new(),
        remembered,
        token_group,
        id,
        controller,
        kind: StackKind::Ability {
            source,
            source_card,
            ability,
            triggered,
        },
        source_lki,
        subject,
        subject_lki,
        modes: Vec::new(),
        x: 0,
        targets: Vec::new(),
        target_gaps: Default::default(),
        divisions: Vec::new(),
        sacrificed_power: 0,
        sacrifices: Vec::new(),
        paid_discard: None,
        convokers: Vec::new(),
        departed_targets: Vec::new(),
        revealed_payment: None,
        spliced: Vec::new(),
        reveals_hand_source: (!triggered
            || (ability.granted
                && matches!(
                    st.catalog.ability(ability),
                    card_model::AbilityDef::Triggered {
                        when: card_model::Trigger::Miracle,
                        ..
                    }
                )))
            && st
                .objects
                .get(&source)
                .is_some_and(|o| o.zone == Zone::Hand),
        sneak_defender: None,
        ninjutsu: (!triggered && st.catalog.ability(ability).is_ninjutsu()).then_some(
            crate::stack::Ninjutsu {
                activation: id,
                defender: None,
            },
        ),
        facts,
        // CR 701.27g, 731.2i. Include a lower double-faced component.
        source_transforms: st
            .objects
            .get(&source)
            .filter(|o| {
                o.zone == Zone::Battlefield
                    && o.face_down.is_none()
                    && crate::copy::double_faced_parts(&st.catalog, o)
                        .next()
                        .is_some()
            })
            .map(|o| o.transforms),
        alt: None,
        optional: None,
        replicate_grants: Vec::new(),
        casualty_grants: Vec::new(),
        offspring_grants: Vec::new(),
        returned_mana_value: None,
        crafted_with: Vec::new(),
        uncounterable: false,
        phyrexian_life: 0,
        chosen,
    });
    st.emit(Event::AbilityActivated {
        player: controller,
        ability: id,
        source,
        text: ability,
        triggered,
    });
    ActionResult::Moved(id)
}

pub(super) fn set_stack_choices(
    st: &mut GameState,
    object: ObjectId,
    modes: Vec<u8>,
    x: u32,
    targets: Vec<Vec<Target>>,
    target_gaps: crate::stack::TargetGaps,
) -> ActionResult {
    let so = st
        .stack
        .iter_mut()
        .find(|s| s.id == object)
        .expect("stack object");
    so.modes = modes;
    so.x = x;
    so.targets = targets;
    so.target_gaps = target_gaps;
    ActionResult::Done
}

pub(super) fn double_spell_x(st: &mut GameState, object: ObjectId) -> ActionResult {
    let Some(original) = st
        .stack_object(object)
        .filter(|s| s.kind == StackKind::Spell)
    else {
        return ActionResult::Done;
    };
    let x = original.x.saturating_mul(2);
    let spell = crate::layers::chars(st, object);
    if !spell.is_permanent_type() || !spell.mana_cost.as_ref().is_some_and(|m| m.has_x()) {
        return ActionResult::Done;
    }
    let value = spell.mana_value_with_x(x);
    // CR 107.3e, 608.2h. Keep references live for other cast triggers,
    // including if the spell is countered before they resolve.
    for item in &mut st.stack {
        if item.id == object {
            item.x = x;
        }
        if item.subject == Some(object) {
            item.facts.spell_mana_value = value;
            if item.facts.entry_x.is_some()
                && matches!(item.kind,StackKind::Ability{source,..} if source==object)
            {
                item.x = x;
                item.facts.entry_x = Some(x);
            }
        }
    }
    for t in &mut st.pending_triggers {
        if t.subject == Some(object) {
            t.facts.spell_mana_value = value;
            if t.source == object && t.facts.entry_x.is_some() {
                t.facts.entry_x = Some(x);
            }
        }
    }
    st.emit(Event::SpellXDoubled { spell: object, x });
    ActionResult::Done
}

pub(super) fn remove_ability(
    st: &mut GameState,
    ability: ObjectId,
    reason: crate::events::StackExit,
) -> ActionResult {
    let revealed = st
        .stack_object(ability)
        .and_then(StackObject::revealed_source);
    let mut crewed = None;
    let mut chapter = None;
    if let Some(so) = st.stack.iter().find(|s| s.id == ability).cloned() {
        // CR 702.122e. A copied crew ability works as well. The
        // cost identifies the ability even if it was granted.
        if reason == crate::events::StackExit::Resolved
            && let StackKind::Ability {
                source,
                ability: id,
                triggered: false,
                ..
            } = so.kind
            && st
                .objects
                .get(&source)
                .is_some_and(|o| o.zone == Zone::Battlefield)
            && matches!(st.catalog.ability(id),AbilityDef::Activated{cost,..} if cost.crew.is_some())
        {
            crewed = Some((source, so.facts.amount));
        } else if reason == crate::events::StackExit::Resolved
            && let StackKind::Ability {
                source,
                ability: id,
                triggered: true,
                ..
            } = so.kind
            && source != ObjectId::NO_SOURCE
            && let Some(n) = crate::sagas::chapter_of(st.catalog.ability(id))
        {
            chapter = Some((source, n, so.source_lki.clone()));
        }
        st.left_stack.push((so, None));
    }
    st.stack.retain(|s| s.id != ability);
    forget_left_stack(st);
    st.emit(Event::AbilityRemoved { ability, reason });
    if let Some((id, count)) = crewed {
        crate::triggers::detect_crewed(st, id, count);
    }
    if let Some((source, n, last)) = chapter {
        crate::triggers::detect_chapter_resolved(st, source, n, last);
    }
    // CR 701.20a,c. Another activation may still show it.
    if let Some(card) = revealed
        && !st.revealed_in_hand(card)
        && st.objects.get(&card).is_some_and(|o| o.zone == Zone::Hand)
    {
        st.emit(Event::NoLongerRevealed {
            cards: alloc::vec![card],
        });
    }
    ActionResult::Done
}

/// Nothing on an empty stack can refer to what left it (CR 608.2h).
pub(super) fn forget_left_stack(st: &mut GameState) {
    if st.stack.is_empty() {
        st.left_stack.clear();
    }
}
