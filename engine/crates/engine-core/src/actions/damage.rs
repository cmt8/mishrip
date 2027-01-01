//! Record damage and life changes, respecting simultaneous damage groups.

use super::*;

pub(super) fn record_damage_controller(
    st: &mut GameState,
    object: ObjectId,
    controller: PlayerId,
) -> ActionResult {
    for (facts, ids) in st
        .stack
        .iter_mut()
        .map(|s| (&mut s.facts, &s.remembered))
        .chain(
            st.pending_triggers
                .iter_mut()
                .map(|t| (&mut t.facts, &t.remembered)),
        )
    {
        if let Some(mask) = &mut facts.departed_dealer_controllers
            && ids.contains(&object)
        {
            *mask |= 1 << controller.0;
        }
    }
    ActionResult::Done
}

pub(super) struct Damage {
    pub(super) source: ObjectId,
    pub(super) target: DamageTarget,
    pub(super) amount: u32,
    pub(super) combat: bool,
    pub(super) deathtouch: bool,
    pub(super) infect: bool,
    pub(super) wither: bool,
}

pub(super) fn damage(
    st: &mut GameState,
    hits: Option<&mut Vec<(ObjectId, DamageTarget, u32, bool)>>,
    separate_life_loss: bool,
    details: Damage,
) -> ActionResult {
    let Damage {
        source,
        target,
        amount,
        combat,
        deathtouch,
        infect,
        wither,
    } = details;
    if amount == 0 {
        return ActionResult::Done;
    }
    // The batch path has already sampled all its sources
    // before the first simultaneous change.
    let dealer = if hits.is_none()
        && let DamageTarget::Object(id) = target
    {
        permanent_hit(st, source, None, id, amount)
    } else {
        None
    };
    if hits.is_none()
        && let DamageTarget::Object(id) = target
        && let Some((_, Some(player))) = permanent_excess(st, id, amount, deathtouch)
    {
        execute(st, GameAction::RecordPermanentExcess(player));
    }
    if hits.is_none()
        && combat
        && let DamageTarget::Player(recipient) = target
    {
        let mut types = crate::state::CombatDamageTypes::default();
        let mut names = Vec::new();
        if let Some(player) =
            sample_combat_source(st, source, None, &mut types, &mut names, recipient)
        {
            execute(st, GameAction::EnableFreerunning(player));
        }
        if !types.is_empty() || !names.is_empty() {
            execute(st, GameAction::RecordCombatDamageTypes(types, names));
        }
    }
    st.emit(Event::DamageDealt {
        source,
        target,
        amount,
        combat,
    });
    // CR 903.10a: combat damage dealt to a player by a commander is tallied per
    // commander card (CR 903.3).
    if combat
        && let DamageTarget::Player(p) = target
        && let Some(physical) = st.objects.get(&source)
    {
        for &(_, card) in &st.commanders {
            if physical.represents(card) {
                let tally = st.players[p.index()]
                    .commander_damage
                    .entry(card)
                    .or_default();
                *tally = tally.saturating_add(amount);
            }
        }
    }
    match target {
        // CR 120.3a–b: infect damage to a player is no loss of life.
        DamageTarget::Player(_) if infect || separate_life_loss => {}
        DamageTarget::Player(p) => change_life(st, p, -life_amount(amount)),
        DamageTarget::Object(o) => {
            let c = crate::layers::chars(st, o);
            let planeswalker = c.is(card_model::CardType::Planeswalker);
            let battle = c.is(card_model::CardType::Battle);
            // CR 120.3e. Neither battles nor planeswalkers mark
            // damage unless they are also creatures.
            // CR 120.3d: damage from a source with wither or infect isn't marked
            // on a creature (it was dealt all the same: deathtouch, 702.2b).
            if c.is(card_model::CardType::Creature) || !planeswalker && !battle {
                let obj = st.object_mut(o);
                if !(c.is(card_model::CardType::Creature) && (infect || wither)) {
                    obj.damage_marked = obj.damage_marked.saturating_add(amount);
                }
                obj.deathtouch_damage |= deathtouch;
            }
            // CR 120.3h. Other consequences of damage still apply.
            if battle && st.object(o).counters_of(CounterKind::DEFENSE) > 0 {
                execute(
                    st,
                    GameAction::RemoveCounters {
                        object: o,
                        kind: CounterKind::DEFENSE,
                        n: amount,
                    },
                );
            }
            // CR 120.3c, 306.8: damage dealt to a planeswalker removes that many
            // loyalty counters from it.
            let loyalty = st.object(o).counters_of(CounterKind::LOYALTY);
            if planeswalker && loyalty > 0 {
                execute(
                    st,
                    GameAction::RemoveCounters {
                        object: o,
                        kind: CounterKind::LOYALTY,
                        n: amount.min(loyalty),
                    },
                );
            }
        }
    }
    if let Some(hits) = hits {
        hits.push((source, target, amount, combat));
    } else {
        execute(
            st,
            GameAction::RecordDamage(alloc::vec![(source, target, amount, combat)]),
        );
        if let Some(hit) = dealer {
            execute(st, GameAction::RecordDamageDealers(alloc::vec![hit]));
        }
    }
    ActionResult::Done
}

pub(super) fn record_noncombat_damage(
    st: &mut GameState,
    hits: Vec<(PlayerId, Vec<card_model::Color>, u32)>,
) -> ActionResult {
    for (player, colors, amount) in hits {
        let totals = &mut st.player_mut(player).noncombat_damage_by_color;
        for color in colors {
            let n = totals.entry(color).or_default();
            *n = n.saturating_add(amount);
        }
    }
    ActionResult::Done
}

pub(super) fn record_damage_dealers(st: &mut GameState, hits: Vec<PermanentHit>) -> ActionResult {
    let totals = st.needs_damage_by_controller();
    for PermanentHit {
        recipient: id,
        dealer,
        amount,
        other_creature,
    } in hits
    {
        if other_creature && let Some(source) = dealer.permanent {
            st.turn.damaged_another_creature.insert(source);
        }
        if let Some(o) = st
            .objects
            .get_mut(&id)
            .filter(|o| o.zone == Zone::Battlefield)
        {
            let history = o.damage_history.get_or_insert_with(Default::default);
            if totals {
                let n = history.by_controller.entry(dealer.controller).or_default();
                *n = n.saturating_add(amount);
            }
            // Keep the existing dealer set limited to sources
            // with an identity or creature types to match.
            if dealer.permanent.is_some() || dealer.all_types || !dealer.kinds.is_empty() {
                history.dealers_this_turn.insert(dealer);
            }
        }
    }
    ActionResult::Done
}

pub(super) fn record_damage(
    st: &mut GameState,
    hits: Vec<(ObjectId, DamageTarget, u32, bool)>,
) -> ActionResult {
    for (source, target, amount, combat) in hits {
        if let DamageTarget::Player(p) = target {
            let player = st.player_mut(p);
            player.damage_received_this_turn =
                player.damage_received_this_turn.saturating_add(amount);
            if !combat {
                player.noncombat_damage_received_this_turn = player
                    .noncombat_damage_received_this_turn
                    .saturating_add(amount);
            }
            player.took_combat_damage_this_turn |= combat && amount > 0;
        }
        if let Some(o) = st
            .objects
            .get_mut(&source)
            .filter(|o| matches!(o.zone, Zone::Battlefield | Zone::PhasedOut))
        {
            let history = o.damage_history.get_or_insert_with(Default::default);
            history.ever_dealt = true;
            history.dealt_this_turn = true;
            if let DamageTarget::Player(p) = target {
                if !history.players_this_turn.contains(&p) {
                    history.players_this_turn.push(p);
                }
                if combat && !history.combat_players_this_turn.contains(&p) {
                    history.combat_players_this_turn.push(p);
                }
            }
        }
        if let DamageTarget::Object(id) = target
            && let Some(o) = st
                .objects
                .get_mut(&id)
                .filter(|o| o.zone == Zone::Battlefield)
        {
            let history = o.damage_history.get_or_insert_with(Default::default);
            history.received_this_turn = true;
            history.amount_received_this_turn =
                history.amount_received_this_turn.saturating_add(amount);
        }
    }
    ActionResult::Done
}

/// CR 120.10. Determine the excess across all applicable
/// permanent types before any of the batch's damage is applied.
pub(crate) fn permanent_excess(
    st: &GameState,
    id: ObjectId,
    amount: u32,
    touch: bool,
) -> Option<(u32, Option<PlayerId>)> {
    use card_model::CardType;
    let o = st.objects.get(&id)?;
    let c = crate::layers::chars(st, id);
    let mut needed = u32::MAX;
    if c.is(CardType::Creature) {
        let toughness = c.toughness.unwrap_or_default().max(0) as u32;
        needed = toughness.saturating_sub(o.damage_marked);
        if touch {
            needed = needed.min(1);
        }
    }
    if c.is(CardType::Planeswalker) {
        needed = needed.min(o.counters_of(CounterKind::LOYALTY));
    }
    if c.is(CardType::Battle) {
        needed = needed.min(o.counters_of(CounterKind::DEFENSE));
    }
    let controller =
        (c.is(CardType::Creature) || c.is(CardType::Planeswalker)).then_some(c.controller);
    (amount > needed).then(|| (amount - needed, controller))
}

/// D-1810. Use the current public dealer, or its last values
/// if it left before dealing damage. Objects in private zones
/// never contribute their identities to permanent views.
pub(crate) fn permanent_hit(
    st: &GameState,
    source: ObjectId,
    lki: Option<&Characteristics>,
    recipient: ObjectId,
    amount: u32,
) -> Option<PermanentHit> {
    let dealer = damage_dealer(st, source, lki)?;
    let other_creature = dealer.permanent.is_some()
        && recipient != source
        && st.needs_creature_hits()
        && st
            .objects
            .get(&recipient)
            .is_some_and(|o| o.zone == Zone::Battlefield)
        && crate::layers::chars(st, recipient).is(card_model::CardType::Creature);
    Some(PermanentHit {
        recipient,
        dealer,
        amount,
        other_creature,
    })
}

fn damage_dealer(
    st: &GameState,
    source: ObjectId,
    lki: Option<&Characteristics>,
) -> Option<crate::objects::DamageDealer> {
    let live = st
        .objects
        .get(&source)
        .filter(|o| matches!(o.zone, Zone::Battlefield | Zone::Stack));
    let current = live.map(|_| crate::layers::chars(st, source));
    let c = current.as_ref().or(lki)?;
    let permanent = live.filter(|o| o.zone == Zone::Battlefield).map(|_| source);
    let kinds: alloc::collections::BTreeSet<_> = c
        .subtypes
        .iter()
        .filter_map(|k| card_model::CreatureType::named(k))
        .collect();
    // Keep the existing action count for replays with no reader.
    // An untyped spell contributes only to the controller totals.
    (permanent.is_some()
        || c.all_creature_types
        || !kinds.is_empty()
        || st.needs_damage_by_controller())
    .then_some(crate::objects::DamageDealer {
        permanent,
        controller: c.controller,
        all_types: c.all_creature_types,
        kinds,
    })
}

/// A damage or life amount as a change of a life total. Amounts saturate (doubled
/// damage, D-073); a life total can't hold more than `i32::MAX`.
pub(super) fn life_amount(amount: u32) -> i32 {
    i32::try_from(amount).unwrap_or(i32::MAX)
}

pub(super) fn change_life(st: &mut GameState, p: PlayerId, delta: i32) {
    // CR 119.7, 119.8 (D-111): a life total that can't go up or down doesn't — no event.
    if (delta > 0 && !crate::players::can_gain_life(st, p))
        || (delta < 0 && !crate::players::can_lose_life(st, p))
    {
        return;
    }
    let ps = st.player_mut(p);
    ps.life = ps.life.saturating_add(delta);
    // CR 119.9: only an event that changes the total counts; the record keeps what happened.
    if delta > 0 {
        ps.life_gained_this_turn = ps
            .life_gained_this_turn
            .saturating_add(delta.unsigned_abs());
    } else if delta < 0 {
        ps.life_lost_this_turn = ps.life_lost_this_turn.saturating_add(delta.unsigned_abs());
    }
    let life = ps.life;
    // Checking whether life could change may have cached the view *before* it
    // changed. A static effect can count both the total and this turn's change.
    st.layer_cache.invalidate();
    st.emit(Event::LifeChanged {
        player: p,
        delta,
        life,
    });
}

/// CR 608.2h. A phased-out member still has its own controller
/// snapshot. Only commit the last controller when its identity ends.
pub(super) fn remember_dealer(st: &mut GameState, object: ObjectId, controller: PlayerId) {
    if st
        .stack
        .iter()
        .any(|s| s.facts.departed_dealer_controllers.is_some() && s.remembered.contains(&object))
        || st.pending_triggers.iter().any(|t| {
            t.facts.departed_dealer_controllers.is_some() && t.remembered.contains(&object)
        })
    {
        execute(
            st,
            GameAction::RecordDamageController { object, controller },
        );
    }
}
