//! Attacking and blocking groups, combat restrictions and combat histories.

use super::*;

pub(super) fn note_crew(
    st: &mut GameState,
    ability: ObjectId,
    vehicle: ObjectId,
    crew: Vec<ObjectId>,
) -> ActionResult {
    // CR 702.122e, 707.10. A fixed count for this activation,
    // even if the crew leaves or the ability is copied.
    if let Some(so) = st.stack.iter_mut().find(|s| s.id == ability) {
        so.facts.amount = crew.len() as u32;
    }
    for id in crew {
        let vehicles = &mut st.object_mut(id).vehicles_crewed;
        if !vehicles.contains(&vehicle) {
            vehicles.push(vehicle);
        }
    }
    ActionResult::Done
}

pub(super) fn note_saddlers(
    st: &mut GameState,
    mount: ObjectId,
    riders: Vec<ObjectId>,
) -> ActionResult {
    for id in riders {
        let mounts = &mut st.object_mut(id).mounts_saddled;
        if !mounts.contains(&mount) {
            mounts.push(mount);
        }
    }
    ActionResult::Done
}

pub(super) fn saddle(st: &mut GameState, object: ObjectId) -> ActionResult {
    if st
        .objects
        .get(&object)
        .is_some_and(|o| o.zone == Zone::Battlefield && !o.saddled)
    {
        st.object_mut(object).saddled = true;
        st.emit(Event::BecameSaddled { object });
    }
    ActionResult::Done
}

pub(super) fn suspect(
    st: &mut GameState,
    object: ObjectId,
    source: ObjectId,
    controller: PlayerId,
    card: CardDefId,
    cant_block: u16,
) -> ActionResult {
    if st
        .objects
        .get(&object)
        .is_some_and(|o| o.zone == Zone::Battlefield && !o.suspected)
    {
        st.object_mut(object).suspected = true;
        st.emit(Event::Suspected { object });
        install_continuous(
            st,
            source,
            controller,
            alloc::vec![object],
            alloc::vec![
                ContinuousEffect::AddKeywords(alloc::vec![card_model::Keyword::Menace]),
                ContinuousEffect::GrantAbilities(alloc::vec![cant_block])
            ],
            Duration::Game,
            card,
        );
    }
    ActionResult::Done
}

pub(super) fn goad(st: &mut GameState, object: ObjectId, by: PlayerId) -> ActionResult {
    if st
        .objects
        .get(&object)
        .is_some_and(|o| o.zone == Zone::Battlefield)
        && !crate::frames::is_goaded_by(st, object, by)
    {
        st.object_mut(object).goaded.push(by);
        st.emit(Event::Goaded { object, by });
    }
    ActionResult::Done
}

pub(super) fn end_goads(st: &mut GameState, by: Vec<PlayerId>) -> ActionResult {
    for id in st.zones.battlefield.clone() {
        let ended: Vec<PlayerId> = st
            .object(id)
            .goaded
            .iter()
            .copied()
            .filter(|p| by.contains(p))
            .collect();
        if ended.is_empty() {
            continue;
        }
        st.object_mut(id).goaded.retain(|p| !by.contains(p));
        for p in ended {
            if !crate::frames::is_goaded_by(st, id, p) {
                st.emit(Event::GoadEnded { object: id, by: p });
            }
        }
    }
    ActionResult::Done
}

pub(super) fn require_combat_attack(
    st: &mut GameState,
    object: ObjectId,
    player: PlayerId,
) -> ActionResult {
    if st.still_there(object) {
        st.turn
            .attack_this_combat
            .entry(object)
            .or_default()
            .push(player);
    }
    st.emit(Event::RandomDefenderChosen { object, player });
    ActionResult::Done
}

pub(super) fn end_combat(st: &mut GameState) -> ActionResult {
    // CR 508.3a, 508.4, 508.7. Keep only direct declarations
    // against players, including creatures removed from combat.
    let active = st.turn.active;
    st.turn.attack_this_combat.clear();
    st.turn.last_combat.remove(&active);
    if let Some(combat) = &st.combat
        && !combat.declared.is_empty()
        && *st.tracks_last_combat.get_or_init(|| {
            st.catalog.defs.iter().any(|d| {
                d.abilities
                    .iter()
                    .chain(&d.granted)
                    .any(AbilityDef::watches_last_combat)
            })
        })
    {
        for attack in combat.declared.iter().filter(|a| a.attacks_player()) {
            st.turn
                .last_combat
                .entry(active)
                .or_default()
                .push((attack.attacker, attack.defender));
        }
    }
    st.combat = None;
    st.continuous
        .retain(|ci| ci.expiry != Some(Expiry::Boundary(card_model::EffectBoundary::EndOfCombat)));
    st.lasting.retain(|e| !e.until_end_of_combat);
    let ended: Vec<_> = st
        .delayed
        .iter()
        .filter(|d| d.until_end_of_combat)
        .map(|d| d.id)
        .collect();
    for id in ended {
        execute(st, GameAction::RemoveDelayed { id });
    }
    super::control::end_combat_control(st);
    st.block_requirements.retain(|r| !r.this_combat);
    ActionResult::Done
}

pub(super) fn remove_from_combat(st: &mut GameState, object: ObjectId) -> ActionResult {
    // (An attacker it was blocking stays blocked, CR 509.1h.)
    if let Some(c) = st.combat.as_mut() {
        c.remove_creature(object);
        st.generation += 1;
    }
    st.emit(Event::RemovedFromCombat { object });
    ActionResult::Done
}

pub(super) fn record_attack_lki(
    st: &mut GameState,
    attacker: ObjectId,
    had_destination: bool,
) -> ActionResult {
    if let Some(combat) = &mut st.combat
        && let Some(declared) = combat.declared.iter_mut().find(|a| a.attacker == attacker)
    {
        declared.left_attacking = had_destination;
        declared.last_destination = combat
            .attackers
            .iter()
            .find(|a| had_destination && a.attacker == attacker)
            .map(|a| a.destination())
            .filter(|to| *to != declared.inferred_destination());
    }
    ActionResult::Done
}

pub(super) fn require_block(st: &mut GameState, r: crate::state::BlockRequirement) -> ActionResult {
    st.block_requirements.push(r);
    st.emit(Event::BlockRequired {
        blocker: r.blocker,
        attacker: r.attacker,
        this_combat: r.this_combat,
    });
    ActionResult::Done
}

pub(super) fn reselect_attack(
    st: &mut GameState,
    attacker: ObjectId,
    defender: PlayerId,
    planeswalker: Option<ObjectId>,
    battle: Option<ObjectId>,
) -> ActionResult {
    if let Some(a) = st
        .combat
        .as_mut()
        .and_then(|combat| combat.attackers.iter_mut().find(|a| a.attacker == attacker))
    {
        a.defender = defender;
        a.planeswalker = planeswalker;
        a.battle = battle;
        a.destination_left = false;
        if let Some(declaration) = st
            .combat
            .as_mut()
            .and_then(|c| c.declared.iter_mut().find(|d| d.attacker == attacker))
        {
            declaration.changed_defender = (declaration.defender != defender).then_some(defender);
        }
        st.emit(Event::AttackReselected {
            attacker,
            defender,
            planeswalker,
            battle,
        });
    }
    ActionResult::Done
}

pub(super) fn declare_attackers(
    st: &mut GameState,
    player: PlayerId,
    attacks: Vec<crate::state::AttackInfo>,
) -> ActionResult {
    // CR 508.4: earlier creatures put into combat attacking remain in
    // combat but weren't declared (D-128).
    let mut combat = st.combat.take().unwrap_or_default();
    let start = combat.declared.len();
    for attack in attacks {
        let (attacker, defender) = (attack.attacker, attack.defender);
        let token = st.object(attacker).is_token;
        let active = st.player_mut(player);
        active.attacked_with_token_this_turn |= token;
        if !active.attackers_declared_this_turn.insert(attacker) {
            *active.repeat_attacks_this_turn.entry(attacker).or_default() += 1;
        }
        if attack.attacks_player() {
            st.player_mut(defender)
                .attacked_by_this_turn
                .insert(attacker);
        }
        st.emit(Event::AttackerDeclared { attacker, defender });
        if let Some(planeswalker) = attack.planeswalker {
            st.emit(Event::AttacksPlaneswalker {
                attacker,
                planeswalker,
            });
        }
        if let Some(battle) = attack.battle {
            st.emit(Event::AttacksBattle {
                attacker,
                battle,
                protector: defender,
                entered: false,
            });
        }
        combat.declared.push(crate::state::DeclaredAttack {
            battle: attack.battle,
            attacker,
            defender,
            planeswalker: attack.planeswalker,
            left_attacking: false,
            changed_defender: None,
            last_destination: None,
            last_power: None,
        });
        combat.attackers.push(attack);
    }
    st.combat = Some(combat);
    remember_attack_types(st, player, start);
    if let Some(combat) = &st.combat
        && start < combat.declared.len()
        && st.needs_attack_power_history()
    {
        // CR 508.1m, 508.4. Include bonuses for attacking and
        // exclude creatures put onto the battlefield attacking.
        let total = crate::layers::nonnegative_total(
            combat.declared[start..]
                .iter()
                .filter_map(|attack| crate::layers::chars(st, attack.attacker).power),
        );
        st.turn.greatest_attack_power = st.turn.greatest_attack_power.max(total);
    }
    ActionResult::Done
}

pub(super) fn enter_combat(
    st: &mut GameState,
    battle: Option<ObjectId>,
    attacker: ObjectId,
    defender: PlayerId,
    planeswalker: Option<ObjectId>,
) -> ActionResult {
    // In the beginning of combat step (CR 506.2: the combat phase, so there is an
    // attacking player) the combat starts with this creature; the declaration of
    // attackers adds to it.
    let c = st.combat.get_or_insert_with(Default::default);
    if !c.attackers.iter().any(|a| a.attacker == attacker) {
        c.entered_attacking = true;
        c.attackers.push(crate::state::AttackInfo {
            battle,
            destination_left: false,
            attacker,
            defender,
            blocked: false,
            blockers: Vec::new(),
            planeswalker,
        });
        // "Attacking creatures you control get …": the layered view depends on combat.
        st.generation += 1;
        if let Some(battle) = battle {
            st.emit(Event::AttacksBattle {
                attacker,
                battle,
                protector: defender,
                entered: true,
            });
        } else {
            st.emit(Event::EnteredAttacking {
                attacker,
                defender,
                planeswalker,
            });
        }
    }
    ActionResult::Done
}

pub(super) fn record_combat_damage_types(
    st: &mut GameState,
    types: crate::state::CombatDamageTypes,
    names: Vec<(alloc::string::String, PlayerId)>,
) -> ActionResult {
    for (name, recipient) in names {
        st.named_combat_damage
            .entry(name)
            .or_default()
            .insert(recipient);
    }
    st.combat_damage_types_this_turn
        .merge(st.turn.active, types);
    ActionResult::Done
}

/// CR 508.1m, 508.4, 608.2i. Sample the complete declaration
/// after attackers have been marked. A later type change or a new
/// defender does not change which player was attacked.
fn remember_attack_types(st: &mut GameState, player: PlayerId, start: usize) {
    let Some(combat) = st.combat.as_ref() else {
        return;
    };
    let declared = &combat.declared[start..];
    if declared.is_empty()
        || !*st.tracks_attack_types.get_or_init(|| {
            st.catalog.defs.iter().any(|d| {
                d.abilities.iter().chain(&d.granted).any(|a| {
                    let AbilityDef::Triggered { when, .. } = a else {
                        return false;
                    };
                    when.events().iter().any(|event| {
                        matches!(
                            event,
                            card_model::Trigger::PlayerLoses(card_model::LosingPlayer::AttackedBy(
                                _
                            ))
                        )
                    })
                })
            })
        })
    {
        return;
    }
    let board = crate::layers::view(st);
    let history = &mut st.players[player.index()].attacked_with_types;
    for attack in declared.iter().filter(|a| a.attacks_player()) {
        let Some(c) = board.get(&attack.attacker) else {
            continue;
        };
        let types = history
            .entry(attack.defender)
            .or_insert_with(|| Some(Default::default()));
        if c.all_creature_types {
            *types = None;
        } else if let Some(kinds) = types {
            kinds.extend(
                c.subtypes
                    .iter()
                    .filter_map(|s| card_model::CreatureType::named(s)),
            );
        }
    }
}

/// CR 608.2i, 702.173a, 903.3. Collect creature types and return
/// the controller who qualifies for freerunning, if any.
pub(crate) fn sample_combat_source(
    st: &GameState,
    source: ObjectId,
    lki: Option<&crate::layers::Characteristics>,
    types: &mut crate::state::CombatDamageTypes,
    names: &mut Vec<(alloc::string::String, PlayerId)>,
    recipient: PlayerId,
) -> Option<PlayerId> {
    let live = st
        .still_there(source)
        .then(|| crate::layers::chars(st, source));
    let c = live.as_ref().or(lki)?;
    if c.is(card_model::CardType::Creature)
        && c.supertypes.contains(&card_model::Supertype::Legendary)
    {
        types.legendary_recipients.insert(recipient);
    }
    if c.is(card_model::CardType::Creature) && st.named_combat_damage.contains_key(&c.name) {
        names.push((c.name.clone(), recipient));
    }
    let kinds = c
        .subtypes
        .iter()
        .filter_map(|s| card_model::CreatureType::named(s));
    if st.catalog.watches_combat_sources() && c.is(card_model::CardType::Creature) {
        types.record_source(
            recipient,
            source,
            (!c.all_creature_types).then(|| kinds.clone().collect()),
        );
    }
    types.record(st.turn.active, c.controller, c.all_creature_types, kinds);
    (c.is(card_model::CardType::Creature) && (c.has_subtype("Assassin") || st.is_commander(source)))
        .then_some(c.controller)
}

/// CR 509.4. Check the whole batch before adding any blocking pairs.
/// Evasion and other declaration restrictions do not apply here.
pub(super) fn enter_blocking(st: &mut GameState, mut pairs: Vec<(ObjectId, ObjectId)>) {
    let Some(combat) = &st.combat else {
        return;
    };
    pairs.retain(|&(blocker, attacker)| {
        let c = crate::layers::chars(st, blocker);
        c.is(card_model::CardType::Creature)
            && combat
                .attackers
                .iter()
                .any(|a| a.attacker == attacker && a.defender == c.controller)
    });
    if pairs.is_empty() {
        return;
    }
    let mut newly_blocked = Vec::new();
    for &(blocker, attacker) in &pairs {
        let attack = st
            .combat
            .as_mut()
            .unwrap()
            .attackers
            .iter_mut()
            .find(|a| a.attacker == attacker)
            .expect("attacker in combat");
        if !attack.blocked {
            newly_blocked.push(attacker);
        }
        attack.blocked = true;
        attack.blockers.push(blocker);
        st.emit(Event::EnteredBlocking { blocker, attacker });
    }
    crate::triggers::detect_entered_blockers(st, &pairs, &newly_blocked);
}

/// CR 509.1g–i, 802.4. Each defending player's action is complete before
/// the next player's choices and potential mana abilities.
pub(super) fn perform_blocks(
    st: &mut GameState,
    defender: Option<PlayerId>,
    blocks: &[(ObjectId, ObjectId)],
) {
    let combat = st.combat.as_mut().expect("combat");
    for &(blocker, attacker) in blocks {
        let a = combat
            .attackers
            .iter_mut()
            .find(|a| a.attacker == attacker)
            .expect("blocked attacker in combat");
        a.blocked = true;
        a.blockers.push(blocker);
        st.players[a.defender.0 as usize]
            .blockers_declared_this_turn
            .insert(blocker);
    }
    for &(blocker, attacker) in blocks {
        st.emit(Event::BlockerDeclared { blocker, attacker });
    }
    crate::triggers::detect_blocks(st, defender, blocks);
}
