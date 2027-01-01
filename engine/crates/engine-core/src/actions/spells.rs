//! Track casting, activation costs and their permissions.

use super::*;

pub(super) fn show_payment(st: &mut GameState, object: ObjectId, card: ObjectId) -> ActionResult {
    let spell = st
        .stack
        .iter_mut()
        .find(|s| s.id == object)
        .expect("announced");
    let player = spell.controller;
    spell.revealed_payment = Some(alloc::boxed::Box::new(crate::stack::RevealedPayment {
        casting: object,
        card,
        last: None,
    }));
    st.emit(Event::Revealed {
        player,
        cards: alloc::vec![card],
    });
    ActionResult::Done
}

pub(super) fn splice(st: &mut GameState, object: ObjectId, cards: Vec<ObjectId>) -> ActionResult {
    let text = cards
        .iter()
        .map(|&id| (st.object(id).card, Some(id)))
        .collect();
    let spell = st
        .stack
        .iter_mut()
        .find(|s| s.id == object)
        .expect("announced");
    let player = spell.controller;
    spell.spliced = text;
    st.emit(Event::Revealed { player, cards });
    ActionResult::Done
}

pub(super) fn use_price(
    st: &mut GameState,
    source: ObjectId,
    ability: AbilityId,
    player: PlayerId,
) -> ActionResult {
    // D-1242. Report all chosen sources, including a
    // reusable price that has no allowance to consume.
    if matches!(
        st.catalog.ability(ability),
        AbilityDef::AlternativeCost(card_model::AltCost {
            kind: card_model::AltKind::LimitedPrice(_),
            ..
        })
    ) {
        st.used_play_rules
            .push((source, st.catalog.printed_ability(ability)));
    }
    st.emit(Event::PriceChosen {
        player,
        source,
        ability,
    });
    ActionResult::Done
}

pub(super) fn use_zone_cast(
    st: &mut GameState,
    card: ObjectId,
    source: ObjectId,
    ability: AbilityId,
    player: PlayerId,
) -> ActionResult {
    // D-862. Each resolving permission has one use. The same
    // source may have granted more than one, even to different
    // players. A battlefield ability instead refreshes each turn.
    if matches!(
        st.catalog.ability(ability),
        AbilityDef::PlayerRule {
            rule: card_model::PlayerRule::ZoneSpell(
                card_model::ZoneSpell::GraveyardCreatureThisTurn
                    | card_model::ZoneSpell::GraveyardCreatureFinality { .. }
                    | card_model::ZoneSpell::GraveyardTargetThisTurn { .. }
                    | card_model::ZoneSpell::RememberedGraveyardCard
                    | card_model::ZoneSpell::MilledThisTurn
                    | card_model::ZoneSpell::ExiledThisTurn { .. }
                    | card_model::ZoneSpell::ExiledArtifactWithAffinity { .. }
            ),
            ..
        }
    ) {
        let index = st
            .lasting
            .iter()
            .position(|e| {
                e.controller == player
                    && e.source == source
                    && e.abilities == [ability]
                    && (e.objects.is_empty() || e.objects.contains(&card))
                    && e.live(st)
            })
            .expect("announced live casting allowance");
        st.lasting.remove(index);
    } else if !matches!(
        st.catalog.ability(ability),
        AbilityDef::PlayerRule {
            rule: card_model::PlayerRule::ZoneSpell(
                card_model::ZoneSpell::AnyGraveyardSpellsThisTurn { .. }
                    | card_model::ZoneSpell::TopCreatureHaste { .. }
                    | card_model::ZoneSpell::OwnedExile { .. }
                    | card_model::ZoneSpell::TopManaValueMinimum { .. }
                    | card_model::ZoneSpell::GraveyardSubtype(_)
                    | card_model::ZoneSpell::TopNoncreatureAsFlash
                    | card_model::ZoneSpell::TopForCreatureCounter
                    | card_model::ZoneSpell::TopForNonland
                    | card_model::ZoneSpell::GraveyardCreatureForage { .. }
                    | card_model::ZoneSpell::LinkedCreatureCounters { .. }
                    | card_model::ZoneSpell::LinkedCreatureFinality { .. }
            ),
            ..
        }
    ) {
        // D-645. The unrestricted permission remains usable
        // after each cast. Still announce the selected route.
        st.used_play_rules
            .push((source, st.catalog.printed_ability(ability)));
    }
    if st.catalog.ability(ability).shared_exile() {
        st.object_mut(card).special_exile =
            Some(crate::objects::SpecialExile::CastAnyColor { player });
    }
    st.emit(Event::ZoneCastChosen {
        player,
        source,
        ability,
    });
    ActionResult::Done
}

pub(super) fn use_graveyard_play(
    st: &mut GameState,
    source: ObjectId,
    ability: AbilityId,
    player: PlayerId,
    card: ObjectId,
    kind: card_model::CardType,
) -> ActionResult {
    st.used_play_rules
        .push((source, st.catalog.printed_ability(ability)));
    st.emit(Event::GraveyardPlayChosen {
        player,
        source,
        card,
        kind,
    });
    ActionResult::Done
}

pub(super) fn grant_loyalty_uses(
    st: &mut GameState,
    source: ObjectId,
    player: PlayerId,
    ability: AbilityId,
    count: u32,
) -> ActionResult {
    let ability = st.catalog.printed_ability(ability);
    let grants = &mut st.player_mut(player).loyalty_uses_left;
    if let Some((_, _, left)) = grants
        .iter_mut()
        .find(|(id, ab, _)| *id == source && *ab == ability)
    {
        *left = left.saturating_add(count);
    } else {
        grants.push((source, ability, count));
    }
    ActionResult::Done
}

pub(super) fn use_exile_choice(
    st: &mut GameState,
    player: PlayerId,
    card: ObjectId,
    ability: AbilityId,
) -> ActionResult {
    let i = st
        .lasting
        .iter()
        .position(|e| {
            e.controller == player
                && e.abilities.contains(&ability)
                && crate::players::exile_choice_contains(st, e, ability, card)
        })
        .expect("current exile permission");
    st.lasting[i].abilities.retain(|id| *id != ability);
    if st.lasting[i].abilities.is_empty() {
        st.lasting.remove(i);
    }
    ActionResult::Done
}

pub(super) fn note_activated(
    st: &mut GameState,
    source: ObjectId,
    ability: AbilityId,
) -> ActionResult {
    let game = matches!(
        st.catalog.ability(ability),
        AbilityDef::Activated {
            limit: Some(card_model::ActivationLimit {
                each_turn: false,
                ..
            }),
            ..
        }
    );
    let ability = st.catalog.printed_ability(ability);
    let mut lists = alloc::vec![&mut st.activated_this_turn];
    if game {
        lists.push(&mut st.activated_this_game);
    }
    for list in lists {
        match list
            .iter_mut()
            .find(|r| r.source == source && r.ability == ability)
        {
            Some(r) => r.times += 1,
            None => list.push(crate::state::ResolvedTimes {
                source,
                ability,
                times: 1,
            }),
        }
    }
    ActionResult::Done
}

pub(super) fn harness(st: &mut GameState, object: ObjectId) -> ActionResult {
    if st
        .objects
        .get(&object)
        .is_some_and(|o| o.zone == Zone::Battlefield)
        && st.harnessed.insert(object)
    {
        st.emit(Event::Harnessed { object });
    }
    ActionResult::Done
}

pub(super) fn note_cast(
    st: &mut GameState,
    previous: ObjectId,
    player: PlayerId,
    spell: ObjectId,
    jump_start: bool,
    paid_from: crate::mana::PaidFrom,
    phyrexian_life: u32,
) -> ActionResult {
    // CR 601.2i. In particular, the grant was still usable
    // during mana payment. An unrelated exit from exile
    // must never end this effect.
    let count = st.continuous.len();
    st.continuous
        .retain(|e| e.expiry != Some(Expiry::CastFromExile(previous)));
    if count != st.continuous.len() {
        st.layer_cache.invalidate();
    }
    // CR 702.185c. The spell was warped when cast, even
    // if the delayed exile ability will never be created.
    if st.stack_object(spell).and_then(|s|s.alt)
        .is_some_and(|id| matches!(st.catalog.ability(id),AbilityDef::AlternativeCost(a) if matches!(a.kind,card_model::AltKind::Warp{..}))){
        st.void_this_turn=true;
    }
    if jump_start && let Some(cast) = &mut st.object_mut(spell).arrived.cast {
        cast.jump_started = true;
    }
    // CR 601.2i. Freeze the requested value before any
    // response or cast trigger can change the battlefield.
    if let Some(measure) = st
        .card_def(spell)
        .abilities
        .iter()
        .find_map(AbilityDef::cast_measure)
    {
        let value = crate::layers::count_amount(st, measure, spell, player);
        if let Some(so) = st.stack.iter_mut().find(|s| s.id == spell) {
            so.facts.amount = value;
        }
    }
    if (phyrexian_life > 0 || !paid_from.is_empty())
        && let Some(so) = st.stack.iter_mut().find(|s| s.id == spell)
    {
        so.phyrexian_life = phyrexian_life;
        so.facts.paid_from = paid_from;
        if paid_from.artifact > 0 {
            // D-1795. The completed cast can now qualify for
            // an ability it lacked during payment.
            st.layer_cache.invalidate();
        }
    }
    // CR 601.2i, 613.1f. Apply any modification to
    // the spell before observing it on cast.
    if paid_from.treasure > 0
        && !st
            .player(player)
            .cast_this_turn
            .iter()
            .any(|old| old.arrived.cast.is_some_and(|c| c.first_treasure))
        && let Some(cast) = &mut st.object_mut(spell).arrived.cast
    {
        cast.first_treasure = true;
    }
    // CR 601.2i. Earlier spells still count if the
    // permanent granting cascade arrived later.
    if st
        .object(spell)
        .arrived
        .cast
        .is_some_and(|c| c.from == Zone::Exile)
        && !st
            .player(player)
            .cast_this_turn
            .iter()
            .any(|old| old.arrived.cast.is_some_and(|c| c.from == Zone::Exile))
        && let Some(cast) = &mut st.object_mut(spell).arrived.cast
    {
        cast.first_exile = true;
    }
    if let Some(object) = st.prepared_source(spell) {
        // CR 723.3c. This still applies if the source phased
        // out during payment of the cost.
        st.prepared.remove(&object);
        st.emit(Event::Unprepared { object });
    }
    let lki = crate::triggers::snapshot(st, spell);
    // CR 601.2i, 611.2c. The spell has actually been cast.
    // All matching instructions apply to this one, with no
    // intervening priority and regardless of its other abilities.
    st.player_mut(player).next_spell_grants.clear();
    // D-2220. Even paying normally uses up the conditional price.
    let used: Vec<_> = st
        .lasting
        .iter()
        .filter(|e| e.next_creature_price(st, player, &lki.chars).is_some())
        .map(|e| e.id)
        .collect();
    if !used.is_empty() {
        st.lasting.retain(|e| !used.contains(&e.id));
    }
    st.player_mut(player)
        .next_flash
        .retain(|kind| !kind.matches(&lki.chars));
    let waiting = &mut st.player_mut(player).protect_next_spell;
    let before = waiting.len();
    waiting.retain(|kinds| !kinds.is_empty() && !kinds.iter().any(|t| lki.chars.is(*t)));
    if waiting.len() < before {
        execute(st, GameAction::SetUncounterable { object: spell });
    }
    // D-586. CR 601.2i, 707.10, 708.2. Use the actual
    // public name on the stack. A face-down spell has none.
    if st.object(spell).face_down.is_none() && !lki.chars.name.is_empty() {
        let count = st
            .player_mut(player)
            .named_casts
            .entry(lki.chars.name.clone())
            .or_default();
        *count = count.saturating_add(1);
    }
    st.player_mut(player).cast_this_turn.push(lki);
    // The snapshot may have cached the view before this cast
    // counted for continuous effects based on spell history.
    st.layer_cache.invalidate();
    ActionResult::Done
}

pub(super) fn next_cascade(
    st: &mut GameState,
    player: PlayerId,
    source: ObjectId,
    card: CardDefId,
    trigger: u16,
) -> ActionResult {
    st.player_mut(player)
        .next_spell_grants
        .push(crate::state::NextSpellGrant::Cascade {
            source,
            card,
            trigger,
        });
    ActionResult::Done
}

pub(super) fn ninjutsu_paid(
    st: &mut GameState,
    ability: ObjectId,
    defender: DamageTarget,
) -> ActionResult {
    if let Some(info) = st
        .stack
        .iter_mut()
        .find(|so| so.id == ability)
        .and_then(|so| so.ninjutsu.as_mut())
    {
        info.defender = Some(defender);
    }
    ActionResult::Done
}

pub(super) fn record_discard(
    st: &mut GameState,
    player: PlayerId,
    card: ObjectId,
    revealed: bool,
) -> ActionResult {
    // CR 701.9c. A hidden card discarded without a reveal has
    // undefined characteristics, even for a negative type test.
    let nonland = (revealed || !matches!(st.object(card).zone, Zone::Hand | Zone::Library))
        && !crate::layers::chars(st, card).is(card_model::CardType::Land);
    let p = st.player_mut(player);
    p.discarded_this_turn = p.discarded_this_turn.saturating_add(1);
    if nonland {
        p.nonlands_discarded_this_turn = p.nonlands_discarded_this_turn.saturating_add(1);
    }
    st.emit(Event::Discarded { player, card });
    ActionResult::Done
}

pub(super) fn record_sacrifice(
    st: &mut GameState,
    player: PlayerId,
    object: ObjectId,
    kinds: Vec<card_model::SacrificeKind>,
) -> ActionResult {
    let history = &mut st.player_mut(player).sacrifices_this_turn;
    for kind in kinds {
        let total = history.entry(kind).or_default();
        *total = total.saturating_add(1);
    }
    st.emit(Event::Sacrificed { player, object });
    ActionResult::Done
}

pub(super) fn set_sacrifices(
    st: &mut GameState,
    object: ObjectId,
    sacrifices: Vec<Characteristics>,
) -> ActionResult {
    if let Some(so) = st.stack.iter_mut().find(|s| s.id == object) {
        // CR 107.1b. Negative powers contribute to a total.
        so.sacrificed_power = sacrifices
            .iter()
            .map(|c| i64::from(c.power.unwrap_or(0)))
            .sum::<i64>()
            .clamp(0, i64::from(u32::MAX)) as u32;
        so.sacrifices = sacrifices;
    }
    ActionResult::Done
}

pub(super) fn note_granted_replicate(
    st: &mut GameState,
    object: ObjectId,
    grant: AbilityId,
    count: u32,
) -> ActionResult {
    st.stack
        .iter_mut()
        .find(|s| s.id == object)
        .expect("announced")
        .replicate_grants
        .push((grant, count));
    ActionResult::Done
}

pub(super) fn note_granted_casualty(
    st: &mut GameState,
    object: ObjectId,
    grant: AbilityId,
) -> ActionResult {
    st.stack
        .iter_mut()
        .find(|s| s.id == object)
        .expect("announced")
        .casualty_grants
        .push(grant);
    ActionResult::Done
}

pub(super) fn set_cast_alt(
    st: &mut GameState,
    object: ObjectId,
    ability: card_model::AbilityId,
) -> ActionResult {
    if let Some(so) = st.stack.iter_mut().find(|s| s.id == object) {
        so.alt = Some(ability);
    } else {
        // CR 702.103d. The cloned preview only.
        debug_assert!(crate::frames::altcost::bestow(st, Some(ability)).is_some());
        st.object_mut(object).cast_with = Some(ability);
    }
    ActionResult::Done
}
