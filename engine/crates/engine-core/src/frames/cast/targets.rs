//! CR 601.2c–d. Choose targets and assign divisions.

use super::*;

impl CastFrame {
    pub(super) fn choose_targets(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> StageResult {
        let p = self.player;

        // CR 601.2c: one target per target slot of each chosen mode, in order.
        // The slots of a target group take different targets, and those beyond
        // its minimum may be left empty ("up to two target creatures").
        let body = self.proposal(st).body;
        let modes: Vec<card_model::Mode> = self
            .modes
            .iter()
            .map(|&m| body.as_ref().unwrap().modes()[m as usize].clone())
            .collect();
        if self.targets_closed.len() != modes.len() {
            self.targets_closed = vec![false; modes.len()];
        }
        let next = (0..modes.len()).find(|&k| {
            !self.targets_closed[k]
                && (modes[k].variable_targets().is_some()
                    || self.target_gaps.slot(k, self.targets[k].len()) < modes[k].targets.len())
        });
        // CR 800.4g. A substitute chooser is selected before the
        // target. No priority window separates the two choices.
        let substitute = if input
            .as_ref()
            .is_some_and(|choice| choice.decision.kind == ChoiceKind::ChoosePlayer)
        {
            let choice = input.take().expect("substitute choice");
            let Some(OptionDesc::Player { player }) = choice.picked_one() else {
                unreachable!("the controller chooses one replacement opponent")
            };
            Some(*player)
        } else {
            None
        };
        if let Some(inp) = input.take() {
            let k = next.expect("asked about a target slot");
            if modes[k]
                .variable_targets()
                .is_some_and(|v| v.per_seat().is_some())
            {
                if let Some(OptionDesc::Target { target }) = inp.picked_one() {
                    self.targets[k].push(*target);
                } else {
                    let i = self.target_gaps.slot(k, self.targets[k].len());
                    self.target_gaps.skip(k, i..i + 1);
                }
                return Continue(self);
            }
            let next_slot = self.target_gaps.slot(k, self.targets[k].len());
            if let Some((_, bound)) = modes[k].variable_at(next_slot) {
                if self.target_life.is_some()
                    || bound == card_model::VariableTargets::EqualToughness
                    || bound == card_model::VariableTargets::DistinctControllers
                    || bound == card_model::VariableTargets::DifferentManaValuesUpToX
                    || matches!(bound, card_model::VariableTargets::DifferentNamesUpTo(_))
                    || matches!(
                        bound,
                        card_model::VariableTargets::TotalManaValue { .. }
                            | card_model::VariableTargets::TotalPower(_)
                    )
                {
                    if let Some(OptionDesc::Target { target }) = inp.picked_one() {
                        self.targets[k].push(*target);
                    } else {
                        self.targets_closed[k] = true;
                    }
                    return Continue(self);
                }
                // CR 115.3. PickN already enforces uniqueness
                // within this word. Preserve earlier independent targets.
                self.targets[k].extend(inp.picked().into_iter().map(|o| match o {
                    OptionDesc::Target { target } => *target,
                    other => unreachable!("{other:?}"),
                }));
                self.targets_closed[k] = true;
                return Continue(self);
            }
            match inp.picked_one().cloned() {
                Some(OptionDesc::Target { target }) => self.targets[k].push(target),
                None => self.skip_targets(k, &modes[k]),
                Some(other) => unreachable!("{other:?}"),
            }
            return Continue(self);
        }
        if let Some(k) = next {
            let i = self.target_gaps.slot(k, self.targets[k].len());
            let mode = &modes[k];
            // A variable group has one printed target slot,
            // even when life costs require several picks.
            let variable = mode.variable_at(i);
            let slot = modes[..k].iter().map(|m| m.targets.len()).sum::<usize>()
                + variable.map_or(i, |(first, _)| first);
            if let Some((first, bound)) = variable {
                let filter = &mode.targets[first];
                let mut legal =
                    candidates(st, filter, p, self.object, ability_source(st, &self.source));
                crate::targeting::restrict_x(st, filter, self.x, &mut legal);
                // D-552, D-732. Record a gap for every skipped seat.
                // The seat for a target survives control changes,
                // retargeting and copies of the stack object.
                if let Some(required) = bound.per_seat() {
                    let Some(seat) = st.players.get(i) else {
                        self.targets_closed[k] = true;
                        return Continue(self);
                    };
                    if seat.has_lost
                        || (seat.id == p
                            && matches!(bound, card_model::VariableTargets::PerOpponent { .. }))
                    {
                        self.target_gaps.skip(k, i..i + 1);
                        return Continue(self);
                    }
                    let options: Vec<_> = legal
                        .into_iter()
                        .filter(|&t| crate::targeting::for_seat(st, t, i))
                        .filter(|&t| {
                            if self.target_life.is_none() {
                                return true;
                            }
                            let mut f = self.clone();
                            f.targets[k].push(t);
                            f.remaining_payable(st)
                        })
                        .map(|target| OptionDesc::Target { target })
                        .collect();
                    if options.is_empty() {
                        if required {
                            debug_assert!(self.is_trigger());
                            return Break(self.remove_trigger(st));
                        }
                        self.target_gaps.skip(k, i..i + 1);
                        return Continue(self);
                    }
                    let must_choose = required
                        || self.target_life.is_some() && {
                            let mut f = self.clone();
                            f.target_gaps.skip(k, i..i + 1);
                            !f.remaining_payable(st)
                        };
                    return Break(self.ask(
                        ChoiceKind::ChooseTargets { slot: slot as u8 },
                        Primitive::PickN {
                            min: usize::from(must_choose),
                            max: 1,
                        },
                        options,
                    ));
                }
                let limit = if bound == card_model::VariableTargets::UpToTriggeringAmount {
                    let CastSource::Trigger(trigger) = &self.source else {
                        unreachable!("validated reflexive trigger")
                    };
                    trigger.facts.amount
                } else if let card_model::VariableTargets::UpToArtifactsOfType(kind) = bound {
                    artifact_count(st, p, kind)
                } else if bound == card_model::VariableTargets::UpToOpponentCount {
                    st.opponents(p).len() as u32
                } else if let card_model::VariableTargets::UpToControlledType(ty) = bound {
                    controlled_type_count(st, p, ty)
                } else if bound == card_model::VariableTargets::UpToGreatestPower {
                    greatest_creature_power(st, p)
                } else if bound == card_model::VariableTargets::UpToLifeGained {
                    st.player(p).life_gained_this_turn
                } else if bound == card_model::VariableTargets::OnePlusKicks {
                    self.announced_kicks(st)
                } else {
                    self.x
                };
                let (min, max) = bound.bounds(limit, legal.len());
                let names = matches!(bound, card_model::VariableTargets::DifferentNamesUpTo(_));
                let different = bound == card_model::VariableTargets::DifferentManaValuesUpToX;
                let total = crate::targeting::group_limit(
                    bound,
                    match &self.source {
                        CastSource::Trigger(t) => t.facts.amount,
                        _ => 0,
                    },
                    self.x,
                );
                let equal = bound == card_model::VariableTargets::EqualToughness;
                let distinct = bound == card_model::VariableTargets::DistinctControllers;
                if self.target_life.is_some()
                    || different
                    || names
                    || equal
                    || distinct
                    || total.is_some()
                {
                    let taken = &self.targets[k];
                    let toughness = if equal {
                        taken
                            .first()
                            .and_then(|&t| crate::targeting::toughness(st, t))
                    } else {
                        None
                    };
                    if taken.len() < max {
                        let mut legal = legal;
                        let may_finish =
                            total.is_none_or(|limit| limit.constrain(st, taken, &mut legal));
                        let options: Vec<_> = legal
                            .into_iter()
                            .filter(|t| !taken.contains(t))
                            .filter(|&t| {
                                !distinct
                                    || crate::targeting::target_controller(st, t).is_some_and(|c| {
                                        !taken.iter().any(|&other| {
                                            crate::targeting::target_controller(st, other)
                                                == Some(c)
                                        })
                                    })
                            })
                            .filter(|&t| {
                                toughness
                                    .is_none_or(|v| crate::targeting::toughness(st, t) == Some(v))
                            })
                            .filter(|&t| {
                                !names
                                    || crate::targeting::graveyard_name(st, t).is_some_and(|name| {
                                        taken.iter().all(|&other| {
                                            crate::targeting::graveyard_name(st, other)
                                                != Some(name)
                                        })
                                    })
                            })
                            .filter(|&t| {
                                if !different {
                                    return true;
                                }
                                let value = |t| crate::targeting::graveyard_value(st, t, self.x);
                                value(t)
                                    .is_some_and(|v| !taken.iter().any(|&x| value(x) == Some(v)))
                            })
                            .filter(|&t| {
                                if self.target_life.is_none() {
                                    return true;
                                }
                                let mut f = self.clone();
                                f.targets[k].push(t);
                                f.remaining_payable(st)
                            })
                            .map(|target| OptionDesc::Target { target })
                            .collect();
                        if !options.is_empty() {
                            let min = usize::from(
                                taken.len() < min
                                    || !may_finish
                                    || self.target_life.is_some() && {
                                        let mut f = self.clone();
                                        f.targets_closed[k] = true;
                                        !f.remaining_payable(st)
                                    },
                            );
                            return Break(self.ask(
                                ChoiceKind::ChooseTargets { slot: slot as u8 },
                                Primitive::PickN { min, max: 1 },
                                options,
                            ));
                        }
                    }
                    self.targets_closed[k] = true;
                    return Continue(self);
                }
                if min > max {
                    // CR 603.3d. No legal choices for a trigger.
                    debug_assert!(self.is_trigger());
                    return Break(self.remove_trigger(st));
                }
                if max == 0 {
                    self.targets_closed[k] = true;
                    return Continue(self);
                }
                return Break(
                    self.ask(
                        ChoiceKind::ChooseTargets { slot: slot as u8 },
                        Primitive::PickN { min, max },
                        legal
                            .into_iter()
                            .map(|target| OptionDesc::Target { target })
                            .collect(),
                    ),
                );
            }
            let group = mode.group_of(i);
            let optional = group.is_some_and(|g| i >= (g.first + g.min) as usize);
            let taken: &[Target] = match group {
                Some(g) => &self.targets[k][self.target_gaps.before(k, g.first as usize)..],
                None => &[],
            };
            // CR 601.2d. Even an optional target must get
            // a positive share of the announced amount.
            if let Some(div) = group.and_then(|g| g.division)
                && taken.len() >= div.amount(self.x) as usize
            {
                self.skip_targets(k, mode);
                return Continue(self);
            }
            let mut legal = candidates(
                st,
                &mode.targets[i],
                p,
                self.object,
                ability_source(st, &self.source),
            );
            crate::targeting::restrict_x(st, &mode.targets[i], self.x, &mut legal);
            if matches!(
                body,
                Some(Body::OptionalPlayerPair(_) | Body::DistinctOpponentModes(_))
            ) {
                legal.retain(|t| !self.targets[..k].iter().flatten().any(|prior| prior == t));
            }
            if mode.targets[i] == card_model::TargetFilter::TargetPlayersGraveyard {
                let Target::Player(owner) = self.targets[k][0] else {
                    unreachable!("player before graveyard cards");
                };
                legal.retain(|&t| crate::targeting::for_seat(st, t, owner.index()));
            }
            if let Some(partner) = mode.distinct_partner(i) {
                reserve_partner(
                    st,
                    group.and_then(|g| g.pair),
                    &mut legal,
                    &candidates(
                        st,
                        partner,
                        p,
                        self.object,
                        ability_source(st, &self.source),
                    ),
                );
            } else if let Some(pair) = group.and_then(|g| g.pair) {
                crate::targeting::pair_candidates(st, pair, &mut legal, taken);
            }
            if let Some(g) = group
                && g.one_graveyard
            {
                crate::targeting::one_graveyard(st, &mut legal, taken, g.min as usize);
            }
            // Equip has exactly one target. The advertised
            // price must be payable for this creature.
            if let CastSource::Ability { source, ability } = self.source
                && let def @ AbilityDef::Activated { equip: true, .. } = st.catalog.ability(ability)
            {
                let prop = self.proposal(st);
                let price = requirement(&prop.cost, self.x);
                legal.retain(|&t| {
                    let cut = activation_discount(st, p, source, def, &[t], true)
                        .locked(price, &self.phyrexian);
                    cut == self.discount
                        || goal_feasible(
                            st,
                            p,
                            &goal(
                                st,
                                &self.source,
                                &prop,
                                self.payee(),
                                &self.requirement_at(&prop, cut),
                                self.x,
                            ),
                        )
                });
            }
            let needs = if self.target_life.is_some() {
                legal.retain(|&t| {
                    if taken.contains(&t) {
                        return false;
                    }
                    let mut f = self.clone();
                    f.targets[k].push(t);
                    f.remaining_payable(st)
                });
                optional && {
                    let mut f = self.clone();
                    f.skip_targets(k, mode);
                    !f.remaining_payable(st)
                }
            } else {
                self.needs_target(
                    st,
                    &self.targets[k],
                    &mode.targets[i + 1..],
                    group.map_or(&[], |g| {
                        &mode.targets[usize::from(g.first) + usize::from(g.count)..]
                    }),
                    &mut legal,
                )
            };
            let optional = optional && !needs;
            let options: Vec<OptionDesc> = legal
                .into_iter()
                .filter(|t| !taken.contains(t))
                .map(|target| OptionDesc::Target { target })
                .collect();
            // CR 115.3, 603.3d. A fixed group of required
            // distinct targets may be impossible even when
            // there is one candidate for its first slot.
            // Different filters have separate candidate lists.
            // reserve_partner already required a legal second
            // target for each remaining first target.
            if self.is_trigger()
                && mode.distinct_partner(i).is_none()
                && group.is_some_and(|g| options.len() + taken.len() < g.min as usize)
            {
                return Break(self.remove_trigger(st));
            }
            if options.is_empty() {
                if optional {
                    self.skip_targets(k, mode);
                    return Continue(self);
                }
                // CR 603.3d (only triggers can get here, D-019).
                debug_assert!(self.is_trigger());
                return Break(self.remove_trigger(st));
            }
            if matches!(
                mode.targets[i],
                card_model::TargetFilter::PermanentChosenByDamagedPlayer(_)
                    | card_model::TargetFilter::EntrantsSharedTypeExchange
            ) {
                return Break(self.ask_event_player_target(st, substitute, options));
            }
            return Break(self.ask(
                ChoiceKind::ChooseTargets { slot: slot as u8 },
                Primitive::PickN {
                    min: usize::from(!optional),
                    max: 1,
                },
                options,
            ));
        }
        let object = self.object.unwrap();
        if modes.iter().any(|m| !m.targets.is_empty()) {
            st.emit(Event::TargetsChosen {
                object,
                targets: self.targets.iter().flatten().copied().collect(),
            });
        }
        execute(
            st,
            GameAction::SetStackChoices {
                object,
                modes: self.modes.clone(),
                x: self.x,
                targets: self.targets.clone(),
                target_gaps: self.target_gaps.clone(),
            },
        );
        // CR 601.2c (2026-11-06): “becomes the target” triggers now, even
        // if the permanent is about to be sacrificed to pay the cost.
        let targets: Vec<Target> = self.targets.iter().flatten().copied().collect();
        // CR 700.13. Examine initial targets before
        // paying costs can move one or change control.
        // Copies and later retargeting skip this path.
        self.crime = targets.iter().any(|&target| match target {
            Target::Player(q) => q != p,
            Target::Object(id) => st.stack_object(id).map_or_else(
                || {
                    st.objects.get(&id).is_some_and(|o| match o.zone {
                        Zone::Battlefield => controller_of(st, id) != p,
                        Zone::Graveyard => !o.is_token && o.owner != p,
                        _ => false,
                    })
                },
                |so| so.controller != p,
            ),
        });
        triggers::detect_becomes_target(st, object, &targets);
        self.lock_target_life(st, &targets);
        if let CastSource::Ability { source, ability } = self.source {
            let price = total(&self.proposal(st).cost, self.x, self.tax, 0);
            self.discount =
                activation_discount(st, p, source, st.catalog.ability(ability), &targets, true)
                    .locked(price, &self.phyrexian);
            if first_creature_activation(st, p) && targets.iter().any(|&t| your_creature(st, p, t))
            {
                execute(st, GameAction::NoteCreatureTargetActivation { player: p });
            }
            // CR 601.2f–g. The price is locked before activating any
            // other mana abilities to pay for this one.
            note_artifact_activation(st, p, source);
        }
        if self.target_life.is_some() && self.source.spell().is_some() {
            // Remove the projected reductions that were not earned.
            self.discount = self.earned_discount(st, &targets);
        } else if self.target_reduction(st).is_some() {
            self.discount = reductions(
                st,
                p,
                object,
                st.object(object).face,
                self.alt,
                Some(&targets),
            )
            .expect("announced")
            .0;
        }
        if self.offering.is_some() && st.card_def(object).offering().is_some() {
            self.stage = CastStage::OfferingPrice;
            return Continue(self);
        }
        ColorReductions::for_spell(st, p, self.payee(), &self.life_for_color).lock(&mut self, st);
        self.stage = if modes
            .iter()
            .any(|m| m.groups.iter().any(|g| g.division.is_some()))
        {
            CastStage::Divide { mode: 0, group: 0 }
        } else {
            CastStage::Pay
        };

        Continue(self)
    }

    pub(super) fn divide(
        mut self: Box<Self>,
        st: &mut GameState,
        input: &mut Option<Input>,
        mode: usize,
        group: usize,
    ) -> StageResult {
        let p = self.player;

        let body = self.proposal(st).body.expect("targets have a body");
        for k in mode..self.modes.len() {
            let m = &body.modes()[self.modes[k] as usize];
            let start = if k == mode { group } else { 0 };
            for (i, g) in m.groups.iter().enumerate().skip(start) {
                let Some(div) = g.division else { continue };
                let begin = usize::from(g.first);
                let first = self.target_gaps.before(k, begin);
                let up_to = g.variable == Some(card_model::VariableTargets::UpToLifeGained);
                let (n, total) = if up_to {
                    // D-1009. This group has one printed slot
                    // and any number of actual recipients.
                    (self.targets[k].len(), st.player(p).life_gained_this_turn)
                } else if let Some(card_model::VariableTargets::UpToControlledType(ty)) = g.variable
                {
                    (self.targets[k].len(), controlled_type_count(st, p, ty))
                } else if g.variable == Some(card_model::VariableTargets::UpToGreatestPower) {
                    (self.targets[k].len(), greatest_creature_power(st, p))
                } else if g.variable == Some(card_model::VariableTargets::UpToX) {
                    // D-1039. All X units must be assigned whenever
                    // the player announces one or more targets.
                    (self.targets[k].len(), self.x)
                } else {
                    let end = self.target_gaps.before(k, begin + usize::from(g.count));
                    (end.min(self.targets[k].len()) - first, div.amount(self.x))
                };
                // CR 107.1c: "any number" allows zero targets.
                let shares = match n {
                    0 => continue,
                    1 if !up_to => vec![total],
                    n if n as u32 == total => vec![1; n],
                    _ => match input.take() {
                        Some(inp) => inp.allocation()[..n].to_vec(),
                        None => {
                            let mut options: Vec<_> = self.targets[k][first..first + n]
                                .iter()
                                .map(|&target| OptionDesc::Target { target })
                                .collect();
                            let mut per_min = vec![1; n];
                            let mut per_max = vec![total - n as u32 + 1; n];
                            if up_to {
                                options.push(OptionDesc::UnusedShare);
                                per_min.push(0);
                                per_max.push(total - n as u32);
                            }
                            self.stage = CastStage::Divide { mode: k, group: i };
                            return Break(self.ask(
                                ChoiceKind::Divide { kind: div.kind },
                                Primitive::Allocate {
                                    total,
                                    per_min,
                                    per_max,
                                },
                                options,
                            ));
                        }
                    },
                };
                execute(
                    st,
                    GameAction::SetDivision {
                        object: self.object.unwrap(),
                        choice: crate::stack::DivisionChoice {
                            mode: k,
                            first: g.first,
                            kind: div.kind,
                            shares,
                        },
                    },
                );
            }
        }
        // CR 601.2e: legality is guaranteed by construction (D-019).
        self.stage = CastStage::Pay;

        Continue(self)
    }
}
