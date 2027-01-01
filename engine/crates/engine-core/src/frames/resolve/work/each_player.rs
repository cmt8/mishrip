//! CR 101.4, 608.2e–f. Gather one set of choices from the affected players
//! before applying the results of that instruction.

use super::*;

pub(super) struct EachPlayerChooseStep {
    pub(super) choice: PlayerChoice,
    pub(super) n: u32,
    pub(super) order: Vec<PlayerId>,
    pub(super) next: usize,
    pub(super) chosen: Vec<(PlayerId, Vec<ObjectId>)>,
}

impl ResolveFrame {
    pub(super) fn resume_each_player_choose(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        EachPlayerChooseStep {
            mut choice,
            n,
            order,
            mut next,
            mut chosen,
        }: EachPlayerChooseStep,
    ) -> Progress {
        // CR 118.12. An opponent who accepts must select
        // exactly n cards before the next player chooses.
        let mut accepting = false;
        if input
            .as_ref()
            .is_some_and(|inp| matches!(inp.decision.kind, ChoiceKind::DiscardOrLose { .. }))
            && let Some(inp) = input.take()
        {
            accepting = matches!(inp.picked_one(), Some(OptionDesc::Accept));
            if !accepting {
                chosen.push((order[next], Vec::new()));
                next += 1;
            }
        }
        if let Some(inp) = input.take() {
            let objs: Vec<ObjectId> = inp
                .picked()
                .into_iter()
                .filter_map(|o| match o {
                    OptionDesc::Card { card } => Some(*card),
                    // "Discard N instead" (D-117).
                    OptionDesc::Decline => None,
                    _ => unreachable!(),
                })
                .collect();
            let instead = matches!(inp.decision.kind, ChoiceKind::DiscardInstead { .. });
            if let PlayerChoice::DiscardUnless { declined, paid, .. } = &mut choice {
                if instead {
                    paid.extend_from_slice(&objs);
                }
                *declined = instead && objs.is_empty();
            }
            if matches!(inp.decision.kind, ChoiceKind::KeepByPower { .. }) {
                let done = objs.is_empty();
                if let Some((_, saved)) = chosen.get_mut(next) {
                    saved.extend(objs);
                } else {
                    chosen.push((order[next], objs));
                }
                next += usize::from(done);
            } else if !(instead && objs.is_empty()) {
                chosen.push((order[next], objs));
                next += 1;
            }
        }
        while let Some(&p) = order.get(next) {
            if let PlayerChoice::DiscardOrLose { life } = choice
                && !accepting
            {
                if !st.in_game(p) || st.zones.hands[p.index()].len() < n as usize {
                    chosen.push((p, Vec::new()));
                    next += 1;
                    continue;
                }
                self.work.push(Work::EachPlayerChoose {
                    choice,
                    n,
                    order,
                    next,
                    chosen,
                });
                return Break(Pause::AskOne(
                    p,
                    ChoiceKind::DiscardOrLose { cards: n, life },
                    vec![OptionDesc::Accept, OptionDesc::Decline],
                ));
            }
            // D-117: one card of the stated quality instead of N, if the player
            // has one and wants to.
            if let PlayerChoice::DiscardUnless {
                unless,
                declined: false,
                ..
            } = &choice
                && st.in_game(p)
                && n > 0
            {
                let instead: Vec<ObjectId> = st.zones.hands[p.index()]
                    .iter()
                    .copied()
                    .filter(|&id| self.fits(st, id, unless))
                    .collect();
                // Asked whenever the hand has a card, with only `Decline` if none
                // qualifies: whether it has one is the player's to know (CR 402.3),
                // and `waiting` tells every seat which kind of decision comes.
                if !st.zones.hands[p.index()].is_empty() {
                    self.work.push(Work::EachPlayerChoose {
                        choice,
                        n,
                        order,
                        next,
                        chosen,
                    });
                    let options = instead
                        .into_iter()
                        .map(|card| OptionDesc::Card { card })
                        .chain([OptionDesc::Decline])
                        .collect();
                    return Break(Pause::Ask(
                        p,
                        ChoiceKind::DiscardInstead { n },
                        Primitive::PickN { min: 1, max: 1 },
                        options,
                    ));
                }
            }
            let (mut kind, mut pool) = each_player_options(st, &choice, p, self);
            if matches!(choice, PlayerChoice::ManifestDread(_)) && pool.len() == 1 && st.in_game(p)
            {
                chosen.push((p, pool));
                next += 1;
                continue;
            }
            let mut up_to = matches!(
                &choice,
                PlayerChoice::KeepSome(card_model::KeepSome { up_to: true, .. })
                    | PlayerChoice::PayLifeToKeep { .. }
                    | PlayerChoice::OfferLand
                    | PlayerChoice::OfferTargetExile(_)
                    | PlayerChoice::MayChoose(_)
                    | PlayerChoice::Exploit
                    | PlayerChoice::SacrificeForToken(_)
                    | PlayerChoice::SacrificeOrLose { .. }
                    | PlayerChoice::SacrificeFor { .. }
                    | PlayerChoice::SacrificeFrom { up_to: true, .. }
            );
            if matches!(
                choice,
                PlayerChoice::MayChoose(PermanentChoice::MustDestroyOthers(_))
            ) {
                up_to = false;
            }
            // D-1031. One choice at a time. Keep all legal
            // completions, including those starting above the limit.
            let max = if let PlayerChoice::KeepSome(card_model::KeepSome {
                cards: card_model::SurvivorPool::CreaturesByPower,
                ..
            }) = &choice
            {
                let kept = chosen.get(next).map_or(&[][..], |(_, ids)| ids.as_slice());
                let remaining = power_choices(st, n, kept, &mut pool);
                up_to = remaining >= 0;
                kind = ChoiceKind::KeepByPower { remaining };
                1
            } else if let PlayerChoice::PayLifeToKeep { life, .. } = &choice {
                // CR 119.4, 119.8. Zero is always payable and optional.
                if *life == 0 {
                    pool.len()
                } else if crate::players::can_lose_life(st, p) {
                    (st.player(p).life.max(0) as u32 / *life) as usize
                } else {
                    0
                }
            } else if let PlayerChoice::SacrificeByPlayer { counts, .. } = &choice {
                counts[next] as usize
            } else {
                n as usize
            };
            // As many as they can, if fewer (this player only: `n` stays for
            // the next).
            let k = max.min(pool.len());
            if !st.in_game(p) || k == 0 {
                if chosen.len() == next {
                    chosen.push((p, Vec::new()));
                }
                if let PlayerChoice::DiscardUnless { declined, .. } = &mut choice {
                    *declined = false;
                }
                next += 1;
                continue;
            }
            self.work.push(Work::EachPlayerChoose {
                choice,
                n,
                order,
                next,
                chosen,
            });
            let n = k;
            let mut options: Vec<_> = pool
                .into_iter()
                .map(|card| OptionDesc::Card { card })
                .collect();
            if matches!(kind, ChoiceKind::PayOrLose { .. }) {
                options.push(OptionDesc::Decline);
            }
            return Break(Pause::Ask(
                p,
                kind,
                Primitive::PickN {
                    min: if up_to { 0 } else { n },
                    max: n,
                },
                options,
            ));
        }
        // CR 118.12. A player who chose a legal permanent to
        // sacrifice has begun paying, even if a replacement changes
        // or prevents the resulting move. Keep the follow-up queued
        // below the move, independent of the eventual event count.
        if n == 1
            && order == [self.controller]
            && matches!(choice, PlayerChoice::SacrificeFrom { up_to: false, .. })
            && chosen.iter().any(|(_, ids)| !ids.is_empty())
            && matches!(self.work.last(), Some(Work::IfDone { .. }))
            && let Some(Work::IfDone { k, then, .. }) = self.work.pop()
        {
            self.work.push(Work::Eval { k, effect: then });
        }
        self.finish_player_choices(st, choice, order, chosen)
    }

    /// CR 101.4, 608.2e–f. Apply the answers together after the last
    /// player has chosen. A repeated payment starts a new round.
    fn finish_player_choices(
        &mut self,
        st: &mut GameState,
        choice: PlayerChoice,
        order: Vec<PlayerId>,
        mut chosen: Vec<(PlayerId, Vec<ObjectId>)>,
    ) -> Progress {
        let mut recruit = None;
        let mut tokens = None;
        let mut paid_discards = Vec::new();
        let mut destination = Zone::Graveyard;
        let cause = match choice {
            PlayerChoice::CopyCreature => {
                let events: Vec<_> = chosen
                    .into_iter()
                    .filter_map(|(creator, ids)| {
                        let model = *ids.first()?;
                        Some(self.copies(
                            crate::copy::token_values(st, model),
                            1,
                            Vec::new(),
                            (false, false),
                            creator,
                            None,
                        ))
                    })
                    .collect();
                if events.is_empty() {
                    return Continue(());
                }
                return Break(Pause::push(self.apply(st, events)));
            }
            PlayerChoice::KeepUntapped => {
                let objects = st
                    .zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| {
                        let c = crate::layers::chars(st, id);
                        c.is(CardType::Creature)
                            && chosen
                                .iter()
                                .any(|(p, keep)| *p == c.controller && !keep.contains(&id))
                    })
                    .collect();
                Self::tap_together(st, objects, None);
                return Continue(());
            }
            PlayerChoice::ReturnCreature | PlayerChoice::ReturnGreatestManaCreature => {
                destination = Zone::Hand;
                MoveCause::Rule
            }
            PlayerChoice::ExileCreatureAndGraveyard => {
                // CR 101.3. Even with no eligible creature the
                // graveyard is still exiled.
                for (p, ids) in &mut chosen {
                    if st.in_game(*p) {
                        ids.extend_from_slice(st.zones.list(Zone::Graveyard, *p));
                    }
                }
                destination = Zone::Exile;
                MoveCause::Rule
            }
            PlayerChoice::OfferTargetExile(targets) => {
                destination = Zone::Exile;
                self.work.push(Work::SearchForRemaining(targets));
                MoveCause::Rule
            }
            PlayerChoice::ExileHandOrPermanent | PlayerChoice::ExileStrongest => {
                destination = Zone::Exile;
                MoveCause::Rule
            }
            PlayerChoice::Recruit(k) => {
                if let Some(&card) = chosen.first().and_then(|(_, cards)| cards.first()) {
                    recruit = Some((card, k));
                }
                MoveCause::EffectDiscard { revealed: false }
            }
            PlayerChoice::Blight(count) => {
                let events =
                    chosen_counter_placements(chosen, card_model::CounterKind::MinusOne, count);
                if events.is_empty() {
                    return Continue(());
                }
                let apply = self.apply(st, events);
                return Break(Pause::push(apply));
            }
            PlayerChoice::MayChoose(rule) => {
                let events: Vec<_> = match rule {
                    PermanentChoice::DestroyOthers(_)
                    | PermanentChoice::MustDestroyOthers(_)
                    | PermanentChoice::ExileOpposing { .. } => st
                        .zones
                        .battlefield
                        .iter()
                        .copied()
                        // The same permanent may be chosen multiple times.
                        .filter(|id| chosen.iter().any(|(_, cards)| cards.contains(id)))
                        .map(|id| {
                            if matches!(rule, PermanentChoice::ExileOpposing { .. }) {
                                Proposed::moving(id, Zone::Exile, MoveCause::Rule)
                            } else {
                                Proposed::moving(id, Zone::Graveyard, MoveCause::Destroy)
                            }
                        })
                        .collect(),
                    PermanentChoice::PutCounters { kind, count }
                    | PermanentChoice::CountersWithProtection { kind, count, .. }
                    | PermanentChoice::CountersWithAttackRestriction { kind, count, .. } => {
                        let opponents_only =
                            matches!(rule, PermanentChoice::CountersWithProtection { .. });
                        if let PermanentChoice::CountersWithAttackRestriction { rule, .. }
                        | PermanentChoice::CountersWithProtection { rule, .. } = rule
                        {
                            let players = chosen
                                .iter()
                                .filter_map(|(player, cards)| {
                                    (!cards.is_empty()
                                        && (!opponents_only || *player != self.controller))
                                        .then_some(*player)
                                })
                                .collect();
                            self.work.push(Work::PerPlayerRule {
                                players,
                                rule,
                                during_their_next_turn: false,
                            });
                        } else {
                            let before = chosen
                                .iter()
                                .flat_map(|(_, cards)| cards)
                                .map(|&id| (id, st.object(id).counters_of(kind)))
                                .collect();
                            self.work.push(Work::CounterRecipients { kind, before });
                        }
                        chosen_counter_placements(chosen, kind, count)
                    }
                };
                if events.is_empty() {
                    return Continue(());
                }
                let apply = self.apply(st, events);
                return Break(Pause::push(apply));
            }
            PlayerChoice::PayLifeToKeep { kind, life } => {
                // CR 101.4, 118.12. One payment per chooser, one
                // simultaneous batch including the sacrifices.
                let mut events = Vec::new();
                for (player, ids) in &chosen {
                    if life != 0 && !ids.is_empty() {
                        events.push(Proposed::pay_life(*player, life * ids.len() as u32));
                    }
                }
                events.extend(self.allowed_sacrifices(
                    st,
                    st.zones.battlefield.iter().copied().filter(|&id| {
                        chars(st, id).is(kind) && !chosen.iter().any(|(_, ids)| ids.contains(&id))
                    }),
                ));
                if events.is_empty() {
                    return Continue(());
                }
                let apply = self.apply(st, events);
                return Break(Pause::push(apply));
            }
            PlayerChoice::KeepSome(spec) => {
                use card_model::RemainingAction;
                let (to, cause) = match spec.rest {
                    RemainingAction::Destroy => (Zone::Graveyard, MoveCause::Destroy),
                    RemainingAction::Sacrifice | RemainingAction::EventPlayerSacrifice => {
                        (Zone::Graveyard, MoveCause::Sacrifice)
                    }
                    RemainingAction::ReturnToHand => (Zone::Hand, MoveCause::Rule),
                };
                let moves: Vec<_> = st
                    .zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| {
                        let c = chars(st, id);
                        // D-725. Restrict the sacrifice too, including
                        // when that player kept no permanents at all.
                        (spec.rest != RemainingAction::EventPlayerSacrifice
                            || order.contains(&c.controller))
                            && spec.cards.includes(|kind| c.is(kind))
                            && !chosen.iter().any(|(_, ids)| ids.contains(&id))
                    })
                    .map(|id| Proposed::moving(id, to, cause))
                    .collect();
                if moves.is_empty() {
                    return Continue(());
                }
                let apply = self.apply(st, moves);
                return Break(Pause::push(apply));
            }
            PlayerChoice::DiscardOrSacrifice => {
                // CR 101.4, 701.9. A mandatory discard is an effect,
                // not a payment. Collect both origins in one batch.
                let moves: Vec<_> = chosen
                    .into_iter()
                    .flat_map(|(_, ids)| ids)
                    .map(|id| {
                        let cause = if st.object(id).zone == Zone::Hand {
                            MoveCause::EffectDiscard { revealed: false }
                        } else {
                            MoveCause::Sacrifice
                        };
                        Proposed::moving(id, Zone::Graveyard, cause)
                    })
                    .collect();
                if !moves.is_empty() {
                    self.queue_moves(moves);
                }
                return Continue(());
            }
            PlayerChoice::PayOrLose { life, remaining } => {
                // Each round is one simultaneous event. The next one
                // cannot inspect the old pool or run before replacements.
                let events: Vec<_> = chosen
                    .into_iter()
                    .filter(|(p, _)| st.in_game(*p))
                    .map(|(player, ids)| match ids.first().copied() {
                        Some(id) => {
                            let cause = if st.object(id).zone == Zone::Hand {
                                MoveCause::Discard
                            } else {
                                MoveCause::Sacrifice
                            };
                            Proposed::moving(id, Zone::Graveyard, cause)
                        }
                        None => Proposed::LoseLife {
                            player,
                            amount: life,
                        },
                    })
                    .collect();
                if events.is_empty() {
                    return Continue(());
                }
                if remaining > 1 {
                    self.begin_player_choices(
                        PlayerChoice::PayOrLose {
                            life,
                            remaining: remaining - 1,
                        },
                        1,
                        order,
                    );
                }
                let apply = self.apply(st, events);
                return Break(Pause::push(apply));
            }
            PlayerChoice::OfferLand => {
                let mut offered = Vec::new();
                let mut events = Vec::new();
                let mut reveal = Vec::new();
                for (player, cards) in chosen {
                    if let Some(&card) = cards.first() {
                        offered.push((player, st.object(card).card_instance));
                        reveal.push(card);
                        st.emit(Event::Revealed { player, cards });
                        let mut entry = move_to(card, CardDest::Battlefield { tapped: false });
                        if let Proposed::Move { controller, .. } = &mut entry {
                            *controller = Some(player);
                        }
                        events.push(entry);
                    }
                }
                self.work.push(Work::AfterLandOffers(offered));
                if !events.is_empty() {
                    self.work.push(Work::RevealedForEntry(reveal));
                    self.queue_moves(events);
                }
                return Continue(());
            }
            PlayerChoice::ManifestHand | PlayerChoice::ManifestDread(_) => {
                if let PlayerChoice::ManifestDread(piles) = choice {
                    // CR 701.62b. Complete every process even
                    // for players with empty libraries.
                    for &(player, _) in piles.iter().rev() {
                        self.work.push(Work::ManifestedDread { player });
                    }
                    self.work.push(Work::DreadRemainders(piles));
                }
                let mut events = Vec::new();
                for (player, cards) in chosen {
                    for card in cards {
                        events.push(self.face_down_entry(
                            st,
                            player,
                            card,
                            card_model::FaceDown::Manifest,
                        ));
                    }
                }
                if !events.is_empty() {
                    let apply = self.apply(st, events);
                    return Break(Pause::push(apply));
                }
                return Continue(());
            }
            PlayerChoice::SacrificeFor { k, paid, .. } => {
                // CR 118.11–12. All payments use the same move batch.
                // A replacement may change a destination but cannot
                // undo the choice to pay.
                for (player, cards) in &chosen {
                    if let Some(object) = self.object {
                        st.emit(Event::UnlessPaid {
                            player: *player,
                            object,
                            paid: !cards.is_empty(),
                        });
                    }
                }
                if chosen.iter().any(|(_, cards)| !cards.is_empty()) {
                    self.work.push(Work::Eval { k, effect: paid });
                }
                MoveCause::Sacrifice
            }
            PlayerChoice::SacrificeForToken(token) => {
                let mut count = 0;
                for (player, cards) in &chosen {
                    let paid = !cards.is_empty();
                    if !paid {
                        count += 1;
                    }
                    if let Some(object) = self.object {
                        st.emit(Event::UnlessPaid {
                            player: *player,
                            object,
                            paid,
                        });
                    }
                }
                if count != 0 {
                    tokens = Some(Self::tokens(token, self.controller, count, false, false));
                }
                MoveCause::Sacrifice
            }
            PlayerChoice::DiscardOrLose { .. } | PlayerChoice::SacrificeOrLose { .. } => {
                // CR 118.11–12. A replacement does not undo
                // payment. Remember nonpayers before moving.
                let mut players = Vec::new();
                for (player, cards) in &chosen {
                    let paid = !cards.is_empty();
                    if !paid {
                        players.push(*player);
                    }
                    if let Some(object) = self.object {
                        st.emit(Event::UnlessPaid {
                            player: *player,
                            object,
                            paid,
                        });
                    }
                }
                match choice {
                    PlayerChoice::SacrificeOrLose { k, life, .. } => {
                        self.work
                            .push(Work::AfterSacrificePayments { k, players, life });
                        MoveCause::Sacrifice
                    }
                    PlayerChoice::DiscardOrLose { life } => {
                        self.work.push(Work::UnpaidLifeLoss { players, life });
                        MoveCause::Discard
                    }
                    _ => unreachable!(),
                }
            }
            PlayerChoice::Discard => MoveCause::EffectDiscard { revealed: false },
            PlayerChoice::DiscardUnless { paid, .. } => {
                paid_discards = paid;
                MoveCause::EffectDiscard { revealed: false }
            }
            PlayerChoice::Connive(permanent) => MoveCause::Connive {
                permanent,
                revealed: false,
            },
            PlayerChoice::Exploit => MoveCause::Exploit {
                source: self.source,
                creature_controller: self
                    .source_chars(st)
                    .filter(|c| c.is(CardType::Creature))
                    .map(|c| c.controller),
            },
            PlayerChoice::SacrificeStrongest
            | PlayerChoice::SacrificeWeakest
            | PlayerChoice::Sacrifice(_)
            | PlayerChoice::SacrificeByPlayer { .. }
            | PlayerChoice::SacrificeFrom { .. } => MoveCause::Sacrifice,
        };
        let events: Vec<Proposed> = chosen
            .into_iter()
            .flat_map(|(_, objs)| objs)
            .map(|o| {
                Proposed::moving(
                    o,
                    destination,
                    if paid_discards.contains(&o) {
                        MoveCause::Discard
                    } else {
                        cause
                    },
                )
            })
            .chain(tokens)
            .collect();
        if !events.is_empty() {
            let mut apply = self.apply(st, events);
            if let Frame::Apply(frame) = &mut apply {
                frame.recruit = recruit.map(Box::new);
            }
            return Break(Pause::push(apply));
        }
        Continue(())
    }
}
