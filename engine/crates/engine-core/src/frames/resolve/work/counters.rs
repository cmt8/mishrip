//! CR 122. Counter choices, removals, transfers and proposed placements.

use super::*;

pub(super) struct CounterRecipientStep {
    pub(super) by: Option<PlayerId>,
    pub(super) pool: Vec<ObjectId>,
    pub(super) kind: card_model::CounterKind,
    pub(super) count: u32,
    pub(super) optional: bool,
}

pub(super) struct ChooseRemovalStep {
    pub(super) k: usize,
    pub(super) pool: Vec<ObjectId>,
    pub(super) one: bool,
    pub(super) kind: card_model::CounterKind,
    pub(super) then: Box<Effect>,
}

impl ResolveFrame {
    pub(super) fn resume_distribute_counters(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        kind: card_model::CounterKind,
        count: u32,
    ) -> Progress {
        let player = self.controller;
        let cards = crate::layers::creatures_for_counters(st, player, kind);
        if cards.is_empty() {
            return Continue(());
        }
        let shares = if let Some(inp) = input.take() {
            inp.allocation().to_vec()
        } else if cards.len() == 1 {
            vec![count]
        } else {
            let n = cards.len();
            self.work.push(Work::DistributeCounters { kind, count });
            return Break(Pause::Ask(
                player,
                ChoiceKind::Divide {
                    kind: card_model::DivisionKind::Counters(kind),
                },
                Primitive::Allocate {
                    total: count,
                    per_min: vec![0; n],
                    per_max: vec![count; n],
                },
                cards
                    .into_iter()
                    .map(|card| OptionDesc::Card { card })
                    .collect(),
            ));
        };
        // A positive share chooses that creature. Counters
        // on all chosen creatures are put on together.
        let events = cards
            .into_iter()
            .zip(shares)
            .filter(|(_, n)| *n > 0)
            .map(|(object, count)| Proposed::PutCounters {
                from_effect: true,
                by: Some(player),
                object,
                kind,
                count,
            })
            .collect();
        let apply = self.apply(st, events);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_add_lore_to_copies(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        max: u32,
        mut remaining: Vec<ObjectId>,
        mut placements: Vec<Proposed>,
    ) -> Progress {
        let player = self.controller;
        if let Some(inp) = input.take() {
            let crate::decision::Response::Number(count) = inp.response else {
                unreachable!()
            };
            let object = remaining.pop().expect("chosen Saga");
            if count > 0 {
                placements.push(Proposed::PutCounters {
                    from_effect: true,
                    by: Some(player),
                    object,
                    kind: card_model::CounterKind::LORE,
                    count,
                });
            }
        }
        if let Some(&object) = remaining.last() {
            self.work.push(Work::AddLoreToCopies {
                max,
                remaining,
                placements,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseLore { object },
                Primitive::PickNumber { min: 0, max },
                Vec::new(),
            ));
        }
        if !placements.is_empty() {
            let apply = self.apply(st, placements);
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    pub(super) fn resume_choose_counter_recipients(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        pool: Vec<ObjectId>,
        kind: card_model::CounterKind,
        count: u32,
        limit: u8,
    ) -> Progress {
        let player = self.controller;
        if pool.is_empty() || !st.in_game(player) {
            return Continue(());
        }
        let Some(inp) = input.take() else {
            let max = usize::from(limit).min(pool.len());
            let options = pool.iter().map(|&card| OptionDesc::Card { card }).collect();
            self.work.push(Work::ChooseCounterRecipients {
                pool,
                kind,
                count,
                limit,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseCards,
                Primitive::PickN { min: 0, max },
                options,
            ));
        };
        let objects = picked_cards(&inp);
        if objects.is_empty() {
            return Continue(());
        }
        let apply = self.apply(
            st,
            objects
                .into_iter()
                .map(|object| Proposed::PutCounters {
                    from_effect: true,
                    by: Some(player),
                    object,
                    kind,
                    count,
                })
                .collect(),
        );
        Break(Pause::push(apply))
    }

    pub(super) fn resume_counter_recipient(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        CounterRecipientStep {
            by,
            pool,
            kind,
            count,
            optional,
        }: CounterRecipientStep,
    ) -> Progress {
        let player = by.unwrap_or(self.controller);
        if pool.is_empty() || !st.in_game(player) {
            return Continue(());
        }
        let object = if let Some(inp) = input.take() {
            let Some(&id) = picked_cards(&inp).first() else {
                return Continue(());
            };
            id
        } else if !optional && pool.len() == 1 {
            pool[0]
        } else {
            let options = pool.iter().map(|&card| OptionDesc::Card { card }).collect();
            self.work.push(Work::CounterRecipient {
                by,
                pool,
                kind,
                count,
                optional,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseCards,
                Primitive::PickN {
                    min: usize::from(!optional),
                    max: 1,
                },
                options,
            ));
        };
        // CR 608.2c. The link remembers the permanent
        // chosen, even if placing the counters is impossible.
        if self.noting.take().is_some() {
            self.noted.push(NotedCard {
                object,
                at: Zone::Battlefield,
                findable: true,
                before: None,
                was_source: object == self.source,
            });
        }
        if count == 0 {
            return Continue(());
        }
        let apply = self.apply(
            st,
            vec![Proposed::PutCounters {
                from_effect: true,
                by: Some(player),
                object,
                kind,
                count,
            }],
        );
        Break(Pause::push(apply))
    }

    /// CR 608.2d, 701.56a. Declining is always legal, even if
    /// only one direction of adjustment is available.
    pub(super) fn resume_time_travel(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut remaining: Vec<ObjectId>,
        mut changes: Vec<(ObjectId, bool)>,
    ) -> Progress {
        let kind = card_model::CounterKind::TIME;
        if let Some(inp) = input.take()
            && let Some(&OptionDesc::AdjustCounter { object, add, .. }) = inp.picked_one()
        {
            changes.push((object, add));
        }
        while let Some(object) = remaining.pop() {
            let mut options = Vec::new();
            if crate::layers::can_remove_counters(st, object, kind) {
                options.push(OptionDesc::AdjustCounter {
                    object,
                    kind,
                    add: false,
                });
            }
            if crate::frames::apply::can_place_counter(st, object, kind) {
                options.push(OptionDesc::AdjustCounter {
                    object,
                    kind,
                    add: true,
                });
            }
            if !options.is_empty() {
                self.work.push(Work::TimeTravel { remaining, changes });
                return Break(Pause::Ask(
                    self.controller,
                    ChoiceKind::AdjustCounter,
                    Primitive::PickN { min: 0, max: 1 },
                    options,
                ));
            }
        }
        if changes.is_empty() {
            return Continue(());
        }
        let events = changes
            .into_iter()
            .map(|(object, add)| {
                let target = Target::Object(object);
                if add {
                    add_existing_counter(self.controller, target, kind)
                } else {
                    remove_counters(target, kind, 1)
                }
            })
            .collect();
        let apply = self.apply(st, events);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_adjust_counters(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        object: ObjectId,
        mut kinds: Vec<card_model::CounterKind>,
        mut choose_one: bool,
        mut changes: Vec<(card_model::CounterKind, bool)>,
    ) -> Progress {
        let target = Target::Object(object);
        if let Some(inp) = input.take() {
            match *inp.picked_one().expect("one counter choice") {
                OptionDesc::ExistingCounter { kind, .. } if choose_one => {
                    kinds = vec![kind];
                    choose_one = false;
                }
                OptionDesc::AdjustCounter { kind, add, .. } if !choose_one => {
                    kinds.pop();
                    changes.push((kind, add));
                }
                _ => unreachable!("a counter or direction"),
            }
        }
        while let Some(&kind) = kinds.last() {
            let (question, options) = if choose_one {
                (
                    ChoiceKind::ChooseCounter,
                    kinds
                        .iter()
                        .rev()
                        .map(|&kind| OptionDesc::ExistingCounter { target, kind })
                        .collect(),
                )
            } else if !crate::layers::can_remove_counters(st, object, kind) {
                // CR 608.2d. Only addition is possible.
                kinds.pop();
                changes.push((kind, true));
                continue;
            } else if crate::frames::apply::can_place_counter(st, object, kind) {
                (
                    ChoiceKind::AdjustCounter,
                    [false, true]
                        .into_iter()
                        .map(|add| OptionDesc::AdjustCounter { object, kind, add })
                        .collect(),
                )
            } else {
                // CR 608.2d. Only removal is possible.
                kinds.pop();
                changes.push((kind, false));
                continue;
            };
            let controller = self.controller;
            self.work.push(Work::AdjustCounters {
                object,
                kinds,
                choose_one,
                changes,
            });
            return Break(Pause::AskOne(controller, question, options));
        }
        let events = changes
            .into_iter()
            .map(|(kind, add)| {
                if add {
                    add_existing_counter(self.controller, target, kind)
                } else {
                    remove_counters(target, kind, 1)
                }
            })
            .collect();
        let apply = self.apply(st, events);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_add_existing_counter(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        target: Target,
        others: Vec<Target>,
        fixed: Option<card_model::CounterKind>,
        kinds: Vec<card_model::CounterKind>,
    ) -> Progress {
        let Some(inp) = input.take() else {
            let controller = self.controller;
            let options = kinds
                .iter()
                .map(|&kind| OptionDesc::ExistingCounter { target, kind })
                .collect();
            self.work.push(Work::AddExistingCounter {
                target,
                others,
                fixed,
                kinds,
            });
            return Break(Pause::AskOne(
                controller,
                ChoiceKind::ChooseCounter,
                options,
            ));
        };
        let Some(&OptionDesc::ExistingCounter { kind, .. }) = inp.picked_one() else {
            unreachable!("expected a kind of counter for the chosen object or player");
        };
        // CR 603.2c. Both kinds belong to the same placement.
        let changes = core::iter::once(target)
            .chain(others)
            .flat_map(|to| fixed.into_iter().chain([kind]).map(move |k| (to, k)))
            .map(|(to, k)| add_existing_counter(self.controller, to, k))
            .collect();
        let apply = self.apply(st, changes);
        Break(Pause::push(apply))
    }

    pub(super) fn resume_move_counters(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut plan: CounterMoves,
    ) -> Progress {
        if let Some(answer) = input.take() {
            plan.record(answer);
        }
        if let Some((total, options)) = plan.choices.pop() {
            let controller = self.controller;
            let mut per_min = vec![0; options.len()];
            let mut per_max = vec![total; options.len()];
            // Every earlier kind can be declined. Only if
            // the last kind is reached with nothing moved
            // must one go to the sole destination.
            if plan.positive && plan.choices.is_empty() && plan.transfers.is_empty() {
                debug_assert_eq!(options.len(), 2);
                per_min[0] = 1;
                per_max[1] = total - 1;
            }
            self.work.push(Work::MoveCounters(plan));
            return Break(Pause::Ask(
                controller,
                ChoiceKind::MoveCounters,
                Primitive::Allocate {
                    total,
                    per_min,
                    per_max,
                },
                options,
            ));
        }
        let events = plan.events(self.controller);
        if !events.is_empty() {
            let apply = self.apply(st, events);
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    /// CR 107.1c, 608.2d, 608.2f. Keep a zero-to-capacity
    /// choice for every pair and submit all the removals together.
    pub(super) fn resume_remove_among(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        before: Vec<(ObjectId, card_model::CounterKind, u32)>,
        chosen: Option<Vec<u32>>,
        then: Option<Box<Effect>>,
    ) -> Progress {
        let Some(mut chosen) = chosen else {
            let Some(then) = then else {
                return Continue(());
            };
            // CR 122.2. A departure isn't a counter removal.
            let removed = before.into_iter().fold(0u32, |total, (id, kind, count)| {
                total.saturating_add(
                    st.objects
                        .get(&id)
                        .filter(|o| o.zone == Zone::Battlefield)
                        .map_or(0, |o| count.saturating_sub(o.counters_of(kind))),
                )
            });
            self.work.push(Work::Outcome(removed));
            self.work.push(Work::Eval { k, effect: then });
            return Continue(());
        };
        if let Some(inp) = input.take() {
            let crate::decision::Response::Allocate(mut shares) = inp.response else {
                unreachable!("validated allocation")
            };
            shares.pop(); // The last share is unused.
            chosen.extend(shares);
        }
        if chosen.len() < before.len() {
            // The allocation primitive has a u32 total. A board
            // exceeding it needs another prompt, not a truncated cap.
            let mut total = 0u32;
            let mut options = Vec::new();
            let mut per_max = Vec::new();
            for &(id, kind, n) in &before[chosen.len()..] {
                let Some(sum) = total.checked_add(n) else {
                    break;
                };
                total = sum;
                options.push(OptionDesc::CounterShare {
                    from: Target::Object(id),
                    kind: Some(kind),
                });
                per_max.push(n);
            }
            options.push(OptionDesc::UnusedShare);
            per_max.push(total);
            self.work.push(Work::RemoveAmongForResult {
                k,
                before,
                chosen: Some(chosen),
                then,
            });
            return Break(Pause::Ask(
                self.controller,
                ChoiceKind::RemoveCounters,
                Primitive::Allocate {
                    total,
                    per_min: vec![0; options.len()],
                    per_max,
                },
                options,
            ));
        }
        let events: Vec<_> = before
            .iter()
            .zip(chosen)
            .filter_map(|(&(id, kind, _), n)| {
                (n > 0).then_some(remove_counters(Target::Object(id), kind, n))
            })
            .collect();
        self.work.push(Work::RemoveAmongForResult {
            k,
            before,
            chosen: None,
            then,
        });
        if !events.is_empty() {
            let frame = self.apply(st, events);
            return Break(Pause::push(frame));
        }
        Continue(())
    }

    pub(super) fn resume_remove_counters(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        from: Target,
        available: Vec<(card_model::CounterKind, u32)>,
        total: u32,
        up_to: bool,
    ) -> Progress {
        if let Some(inp) = input.take() {
            let crate::decision::Response::Allocate(shares) = inp.response else {
                unreachable!("counter removal needs an allocation")
            };
            // The optional last share is unused. Remove all the
            // chosen counters as one event (CR 608.2f).
            let events: Vec<_> = available
                .into_iter()
                .zip(shares)
                .filter_map(|((kind, _), n)| (n > 0).then_some(remove_counters(from, kind, n)))
                .collect();
            if !events.is_empty() {
                let apply = self.apply(st, events);
                return Break(Pause::push(apply));
            }
        } else {
            let controller = self.controller;
            let (mut options, mut per_max): (Vec<_>, Vec<_>) = available
                .iter()
                .map(|&(kind, max)| {
                    (
                        OptionDesc::CounterShare {
                            from,
                            kind: Some(kind),
                        },
                        max.min(total),
                    )
                })
                .unzip();
            if up_to {
                options.push(OptionDesc::CounterShare { from, kind: None });
                per_max.push(total);
            }
            self.work.push(Work::RemoveCounters {
                from,
                available,
                total,
                up_to,
            });
            return Break(Pause::Ask(
                controller,
                ChoiceKind::RemoveCounters,
                Primitive::Allocate {
                    total,
                    per_min: vec![0; options.len()],
                    per_max,
                },
                options,
            ));
        }
        Continue(())
    }

    pub(super) fn resume_proliferate(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> Progress {
        // CR 614.6. Measure all positive placements in
        // this instruction, once per permanent, even if
        // several choices each put counters on it.
        if let Some(Work::PhaseProliferated { before }) = self.work.last_mut() {
            *before = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter_map(|id| {
                    let n = st
                        .object(id)
                        .counters
                        .values()
                        .copied()
                        .map(u64::from)
                        .sum::<u64>();
                    (n > 0).then_some((id, n))
                })
                .collect();
        }
        let player = self.controller;
        let mut frames = Vec::new();
        if let Some(inp) = input.take() {
            // A game saved at the original single choice.
            let Flow::Continue(more) = crate::frames::apply::proliferate(st, player, 1, Some(inp))
            else {
                unreachable!("a choice was already made")
            };
            frames.extend(more);
        } else {
            frames.push(Frame::Apply(ApplyFrame::new(
                st,
                vec![Proposed::Proliferate { player, times: 1 }],
            )));
        }
        Break(Pause::PushAll(frames))
    }

    pub(super) fn resume_choose_removal(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        ChooseRemovalStep {
            k,
            pool,
            one,
            kind,
            then,
        }: ChooseRemovalStep,
    ) -> Progress {
        let player = self.controller;
        if pool.is_empty() || !st.in_game(player) {
            self.work.push(Work::Outcome(0));
            self.work.push(Work::Eval { k, effect: then });
            return Continue(());
        }
        let Some(inp) = input.take() else {
            let max = if one { 1 } else { pool.len() };
            let options = pool.iter().map(|&card| OptionDesc::Card { card }).collect();
            self.work.push(Work::ChooseRemoval {
                k,
                pool,
                one,
                kind,
                then,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseCards,
                Primitive::PickN { min: 0, max },
                options,
            ));
        };
        let (before, events): (Vec<_>, Vec<_>) = picked_cards(&inp)
            .into_iter()
            .map(|id| {
                (
                    (id, st.object(id).counters_of(kind)),
                    remove_counters(Target::Object(id), kind, 1),
                )
            })
            .unzip();
        self.work.push(Work::CounterResult {
            k,
            kind,
            before,
            then,
        });
        if !events.is_empty() {
            let apply = self.apply(st, events);
            return Break(Pause::push(apply));
        }
        Continue(())
    }
}
