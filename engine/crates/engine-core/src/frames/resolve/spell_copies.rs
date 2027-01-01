//! CR 115.7, 707.10. Build and order spell or ability copies,
//! including legal target changes and division constraints.

use super::*;

impl ResolveFrame {
    /// CR 405.3, 707.10. Apply each original's copy restrictions
    /// and replacements once, before the controller orders any copies.
    pub(super) fn order_stack_copies(
        &mut self,
        st: &GameState,
        originals: Vec<ObjectId>,
        count: u32,
    ) {
        let mut copies = Vec::new();
        for id in originals {
            if !crate::replacement::stack_copy_prohibited(st, id) {
                let extra = crate::replacement::extra_spell_copies(st, self.controller, id, count);
                copies.extend(core::iter::repeat_n(
                    id,
                    count.saturating_add(extra) as usize,
                ));
            }
        }
        if copies.windows(2).any(|w| w[0] != w[1]) {
            self.work.push(Work::OrderStackCopies(copies));
        } else {
            self.queue_stack_copies(copies);
        }
    }

    /// CR 405.3, 707.10c. The first copy chosen goes on the
    /// bottom. Finish choosing its targets before the next copy.
    pub(super) fn queue_stack_copies(&mut self, originals: Vec<ObjectId>) {
        for original in originals.into_iter().rev() {
            self.work.push(Work::CopySpell {
                fixed_targets: Vec::new(),
                haste_and_sacrifice: None,
                copier: None,
                original,
                remaining: 1,
                extra: 0,
                new_targets: true,
                except: Vec::new(),
            });
        }
    }

    // CR 707.10e. Unlike "for each ... it could target", test
    // legality for the copy, whose controller may differ.
    pub(super) fn spell_copy_targeting_source(&self, st: &GameState) -> Option<ObjectId> {
        let original = self.subject?;
        if self.facts.cast_target? == self.source
            || !st.in_game(self.controller)
            || st.objects.get(&self.source)?.zone != Zone::Battlefield
            || crate::replacement::stack_copy_prohibited(st, original)
        {
            return None;
        }
        eligible_copy_targets(st, original, vec![self.source], Some(self.controller))
            .first()
            .map(|_| original)
    }

    /// CR 707.10. Resolve the copy count and replacement effects
    /// after any payment. A player explicitly offered their own
    /// copy keeps it even if paying changed control of a target.
    pub(super) fn queue_copy(
        &mut self,
        st: &GameState,
        k: usize,
        effect: Effect,
        decider: Option<PlayerId>,
    ) {
        if effect == Effect::CopySpellWithHaste {
            if let Some(original) = self.subject {
                // Each extra copy has the same retarget permission,
                // so there is no ordering decision between groups.
                let extra =
                    crate::replacement::extra_spell_copies(st, self.controller, original, 1);
                self.work.push(Work::CopySpellWithHaste {
                    original,
                    remaining: extra.saturating_add(1),
                });
            }
            return;
        }
        let Effect::CopySpell {
            haste_and_sacrifice,
            uncopyable: _,
            copier,
            what,
            count,
            new_targets,
            except,
        } = effect
        else {
            unreachable!("expected a copy instruction")
        };
        let original = self.copy_original(st, k, what);
        // CR 608.2h: how many, once.
        let remaining = self.amount(st, k, &count);
        let Some(original) = original else {
            return;
        };
        let copy_for = |copier: Option<PlayerId>, except| {
            let extra = crate::replacement::extra_spell_copies(
                st,
                copier.unwrap_or(self.controller),
                original,
                remaining,
            );
            Work::CopySpell {
                fixed_targets: Vec::new(),
                haste_and_sacrifice,
                copier,
                original,
                remaining,
                extra,
                new_targets,
                except,
            }
        };
        if copier == Some(PlayerRef::ExceptCaster) {
            // CR 405.3, 707.10c. The work list is a stack. The active
            // player gets the bottom copy unless they cast the spell.
            // Each player finishes retargeting before the next copy.
            for player in self
                .players(st, k, PlayerRef::ExceptCaster)
                .into_iter()
                .rev()
            {
                self.work.push(copy_for(Some(player), Vec::new()));
            }
            return;
        }
        let copier = if decider.is_some() {
            decider
        } else if let Some(who) = copier {
            let Some(player) = self.player(st, k, who) else {
                return;
            };
            Some(player)
        } else {
            None
        };
        self.work.push(copy_for(copier, except));
    }

    /// CR 608.2b,h. A departed original may be available to a
    /// trigger, but can't be used as a legal target.
    pub(super) fn copy_original(&self, st: &GameState, k: usize, what: ObjRef) -> Option<ObjectId> {
        match what {
            ObjRef::Target(i) => match self.target(st, k, TargetRef::Target(i)) {
                Some(Target::Object(o)) => Some(o),
                _ => None,
            },
            ObjRef::Triggering => self.subject,
            ObjRef::This => Some(self.source),
            _ => None,
        }
    }
}

/// CR 115.3, 115.7a-b. Only the replacement slot changes. Test
/// legality for the original controller and the original targeting
/// source. A grouped target cannot repeat one of its other objects.
pub(super) fn redirect_slots(
    st: &GameState,
    so: &crate::stack::StackObject,
    to: Target,
) -> Vec<OptionDesc> {
    let Some(TargetRules {
        filters,
        groups,
        distinct_players,
    }) = stack_target_rules(st, so)
    else {
        return Vec::new();
    };
    let source = match so.kind {
        StackKind::Spell => None,
        StackKind::Ability { source, .. } => Some(source),
    };
    let mut out = Vec::new();
    let mut slot = 0;
    for (k, targets) in so.targets.iter().enumerate() {
        for (i, &target) in targets.iter().enumerate() {
            let choice = OptionDesc::RedirectSlot { slot, target };
            slot += 1;
            let printed = so.target_gaps.slot(k, i);
            let same_group = |j| {
                card_model::TargetGroup::same_word(&groups[k], printed, so.target_gaps.slot(k, j))
            };
            if target == to
                || (distinct_players && so.all_targets().any(|&t| t == to))
                || (filters[k].get(1) == Some(&TargetFilter::TargetPlayersGraveyard)
                    && if i == 0 {
                        // Changing only the player may not invalidate
                        // any cards still legal in their graveyard.
                        targets.iter().skip(1).any(|&t| {
                            crate::targeting::is_legal(
                                st,
                                &filters[k][1],
                                t,
                                so.controller,
                                Some(so.id),
                                source,
                            )
                        })
                    } else {
                        !matches!(targets[0],Target::Player(p) if crate::targeting::for_seat(st,to,p.index()))
                    })
                || groups[k]
                    .iter()
                    .find_map(|g| crate::targeting::group_limit(g.variable?, so.facts.amount, so.x))
                    .is_some_and(|limit| {
                        let changed = targets
                            .iter()
                            .enumerate()
                            .map(|(j, &t)| if i == j { to } else { t });
                        !limit.accepts(st, so, changed)
                    })
                || (groups[k].iter().any(|g| {
                    matches!(
                        g.variable,
                        Some(card_model::VariableTargets::DifferentNamesUpTo(_))
                    )
                }) && crate::targeting::graveyard_name(st, to).is_none_or(|name| {
                    targets.iter().enumerate().any(|(j, &t)| {
                        i != j
                            && crate::targeting::is_legal(
                                st,
                                &filters[k][0],
                                t,
                                so.controller,
                                Some(so.id),
                                source,
                            )
                            && crate::targeting::graveyard_name(st, t) == Some(name)
                    })
                }))
                || (groups[k]
                    .iter()
                    .any(|g| g.variable == Some(card_model::VariableTargets::DistinctControllers))
                    && targets.iter().enumerate().any(|(j, &t)| {
                        i != j
                            && crate::targeting::is_legal(
                                st,
                                &filters[k][0],
                                t,
                                so.controller,
                                Some(so.id),
                                source,
                            )
                            && crate::targeting::target_controller(st, t)
                                == crate::targeting::target_controller(st, to)
                    }))
                || (groups[k]
                    .iter()
                    .any(|g| g.variable == Some(card_model::VariableTargets::EqualToughness))
                    && !crate::targeting::equal_toughness(
                        st,
                        so,
                        targets
                            .iter()
                            .enumerate()
                            .map(|(j, &t)| if i == j { to } else { t }),
                    ))
                || groups[k].iter().find_map(|g| g.pair).is_some_and(|pair| {
                    let (a, b) = if i == 0 {
                        (to, targets[1])
                    } else {
                        (targets[0], to)
                    };
                    !crate::targeting::paired(st, pair, a, b, Some(so))
                })
                || (groups[k]
                    .iter()
                    .any(|g| g.variable.is_some_and(|v| v.per_seat().is_some()))
                    && !crate::targeting::for_seat(st, to, printed))
                || targets
                    .iter()
                    .enumerate()
                    .any(|(j, t)| *t == to && same_group(j))
            {
                continue;
            }
            let index = card_model::TargetGroup::filter_slot(&groups[k], printed);
            if crate::targeting::is_legal(
                st,
                &filters[k][index],
                to,
                so.controller,
                Some(so.id),
                source,
            ) {
                out.push(choice);
            }
        }
    }
    out
}

/// CR 608.2h, 707.10d. Test every occupied target slot. The
/// original spell may already have left. In that case run the
/// same target checks with a read-only preview of its last state.
fn eligible_copy_targets(
    st: &GameState,
    original: ObjectId,
    mut cards: Vec<ObjectId>,
    copy_controller: Option<PlayerId>,
) -> Vec<ObjectId> {
    let Some((so, Some(spell))) = st.stack_with_lki(original) else {
        return Vec::new();
    };
    let mut preview;
    // CR 112.2, 707.10e. The copier will both own and control
    // the copy. Mutate, for instance, checks the owner's identity.
    let controller = copy_controller.unwrap_or(so.controller);
    let st = if st.stack_object(original).is_none()
        || copy_controller.is_some_and(|p| p != so.controller || p != spell.owner)
    {
        preview = st.clone();
        let mut card = spell.clone();
        let mut stack = so.clone();
        if let Some(p) = copy_controller {
            stack.controller = p;
            card.owner = p;
            card.controller = p;
        }
        if let Some(current) = preview.stack.iter_mut().find(|s| s.id == original) {
            *current = stack;
        } else {
            preview.stack.push(stack);
        }
        preview.objects.insert(original, card);
        &preview
    } else {
        st
    };
    let Some(rules) = stack_target_rules(st, so) else {
        return Vec::new();
    };
    for (k, slots) in so.targets.iter().enumerate() {
        let Some(groups) = rules.groups.get(k) else {
            return Vec::new();
        };
        let variable = groups.iter().find_map(|g| g.variable);
        for i in 0..slots.len() {
            let slot = so.target_gaps.slot(k, i);
            let printed = card_model::TargetGroup::filter_slot(groups, slot);
            let Some(filter) = rules.filters[k].get(printed) else {
                return Vec::new();
            };
            cards.retain(|&id| {
                let t = Target::Object(id);
                is_legal(st, filter, t, controller, Some(original), None)
                    && (variable.is_none_or(|v| v.per_seat().is_none())
                        || crate::targeting::for_seat(st, t, slot))
                    && variable
                        .and_then(|v| v.mana_limit(so.facts.amount, so.x))
                        .is_none_or(|limit| chars(st, id).mana_value() <= limit)
            });
        }
    }
    cards
}

impl ResolveFrame {
    pub(super) fn eval_copy_spell_for_each(
        &mut self,
        st: &mut GameState,
        affected: Selector,
        by_caster: bool,
    ) -> Vec<Proposed> {
        let copier = if by_caster {
            self.facts.player
        } else {
            Some(self.controller)
        };
        if let (Some(original), Some(controller), Some(excluded)) =
            (self.subject, copier, self.facts.cast_target)
            && st.in_game(controller)
            && !crate::replacement::stack_copy_prohibited(st, original)
        {
            let mut targets = crate::layers::matching(st, &affected, self.source, controller);
            targets.retain(|&id| id != excluded);
            let targets = eligible_copy_targets(st, original, targets, None);
            if !targets.is_empty() {
                self.work.push(Work::OrderCopies {
                    original,
                    controller,
                    targets,
                });
            }
        }
        Vec::new()
    }

    pub(super) fn eval_gain_and_retarget_spell(
        &mut self,
        st: &mut GameState,
        k: usize,
        effect: Effect,
    ) -> Vec<Proposed> {
        let what = match effect {
            Effect::GainAndRetargetSpell { what } => what,
            _ => TargetRef::Target(0),
        };
        if let Some(Target::Object(object)) = self.target(st, k, what)
            && st.stack_object(object).is_some_and(|so| !so.is_ability())
            && st.in_game(self.controller)
        {
            execute(
                st,
                GameAction::GainSpellControl {
                    object,
                    controller: self.controller,
                },
            );
            if matches!(effect, Effect::GainCopyAndReselectSpell) {
                self.work.push(Work::ReselectCopiedSpells {
                    original: object,
                    first_copy: st.stack.len(),
                });
                self.work.push(Work::CopySpell {
                    original: object,
                    remaining: 1,
                    extra: crate::replacement::extra_spell_copies(st, self.controller, object, 1),
                    new_targets: false,
                    copier: None,
                    fixed_targets: Vec::new(),
                    haste_and_sacrifice: None,
                    except: Vec::new(),
                });
            } else {
                self.work.push(Work::ChangeTargets {
                    object,
                    single: false,
                    chosen: Vec::new(),
                    fresh: false,
                    random_others: false,
                });
            }
        }
        Vec::new()
    }
}
