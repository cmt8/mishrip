//! CR 500. Add phases and turns in the specified order.

use super::*;

pub(super) struct ExtraPhasesPlan {
    pub(super) phase: card_model::AddedPhase,
    pub(super) after: card_model::PhaseBoundary,
    pub(super) count: Amount,
    pub(super) followed_by_main: bool,
    pub(super) untap_trigger: Option<u16>,
}

impl ResolveFrame {
    pub(super) fn eval_extra_phases(
        &mut self,
        st: &mut GameState,
        k: usize,
        ExtraPhasesPlan {
            phase,
            after,
            count,
            followed_by_main,
            untap_trigger,
        }: ExtraPhasesPlan,
    ) -> Vec<Proposed> {
        if st.turn.at_boundary(after) {
            let count = self.amount(st, k, &count);
            let delayed = untap_trigger.map(|index| {
                let delayed = crate::effects::Delayed {
                    subject_lki: None,
                    until_your_turn: false,
                    through_next_turn_of: None,
                    until_end_of_combat: false,
                    id: 0,
                    ability: card_model::AbilityId::granted(self.card, index),
                    source: self.source,
                    source_card: self.card,
                    source_lki: self.source_chars(st),
                    controller: self.controller,
                    facts: Default::default(),
                    objects: Vec::new(),
                    every_time: false,
                    from_turn: st.turn.turn_number,
                    until_turn: Some(st.turn.turn_number),
                };
                let crate::actions::ActionResult::Delayed(id) =
                    execute(st, GameAction::AddDelayed { delayed })
                else {
                    unreachable!()
                };
                id
            });
            execute(
                st,
                GameAction::GrantExtraPhases {
                    after,
                    phase,
                    count,
                    followed_by_main,
                    delayed,
                    redirected: None,
                },
            );
        }
        Vec::new()
    }

    pub(super) fn eval_extra_turns(
        &mut self,
        st: &mut GameState,
        k: usize,
        who: PlayerRef,
        count: Amount,
        special: Option<card_model::ExtraTurnRule>,
    ) -> Vec<Proposed> {
        use crate::turn::{ExtraTurns, TurnEffect};
        use card_model::ExtraTurnRule;
        let count = self.amount(st, k, &count);
        let ability = |index| card_model::AbilityId::granted(self.card, index);
        let special = special.map(|rule| match rule {
            ExtraTurnRule::SkipUntap(index) => TurnEffect::SkipUntap {
                source: self.source,
                ability: ability(index),
            },
            ExtraTurnRule::LoseAtEnd(index) => {
                TurnEffect::LoseAtEnd(Box::new(crate::effects::Delayed {
                    subject_lki: None,
                    until_your_turn: false,
                    through_next_turn_of: None,
                    until_end_of_combat: false,
                    id: 0,
                    ability: ability(index),
                    source: self.source,
                    source_card: self.card,
                    source_lki: self.source_chars(st),
                    controller: self.controller,
                    facts: Default::default(),
                    objects: Vec::new(),
                    every_time: false,
                    // The turn number is not known yet. Other extra turns
                    // can be inserted before this one.
                    from_turn: 0,
                    until_turn: None,
                }))
            }
        });
        // CR 500.7. Insert in APNAP order, play in reverse.
        for player in self.players_apnap(st, k, who) {
            execute(
                st,
                GameAction::GrantExtraTurns(ExtraTurns {
                    player,
                    count,
                    special: special.clone(),
                }),
            );
        }
        Vec::new()
    }
}
