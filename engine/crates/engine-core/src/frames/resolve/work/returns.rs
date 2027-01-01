//! CR 400.7. Choose objects to return or move, with entry conditions and
//! the destination checked at the appropriate step.

use super::*;

pub(super) struct ChooseEntryStep {
    pub(super) cards: Vec<ObjectId>,
    pub(super) up_to: Option<usize>,
    pub(super) tapped: bool,
    pub(super) counters: Option<(card_model::CounterKind, u32)>,
    pub(super) entering: Vec<ContinuousEffect>,
}

impl ResolveFrame {
    pub(super) fn resume_choose_entry(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        ChooseEntryStep {
            cards,
            up_to,
            tapped,
            counters,
            entering,
        }: ChooseEntryStep,
    ) -> Progress {
        let p = self.controller;
        if !st.in_game(p) || cards.is_empty() {
            return Continue(());
        }
        let chosen = if let Some(inp) = input.take() {
            picked_cards(&inp)
        } else if cards.len() == 1 && up_to.is_none() {
            cards
        } else {
            let options = cards
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            let max = cards.len().min(up_to.unwrap_or(1));
            self.work.push(Work::ChooseEntry {
                cards,
                up_to,
                tapped,
                counters,
                entering,
            });
            return Break(Pause::Ask(
                p,
                ChoiceKind::ChooseCards,
                Primitive::PickN {
                    min: usize::from(up_to.is_none()),
                    max,
                },
                options,
            ));
        };
        self.return_targets(chosen, Some(p), &entering, counters, tapped);
        Continue(())
    }

    pub(super) fn resume_recover_milled(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        cards: Vec<Selector>,
        must: bool,
        up_to: Option<usize>,
    ) -> Progress {
        let p = self.controller;
        if !st.in_game(p) {
            return Continue(());
        }
        let chosen: Vec<ObjectId> = if let Some(inp) = input.take() {
            inp.picked()
                .into_iter()
                .map(|o| match o {
                    OptionDesc::Card { card } => *card,
                    _ => unreachable!(),
                })
                .collect()
        } else {
            let options: Vec<_> = self
                .findable_noted(st)
                .into_iter()
                .filter(|&id| self.fits(st, id, &cards))
                .map(|card| OptionDesc::Card { card })
                .collect();
            match options.as_slice() {
                [] => Vec::new(),
                [OptionDesc::Card { card }] if must => vec![*card],
                _ => {
                    let max = up_to.unwrap_or(1).min(options.len());
                    self.work.push(Work::RecoverMilled { cards, must, up_to });
                    return Break(Pause::Ask(
                        p,
                        ChoiceKind::ChooseCards,
                        Primitive::PickN {
                            min: usize::from(must),
                            max,
                        },
                        options,
                    ));
                }
            }
        };
        // D-1825. Consume the mill results after the choice,
        // even on decline or with no eligible cards. settle
        // keeps only successful moves to hand and their
        // last public characteristics (CR 608.2h, 614.6).
        if self.noting.is_some() {
            self.noted.clear();
        }
        if chosen.is_empty() {
            return Continue(());
        }
        let apply = self.apply(
            st,
            chosen
                .into_iter()
                .map(|card| Proposed::moving(card, Zone::Hand, MoveCause::Rule))
                .collect(),
        );
        Break(Pause::push(apply))
    }

    pub(super) fn resume_tap_entrant(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        player: PlayerId,
        entrant: ObjectId,
        unpaid: Box<Effect>,
    ) -> Progress {
        let payable = st.in_game(player)
            && st
                .objects
                .get(&entrant)
                .is_some_and(|o| o.zone == Zone::Battlefield && !o.tapped);
        if payable && input.is_none() {
            self.work.push(Work::TapEntrant {
                k,
                player,
                entrant,
                unpaid,
            });
            return Break(Pause::AskOne(
                player,
                ChoiceKind::PayUnlessCost,
                vec![OptionDesc::Accept, OptionDesc::Decline],
            ));
        }
        let paid = payable
            && input
                .take()
                .is_some_and(|i| matches!(i.picked_one(), Some(OptionDesc::Accept)));
        st.emit(Event::UnlessPaid {
            player,
            object: self.object.expect("started"),
            paid,
        });
        if paid {
            execute(
                st,
                GameAction::Tap {
                    object: entrant,
                    cause: crate::events::TapCause::Cost,
                },
            );
        } else {
            self.work.push(Work::Eval { k, effect: unpaid });
        }
        Continue(())
    }

    pub(super) fn resume_repeat_exile_return(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        again: u32,
    ) -> Progress {
        let player = self.controller;
        if !st.in_game(player) {
            return Continue(());
        }
        let Some(inp) = input.take() else {
            let options: Vec<_> = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| {
                    let c = chars(st, id);
                    c.controller == player && c.is(CardType::Creature)
                })
                .map(|card| OptionDesc::Card { card })
                .collect();
            // No possible changes in the remaining passes.
            if options.is_empty() {
                return Continue(());
            }
            let max = options.len();
            self.work.push(Work::RepeatExileReturn(again));
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseCards,
                Primitive::PickN { min: 0, max },
                options,
            ));
        };
        if again > 0 {
            self.work.push(Work::RepeatExileReturn(again - 1));
        }
        let cards = picked_cards(&inp);
        if cards.is_empty() {
            return Continue(());
        }
        self.noted.clear();
        self.noting = Some(Noting {
            tokens_from: st.next_card_instance,
            only_to: Some(Zone::Exile),
            follow_actual: false,
            count_permanents: false,
        });
        self.work.push(Work::ReturnNotedExiles);
        self.work.push(Work::EndNote);
        let moves = cards
            .into_iter()
            .map(|id| move_to(id, CardDest::Exile))
            .collect();
        let apply = self.apply(st, moves);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_move(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut moves: Vec<Proposed>,
        mut checked: usize,
    ) -> Progress {
        if let Some(inp) = input.take() {
            let host = crate::frames::apply::chosen_host(&inp);
            if let Some(Proposed::Move { attach_to, .. }) = moves.get_mut(checked) {
                *attach_to = Some(host);
            }
            checked += 1;
        }
        while checked < moves.len() {
            let Some((chooser, mut hosts)) = crate::replacement::aura_hosts(st, &moves[checked])
            else {
                checked += 1;
                continue;
            };
            match hosts.len() {
                // CR 303.4g: with nothing to enchant it stays where it is.
                0 => {
                    moves.remove(checked);
                }
                1 => {
                    if let Proposed::Move { attach_to, .. } = &mut moves[checked] {
                        *attach_to = hosts.pop();
                    }
                    checked += 1;
                }
                // CR 303.4f: the player putting it onto the battlefield chooses.
                _ => {
                    let options = hosts
                        .into_iter()
                        .map(crate::frames::apply::host_option)
                        .collect();
                    self.work.push(Work::Move { moves, checked });
                    return Break(Pause::AskOne(chooser, ChoiceKind::AuraHost, options));
                }
            }
        }
        if !moves.is_empty() {
            let apply = self.apply(st, moves);
            return Break(Pause::push(apply));
        }
        Continue(())
    }
}
