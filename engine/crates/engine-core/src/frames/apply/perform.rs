//! CR 603.2g. Observe, perform and report a simultaneous batch.

use super::*;

mod arrivals;
mod damage;
mod movement;

use arrivals::Arrivals;
use damage::Damage;
use movement::ZoneChanges;

/// Perform fully modified events simultaneously, then detect triggers (CR 603.2g).
/// Returns the events the performed ones cause that replacement effects would modify:
/// life gained through lifelink when an effect modifies life gain (CR 120.4c: the damage's
/// results are processed as modified by replacement effects). They happen next, as a batch
/// of their own (D-073); without such an effect lifelink's life is gained here.
pub(crate) fn perform(
    st: &mut GameState,
    events: Vec<Proposed>,
    damage_losses: &[u32],
    exile_links: &[(ObjectId, ObjectId, card_model::AbilityId)],
    entries: EntryDecisions<'_>,
    copy_restores: &mut BTreeMap<u32, Option<alloc::boxed::Box<crate::copy::Copiable>>>,
    entered_attacking: &mut Vec<(ObjectId, Vec<PlayerId>, DefenderLimit)>,
) -> Vec<Proposed> {
    let mut caused = Vec::new();

    let mut moves = ZoneChanges::new(st, exile_links);
    // CR 120.10. Capture the threshold before any simultaneous
    // changes to damage marks, toughness, loyalty or defense.
    let mut excess_controllers = Vec::new();
    let excess = ExcessFor::All.amounts(st, &events, |p| excess_controllers.push(p));
    let mut placements = crate::triggers::CounterPlacements::default();
    // CR 704.8 / 603.10a: last known information for everything leaving the battlefield,
    // captured before any of the batch happens.
    let mut lki: BTreeMap<ObjectId, Lki> = BTreeMap::new();
    let mut sacrifices = Vec::new();
    let mut noncombat = Vec::new();
    let mut freerunning = Vec::new();
    let mut losing = Vec::new();
    let mut permanent_dealers = Vec::new();
    let mut combat_types = crate::state::CombatDamageTypes::default();
    let mut combat_names = Vec::new();
    for ev in &events {
        if let Proposed::LoseGame { player, .. } = ev
            && st.in_game(*player)
            && !losing.contains(player)
        {
            losing.push(*player);
        }
        if let Proposed::Damage {
            source,
            source_lki,
            target: DamageTarget::Object(id),
            amount,
            ..
        } = ev
            && *amount > 0
            && let Some(hit) =
                crate::actions::permanent_hit(st, *source, source_lki.as_deref(), *id, *amount)
        {
            permanent_dealers.push(hit);
        }
        // CR 120.4, 608.2h. Sample before any of this batch
        // changes characteristics. A spell or permanent may have
        // already gone by the time its ability deals the damage.
        if let Proposed::Damage {
            source,
            source_lki,
            combat: false,
            amount,
            ..
        } = ev
            && *amount > 0
        {
            let live = st.still_there(*source).then(|| chars(st, *source));
            if let Some(c) = live.as_ref().or(source_lki.as_deref())
                && !c.colors.is_empty()
            {
                noncombat.push((c.controller, c.colors.clone(), *amount));
            }
        }
        if let Proposed::Damage {
            source,
            source_lki,
            combat: true,
            target: DamageTarget::Player(recipient),
            amount: 1..,
            ..
        } = ev
            && let Some(player) = crate::actions::sample_combat_source(
                st,
                *source,
                source_lki.as_deref(),
                &mut combat_types,
                &mut combat_names,
                *recipient,
            )
            && !freerunning.contains(&player)
        {
            freerunning.push(player);
        }
        if let Proposed::Move { object, cause, .. } = ev
            && st
                .objects
                .get(object)
                .is_some_and(|o| o.zone == Zone::Battlefield)
        {
            if matches!(cause, MoveCause::Sacrifice | MoveCause::Exploit { .. })
                && !sacrifices.iter().any(|(id, _)| id == object)
            {
                sacrifices.push((*object, *cause));
            }
            lki.insert(*object, snapshot(st, *object));
        }
    }
    // D-1186. Look back before any simultaneous departures, even
    // if the permanent that prevents death triggers is leaving too.
    let suppress_deaths = events.iter().any(|ev| {
        matches!(ev,
        Proposed::Move { object, to: Zone::Graveyard, .. }
            if lki.get(object).is_some_and(|l| l.chars.is(card_model::CardType::Creature)))
    }) && crate::triggers::suppress_creature_deaths(st);
    // CR 603.10c. Replacements are complete. One occurrence
    // even when both ends leave in the same event.
    if !lki.is_empty() {
        crate::triggers::detect_unattached(st, |id, host| {
            lki.contains_key(&id) || lki.contains_key(&host)
        });
    }
    let sacrifice_triggers = crate::triggers::before_sacrifices(st, &sacrifices, &lki);
    let loss_triggers = crate::triggers::before_losses(st, &losing);
    // CR 603.10a (D-112): a card leaving a graveyard is seen by "leaves your graveyard" as it
    // last was there. (Not last known information of a permanent: kept apart from `lki`.)
    let mut graveyard_lki: BTreeMap<ObjectId, Lki> = BTreeMap::new();
    for ev in &events {
        if let Proposed::Move { object, .. } = ev
            && st
                .objects
                .get(object)
                .is_some_and(|o| o.zone == Zone::Graveyard)
        {
            graveyard_lki.insert(*object, snapshot(st, *object));
        }
    }
    // CR 603.10a. A surviving permanent may lose a granted
    // multiplier when another object leaves in this batch.
    let before = (!lki.is_empty() || !graveyard_lki.is_empty()).then(|| crate::layers::view(st));
    // CR 608.2h, 113.7a, 603.3: what refers to each of them sees it as it last was (the
    // subject of abilities on the stack, their source, pending and delayed abilities of it).
    for (id, l) in &lki {
        crate::actions::remember_departing_attack(st, *id);
        crate::actions::remember_as_it_was(st, *id, &l.chars);
    }
    for (id, l) in &graveyard_lki {
        crate::actions::remember_graveyard_types(st, *id, Some(&l.chars));
    }

    let mut arrivals = Arrivals::new(entries, copy_restores, entered_attacking);
    let mark = st.out.len();
    // D-151: first gain/loss of life is a fact about each player before this
    // batch. Snapshot the two flags, independent of the eventual amounts.
    let life_before: Vec<_> = if events.iter().any(|e| {
        matches!(
            e,
            Proposed::Damage { .. }
                | Proposed::GainLife { .. }
                | Proposed::LoseLife { .. }
                | Proposed::PayLife { .. }
                | Proposed::DamageLifeLoss { .. }
        )
    }) {
        st.players
            .iter()
            .map(|p| (p.life_gained_this_turn > 0, p.life_lost_this_turn > 0))
            .collect()
    } else {
        Vec::new()
    };
    let mut life = crate::triggers::LifeBatch {
        before: life_before,
        payments: Vec::new(),
    };
    let mut lost = Vec::new();
    // CR 122.1c: the shield counters on a permanent are one effect; what it replaced in one
    // batch (simultaneous damage from several sources) uses one counter.
    let mut shielded: Vec<ObjectId> = Vec::new();

    let mut damage = Damage::new(st, &events, damage_losses);
    let mut extra_turns = Vec::new();
    for (i, ev) in events.into_iter().enumerate() {
        match ev {
            ev @ Proposed::Move { .. } => moves.move_object(st, i, ev, &lki, &mut arrivals),
            ev @ Proposed::Damage { .. } => damage.deal(st, i, ev, &lki, &mut caused),
            Proposed::StakedFlip {
                k, stake, doublers, ..
            } => {
                let Some(Frame::Resolve(parent)) = st.frames.last_mut() else {
                    unreachable!("staked flip without a resolving instruction")
                };
                parent.work.push(crate::frames::resolve::Work::StakedFlip {
                    k,
                    stake,
                    doublers,
                    coins: Vec::new(),
                });
            }
            Proposed::FlipUntilStop {
                k,
                player,
                rewards,
                doublers,
            } => {
                let Some(Frame::Resolve(parent)) = st.frames.last_mut() else {
                    unreachable!("coin streak without a resolving instruction")
                };
                parent
                    .work
                    .push(crate::frames::resolve::Work::FlipUntilStop {
                        k,
                        player,
                        rewards,
                        wins: 0,
                        doublers,
                        coins: Vec::new(),
                    });
            }
            Proposed::FlipForDestruction {
                player,
                objects,
                doublers,
            } => {
                let Some(Frame::Resolve(parent)) = st.frames.last_mut() else {
                    unreachable!("coins without their resolving instruction")
                };
                parent
                    .work
                    .push(crate::frames::resolve::Work::FlipForDestruction {
                        player,
                        doublers,
                        faces: objects.into_iter().map(|id| (id, None)).collect(),
                    });
            }
            Proposed::FlipCoins {
                k,
                player,
                count,
                no_call,
                won_or_heads,
                lost_or_tails,
                doublers,
            } => {
                let Some(Frame::Resolve(parent)) = st.frames.last_mut() else {
                    unreachable!("coins without their resolving instruction")
                };
                parent.work.push(crate::frames::resolve::Work::FlipCoin {
                    k,
                    player,
                    count,
                    no_call,
                    won_or_heads,
                    lost_or_tails,
                    flipped: 0,
                    wins: 0,
                    doublers,
                    coins: Vec::new(),
                });
            }
            Proposed::RollDice { k, roll, extra, .. } => {
                // D-1150. Only the count changes in replacements. Finish
                // the table and its continuation in the parent ability.
                let Some(Frame::Resolve(parent)) = st.frames.last_mut() else {
                    unreachable!("dice without their resolving instruction")
                };
                parent.work.push(crate::frames::resolve::Work::RollDice {
                    k,
                    roll,
                    extra,
                    faces: Vec::new(),
                });
            }
            Proposed::GrantExtraTurn { player } => extra_turns.push(player),
            Proposed::Mill { .. } => unreachable!("expanded before moving the top cards"),
            Proposed::LoseMana {
                player,
                keep,
                convert,
            } => {
                execute(
                    st,
                    GameAction::EmptyManaPool {
                        player,
                        keep,
                        convert,
                    },
                );
            }
            Proposed::Proliferate { .. } => unreachable!("expanded before committing counters"),
            // The waiting step driver begins the step if it wasn't skipped.
            Proposed::UntapStep { .. }
            | Proposed::UpkeepStep { .. }
            | Proposed::ExtraTurn { .. }
            | Proposed::DrawStep { .. }
            | Proposed::Phase { .. } => {}
            Proposed::ProduceMana {
                player,
                recipient,
                source,
                source_lki,
                units,
                carried,
                chosen,
                factor,
                ..
            } => {
                let amount = (units.len() as u32).saturating_mul(factor);
                let origin = crate::mana::ManaOrigin::at(st, source, source_lki.as_deref());
                for mana in units {
                    crate::frames::mana::add_made(
                        st,
                        recipient.unwrap_or(player),
                        carried,
                        chosen,
                        (source, origin),
                        mana,
                        factor,
                    );
                }
                if amount > 0 {
                    crate::triggers::tapped_for_mana(st, source, player, source_lki.as_deref());
                }
                // D-2035. A further instruction of the same ability
                // must finish before the ability itself has resolved.
                let deferred = if let Some(Frame::Resolve(parent)) = st.frames.last_mut() {
                    parent.set_production(source, amount)
                } else {
                    false
                };
                if !deferred {
                    crate::triggers::mana_resolved(st, source, amount);
                }
            }
            Proposed::DrawCards { .. } => unreachable!("expanded to individual draws"),
            Proposed::Draw { player } => {
                execute(st, GameAction::Draw { player });
            }
            Proposed::Investigated { player } => {
                if st.in_game(player) {
                    execute(st, GameAction::NoteInvestigation { player });
                }
            }
            // (Made into `TokenEnters` events before it is ready.)
            Proposed::CreateTokens { .. } => {}

            ev @ Proposed::TokenEnters { .. } => arrivals.create_token(st, i, ev),
            Proposed::PutCounters {
                object,
                kind,
                count,
                by,
                ..
            } => {
                if let Some(o) = st
                    .objects
                    .get(&object)
                    .filter(|o| matches!(o.zone, Zone::Battlefield | Zone::Exile))
                {
                    // D-997. A suspended card isn't a permanent.
                    if count > 0 && o.zone == Zone::Battlefield {
                        placements.objects.push(CounterPlacement {
                            object,
                            kind,
                            by,
                            count,
                            previous: o.counters_of(kind),
                            first: !st.counters_placed_this_turn.contains(&(object, kind)),
                            // D-994. The batch ORs these flags per recipient.
                            first_any: !st.received_counter_this_turn(object),
                        });
                    }
                    execute(
                        st,
                        GameAction::PutCounters {
                            object,
                            kind,
                            n: count,
                        },
                    );
                }
            }
            Proposed::GainLife { player, amount } => {
                execute(st, GameAction::GainLife { player, amount });
            }
            Proposed::PayLife {
                player,
                price,
                amount,
            } => {
                life.payments.push((player, price));
                execute(st, GameAction::LoseLife { player, amount });
            }
            Proposed::LoseLife { player, amount }
            | Proposed::DamageLifeLoss { player, amount, .. } => {
                execute(st, GameAction::LoseLife { player, amount });
            }
            Proposed::SetBaseStat {
                object,
                controller,
                card,
                stat,
                value,
            } => {
                execute(
                    st,
                    GameAction::AddContinuous {
                        source: object,
                        controller,
                        affected: alloc::vec![object],
                        effects: alloc::vec![card_model::ContinuousEffect::SetBaseStat {
                            stat,
                            value
                        }],
                        until_end_of_turn: false,
                        card,
                    },
                );
            }
            Proposed::IncreaseSpeed { player } => {
                execute(st, GameAction::IncreaseSpeed { player });
            }
            Proposed::BecomeMonarch { player } => {
                execute(st, GameAction::BecomeMonarch { player });
            }
            Proposed::LoseGame { player, reason } => {
                if st.in_game(player) {
                    execute(st, GameAction::LoseGame { player, reason });
                    lost.push(player);
                }
            }
            Proposed::RemovePlayerCounters { player, kind, n } => {
                if st.in_game(player) {
                    execute(st, GameAction::RemovePlayerCounters { player, kind, n });
                }
            }
            Proposed::RemoveCounters { object, kind, n } => {
                if st.objects.contains_key(&object) {
                    execute(st, GameAction::RemoveCounters { object, kind, n });
                }
            }
            Proposed::CeaseToExist { object } => {
                if st.objects.contains_key(&object) {
                    execute(st, GameAction::CeaseToExist { object });
                }
            }
            Proposed::UmbraArmor { object, .. } => {
                if st
                    .objects
                    .get(&object)
                    .is_some_and(|o| o.zone == Zone::Battlefield && o.damage_marked > 0)
                {
                    execute(st, GameAction::RemoveDamage { object });
                }
            }
            Proposed::Regenerate { object } => {
                if st
                    .objects
                    .get(&object)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
                {
                    execute(st, GameAction::Regenerate { object });
                }
            }
            Proposed::ShieldCounterUsed { object, instead_of } => {
                if st
                    .objects
                    .get(&object)
                    .is_some_and(|o| o.zone == Zone::Battlefield)
                {
                    if !shielded.contains(&object) {
                        shielded.push(object);
                        execute(
                            st,
                            GameAction::RemoveCounters {
                                object,
                                kind: CounterKind::SHIELD,
                                n: 1,
                            },
                        );
                    }
                    if let Some(instead_of) = instead_of {
                        st.emit(Event::CounterInstead {
                            object,
                            kind: CounterKind::SHIELD,
                            instead_of,
                        });
                    }
                }
            }
            Proposed::PlayerCounters {
                player,
                kind,
                count,
                by,
            } => {
                if st.in_game(player) {
                    if count > 0
                        && let Some(by) = by
                    {
                        let n = placements.players.entry((by, player)).or_default();
                        *n = n.saturating_add(count);
                    }
                    execute(
                        st,
                        GameAction::PutPlayerCounters {
                            player,
                            kind,
                            n: count,
                        },
                    );
                }
            }
        }
    }

    // CR 500.7. Insert simultaneous turns in APNAP order.
    // Multiple permanents can each supply a turn to the same seat.
    if !extra_turns.is_empty() {
        for player in st.apnap_order() {
            for _ in extra_turns.iter().filter(|&&p| p == player) {
                execute(
                    st,
                    GameAction::GrantExtraTurns(crate::turn::ExtraTurns {
                        player,
                        count: 1,
                        special: None,
                    }),
                );
            }
        }
    }

    let Arrivals {
        entries,
        prepare,
        copy_triggers,
        entering_blockers,
        entry_choices,
        ..
    } = arrivals;
    let Damage { hits, dealers, .. } = damage;
    let ZoneChanges {
        destroyed_by,
        airbender,
        revealed_discards,
        discard_shuffles,
        milled,
        connive_counters,
        departed_auras,
        madness_triggers,
        opponent_discards,
        ..
    } = moves;
    // CR 702.16p. Finish all simultaneous attachments first.
    crate::protection::sync_attachments(st);
    for (player, order) in entries.discard_order {
        let top = order
            .iter()
            .filter_map(|&instance| {
                st.zones.libraries[player.index()]
                    .iter()
                    .copied()
                    .find(|&id| st.object(id).card_instance == instance)
            })
            .collect();
        execute(
            st,
            GameAction::ArrangeLibrary {
                player: *player,
                top,
                bottom: Vec::new(),
                random_bottom: false,
            },
        );
    }
    for player in discard_shuffles {
        execute(st, GameAction::Shuffle { player });
    }
    // Use the controller after the entire batch of entries, before
    // checking intervening conditions on their triggers (CR 723.3c).
    for object in prepare {
        execute(st, GameAction::Prepare { object });
    }
    if !hits.is_empty() {
        execute(st, GameAction::RecordDamage(hits));
        if !permanent_dealers.is_empty() {
            execute(st, GameAction::RecordDamageDealers(permanent_dealers));
        }
        for player in excess_controllers {
            execute(st, GameAction::RecordPermanentExcess(player));
        }
        if !combat_types.is_empty() || !combat_names.is_empty() {
            execute(
                st,
                GameAction::RecordCombatDamageTypes(combat_types, combat_names),
            );
        }
        for player in freerunning {
            execute(st, GameAction::EnableFreerunning(player));
        }
        if !noncombat.is_empty() {
            execute(st, GameAction::RecordNoncombatDamage(noncombat));
        }
    }
    if !lost.is_empty() {
        if !loss_triggers.is_empty() && st.players_in_game() > 1 {
            crate::triggers::after_losses(st, loss_triggers);
        }
        crate::sba::settle_losses(st, lost, entries.sticker_recipients);
    }
    // CR 702.145c–g. All simultaneous entrants are present before
    // determining whether the game has its first designation.
    crate::day_night::sync(st);
    crate::ascend::sync(st);
    if !entering_blockers.is_empty() {
        execute(
            st,
            GameAction::EnterBlocking {
                pairs: entering_blockers,
            },
        );
    }
    let performed: Vec<Event> = st.out[mark..].to_vec();
    if !st.is_over() {
        // CR 701.9c. Keep the actual arrival and any disclosure from
        // the discard replacement, before this batch is forgotten.
        if let Some(Frame::Resolve(parent)) = st.frames.last_mut()
            && let Some(crate::frames::resolve::Work::DrawForDiscarders { discarded, .. }) =
                parent.work.last_mut()
        {
            for event in &performed {
                if let Event::Discarded { player, card } = event {
                    discarded.push((*player, *card, revealed_discards.contains(card)));
                }
            }
        }
        detect_events(
            st,
            &performed,
            &Departures {
                before,
                battlefield: lki,
                suppress_deaths,
                graveyard: graveyard_lki,
                dealers,
                excess,
                revealed_discards,
                destroyed_by,
            },
            sacrifice_triggers,
            &life,
            placements,
            &entry_choices,
        );
        // CR 701.65b. One airbend per group that reached exile.
        // An airbent watcher has already left the battlefield.
        if let Some(player) = airbender {
            crate::actions::bend(st, player, crate::turn::Bend::Air);
        }
        // D-1879. Use the new permanent and the original model's
        // identity. Other entrants in the batch are now visible.
        for (source, link) in copy_triggers {
            let trigger = crate::triggers::PendingTrigger {
                controller: link.controller,
                source,
                source_card: st.face_card(source),
                ability: link.trigger,
                source_lki: Some(chars(st, source)),
                subject: None,
                subject_lki: None,
                facts: Default::default(),
                remembered: alloc::vec![link.original],
                token_group: Vec::new(),
            };
            crate::triggers::queue_reflexive(st, trigger);
        }
        crate::triggers::detect_milled(st, &milled);
        for (card, by) in opponent_discards {
            crate::triggers::detect_opposing_discard(st, card, by);
        }
        for (card, trigger) in madness_triggers {
            crate::triggers::queue_card_trigger(st, card, trigger);
        }
        // CR 701.50d. One placement after the simultaneous discard,
        // subject to its own replacements before the action completes.
        for ((object, by), count) in connive_counters {
            if st
                .objects
                .get(&object)
                .is_some_and(|o| o.zone == Zone::Battlefield)
            {
                caused.push(Proposed::PutCounters {
                    by: Some(by),
                    from_effect: true,
                    object,
                    kind: CounterKind::PlusOne,
                    count,
                });
            }
        }
        // The host trigger may have just been detected, or may still be
        // pending from an earlier batch in this resolution.
        for (source, host, card) in departed_auras {
            execute(st, GameAction::RecordDepartedAura { source, host, card });
        }
    }
    caused
}
