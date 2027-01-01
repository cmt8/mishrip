//! CR 601.2b. Choose X and any granted additional costs.

use super::*;

impl CastFrame {
    pub(super) fn choose_x(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        // CR 107.3a / 601.2b: announce X; bounded by what can be paid.
        let mut prop = self.proposal(st);
        // CR 107.3a: an X in the mana cost, or in an additional cost ("pay X
        // life").
        if let Some(value) = prop.priced_x
            && let CastSource::Ability { ability, .. } = &self.source
            && st.catalog.ability(*ability).encore_at_mana_value()
        {
            // CR 107.3. This activation defines X itself.
            self.x = value;
        } else if prop.cost.as_ref().is_some_and(|c| c.has_x())
            || prop.extra.life_x
            || prop.extra.exile_x()
            || prop.extra.choice_x.is_some()
            || prop.extra.remove_x_counters.is_some()
        {
            if let Some(inp) = input.take() {
                let x = if let Response::Number(x) = inp.response {
                    x
                } else if let Some(OptionDesc::AnnounceX { value }) = inp.picked_one() {
                    *value
                } else {
                    unreachable!()
                };
                // Set X before targeting so every later check,
                // including the final price, sees the chosen value.
                if !prop.reductions.0.is_empty()
                    || self.target_life.is_some() && self.source.spell().is_some()
                    || matches!(inp.response, Response::Pick(_))
                {
                    execute(
                        st,
                        GameAction::SetStackChoices {
                            object: self.object.expect("announced"),
                            modes: self.modes.clone(),
                            x,
                            targets: self.targets.clone(),
                            target_gaps: self.target_gaps.clone(),
                        },
                    );
                }
                let tax = prop.reductions.tax_at(self.tax, x);
                if tax != self.tax {
                    self.commander_component.get_or_insert(self.tax);
                    self.tax = tax;
                }
                self.discount = prop.reductions.at(self.discount, x);
                self.x = x;
                st.emit(Event::XChosen {
                    object: self.object.unwrap(),
                    x,
                });
            } else {
                if prop.extra.blights_x() {
                    // CR 107.3a. The maximum considers every creature,
                    // independently of which one can pay. X changes
                    // neither the mana price nor the number of payers.
                    let max = st
                        .zones
                        .battlefield
                        .iter()
                        .filter_map(|&id| {
                            let c = chars(st, id);
                            (c.controller == p && c.is(CardType::Creature)).then_some(c.toughness?)
                        })
                        .max()
                        .unwrap_or(0)
                        .max(0) as u32;
                    return Break(self.ask(
                        ChoiceKind::ChooseX,
                        Primitive::PickNumber { min: 0, max },
                        Vec::new(),
                    ));
                }
                let mut max = 0;
                let payee = self.payee();
                let life = prop.extra.life;
                let grant_limit =
                    Proposal::x_ceiling(st, p, &self.priced_source(), prop.permission_limit);
                let limits = prop.x_requirements(st, p, &self.priced_source());
                if prop.extra.pays_energy_x() || prop.extra.removes_x_from_permanents() {
                    // D-952, D-1676, D-2404. A target can supply
                    // a sparse set. Otherwise a smaller number
                    // is payable from the same pool of counters.
                    if let Some(values) = prop.target_values(st, p, &self.source) {
                        let options = values
                            .into_iter()
                            .filter(|&x| self.choice_x_price(st, &prop, x))
                            .map(|value| OptionDesc::AnnounceX { value })
                            .collect();
                        return Break(self.ask(
                            ChoiceKind::ChooseX,
                            Primitive::PickN { min: 1, max: 1 },
                            options,
                        ));
                    }
                    let mut high = if prop.extra.removes_x_from_permanents() {
                        let mut price = prop.extra.clone();
                        price.set_choice_count(u32::MAX);
                        let choices = counter_choices(
                            st,
                            p,
                            cost_source(&self.source),
                            price.remove_any.as_deref().expect("counter payment"),
                        );
                        let counts = counter_totals(st, &choices)
                            .into_iter()
                            .map(|(_, n)| u32::try_from(n).unwrap_or(u32::MAX));
                        if prop.extra.removes_x_from_one() {
                            counts.max().unwrap_or(0)
                        } else {
                            counts.fold(0, u32::saturating_add)
                        }
                    } else {
                        st.player(p).counters_of(card_model::CounterKind::ENERGY)
                    };
                    while max < high {
                        let mid = max + (high - max).div_ceil(2);
                        if self.choice_x_price(st, &prop, mid) {
                            max = mid;
                        } else {
                            high = mid - 1;
                        }
                    }
                    return Break(self.ask(
                        ChoiceKind::ChooseX,
                        Primitive::PickNumber { min: 0, max },
                        Vec::new(),
                    ));
                }
                if prop.extra.pays_object_mana_value_x() {
                    let options = prop
                        .object_mana_values(st, p, &self.source, self.tax, self.discount)
                        .into_iter()
                        .filter(|&x| {
                            self.target_life.is_none() || self.choice_x_price(st, &prop, x)
                        })
                        .filter(|&value| value <= grant_limit && limits.permits(value))
                        .map(|value| OptionDesc::AnnounceX { value })
                        .collect();
                    return Break(self.ask(
                        ChoiceKind::ChooseX,
                        Primitive::PickN { min: 1, max: 1 },
                        options,
                    ));
                }
                // Price exact mana-value options independently.
                // The cheapest legal object may not be a creature.
                if self.target_life.is_some()
                    && let Some(values) = prop.target_values(st, p, &self.source)
                {
                    let options = values
                        .into_iter()
                        .filter(|&x| x <= grant_limit)
                        .filter(|&x| {
                            if !limits.permits(x) {
                                return false;
                            }
                            let discount = self.discount;
                            let tax = self.tax;
                            self.tax = prop.reductions.tax_at(tax, x);
                            self.discount = prop.reductions.at(discount, x);
                            let req = total(&prop.cost, x, self.tax, self.discount);
                            let mut g = goal(st, &self.source, &prop, payee, &req, x);
                            g.priced_x = Some(x);
                            let ok = self.priced_goal(
                                st,
                                &prop,
                                x,
                                &g,
                                &phyrexian_groups(prop.cost.as_ref()),
                                false,
                            );
                            self.discount = discount;
                            self.tax = tax;
                            ok
                        })
                        .map(|value| OptionDesc::AnnounceX { value })
                        .collect();
                    return Break(self.ask(
                        ChoiceKind::ChooseX,
                        Primitive::PickN { min: 1, max: 1 },
                        options,
                    ));
                }
                let target_starts = self.target_x_starts(st, &prop);
                let minimum = if prop.extra.positive_x {
                    1
                } else if !target_starts.is_empty()
                    || self.can_discount_x(st, &prop)
                    || !prop.reductions.0.is_empty()
                {
                    let req = total(&prop.cost, 0, self.tax, self.discount);
                    let g = goal(st, &self.source, &prop, payee, &req, 0);
                    u32::from(!self.priced_goal(
                        st,
                        &prop,
                        0,
                        &g,
                        &phyrexian_groups(prop.cost.as_ref()),
                        false,
                    ))
                } else {
                    0
                };
                let floor = ActivationDiscount::best(st, p, &self.source, 0).minimum_one;
                // CR 107.3a: each point of X needs another matching
                // card. The spell itself is on the stack by now.
                let mut limit = if prop.extra.exile_x() {
                    let count = move_choice(
                        st,
                        p,
                        &self.source,
                        &prop,
                        CastStage::ChooseGraveyardExile,
                        0,
                    )
                    .expect("X exiles cards")
                    .2
                    .len() as u32;
                    if prop.escape > 0 {
                        count.min(
                            (graveyard_cost_cards(st, p, payee).len() as u32)
                                .saturating_sub(prop.escape),
                        )
                    } else {
                        count
                    }
                } else {
                    u32::MAX
                };
                limit = limit.min(grant_limit);
                // D-019, D-192. The modes are fixed before X.
                // Each "X targets" in them needs X distinct
                // legal candidates. "Up to X" needs none.
                if let Some(body) = &prop.body {
                    for &m in &self.modes {
                        let mode = &body.modes()[m as usize];
                        if mode.variable_targets() == Some(card_model::VariableTargets::ExactlyX) {
                            let legal = target_life::before_x(
                                st,
                                &mode.targets[0],
                                p,
                                self.object,
                                ability_source(st, &self.source),
                            );
                            limit = limit.min(legal.len() as u32);
                        }
                    }
                }
                // CR 601.2b, 800.4a (2026-11-06). A limit on the
                // announced X counts surviving players now, not on resolution.
                if self.source.spell().is_some()
                    && abilities(st, self.object.expect("announced"))
                        .iter()
                        .any(|(_, a)| matches!(a, AbilityDef::XMaxPlayers))
                {
                    limit = limit.min(st.players_in_game() as u32);
                }
                if prop.extra.choice_x.is_some() {
                    // No payment can require more objects than
                    // the game contains. Test the exact matching
                    // set and its competition with mana below.
                    limit = limit.min(st.objects.len() as u32);
                }
                if limit == u32::MAX && !prop.extra.life_x && prop.extra.remove_x_counters.is_none()
                {
                    // Count every potential delve card in the bound.
                    let open = ManaRequirement {
                        generic: u32::MAX,
                        ..Default::default()
                    };
                    let mut g = goal(st, &self.source, &prop, payee, &open, u32::MAX);
                    // The upper bound must include mana that only
                    // becomes available at higher X.
                    g.priced_x = Some(u32::MAX);
                    let bound = prop
                        .reductions
                        .discounts()
                        .fold(self.discount, |n, (_, by)| n.saturating_add(by));
                    limit = crate::frames::mana::finite_x_limit(st, p, &g, bound);
                }
                // CR 702.180a. A large power can make
                // many X values cost exactly the same as
                // zero. Skip just this constant prefix.
                if self.harmonize.is_some()
                    && prop.reductions.0.is_empty()
                    && self.target_life.is_none()
                    && prop.extra.only_mana()
                    && let Some(price) = &prop.cost
                {
                    let xs = price
                        .symbols
                        .iter()
                        .filter(|&&sym| sym == card_model::ManaSymbol::X)
                        .count() as u32;
                    let fixed = requirement(&prop.cost, 0).generic.saturating_add(self.tax);
                    if let Some(free) = self.discount.saturating_sub(fixed).checked_div(xs) {
                        max = free.min(limit);
                    }
                }
                let discount = self.discount;
                let tax = self.tax;
                let mut start = limits.next(minimum);
                let mut payable = Vec::new();
                while max < limit {
                    if prop.extra.choice_x.is_some() {
                        prop.extra.set_choice_count(max + 1);
                        if !extra_payable(st, p, &self.source, &prop) {
                            break;
                        }
                    }
                    // CR 119.4: no more life than they have.
                    if prop.extra.life_x {
                        prop.extra.life = life.saturating_add(max + 1);
                        if !can_pay_price_life(st, p, prop.extra.life, self.payee()) {
                            break;
                        }
                    }
                    // CR 606.6: no more counters than it has.
                    if let Some(kind) = prop.extra.remove_x_counters {
                        let have = st
                            .objects
                            .get(&cost_source(&self.source))
                            .filter(|o| crate::layers::can_remove_counters(st, o.id, kind))
                            .map_or(0, |o| o.counters_of(kind));
                        if have.saturating_add(prop.loyalty_increase) < max + 1 {
                            break;
                        }
                        prop.net_counter_cost(kind, max + 1);
                    }
                    self.tax = prop.reductions.tax_at(tax, max + 1);
                    self.discount = prop.reductions.at(discount, max + 1);
                    let mut req = total(&prop.cost, max + 1, self.tax, self.discount);
                    if prop.extra.spend_x_color.is_some() && self.target_life.is_none() {
                        if floor && req.total() == 0 {
                            req.generic = 1;
                        }
                        assert!(prop.restrict_payment(&mut req, self.tax));
                    }
                    let mut g = goal(st, &self.source, &prop, payee, &req, max + 1);
                    g.priced_x = Some(max + 1);
                    if !self.priced_goal(
                        st,
                        &prop,
                        max + 1,
                        &g,
                        &phyrexian_groups(prop.cost.as_ref()),
                        floor && requirement(&prop.cost, max + 1).generic > 0,
                    ) {
                        if let Some(next) = prop
                            .reductions
                            .starts()
                            .chain(target_starts.iter().copied())
                            .filter(|&n| n > max + 1 && n <= limit)
                            .min()
                        {
                            // Record the payable run, skipping
                            // the gap without enumerating it.
                            if start <= max {
                                payable.push(start..=max);
                            }
                            start = limits.next(next);
                            max = next - 1;
                            continue;
                        }
                        break;
                    }
                    max += 1;
                }
                self.discount = discount;
                self.tax = tax;
                let parity = limits.parity;
                let values = prop.target_values(st, p, &self.source);
                if values.is_some()
                    || parity.is_some()
                    || !limits.excluded.is_empty()
                    || !payable.is_empty()
                {
                    payable.push(start..=max);
                    // D-784. A noncontiguous choice uses the same
                    // discrete menu as exact-value targets.
                    let options = match values {
                        Some(values) => values
                            .into_iter()
                            .take_while(|x| *x <= max)
                            .filter(|x| limits.permits(*x) && payable.iter().any(|r| r.contains(x)))
                            .map(|value| OptionDesc::AnnounceX { value })
                            .collect(),
                        None => payable
                            .into_iter()
                            .flatten()
                            .filter(|x| limits.permits(*x))
                            .map(|value| OptionDesc::AnnounceX { value })
                            .collect(),
                    };
                    return Break(self.ask(
                        ChoiceKind::ChooseX,
                        Primitive::PickN { min: 1, max: 1 },
                        options,
                    ));
                }
                return Break(self.ask(
                    ChoiceKind::ChooseX,
                    Primitive::PickNumber { min: start, max },
                    Vec::new(),
                ));
            }
        }
        self.stage = if self
            .stack_cast_grant(st, &card_model::Trigger::EntersOffspring, 0)
            .is_some()
        {
            CastStage::GrantedOffspring(0)
        } else if self.replicate_grant(st, 0).is_some() {
            CastStage::GrantedReplicate(0)
        } else {
            self.casualty_stage(st, &prop)
        };

        Continue(self)
    }

    pub(super) fn granted_offspring(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
        index: usize,
    ) -> StageResult {
        let Some((grant, cost)) = self.offspring_grant(st, index) else {
            self.stage = if self.replicate_grant(st, 0).is_some() {
                CastStage::GrantedReplicate(0)
            } else {
                self.casualty_stage(st, &self.proposal(st))
            };
            return Continue(self);
        };
        if let Some(answer) = input.take() {
            if answer.response == Response::Number(1) {
                let object = self.object.expect("announced spell");
                execute(st, GameAction::NoteGrantedOffspring { object, grant });
                self.add_granted_mana(st, object, cost);
            }
        } else if self.can_pay_offspring(st, &cost) {
            let card = ObjectId(grant.gained_from.expect("offspring grant"));
            return Break(self.ask(
                ChoiceKind::PayOptionalCost(card_model::OptionalCostKind::Offspring),
                Primitive::PickNumber { min: 0, max: 1 },
                vec![
                    OptionDesc::Card { card },
                    OptionDesc::PayCost {
                        cost: Box::new(Cost {
                            mana: Some(cost),
                            ..Cost::default()
                        }),
                    },
                ],
            ));
        }
        self.stage = CastStage::GrantedOffspring(index + 1);

        Continue(self)
    }

    pub(super) fn granted_replicate(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
        i: usize,
    ) -> StageResult {
        let Some((grant, unit)) = self.replicate_grant(st, i) else {
            self.stage = self.casualty_stage(st, &self.proposal(st));
            return Continue(self);
        };
        if let Some(inp) = input.take() {
            let Response::Number(n) = inp.response else {
                unreachable!()
            };
            self.record_replicate(st, grant, unit, n);
            self.stage = CastStage::GrantedReplicate(i + 1);
            return Continue(self);
        }
        let max = self.replicate_limit(st, &unit);
        // Every remaining grant has the same unit price.
        if max == 0 {
            self.stage = self.casualty_stage(st, &self.proposal(st));
            return Continue(self);
        }
        let card = ObjectId(grant.gained_from.expect("stack grant"));
        Break(self.ask(
            ChoiceKind::PayOptionalCost(card_model::OptionalCostKind::Replicate(0)),
            Primitive::PickNumber { min: 0, max },
            vec![OptionDesc::Card { card }],
        ))
    }

    pub(super) fn granted_casualty(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
        index: usize,
    ) -> StageResult {
        let mut prop = self.proposal(st);
        let Some(grant) = self.stack_cast_grant(st, &card_model::Trigger::CastThisCasualty, index)
        else {
            self.stage = prop.color_stage();
            return Continue(self);
        };
        if let Some(answer) = input.take() {
            if answer.response == Response::Number(1) {
                let object = self.object.expect("announced spell");
                execute(st, GameAction::NoteGrantedCasualty { object, grant });
                st.emit(Event::AdditionalCostChosen {
                    object,
                    cost: Box::new(card_model::casualty_cost(1)),
                });
            }
            self.stage = CastStage::GrantedCasualty(index + 1);
            return Continue(self);
        }
        // As with replicate, fix X for testing this offer.
        // The tax and reduction already include its value.
        prop.priced_x = Some(self.x);
        prop.reductions = XAdjustments::default();
        prop.casualties += 1;
        if !self.chosen_payment(st, &prop, self.announced_kicks(st)) {
            self.stage = prop.color_stage();
            return Continue(self);
        }
        let card = ObjectId(grant.gained_from.expect("stack grant"));
        Break(self.ask(
            ChoiceKind::PayOptionalCost(card_model::OptionalCostKind::Casualty(1)),
            Primitive::PickNumber { min: 0, max: 1 },
            vec![OptionDesc::Card { card }],
        ))
    }
}
