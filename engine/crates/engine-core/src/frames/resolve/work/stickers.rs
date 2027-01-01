//! CR 123.3, 123.6. The trigger's controller chooses the sticker.
//! The current controller of the permanent chooses the word boundary.
use super::*;
use crate::Response;
use crate::stickers::{self, NameStickerId};

fn vowel_count(word: &str) -> u32 {
    b"AEIOUY"
        .iter()
        .filter(|&&v| word.bytes().any(|b| b.eq_ignore_ascii_case(&v)))
        .count() as u32
}

impl ResolveFrame {
    pub(super) fn resume_name_sticker(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        reward: card_model::NameStickerReward,
        selected: Option<NameStickerId>,
    ) -> Progress {
        let player = self.controller;
        let object = self.source;
        if !st.in_game(player)
            || !st
                .objects
                .get(&object)
                .is_some_and(|o| o.zone == Zone::Battlefield && o.owner == player)
        {
            return Continue(());
        }
        let id = if let Some(id) = selected {
            let Response::Pick(positions) = input.take().expect("sticker position").response else {
                unreachable!("position")
            };
            let after = positions[0] as u32;
            let count = vowel_count(id.word(st, player).expect("chosen sticker"));
            execute(
                st,
                GameAction::PlaceNameSticker {
                    player,
                    object,
                    id,
                    after,
                },
            );
            if count != 0 {
                self.queue_effect(0, reward.instruction(count));
            }
            return Continue(());
        } else if let Some(inp) = input.take() {
            let Some(OptionDesc::NameSticker { id, .. }) = inp.picked_one() else {
                return Continue(());
            };
            *id
        } else {
            let options: Vec<_> = stickers::available(st, player)
                .into_iter()
                .map(|id| OptionDesc::NameSticker {
                    id,
                    word: id.word(st, player).expect("available sticker").into(),
                })
                .collect();
            if options.is_empty() {
                return Continue(());
            }
            self.work.push(Work::NameSticker {
                reward,
                selected: None,
            });
            return Break(Pause::Ask(
                player,
                ChoiceKind::ChooseNameSticker { object },
                Primitive::PickN { min: 0, max: 1 },
                options,
            ));
        };
        let c = chars(st, object);
        let word = id.word(st, player).expect("selected sticker");
        let options = stickers::boundaries(&c.name)
            .map(|after| OptionDesc::CardName {
                name: stickers::insert(&c.name, word, after),
            })
            .collect();
        self.work.push(Work::NameSticker {
            reward,
            selected: Some(id),
        });
        Break(Pause::Ask(
            c.controller,
            ChoiceKind::ChooseStickerPosition { object, id },
            Primitive::PickN { min: 1, max: 1 },
            options,
        ))
    }
}
