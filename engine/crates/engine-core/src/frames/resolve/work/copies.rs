//! CR 707.10. Spell or ability copies, their order and eligible targets.

use super::*;

#[derive(Clone, Copy)]
pub(super) enum CopyGrant {
    None,
    Haste,
    HasteAndSacrifice(u16),
}

pub(super) struct CopySpellStep {
    pub(super) fixed_targets: Vec<ObjectId>,
    pub(super) grant: CopyGrant,
    pub(super) copier: Option<PlayerId>,
    pub(super) original: ObjectId,
    pub(super) remaining: u32,
    pub(super) extra: u32,
    pub(super) new_targets: bool,
    pub(super) except: Vec<card_model::CopyExcept>,
}

impl CopySpellStep {
    fn pending(self) -> Work {
        let haste_and_sacrifice = match self.grant {
            CopyGrant::None => None,
            CopyGrant::HasteAndSacrifice(index) => Some(index),
            CopyGrant::Haste => {
                return Work::CopySpellWithHaste {
                    original: self.original,
                    remaining: self.remaining,
                };
            }
        };
        Work::CopySpell {
            fixed_targets: self.fixed_targets,
            haste_and_sacrifice,
            copier: self.copier,
            original: self.original,
            remaining: self.remaining,
            extra: self.extra,
            new_targets: self.new_targets,
            except: self.except,
        }
    }
}

impl ResolveFrame {
    pub(super) fn resume_offer_spell_copies(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        original: ObjectId,
        mut pending: Vec<PlayerId>,
        accepted: u32,
    ) -> Progress {
        if crate::replacement::stack_copy_prohibited(st, original) {
            return Continue(());
        }
        let (copier, remaining) = if let Some(inp) = input.take() {
            let player = inp.decision.player;
            let yes = matches!(inp.picked_one(), Some(OptionDesc::Accept));
            st.emit(Event::MayChosen {
                player,
                object: self.object.expect("resolving offer"),
                yes,
            });
            self.work.push(Work::OfferSpellCopies {
                original,
                pending,
                accepted: accepted + u32::from(yes),
            });
            if !yes {
                return Continue(());
            }
            (player, 1)
        } else if let Some(player) = pending.pop() {
            let is_copy = st.object(original).spell_copy;
            self.work.push(Work::OfferSpellCopies {
                original,
                pending,
                accepted,
            });
            return Break(Pause::AskOne(
                player,
                ChoiceKind::MayCopySpell { is_copy },
                vec![OptionDesc::Accept, OptionDesc::Decline],
            ));
        } else {
            (self.controller, accepted + 1)
        };
        let extra = crate::replacement::extra_spell_copies(st, copier, original, remaining);
        self.work.push(Work::CopySpell {
            fixed_targets: Vec::new(),
            haste_and_sacrifice: None,
            copier: Some(copier),
            original,
            remaining,
            extra,
            new_targets: true,
            except: Vec::new(),
        });
        Continue(())
    }

    pub(super) fn resume_order_copies(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        original: ObjectId,
        controller: PlayerId,
        targets: Vec<ObjectId>,
    ) -> Progress {
        let fixed_targets = if targets.len() == 1 {
            targets
        } else if let Some(inp) = input.take() {
            inp.order().iter().rev().map(|&i| targets[i]).collect()
        } else {
            let options = targets
                .iter()
                .map(|&card| OptionDesc::Card { card })
                .collect();
            self.work.push(Work::OrderCopies {
                original,
                controller,
                targets,
            });
            return Break(Pause::Ask(
                controller,
                ChoiceKind::OrderCopies,
                Primitive::Order,
                options,
            ));
        };
        let remaining = fixed_targets.len() as u32;
        let extra = crate::replacement::extra_spell_copies(st, controller, original, remaining);
        self.work.push(Work::CopySpell {
            haste_and_sacrifice: None,
            copier: Some(controller),
            original,
            remaining,
            fixed_targets,
            extra,
            new_targets: false,
            except: Vec::new(),
        });
        Continue(())
    }

    pub(super) fn resume_copy_spell(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut step: CopySpellStep,
    ) -> Progress {
        let CopySpellStep {
            original,
            grant,
            new_targets,
            ..
        } = step;
        let controller = step.copier.unwrap_or(self.controller);
        if (step.remaining == 0 && step.extra == 0)
            || !st.in_game(controller)
            || crate::replacement::stack_copy_prohibited(st, original)
        {
            return Continue(());
        }
        // CR 707.10c. When only some copies may have new
        // targets, the player can interleave the two groups.
        let additional = if step.remaining == 0 {
            true
        } else if step.extra > 0
            && !new_targets
            && st
                .stack_with_lki(original)
                .is_some_and(|(s, _)| s.all_targets().next().is_some())
        {
            let Some(inp) = input.take() else {
                self.work.push(step.pending());
                return Break(Pause::AskOne(
                    controller,
                    ChoiceKind::AdditionalCopyFirst,
                    vec![OptionDesc::Accept, OptionDesc::Decline],
                ));
            };
            matches!(inp.picked_one(), Some(OptionDesc::Accept))
        } else {
            false
        };
        if additional {
            step.extra -= 1;
        } else {
            step.remaining -= 1;
        }
        let action = if !additional && let Some(id) = step.fixed_targets.pop() {
            GameAction::CopyForTarget {
                original,
                controller,
                target: Target::Object(id),
            }
        } else {
            GameAction::CopyStackObject {
                original,
                controller,
                except: step.except.clone(),
                written_on: self.card,
            }
        };
        let crate::actions::ActionResult::Moved(copy) = execute(st, action) else {
            return Continue(());
        };
        if step.remaining > 0 || step.extra > 0 {
            self.work.push(step.pending());
        }
        // CR 400.7a, 707.10. This is a spell grant, not a
        // modification of the copiable values. It follows
        // the object onto the battlefield as a token.
        if !matches!(grant, CopyGrant::None)
            && st
                .stack_object(copy)
                .is_some_and(|s| s.kind == StackKind::Spell)
            && chars(st, copy).is_permanent_type()
        {
            let mut effects = vec![ContinuousEffect::AddKeywords(vec![
                card_model::Keyword::Haste,
            ])];
            if let CopyGrant::HasteAndSacrifice(index) = grant {
                effects.push(ContinuousEffect::GrantAbilities(vec![index]));
            }
            execute(
                st,
                GameAction::GrantSpell {
                    spell: copy,
                    source: self.source,
                    controller,
                    card: self.card,
                    effects,
                    until_end_of_turn: false,
                },
            );
        }
        // "Whenever you cast or copy …".
        if st
            .stack_object(copy)
            .is_some_and(|s| s.kind == StackKind::Spell)
        {
            crate::triggers::detect_copy(st, controller, copy);
        }
        // CR 707.10c: before the next copy is made.
        if (new_targets || additional)
            && st
                .stack_object(copy)
                .is_some_and(|s| s.all_targets().next().is_some())
        {
            self.work.push(Work::ChangeTargets {
                object: copy,
                single: false,
                chosen: Vec::new(),
                fresh: true,
                random_others: false,
            });
        } else if let Some(targets) = st
            .stack_object(copy)
            .map(|s| s.all_targets().copied().collect::<Vec<_>>())
        {
            // D-089: the copy is put on the stack with its targets.
            crate::triggers::detect_becomes_target(st, copy, &targets);
        }
        Continue(())
    }

    pub(super) fn resume_copy_other_spell_target(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
    ) -> Progress {
        let id = if let Some(inp) = input.take() {
            let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                return Continue(());
            };
            *card
        } else {
            let choices = crate::targeting::other_spell_targets(
                st,
                self.subject,
                self.source,
                self.controller,
            );
            match choices.as_slice() {
                [] => return Continue(()),
                [id] => *id,
                _ => {
                    let player = self.controller;
                    self.work.push(Work::CopyOtherSpellTarget);
                    return Break(Pause::Ask(
                        player,
                        ChoiceKind::ChooseCopyModel,
                        Primitive::PickN { min: 1, max: 1 },
                        choices
                            .into_iter()
                            .map(|card| OptionDesc::Card { card })
                            .collect(),
                    ));
                }
            }
        };
        let event = self.copies(
            crate::copy::values(st, id),
            1,
            Vec::new(),
            (false, false),
            self.controller,
            None,
        );
        let apply = self.apply(st, vec![event]);
        Break(Pause::push(apply))
    }
}
