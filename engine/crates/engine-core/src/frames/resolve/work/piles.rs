//! CR 608.2d. Split cards into piles and choose the piles to move.
//! Preserve the distinction between private looks and public reveals.

use super::*;

impl ResolveFrame {
    pub(super) fn resume_opposing_piles(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        groups: Vec<(PlayerId, Vec<ObjectId>)>,
        mut first: Vec<(PlayerId, Vec<ObjectId>)>,
        mut chosen: Vec<Vec<ObjectId>>,
    ) -> Progress {
        if let Some((player, cards)) = groups.get(first.len()) {
            let player = *player;
            let Some(inp) = input.take() else {
                let max = cards.len();
                let options = cards
                    .iter()
                    .map(|&card| OptionDesc::Card { card })
                    .collect();
                self.work.push(Work::OpposingPiles {
                    groups,
                    first,
                    chosen,
                });
                return Break(Pause::Ask(
                    player,
                    ChoiceKind::SeparateCreatures,
                    Primitive::PickN { min: 0, max },
                    options,
                ));
            };
            let picked = picked_cards(&inp);
            first.push((
                player,
                cards
                    .iter()
                    .copied()
                    .filter(|x| picked.contains(x))
                    .collect(),
            ));
        } else if let Some((player, cards)) = groups.get(chosen.len()) {
            let player = *player;
            let Some(inp) = input.take() else {
                let options = permanent_piles(cards, &first[chosen.len()].1);
                let chooser = self.controller;
                self.work.push(Work::OpposingPiles {
                    groups,
                    first,
                    chosen,
                });
                return Break(Pause::AskOne(
                    chooser,
                    ChoiceKind::ChooseOpposingPile { player },
                    options,
                ));
            };
            let Some(OptionDesc::Pile { cards }) = inp.picked_one() else {
                unreachable!("one pile")
            };
            chosen.push(cards.clone());
        } else {
            let moves = self.allowed_sacrifices(st, chosen.into_iter().flatten());
            if !moves.is_empty() {
                let apply = self.apply(st, moves);
                return Break(Pause::push(apply));
            }
            return Continue(());
        }
        self.work.push(Work::OpposingPiles {
            groups,
            first,
            chosen,
        });
        Continue(())
    }

    pub(super) fn resume_private_piles(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        cards: Vec<ObjectId>,
        mut face_up: Vec<ObjectId>,
        step: PrivatePileStep,
    ) -> Progress {
        use PrivatePileStep as P;
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        let (hand, grave) = match step {
            P::ExileNext(count) => {
                let first = self.findable_noted(st);
                let moves = self.exile_pile(st, count, first, P::TurnPileUp);
                if moves.is_empty() {
                    return Continue(());
                }
                return Break(Pause::push(self.apply(st, moves)));
            }
            P::TurnPileUp => {
                // The first pile was saved before the second batch. The
                // player chooses a whole group, never individual cards.
                let second = self.findable_noted(st);
                let all: Vec<_> = cards.iter().chain(&second).copied().collect();
                let Some(inp) = input.take() else {
                    for &object in &all {
                        execute(st, GameAction::LookInExile { object, player });
                    }
                    st.emit(Event::LookedAt { player, cards: all });
                    let options = vec![
                        OptionDesc::Pile {
                            cards: cards.clone(),
                        },
                        OptionDesc::Pile { cards: second },
                    ];
                    self.work.push(Work::PrivatePiles {
                        cards,
                        face_up,
                        step,
                    });
                    return Break(Pause::AskOne(player, ChoiceKind::MakeFaceUpPile, options));
                };
                let Some(OptionDesc::Pile { cards: shown }) = inp.picked_one() else {
                    unreachable!()
                };
                self.noted.clear();
                st.emit(Event::NoLongerRevealed { cards: all.clone() });
                for &object in shown {
                    execute(st, GameAction::RevealInExile { object });
                }
                self.work.push(Work::PrivatePiles {
                    cards: all,
                    face_up: shown.clone(),
                    step: P::Opponent { separates: false },
                });
                return Continue(());
            }
            P::Opponent { separates } => {
                let opponent = if let Some(inp) = input.take() {
                    let Some(OptionDesc::Player { player: p }) = inp.picked_one() else {
                        unreachable!()
                    };
                    *p
                } else {
                    let opponents = st.opponents(player);
                    match opponents.as_slice() {
                        [] => return Continue(()),
                        [p] => *p,
                        _ => {
                            self.work.push(Work::PrivatePiles {
                                cards,
                                face_up,
                                step,
                            });
                            return Break(Pause::AskOne(
                                player,
                                ChoiceKind::ChoosePlayer,
                                opponents
                                    .into_iter()
                                    .map(|player| OptionDesc::Player { player })
                                    .collect(),
                            ));
                        }
                    }
                };
                let step = if separates {
                    P::Separate(opponent)
                } else {
                    P::Choose(opponent)
                };
                self.work.push(Work::PrivatePiles {
                    cards,
                    face_up,
                    step,
                });
                return Continue(());
            }
            P::Separate(separator) => {
                if cards.is_empty() {
                    return Continue(());
                }
                let Some(inp) = input.take() else {
                    st.emit(Event::LookedAt {
                        player: separator,
                        cards: cards.clone(),
                    });
                    let options = cards
                        .iter()
                        .map(|&card| OptionDesc::Card { card })
                        .collect();
                    let max = cards.len();
                    self.work.push(Work::PrivatePiles {
                        cards,
                        face_up,
                        step,
                    });
                    return Break(Pause::Ask(
                        separator,
                        ChoiceKind::MakeFaceUpPile,
                        Primitive::PickN { min: 0, max },
                        options,
                    ));
                };
                let picked = picked_cards(&inp);
                // End the private look before showing the public subset.
                st.emit(Event::NoLongerRevealed {
                    cards: cards.clone(),
                });
                // Never publish the click order, hidden identities or deck positions.
                face_up = cards
                    .iter()
                    .copied()
                    .filter(|id| picked.contains(id))
                    .collect();
                if !face_up.is_empty() {
                    st.emit(Event::Revealed {
                        player,
                        cards: face_up.clone(),
                    });
                }
                let step = if separator == player {
                    P::Opponent { separates: false }
                } else {
                    P::Choose(player)
                };
                self.work.push(Work::PrivatePiles {
                    cards,
                    face_up,
                    step,
                });
                return Continue(());
            }
            P::Choose(chooser) => {
                let Some(inp) = input.take() else {
                    let options = vec![
                        OptionDesc::Pile {
                            cards: face_up.clone(),
                        },
                        OptionDesc::FaceDownPile {
                            count: cards.len() - face_up.len(),
                        },
                    ];
                    self.work.push(Work::PrivatePiles {
                        cards,
                        face_up,
                        step,
                    });
                    return Break(Pause::AskOne(
                        chooser,
                        ChoiceKind::ChoosePileForHand { recipient: player },
                        options,
                    ));
                };
                let take_up = matches!(inp.picked_one(), Some(OptionDesc::Pile { .. }));
                let (hand, grave): (Vec<_>, Vec<_>) = cards
                    .iter()
                    .copied()
                    .partition(|id| face_up.contains(id) == take_up);
                if grave.len() > 1 && !st.config.decision_version.orders_all_arrivals() {
                    self.work.push(Work::PrivatePiles {
                        cards,
                        face_up,
                        step: P::Order { hand, grave },
                    });
                    return Continue(());
                }
                (hand, grave)
            }
            P::Order { hand, grave } => {
                let Some(inp) = input.take() else {
                    let options = grave
                        .iter()
                        .map(|&card| OptionDesc::Card { card })
                        .collect();
                    self.work.push(Work::PrivatePiles {
                        cards,
                        face_up,
                        step: P::Order { hand, grave },
                    });
                    return Break(Pause::Ask(
                        player,
                        ChoiceKind::OrderGraveyard,
                        Primitive::Order,
                        options,
                    ));
                };
                (hand, inp.order().iter().map(|&i| grave[i]).collect())
            }
        };
        let apply = self.move_piles(st, face_up, hand, grave);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_piles(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        cards: Vec<ObjectId>,
        step: PileStep,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        let lands = matches!(
            step,
            PileStep::Assign { lands: true, .. } | PileStep::Order { lands: true, .. }
        );
        let rest_to_bottom = matches!(
            step,
            PileStep::BottomOpponent | PileStep::BottomSeparate(_) | PileStep::BottomTake { .. }
        );
        let (rest, grave) = match step {
            PileStep::Opponent
            | PileStep::BottomOpponent
            | PileStep::PairOpponent
            | PileStep::DivideOpponent(_)
            | PileStep::DivideLands(_) => {
                let by = if let Some(inp) = input.take() {
                    let Some(OptionDesc::Player { player }) = inp.picked_one() else {
                        unreachable!()
                    };
                    *player
                } else {
                    let opponents = st.opponents(player);
                    match opponents.as_slice() {
                        [] => return Continue(()),
                        [one] => *one,
                        _ => {
                            self.work.push(Work::Piles { cards, step });
                            return Break(Pause::AskOne(
                                player,
                                ChoiceKind::ChoosePlayer,
                                opponents
                                    .into_iter()
                                    .map(|player| OptionDesc::Player { player })
                                    .collect(),
                            ));
                        }
                    }
                };
                let step = match step {
                    PileStep::PairOpponent => PileStep::Assign {
                        opponent: by,
                        count: 1,
                        to_hand: true,
                        lands: false,
                    },
                    PileStep::DivideOpponent(n) | PileStep::DivideLands(n) => PileStep::Assign {
                        lands: matches!(step, PileStep::DivideLands(_)),
                        opponent: by,
                        count: cards.len().min(n as usize),
                        to_hand: false,
                    },
                    PileStep::BottomOpponent => PileStep::BottomSeparate(by),
                    _ => PileStep::Separate(by),
                };
                self.work.push(Work::Piles { cards, step });
                return Continue(());
            }
            // CR 608.2f. Allocate the revealed cards once.
            // A replaced entry never goes to hand as well.
            PileStep::AssignLand => {
                let land = if let Some(inp) = input.take() {
                    picked_cards(&inp)[0]
                } else {
                    let eligible: Vec<_> = cards
                        .iter()
                        .copied()
                        .filter(|&id| can_put_onto_battlefield(st, id, None))
                        .collect();
                    let pool = if eligible.is_empty() {
                        &cards
                    } else {
                        &eligible
                    };
                    if pool.len() == 1 {
                        pool[0]
                    } else {
                        let options = pool
                            .iter()
                            .copied()
                            .map(|card| OptionDesc::Card { card })
                            .collect();
                        self.work.push(Work::Piles {
                            cards,
                            step: PileStep::AssignLand,
                        });
                        return Break(Pause::AskOne(player, ChoiceKind::ChooseCards, options));
                    }
                };
                let moves = cards
                    .iter()
                    .copied()
                    .map(|id| {
                        move_to(
                            id,
                            if id == land {
                                CardDest::Battlefield { tapped: true }
                            } else {
                                CardDest::Hand
                            },
                        )
                    })
                    .collect();
                self.work.push(Work::FinishPiles(cards));
                self.queue_moves(moves);
                return Continue(());
            }
            PileStep::Assign {
                opponent,
                count,
                to_hand,
                ..
            } => {
                let picked = if count == cards.len() {
                    cards.clone()
                } else if let Some(inp) = input.take() {
                    picked_cards(&inp)
                } else {
                    let options = cards
                        .iter()
                        .map(|&card| OptionDesc::Card { card })
                        .collect();
                    self.work.push(Work::Piles {
                        cards,
                        step: PileStep::Assign {
                            opponent,
                            count,
                            to_hand,
                            lands,
                        },
                    });
                    return Break(Pause::Ask(
                        opponent,
                        ChoiceKind::ChooseFound { to_hand },
                        Primitive::PickN {
                            min: count,
                            max: count,
                        },
                        options,
                    ));
                };
                let (rest, grave): (Vec<_>, Vec<_>) = cards
                    .iter()
                    .copied()
                    .partition(|id| picked.contains(id) == to_hand);
                if grave.len() > 1 && !st.config.decision_version.orders_all_arrivals() {
                    self.work.push(Work::Piles {
                        cards,
                        step: PileStep::Order { rest, grave, lands },
                    });
                    return Continue(());
                }
                (rest, grave)
            }
            PileStep::Separate(separator) | PileStep::BottomSeparate(separator) => {
                let Some(inp) = input.take() else {
                    let options = cards
                        .iter()
                        .map(|&card| OptionDesc::Card { card })
                        .collect();
                    let max = cards.len();
                    self.work.push(Work::Piles { cards, step });
                    return Break(Pause::Ask(
                        separator,
                        ChoiceKind::SeparatePiles,
                        Primitive::PickN { min: 0, max },
                        options,
                    ));
                };
                let picked = picked_cards(&inp);
                // Use the public display order, not the order of clicks.
                let first = cards
                    .iter()
                    .copied()
                    .filter(|id| picked.contains(id))
                    .collect();
                self.work.push(Work::Piles {
                    cards,
                    step: if rest_to_bottom {
                        PileStep::BottomTake { separator, first }
                    } else {
                        PileStep::Take { separator, first }
                    },
                });
                return Continue(());
            }
            PileStep::Take { ref first, .. } | PileStep::BottomTake { ref first, .. } => {
                let Some(inp) = input.take() else {
                    let second = cards
                        .iter()
                        .copied()
                        .filter(|id| !first.contains(id))
                        .collect();
                    let options = vec![
                        OptionDesc::Pile {
                            cards: first.clone(),
                        },
                        OptionDesc::Pile { cards: second },
                    ];
                    self.work.push(Work::Piles { cards, step });
                    return Break(Pause::AskOne(player, ChoiceKind::TakePile, options));
                };
                let Some(OptionDesc::Pile { cards: hand }) = inp.picked_one() else {
                    unreachable!()
                };
                let other: Vec<_> = cards
                    .iter()
                    .copied()
                    .filter(|id| !hand.contains(id))
                    .collect();
                if rest_to_bottom {
                    self.work.push(Work::Piles {
                        cards,
                        step: PileStep::BottomOrder {
                            hand: hand.clone(),
                            bottom: other,
                        },
                    });
                    return Continue(());
                }
                let grave = other;
                if grave.len() > 1 && !st.config.decision_version.orders_all_arrivals() {
                    self.work.push(Work::Piles {
                        cards,
                        step: PileStep::Order {
                            rest: hand.clone(),
                            grave,
                            lands: false,
                        },
                    });
                    return Continue(());
                }
                (hand.clone(), grave)
            }
            PileStep::BottomOrder { hand, mut bottom } => {
                // CR 401.4, 700.3c. Only the controller sees the order.
                // The unchosen cards never change zones or identities.
                if bottom.len() > 1 {
                    let Some(inp) = input.take() else {
                        let options = bottom
                            .iter()
                            .map(|&card| OptionDesc::Card { card })
                            .collect();
                        self.work.push(Work::Piles {
                            cards,
                            step: PileStep::BottomOrder { hand, bottom },
                        });
                        return Break(Pause::Ask(
                            player,
                            ChoiceKind::OrderBottom,
                            Primitive::Order,
                            options,
                        ));
                    };
                    bottom = inp.order().iter().map(|&i| bottom[i]).collect();
                }
                if !bottom.is_empty() {
                    execute(
                        st,
                        GameAction::ArrangeLibrary {
                            player,
                            top: Vec::new(),
                            bottom,
                            random_bottom: false,
                        },
                    );
                }
                (hand, Vec::new())
            }
            PileStep::Order { rest, grave, .. } => {
                let Some(inp) = input.take() else {
                    let options = grave
                        .iter()
                        .map(|&card| OptionDesc::Card { card })
                        .collect();
                    self.work.push(Work::Piles {
                        cards,
                        step: PileStep::Order { rest, grave, lands },
                    });
                    return Break(Pause::Ask(
                        player,
                        ChoiceKind::OrderGraveyard,
                        Primitive::Order,
                        options,
                    ));
                };
                (rest, inp.order().iter().map(|&i| grave[i]).collect())
            }
        };
        self.work.push(Work::FinishPiles(cards));
        // CR 608.2f. One batch, even if the remainder
        // enters the battlefield. Neither a draw nor a mill.
        let dest = if lands {
            CardDest::Battlefield { tapped: true }
        } else {
            CardDest::Hand
        };
        let moves = rest
            .into_iter()
            .map(|id| move_to(id, dest))
            .chain(
                grave
                    .into_iter()
                    .map(|id| Proposed::moving(id, Zone::Graveyard, MoveCause::Rule)),
            )
            .collect();
        let apply = self.apply(st, moves);
        Break(Pause::push(apply))
    }
}
