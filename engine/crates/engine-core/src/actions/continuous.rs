//! Install continuous effects and expire them at their boundaries.

use super::*;

pub(super) fn mana_haste(
    st: &mut GameState,
    spell: ObjectId,
    source: ObjectId,
    ability: AbilityId,
) -> ActionResult {
    let AbilityDef::Mana { riders, .. } = st.catalog.ability(ability) else {
        unreachable!()
    };
    let until_end_of_turn = riders
        .haste
        .as_ref()
        .expect("mana grants haste")
        .until_end_of_turn;
    begin_continuous(
        st,
        source,
        st.object(spell).controller,
        alloc::vec![spell],
        alloc::vec![ContinuousEffect::AddKeywords(alloc::vec![
            card_model::Keyword::Haste
        ])],
        Duration::Spell { until_end_of_turn },
        ability.card,
    )
}

pub(super) fn suspend_haste(st: &mut GameState, spell: ObjectId) -> ActionResult {
    let o = st.object(spell);
    begin_continuous(
        st,
        spell,
        o.controller,
        alloc::vec![spell],
        alloc::vec![ContinuousEffect::AddKeywords(alloc::vec![
            card_model::Keyword::Haste
        ])],
        Duration::Until(Expiry::Control),
        o.card,
    )
}

pub(super) struct LastingEffect {
    pub(super) fixed_count: Option<u32>,
    pub(super) source: ObjectId,
    pub(super) controller: PlayerId,
    pub(super) abilities: Vec<AbilityId>,
    pub(super) about: Option<ObjectId>,
    pub(super) until_end_of_turn: bool,
    pub(super) while_source: bool,
    pub(super) objects: Vec<ObjectId>,
    pub(super) until_your_next_turn: bool,
    pub(super) until_your_turn_begins: bool,
    pub(super) until_your_next_end_step: bool,
    pub(super) until_end_of_combat: bool,
    pub(super) while_controlled: bool,
    pub(super) while_counter: Option<CounterKind>,
    pub(super) affected_player: Option<PlayerId>,
    pub(super) spell_name: Option<alloc::string::String>,
}

pub(super) fn add_lasting(st: &mut GameState, details: LastingEffect) -> ActionResult {
    let LastingEffect {
        fixed_count,
        source,
        controller,
        abilities,
        about,
        until_end_of_turn,
        while_source,
        objects,
        until_your_next_turn,
        until_your_turn_begins,
        until_your_next_end_step,
        until_end_of_combat,
        while_controlled,
        while_counter,
        affected_player,
        spell_name,
    } = details;
    // CR 611.2b. An absent source cannot begin a duration
    // that requires it to remain on the battlefield.
    if while_source
        && !st
            .objects
            .get(&source)
            .is_some_and(|o| o.zone == Zone::Battlefield)
    {
        return ActionResult::Done;
    }
    let turn = st.turn.turn_number;
    let damage_source = abilities
        .iter()
        .any(|&a| {
            matches!(
                st.catalog.ability(a),
                card_model::AbilityDef::Replacement {
                    with: card_model::ReplaceWith::PreventThen {
                        effect: card_model::AfterPrevention::ReturnDamage,
                        ..
                    },
                    ..
                }
            )
        })
        .then(|| alloc::boxed::Box::new(crate::layers::chars(st, source)));
    // CR 109.5, 611.2a. A new successful exile by this
    // player ends their own previous permission. A failed
    // exile never starts a lasting effect.
    let latest = !objects.is_empty()
        && matches!(abilities.as_slice(), [id]
        if matches!(st.catalog.ability(*id), AbilityDef::PlayerRule {
            rule:card_model::PlayerRule::PlayLatestExile,..
        }));
    if latest {
        st.lasting.retain(|e| {
            e.controller != controller || e.source != source || e.abilities != abilities
        });
    }
    // CR 608.2h, 611.2d. Count each permanent once, now.
    let fixed_count = if let [id] = abilities.as_slice()
        && let AbilityDef::Replacement {
            with: card_model::ReplaceWith::EntersWithCountersForTypes(types),
            ..
        } = st.catalog.ability(*id)
    {
        let n = st
            .zones
            .battlefield
            .iter()
            .filter(|&&id| {
                let c = crate::layers::chars(st, id);
                c.controller == controller && types.iter().any(|t| c.has_subtype(t.name()))
            })
            .count() as u32;
        Some(n)
    } else {
        fixed_count
    };
    // A zero counter grant has no effect. Other instructions,
    // e.g. lands entering tapped, still apply when X is zero.
    if fixed_count == Some(0)
        && matches!(abilities.as_slice(), [id] if matches!(
        st.catalog.ability(*id), AbilityDef::Replacement { with:
            card_model::ReplaceWith::EntersWithCountersForTypes(_)
            |card_model::ReplaceWith::EntersWithCountersFromSource(_)
            |card_model::ReplaceWith::EntersWithCountersFromSpellValue{..},..}))
    {
        return ActionResult::Done;
    }
    let id = st.next_effect_id;
    st.next_effect_id += 1;
    let timestamp = st.alloc_timestamp();
    st.lasting.push(crate::effects::Lasting {
        copy_lki: None,
        fixed_count,
        damage_source,
        id,
        timestamp,
        source,
        controller,
        abilities: abilities.clone(),
        about,
        until_end_of_turn: until_end_of_turn && !until_your_next_turn,
        while_source,
        objects: objects.clone(),
        until_next_turn_after: until_your_next_turn.then_some(turn),
        until_your_turn_begins,
        until_your_next_end_step,
        until_end_of_combat,
        while_controlled,
        while_counter,
        affected_player,
        spell_name,
    });
    if matches!(abilities.as_slice(), [a] if st.catalog.ability(*a).owner_exile_increase().is_some())
    {
        // CR 108.3, 611.2a. Notify the owner for each card.
        // The source controller still determines the deadline.
        for card in objects {
            let Some(object) = st.objects.get(&card) else {
                continue;
            };
            if object.zone != Zone::Exile || object.face_down.is_some() || object.spell_copy {
                continue;
            }
            st.emit(Event::MayPlay {
                id,
                player: object.owner,
                cards: alloc::vec![card],
                until: if until_your_next_end_step {
                    crate::events::Until::NextEndStepOf(controller)
                } else {
                    crate::events::Until::WhileThere
                },
            });
        }
    } else if !objects.is_empty() {
        st.emit(Event::MayPlay {
            id,
            player: controller,
            cards: objects,
            until: if latest {
                crate::events::Until::NextLinkedExile
            } else if abilities.iter().any(|a| {
                matches!(
                    st.catalog.ability(*a),
                    AbilityDef::PlayerRule {
                        rule: card_model::PlayerRule::PlayWarped,
                        ..
                    }
                )
            }) {
                crate::events::Until::AfterThisTurn
            } else if until_your_next_end_step {
                crate::events::Until::YourNextEndStep
            } else if until_your_next_turn {
                crate::events::Until::EndOfYourNextTurn
            } else if until_end_of_turn {
                crate::events::Until::EndOfTurn
            } else {
                crate::events::Until::WhileThere
            },
        });
    }
    st.emit(Event::ContinuousEffectBegan {
        id,
        source,
        card: abilities.first().map_or(CardDefId(0), |a| a.card),
        effects: Vec::new(),
        affected: Vec::new(),
        abilities,
        about,
        until_end_of_turn,
    });
    if until_end_of_combat || while_controlled {
        st.emit(Event::EffectEndsAt {
            id,
            controller,
            until: if while_controlled {
                card_model::EffectBoundary::WhileYouControlSource
            } else {
                card_model::EffectBoundary::EndOfCombat
            },
        });
    }
    ActionResult::Done
}

pub(super) fn add_shield(st: &mut GameState, target: Target, amount: u32) -> ActionResult {
    let id = st.next_effect_id;
    st.next_effect_id += 1;
    let timestamp = st.alloc_timestamp();
    st.shields.push(Shield {
        id,
        timestamp,
        target,
        remaining: amount,
        regenerate: false,
        reflection: None,
    });
    ActionResult::Done
}

pub(super) fn end_until_your_turn(st: &mut GameState, of: Vec<PlayerId>) -> ActionResult {
    use card_model::EffectBoundary;
    let ended: Vec<u32> = st
        .delayed
        .iter()
        .filter(|d| {
            (d.until_your_turn && of.contains(&d.controller))
                || d.through_next_turn_of
                    .is_some_and(|p| of.contains(&p) && !st.in_game(p))
        })
        .map(|d| d.id)
        .collect();
    for id in ended {
        execute(st, GameAction::RemoveDelayed { id });
    }
    st.continuous.retain_mut(|ci| {
        // D-582. A skipped turn never reaches this boundary.
        // Cleanup of the turn that just began will expire it.
        if ci.expiry == Some(Expiry::Boundary(EffectBoundary::EndOfYourNextTurn))
            && ci.controller == st.turn.active
        {
            ci.expiry = None;
            ci.until_end_of_turn = true;
        }
        ci.expiry != Some(Expiry::Boundary(EffectBoundary::YourNextTurn))
            || !of.contains(&ci.controller)
    });
    // CR 500.4, 702.26f. Restore all copiable values before
    // checking derived characteristics, including phased objects.
    let mut changed = Vec::new();
    for &object in st.zones.battlefield.iter().chain(&st.zones.phased_out) {
        if let Some(o) = st.objects.get_mut(&object)
            && let Some(history) = &mut o.copy_history
            && history.expire(&of, &mut o.copy)
        {
            changed.push(object);
        }
    }
    // CR 800.4m. If there is no next turn for this
    // player, the duration ends when it would begin.
    st.lasting.retain(|e| {
        !(of.contains(&e.controller)
            && (e.until_your_turn_begins
                || e.until_next_turn_after.is_some() && st.players[e.controller.index()].has_lost))
    });
    for object in changed {
        update_world(st, object, None);
        st.emit(Event::CopyEffectEnded { object });
    }
    ActionResult::Done
}

pub(super) fn add_regeneration_shield(st: &mut GameState, object: ObjectId) -> ActionResult {
    let id = st.next_effect_id;
    st.next_effect_id += 1;
    let timestamp = st.alloc_timestamp();
    st.shields.push(Shield {
        id,
        timestamp,
        target: Target::Object(object),
        remaining: 1,
        regenerate: true,
        reflection: None,
    });
    ActionResult::Done
}

pub(super) fn expire_end_of_turn(st: &mut GameState) -> ActionResult {
    // CR 514.2. Expire retention before any cleanup priority.
    // New mana generated then may persist into another cleanup.
    for p in &mut st.players {
        p.loyalty_uses_left.clear();
        for r in p.rider_mana.iter_mut().chain(&mut p.restricted_mana) {
            r.persistent = false;
        }
    }
    // CR 514.2. Include phased-out permanents.
    for id in st.zones.battlefield.iter().chain(&st.zones.phased_out) {
        if let Some(o) = st.objects.get_mut(id) {
            o.saddled = false;
            o.mounts_saddled.clear();
            o.vehicles_crewed.clear();
            o.next_adapt = false;
        }
    }
    st.turn.ignored_search_bans.clear();
    st.attack_this_turn.clear();
    st.block_requirements.clear();
    st.continuous.retain(|c| !c.until_end_of_turn);
    // CR 514.2, 702.26f. Restore all before evaluating any
    // derived characteristics, including phased-out objects.
    let restoring = core::mem::take(&mut st.temporary_copies);
    let mut changed = Vec::new();
    for &object in st.zones.battlefield.iter().chain(&st.zones.phased_out) {
        if let Some(o) = st.objects.get_mut(&object)
            && let Some(history) = &mut o.copy_history
            && history.expire_at(crate::copy::CopyDeadline::Cleanup, &[], &mut o.copy)
        {
            changed.push(object);
        }
    }
    for (object, prior) in restoring {
        if let Some(o) = st.objects.get_mut(&object) {
            o.copy = prior;
            if let Some(history) = &mut o.copy_history {
                history.cleanup();
            }
            changed.push(object);
        }
    }
    for object in changed {
        update_world(st, object, None);
        st.emit(Event::CopyEffectEnded { object });
    }
    st.shields.clear();
    for player in &mut st.players {
        player.protect_next_spell.clear();
        player.next_flash.clear();
        player.next_spell_grants.clear();
    }
    // (And the ones that are over because what they were about is gone.)
    let over: Vec<u32> = st
        .lasting
        .iter()
        .filter(|e| {
            e.until_end_of_turn
                || !e.live(st)
                // "Until the end of your next turn" (CR 611.2a).
                || e.until_next_turn_after.is_some_and(|t| {
                    st.turn.turn_number > t && st.turn.active == e.controller
                })
        })
        .map(|e| e.id)
        .collect();
    st.lasting.retain(|e| !over.contains(&e.id));
    // Delayed triggered abilities for this turn only (CR 514.2).
    let turn = st.turn.turn_number;
    let ended: Vec<u32> = st
        .delayed
        .iter()
        .filter(|d| {
            d.until_turn.is_some_and(|t| t <= turn)
                || (d.through_next_turn_of == Some(st.turn.active) && turn > d.from_turn)
        })
        .map(|d| d.id)
        .collect();
    st.delayed.retain(|d| !ended.contains(&d.id));
    for id in ended {
        st.emit(Event::DelayedEnded { id });
    }
    ActionResult::Done
}

pub(super) const WHILE_SOURCE_CONTROLLED: Option<Expiry> = Some(Expiry::Boundary(
    card_model::EffectBoundary::WhileYouControlSource,
));

// CR 611.2b, 702.26f. Losing the permanent ends all its
// counter durations. Removing a last counter ends just that kind.
pub(super) fn end_counter_durations(
    st: &mut GameState,
    object: ObjectId,
    kind: Option<CounterKind>,
) {
    let ends = |k| kind.is_none_or(|removed| removed == k);
    st.lasting
        .retain(|e| e.about != Some(object) || !e.while_counter.is_some_and(ends));
    st.continuous.retain_mut(|ci| {
        if let Some(Expiry::Boundary(card_model::EffectBoundary::WhileCounter(k))) = ci.expiry
            && ends(k)
        {
            ci.affected.retain(|&id| id != object);
            return !ci.affected.is_empty();
        }
        true
    });
}

pub(super) fn end_presence_durations(st: &mut GameState, object: ObjectId) {
    end_counter_durations(st, object, None);
    // CR 611.2b, 702.26f. Departure and phasing out end either
    // condition. A change of control ends only the control condition.
    use card_model::EffectBoundary::{WhileSourceOnBattlefield, WhileYouControlSource};
    st.lasting
        .retain(|e| !(e.while_controlled || e.while_source) || e.source != object);
    st.continuous.retain(|ci| {
        ci.source != object
            || !matches!(
                ci.expiry,
                Some(Expiry::Boundary(
                    WhileYouControlSource | WhileSourceOnBattlefield
                ))
            )
    });
}

pub(super) enum Duration {
    Turn,
    Game,
    Until(Expiry),
    Spell { until_end_of_turn: bool },
}

pub(super) fn begin_continuous(
    st: &mut GameState,
    source: ObjectId,
    controller: PlayerId,
    affected: Vec<ObjectId>,
    mut effects: Vec<ContinuousEffect>,
    duration: Duration,
    card: CardDefId,
) -> ActionResult {
    // CR 602.5c. A snapshot may itself contain several copies
    // of the same ability. Grant each a fresh activation limit.
    for effect in &mut effects {
        if let ContinuousEffect::FixedActivations(ids) = effect {
            let mut seen = alloc::collections::BTreeSet::new();
            for id in ids {
                if !seen.insert(*id) {
                    id.gained_from = Some(st.alloc_object_id().0);
                }
            }
        }
    }
    let takes_control = effects.contains(&ContinuousEffect::GainControl);
    let before = if takes_control {
        crate::layers::before_control_change(st)
    } else {
        None
    };
    let check_control = takes_control
        && (st
            .continuous
            .iter()
            .any(|ci| ci.expiry == WHILE_SOURCE_CONTROLLED)
            || st.lasting.iter().any(|e| e.while_controlled));
    install_continuous(st, source, controller, affected, effects, duration, card);
    // A later instruction of this resolution already sees
    // any source-dependent effects this change has ended.
    if check_control || before.is_some() {
        crate::layers::sync_control(st, before);
    }
    ActionResult::Done
}

pub(super) fn install_continuous(
    st: &mut GameState,
    source: ObjectId,
    controller: PlayerId,
    affected: Vec<ObjectId>,
    effects: Vec<ContinuousEffect>,
    duration: Duration,
    card: CardDefId,
) {
    let until_end_of_turn = matches!(
        duration,
        Duration::Turn
            | Duration::Spell {
                until_end_of_turn: true
            }
    );
    let id = st.next_effect_id;
    st.next_effect_id += 1;
    let timestamp = st.alloc_timestamp();
    st.layer_cache.invalidate();
    let granting_caster = if effects.iter().any(|e| {
        matches!(e, ContinuousEffect::GrantAbilities(grants)
            if grants.iter().any(|&i| st.catalog.ability(AbilityId::granted(card, i)).watches_granting_caster()))
    }) {
        st.objects.get(&source).and_then(|o| o.arrived.cast).map(|cast| cast.by)
    } else {
        None
    };
    st.continuous.push(ContinuousInstance {
        id,
        granting_caster,
        timestamp,
        source,
        controller,
        affected: affected.clone(),
        effects: effects.clone(),
        expiry: match duration {
            Duration::Until(end) => Some(end),
            Duration::Spell { .. } => Some(Expiry::Spell),
            Duration::Turn | Duration::Game => None,
        },
        until_end_of_turn,
        card,
    });
    st.emit(Event::ContinuousEffectBegan {
        id,
        source,
        card,
        effects,
        affected,
        abilities: Vec::new(),
        about: None,
        until_end_of_turn,
    });
    if let Duration::Until(Expiry::Boundary(until)) = duration {
        st.emit(Event::EffectEndsAt {
            id,
            controller,
            until,
        });
    }
}
