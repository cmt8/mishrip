//! Commit the ready batch and schedule any resulting frames in stack order.

use super::*;

impl ApplyFrame {
    /// Finish the entire batch without re-running replacement choices.
    pub(in crate::frames) fn perform_ready(
        mut self,
        st: &mut GameState,
        first_private: usize,
        graves: Vec<(PlayerId, Vec<crate::CardInstanceId>)>,
        attachments: &[(u32, PlayerId, crate::objects::LinkedChoice)],
        sticker_recipients: &BTreeMap<ObjectId, crate::CardInstanceId>,
    ) -> Flow {
        // CR 701.9c. A card going to a hidden destination
        // without a reveal supplies no information to a type test.
        let known_discard = |card| {
            self.ready.iter().any(|e| {
                matches!(e, Proposed::Move { object: id, to, cause, .. } if *id == card
                    && (cause.revealed_discard()
                        || matches!(cause, MoveCause::Discard | MoveCause::EffectDiscard { .. })
                            && !matches!(to, Zone::Library | Zone::Hand)))
            })
        };
        if let Some((card, k)) = self.recruit.take().map(|pair| *pair)
            && known_discard(card)
            && !chars(st, card).is(card_model::CardType::Land)
        {
            let Some(Frame::Resolve(parent)) = st.frames.last_mut() else {
                unreachable!("recruit discard without its resolving instruction")
            };
            parent.recruit_nonland(k);
        }
        if let Some((object, card)) = self.discard_cost.take()
            && known_discard(card)
        {
            execute(
                st,
                GameAction::SetPaidDiscard {
                    object,
                    card: alloc::boxed::Box::new(chars(st, card)),
                },
            );
        }
        let can_end_duration = self.ready.iter().any(|event| match event {
            Proposed::Move { object, .. } => st
                .objects
                .get(object)
                .is_some_and(|o| o.zone == Zone::Battlefield),
            Proposed::LoseGame { .. } | Proposed::BecomeMonarch { .. } => true,
            _ => false,
        });
        let mut entered_attacking = Vec::new();
        if let Some(scope) = self.excess.take() {
            let amount = scope
                .amounts(st, &self.ready, |_| {})
                .into_values()
                .fold(0, u32::saturating_add);
            // Only the parent resolution's bookkeeping changes. Its
            // next instruction waits for all after-effects of damage.
            let Some(Frame::Resolve(parent)) = st.frames.last_mut() else {
                unreachable!("excess damage without its resolving instruction")
            };
            parent.x = amount;
        }
        // CR 101.4, 500.5. Choose replacements in APNAP order,
        // then report simultaneous pool changes in stable seat
        // order, as before those events were replaceable.
        if self.ready.len() > 1
            && self
                .ready
                .iter()
                .all(|e| matches!(e, Proposed::LoseMana { .. }))
        {
            self.ready.sort_unstable_by_key(|e| match e {
                Proposed::LoseMana { player, .. } => player.0,
                _ => unreachable!("only pool changes"),
            });
        }
        let draw_mark = st.out.len();
        let caused = perform(
            st,
            core::mem::take(&mut self.ready),
            &self.damage_losses,
            &self.exile_links,
            EntryDecisions {
                chosen: &self.chosen,
                attachments,
                sticker_recipients: Some(sticker_recipients),
                timed_entry_copies: &self.timed_entry_copies,
                copy_origins: &self.copy_origins,
                protectors: &self.protectors,
                discard_order: &self.zone_orders[first_private..],
                component_orders: self.component_orders.as_deref().unwrap_or_default(),
            },
            &mut self.copy_restores,
            &mut entered_attacking,
        );
        self.timed_entry_copies.clear();
        self.copy_origins.clear();
        self.zone_orders.truncate(first_private);
        self.zone_orders.extend(graves);
        if !self.prevented.is_empty() && !st.is_over() {
            crate::triggers::detect_prevented(st, &self.prevented);
            self.prevented.clear();
        }
        for (id, opponents, limit) in entered_attacking {
            self.attackers.push(id);
            match limit {
                DefenderLimit::Players => self.players_only.push(id),
                DefenderLimit::PlayersOrWalkers => self.no_battles.push(id),
                DefenderLimit::Any => {}
            }
            if !opponents.is_empty() {
                self.defenders.push((id, opponents));
            }
        }
        // CR 610.3. Return cards immediately after the event, before
        // any later instruction or priority. The lifelink batch (CR
        // 120.4c, 119.10) is part of the preceding damage's results.
        let returns = if can_end_duration && !st.is_over() {
            // CR 610.4. Phasing never changes the source's identity.
            // Collect every due return before phasing any object in.
            let objects: Vec<_> = st
                .zones
                .phased_out
                .iter()
                .copied()
                .filter(|&id| {
                    st.object(id)
                        .phased
                        .and_then(|p| p.until)
                        .is_some_and(|u| !st.objects.contains_key(&u.source))
                })
                .collect();
            if !objects.is_empty() {
                execute(st, GameAction::PhaseInOnDeparture { objects });
            }
            return_from_exile(st, draw_mark)
        } else {
            Vec::new()
        };
        // CR 121.2, 702.94a. Each actual draw is a separate batch.
        // Keep waiting metadata independent of the drawn card.
        let reveal = st.out[draw_mark..].iter().find_map(|event| match event {
            Event::Drew { player, card }
                if st.player(*player).drawn_this_turn == 1
                    && catalog_abilities(st).any(|a| {
                        a.miracle_trigger_index().is_some()
                            || matches!(
                                a,
                                card_model::AbilityDef::PlayerRule {
                                    rule: card_model::PlayerRule::RevealFirstDraw { .. },
                                    ..
                                }
                            )
                    }) =>
            {
                Some(Frame::RevealFirstDraw {
                    player: *player,
                    card: *card,
                })
            }
            _ => None,
        });
        if let Some(Frame::Resolve(parent)) = st.frames.last_mut() {
            parent.count_discards(&st.out[draw_mark..]);
        }
        if core::mem::take(&mut self.draw_for_room)
            && let Some(Frame::Resolve(parent)) = st.frames.last_mut()
            && let Some(crate::frames::resolve::Work::DrawForRoom { cards, .. }) =
                parent.work.last_mut()
        {
            cards.extend(st.out[draw_mark..].iter().filter_map(|event| match event {
                Event::Drew { card, .. } => Some(*card),
                _ => None,
            }));
        }
        if core::mem::take(&mut self.reveal_draw_for_attacker)
            && let Some((player, card)) = st.out[draw_mark..].iter().find_map(|event| match event {
                Event::Drew { player, card } => Some((*player, *card)),
                _ => None,
            })
        {
            st.emit(Event::Revealed {
                player,
                cards: vec![card],
            });
            let value = crate::layers::chars(st, card).mana_value();
            if let Some(Frame::Resolve(parent)) = st.frames.last_mut() {
                parent
                    .work
                    .push(crate::frames::resolve::Work::DrawForAttacker(Some(value)));
            }
        }
        if core::mem::take(&mut self.note_damaged) {
            let Some(Frame::Resolve(parent)) = st.frames.last_mut() else {
                unreachable!("damage without its noting instruction")
            };
            for event in &st.out[draw_mark..] {
                if let Event::DamageDealt {
                    target: DamageTarget::Player(player),
                    amount: 1..,
                    ..
                } = event
                    && !parent.damaged_players.contains(player)
                {
                    parent.damaged_players.push(*player);
                }
                if let Event::DamageDealt {
                    target: DamageTarget::Object(id),
                    amount: 1..,
                    ..
                } = event
                    && !parent.noted.iter().any(|n| n.object == *id)
                {
                    parent.noted.push(crate::frames::resolve::NotedCard {
                        object: *id,
                        at: Zone::Battlefield,
                        findable: true,
                        before: None,
                        was_source: false,
                    });
                }
            }
        }
        // CR 119.10, 120.4, 608.2c. A new life gain after
        // all damage results, even lifelink or poison. Replaced
        // life loss does not change the amount dealt.
        let gain = self.gain_dealt.take().and_then(|player| {
            let amount = st.out[draw_mark..]
                .iter()
                .filter_map(|e| match e {
                    Event::DamageDealt { amount, .. } => Some(*amount),
                    _ => None,
                })
                .fold(0u32, u32::saturating_add);
            (amount > 0).then_some(Proposed::GainLife { player, amount })
        });
        if reveal.is_some()
            || gain.is_some()
            || !caused.is_empty()
            || !returns.is_empty()
            || !self.after.is_empty()
            || !self.zone_orders.is_empty()
        {
            let mut frames: Vec<_> = self
                .zone_orders
                .drain(..)
                .rev()
                .map(|(player, cards)| Frame::OrderMilled { player, cards })
                .collect();
            let order_count = frames.len();
            if let Some(event) = gain {
                frames.push(Frame::Apply(ApplyFrame::new(st, vec![event])));
            }
            if !self.attackers.is_empty() || !self.after.is_empty() {
                frames.push(Frame::Apply(self));
            }
            for events in [returns, caused] {
                if !events.is_empty() {
                    frames.push(Frame::Apply(ApplyFrame::new(st, events)));
                }
            }
            frames.extend(reveal);
            // D-2547. Frames run last-in first-out. Graveyard order
            // is part of this move, before any follow-up such as the
            // nonland counters from connive. V1/V2 retain the old
            // scheduling of their instruction-specific order frames.
            if order_count != 0 && st.config.decision_version.orders_all_arrivals() {
                frames.rotate_left(order_count);
            }
            return Flow::Continue(frames);
        }
        // CR 508.4: as they enter, before anything they trigger goes on the stack.
        if let Some(ask) = self.enter_combat(st) {
            return ask;
        }
        Flow::done()
    }
}

/// CR 610.3c–d. All cards whose durations ended simultaneously return in one
/// batch under their owners' control. A card that left exile already lost
/// its link (CR 400.7). Include departures caused by a player leaving (CR
/// 800.4a), but never phasing (CR 702.26d preserves the source's identity).
fn return_from_exile(st: &mut GameState, start: usize) -> Vec<Proposed> {
    use crate::objects::SpecialExile::UntilOpponentMonarch;
    let due: Vec<_> = st
        .zones
        .exile
        .iter()
        .copied()
        .filter(|&card| {
            let o = st.object(card);
            o.exiled_until
                .is_some_and(|source| !st.objects.contains_key(&source))
                || matches!(o.special_exile, Some(UntilOpponentMonarch { controller })
                    if st.out[start..].iter().any(|event| matches!(event,
                        Event::BecameMonarch { player } if *player != controller)))
        })
        .collect();
    let mut returns = Vec::new();
    for card in due {
        // The duration has ended even if the card can't enter (an Aura
        // with no legal host, or a nonpermanent front face, CR 303.4g,
        // 712.11). The usual entry replacements and choices still apply.
        let back_to_hand = st.object(card).exiled_until.is_some()
            && st.object(card).arrived.from == Some(Zone::Hand);
        if matches!(
            st.object(card).special_exile,
            Some(UntilOpponentMonarch { .. })
        ) {
            execute(
                st,
                GameAction::SetMonarchExile {
                    card,
                    controller: None,
                },
            );
        } else {
            execute(st, GameAction::SetExileDuration { card, source: None });
        }
        // CR 610.3. The zone the object left determines its return,
        // including a creature card temporarily exiled from a hand.
        if back_to_hand {
            returns.push(Proposed::moving(card, Zone::Hand, MoveCause::Rule));
        } else if chars(st, card).is_permanent_type() {
            returns.push(Proposed::moving(card, Zone::Battlefield, MoveCause::Rule));
        }
    }
    returns
}
