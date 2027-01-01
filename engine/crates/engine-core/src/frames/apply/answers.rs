//! Consume one outstanding replacement or ordering answer.

use super::*;
use core::ops::ControlFlow::{self, Break, Continue};

impl ApplyFrame {
    /// A shared shield needs the current set of hits. Forward that
    /// answer to the replacement queue, consume all others here.
    pub(super) fn resume_choice(
        &mut self,
        st: &mut GameState,
        inp: Input,
    ) -> ControlFlow<Flow, Option<Input>> {
        if inp.decision.kind == ChoiceKind::ScryOrder {
            let ordered = inp
                .order()
                .iter()
                .map(|&i| {
                    let OptionDesc::Card { card } = inp.decision.options[i] else {
                        unreachable!()
                    };
                    st.object(card).card_instance
                })
                .collect();
            let OptionDesc::Card { card } = inp.decision.options[0] else {
                unreachable!()
            };
            self.zone_orders.push((st.object(card).owner, ordered));
        } else if let ChoiceKind::OrderMeld { object, zone } = inp.decision.kind
            && !st.object(object).merged.is_empty()
        {
            let (_, parts) = self
                .ready
                .iter()
                .find_map(|event| Self::split_parts(st, event, object))
                .expect("pending merged departure");
            let order = ComponentOrder {
                object,
                zone,
                instances: inp.order().iter().map(|&i| parts[i].0).collect(),
            };
            let orders = self.component_orders.get_or_insert_default();
            let mut list = core::mem::take(orders).into_vec();
            list.push(order);
            *orders = list.into_boxed_slice();
        } else if let ChoiceKind::OrderMeld { object, .. } = inp.decision.kind {
            let second_first = inp.order()[0] == 1;
            for ev in &mut self.ready {
                if let Proposed::Move {
                    object: id, meld, ..
                } = ev
                    && *id == object
                {
                    *meld = Some(crate::meld::MeldMove::Split { second_first });
                }
            }
        } else if let ChoiceKind::ChooseDestination { object } = inp.decision.kind
            && let Some(OptionDesc::MoveTo { zone }) = inp.picked_one()
        {
            self.ready.retain(
                |ev| !matches!(ev,Proposed::Move{object:id,to,..} if *id==object && to!=zone),
            );
        } else if inp
            .decision
            .options
            .iter()
            .any(|o| matches!(o, OptionDesc::Dredge { .. }))
            && !matches!(inp.picked_one(), Some(OptionDesc::Replacement { .. }))
        {
            let draw = self.queue.remove(0);
            let Proposed::Draw { player } = draw.event else {
                unreachable!("dredge replaces one draw")
            };
            match inp.picked_one() {
                Some(OptionDesc::Decline) => self.ready.push(draw.event),
                Some(&OptionDesc::Dredge { card, n }) => {
                    // CR 121.6b. Resolve both parts through the ordinary
                    // replacement pipeline, then consider the next draw.
                    let mill = vec![Proposed::Mill {
                        player,
                        count: n,
                        order: false,
                    }];
                    let take = Proposed::moving(card, Zone::Hand, MoveCause::Rule);
                    return Break(Flow::Continue(vec![
                        self.suspend(),
                        Frame::Apply(Self::new(st, vec![take])),
                        Frame::Apply(Self::new(st, mill)),
                    ]));
                }
                other => unreachable!("not a dredge decision: {other:?}"),
            }
        } else if matches!(inp.decision.kind, ChoiceKind::PreventDamage { .. }) {
            return Continue(Some(inp));
        } else if core::mem::take(&mut self.choosing_defender) {
            // CR 508.4: what the creature that entered attacking attacks.
            if let Some(answer) = inp.picked_one() {
                place_attacker(st, answer);
            }
            self.attackers.remove(0);
        } else if matches!(
            inp.decision.kind,
            ChoiceKind::ChooseProtector { battle: None }
        ) {
            let Some(&OptionDesc::Player { player }) = inp.picked_one() else {
                unreachable!()
            };
            self.protectors.push((self.ready.len() as u32, player));
            self.ready.push(self.queue.remove(0).event);
        } else if core::mem::take(&mut self.aura_host) {
            // CR 303.4f: what the copy of an Aura enchants.
            let host = chosen_host(&inp);
            let mut p = self.queue.remove(0);
            set_host(&mut p.event, host);
            self.ready.push(p.event);
        } else if let Some(key) = self.choosing.take() {
            if matches!(self.queue[0].event, Proposed::Draw { .. }) {
                let yes = matches!(inp.picked_one(), Some(OptionDesc::Accept));
                return Break(
                    self.draw_instead(st, key, Some(yes))
                        .expect("optional draw action"),
                );
            }
            if matches!(
                inp.decision.kind,
                ChoiceKind::CopyEquippedInstead
                    | ChoiceKind::CopyEnchantedInstead
                    | ChoiceKind::CopyOtherCreatureInstead
                    | ChoiceKind::ChooseTokensInstead
            ) {
                crate::replacement::token_choice(
                    st,
                    key,
                    inp.decision.player,
                    inp.picked_one().expect("one token option"),
                    &mut self.queue,
                );
                return Break(Flow::then(self.suspend()));
            }
            // CR 614.12a, 614.13a, 702.82. Subsequent replacements
            // see the updated battlefield and proposed counters.
            if matches!(
                crate::replacement::copy_replacement(st, key),
                Some(card_model::ReplaceWith::ExileTwoToCopy)
            ) && (inp.decision.kind == ChoiceKind::ExileFromGraveyard
                || matches!(inp.picked_one(), Some(OptionDesc::Accept)))
            {
                return Break(self.pay_copy_pair(st, key, &inp));
            }
            if let Some((source, batch)) = entry_batch(st, key) {
                let p = &mut self.queue[0];
                p.applied.push(key);
                let (events, n) = batch.events(st, inp.picked());
                if events.is_empty() {
                    return Break(Flow::then(self.suspend()));
                }
                let (Proposed::Move { counters, .. } | Proposed::TokenEnters { counters, .. }) =
                    &mut p.event
                else {
                    unreachable!("batch applies to an entry")
                };
                if n > 0 {
                    counters.push((CounterKind::PlusOne, n));
                }
                if source != crate::copy::ENTERING_TOKEN {
                    st.emit(Event::Replaced { source });
                }
                let pay = ApplyFrame::new(st, events);
                return Break(Flow::Continue(vec![self.suspend(), Frame::Apply(pay)]));
            }
            // The answer to an "as this enters" choice. A large
            // number range has no need for an enumerated menu.
            let number;
            let picked = if let crate::Response::Number(value) = inp.response {
                number = OptionDesc::ChosenNumber { value };
                vec![&number]
            } else {
                inp.picked()
            };
            let answer = picked
                .first()
                .copied()
                .cloned()
                .expect("an option is picked");
            // "As this enters, choose …": kept until the permanent is there.
            if let ChoiceKind::Choose { what, ability, .. } = inp.decision.kind {
                let chosen = if let card_model::ChoiceOf::CardName { nonland } = what {
                    let OptionDesc::CardName { name } = &answer else {
                        unreachable!("a card name")
                    };
                    card_model::Chosen::CardName {
                        card: st.catalog.card_name_ids(nonland)[name.as_str()],
                        source: ability.expect("entry replacement").card,
                        nonland,
                    }
                } else if what == card_model::ChoiceOf::TwoPlayers {
                    let [
                        OptionDesc::Player { player: a },
                        OptionDesc::Player { player: b },
                    ] = picked.as_slice()
                    else {
                        unreachable!("exactly two different players")
                    };
                    card_model::Chosen::TwoPlayers([a.0.min(b.0), a.0.max(b.0)])
                } else {
                    crate::chosen::answer(&answer)
                };
                self.chosen
                    .push((self.ready.len() as u32, inp.decision.player, chosen));
                if matches!(answer, OptionDesc::BasicLand { .. })
                    && let Some(kind) =
                        crate::replacement::land_payment(st, key, &self.queue[0].event)
                {
                    self.choosing = Some(key);
                    return Break(Flow::ask_one(
                        self.suspend(),
                        inp.decision.player,
                        kind,
                        vec![OptionDesc::Accept, OptionDesc::Decline],
                    ));
                }
            }
            let mut p = self.queue.remove(0);
            p.applied.push(key);
            // CR 707.9e. An accepted second copy replaces the
            // first one's additional effect. A decline leaves it intact.
            if let OptionDesc::Card { card } = &answer
                && let Some(with) = crate::replacement::copy_replacement(st, key)
            {
                let place = self.ready.len() as u32;
                let until_cleanup = matches!(
                    with,
                    card_model::ReplaceWith::EntersAsCopy {
                        until_end_of_turn: true,
                        ..
                    }
                );
                let until_turned_down =
                    matches!(with, card_model::ReplaceWith::CopyUntilTurnedDown { .. });
                let prior = || match &p.event {
                    Proposed::Move { object, copy, .. } => {
                        copy.clone().or_else(|| st.object(*object).copy.clone())
                    }
                    Proposed::TokenEnters { copy, .. } => copy
                        .as_ref()
                        .and_then(|c| c.values.clone().map(alloc::boxed::Box::new)),
                    _ => None,
                };
                // Keep the single cleanup deadline in the original map
                // unless an independent face-down deadline interleaves.
                if until_turned_down
                    || (until_cleanup && self.timed_entry_copies.iter().any(|x| x.place == place))
                {
                    if let Some(earlier) = self.copy_restores.remove(&place) {
                        self.timed_entry_copies.push(TimedEntryCopy {
                            place,
                            prior: earlier,
                            until_turned_down: false,
                        });
                    }
                    self.timed_entry_copies.push(TimedEntryCopy {
                        place,
                        prior: prior(),
                        until_turned_down,
                    });
                } else if until_cleanup {
                    self.copy_restores.entry(place).or_insert_with(prior);
                } else {
                    self.copy_restores.remove(&place);
                    self.timed_entry_copies.retain(|x| x.place != place);
                }
                // CR 603.12. A distinct reflexive trigger for
                // each accepted copy, separate from exceptions
                // to the new permanent's copiable values.
                if let card_model::ReplaceWith::EntersAsCopy {
                    origin_trigger: Some(index),
                    ..
                } = with
                    && let RepKey::Static { ability, .. } = key
                {
                    self.copy_origins.push(CopyOrigin {
                        place,
                        original: *card,
                        controller: inp.decision.player,
                        trigger: card_model::AbilityId::granted(ability.card, *index),
                    });
                }
                self.copy_counters = match with {
                    card_model::ReplaceWith::ExileTwoToCopy => {
                        copy_pair::other_power(st, &inp, *card).map(alloc::boxed::Box::new)
                    }
                    card_model::ReplaceWith::EntersAsCopy { counters, .. } => counters
                        .clone()
                        .filter(|bonus| {
                            !matches!(bonus, card_model::CopyCounters::IfYouControl(_))
                                || crate::layers::controller_of(st, *card) == inp.decision.player
                        })
                        .map(alloc::boxed::Box::new),
                    _ => None,
                };
            }
            let (event, caused) = apply_chosen(st, key, p.event, &answer);
            self.queue.insert(
                0,
                Pending {
                    event,
                    applied: p.applied,
                },
            );
            if matches!(caused.as_slice(), [Proposed::PlayerCounters { .. }]) {
                // D-1745. A result of the choice, not a payment.
                // Process its own replacements in the same batch.
                self.queue.extend(caused.into_iter().map(|event| Pending {
                    event,
                    applied: Vec::new(),
                }));
            } else if !caused.is_empty() {
                // Life paid now, before the permanent enters (CR 119.4, 614.12a); the
                // rest of this batch carries on afterwards.
                let pay = ApplyFrame::new(st, caused);
                return Break(Flow::Continue(alloc::vec![
                    self.suspend(),
                    Frame::Apply(pay)
                ]));
            }
        } else {
            let key = match inp.picked_one().cloned() {
                Some(OptionDesc::Replacement {
                    source,
                    ability,
                    nth,
                }) => Some(RepKey::Static {
                    source,
                    ability,
                    nth,
                }),
                Some(OptionDesc::Shield { id })
                    if st
                        .shields
                        .iter()
                        .any(|s| s.id == id && s.reflection.is_some()) =>
                {
                    Some(RepKey::Reflect(id))
                }
                Some(OptionDesc::Shield { id }) => Some(RepKey::Shield(id)),
                Some(OptionDesc::Lasting { id, index }) => Some(RepKey::Lasting { id, index }),
                Some(OptionDesc::Accept) => {
                    // CR 616.1, 903.9b. If a different controller
                    // just ordered this replacement, it is still
                    // the owner's choice whether to apply it.
                    if let Proposed::Move { object, .. } = self.queue[0].event
                        && st.object(object).owner != inp.decision.player
                    {
                        let owner = st.object(object).owner;
                        return Break(Flow::ask_one(
                            self.suspend(),
                            owner,
                            ChoiceKind::CommanderToCommandZone,
                            vec![OptionDesc::Accept, OptionDesc::Decline],
                        ));
                    }
                    Some(RepKey::CommanderReturn)
                }
                Some(OptionDesc::CounterRule { object, kind }) if kind == CounterKind::SHIELD => {
                    Some(RepKey::ShieldCounter { object })
                }
                Some(OptionDesc::CounterRule { object, .. }) => {
                    Some(RepKey::FinalityCounter { object })
                }
                Some(OptionDesc::ResolveAdventure { spell }) => {
                    Some(RepKey::ResolveAdventure { spell })
                }
                Some(OptionDesc::ResolveOmen { spell }) => Some(RepKey::ResolveOmen { spell }),
                Some(OptionDesc::Protection { target }) => Some(RepKey::Protection { target }),
                Some(OptionDesc::EntryBothCounters { object }) => {
                    Some(RepKey::EntryBothCounters { object })
                }
                Some(OptionDesc::EntryCounter { object, kind }) => {
                    Some(RepKey::EntryCounter { object, kind })
                }
                // Declining an optional effect: it won't be offered again for this event.
                Some(OptionDesc::Decline) => {
                    self.queue[0].applied.push(RepKey::CommanderReturn);
                    None
                }
                o => unreachable!("not a replacement option: {o:?}"),
            };
            if let Some(key) = key
                && let Some(ask) = self.apply_or_ask(st, key)
            {
                return Break(ask);
            }
        }
        Continue(None)
    }
}
