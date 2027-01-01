//! CR 701.55. Both public options remain available even if impossible.
//! Finish the chosen instruction before any later opponent chooses.

use super::*;
use card_model::VillainousChoice;

impl ResolveFrame {
    fn villainous_answer(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        player: PlayerId,
        ask: impl FnOnce() -> (Work, [alloc::string::String; 2]),
    ) -> core::ops::ControlFlow<Pause, u8> {
        let object = self.object.expect("resolving");
        let Some(answer) = input.take() else {
            let (work, texts) = ask();
            self.work.push(work);
            let options = texts
                .into_iter()
                .enumerate()
                .map(|(i, text)| OptionDesc::Instruction {
                    index: i as u8,
                    text,
                })
                .collect();
            return Break(Pause::AskOne(
                player,
                ChoiceKind::ChooseOne { object },
                options,
            ));
        };
        let Some(OptionDesc::Instruction { index, text }) = answer.picked_one() else {
            unreachable!()
        };
        st.emit(Event::InstructionChosen {
            player,
            object,
            index: *index,
            text: text.clone(),
        });
        Continue(*index)
    }

    pub(super) fn resume_villainous_choice(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        k: usize,
        mut players: Vec<PlayerId>,
        choice: VillainousChoice,
    ) -> Progress {
        while players.last().is_some_and(|&p| !st.in_game(p)) {
            players.pop();
        }
        let Some(&player) = players.last() else {
            return Continue(());
        };
        let index = self.villainous_answer(st, input, player, || {
            let labels = match choice {
                VillainousChoice::DrawOrDiscardAfterLoss { .. } => [
                    "The ability's controller draws a card.".into(),
                    "Discard a card.".into(),
                ],
                VillainousChoice::DiscardOrCast { count } => [
                    if count == 1 {
                        "Discard one card.".into()
                    } else {
                        alloc::format!("Discard {count} cards.")
                    },
                    "The spell's controller may cast a spell from their hand without paying its mana cost."
                        .into(),
                ],
            };
            let work = Work::VillainousChoice {
                k,
                players: core::mem::take(&mut players),
                choice: choice.clone(),
            };
            (work, labels)
        })?;
        players.pop();
        if !players.is_empty() {
            self.work.push(Work::VillainousChoice {
                k,
                players,
                choice: choice.clone(),
            });
        }
        match choice {
            VillainousChoice::DrawOrDiscardAfterLoss { .. } => {
                if index == 0 {
                    self.queue_effect(
                        k,
                        Effect::Draw {
                            who: PlayerRef::You,
                            amount: card_model::Amount::Fixed(1),
                        },
                    );
                } else {
                    self.begin_player_choices(PlayerChoice::Discard, 1, vec![player]);
                }
            }
            VillainousChoice::DiscardOrCast { count } => {
                if index == 0 {
                    self.begin_player_choices(PlayerChoice::Discard, count, vec![player]);
                } else {
                    self.queue_effect(
                        k,
                        Effect::PlayNow {
                            from: card_model::PlaySource::Zone {
                                zone: card_model::CardZone::Hand,
                                cards: Vec::new(),
                            },
                            cast_only: true,
                            spells: Vec::new(),
                            free: true,
                            optional: true,
                            count: Some(1),
                        },
                    );
                }
            }
        }
        Continue(())
    }

    pub(super) fn resume_villainous_exile(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        mut players: Vec<PlayerId>,
        count: u32,
    ) -> Progress {
        let Some(&player) = players.last() else {
            return Continue(());
        };
        if !st.in_game(player) {
            players.pop();
            self.work.push(Work::VillainousExile { players, count });
            return Continue(());
        }
        let index = self.villainous_answer(st, input, player, || {
            let work = Work::VillainousExile {
                players: core::mem::take(&mut players),
                count,
            };
            let labels = [
                "Exile until a nonland card. The spell's controller may cast it for free.".into(),
                alloc::format!(
                    "Exile the top {count} cards and take damage equal to their total mana value."
                ),
            ];
            (work, labels)
        })?;
        players.pop();
        self.work.push(Work::VillainousExile { players, count });
        if index == 0 {
            self.work.push(Work::ExileNonlands {
                players: vec![player],
                pending: Vec::new(),
                found: Vec::new(),
                after_exclusion: None,
            });
        } else {
            let ids = top_cards(st, player, count);
            if !ids.is_empty() {
                let cards = ids.iter().map(|&id| st.object(id).card_instance).collect();
                self.work.push(Work::DamageFromExile { player, cards });
                let events = ids
                    .into_iter()
                    .map(|id| Proposed::moving(id, Zone::Exile, MoveCause::Rule))
                    .collect();
                let apply = self.apply(st, events);
                return Break(Pause::push(apply));
            }
        }
        Continue(())
    }
}
