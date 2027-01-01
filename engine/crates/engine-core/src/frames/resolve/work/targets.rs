//! CR 115.7. Target changes and redirections, retaining each slot and division.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RetargetBy {
    Instruction,
    NewCopy,
    SpellController,
}

pub(super) struct ChangeTargetsStep {
    pub(super) object: ObjectId,
    pub(super) single: bool,
    pub(super) chosen: Vec<Target>,
    pub(super) chooser: RetargetBy,
    pub(super) random_others: bool,
}

impl ResolveFrame {
    pub(super) fn resume_redirect(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        object: ObjectId,
        all: bool,
    ) -> Progress {
        let Some(so) = st.stack_object(object) else {
            return Continue(());
        };
        if !st.still_there(self.source) || st.object(self.source).zone != Zone::Battlefield {
            return Continue(());
        }
        let to = Target::Object(self.source);
        let options = redirect_slots(st, so, to);
        if options.is_empty() || (all && options.len() != so.all_targets().count()) {
            return Continue(());
        }
        let slot = if all {
            None
        } else if let Some(inp) = input.take() {
            let Some(OptionDesc::RedirectSlot { slot, .. }) = inp.picked_one() else {
                unreachable!("redirect slot")
            };
            Some(*slot)
        } else if let [OptionDesc::RedirectSlot { slot, .. }] = options.as_slice() {
            Some(*slot)
        } else {
            let controller = self.controller;
            if !st.in_game(controller) {
                return Continue(());
            }
            self.work.push(Work::Redirect { object, all });
            return Break(Pause::AskOne(
                controller,
                ChoiceKind::Redirect { object },
                options,
            ));
        };
        let new = !so.all_targets().any(|t| *t == to);
        let mut targets = so.targets.clone();
        for (i, t) in targets.iter_mut().flatten().enumerate() {
            if slot.is_none_or(|slot| slot as usize == i) {
                *t = to;
            }
        }
        execute(st, GameAction::SetTargets { object, targets });
        if new {
            crate::triggers::detect_becomes_target(st, object, &[to]);
        }
        Continue(())
    }

    pub(super) fn resume_change_targets(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        ChangeTargetsStep {
            object,
            single,
            mut chosen,
            chooser,
            random_others,
        }: ChangeTargetsStep,
    ) -> Progress {
        let resume = |chosen| match chooser {
            RetargetBy::SpellController => Work::SpellControllerRetarget { object, chosen },
            RetargetBy::Instruction | RetargetBy::NewCopy => Work::ChangeTargets {
                object,
                single,
                chosen,
                fresh: chooser == RetargetBy::NewCopy,
                random_others,
            },
        };
        let Some(so) = st.stack_object(object).cloned() else {
            return Continue(());
        };
        let Some(TargetRules {
            filters,
            groups,
            distinct_players,
        }) = stack_target_rules(st, &so)
        else {
            return Continue(());
        };
        let old: Vec<Target> = so.all_targets().copied().collect();
        if let Some(inp) = input.take() {
            match inp.picked_one() {
                Some(OptionDesc::Target { target }) => chosen.push(*target),
                o => unreachable!("not a target: {o:?}"),
            }
        }
        let this = Some(so.id);
        let source = match &so.kind {
            StackKind::Ability { source, .. } => Some(*source),
            StackKind::Spell => None,
        };
        // The slots in order: (mode index, slot).
        let slots: Vec<(usize, usize)> = filters
            .iter()
            .enumerate()
            .flat_map(|(k, _)| (0..so.targets[k].len()).map(move |i| (k, i)))
            .collect();
        if let Some(&(k, i)) = slots.get(chosen.len()) {
            let current = so.targets[k][i];
            let printed = so.target_gaps.slot(k, i);
            // CR 115.3: one instance of "target" names each object once — not
            // the targets the other slots of its group have (new or kept).
            let same_group = |j| {
                card_model::TargetGroup::same_word(&groups[k], printed, so.target_gaps.slot(k, j))
            };
            let taken: Vec<Target> = slots
                .iter()
                .enumerate()
                .filter(|(_, (k2, i2))| *k2 == k && *i2 != i && same_group(*i2))
                .map(|(n, (k2, i2))| chosen.get(n).copied().unwrap_or(so.targets[*k2][*i2]))
                .collect();
            let mut legal = crate::targeting::candidates(
                st,
                &filters[k][card_model::TargetGroup::filter_slot(&groups[k], printed)],
                so.controller,
                this,
                source,
            );
            if groups[k]
                .iter()
                .any(|g| g.variable.is_some_and(|v| v.per_seat().is_some()))
            {
                legal.retain(|&t| crate::targeting::for_seat(st, t, printed));
            }
            // CR 115.7d–e. Other slots can change later. A
            // switch to a new graveyard needs room there for
            // this card and every other legal slot. Don't lock
            // onto the owner of a still-undecided target.
            let mut keep = true;
            if distinct_players {
                // CR 115.7d–e. All slots use the same filter.
                // Reserve a player for each remaining legal
                // slot. Illegal targets can stay unchanged.
                let later = old[chosen.len() + 1..]
                    .iter()
                    .filter(|t| legal.contains(t))
                    .count();
                keep = !chosen.contains(&current);
                legal.retain(|t| !chosen.contains(t));
                if legal.len() <= later {
                    legal.clear();
                }
            }
            if filters[k].get(1) == Some(&TargetFilter::TargetPlayersGraveyard) {
                // D-989. The count is locked. Reserve space for
                // every legal target that would need to change.
                if i == 0 {
                    let cards = crate::targeting::candidates(
                        st,
                        &filters[k][1],
                        so.controller,
                        this,
                        source,
                    );
                    let required = so.targets[k]
                        .iter()
                        .skip(1)
                        .filter(|t| cards.contains(t))
                        .count();
                    legal.retain(|&p| {
                        let Target::Player(owner) = p else {
                            return false;
                        };
                        cards
                            .iter()
                            .filter(|&&t| crate::targeting::for_seat(st, t, owner.index()))
                            .count()
                            >= required
                    });
                } else {
                    let Target::Player(owner) = chosen[chosen.len() - i] else {
                        unreachable!("player before graveyard cards");
                    };
                    let old_illegal = !legal.contains(&current);
                    let remaining = so.targets[k][i + 1..]
                        .iter()
                        .filter(|t| legal.contains(t))
                        .count();
                    let earlier = &chosen[chosen.len() - i + 1..];
                    legal.retain(|&t| {
                        crate::targeting::for_seat(st, t, owner.index()) && !earlier.contains(&t)
                    });
                    keep = old_illegal || legal.contains(&current);
                    if legal.len() <= remaining {
                        legal.clear();
                    }
                }
            }
            if let Some(pair) = groups[k].iter().find_map(|g| g.pair) {
                // CR 115.7d,e. The second choice can change.
                // A legal first choice must have a possible
                // final partner, including an unchanged one.
                let fits = |a, b| crate::targeting::paired(st, pair, a, b, Some(&so));
                let partner = taken[0];
                if i == 0 {
                    let all = crate::targeting::candidates(
                        st,
                        &filters[k][1],
                        so.controller,
                        this,
                        source,
                    );
                    legal.retain(|&t| fits(t, partner) || all.iter().any(|&b| fits(t, b)));
                } else {
                    keep = partner == so.targets[k][0] || fits(partner, current);
                    legal.retain(|&t| fits(partner, t));
                }
            }
            if let Some(limit) = groups[k]
                .iter()
                .find_map(|g| crate::targeting::group_limit(g.variable?, so.facts.amount, so.x))
            {
                keep = crate::targeting::total_targets(
                    st,
                    &so,
                    &mut legal,
                    &so.targets[k],
                    &taken,
                    i,
                    limit,
                );
            }
            if groups[k]
                .iter()
                .any(|g| g.variable == Some(card_model::VariableTargets::DistinctControllers))
            {
                keep = crate::targeting::distinct_target_choices(
                    |t| crate::targeting::target_controller(st, t),
                    &mut legal,
                    &so.targets[k],
                    &taken,
                    i,
                );
            }
            if groups[k].iter().any(|g| {
                matches!(
                    g.variable,
                    Some(card_model::VariableTargets::DifferentNamesUpTo(_))
                )
            }) {
                keep = crate::targeting::distinct_target_choices(
                    |t| crate::targeting::graveyard_name(st, t),
                    &mut legal,
                    &so.targets[k],
                    &taken,
                    i,
                );
            }
            if groups[k]
                .iter()
                .any(|g| g.variable == Some(card_model::VariableTargets::EqualToughness))
            {
                keep = crate::targeting::equal_toughness_choices(
                    st,
                    &mut legal,
                    &so.targets[k],
                    &taken,
                    i,
                );
            }
            if groups[k]
                .iter()
                .any(|g| g.variable == Some(card_model::VariableTargets::DifferentManaValuesUpToX))
            {
                // CR 115.7d–e. A new value may coincide
                // with a later slot if that one can change.
                // Reserve one free value per remaining legal
                // target. An already illegal card may stay.
                let value = |t| crate::targeting::graveyard_value(st, t, so.x);
                legal.retain(|&t| value(t).is_some());
                let old_illegal = !legal.contains(&current);
                let required = 1 + taken[i..].iter().filter(|t| legal.contains(t)).count();
                legal.retain(|&t| !taken[..i].iter().any(|&prev| value(prev) == value(t)));
                keep = old_illegal || legal.contains(&current);
                if legal
                    .iter()
                    .copied()
                    .filter_map(value)
                    .collect::<alloc::collections::BTreeSet<_>>()
                    .len()
                    < required
                {
                    legal.clear();
                }
            }
            if let Some(g) = groups[k].iter().find(|g| {
                g.one_graveyard
                    && (g.first as usize..(g.first + g.count) as usize).contains(&printed)
            }) {
                let old_illegal = !legal.contains(&current);
                let required = 1 + taken.iter().filter(|t| legal.contains(t)).count();
                let earlier = &taken[..printed - g.first as usize];
                crate::targeting::one_graveyard(st, &mut legal, earlier, required);
                keep = old_illegal || legal.contains(&current);
            }
            if random_others {
                // D-1752. The current target participates if
                // eligible. Only an empty pool forces retention.
                legal.retain(|t| {
                    !taken.contains(t)
                        && match *t {
                            Target::Player(p) => p != self.controller,
                            Target::Object(id) => st.objects.get(&id).is_none_or(|o| {
                                o.zone != Zone::Battlefield
                                    || crate::layers::controller_of(st, id) != self.controller
                            }),
                        }
                });
                let picked = match legal.as_slice() {
                    [] => current,
                    [only] => *only,
                    _ => {
                        let below = legal.len() as u32;
                        let crate::actions::ActionResult::Random(index) =
                            execute(st, GameAction::Random { below })
                        else {
                            unreachable!("random target index")
                        };
                        legal[index as usize]
                    }
                };
                chosen.push(picked);
                self.work.push(resume(chosen));
                return Continue(());
            }
            let legal: Vec<_> = legal
                .into_iter()
                .filter(|t| *t != current && !taken.contains(t))
                .collect();
            let mut options: Vec<OptionDesc> = Vec::new();
            // CR 115.7d: any target may be left unchanged, even an illegal one.
            // CR 115.7a: "change the target" — to another legal one, if any.
            if keep && (!single || legal.is_empty()) {
                options.push(OptionDesc::Target { target: current });
            }
            options.extend(
                legal
                    .into_iter()
                    .map(|target| OptionDesc::Target { target }),
            );
            // CR 115.7d, 707.10c. A copy and an exchanged
            // spell can share a chooser but only a new copy
            // counts every retained target as newly targeted.
            let controller = match chooser {
                RetargetBy::Instruction => self.controller,
                RetargetBy::NewCopy | RetargetBy::SpellController => so.controller,
            };
            if options.len() == 1 || !st.in_game(controller) {
                chosen.push(match options.first() {
                    Some(OptionDesc::Target { target }) if st.in_game(controller) => *target,
                    _ => current,
                });
                self.work.push(resume(chosen));
                return Continue(());
            }
            let slot = chosen.len() as u32;
            self.work.push(resume(chosen));
            return Break(Pause::AskOne(
                controller,
                ChoiceKind::NewTarget { object, slot },
                options,
            ));
        }
        // Every slot answered: the new set, if anything changed (CR 115.7e: only
        // the final set is judged — each pick was legal given the others).
        // D-089: what is newly targeted "becomes the target" (CR 115.7); for a copy
        // just put on the stack, every target (CR 707.10c).
        let new: Vec<Target> = if chooser == RetargetBy::NewCopy {
            chosen.clone()
        } else {
            chosen
                .iter()
                .filter(|t| !old.contains(t))
                .copied()
                .collect()
        };
        if chosen != old {
            let mut targets = so.targets.clone();
            let mut it = chosen.into_iter();
            for t in targets.iter_mut().flatten() {
                if let Some(n) = it.next() {
                    *t = n;
                }
            }
            execute(st, GameAction::SetTargets { object, targets });
        }
        if !new.is_empty() {
            crate::triggers::detect_becomes_target(st, object, &new);
        }
        Continue(())
    }
}
