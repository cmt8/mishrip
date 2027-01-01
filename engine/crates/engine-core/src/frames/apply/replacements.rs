//! CR 614–616. Choose and apply replacements until the entire batch is ready.

use super::*;

impl ApplyFrame {
    /// The other zone changes in the same batch still have their old
    /// IDs. Neither pending nor already prepared events have moved yet.
    pub(super) fn moving_ids(&self) -> Vec<ObjectId> {
        self.queue
            .iter()
            .map(|p| &p.event)
            .chain(self.ready.iter())
            .filter_map(|event| match event {
                Proposed::Move { object, .. } => Some(*object),
                _ => None,
            })
            .collect()
    }

    /// Apply `key` to one event (CR 614.5: record it so it can't apply again).
    pub(super) fn apply_at(&mut self, st: &mut GameState, key: RepKey, index: usize) {
        let mut p = self.queue.remove(index);
        if matches!(p.event, Proposed::Draw { .. }) {
            // CR 121.6c. Not even a replacement producing more draws
            // can pass this action on. Declining a replacement keeps it.
            self.reveal_draw_for_attacker = false;
            self.draw_for_room = false;
        }
        // CR 704.7 (2026-11-06): the world and legend rules can send the
        // same permanent to the graveyard together. A replacement that would
        // cover several such moves applies once to them all. Regeneration covers
        // destruction alone, leaving any other required move in place.
        let graveyard_sba = |event: &Proposed| match event {
            Proposed::Move {
                object,
                to: Zone::Graveyard,
                cause: MoveCause::Rule | MoveCause::DestroyByRule | MoveCause::UnattachedAura,
                ..
            } => Some(*object),
            _ => None,
        };
        if let Some(id) = graveyard_sba(&p.event) {
            // Only simultaneous damage can select an event out of order.
            debug_assert_eq!(index, 0);
            self.queue.retain(|other| {
                graveyard_sba(&other.event) != Some(id) || !applicable(st, other).contains(&key)
            });
        }
        p.applied.push(key);
        if let RepKey::Lasting { id, .. } = key
            && matches!(
                crate::replacement::copy_replacement(st, key),
                Some(card_model::ReplaceWith::EntersAsRememberedCopy)
            )
        {
            let used = self.entry_copies.get_or_insert_default();
            if !used.contains(&id) {
                *used = used.iter().copied().chain(core::iter::once(id)).collect();
            }
            self.copy_counters = None;
            self.copy_restores.remove(&(self.ready.len() as u32));
            self.timed_entry_copies
                .retain(|x| x.place as usize != self.ready.len());
        }
        // CR 704.7. The loss is already a single event per player.
        // Keep both parts in the batch, with their own replacements.
        if let Proposed::LoseGame { player, .. } = p.event
            && let RepKey::Static {
                source, ability, ..
            } = key
            && let card_model::AbilityDef::Replacement {
                replaces: card_model::Replaces::YourGameLoss,
                with: card_model::ReplaceWith::ExileAndSetLife(total),
            } = st.catalog.ability(ability)
        {
            let life = total.map_or(st.config.starting_life, |n| {
                i32::try_from(n).unwrap_or(i32::MAX)
            });
            st.emit(Event::Replaced { source });
            self.loss_exiles.push(source);
            let exile = Proposed::moving(source, Zone::Exile, MoveCause::Rule);
            let events = core::iter::once(exile).chain(Proposed::set_life(st, player, life));
            self.queue.splice(
                index..index,
                events.map(|event| Pending {
                    event,
                    applied: p.applied.clone(),
                }),
            );
            return;
        }
        if let Proposed::Draw { player }
        | Proposed::DrawCards {
            player,
            previous: None,
            ..
        } = p.event
            && let RepKey::Static {
                source, ability, ..
            } = key
            && let card_model::AbilityDef::Replacement {
                replaces: card_model::Replaces::DrawWithSmallHand(_),
                with: card_model::ReplaceWith::DrawOneMore,
            } = st.catalog.ability(ability)
        {
            // CR 121.2a, 614.5. Keep this as one instruction with
            // the same replacement history until its count is final.
            let count = match p.event {
                Proposed::DrawCards { count, .. } => count.plus_one(),
                _ => crate::events::DrawCount::Fixed(2),
            };
            st.emit(Event::Replaced { source });
            p.event = Proposed::DrawCards {
                player,
                count,
                previous: None,
            };
            self.queue.insert(index, p);
            return;
        }
        if let Proposed::DrawCards { player, .. } = p.event
            && let RepKey::Static {
                source, ability, ..
            } = key
            && let card_model::AbilityDef::Replacement {
                replaces: card_model::Replaces::OpponentDrawsMultiple,
                with: card_model::ReplaceWith::DrawTogether,
            } = st.catalog.ability(ability)
        {
            // CR 121.2c, 614.5. Both branches inherit this effect.
            let you = controller_of(st, source);
            st.emit(Event::Replaced { source });
            let draws = st
                .apnap_order()
                .into_iter()
                .filter(|id| *id == player || *id == you);
            self.queue.splice(
                index..index,
                draws.map(|player| Pending {
                    event: Proposed::Draw { player },
                    applied: p.applied.clone(),
                }),
            );
            return;
        }
        if let Proposed::Draw { .. } = p.event
            && let RepKey::Static {
                source, ability, ..
            } = key
            && let card_model::AbilityDef::Replacement {
                replaces: card_model::Replaces::Draw(_),
                with,
            } = st.catalog.ability(ability)
        {
            // CR 121.6a-b, 614.5. Each new draw is a separate event
            // inheriting the effects applied to the original draw.
            // Resolve them before continuing the original instruction.
            let with = with.clone();
            let player = controller_of(st, source);
            st.emit(Event::Replaced { source });
            match with {
                card_model::ReplaceWith::DrawForYou(count) => {
                    if let Some(event) = Proposed::draws(player, u32::from(count)) {
                        p.event = event;
                        self.queue.insert(index, p);
                    }
                }
                card_model::ReplaceWith::WinGame => {
                    execute(st, GameAction::WinGame { player });
                    // CR 614.6. A prohibited win still replaced
                    // this draw. Process any remaining draws.
                    if st.result.is_some() {
                        self.queue.clear();
                    }
                }
                _ => unreachable!("not a draw replacement"),
            }
            return;
        }
        // CR 122.1c, 615.12a. Order the counter removal as usual,
        // once for simultaneous hits, without stopping the damage.
        if let RepKey::ShieldCounter { object } = key
            && unpreventable(st, &p.event)
        {
            self.ready.push(Proposed::ShieldCounterUsed {
                object,
                instead_of: None,
            });
            self.queue.insert(index, p);
            return;
        }
        self.record_prevention(st, key, &p.event);
        let damage = matches!(p.event, Proposed::Damage { .. });
        let mark = st.out.len();
        let changed = apply(st, key, p.event);
        if damage {
            self.count_prevented(&st.out[mark..]);
        }
        if let Some(event) = changed {
            if let Proposed::Move {
                object,
                to: Zone::Exile,
                ..
            } = &event
                && let RepKey::Lasting { id, index } = key
                && let Some(e) = st.lasting.iter().find(|e| e.id == id)
                && let Some(&ability) = e.abilities.get(usize::from(index))
                && let card_model::AbilityDef::Replacement { with, .. } =
                    st.catalog.ability(ability)
            {
                match with {
                    card_model::ReplaceWith::ExileUntilEndStep { .. } => {
                        self.exile_links.push((*object, e.source, ability));
                    }
                    // CR 616.1, 607.2a. Only a replacement that won
                    // this event can link the card to its printed trigger.
                    card_model::ReplaceWith::LinkedExile => {
                        let trigger = st
                            .catalog
                            .get(ability.card)
                            .abilities
                            .iter()
                            .position(|a| a.spell_resolution_rule() == Some(ability.index))
                            .expect("validated spell exile trigger");
                        self.exile_links.push((
                            *object,
                            e.source,
                            card_model::AbilityId::printed(ability.card, trigger as u16),
                        ));
                    }
                    _ => {}
                }
            }
            // D-1691. The new creation shares this batch with the
            // modified move. Capture its controller before departures.
            // It is a new event for replacement purposes (CR 614.16).
            if matches!(
                event,
                Proposed::Move {
                    to: Zone::Exile,
                    ..
                }
            ) && let RepKey::Static {
                source, ability, ..
            } = key
                && let card_model::AbilityDef::Replacement {
                    with: card_model::ReplaceWith::ExileAndCreateToken(name),
                    ..
                } = st.catalog.ability(ability)
            {
                let token = st.catalog.find(name).expect("validated by card-db");
                self.queue.insert(
                    index,
                    Pending {
                        event: crate::frames::resolve::ResolveFrame::tokens(
                            token,
                            controller_of(st, source),
                            1,
                            false,
                            false,
                        ),
                        applied: Vec::new(),
                    },
                );
            }
            // CR 109.5, 614.6. Capture the controller before
            // the first departure of this batch. A skip applies
            // to the beginning of a turn, never to this grant.
            if let RepKey::Static {
                source, ability, ..
            } = key
                && matches!(
                    st.catalog.ability(ability),
                    card_model::AbilityDef::Replacement {
                        with: card_model::ReplaceWith::ExileAndTakeExtraTurn,
                        ..
                    }
                )
            {
                self.ready.push(Proposed::GrantExtraTurn {
                    player: controller_of(st, source),
                });
            }
            if let Proposed::Move {
                object, to, meld, ..
            } = &event
                && (*to == Zone::Exile
                    || matches!(meld, Some(crate::meld::MeldMove::CardsExiled { .. })))
                && let RepKey::Static {
                    source, ability, ..
                } = key
                && let card_model::AbilityDef::Replacement { with, .. } =
                    st.catalog.ability(ability)
                && matches!(
                    with,
                    card_model::ReplaceWith::LinkedExile
                        | card_model::ReplaceWith::ExileThenTrigger { .. }
                        | card_model::ReplaceWith::LinkedExileGainLife(_)
                )
            {
                self.exile_links.push((*object, source, ability));
                if let card_model::ReplaceWith::LinkedExileGainLife(amount) = with {
                    // CR 614.6. This gain is part of the modified event
                    // and can itself be replaced before the batch lands.
                    self.queue.insert(
                        index,
                        Pending {
                            event: Proposed::GainLife {
                                player: controller_of(st, source),
                                amount: *amount,
                            },
                            applied: Vec::new(),
                        },
                    );
                }
            }
            if let Proposed::UmbraArmor { aura, .. } = event {
                // CR 702.89a. Leave the heal in this simultaneous
                // batch. The new destruction can itself be replaced
                // unless the Aura is indestructible (CR 614.17c).
                self.ready.push(event);
                if !crate::layers::chars(st, aura).has(card_model::Keyword::Indestructible) {
                    self.queue.insert(
                        index,
                        Pending {
                            event: Proposed::moving(aura, Zone::Graveyard, MoveCause::Destroy),
                            applied: p.applied,
                        },
                    );
                }
                return;
            }
            if damage && matches!(event, Proposed::PutCounters { .. } | Proposed::Mill { .. }) {
                // CR 120.4b, 510.2. A per-recipient conversion covering
                // multiple simultaneous sources produces one placement
                // or mill for that recipient. Let replacements of the
                // resulting event see its full amount, after all hits.
                for other in &mut self.queue {
                    if other.applied.as_slice() != [key] {
                        continue;
                    }
                    let (n, count) = match (&mut other.event, &event) {
                        (
                            Proposed::PutCounters {
                                object: id,
                                count: n,
                                ..
                            },
                            Proposed::PutCounters { object, count, .. },
                        ) if id == object => (n, *count),
                        (
                            Proposed::Mill {
                                player: id,
                                count: n,
                                ..
                            },
                            Proposed::Mill { player, count, .. },
                        ) if id == player => (n, *count),
                        _ => continue,
                    };
                    *n = n.saturating_add(count);
                    return;
                }
                self.queue.push(Pending {
                    event,
                    applied: alloc::vec![key],
                });
                return;
            }
            self.queue.insert(
                index,
                Pending {
                    event,
                    applied: p.applied,
                },
            );
        }
    }

    /// Apply `key` to the front event, unless it asks its controller something first
    /// (CR 614.12a): then the question to suspend on.
    pub(super) fn apply_or_ask(&mut self, st: &mut GameState, key: RepKey) -> Option<Flow> {
        if let Some(flow) = self.entry_roll(st, key) {
            return Some(flow);
        }
        if let Some(flow) = self.draw_instead(st, key, None) {
            return Some(flow);
        }
        if crate::replacement::riot_needs_haste(st, key, &self.queue[0].event) {
            let mut p = self.queue.remove(0);
            p.applied.push(key);
            let (event, caused) = apply_chosen(st, key, p.event, &OptionDesc::Decline);
            debug_assert!(caused.is_empty());
            p.event = event;
            self.queue.insert(0, p);
            return None;
        }
        // CR 614.13a: what moves in this batch can't be chosen for its cost.
        let moving = self.moving_ids();
        if let Some((player, kind, options)) = entry_choice(st, key, &self.queue[0].event, &moving)
        {
            self.choosing = Some(key);
            if let ChoiceKind::Choose {
                what: card_model::ChoiceOf::Number { min, max },
                ..
            } = kind
                && options.is_empty()
            {
                return Some(Flow::ask(
                    self.suspend(),
                    player,
                    kind,
                    Primitive::PickNumber { min, max },
                    Vec::new(),
                ));
            }
            if matches!(
                kind,
                ChoiceKind::Choose {
                    what: card_model::ChoiceOf::TwoPlayers,
                    ..
                }
            ) {
                return Some(Flow::ask(
                    self.suspend(),
                    player,
                    kind,
                    Primitive::PickN { min: 2, max: 2 },
                    options,
                ));
            }
            if let Some((_, batch)) = entry_batch(st, key) {
                let (min, max) = match batch {
                    EntryBatch::SacrificeLands(n) => (n as usize, n as usize),
                    _ => (0, options.len()),
                };
                return Some(Flow::ask(
                    self.suspend(),
                    player,
                    kind,
                    Primitive::PickN { min, max },
                    options,
                ));
            }
            return Some(Flow::ask_one(self.suspend(), player, kind, options));
        }
        let groups = crate::replacement::copy_groups(&self.queue);
        if groups > 1 {
            crate::replacement::replace_copy_groups(st, key, &mut self.queue[..groups]);
        } else {
            self.apply_at(st, key, 0);
        }
        None
    }

    /// CR 616.1. Re-evaluate the current event after every change.
    /// A pause always retains the rest of the queue.
    pub(super) fn replace_pending(
        &mut self,
        st: &mut GameState,
        mut shared: Option<Input>,
    ) -> Option<Flow> {
        while let Some(front) = self.queue.first() {
            // CR 121.2, 121.6b. Each draw sees the current hand,
            // graveyard, library and number of cards drawn this step.
            if matches!(
                front.event,
                Proposed::Draw { .. } | Proposed::DrawCards { .. }
            ) && !self.ready.is_empty()
            {
                debug_assert!(
                    self.ready
                        .iter()
                        .all(|event| matches!(event, Proposed::Draw { .. }))
                );
                let mut prior = Self::new(st, vec![]);
                prior.ready = core::mem::take(&mut self.ready);
                return Some(Flow::Continue(vec![self.suspend(), Frame::Apply(prior)]));
            }
            // CR 121.2b, 614.17c. A prohibited draw neither
            // consults ordinary replacements nor empties a library.
            if let Proposed::Draw { player } = front.event
                && crate::players::draw_allowance(st, player) == 0
            {
                self.queue.remove(0);
                continue;
            }
            // CR 614.17c. An impossible move offers no replacement,
            // choice of copy, counter placement or as-enters payment.
            if let Proposed::Move {
                object,
                to: Zone::Battlefield,
                ..
            } = front.event
                && crate::layers::entry_prohibited(st, object)
            {
                self.queue.remove(0);
                continue;
            }
            // CR 614.17. An impossible removal doesn't trigger
            // abilities or count toward an instruction's result.
            if let Proposed::RemoveCounters { object, kind, .. } = front.event
                && !crate::layers::can_remove_counters(st, object, kind)
            {
                self.queue.remove(0);
                continue;
            }
            // CR 614.17. Damage may itself have become counters,
            // so check here on every pass through the queue.
            if let Proposed::PutCounters { object, kind, .. } = front.event
                && !can_place_counter(st, object, kind)
            {
                self.queue.remove(0);
                continue;
            }
            let groups = crate::replacement::copy_groups(&self.queue);
            let apps =
                crate::replacement::applicable_with_copies(st, front, &self.queue[1..groups]);
            let copying = apps
                .iter()
                .any(|k| crate::replacement::copy_replacement(st, *k).is_some());
            if !copying && let Some(bonus) = self.copy_counters.take() {
                crate::replacement::finish_copy(st, &mut self.queue[0].event, *bonus);
                // The new counters may make more replacements applicable.
                continue;
            }
            if !copying
                && let blocked = crate::replacement::forbidden_entry_counters(st, &front.event)
                && !blocked.is_empty()
            {
                if let Proposed::Move { counters, .. } | Proposed::TokenEnters { counters, .. } =
                    &mut self.queue[0].event
                {
                    counters.retain(|(kind, _)| !blocked.contains(kind));
                }
                continue;
            }
            if let Proposed::Draw { player } = front.event {
                let mut options = dredge_options(st, player);
                if !options.is_empty() {
                    // CR 616.1. The drawing player chooses which effect
                    // applies first. Drawing normally is possible only
                    // in the absence of mandatory replacements.
                    if apps.is_empty() {
                        options.insert(0, OptionDesc::Decline);
                    } else {
                        options.extend(apps.iter().copied().map(replacement_option));
                    }
                    return Some(Flow::ask_one(
                        self.suspend(),
                        player,
                        ChoiceKind::ChooseReplacement,
                        options,
                    ));
                }
            }
            if let Proposed::Damage { target, .. } = front.event
                && apps.iter().any(|k| matches!(k, RepKey::Shield(_)))
                && let hits = self.hits(st, target)
                && hits.len() > 1
            {
                if let Some(ask) = self.shared_shield(st, target, &hits, shared.take()) {
                    return Some(ask);
                }
                continue;
            }
            if apps.is_empty()
                && let Proposed::DrawCards {
                    player,
                    count,
                    previous,
                } = front.event
            {
                // CR 121.2a–b. The enclosing event has been checked.
                // Prohibited draws do nothing, so no subsequent draw
                // of this player in the same instruction could differ.
                if crate::players::draw_allowance(st, player) == 0 {
                    self.queue.remove(0);
                    continue;
                }
                use crate::events::DrawCount;
                // CR 121.6a–b, 704.5b. Finish one complete draw including
                // all replacements, even after the library is empty. If
                // it only set empty-draw flags and there was no choice,
                // nothing that affects the next iteration has changed.
                // Keep ordinary-sized logs expanded.
                if !matches!(count, DrawCount::Fixed(..=64))
                    && let Some((decision, start)) = previous
                    && decision == st.decision_count
                    && let Some(n) = st.event_count.checked_sub(start)
                    && n > 0
                    && n <= st.out.len() as u64
                    && st.out[st.out.len() - n as usize..].iter().all(|e| {
                        matches!(
                            e,
                            Event::DrewFromEmptyLibrary { .. } | Event::Replaced { .. }
                        )
                    })
                {
                    st.emit(Event::RepeatedDrawEvents {
                        previous: n,
                        repetitions: count,
                    });
                    self.queue.remove(0);
                    continue;
                }
                let applied = front.applied.clone();
                let previous = Some((st.decision_count, st.event_count));
                self.queue[0].event = match count {
                    DrawCount::Fixed(2) => Proposed::Draw { player },
                    DrawCount::Fixed(n) => Proposed::DrawCards {
                        player,
                        count: DrawCount::Fixed(n - 1),
                        previous,
                    },
                    DrawCount::PowerPlus { exponent, extra } => Proposed::DrawCards {
                        player,
                        previous,
                        count: if extra == 1 {
                            DrawCount::TwoToPower {
                                exponent,
                                completed: 0,
                            }
                        } else {
                            DrawCount::PowerPlus {
                                exponent,
                                extra: extra - 1,
                            }
                        },
                    },
                    DrawCount::TwoToPower {
                        exponent,
                        completed,
                    } => {
                        // The offset can grow at most once per processed
                        // draw, within the engine's u64 event counters.
                        let completed = completed + 1;
                        let count = 1u64
                            .checked_shl(exponent)
                            .and_then(|n| u32::try_from(n - completed).ok())
                            .map_or(
                                DrawCount::TwoToPower {
                                    exponent,
                                    completed,
                                },
                                DrawCount::Fixed,
                            );
                        Proposed::DrawCards {
                            player,
                            count,
                            previous,
                        }
                    }
                };
                self.queue.insert(
                    0,
                    Pending {
                        event: Proposed::Draw { player },
                        applied,
                    },
                );
                continue;
            }
            if apps.is_empty()
                && let Proposed::Mill {
                    player,
                    count,
                    order,
                } = front.event
            {
                // CR 701.17. Now the number is fixed. Each move
                // still goes through its own replacements.
                // D-2144. Different replacements may independently
                // mill this player in the same batch. Cards about to
                // move are still in the library. Skip them here, even
                // if their destinations have changed (CR 701.17c).
                let prior = self.ready.iter().filter(|e| matches!(e,
                    Proposed::Move {object, cause:MoveCause::Mill, ..} if st.object(*object).owner == player)).count();
                let cards = crate::frames::resolve::top_cards(
                    st,
                    player,
                    count.saturating_add(prior as u32),
                );
                if order && !st.config.decision_version.orders_all_arrivals() && cards.len() > 1 {
                    let ids = cards
                        .iter()
                        .map(|&id| st.object(id).card_instance)
                        .collect();
                    if let Some((_, v)) = self.zone_orders.iter_mut().find(|(p, _)| *p == player) {
                        *v = ids;
                    } else {
                        self.zone_orders.push((player, ids));
                    }
                }
                self.queue.splice(
                    ..1,
                    cards.into_iter().skip(prior).map(|id| Pending {
                        event: Proposed::moving(id, Zone::Graveyard, MoveCause::Mill),
                        applied: Vec::new(),
                    }),
                );
                continue;
            }
            if apps.is_empty()
                && let Proposed::Proliferate { player, times } = front.event
            {
                // CR 614.5. All replacements have applied. Each
                // proliferation makes its own counter proposals.
                self.queue.remove(0);
                return Some(Flow::Continue(vec![
                    self.suspend(),
                    Frame::Proliferate { player, times },
                ]));
            }
            match apps.as_slice() {
                // CR 616.1g, 111.2: creating the tokens is modified first; then each token
                // enters the battlefield, an event of its own that what modifies how
                // permanents enter applies to (D-073).
                [] if matches!(front.event, Proposed::CreateTokens { .. }) => {
                    let mut entering = Vec::new();
                    for p in self.queue.drain(..groups) {
                        // A count the engine's limit cuts is said, not silent (D-090 part 2).
                        if let Proposed::CreateTokens { controller, .. } = &p.event {
                            for (token, count) in crate::replacement::token_kinds(&p.event) {
                                if count > MAX_TOKENS_AT_ONCE {
                                    st.emit(crate::events::Event::TokensCapped {
                                        controller: *controller,
                                        token,
                                        wanted: u64::from(count),
                                        made: MAX_TOKENS_AT_ONCE,
                                    });
                                }
                            }
                        }
                        entering.extend(token_entries(&p.event).into_iter().map(|event| Pending {
                            event,
                            applied: Vec::new(),
                        }));
                    }
                    self.queue.splice(0..0, entering);
                }
                [] => {
                    // CR 310.9a, 310.12a. Choose only after all entry
                    // replacements. This designation does not target.
                    if let Some((controller, siege)) =
                        crate::replacement::battle_entry(st, &front.event)
                    {
                        let allowed = if siege {
                            st.opponents(controller)
                        } else {
                            vec![controller]
                        };
                        match allowed.as_slice() {
                            [] => {} // CR 310.11. Checked at the next SBA.
                            &[only] => self.protectors.push((self.ready.len() as u32, only)),
                            _ => {
                                return Some(Flow::ask_one(
                                    self.suspend(),
                                    controller,
                                    ChoiceKind::ChooseProtector { battle: None },
                                    allowed
                                        .into_iter()
                                        .map(|player| OptionDesc::Player { player })
                                        .collect(),
                                ));
                            }
                        }
                    }
                    // CR 303.4f–g: a permanent entering as a copy of an Aura (not resolving
                    // as an Aura spell) gets something to enchant as it enters, chosen by
                    // its controller without targeting — or doesn't enter.
                    if let Some((chooser, mut hosts)) =
                        crate::replacement::aura_hosts(st, &front.event)
                    {
                        match hosts.len() {
                            0 => {
                                let p = self.queue.remove(0);
                                self.copy_restores.remove(&(self.ready.len() as u32));
                                self.timed_entry_copies
                                    .retain(|x| x.place as usize != self.ready.len());
                                self.copy_origins
                                    .retain(|entry| entry.place != self.ready.len() as u32);
                                if let Some(ev) = no_host(st, p.event) {
                                    self.ready.push(ev);
                                }
                                continue;
                            }
                            1 => {
                                let mut p = self.queue.remove(0);
                                set_host(&mut p.event, hosts.remove(0));
                                self.ready.push(p.event);
                                continue;
                            }
                            _ => {
                                self.aura_host = true;
                                let options = hosts.into_iter().map(host_option).collect();
                                return Some(Flow::ask_one(
                                    self.suspend(),
                                    chooser,
                                    ChoiceKind::AuraHost,
                                    options,
                                ));
                            }
                        }
                    }
                    let p = self.queue.remove(0);
                    self.ready.push(p.event);
                }
                // CR 616.1f: one applicable (mandatory) effect simply applies; then re-check.
                [only] if !only.optional() => {
                    let only = *only;
                    if let Some(ask) = self.apply_or_ask(st, only) {
                        return Some(ask);
                    }
                }
                // CR 616.1 / 616.1e: the affected player chooses one to apply.
                many => {
                    let player = affected_player(st, &front.event);
                    let mut options: Vec<OptionDesc> =
                        many.iter().map(|&k| replacement_option(k)).collect();
                    // CR 903.9b. Only the owner can decline this move.
                    // A different controller chooses the order only
                    // when there are competing replacements.
                    if many.contains(&RepKey::CommanderReturn)
                        && let Proposed::Move { object, .. } = front.event
                    {
                        let owner = st.object(object).owner;
                        if owner == player {
                            options.push(OptionDesc::Decline);
                        } else if many.len() == 1 {
                            return Some(Flow::ask_one(
                                self.suspend(),
                                owner,
                                ChoiceKind::CommanderToCommandZone,
                                vec![OptionDesc::Accept, OptionDesc::Decline],
                            ));
                        }
                    }
                    return Some(Flow::ask_one(
                        self.suspend(),
                        player,
                        ChoiceKind::ChooseReplacement,
                        options,
                    ));
                }
            }
        }
        None
    }
}
