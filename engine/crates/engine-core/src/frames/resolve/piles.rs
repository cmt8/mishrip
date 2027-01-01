//! CR 101.4, 608.2d. Choose or partition sets of permanents.

use super::*;

impl ResolveFrame {
    pub(super) fn eval_opponents_divide_creatures(
        &mut self,
        st: &mut GameState,
        k: usize,
    ) -> Vec<Proposed> {
        let view = crate::layers::view(st);
        let mut groups = Vec::new();
        for player in self.players_apnap(st, k, PlayerRef::EachOpponent) {
            let cards: Vec<_> = st
                .zones
                .battlefield
                .iter()
                .copied()
                .filter(|id| {
                    view.get(id)
                        .is_some_and(|c| c.controller == player && c.is(CardType::Creature))
                })
                .collect();
            if !cards.is_empty() {
                groups.push((player, cards));
            }
        }
        self.work.push(Work::OpposingPiles {
            groups,
            first: Vec::new(),
            chosen: Vec::new(),
        });
        Vec::new()
    }

    pub(super) fn eval_keep_by_type(
        &mut self,
        st: &mut GameState,
        effect: Effect,
    ) -> Vec<Proposed> {
        let (spec, vow) = match effect {
            Effect::KeepByType(spec) => (spec, None),
            Effect::KeepCreatureWithVow { restriction } => (
                card_model::KeepByType {
                    kinds: vec![CardType::Creature],
                    opponents_only: false,
                    choose_for_all: false,
                    spare_lands: false,
                    sacrifice_only: None,
                    spare_shared_creatures: false,
                    nonland_choices: false,
                },
                Some(restriction),
            ),
            _ => unreachable!(),
        };
        let pending = st
            .apnap_order()
            .into_iter()
            .filter(|&p| !spec.opponents_only || p != self.controller)
            .flat_map(|p| spec.kinds.iter().map(move |&kind| (p, kind)))
            .collect();
        self.work.push(Work::KeepByType {
            spec,
            vow,
            pending,
            chosen: Vec::new(),
        });
        Vec::new()
    }

    pub(super) fn eval_creature_extreme(
        &mut self,
        st: &mut GameState,
        k: usize,
        effect: Effect,
    ) -> Vec<Proposed> {
        let who = match effect {
            Effect::TargetedSacrificeStrongest => PlayerRef::TargetedPlayers,
            Effect::DefendingPlayerSacrificesWeakest => PlayerRef::DefendingPlayer,
            _ => PlayerRef::EachOpponent,
        };
        let mut order = self.players_apnap(st, k, who);
        if matches!(effect, Effect::OpponentsWhoLostLifeSacrificeStrongest) {
            order.retain(|&p| st.player(p).life_lost_this_turn > 0);
        }
        self.begin_player_choices(
            match effect {
                Effect::ReturnOpponentsGreatestManaCreatures => {
                    PlayerChoice::ReturnGreatestManaCreature
                }
                Effect::OpponentsExileStrongest => PlayerChoice::ExileStrongest,
                Effect::DefendingPlayerSacrificesWeakest => PlayerChoice::SacrificeWeakest,
                _ => PlayerChoice::SacrificeStrongest,
            },
            1,
            order,
        );
        Vec::new()
    }
}
