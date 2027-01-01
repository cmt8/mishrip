//! CR 101.4, 608.2d. Resolve sacrifice choices and their alternatives.

use super::*;

pub(super) struct SacrificeChoicePlan {
    pub(super) who: PlayerRef,
    pub(super) cards: Vec<Selector>,
    pub(super) amount: Option<Amount>,
    pub(super) up_to: bool,
    pub(super) greatest_mana_value: bool,
}

impl ResolveFrame {
    pub(super) fn eval_sacrifice_choice(
        &mut self,
        st: &mut GameState,
        k: usize,
        SacrificeChoicePlan {
            who,
            cards,
            amount,
            up_to,
            greatest_mana_value,
        }: SacrificeChoicePlan,
    ) -> Vec<Proposed> {
        self.begin_player_choices(
            PlayerChoice::SacrificeFrom {
                cards,
                up_to,
                greatest_mana_value,
            },
            amount
                .as_ref()
                .map_or(st.zones.battlefield.len() as u32, |a| self.amount(st, k, a)),
            self.players_apnap(st, k, who),
        );
        Vec::new()
    }

    pub(super) fn eval_sacrifice_to_tap(
        &mut self,
        st: &mut GameState,
        k: usize,
        what: CardType,
        gain: u32,
        draw: u32,
    ) -> Vec<Proposed> {
        let paid = Effect::Seq(vec![
            Effect::Tap { what: ObjRef::This },
            Effect::GainLife {
                who: PlayerRef::You,
                amount: Amount::Fixed(gain),
            },
            Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::Fixed(draw),
            },
        ]);
        self.begin_player_choices(
            PlayerChoice::SacrificeFor {
                k,
                what: Box::new(Selector {
                    types: vec![what],
                    ..Default::default()
                }),
                paid: Box::new(paid),
            },
            1,
            self.players_apnap(st, k, PlayerRef::EachOpponent),
        );
        Vec::new()
    }

    pub(super) fn eval_opponents_sacrifice_or_discard(
        &mut self,
        st: &mut GameState,
        k: usize,
        cards: Vec<Selector>,
    ) -> Vec<Proposed> {
        // CR 101.4, 608.2c. Determine inability with the
        // normal sacrifice restrictions, before anyone moves
        // a permanent. Each instruction is a separate batch.
        let sacrifice = PlayerChoice::SacrificeFrom {
            cards,
            up_to: false,
            greatest_mana_value: false,
        };
        let (able, unable): (Vec<_>, Vec<_>) = self
            .players_apnap(st, k, PlayerRef::EachOpponent)
            .into_iter()
            .partition(|&p| !each_player_options(st, &sacrifice, p, self).1.is_empty());
        for (order, choice) in [(unable, PlayerChoice::Discard), (able, sacrifice)] {
            if !order.is_empty() {
                self.begin_player_choices(choice, 1, order);
            }
        }
        Vec::new()
    }
}
