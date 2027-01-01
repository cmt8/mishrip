//! CR 309. Enter a dungeon or choose the next room.

use super::*;

impl ResolveFrame {
    pub(super) fn resume_venture_step(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        venture: Work,
        player: PlayerId,
    ) -> Progress {
        use card_model::Dungeon;
        if !st.in_game(player) {
            return Continue(());
        }
        // CR 701.49c. Complete this visit before choosing
        // the new dungeon, even with a room still pending.
        if st
            .player(player)
            .undercity
            .is_some_and(|v| v.room.final_room())
        {
            execute(st, GameAction::CompleteDungeon { player });
        }
        let visit = st.player(player).undercity;
        let exits = match visit {
            Some(d) => d.room.exits(),
            None if matches!(venture, Work::VentureUndercity(_)) => {
                &[card_model::DungeonRoom::SecretEntrance][..]
            }
            None => &Dungeon::ORDINARY,
        };
        let room = if let [only] = exits {
            *only
        } else if let Some(answer) = input.take() {
            let Some(OptionDesc::Instruction { index, .. }) = answer.picked_one() else {
                unreachable!()
            };
            exits[usize::from(*index)]
        } else {
            let object = visit.map_or(self.object.unwrap_or(self.source), |d| d.object);
            let options = exits
                .iter()
                .enumerate()
                .map(|(i, &room)| OptionDesc::Instruction {
                    index: i as u8,
                    text: alloc::format!(
                        "{} — {}",
                        if visit.is_some() {
                            room.name()
                        } else {
                            room.dungeon().name()
                        },
                        room.instruction()
                    ),
                })
                .collect();
            self.work.push(venture);
            return Break(Pause::AskOne(
                player,
                ChoiceKind::ChooseOne { object },
                options,
            ));
        };
        execute(st, GameAction::EnterDungeonRoom { player, room });
        Continue(())
    }
}
