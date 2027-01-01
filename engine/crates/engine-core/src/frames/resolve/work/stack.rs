//! CR 701.6, 118.12. Collect payments before countering stack objects.

use super::*;

impl ResolveFrame {
    pub(super) fn resume_pay_for_stack(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        price: u32,
        groups: Vec<(PlayerId, Vec<ObjectId>)>,
        mut chosen: Vec<(PlayerId, Vec<ObjectId>)>,
    ) -> Progress {
        let Some((player, ids)) = groups.get(chosen.len()) else {
            // CR 701.6. Only now are any objects countered.
            let mut moves = Vec::new();
            for ((_, ids), (_, paid)) in groups.into_iter().zip(chosen) {
                for id in ids.into_iter().filter(|id| !paid.contains(id)) {
                    moves.extend(counter_on_stack(
                        st,
                        id,
                        CardDest::Graveyard,
                        self.controller,
                        self.object,
                    ));
                }
            }
            if moves.is_empty() {
                return Continue(());
            }
            let apply = self.apply(st, moves);
            return Break(Pause::push(apply));
        };
        let player = *player;
        let cost = |n: u32| card_model::Cost {
            mana: Some(card_model::ManaCost {
                symbols: vec![card_model::ManaSymbol::Generic(n * price)],
            }),
            ..Default::default()
        };
        let paid = if let Some(answer) = input.take() {
            answer
                .picked()
                .into_iter()
                .map(|opt| {
                    let &OptionDesc::Card { card } = opt else {
                        unreachable!()
                    };
                    card
                })
                .collect::<Vec<_>>()
        } else {
            let mut max = 0;
            let mut upper = ids.len().min((u32::MAX / price) as usize) as u32;
            while max < upper {
                let mid = max + (upper - max).div_ceil(2);
                if crate::frames::cast::can_pay(st, player, self.source, &cost(mid)) {
                    max = mid;
                } else {
                    upper = mid - 1;
                }
            }
            if max > 0 {
                let options = ids.iter().map(|&card| OptionDesc::Card { card }).collect();
                self.work.push(Work::PayForStack {
                    price,
                    groups,
                    chosen,
                });
                return Break(Pause::Ask(
                    player,
                    ChoiceKind::PayForStack { generic: price },
                    Primitive::PickN {
                        min: 0,
                        max: max as usize,
                    },
                    options,
                ));
            }
            Vec::new()
        };
        let n = paid.len() as u32;
        chosen.push((player, paid));
        self.work.push(Work::PayForStack {
            price,
            groups,
            chosen,
        });
        st.emit(Event::UnlessPaid {
            player,
            object: self.object.expect("started"),
            paid: n > 0,
        });
        if n > 0 {
            let payment =
                crate::frames::cast::CastFrame::payment(player, self.source, cost(n), self.object);
            return Break(Pause::push(Frame::cast(payment)));
        }
        Continue(())
    }

    pub(super) fn resume_offer_to_counter(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        player: PlayerId,
        mut cost: Box<card_model::Cost>,
    ) -> Progress {
        if !st.in_game(player) {
            return Continue(());
        }
        let paid = Box::new(Effect::CounterIt {
            what: ObjRef::Triggering,
        });
        if cost.sacrifice.is_some() {
            // D-1476. The opposing trigger can be forbidden
            // to cause a sacrifice, even an optional one.
            let Some(inp) = input.take() else {
                let options: Vec<_> = st
                    .zones
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|&id| {
                        let c = chars(st, id);
                        c.controller == player
                            && c.is(CardType::Creature)
                            && crate::layers::can_sacrifice(st, id)
                            && !self.prohibited_move(st, id, false)
                    })
                    .map(|card| OptionDesc::Card { card })
                    .collect();
                if options.is_empty() {
                    return Continue(());
                }
                self.work.push(Work::OfferToCounter { k, player, cost });
                return Break(Pause::Ask(
                    player,
                    ChoiceKind::Sacrifice,
                    Primitive::PickN { min: 0, max: 1 },
                    options,
                ));
            };
            let card = inp.picked_one();
            st.emit(Event::UnlessPaid {
                player,
                object: self.object.expect("started"),
                paid: card.is_some(),
            });
            if let Some(&OptionDesc::Card { card }) = card {
                self.work.push(Work::Eval { k, effect: paid });
                let apply = self.apply(
                    st,
                    vec![Proposed::moving(
                        card,
                        Zone::Graveyard,
                        MoveCause::Sacrifice,
                    )],
                );
                return Break(Pause::push(apply));
            }
        } else {
            if let Some(price) = cost.life_by.take() {
                cost.life = crate::frames::cast::calculated_life(st, player, self.source, price)
                    .expect("half a life total");
            }
            self.work.push(Work::Pay {
                k,
                player,
                cost,
                paid,
                unpaid: Box::new(Effect::Seq(Vec::new())),
            });
        }
        Continue(())
    }
}
