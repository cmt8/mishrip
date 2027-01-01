//! CR 106. Select mana types for an instruction that adds mana.

use super::*;

impl ResolveFrame {
    pub(super) fn resume_add_mana_combination(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        player: PlayerId,
        of: Vec<crate::mana::ManaType>,
        count: u32,
    ) -> Progress {
        if let Some(inp) = input.take() {
            let crate::decision::Response::Allocate(shares) = inp.response else {
                unreachable!("mana combination needs an allocation")
            };
            let mut mask = 0;
            for (mana, n) in of.into_iter().zip(shares) {
                for _ in 0..n {
                    self.add_mana(st, player, mana);
                    mask |= 1 << mana.index();
                }
            }
            self.mana_added(st, player, mask);
            if st.is_over() {
                return Break(Pause::Finish(Flow::done()));
            }
        } else if st.in_game(player) {
            let options: Vec<_> = of.iter().map(|&mana| OptionDesc::Mana { mana }).collect();
            self.work
                .push(Work::AddManaCombination { player, of, count });
            return Break(Pause::Ask(
                player,
                ChoiceKind::ManaCombination,
                Primitive::Allocate {
                    total: count,
                    per_min: vec![0; options.len()],
                    per_max: vec![count; options.len()],
                },
                options,
            ));
        }
        Continue(())
    }

    pub(super) fn resume_add_mana_of(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        player: PlayerId,
        of: Vec<crate::mana::ManaType>,
        count: u32,
        chooser: Option<PlayerId>,
    ) -> Progress {
        let mana = match input.take() {
            Some(inp) => match inp.picked_one() {
                Some(OptionDesc::Mana { mana }) => Some(*mana),
                other => unreachable!("{other:?}"),
            },
            None if of.len() == 1 => Some(of[0]),
            None if st.in_game(player) => {
                let options = of.iter().map(|&mana| OptionDesc::Mana { mana }).collect();
                self.work.push(Work::AddManaOf {
                    player,
                    of,
                    count,
                    chooser,
                });
                return Break(Pause::AskOne(
                    chooser.unwrap_or(player),
                    ChoiceKind::ChooseColor,
                    options,
                ));
            }
            None => None,
        };
        if let Some(mana) = mana {
            for _ in 0..count {
                self.add_mana(st, player, mana);
            }
            // D-608. CR 603.4. Count actual positive production,
            // not the choice to add mana. Reuse Work::May's
            // check at resolution for other pending instances.
            if count > 0
                && let Some(ability) = self.ability
                && matches!(
                    st.catalog.ability(ability),
                    AbilityDef::Triggered {
                        when: card_model::Trigger::MainBeforeMana,
                        ..
                    }
                )
            {
                execute(
                    st,
                    GameAction::NoteActionTaken {
                        source: self.source,
                        ability,
                        player,
                    },
                );
            }
            self.mana_added(st, player, 1 << mana.index());
            if st.is_over() {
                return Break(Pause::Finish(Flow::done()));
            }
        }
        Continue(())
    }
}
