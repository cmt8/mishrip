//! CR 601.2b, 702.47. Optional and additional costs, including splice.

use super::*;

impl CastFrame {
    pub(super) fn choose_additional(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        self.stage = CastStage::Splice;
        if self.source.spell().is_none() {
            return Continue(self);
        }
        let object = self.object.expect("announced");
        let source = CastSource::Card(object);
        let def = st.card_def(object);
        if self.offering.is_none()
            && let Some(kind) = offering::Price::for_spell(st, def, self.alt)
        {
            if let Some(inp) = input.take() {
                if let Some(OptionDesc::Card { card }) = inp.picked_one() {
                    self.offering = Some(*card);
                    self.discount = self.discount.saturating_add(kind.discount(st, *card));
                }
                // A grant can coexist with the spell's own gift,
                // kicker or other additional payment. Finish that
                // announcement after reserving the sacrifice.
                if self.alt.is_some_and(|a| a.granted) && matches!(kind, offering::Price::Emerge(_))
                {
                    self.stage = CastStage::ChooseAdditional;
                }
                return Continue(self);
            }
            let (optional, options) =
                self.offering_options(st, &self.proposal_as_written(st), kind);
            if options.is_empty() {
                debug_assert!(optional);
                return Continue(self);
            }
            self.stage = CastStage::ChooseAdditional;
            return Break(self.ask(
                ChoiceKind::Sacrifice,
                Primitive::PickN {
                    min: usize::from(!optional),
                    max: 1,
                },
                options,
            ));
        }
        // CR 601.2b–c, 702.174a. Choose an opponent before
        // targets. No gift changes hands at announcement.
        let permanent_gift = def.permanent_gift();
        if let Some(gift) = permanent_gift.or_else(|| def.gift().map(|(g, _)| g)) {
            if let Some(inp) = input.take() {
                if let Some(OptionDesc::Player { player }) = inp.picked_one() {
                    execute(
                        st,
                        GameAction::SetOptionalCost {
                            object,
                            kind: card_model::OptionalCostKind::Gift(player.0),
                        },
                    );
                }
                return Continue(self);
            }
            let ordinary = self.proposal_as_written(st);
            let with_gift = if permanent_gift.is_some() {
                // CR 702.174b. This promise has no spell
                // targets and never changes their legality.
                !st.opponents(p).is_empty()
            } else if self.target_life.is_some() {
                let mut promised = ordinary.clone();
                promised.body = st.card_def(object).gift().map(|(_, b)| b.clone());
                self.modes_payable(st, &promised, &[], 1)
            } else {
                gift_possible(st, p, &source, ordinary.permission_min_x)
            };
            if with_gift {
                let mut options: Vec<_> = st
                    .opponents(p)
                    .into_iter()
                    .map(|player| OptionDesc::Player { player })
                    .collect();
                if permanent_gift.is_some()
                    || ordinary.body.as_ref().is_some_and(|b| {
                        body_possible(
                            st,
                            b,
                            p,
                            Some(object),
                            None,
                            None,
                            ordinary.permission_min_x,
                        )
                    }) && (self.target_life.is_none()
                        || self.modes_payable(st, &ordinary, &[], 1))
                {
                    options.push(OptionDesc::Decline);
                }
                self.stage = CastStage::ChooseAdditional;
                return Break(Flow::ask_one(
                    Frame::Cast(self),
                    p,
                    ChoiceKind::Gift(gift),
                    options,
                ));
            }
            return Continue(self);
        }
        if let Some(discount) = PaymentDiscount::for_card(st.card_def(object)) {
            // D-872. Only the caster sees the prices. Even
            // when no other card in hand qualifies, ask for
            // the same announcement to keep that fact private.
            let Some(inp) = input.take() else {
                if matches!(discount, PaymentDiscount::Exile(..))
                    && st.zones.list(Zone::Hand, p).is_empty()
                {
                    return Continue(self);
                }
                let prop = self.proposal_as_written(st);
                let options: Vec<_> = self.payment_prices(st, &prop, discount).collect();
                if matches!(discount, PaymentDiscount::SacrificeNonland)
                    && options == [OptionDesc::Decline]
                {
                    return Continue(self);
                }
                self.stage = CastStage::ChooseAdditional;
                return Break(Flow::ask_one(
                    Frame::Cast(self),
                    p,
                    ChoiceKind::ChooseAdditionalCost,
                    options,
                ));
            };
            if let Some(OptionDesc::PayCost { cost }) = inp.picked_one() {
                self.discount = self.discount.saturating_add(discount.reduction(cost));
                st.emit(Event::AdditionalCostChosen {
                    object,
                    cost: cost.clone(),
                });
                self.additional = Some(cost.clone());
            }
            return Continue(self);
        }
        let additions = additions(st, &source);
        let (priced, optional) = additions.priced(st, p);
        let choices = priced.as_ref();
        // D-2459. CR 601.2b, 701.20a. Only the hand option
        // reveals a specific card at announcement. The other
        // option chooses a permanent after mana production.
        let alternatives;
        let choices = if let ([choice], Some(card_model::OptionalCostKind::RevealOrChoose)) =
            (choices, optional)
        {
            let kind = choice.choose_permanent.expect("validated permanent type");
            let reveal = Cost {
                reveal_from_hand: Some(Box::new(card_model::CostChoice {
                    count: 1,
                    what: vec![card_model::Selector {
                        subtypes: vec![kind.name().into()],
                        ..Default::default()
                    }],
                })),
                ..Default::default()
            };
            alternatives = [choice.clone(), reveal];
            &alternatives[..]
        } else {
            choices
        };
        if self.kicker_changes_modes(st) {
            self.stage = CastStage::Modes;
        }
        if optional.is_some_and(card_model::OptionalCostKind::selects_all_modes) {
            self.stage = CastStage::Modes;
            let prop = self.proposal_as_written(st);
            let body = prop.body.expect("modal spell");
            if legal_modes(st, &body, p, self.object, None, None, prop.permission_min_x).len()
                != body.modes().len()
            {
                return Continue(self);
            }
        }
        if choices.is_empty() {
            return Continue(self);
        }
        // CR 601.2b, 702.33c, 702.56, 702.157. Announce repetitions up
        // front, before targets. Every unit is additional
        // mana. Reductions apply once to the combined cost.
        use card_model::OptionalCostKind::{Multikicker, Replicate, Squad};
        if let Some(kind @ (Multikicker(_) | Replicate(_) | Squad(_))) = optional {
            let unit = choices[0].mana.as_ref().expect("fixed repeatable mana");
            let Some(inp) = input.take() else {
                let prop = self.proposal_as_written(st);
                let open = ManaRequirement {
                    generic: u32::MAX,
                    ..Default::default()
                };
                let g = goal(st, &source, &prop, self.payee(), &open, self.x);
                let bound = self.discount.saturating_add(
                    ColorReductions::for_spell(st, p, self.payee(), &[]).upper_bound(),
                );
                let mut limit =
                    crate::frames::mana::finite_x_limit(st, p, &g, bound) / unit.mana_value();
                // D-735. Even X of zero needs one distinct
                // legal target for each kick plus the first.
                if let Some(Body::Effect(mode)) = &prop.body
                    && mode.variable_targets() == Some(card_model::VariableTargets::OnePlusKicks)
                {
                    let legal = candidates(st, &mode.targets[0], p, self.object, None);
                    limit = limit.min(legal.len().saturating_sub(1) as u32);
                }
                let mut max = 0;
                let mut price = Cost::default();
                while max < limit {
                    price
                        .mana
                        .get_or_insert_default()
                        .symbols
                        .extend_from_slice(&unit.symbols);
                    if !self.addition_for_kicks(st, &prop, &price, max + 1) {
                        break;
                    }
                    max += 1;
                }
                if max == 0 {
                    return Continue(self);
                }
                self.stage = CastStage::ChooseAdditional;
                return Break(self.ask(
                    ChoiceKind::PayOptionalCost(kind),
                    Primitive::PickNumber { min: 0, max },
                    Vec::new(),
                ));
            };
            let Response::Number(n) = inp.response else {
                unreachable!()
            };
            if n == 0 {
                return Continue(self);
            }
            let cost = Box::new(Cost {
                mana: Some(ManaCost {
                    symbols: unit.symbols.repeat(n as usize),
                }),
                ..Cost::default()
            });
            execute(
                st,
                GameAction::SetOptionalCost {
                    object,
                    kind: match kind {
                        Squad(_) => Squad(n),
                        Replicate(_) => Replicate(n),
                        _ => Multikicker(n),
                    },
                },
            );
            st.emit(Event::AdditionalCostChosen {
                object,
                cost: cost.clone(),
            });
            self.additional = Some(cost);
            return Continue(self);
        }
        let cost = if self.must_pay_flash
            && optional == Some(card_model::OptionalCostKind::PayForFlash)
        {
            // CR 601.2b. Casting at this time already announces
            // the payment. Never offer an illegal decline.
            Box::new(choices[0].clone())
        } else if let Some(inp) = input.take() {
            match inp.picked_one() {
                Some(OptionDesc::Decline) if optional.is_some() => return Continue(self),
                Some(OptionDesc::PayCost { cost }) => cost.clone(),
                _ => unreachable!("expected an additional payment"),
            }
        } else {
            let prop = self.proposal_as_written(st);
            let mut options: Vec<_> = choices
                .iter()
                .filter(|c| {
                    if let Some(kicked) = st.card_def(object).kicked_spell() {
                        let mut branch = prop.clone();
                        branch.body = Some(kicked.clone());
                        if kicked.is_modal() {
                            // D-1027. Some affordable selection,
                            // possibly empty, must be available.
                            self.clone().initial_price(st, &branch.with_addition(c))
                        } else {
                            body_possible(
                                st,
                                kicked,
                                p,
                                Some(object),
                                None,
                                None,
                                prop.permission_min_x,
                            ) && self.addition_payable(st, &branch, c)
                        }
                    } else if self.target_life.is_some()
                        && optional.is_some_and(card_model::OptionalCostKind::selects_all_modes)
                    {
                        let mut all = self.clone();
                        all.modes = (0..prop.body.as_ref().expect("modal spell").modes().len()
                            as u8)
                            .collect();
                        all.addition_payable(st, &prop, c)
                    } else {
                        self.addition_payable(st, &prop, c)
                    }
                })
                .map(|c| OptionDesc::PayCost {
                    cost: Box::new(c.clone()),
                })
                .collect();
            if let Some(kind) = optional {
                // Never expose an empty hand match by skipping
                // the caster's private decision.
                if options.is_empty() && kind != card_model::OptionalCostKind::RevealOrChoose {
                    return Continue(self);
                }
                // D-565. Decline only when the ordinary path
                // itself has an affordable legal target set.
                let can_decline = if self.kicker_changes_modes(st) {
                    self.initial_price(st, &prop)
                } else {
                    st.card_def(object).kicked_spell().is_none()
                        || (prop.body.as_ref().is_some_and(|b| {
                            body_possible(st, b, p, Some(object), None, None, prop.permission_min_x)
                        }) && (self.target_life.is_none()
                            || self.modes_payable(st, &prop, &[], 1)))
                };
                if can_decline {
                    options.push(OptionDesc::Decline);
                }
                self.stage = CastStage::ChooseAdditional;
                return Break(Flow::ask_one(
                    Frame::Cast(self),
                    p,
                    ChoiceKind::PayOptionalCost(kind),
                    options,
                ));
            }
            match options.as_slice() {
                [] => unreachable!("the proposed cost was payable"),
                [OptionDesc::PayCost { cost }] => cost.clone(),
                _ => {
                    self.stage = CastStage::ChooseAdditional;
                    return Break(Flow::ask_one(
                        Frame::Cast(self),
                        p,
                        ChoiceKind::ChooseAdditionalCost,
                        options,
                    ));
                }
            }
        };
        if let Some(kind) = optional {
            // CR 607.2i, 702.33f. Link the printed payment even
            // when discounts or the mana spent make the options
            // look alike. Validation requires distinct prices.
            let kind = if let SpellAdditions::KickerPair([first, second]) = additions {
                use card_model::KickerPayment;
                let paid = if cost.mana.as_ref() == Some(first) {
                    KickerPayment::First
                } else if cost.mana.as_ref() == Some(second) {
                    KickerPayment::Second
                } else {
                    KickerPayment::Both
                };
                card_model::OptionalCostKind::KickerPair(paid)
            } else {
                kind
            };
            execute(st, GameAction::SetOptionalCost { object, kind });
        }
        st.emit(Event::AdditionalCostChosen {
            object,
            cost: cost.clone(),
        });
        if cost.reveal_from_hand.is_some() {
            self.stage = CastStage::RevealCost;
        }
        self.additional = Some(cost);

        Continue(self)
    }

    pub(super) fn choose_splice(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        self.stage = CastStage::X;
        if self.source.spell().is_none() {
            return Continue(self);
        }
        let object = self.object.expect("announced");
        // Public eligibility only. Ask even when this
        // player's hand contains no compatible card.
        if st.zones.hands[p.index()].is_empty()
            || !chars(st, object).subtypes.iter().any(|s| s == "Arcane")
            || !st.catalog.defs.iter().any(|d| d.arcane_splice().is_some())
        {
            return Continue(self);
        }
        let mut finish = false;
        if let Some(inp) = input.take() {
            if let Some(OptionDesc::Card { card }) = inp.picked_one() {
                let (mana, _) = st.card_def(*card).arcane_splice().expect("offered");
                self.splicing.push(*card);
                self.additional
                    .get_or_insert_with(Box::default)
                    .mana
                    .get_or_insert_with(ManaCost::default)
                    .symbols
                    .extend_from_slice(&mana.symbols);
            } else {
                finish = true;
            }
        }
        if !finish {
            let prop = self.proposal(st);
            let options: Vec<_> = st.zones.hands[p.index()]
                .iter()
                .copied()
                .filter(|id| !self.splicing.contains(id))
                .filter_map(|card| {
                    let (mana, _) = st.card_def(card).arcane_splice()?;
                    let cost = Cost {
                        mana: Some(mana.clone()),
                        ..Default::default()
                    };
                    self.addition_payable(st, &prop, &cost)
                        .then_some(OptionDesc::Card { card })
                })
                .collect();
            if !options.is_empty() || self.splicing.is_empty() {
                self.stage = CastStage::Splice;
                return Break(self.ask(
                    ChoiceKind::Splice,
                    Primitive::PickN {
                        min: 0,
                        max: usize::from(!options.is_empty()),
                    },
                    options,
                ));
            }
        }
        if !self.splicing.is_empty() {
            execute(
                st,
                GameAction::Splice {
                    object,
                    cards: core::mem::take(&mut self.splicing),
                },
            );
        }

        Continue(self)
    }
}
