//! CR 614.13a. Pay an entry copy's two-card cost before the
//! permanent enters and before choosing which card supplies its values.

use super::*;

impl ApplyFrame {
    pub(super) fn pay_copy_pair(&mut self, st: &GameState, key: RepKey, input: &Input) -> Flow {
        self.choosing = Some(key);
        if input.decision.kind == ChoiceKind::ExileFromGraveyard {
            let picks = input.picked();
            let [
                OptionDesc::Card { card: first },
                OptionDesc::Card { card: second },
            ] = picks.as_slice()
            else {
                unreachable!("exactly two graveyard cards")
            };
            let cards = [*first, *second];
            self.exiling_pair = Some(cards.map(|id| st.object(id).card_instance));
            let moves = cards
                .into_iter()
                .map(|card| Proposed::moving(card, Zone::Exile, MoveCause::Rule))
                .collect();
            return Flow::Continue(vec![self.suspend(), Frame::Apply(Self::new(st, moves))]);
        }
        let moving = self.moving_ids();
        let options = crate::replacement::copy_pair_candidates(st, &moving)
            .map(|card| OptionDesc::Card { card })
            .collect();
        Flow::ask(
            self.suspend(),
            input.decision.player,
            ChoiceKind::ExileFromGraveyard,
            Primitive::PickN { min: 2, max: 2 },
            options,
        )
    }

    /// CR 400.7. Follow just the paid physical cards across the
    /// child's simultaneous moves. Decisions always use the new IDs.
    pub(super) fn choose_from_pair(
        &mut self,
        st: &GameState,
        cards: [crate::CardInstanceId; 2],
    ) -> Option<Flow> {
        let options: Vec<_> = st
            .zones
            .exile
            .iter()
            .copied()
            .filter(|&id| cards.contains(&st.object(id).card_instance))
            .map(|card| OptionDesc::Card { card })
            .collect();
        if options.len() != 2 {
            let key = self.choosing.take().expect("pending copy");
            self.queue[0].applied.push(key);
            return None;
        }
        let player =
            crate::replacement::entering_controller(st, &self.queue[0].event).expect("entry");
        Some(Flow::ask_one(
            self.suspend(),
            player,
            ChoiceKind::ChooseCopyModel,
            options,
        ))
    }
}

pub(super) fn other_power(
    st: &GameState,
    input: &Input,
    model: ObjectId,
) -> Option<card_model::CopyCounters> {
    let other = input
        .decision
        .options
        .iter()
        .find_map(|option| match option {
            OptionDesc::Card { card } if *card != model => Some(*card),
            _ => None,
        })?;
    let power = chars(st, other).power?;
    (power > 0).then_some(card_model::CopyCounters::PlusOne(power as u32))
}
