//! CR 601.2h. Select objects and players for nonmana costs.

use super::*;

impl CastFrame {
    pub(super) fn choose_casualty(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        if let Some(answer) = input.take() {
            let Some(OptionDesc::Card { card }) = answer.picked_one() else {
                unreachable!("casualty payment")
            };
            self.pay_sacrifice.push(*card);
        }
        let prop = self.proposal(st);
        if self.pay_sacrifice.len() < prop.casualties {
            let options = self.casualty_choices(st, &prop);
            return Break(self.ask(
                ChoiceKind::Sacrifice,
                Primitive::PickN { min: 1, max: 1 },
                options,
            ));
        }
        self.stage = CastStage::ChooseAdditionalSacrifice;

        Continue(self)
    }

    pub(super) fn choose_sacrifice(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        let prop = self.proposal(st);
        let start = MOVE_CHOICES
            .iter()
            .position(|&stage| stage == self.stage)
            .unwrap();
        for &stage in &MOVE_CHOICES[start..] {
            // Payability counts these cards just like an ordinary
            // discard. The player never chooses them (CR 701.9b).
            if stage == CastStage::ChooseDiscard && prop.extra.discard_random {
                continue;
            }
            self.stage = stage;
            if stage == CastStage::ChooseGraveyardExile
                && let Some(n) = prop
                    .extra
                    .evidence()
                    .or_else(|| prop.extra.historic_minimum())
            {
                if let Some((kind, prim, options)) = self.exile_to_minimum(
                    st,
                    input.take(),
                    n,
                    prop.escape as usize,
                    prop.extra.historic_minimum().is_some(),
                ) {
                    return Break(self.ask(kind, prim, options));
                }
                continue;
            }
            if stage == CastStage::ChooseSacrifice && prop.extra.distinct_sacrifice_names {
                if let Some(inp) = input.take() {
                    let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                        unreachable!("sacrifice payment")
                    };
                    self.pay_sacrifice.push(*card);
                }
                let (kind, n, pool) = move_choice(st, p, &self.source, &prop, stage, self.x)
                    .expect("validated sacrifice");
                let prefix = prop.casualties + usize::from(prop.additional_sacrifice().is_some());
                let (reserved, picked) = self.pay_sacrifice.split_at(prefix);
                if picked.len() < n {
                    let mut pool = pool;
                    pool.retain(|id| !reserved.contains(id));
                    let names = crate::frames::mana::SacrificeNames::new(st, &pool);
                    let options = names
                        .next_choices(&pool, n, picked)
                        .into_iter()
                        .map(|card| OptionDesc::Card { card })
                        .collect();
                    return Break(self.ask(kind, Primitive::PickN { min: 1, max: 1 }, options));
                }
                continue;
            }
            if let Some(inp) = input.take() {
                let mut picks = inp.picked().into_iter().map(|o| match o {
                    OptionDesc::Card { card } => *card,
                    other => unreachable!("{other:?}"),
                });
                match stage {
                    CastStage::ChooseAdditionalSacrifice | CastStage::ChooseSacrifice => {
                        self.pay_sacrifice.extend(picks)
                    }
                    CastStage::ChooseRetrace | CastStage::ChooseDiscard => {
                        self.pay_discard.extend(picks)
                    }
                    CastStage::ChooseReturn => self.pay_return.extend(picks),
                    CastStage::ChooseBlight => self.pay_blight = picks.next(),
                    CastStage::ChooseLinkedCreature => self.pay_linked_creature = picks.next(),
                    CastStage::ChoosePermanentExile
                        if prop.extra.behold_exile.is_some()
                            || prop.extra.choose_permanent.is_some() =>
                    {
                        self.pay_behold = picks.next()
                    }
                    _ => self.pay_exile.extend(picks),
                }
            } else if let Some((kind, n, mut pool)) =
                move_choice(st, p, &self.source, &prop, stage, self.x)
            {
                if n == 0 {
                    continue;
                }
                if stage == CastStage::ChooseAdditionalSacrifice && prop.casualties > 0 {
                    pool.retain(|id| self.additional_fits(st, &prop, *id, &self.pay_sacrifice));
                }
                // CR 601.2h. A nonmoving choice can be made
                // before a separate sacrifice payment.
                if !self.pay_sacrifice.is_empty()
                    && !(stage == CastStage::ChoosePermanentExile
                        && prop.extra.choose_permanent.is_some())
                    && matches!(
                        stage,
                        CastStage::ChooseSacrifice
                            | CastStage::ChoosePermanentExile
                            | CastStage::ChooseReturn
                    )
                {
                    pool.retain(|id| !self.pay_sacrifice.contains(id));
                }
                if (prop.retrace || prop.permission_discard.is_some() || prop.extra.discard_another)
                    && matches!(stage, CastStage::ChooseDiscard | CastStage::ChooseExile)
                {
                    pool.retain(|id| !self.pay_discard.contains(id));
                }
                if stage == CastStage::ChooseEscape
                    || stage == CastStage::ChooseGraveyardExile && prop.extra.forage
                {
                    pool.retain(|id| !self.pay_exile.contains(id));
                }
                assert!(
                    pool.len() >= n,
                    "payment offered with too few eligible objects"
                );
                let max = if stage == CastStage::ChoosePermanentExile && prop.extra.craft_at_least()
                {
                    pool.len()
                } else {
                    n
                };
                let options = pool
                    .into_iter()
                    .map(|card| OptionDesc::Card { card })
                    .collect();
                return Break(self.ask(kind, Primitive::PickN { min: n, max }, options));
            }
        }
        self.stage = CastStage::ChooseTap;

        Continue(self)
    }

    pub(super) fn choose_tap(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        let prop = self.proposal(st);
        let this = cost_source(&self.source);
        let answer: Option<Vec<OptionDesc>> = input
            .take()
            .map(|inp| inp.picked().into_iter().cloned().collect());
        let declined = answer
            .as_ref()
            .is_some_and(|a| a.contains(&OptionDesc::Decline));
        let picked: Vec<ObjectId> = answer
            .unwrap_or_default()
            .into_iter()
            .filter_map(|o| match o {
                OptionDesc::Card { card } => Some(card),
                _ => None,
            })
            .collect();
        if let Some(cost) = prop.extra.untap {
            if cost == card_model::UntapCost::Symbol {
                self.pay_tap = vec![this];
            } else if picked.is_empty() {
                let options =
                    crate::frames::mana::untap_candidates(st, p, cost, this, prop.tap, &[])
                        .into_iter()
                        .map(|card| OptionDesc::Card { card })
                        .collect();
                return Break(self.ask(
                    ChoiceKind::Untap,
                    Primitive::PickN {
                        min: cost.count(),
                        max: cost.count(),
                    },
                    options,
                ));
            } else {
                self.pay_tap = picked;
            }
        } else if let Some(ch) = &prop.extra.tap_others {
            if picked.is_empty() {
                let pool = tap_candidates(st, p, ch, this, prop.tap);
                let n = ch.count as usize;
                assert!(
                    pool.len() >= n,
                    "payment offered with too few eligible objects"
                );
                let options = pool
                    .into_iter()
                    .map(|card| OptionDesc::Card { card })
                    .collect();
                return Break(self.ask(
                    ChoiceKind::TapForCost,
                    Primitive::PickN { min: n, max: n },
                    options,
                ));
            }
            self.pay_tap = picked;
        } else if let Some(n) = prop.extra.crew.or(prop.extra.saddle)
            && !declined
        {
            // CR 702.122a, 702.171a. Once the total is high
            // enough, the player may stop or tap more.
            self.pay_tap.extend(picked);
            let mut cands = tap_power_candidates(st, p, this, Some(&prop.extra));
            let power = |id: ObjectId| {
                cands
                    .iter()
                    .find(|(c, _)| *c == id)
                    .map_or(0, |(_, pw)| *pw)
            };
            let have: i64 = self.pay_tap.iter().map(|&id| i64::from(power(id))).sum();
            cands.retain(|(c, _)| !self.pay_tap.contains(c));
            let enough = have >= i64::from(n);
            {
                // Only a creature after which N can still be reached.
                let mut options: Vec<OptionDesc> = cands
                    .iter()
                    .filter(|(c, pw)| {
                        let rest: Vec<(ObjectId, i32)> =
                            cands.iter().filter(|(x, _)| x != c).copied().collect();
                        tap_power_reachable(n, have + i64::from(*pw), &rest)
                    })
                    .map(|(card, _)| OptionDesc::Card { card: *card })
                    .collect();
                if enough {
                    options.insert(0, OptionDesc::Decline);
                }
                if !options.is_empty() && !(enough && options.len() == 1) {
                    return Break(self.ask(
                        ChoiceKind::TapForCost,
                        Primitive::PickN { min: 1, max: 1 },
                        options,
                    ));
                }
            }
        }
        if prop.extra.opponent_gains_life > 0 {
            self.stage = CastStage::ChooseLifeRecipient;
        } else if prop.extra.remove_any.is_some() && self.source.spell().is_none() {
            self.stage = CastStage::ChooseCounters;
        } else {
            return Break(self.finish(st, prop, Vec::new(), None));
        }

        Continue(self)
    }

    pub(super) fn choose_life_recipient(
        self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        let prop = self.proposal(st);
        let amount = prop.extra.opponent_gains_life;
        let Some(answer) = input.take() else {
            let options: Vec<_> = life_recipients(st, p)
                .map(|player| OptionDesc::Player { player })
                .collect();
            assert!(!options.is_empty(), "no opponent can gain life");
            return Break(self.ask(
                ChoiceKind::OpponentGainsLife { amount },
                Primitive::PickN { min: 1, max: 1 },
                options,
            ));
        };
        let Some(OptionDesc::Player { player }) = answer.picked_one() else {
            unreachable!("eligible opponent")
        };
        Break(self.finish(st, prop, Vec::new(), Some(*player)))
    }

    pub(super) fn choose_counters(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        let prop = self.proposal(st);
        let pay = prop.extra.remove_any.as_ref().expect("counter payment");
        let mut choices = counter_choices(st, p, cost_source(&self.source), pay);
        let total = pay.count;
        if self.source.spell().is_some()
            && total == 1
            && (prop.casualties != 0 || prop.extra.sacrifice.is_some())
        {
            choices.retain(|&(object, kind, _)| {
                let projected = after_counter(st, object, kind);
                self.sacrifices_fit(&projected, &prop)
            });
        }

        if prop.extra.removes_x_from_one() {
            // Pick a holder before choosing a mixture of
            // kinds. A split across permanents is never legal.
            let holder = if let CastStage::CountersFrom(id) = self.stage {
                id
            } else if let Some(answer) = input.take() {
                let Some(OptionDesc::Card { card }) = answer.picked_one() else {
                    unreachable!("eligible permanent")
                };
                *card
            } else {
                let options: Vec<_> = counter_totals(st, &choices)
                    .into_iter()
                    .filter(|&(_, n)| n >= u64::from(total))
                    .map(|(card, _)| OptionDesc::Card { card })
                    .collect();
                if let [OptionDesc::Card { card }] = options.as_slice() {
                    *card
                } else {
                    assert!(!options.is_empty(), "counter payment unavailable");
                    return Break(self.ask(
                        ChoiceKind::ChooseCards,
                        Primitive::PickN { min: 1, max: 1 },
                        options,
                    ));
                }
            };
            self.stage = CastStage::CountersFrom(holder);
            choices.retain(|&(id, _, _)| id == holder);
        }
        let per_max: Vec<_> = choices.iter().map(|&(_, _, n)| n).collect();
        let have = per_max.iter().map(|&n| u64::from(n)).sum::<u64>();
        assert!(have >= u64::from(total), "counter payment unavailable");
        let shares = if let Some(inp) = input.take() {
            inp.allocation().to_vec()
        } else if have == u64::from(total) {
            per_max
        } else {
            let options = choices
                .iter()
                .map(|&(id, k, _)| OptionDesc::CounterShare {
                    from: Target::Object(id),
                    kind: Some(k),
                })
                .collect();
            return Break(self.ask(
                ChoiceKind::RemoveCounters,
                Primitive::Allocate {
                    total,
                    per_min: vec![0; choices.len()],
                    per_max,
                },
                options,
            ));
        };
        let removal = choices
            .into_iter()
            .zip(shares)
            .filter_map(|((id, k, _), n)| (n != 0).then_some((id, k, n)))
            .collect();
        if self.source.spell().is_some() {
            // CR 601.2h–i. Resume casting after replacements,
            // before any sacrifice. Even when this was the
            // last payment, the spell still has to become cast.
            self.stage = Self::sacrifice_stage(&prop);
            let payment = counter_removal(st, removal);
            return Break(Flow::Continue(vec![Frame::Cast(self), payment]));
        }
        Break(self.finish(st, prop, removal, None))
    }

    pub(super) fn choose_forage(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        let food = self.can_sacrifice_food(st);
        let grave = graveyard_cost_cards(st, p, None)
            .len()
            .saturating_sub(self.pay_exile.len())
            >= 3;
        let choice = match (food, grave) {
            (true, true) => {
                let Some(answer) = input.take() else {
                    return Break(
                        self.ask(
                            ChoiceKind::ChooseAdditionalCost,
                            Primitive::PickN { min: 1, max: 1 },
                            [true, false]
                                .map(|route| OptionDesc::PayCost {
                                    cost: Box::new(forage_price(route)),
                                })
                                .into(),
                        ),
                    );
                };
                let Some(OptionDesc::PayCost { cost }) = answer.picked_one() else {
                    unreachable!("forage price")
                };
                cost.sacrifice.is_some()
            }
            (false, false) => unreachable!("reserved a forage payment"),
            _ => food,
        };
        self.forage_food = Some(choice);
        self.stage = Self::sacrifice_stage(&self.proposal(st));

        Continue(self)
    }
}
