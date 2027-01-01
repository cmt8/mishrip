//! Keep last known information, including departed tokens and damage sources.

use super::*;

pub(super) fn record_graveyard_types(
    st: &mut GameState,
    object: ObjectId,
    types: Vec<card_model::CardType>,
) -> ActionResult {
    for (facts, ids) in st
        .stack
        .iter_mut()
        .map(|s| (&mut s.facts, &mut s.remembered))
        .chain(
            st.pending_triggers
                .iter_mut()
                .map(|t| (&mut t.facts, &mut t.remembered)),
        )
    {
        if let Some(seen) = &mut facts.departed_graveyard_types
            && ids.contains(&object)
        {
            seen.include(&types);
            ids.retain(|&id| id != object);
        }
    }
    ActionResult::Done
}

pub(super) fn record_departed_token_mana(
    st: &mut GameState,
    object: ObjectId,
    mana_value: u32,
) -> ActionResult {
    // Only this delayed trigger uses the event amount as the
    // sum of departed values. Its live members are read later.
    let add = |facts: &mut crate::triggers::EventFacts, ability, ids: &[ObjectId]| {
        if ids.contains(&object)
            && matches!(st.catalog.ability(ability),
            AbilityDef::Triggered { body: card_model::Body::Effect(mode), .. }
            if mode.effect == card_model::Effect::SacrificeUnlessEnergy)
        {
            facts.amount = facts.amount.saturating_add(mana_value);
        }
    };
    for d in &mut st.delayed {
        add(&mut d.facts, d.ability, &d.objects);
    }
    for t in &mut st.pending_triggers {
        add(&mut t.facts, t.ability, &t.remembered);
    }
    for s in &mut st.stack {
        if let StackKind::Ability { ability, .. } = s.kind {
            add(&mut s.facts, ability, &s.remembered);
        }
    }
    ActionResult::Done
}

pub(super) fn record_token_lki(
    st: &mut GameState,
    object: ObjectId,
    values: crate::copy::Copiable,
) -> ActionResult {
    for token in st
        .stack
        .iter_mut()
        .flat_map(|s| &mut s.token_group)
        .chain(
            st.pending_triggers
                .iter_mut()
                .flat_map(|t| &mut t.token_group),
        )
        .filter(|t| t.object == object)
    {
        token.last = Some(values.clone());
    }
    ActionResult::Done
}

pub(super) fn record_source_lki(
    st: &mut GameState,
    ability: ObjectId,
    mut chars: Characteristics,
    is_token: bool,
    tapped: bool,
    attacking: bool,
) -> ActionResult {
    if let Some(so) = st.stack.iter_mut().find(|s| s.id == ability) {
        // D-2411. The same permanent may have other triggers
        // with no use for the designation in their snapshots.
        if let StackKind::Ability {
            source,
            ability,
            triggered: true,
            ..
        } = so.kind
            && st.objects.get(&source).is_some_and(|o| o.saddled)
            && st.catalog.ability(ability).reads_source_saddle()
        {
            chars.was_saddled = true;
        }
        if let StackKind::Ability {
            source, ability, ..
        } = so.kind
            && let Some(o) = st.objects.get(&source)
            && !o.merged.is_empty()
            && st.catalog.ability(ability).reads_source_mutations()
        {
            chars.mutations = o.merged.len() as u32;
        }
        if let StackKind::Ability {
            source, ability, ..
        } = so.kind
            && let Some(o) = st.objects.get(&source)
        {
            chars.noted_life = o.noted_life(st.catalog.printed_ability(ability));
        }
        so.source_lki = Some(chars);
        so.facts.source_token = is_token;
        so.facts.source_tapped = Some(tapped);
        so.facts.source_attacking = attacking;
    }
    ActionResult::Done
}

pub(super) fn record_pending_source_lki(
    st: &mut GameState,
    source: ObjectId,
    chars: Characteristics,
    is_token: bool,
    tapped: bool,
    attacking: bool,
) -> ActionResult {
    let mutations = st.object(source).merged.len() as u32;
    let saddled = st.object(source).saddled;
    let chosen = st.object(source).chosen(card_model::ChoiceOf::Player);
    for t in st
        .pending_triggers
        .iter_mut()
        .filter(|t| t.source == source)
    {
        if let Some(card_model::Chosen::Player(seat)) = chosen
            && t.ability.gained_from.is_none()
        {
            t.facts.source_chosen_player = Some(PlayerId(seat));
        }
        let mut last = chars.clone();
        if mutations > 0 && st.catalog.ability(t.ability).reads_source_mutations() {
            last.mutations = mutations;
        }
        last.was_saddled = saddled && st.catalog.ability(t.ability).reads_source_saddle();
        last.noted_life = st.objects[&source].noted_life(st.catalog.printed_ability(t.ability));
        t.source_lki = Some(last);
        t.facts.source_token = is_token;
        t.facts.source_tapped = Some(tapped);
        t.facts.source_attacking = attacking;
    }
    ActionResult::Done
}

pub(crate) fn remember_departing_attack(st: &mut GameState, id: ObjectId) {
    // CR 506.4c, 608.2h (2026-11-06). Compute this before
    // any simultaneous departures, including the planeswalker.
    if let Some(combat) = &st.combat
        && combat.declared.iter().any(|a| a.attacker == id)
    {
        let had_destination = combat
            .attackers
            .iter()
            .any(|a| a.attacker == id && a.has_destination(st));
        execute(
            st,
            GameAction::RecordAttackLki {
                attacker: id,
                had_destination,
            },
        );
    }
}

pub(super) fn remembered_token(st: &GameState, id: ObjectId) -> bool {
    st.object(id).is_token
        && (st.delayed.iter().any(|d| d.objects.contains(&id))
            || st
                .pending_triggers
                .iter()
                .any(|t| t.remembered.contains(&id))
            || st.stack.iter().any(|s| s.remembered.contains(&id)))
}

pub(crate) fn remember_as_it_was(st: &mut GameState, id: ObjectId, chars: &Characteristics) {
    if remembered_token(st, id) {
        execute(
            st,
            GameAction::RecordDepartedTokenMana {
                object: id,
                mana_value: chars.mana_value(),
            },
        );
    }
    remember_dealer(st, id, chars.controller);
    remember_absent(st, id, chars);
}

/// CR 113.7a, 603.3, 608.2h (D-106, D-108): `id` is about to stop being there — it leaves the
/// battlefield, or it phases out and is treated as though it doesn't exist (CR 702.26b) — and
/// `chars` is it as it last was. What still refers to it from now on uses that: the
/// abilities on the stack it is the source of (always the latest picture) or the subject of
/// (the first one), the triggered abilities still waiting to be put on the stack of it or
/// about it, and the delayed abilities it is the source of. The one place this is done.
pub(super) fn remember_absent(st: &mut GameState, id: ObjectId, chars: &Characteristics) {
    // CR 608.2h. Preserve the signed power of the original object,
    // including one removed from combat before it left the battlefield.
    if let Some(declared) = st
        .combat
        .as_mut()
        .and_then(|combat| combat.declared.iter_mut().find(|a| a.attacker == id))
    {
        declared.last_power = chars.power;
    }
    if let Some(values) = chars.copiable.as_deref()
        && st
            .stack
            .iter()
            .flat_map(|s| &s.token_group)
            .chain(st.pending_triggers.iter().flat_map(|t| &t.token_group))
            .any(|t| t.object == id)
    {
        execute(
            st,
            GameAction::RecordTokenLki {
                object: id,
                values: values.clone(),
            },
        );
    }
    // D-561. An absent convoker still connives for its last
    // controller, even if it phased out before resolution.
    for spell in &mut st.stack {
        if spell
            .targets
            .iter()
            .any(|set| set.len() >= 2 && set.contains(&crate::stack::Target::Object(id)))
        {
            spell.departed_targets.retain(|(old, _)| *old != id);
            spell.departed_targets.push((id, chars.clone()));
        }
        for (creature, last) in &mut spell.convokers {
            if *creature == id {
                *last = Some(alloc::boxed::Box::new(chars.clone()));
            }
        }
    }
    remember_subject(st, id, chars);
    // CR 303.4c, 608.2h. If the host already left, the Aura
    // leaves unattached. The original departure record still
    // carries its link for CR 400.7f. Objects leaving together
    // are all present while their snapshots are recorded.
    let host = chars.attached_to.filter(|h| st.objects.contains_key(h));
    let as_source = || {
        let mut last = chars.clone();
        last.attached_to = host;
        last
    };
    let tapped = st.object(id).tapped;
    let (attacking, _) = crate::layers::combat_role(st, id);
    let source_of: Vec<ObjectId> = st
        .stack
        .iter()
        .filter(|s| matches!(s.kind, StackKind::Ability { source, .. } if source == id))
        .map(|s| s.id)
        .collect();
    for ability in source_of {
        execute(
            st,
            GameAction::RecordSourceLki {
                ability,
                chars: as_source(),
                is_token: st.object(id).is_token,
                tapped,
                attacking,
            },
        );
    }
    if st.pending_triggers.iter().any(|t| t.source == id) {
        execute(
            st,
            GameAction::RecordPendingSourceLki {
                source: id,
                chars: as_source(),
                is_token: st.object(id).is_token,
                tapped,
                attacking,
            },
        );
    }
    for d in st.delayed.iter_mut().filter(|d| d.source == id) {
        d.source_lki = Some(chars.clone());
    }
    // D-110: the delayed abilities units of mana carry (their source, CR 603.7e).
    for pl in &mut st.players {
        for r in pl
            .restricted_mana
            .iter_mut()
            .chain(pl.rider_mana.iter_mut())
            .filter(|r| r.source == Some(id) && r.source_lki.is_none())
        {
            r.source_lki = Some(chars.clone());
        }
    }
}

/// CR 608.2h. Keep the original subject of a trigger, whether
/// the subject was a spell or a permanent.
pub(super) fn remember_subject(st: &mut GameState, id: ObjectId, chars: &Characteristics) {
    let subject_of: Vec<ObjectId> = st
        .stack
        .iter()
        .filter(|s| s.subject == Some(id) && s.subject_lki.is_none())
        .map(|s| s.id)
        .collect();
    for ability in subject_of {
        execute(
            st,
            GameAction::RecordSubjectLki {
                ability,
                chars: chars.clone(),
            },
        );
    }
    for t in st
        .pending_triggers
        .iter_mut()
        .filter(|t| t.subject == Some(id) && t.subject_lki.is_none())
    {
        t.subject_lki = Some(chars.clone());
    }
}

/// CR 608.2h. A batch supplies pre-move snapshots. A direct cast or
/// payment from a graveyard can instead detach the object by itself.
/// Once recorded, the old identity is no longer in the watched set.
pub(crate) fn remember_graveyard_types(
    st: &mut GameState,
    object: ObjectId,
    before: Option<&Characteristics>,
) {
    // D-2817. Use the existing stack target history, separately
    // from the combined card types of a remembered graveyard group.
    for i in 0..st.stack.len() {
        let so = &st.stack[i];
        if crate::frames::tracks_graveyard_partner(st, so, object) {
            let spell = so.id;
            let chars = before
                .cloned()
                .unwrap_or_else(|| crate::layers::chars(st, object));
            execute(
                st,
                GameAction::RecordGraveyardTarget {
                    spell,
                    object,
                    chars,
                },
            );
        }
    }
    if st
        .stack
        .iter()
        .any(|s| s.facts.departed_graveyard_types.is_some() && s.remembered.contains(&object))
        || st
            .pending_triggers
            .iter()
            .any(|t| t.facts.departed_graveyard_types.is_some() && t.remembered.contains(&object))
    {
        let types = before.map_or_else(
            || crate::layers::chars(st, object).card_types,
            |c| c.card_types.clone(),
        );
        execute(st, GameAction::RecordGraveyardTypes { object, types });
    }
}
