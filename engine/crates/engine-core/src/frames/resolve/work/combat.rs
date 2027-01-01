//! CR 508.4, 608.2d. Attack destinations and fights.

use super::*;

impl ResolveFrame {
    pub(super) fn resume_reselect_attack(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        attacker: ObjectId,
    ) -> Progress {
        let options = crate::frames::combat::attack_options(
            st,
            crate::layers::controller_of(st, attacker),
            attacker,
        );
        let choice = if let Some(inp) = input.take() {
            inp.picked_one().expect("one defender").clone()
        } else {
            match options.as_slice() {
                [] => return Continue(()),
                [only] => only.clone(),
                _ => {
                    let p = self.controller;
                    self.work.push(Work::ReselectAttack(attacker));
                    return Break(Pause::AskOne(
                        p,
                        ChoiceKind::ChooseDefender { attacker },
                        options,
                    ));
                }
            }
        };
        let (attacker, defender, planeswalker, battle) =
            crate::frames::combat::chosen_destination(st, &choice);
        execute(
            st,
            GameAction::ReselectAttack {
                attacker,
                defender,
                planeswalker,
                battle,
            },
        );
        Continue(())
    }

    pub(super) fn resume_pair_fights(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut unpaired: Vec<ObjectId>,
        mut pool: Vec<ObjectId>,
        mut pairs: Vec<(ObjectId, ObjectId)>,
    ) -> Progress {
        if let Some(&other) = unpaired.last() {
            let chosen = if let Some(inp) = input.take() {
                let Some(OptionDesc::Card { card }) = inp.picked_one() else {
                    unreachable!()
                };
                *card
            } else if let [card] = pool.as_slice() {
                *card
            } else {
                let p = self.controller;
                if !st.in_game(p) {
                    return Continue(());
                }
                let options = pool.iter().map(|&card| OptionDesc::Card { card }).collect();
                self.work.push(Work::PairFights {
                    unpaired,
                    pool,
                    pairs,
                });
                return Break(Pause::AskOne(
                    p,
                    ChoiceKind::ChooseFighter { other },
                    options,
                ));
            };
            unpaired.pop();
            pool.retain(|&id| id != chosen);
            pairs.push((other, chosen));
            self.work.push(Work::PairFights {
                unpaired,
                pool,
                pairs,
            });
            return Continue(());
        }
        let mut damage = Vec::new();
        let mut controllers = Vec::new();
        for (a, b) in pairs {
            let fighter = |id| TargetInfo::now(st, id).filter(|t| t.chars.is(CardType::Creature));
            if let (Some(a), Some(b)) = (fighter(a), fighter(b)) {
                controllers.extend([a.chars.controller, b.chars.controller]);
                damage.extend(Self::fight_damage(st, a, b));
            }
        }
        if !damage.is_empty() {
            crate::triggers::detect_fights(st, &controllers);
            let apply = self.apply(st, damage);
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    pub(super) fn resume_choose_damage_recipient(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        opponent: Option<PlayerId>,
        amount: u32,
    ) -> Progress {
        let target = if let Some(inp) = input.take() {
            match inp.picked_one() {
                Some(OptionDesc::Player { player }) => DamageTarget::Player(*player),
                Some(OptionDesc::Card { card }) => DamageTarget::Object(*card),
                _ => unreachable!(),
            }
        } else {
            // CR 115.10. Shroud, hexproof and ward have no
            // bearing on this public, untargeted choice.
            let players = opponent.map_or_else(|| st.apnap_order(), |p| vec![p]);
            let mut options: Vec<_> = players
                .into_iter()
                .map(|player| OptionDesc::Player { player })
                .collect();
            for &id in &st.zones.battlefield {
                let c = chars(st, id);
                if match opponent {
                    Some(p) => c.controller == p && c.is(CardType::Planeswalker),
                    None => c.is(CardType::Creature),
                } {
                    options.push(OptionDesc::Card { card: id });
                }
            }
            if options.len() > 1 {
                self.work
                    .push(Work::ChooseDamageRecipient { opponent, amount });
                let player = self.controller;
                return Break(Pause::AskOne(
                    player,
                    ChoiceKind::ChooseDamageRecipient { amount },
                    options,
                ));
            }
            let Some(OptionDesc::Player { player }) = options.first() else {
                return Continue(());
            };
            DamageTarget::Player(*player)
        };
        if amount > 0 {
            let damage = self.damage(st, target, amount);
            let apply = self.apply(st, vec![damage]);
            return Break(Pause::push(apply));
        }
        Continue(())
    }

    pub(super) fn resume_choose_damage_source(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        sources: Vec<ObjectId>,
    ) -> Progress {
        if let Some(inp) = input.take() {
            let Some(OptionDesc::DamageDealer { index, .. }) = inp.picked_one() else {
                unreachable!()
            };
            let reflection = crate::effects::Reflection {
                chosen: sources[*index],
                spell: self.source,
                characteristics: self.source_chars(st),
            };
            execute(
                st,
                GameAction::AddReflection {
                    player: self.controller,
                    reflection: Box::new(reflection),
                },
            );
        } else if !sources.is_empty() {
            let options = sources
                .iter()
                .enumerate()
                .map(|(index, &source)| {
                    let label = damage_source_name(st, source, index);
                    OptionDesc::DamageDealer { index, label }
                })
                .collect();
            let player = self.controller;
            self.work.push(Work::ChooseDamageSource(sources));
            return Break(Pause::AskOne(
                player,
                ChoiceKind::ChooseDamageSource,
                options,
            ));
        }
        Continue(())
    }
}
