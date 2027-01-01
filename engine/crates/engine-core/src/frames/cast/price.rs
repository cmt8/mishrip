//! CR 601.2b, 601.2f. Symbol choices and cost reductions.

use super::*;

impl CastFrame {
    pub(super) fn choose_hybrid(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        // CR 601.2b, 602.2b (2026-11-06). Test a split by fixing
        // only this pair and asking the normal payment planner. Two
        // mana of any *one* color can pay WW or UU but not WU.
        if let Some(inp) = input.take() {
            match inp.picked_one() {
                Some(OptionDesc::MonocoloredHybrid { cost }) => {
                    self.monocolored = Some(cost.clone())
                }
                Some(OptionDesc::HybridMana { choice }) => self.hybrid.push(*choice),
                Some(OptionDesc::PhyrexianMana { choice }) => self.phyrexian.push(*choice),
                _ => unreachable!("expected a mana symbol announcement"),
            }
        }
        let mut prop = self.proposal(st);
        if let Some(cost) = prop.cost.as_ref().filter(|m| needs_hybrid_expansion(m)) {
            let mut options = Vec::new();
            for expanded in expanded_hybrid_costs(cost) {
                let mut next = prop.clone();
                next.cost = Some(expanded.clone());
                let req = self.requirement(&next);
                let g = goal(st, &self.source, &next, self.payee(), &req, self.x);
                if self.priced_goal(
                    st,
                    &next,
                    self.x,
                    &g,
                    &phyrexian_groups(next.cost.as_ref()),
                    false,
                ) {
                    options.push(OptionDesc::MonocoloredHybrid { cost: expanded });
                }
            }
            match options.as_slice() {
                [OptionDesc::MonocoloredHybrid { cost }] => {
                    self.monocolored = Some(cost.clone());
                    prop.cost = Some(cost.clone());
                }
                [] => unreachable!("payable expanded hybrid split"),
                _ => {
                    return Break(Flow::ask_one(
                        Frame::Cast(self),
                        p,
                        ChoiceKind::ChooseHybrid,
                        options,
                    ));
                }
            }
        }
        let mut req = self.requirement(&prop);
        while req.hybrid_units() != 0 {
            let options: Vec<_> = req
                .next_hybrid()
                .filter(|&choice| {
                    let mut next = req;
                    next.announce(choice);
                    // A hybrid always leaves at least one mana.
                    let g = goal(st, &self.source, &prop, self.payee(), &next, self.x);
                    self.priced_goal(
                        st,
                        &prop,
                        self.x,
                        &g,
                        &phyrexian_groups(prop.cost.as_ref()),
                        false,
                    )
                })
                .map(|choice| OptionDesc::HybridMana { choice })
                .collect();
            match options.as_slice() {
                [] => unreachable!("the proposed cost was payable"),
                [OptionDesc::HybridMana { choice }] => {
                    self.hybrid.push(*choice);
                    req.announce(*choice);
                }
                _ => {
                    return Break(Flow::ask_one(
                        Frame::Cast(self),
                        p,
                        ChoiceKind::ChooseHybrid,
                        options,
                    ));
                }
            }
        }
        // CR 601.2b. Choose a split for each color after the hybrid
        // equivalents are fixed. Include life reserved for earlier choices.
        let groups = phyrexian_groups(prop.cost.as_ref());
        if !groups.is_empty() {
            let floor = ActivationDiscount::best(st, p, &self.source, 0).minimum_one
                && requirement(&prop.cost, self.x).generic > 0;
            let mut g = goal(st, &self.source, &prop, self.payee(), &req, self.x);
            while let Some((&group, rest)) = groups[self.phyrexian.len()..].split_first() {
                let options: Vec<_> = splits(group)
                    .filter(|&choice| {
                        self.priced_goal(st, &prop, self.x, &with_split(&g, choice), rest, floor)
                    })
                    .map(|choice| OptionDesc::PhyrexianMana { choice })
                    .collect();
                match options.as_slice() {
                    [] => unreachable!("the proposed cost was payable"),
                    [OptionDesc::PhyrexianMana { choice }] => {
                        self.phyrexian.push(*choice);
                        g = with_split(&g, *choice);
                    }
                    _ => {
                        return Break(Flow::ask_one(
                            Frame::Cast(self),
                            p,
                            ChoiceKind::ChoosePhyrexian,
                            options,
                        ));
                    }
                }
            }
        }
        if let Some(object) = self.object {
            if let Some(cost) = &self.monocolored {
                st.emit(Event::MonocoloredHybridChosen {
                    object,
                    cost: cost.clone(),
                });
            }
            if !self.hybrid.is_empty() {
                st.emit(Event::HybridChosen {
                    object,
                    choices: self.hybrid.clone(),
                });
            }
            if !self.phyrexian.is_empty() {
                st.emit(Event::PhyrexianChosen {
                    object,
                    choices: self.phyrexian.clone(),
                });
            }
            self.stage = CastStage::LifeForColor;
        } else {
            self.stage = CastStage::Pay;
        }

        Continue(self)
    }

    pub(super) fn life_for_color(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        let (color, payments) = if let Some(inp) = input.take() {
            let Some(OptionDesc::LifeForColor { color, payments }) = inp.picked_one() else {
                unreachable!()
            };
            (*color, *payments)
        } else {
            let options = self.color_options(st);
            match options.as_slice() {
                [] => {
                    self.stage = CastStage::Targets;
                    return Continue(self);
                }
                [OptionDesc::LifeForColor { color, payments }] => (*color, *payments),
                _ => {
                    return Break(Flow::ask_one(
                        Frame::Cast(self),
                        p,
                        ChoiceKind::ChooseAdditionalCost,
                        options,
                    ));
                }
            }
        };
        self.life_for_color.push((color, payments));
        if payments != 0 {
            st.emit(Event::LifeForColorChosen {
                object: self.object.expect("announced spell"),
                color,
                payments,
            });
        }

        Continue(self)
    }

    pub(super) fn offering_price(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        if let Some(inp) = input.take() {
            let Some(OptionDesc::PayCost { cost }) = inp.picked_one() else {
                unreachable!()
            };
            self.offering_price = Some(requirement(&cost.mana, 0));
        } else {
            let choices = self.offering_prices(st);
            if let [only] = choices.as_slice() {
                self.offering_price = Some(*only);
            } else {
                debug_assert!(!choices.is_empty());
                return Break(Flow::ask_one(
                    Frame::Cast(self),
                    p,
                    ChoiceKind::ChooseHybrid,
                    choices.into_iter().map(offering::payment).collect(),
                ));
            }
        }
        self.stage = CastStage::Pay;

        Continue(self)
    }
}
