//! CR 122. Fix recipients, amounts and counter kinds for placement or removal.

use super::*;

pub(super) struct PutCountersAllPlan {
    pub(super) what: Selector,
    pub(super) controller: Option<u8>,
    pub(super) by_target: bool,
    pub(super) kind: card_model::CounterKind,
    pub(super) count: Amount,
}

impl ResolveFrame {
    pub(super) fn distribute_counters(
        &mut self,
        st: &GameState,
        k: usize,
        kind: card_model::CounterKind,
        count: &Amount,
    ) -> Vec<Proposed> {
        let count = self.amount(st, k, count);
        if count > 0 {
            self.work.push(Work::DistributeCounters { kind, count });
        }
        Vec::new()
    }

    pub(super) fn eval_adapt(&mut self, st: &mut GameState, k: usize, count: u32) -> Vec<Proposed> {
        let Some(object) = self.obj(st, k, ObjRef::This) else {
            return Vec::new();
        };
        let kind = card_model::CounterKind::PlusOne;
        if st.object(object).next_adapt {
            execute(
                st,
                GameAction::SetNextAdapt {
                    object,
                    active: false,
                },
            );
        } else if st.object(object).counters_of(kind) > 0 {
            return Vec::new();
        }
        vec![Proposed::PutCounters {
            from_effect: true,
            by: Some(self.controller),
            object,
            kind,
            count,
        }]
    }

    pub(super) fn eval_monstrosity(
        &mut self,
        st: &mut GameState,
        k: usize,
        n: Amount,
    ) -> Vec<Proposed> {
        let object = self.source;
        if !st
            .objects
            .get(&object)
            .is_some_and(|o| o.zone == Zone::Battlefield && o.monstrosity.is_none())
        {
            return Vec::new();
        }
        // CR 701.37a–c. The designation survives a
        // prohibition and refers to the original number.
        let count = self.amount(st, k, &n);
        self.work.push(Work::BecomeMonstrous { amount: count });
        if count == 0 {
            return Vec::new();
        }
        vec![Proposed::PutCounters {
            object,
            count,
            kind: card_model::CounterKind::PlusOne,
            by: Some(self.controller),
            from_effect: true,
        }]
    }

    pub(super) fn eval_add_lore_to_copies(
        &mut self,
        st: &mut GameState,
        max: u32,
    ) -> Vec<Proposed> {
        // CR 715.3. Check after entry, including any entry replacements.
        // The delayed ability still sees every token in the original note.
        let remaining = self
            .findable_noted(st)
            .into_iter()
            .rev()
            .filter(|&id| {
                st.object(id).zone == Zone::Battlefield
                    && st.object(id).is_token
                    && chars(st, id).has_subtype("Saga")
                    && crate::layers::can_put_counters(st, id, card_model::CounterKind::LORE)
            })
            .collect();
        self.work.push(Work::AddLoreToCopies {
            max,
            remaining,
            placements: Vec::new(),
        });
        Vec::new()
    }

    /// CR 701.56a, 702.62b. Every repetition starts from current
    /// control, ownership, counters and suspend abilities.
    pub(super) fn eval_time_travel(&mut self, st: &GameState) -> Vec<Proposed> {
        let mut remaining = self.matching(
            st,
            &Selector {
                controller: card_model::Who::You,
                ..Selector::default()
            },
        );
        remaining.retain(|&id| st.object(id).counters_of(card_model::CounterKind::TIME) > 0);
        remaining.extend(st.zones.exile.iter().copied().filter(|&id| {
            st.object(id).owner == self.controller
                && crate::triggers::suspend_condition(st, id, false)
        }));
        if !remaining.is_empty() {
            remaining.reverse();
            self.work.push(Work::TimeTravel {
                remaining,
                changes: Vec::new(),
            });
        }
        Vec::new()
    }

    pub(super) fn eval_adjust_counters(
        &mut self,
        st: &mut GameState,
        k: usize,
        each: bool,
        fixed: Option<card_model::CounterKind>,
    ) -> Vec<Proposed> {
        if let Some(target @ Target::Object(object)) = self.target_at(st, k, 0) {
            // D-2458, CR 608.2d. Without a counter of the specified
            // kind the only possible direction is addition.
            if let Some(kind) = fixed
                && st.object(object).counters_of(kind) == 0
            {
                if crate::frames::apply::can_place_counter(st, object, kind) {
                    return vec![add_existing_counter(self.controller, target, kind)];
                }
                return Vec::new();
            }
            let kinds: Vec<_> = st
                .object(object)
                .counters
                .iter()
                .rev()
                .filter_map(|(&kind, &count)| {
                    (count > 0
                        && fixed.is_none_or(|k| k == kind)
                        && (crate::layers::can_remove_counters(st, object, kind)
                            || crate::frames::apply::can_place_counter(st, object, kind)))
                    .then_some(kind)
                })
                .collect();
            if !kinds.is_empty() {
                self.work.push(Work::AdjustCounters {
                    object,
                    choose_one: !each && kinds.len() > 1,
                    kinds,
                    changes: Vec::new(),
                });
            }
        }
        Vec::new()
    }

    pub(super) fn eval_random_missing_counter(
        &mut self,
        st: &mut GameState,
        k: usize,
        mut kinds: Vec<card_model::CounterKind>,
    ) -> Vec<Proposed> {
        let Some(id) = self.obj(st, k, ObjRef::This) else {
            return Vec::new();
        };
        kinds.retain(|&kind| st.object(id).counters_of(kind) == 0);
        let kind = match kinds.as_slice() {
            [] => return Vec::new(),
            [only] => *only,
            _ => {
                let below = kinds.len() as u32;
                let crate::actions::ActionResult::Random(i) =
                    execute(st, GameAction::Random { below })
                else {
                    unreachable!("random counter kind")
                };
                kinds[i as usize]
            }
        };
        vec![add_existing_counter(
            self.controller,
            Target::Object(id),
            kind,
        )]
    }

    pub(super) fn eval_put_chosen_counter(
        &mut self,
        st: &mut GameState,
        k: usize,
        what: ObjRef,
        fixed: Option<card_model::CounterKind>,
        mut kinds: Vec<card_model::CounterKind>,
    ) -> Vec<Proposed> {
        let cards: Vec<_> = self
            .objs(st, k, what)
            .into_iter()
            .filter(|&id| st.object(id).zone == Zone::Battlefield)
            .collect();
        if let [id, others @ ..] = cards.as_slice() {
            // CR 608.2d, 614.6. One choice for the whole set of
            // tokens from a single creation. Check each placement
            // separately in Apply, including independent counters.
            let target = Target::Object(*id);
            kinds.retain(|&kind| {
                cards
                    .iter()
                    .any(|&id| crate::frames::apply::can_place_counter(st, id, kind))
            });
            if kinds.is_empty() {
                return fixed
                    .into_iter()
                    .map(|kind| add_existing_counter(self.controller, target, kind))
                    .collect();
            }
            self.work.push(Work::AddExistingCounter {
                target,
                others: others.iter().copied().map(Target::Object).collect(),
                fixed,
                kinds,
            });
        }
        Vec::new()
    }

    pub(super) fn eval_remove_among(
        &mut self,
        st: &GameState,
        k: usize,
        what: &Selector,
        kind: Option<card_model::CounterKind>,
        then: Box<Effect>,
    ) -> Vec<Proposed> {
        let what = crate::chosen::bind(what, &self.chosen);
        let before: Vec<_> = self
            .matching(st, &what)
            .into_iter()
            .flat_map(|id| {
                removable(st, Target::Object(id), kind)
                    .into_iter()
                    .map(move |(k, n)| (id, k, n))
            })
            .collect();
        self.work.push(Work::RemoveAmongForResult {
            k,
            chosen: (!before.is_empty()).then(Vec::new),
            before,
            then: Some(then),
        });
        Vec::new()
    }

    pub(super) fn eval_remove_chosen_for_result(
        &mut self,
        st: &mut GameState,
        k: usize,
        what: Selector,
        exile_owner: Option<PlayerRef>,
        kind: card_model::CounterKind,
        then: Box<Effect>,
    ) -> Vec<Proposed> {
        let pool = if let Some(owner) = exile_owner {
            // CR 122.1, 608.2d. Any matching card of the damaged
            // player, regardless of how it got to exile.
            let owner = self.player(st, k, owner);
            st.zones
                .exile
                .iter()
                .copied()
                .filter(|&id| {
                    let o = st.object(id);
                    Some(o.owner) == owner
                        && crate::copy::is_card(o)
                        && o.counters_of(kind) > 0
                        && crate::layers::can_remove_counters(st, id, kind)
                })
                .collect()
        } else {
            let what = crate::chosen::bind(&what, &self.chosen);
            self.matching(st, &what)
                .into_iter()
                .filter(|&object| !removable(st, Target::Object(object), Some(kind)).is_empty())
                .collect()
        };
        self.work.push(Work::ChooseRemoval {
            k,
            pool,
            one: exile_owner.is_some(),
            kind,
            then,
        });
        Vec::new()
    }

    pub(super) fn eval_remove_for_result(
        &mut self,
        st: &mut GameState,
        k: usize,
        from: ObjRef,
        kind: card_model::CounterKind,
        // The fixed, all and all-but forms use the same snapshot.
        count: impl FnOnce(u32) -> Option<u32>,
        then: Box<Effect>,
    ) -> Vec<Proposed> {
        if let Some(object) = self.obj(st, k, from)
            && let Some(o) = st
                .objects
                .get(&object)
                .filter(|o| o.zone == Zone::Battlefield)
        {
            let before = o.counters_of(kind);
            self.work.push(Work::CounterResult {
                k,
                kind,
                before: vec![(object, before)],
                then,
            });
            self.queue_effect(
                k,
                Effect::RemoveCounters {
                    from: card_model::CounterSubject::Object(from),
                    kind: Some(kind),
                    count: count(before).map(Amount::Fixed),
                    up_to: false,
                },
            );
        } else {
            self.work.push(Work::Outcome(0));
            self.work.push(Work::Eval { k, effect: then });
        }
        Vec::new()
    }

    pub(super) fn eval_remove_counters(
        &mut self,
        st: &mut GameState,
        k: usize,
        from: card_model::CounterSubject,
        kind: Option<card_model::CounterKind>,
        count: Option<Amount>,
        up_to: bool,
    ) -> Vec<Proposed> {
        let limit = count.as_ref().map(|a| self.amount(st, k, a));
        let mut events = Vec::new();
        for from in self.counter_recipients(st, k, &from) {
            let available = removable(st, from, kind);
            if up_to && limit.is_none() {
                if let Target::Object(id) = from
                    && !available.is_empty()
                {
                    self.work.push(Work::RemoveAmongForResult {
                        k,
                        before: available
                            .into_iter()
                            .map(|(kind, n)| (id, kind, n))
                            .collect(),
                        chosen: Some(Vec::new()),
                        then: None,
                    });
                }
                continue;
            }
            if let Some(limit) = limit {
                let have = available.iter().map(|(_, n)| u64::from(*n)).sum::<u64>();
                // CR 609.3. Do as much as possible without a
                // prompt if the result is forced.
                let total = have.min(u64::from(limit)) as u32;
                if total == 0 {
                    continue;
                }
                if up_to || (available.len() > 1 && have > u64::from(total)) {
                    // Card-db only permits a choice for a single
                    // recipient. Each share is bounded by what it has.
                    self.work.push(Work::RemoveCounters {
                        from,
                        available,
                        total,
                        up_to,
                    });
                    continue;
                }
            }
            events.extend(
                available
                    .into_iter()
                    .map(|(k, n)| remove_counters(from, k, limit.map_or(n, |l| l.min(n)))),
            );
        }
        events
    }

    pub(super) fn eval_put_counters_per_creature(
        &mut self,
        st: &mut GameState,
        what: Selector,
        by: card_model::CounterQuantity,
    ) -> Vec<Proposed> {
        // CR 608.2h. Determine every amount before proposing
        // the simultaneous placement to replacements.
        use card_model::CounterQuantity::*;
        let view = crate::layers::view(st);
        self.matching(st, &what)
            .into_iter()
            .filter_map(|object| {
                let c = view.get(&object)?;
                let count = match by {
                    PowerAboveBase => c.power_above_base(),
                    Power => c.power.unwrap_or(0).max(0) as u32,
                    Toughness => c.toughness.unwrap_or(0).max(0) as u32,
                };
                (count > 0).then_some(Proposed::PutCounters {
                    from_effect: true,
                    by: Some(self.controller),
                    object,
                    kind: card_model::CounterKind::PlusOne,
                    count,
                })
            })
            .collect()
    }

    pub(super) fn eval_put_counters_all(
        &mut self,
        st: &mut GameState,
        k: usize,
        PutCountersAllPlan {
            what,
            controller,
            by_target,
            kind,
            count,
        }: PutCountersAllPlan,
    ) -> Vec<Proposed> {
        let count = self.amount(st, k, &count);
        let mut set = self.matching(st, &what);
        let mut placer = self.controller;
        if let Some(slot) = controller {
            let Some(p) = self.player(st, k, PlayerRef::Target(slot)) else {
                return Vec::new();
            };
            set.retain(|&id| crate::layers::controller_of(st, id) == p);
            if by_target {
                placer = p;
            }
        }
        if self.noting.is_some() {
            self.noted.extend(set.iter().map(|&object| NotedCard {
                object,
                at: Zone::Battlefield,
                findable: true,
                before: None,
                was_source: false,
            }));
        }
        set.into_iter()
            .map(|object| Proposed::PutCounters {
                from_effect: true,
                by: Some(placer),
                object,
                kind,
                count,
            })
            .collect()
    }

    pub(super) fn eval_deferred_counters(
        &mut self,
        st: &mut GameState,
        k: usize,
        what: ObjRef,
        effect: Effect,
    ) -> Vec<Proposed> {
        // CR 122.8. Each ability reads its own counter list,
        // independent of other abilities reading the same list.
        let source = if matches!(effect, Effect::PutSourceCounters { .. }) {
            self.source_chars(st)
        } else {
            self.subject_chars(st)
        };
        let Some(departed) = source else {
            return Vec::new();
        };
        let Some(object) = self.obj(st, k, what) else {
            return Vec::new();
        };
        departed
            .counters
            .into_iter()
            .filter(|(_, n)| *n > 0)
            .map(|(kind, count)| Proposed::PutCounters {
                object,
                kind,
                count,
                by: Some(self.controller),
                from_effect: true,
            })
            .collect()
    }

    pub(super) fn eval_triggering_player_puts_counters(
        &mut self,
        st: &mut GameState,
        k: usize,
        kind: card_model::CounterKind,
        count: u32,
    ) -> Vec<Proposed> {
        let Some(by) = self.player(st, k, PlayerRef::TriggeringPlayer) else {
            return Vec::new();
        };
        let what = if self.ability.is_some_and(|id| {
            matches!(
                st.catalog.ability(id),
                AbilityDef::Triggered {
                    when: card_model::Trigger::WhileSuspended(_),
                    ..
                }
            )
        }) {
            ObjRef::ThisCard
        } else {
            ObjRef::This
        };
        self.obj(st, k, what)
            .into_iter()
            .map(|object| Proposed::PutCounters {
                from_effect: true,
                by: Some(by),
                object,
                kind,
                count,
            })
            .collect()
    }

    pub(super) fn eval_bolster(
        &mut self,
        st: &mut GameState,
        k: usize,
        n: Amount,
    ) -> Vec<Proposed> {
        // CR 701.39a. A choice, not a target. Compare current
        // toughness before considering counter replacements.
        let mut pool = Vec::new();
        let mut least = i32::MAX;
        for &id in &st.zones.battlefield {
            let c = crate::layers::chars(st, id);
            if c.controller != self.controller || !c.is(CardType::Creature) {
                continue;
            }
            let toughness = c.toughness.unwrap_or(0);
            if toughness < least {
                pool.clear();
                least = toughness;
            }
            if toughness == least {
                pool.push(id);
            }
        }
        self.work.push(Work::CounterRecipient {
            by: None,
            pool,
            kind: card_model::CounterKind::PlusOne,
            count: self.amount(st, k, &n),
            optional: false,
        });
        Vec::new()
    }
}
