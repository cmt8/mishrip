//! D-1900. Room choices use the resolving controller, even on
//! a copy after its original command-zone object has gone.
use super::*;

impl ResolveFrame {
    pub(super) fn dungeon_action(
        &mut self,
        st: &GameState,
        k: usize,
        action: card_model::DungeonAction,
    ) {
        use card_model::DungeonAction;
        let choice = match action {
            DungeonAction::OublietteSacrifices => {
                self.work.push(Work::Oubliette(Vec::new()));
                return;
            }
            DungeonAction::DrawThreeAndCast => {
                self.work.push(Work::DrawForRoom {
                    left: 3,
                    cards: Vec::new(),
                });
                return;
            }
            DungeonAction::Veils => PlayerChoice::DiscardOrLose { life: 2 },
            DungeonAction::Sandfall => PlayerChoice::SacrificeOrLose {
                k,
                what: Box::new(Selector {
                    types: vec![CardType::Artifact, CardType::Land, CardType::Creature],
                    ..Selector::default()
                }),
                life: Box::new(Amount::Fixed(2)),
            },
        };
        self.begin_player_choices(choice, 1, self.players_apnap(st, k, PlayerRef::Each));
    }

    /// CR 609.3. Accept a permanent if all chosen objects can
    /// still be assigned distinct roles. Do not lock a creature
    /// artifact into one role before the next selection.
    pub(super) fn oubliette_choices(&self, st: &GameState, chosen: &[ObjectId]) -> Vec<OptionDesc> {
        fn fits(st: &GameState, ids: &[ObjectId], used: u8) -> bool {
            let Some((&id, rest)) = ids.split_first() else {
                return true;
            };
            let c = chars(st, id);
            [CardType::Creature, CardType::Artifact, CardType::Land]
                .into_iter()
                .enumerate()
                .any(|(i, t)| used & (1 << i) == 0 && c.is(t) && fits(st, rest, used | (1 << i)))
        }
        if chosen.len() == 3 {
            return Vec::new();
        }
        let mut candidates = chosen.to_vec();
        st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| {
                if chosen.contains(&id)
                    || chars(st, id).controller != self.controller
                    || !crate::layers::can_sacrifice(st, id)
                    || self.prohibited_move(st, id, false)
                {
                    return false;
                }
                candidates.push(id);
                let ok = fits(st, &candidates, 0);
                candidates.pop();
                ok
            })
            .map(|card| OptionDesc::Card { card })
            .collect()
    }
}
