//! CR 601.2b. Modes, including restrictions on combinations.

use super::*;

impl CastFrame {
    pub(super) fn choose_modes(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        let mode_payment = self.has_mode_payment(st);
        // CR 601.2b / 700.2a: announce modes; only legal modes are offered.
        match self.proposal(st).body {
            None => self.modes = Vec::new(),
            Some(Body::Effect(_)) => self.modes = vec![0],
            Some(Body::Fused(_) | Body::Simultaneous(_)) => self.modes = vec![0, 1],
            Some(body @ Body::RandomMode(_)) => {
                // CR 603.3c, 700.2b. Randomness replaces
                // the controller's mode pick, not targeting.
                let legal = legal_modes(
                    st,
                    &body,
                    p,
                    self.object,
                    ability_source(st, &self.source),
                    self.source.mode_key(),
                    self.permission_min_x(st),
                );
                let index = match legal.as_slice() {
                    [] => return Break(self.remove_trigger(st)),
                    [only] => *only,
                    _ => {
                        let crate::actions::ActionResult::Random(i) = execute(
                            st,
                            GameAction::Random {
                                below: legal.len() as u32,
                            },
                        ) else {
                            unreachable!("expected a mode index")
                        };
                        legal[i as usize]
                    }
                };
                let object = self.object.expect("announced trigger");
                self.modes = vec![index];
                // The decision and public view must identify the
                // chosen mode before the player picks targets.
                execute(
                    st,
                    GameAction::SetStackChoices {
                        object,
                        modes: self.modes.clone(),
                        x: self.x,
                        targets: vec![Vec::new()],
                        target_gaps: self.target_gaps.clone(),
                    },
                );
                st.emit(Event::ModesChosen {
                    object,
                    modes: self.modes.clone(),
                });
            }
            Some(Body::OptionalPlayerPair(modes)) => {
                // CR 603.3c, 700.2b. Offer only complete pairs.
                // Every mode has the same single player filter.
                let object = self.object.expect("announced trigger");
                let Some(inp) = input.take() else {
                    if candidates(
                        st,
                        &card_model::TargetFilter::Player,
                        p,
                        self.object,
                        ability_source(st, &self.source),
                    )
                    .len()
                        < 2
                    {
                        return Break(self.remove_trigger(st));
                    }
                    let mut options = vec![OptionDesc::ModeGroup { modes: Vec::new() }];
                    for a in 0..modes.len() {
                        for b in a + 1..modes.len() {
                            options.push(OptionDesc::ModeGroup {
                                modes: vec![a as u8, b as u8],
                            });
                        }
                    }
                    return Break(self.ask(
                        ChoiceKind::ChooseModes,
                        Primitive::PickN { min: 1, max: 1 },
                        options,
                    ));
                };
                let Some(OptionDesc::ModeGroup { modes }) = inp.picked_one() else {
                    unreachable!()
                };
                st.emit(Event::ModesChosen {
                    object,
                    modes: modes.clone(),
                });
                if modes.is_empty() {
                    return Break(self.remove_trigger(st));
                }
                self.modes = modes.clone();
            }
            Some(Body::Modal { modes, .. }) if mode_payment && self.additional.is_some() => {
                // CR 702.42b. Every mode in printed order.
                self.modes = (0..modes.len() as u8).collect();
                st.emit(Event::ModesChosen {
                    object: self.object.expect("announced"),
                    modes: self.modes.clone(),
                });
            }
            Some(ref body) if body.grouped_modes() => {
                let object = self.object.expect("announced");
                let Some(inp) = input.take() else {
                    let options = self
                        .group_options(st, &self.proposal(st))
                        .expect("grouped modes");
                    return Break(self.ask(
                        ChoiceKind::ChooseModes,
                        Primitive::PickN { min: 1, max: 1 },
                        options,
                    ));
                };
                self.modes = match inp.picked_one() {
                    Some(OptionDesc::Spree { modes, price }) => {
                        self.additional = Some(Box::new(Cost {
                            mana: Some(price.clone()),
                            ..Default::default()
                        }));
                        modes.clone()
                    }
                    Some(OptionDesc::Escalate { modes, action }) => {
                        if modes.len() > 1 {
                            self.additional = Some(Box::new(action.price(modes.len())));
                        }
                        modes.clone()
                    }
                    Some(OptionDesc::ModeGroup { modes }) => modes.clone(),
                    _ => unreachable!(),
                };
                st.emit(Event::ModesChosen {
                    object,
                    modes: self.modes.clone(),
                });
            }
            Some(
                ref body @ Body::Modal {
                    min, max, ref more, ..
                },
            ) if self.target_life.is_some() => {
                let max = more
                    .as_ref()
                    .filter(|m| {
                        crate::triggers::condition_holds(
                            st,
                            Some(&m.only_if),
                            p,
                            self.object.expect("announced"),
                        )
                    })
                    .map_or(max, |m| m.max);
                // Two modes may each be affordable alone but
                // require different charged targets together.
                let mut done = false;
                if let Some(inp) = input.take() {
                    if let Some(OptionDesc::Mode { index }) = inp.picked_one() {
                        self.modes.push(*index);
                    } else {
                        done = true;
                    }
                }
                if !done && self.modes.len() < max as usize {
                    let legal = legal_modes(
                        st,
                        body,
                        p,
                        self.object,
                        ability_source(st, &self.source),
                        self.source.mode_key(),
                        self.permission_min_x(st),
                    );
                    let prop = self.proposal(st);
                    let mut options = Vec::new();
                    for &index in &legal {
                        if self.modes.contains(&index) {
                            continue;
                        }
                        self.modes.push(index);
                        if self.modes_payable(st, &prop, &legal, min as usize) {
                            options.push(OptionDesc::Mode { index });
                        }
                        self.modes.pop();
                    }
                    if !options.is_empty() {
                        let min = usize::from(
                            self.modes.len() < min as usize
                                || !self.modes_payable(st, &prop, &[], min as usize),
                        );
                        return Break(self.ask(
                            ChoiceKind::ChooseModes,
                            Primitive::PickN { min, max: 1 },
                            options,
                        ));
                    }
                }
                self.modes.sort_unstable();
                st.emit(Event::ModesChosen {
                    object: self.object.expect("announced"),
                    modes: self.modes.clone(),
                });
            }
            Some(body @ (Body::Modal { .. } | Body::DistinctOpponentModes(_))) => {
                let (min, max) = match &body {
                    Body::Modal { min, max, .. } => (*min, *max),
                    Body::DistinctOpponentModes(modes) => {
                        // CR 603.3c. All modes have exactly
                        // one identical opponent filter.
                        let legal = candidates(
                            st,
                            &card_model::TargetFilter::Opponent,
                            p,
                            self.object,
                            ability_source(st, &self.source),
                        );
                        (1, legal.len().min(modes.len()) as u8)
                    }
                    _ => unreachable!(),
                };
                if let Some(inp) = input.take() {
                    let mut modes: Vec<u8> = inp
                        .picked()
                        .into_iter()
                        .map(|o| match o {
                            OptionDesc::Mode { index } => *index,
                            _ => unreachable!(),
                        })
                        .collect();
                    modes.sort_unstable();
                    st.emit(Event::ModesChosen {
                        object: self.object.unwrap(),
                        modes: modes.clone(),
                    });
                    // CR 603.3c, 700.2b. Even a voluntary
                    // empty selection removes a trigger now.
                    if modes.is_empty() && self.is_trigger() {
                        return Break(self.remove_trigger(st));
                    }
                    self.modes = modes;
                } else {
                    let legal = legal_modes(
                        st,
                        &body,
                        p,
                        self.object,
                        ability_source(st, &self.source),
                        self.source.mode_key(),
                        self.permission_min_x(st),
                    );
                    if legal.len() < min as usize {
                        // CR 603.3c (only triggers can get here, D-019).
                        debug_assert!(self.is_trigger());
                        return Break(self.remove_trigger(st));
                    }
                    if legal.is_empty() {
                        if self.is_trigger() {
                            return Break(self.remove_trigger(st));
                        }
                        // The only legal selection is empty. A
                        // spell or activation still pays its costs.
                        self.modes.clear();
                        st.emit(Event::ModesChosen {
                            object: self.object.unwrap(),
                            modes: Vec::new(),
                        });
                    } else {
                        // "If you control a commander as you cast this spell, you
                        // may choose both instead": judged now, as the modes are
                        // announced (CR 601.2b, 700.2a–b; D-111).
                        let max = match &body {
                            Body::Modal { more: Some(m), .. }
                                if crate::triggers::condition_holds(
                                    st,
                                    Some(&m.only_if),
                                    p,
                                    self.object
                                        .or(ability_source(st, &self.source))
                                        .unwrap_or(ObjectId(u32::MAX)),
                                ) =>
                            {
                                m.max
                            }
                            _ => max,
                        };
                        let max = (max as usize).min(legal.len());
                        let options = legal
                            .into_iter()
                            .map(|index| OptionDesc::Mode { index })
                            .collect();
                        return Break(self.ask(
                            ChoiceKind::ChooseModes,
                            Primitive::PickN {
                                min: min as usize,
                                max,
                            },
                            options,
                        ));
                    }
                }
            }
        }
        self.targets = vec![Vec::new(); self.modes.len()];
        self.stage = if mode_payment || self.kicker_changes_modes(st) {
            CastStage::Splice
        } else {
            CastStage::ChooseAdditional
        };

        Continue(self)
    }
}
