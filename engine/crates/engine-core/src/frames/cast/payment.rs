//! CR 601.2g–h. Activate mana abilities and allocate payments.

use super::*;

impl CastFrame {
    pub(super) fn pay_mana(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        if self.stage == CastStage::ChooseColorless {
            self.colorless_paid
                .push(input.take().expect("a mana substitution").allocation()[1]);
        }
        let mut selected = (self.stage == CastStage::SpendNonGeneric)
            .then(|| input.take().expect("a symbol allocation").allocation()[0]);
        // CR 601.2h: once we pick the cards we cannot activate
        // any more mana abilities. Move them with the other costs.
        let mut keep_delving = false;
        if self.stage == CastStage::Delve {
            let choice = input.take().expect("delve choice");
            let cards = choice.picked();
            keep_delving = !cards.is_empty();
            self.delved = Some(self.delved.unwrap_or(0) + cards.len() as u32);
            self.pay_exile.extend(cards.into_iter().map(|o| {
                let OptionDesc::Card { card } = o else {
                    unreachable!()
                };
                *card
            }));
        }
        let pick = input.as_ref().and_then(|i| i.picked_one());
        let finish = matches!(
            pick,
            Some(OptionDesc::FinishWithDelve | OptionDesc::UseManaPool)
        );
        if let Some(OptionDesc::PayBlackWithLife { symbols }) = pick {
            self.black_paid =
                core::num::NonZeroU32::new(self.black_paid.map_or(0, |n| n.get()) + symbols);
            *input = None;
            return Continue(self);
        }
        let started_payment = !self.convoked.is_empty() || self.black_paid.is_some();
        if finish {
            *input = None;
        }
        // CR 601.2f: total cost, locked in. CR 601.2g: mana abilities.
        let prop = self.proposal(st);
        let req = self.requirement(&prop);
        let payee = self.payee();
        // CR 702.51a / 702.126a: a creature or artifact tapped to pay one mana.
        let payment = match input.as_ref().and_then(|i| i.picked_one()) {
            Some(OptionDesc::TapToPay { source, mana }) => {
                let convoke = mana_payments(st, payee).0.creatures
                    && chars(st, *source).is(CardType::Creature);
                let waterbend = prop.extra.waterbend && self.source.spell().is_none();
                Some((*source, *mana, convoke, waterbend))
            }
            Some(OptionDesc::TapForGeneric { source, convoke }) => {
                Some((*source, None, *convoke, false))
            }
            Some(OptionDesc::Waterbend { source }) => Some((*source, None, false, true)),
            _ => None,
        };
        if let Some((source, mana, convoke, waterbend)) = payment {
            if waterbend {
                self.waterbent = core::num::NonZeroU32::new(
                    self.waterbent.map_or(1, |n| n.get().saturating_add(1)),
                );
            }
            *input = None;
            if convoke && let Some(object) = self.object {
                execute(
                    st,
                    GameAction::NoteConvoker {
                        object,
                        creature: source,
                    },
                );
            }
            execute(
                st,
                GameAction::Tap {
                    object: source,
                    cause: if waterbend {
                        crate::events::TapCause::Cost
                    } else {
                        crate::events::TapCause::Mana
                    },
                },
            );
            self.convoked.push((source, mana));
            return Continue(self);
        }
        if let Some(inp) = input.take() {
            let (source, mana, ability) = match inp.picked_one().cloned() {
                Some(OptionDesc::TapForMana {
                    source,
                    mana,
                    ability,
                }) => (source, mana, ability),
                // D-1142. The first type is not a choice.
                Some(OptionDesc::ActivateAbility { source, ability }) => {
                    (source, ManaType::Colorless, Some(ability))
                }
                Some(OptionDesc::ExileForMana {
                    source,
                    mana,
                    ability,
                }) => (source, mana, Some(ability)),
                _ => unreachable!(),
            };
            // CR 605.3b: the mana ability resolves at once (its own costs and
            // choices first, D-066); this frame carries on after.
            let g = self.remaining_goal(st, &prop, &req);
            return Break(crate::frames::mana::activate(
                st,
                p,
                Frame::Cast(self),
                source,
                Some(mana),
                ability,
                Some(g),
            ));
        }
        let pool = usable_pool(st, p, prop.spend_on(payee));
        let (base, source) = self.price_and_source(st, req);
        let mut specific = nongeneric_pool(st, p);
        let convert = source
            .filter(|_| self.colorless_paid.len() < 5 && base.specific[..5].iter().any(|n| *n > 0));
        let mut price = convert.map_or(base, |t| {
            substitution::best(base, self.colorless_paid.len(), &pool, &specific, t)
        });
        let from_pool = after_symbols(price, req.generic, &specific);
        // CR 601.2g. Mana can be available before
        // enough creatures have tapped for the other costs.
        let ready = prop.reserve_tapped().is_none_or(|cost| {
            crate::frames::mana::untap_candidates(
                st,
                p,
                cost,
                cost_source(&self.source),
                prop.tap,
                &[],
            )
            .len()
                >= cost.count()
        });
        // CR 601.2h. A full pool still permits direct
        // tap and life payments. Finishing ends these
        // choices before any optional delve selection.
        if ready
            && !finish
            && self.stage == CastStage::Pay
            && req.total() > 0
            && from_pool.payable_from(&pool)
        {
            let g = self.remaining_goal(st, &prop, &req);
            if (g.tap_pays.creatures || g.tap_pays.artifacts || g.tap_pays.waterbend)
                || (!g.spend_chosen
                    && req.specific[ManaType::Black.index()] > 0
                    && !crate::players::life_for_black(st, p).is_empty())
            {
                let mut options = pay_options(st, p, &g, true);
                if !options.is_empty() {
                    options.insert(0, OptionDesc::UseManaPool);
                    return Break(self.ask(
                        ChoiceKind::PayMana,
                        Primitive::PickN { min: 1, max: 1 },
                        options,
                    ));
                }
            }
        }
        // CR 702.66a–b. When the nongeneric mana is ready,
        // the player can still make more mana instead of using
        // cards. A full pool doesn't prevent voluntary delve.
        let evidence = prop.extra.evidence();
        if (self.stage == CastStage::Pay || keep_delving && evidence.is_some())
            && req.generic > 0
            && mana_payments(st, payee).1
        {
            let mut cards = graveyard_cost_cards(st, p, payee);
            if evidence.is_some() {
                cards.retain(|id| !self.pay_exile.contains(id));
            }
            // CR 702.66a, 701.61a. Delve can use the entire
            // graveyard if a Food will still be available.
            let reserve = if prop.extra.forage && !self.can_sacrifice_food(st) {
                3
            } else {
                prop.escape as usize
            };
            let evidence_cards = evidence.map_or(0, |n| {
                mana_value_reserve(st, &cards, n).expect("payable evidence")
            });
            let max = cards
                .len()
                .saturating_sub(reserve + evidence_cards)
                .min(req.generic as usize);
            let min = from_pool.total().saturating_sub(pool.total()) as usize;
            let nongeneric = ManaRequirement {
                generic: from_pool.generic - req.generic,
                ..from_pool
            };
            if max > 0 && min <= max && nongeneric.payable_from(&pool) {
                if min > 0 && !finish && self.stage == CastStage::Pay {
                    let g = self.remaining_goal(st, &prop, &req);
                    let mut options = pay_options(st, p, &g, started_payment);
                    if !options.is_empty() {
                        options.insert(0, OptionDesc::FinishWithDelve);
                        return Break(self.ask(
                            ChoiceKind::PayMana,
                            Primitive::PickN { min: 1, max: 1 },
                            options,
                        ));
                    }
                }
                self.stage = CastStage::Delve;
                // D-2386. Once a delve card has been chosen only
                // further disjoint payments may be offered.
                if let Some(n) = evidence {
                    let options = evidence::viable_picks(
                        st,
                        &cards,
                        n,
                        reserve + min.saturating_sub(1),
                        false,
                    );
                    return Break(self.ask(
                        ChoiceKind::Delve,
                        Primitive::PickN {
                            min: usize::from(min > 0),
                            max: 1,
                        },
                        options,
                    ));
                }
                return Break(
                    self.ask(
                        ChoiceKind::Delve,
                        Primitive::PickN { min, max },
                        cards
                            .into_iter()
                            .map(|card| OptionDesc::Card { card })
                            .collect(),
                    ),
                );
            }
        }
        if ready
            && from_pool.payable_from(&pool)
            && (!prop.extra.forage
                || graveyard_cost_cards(st, p, payee).len() >= 3
                || self.can_sacrifice_food(st))
            && (prop.escape == 0
                || graveyard_cost_cards(st, p, payee).len() >= prop.escape_reserve() as usize)
            && evidence.is_none_or(|n| {
                let mut cards = graveyard_cost_cards(st, p, payee);
                cards.retain(|id| !self.pay_exile.contains(id));
                mana_value_reserve(st, &cards, n)
                    .is_some_and(|count| cards.len() >= count + prop.escape as usize)
            })
        {
            if let Some(source) = convert {
                match substitution::choose(base, &mut self.colorless_paid, &pool, &specific, source)
                {
                    Ok(chosen) => price = chosen,
                    Err((mana, prim)) => {
                        self.stage = CastStage::ChooseColorless;
                        return Break(self.ask(
                            ChoiceKind::SpendMana { mana },
                            prim,
                            vec![OptionDesc::Mana { mana }, OptionDesc::Mana { mana: source }],
                        ));
                    }
                }
            }
            // CR 106.6, 601.2h. Each decision reserves exact
            // symbols before flexible ones. A shortage of this
            // type or of total capacity forces a minimum.
            for (position, (i, unit)) in st
                .player(p)
                .restricted_mana
                .iter()
                .enumerate()
                .filter(|(_, unit)| restriction(st, unit).cant_pay_generic)
                .enumerate()
            {
                let t = unit.mana;
                let j = t.index();
                specific.amounts[j] -= unit.amount;
                let n = if let Some(&(index, n)) = self.nongeneric.get(position) {
                    debug_assert_eq!(index, i as u32);
                    n
                } else {
                    let (min, max) =
                        symbol_range(price, req.generic, &specific, &pool, t, unit.amount);
                    let n = if let Some(n) = selected.take() {
                        n
                    } else if min < max
                        && (price.generic > req.generic
                            || unit.persistent
                            || !unit.origin.is_empty()
                            || specific.amounts[j] > 0
                            || spend_groups(st, p, prop.spend_on(payee), t)
                                .iter()
                                .any(|g| g.kind != PoolKind::Plain))
                    {
                        self.stage = CastStage::SpendNonGeneric;
                        return Break(self.ask(
                            ChoiceKind::SpendMana { mana: t },
                            Primitive::Allocate {
                                total: max,
                                per_min: vec![min, 0],
                                per_max: vec![max, max - min],
                            },
                            vec![
                                PoolKind::Restricted(i as u32).option(st, p, t),
                                OptionDesc::KeepMana,
                            ],
                        ));
                    } else {
                        max
                    };
                    self.nongeneric.push((i as u32, n));
                    n
                };
                credit_symbol(&mut price, t, n);
            }
            let req = price;
            match req.forced_generic(&pool) {
                Some(alloc) => {
                    self.generic = alloc;
                    self.stage = CastStage::Spend;
                    return Continue(self);
                }
                None => {
                    // CR 601.2h: the player picks which floating mana pays generic.
                    self.stage = CastStage::PayGeneric;
                    let left = req.generic_candidates(&pool);
                    let types: Vec<ManaType> = ManaType::ALL
                        .into_iter()
                        .filter(|t| left[t.index()] > 0)
                        .collect();
                    let options = types
                        .iter()
                        .map(|&mana| OptionDesc::Mana { mana })
                        .collect();
                    return Break(self.ask(
                        ChoiceKind::PayMana,
                        Primitive::Allocate {
                            total: req.generic,
                            per_min: vec![0; types.len()],
                            per_max: types.iter().map(|t| left[t.index()]).collect(),
                        },
                        options,
                    ));
                }
            }
        }
        let options = pay_options(
            st,
            p,
            &self.remaining_goal(st, &prop, &req),
            started_payment,
        );
        assert!(
            !options.is_empty(),
            "payment dead-ended (D-019 violated): {p:?} paying {req:?} for {:?} \
                         ({}); pool {pool:?}",
            self.source,
            st.objects
                .get(&cost_source(&self.source))
                .map_or("gone", |o| st.catalog.get(o.card).name.as_str()),
        );
        Break(self.ask(
            ChoiceKind::PayMana,
            Primitive::PickN { min: 1, max: 1 },
            options,
        ))
    }

    pub(super) fn pay_generic(mut self: Box<Self>, input: &mut Option<Input>) -> StageResult {
        let inp = input.take().expect("generic allocation");
        let mut alloc = [0u32; 6];
        for (i, &n) in inp.allocation().iter().enumerate() {
            let OptionDesc::Mana { mana } = inp.decision.options[i] else {
                unreachable!()
            };
            alloc[mana.index()] = n;
        }
        self.generic = alloc;
        self.stage = CastStage::Spend;

        Continue(self)
    }

    pub(super) fn spend_mana(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        // CR 601.2h, 106.6 (D-110): which floating mana of each type pays,
        // asked type by type where that is a real choice.
        let prop = self.proposal(st);
        let mut req = self.pool_price(st, self.requirement(&prop));
        for &(index, n) in &self.nongeneric {
            credit_symbol(
                &mut req,
                st.player(p).restricted_mana[index as usize].mana,
                n,
            );
        }
        let payee = self.payee();
        let need = |t: ManaType, generic: &[u32; 6]| req.specific[t.index()] + generic[t.index()];
        if let Some(inp) = input.take() {
            let ChoiceKind::SpendMana { mana: t } = inp.decision.kind else {
                unreachable!("a spend allocation")
            };
            let groups = spend_groups(st, p, prop.spend_on(payee), t);
            let picks: Vec<(PoolKind, u32)> = groups
                .iter()
                .zip(inp.allocation())
                .filter(|(_, n)| **n > 0)
                .map(|(g, &n)| (g.kind, n))
                .collect();
            self.spend.push((t, picks));
        }
        let open = ManaType::ALL.into_iter().find(|&t| {
            let n = need(t, &self.generic);
            n > 0
                && !self.spend.iter().any(|(x, _)| *x == t)
                && spend_is_a_choice(&spend_groups(st, p, prop.spend_on(payee), t), n)
        });
        let Some(t) = open else {
            self.stage = if prop.extra.remove_any.is_some() && self.source.spell().is_some() {
                // CR 601.2h. The creature can pay another
                // price once it has lost the chosen counter.
                CastStage::ChooseCounters
            } else if prop.extra.forage {
                CastStage::Forage
            } else {
                Self::sacrifice_stage(&prop)
            };
            return Continue(self);
        };
        let groups = spend_groups(st, p, prop.spend_on(payee), t);
        let options = groups.iter().map(|g| g.kind.option(st, p, t)).collect();
        let total = need(t, &self.generic);
        Break(self.ask(
            ChoiceKind::SpendMana { mana: t },
            Primitive::Allocate {
                total,
                per_min: vec![0; groups.len()],
                per_max: groups.iter().map(|g| g.amount).collect(),
            },
            options,
        ))
    }
}
