//! D-2387. CR 610.5, 702.175. Keep the trigger separate from
//! its price so an unpaid instance can never use another payment.
use super::*;
use card_model::{ContinuousEffect, PlayerRule, Trigger};

/// Capture the active grants at announcement. The normal spell
/// duration takes each ability through entry even if its original
/// grantor leaves or changes controllers (CR 400.7b).
pub(super) fn grant_as_cast(st: &mut GameState, player: PlayerId, spell: ObjectId) {
    if !chars(st, spell).is(CardType::Creature) {
        return;
    }
    let grants: Vec<_> = crate::players::in_force(st)
        .into_iter()
        .filter(|r| r.about(player))
        .filter_map(|r| {
            let PlayerRule::CreatureOffspring { trigger, .. } = r.rule else {
                return None;
            };
            Some((r.source, r.printed?, *trigger))
        })
        .collect();
    for (source, card, trigger) in grants {
        execute(
            st,
            GameAction::GrantSpell {
                spell,
                source,
                controller: player,
                effects: vec![ContinuousEffect::GrantAbilities(vec![trigger])],
                until_end_of_turn: false,
                card,
            },
        );
    }
}

impl CastFrame {
    pub(super) fn offspring_grant(
        &self,
        st: &GameState,
        index: usize,
    ) -> Option<(AbilityId, ManaCost)> {
        let grant = self.stack_cast_grant(st, &Trigger::EntersOffspring, index)?;
        let cost = st
            .catalog
            .get(grant.card)
            .abilities
            .iter()
            .find_map(|a| a.offspring_grant(grant.index))?;
        Some((grant, cost.clone()))
    }

    /// CR 601.2b,f. The spell's X and earlier optional prices
    /// have been chosen. Check the next offer against the full bill.
    pub(super) fn can_pay_offspring(&self, st: &GameState, cost: &ManaCost) -> bool {
        let mut price = self.proposal(st);
        price.priced_x = Some(self.x);
        price.reductions = XAdjustments::default();
        price
            .cost
            .get_or_insert_default()
            .symbols
            .extend_from_slice(&cost.symbols);
        self.chosen_payment(st, &price, self.announced_kicks(st))
    }
}
