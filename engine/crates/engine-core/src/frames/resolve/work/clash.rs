//! CR 701.30. Both reveals precede either decision. Only the final
//! decision can commit a change to the order of either library.
use super::*;

impl ResolveFrame {
    pub(in crate::frames::resolve) fn begin_clash(
        &mut self,
        st: &mut GameState,
        k: usize,
        opponent: PlayerId,
        won: Box<Effect>,
        otherwise: Box<Effect>,
    ) {
        if !st.in_game(self.controller) || !st.in_game(opponent) || self.controller == opponent {
            return;
        }
        let mut cards = Vec::new();
        for player in st.apnap_order() {
            if (player == self.controller || player == opponent)
                && let Some(card) = crate::players::library_top(st, player)
            {
                cards.push(card);
                st.emit(Event::Revealed {
                    player,
                    cards: vec![card],
                });
            }
        }
        self.work.push(Work::Clash {
            k,
            opponent,
            cards,
            bottom: Vec::new(),
            won,
            otherwise,
        });
    }

    pub(super) fn resume_clash(
        &mut self,
        st: &mut GameState,
        input: &mut Option<Input>,
        clash: Work,
    ) -> Progress {
        let Work::Clash {
            k,
            opponent,
            cards,
            mut bottom,
            won,
            otherwise,
        } = clash
        else {
            unreachable!("clash continuation")
        };
        if let Some(answer) = input.take() {
            let player = st.object(cards[bottom.len()]).owner;
            let yes = matches!(answer.picked_one(), Some(OptionDesc::Accept));
            bottom.push(yes);
            st.emit(Event::ClashPositionChosen {
                player,
                bottom: yes,
            });
        }
        if let Some(&card) = cards.get(bottom.len()) {
            let player = st.object(card).owner;
            let earlier_bottom = bottom.first().copied();
            self.work.push(Work::Clash {
                k,
                opponent,
                cards,
                bottom,
                won,
                otherwise,
            });
            return Break(Pause::AskOne(
                player,
                ChoiceKind::ClashBottom { earlier_bottom },
                vec![OptionDesc::Accept, OptionDesc::Decline],
            ));
        }

        // Compare the revealed cards, never the new tops. One revealed
        // land can still beat an empty library (CR 701.30d).
        let value = |&id: &ObjectId| chars(st, id).mana_value();
        let winner = cards
            .iter()
            .find(|&&card| {
                cards
                    .iter()
                    .all(|other| card == *other || value(&card) > value(other))
            })
            .map(|&id| st.object(id).owner);
        for (card, to_bottom) in cards.into_iter().zip(bottom) {
            if to_bottom {
                let player = st.object(card).owner;
                execute(
                    st,
                    GameAction::ArrangeLibrary {
                        player,
                        top: Vec::new(),
                        bottom: vec![card],
                        random_bottom: false,
                    },
                );
            }
        }
        st.emit(Event::Clashed {
            player: self.controller,
            opponent,
            winner,
        });
        if let Some(id) = winner {
            crate::triggers::detect_clash_win(st, id);
        }
        let effect = if winner == Some(self.controller) {
            won
        } else {
            otherwise
        };
        self.work.push(Work::Eval { k, effect });
        Continue(())
    }
}
