//! CR 119–121. Life totals, exchange and card draws.

use super::*;

impl ResolveFrame {
    /// D-2299. Freeze the difference once before any draw is
    /// replaced. The queued instruction runs after the whole batch.
    pub(super) fn eval_defender_hand_draw(&mut self, st: &GameState, k: usize) -> Vec<Proposed> {
        let Some(defender) = self.current_or_last_defender(st) else {
            return Vec::new();
        };
        let you = self.controller;
        let count = st
            .current_or_last_hand_size(defender)
            .saturating_sub(st.current_or_last_hand_size(you));
        self.queue_effect(
            k,
            Effect::If {
                test: Condition::Compare {
                    amount: Amount::DrawnBy(PlayerRef::You),
                    cmp: card_model::Cmp::Exactly,
                    n: st.player(you).drawn_this_turn,
                },
                then: Box::new(Self::optional_hand_entry(CardType::Creature)),
            },
        );
        Proposed::draws(you, count).into_iter().collect()
    }

    pub(super) fn eval_draw_with_damage_controllers(
        &mut self,
        st: &mut GameState,
        count: u32,
    ) -> Vec<Proposed> {
        // CR 608.2h, 121.2c. Freeze the whole set of recipients
        // before any individual draw or replacement begins.
        let mut recipients =
            self.facts.departed_dealer_controllers.unwrap_or(0) | (1 << self.controller.0);
        if let Some(trigger) = self.object.and_then(|id| st.stack_object(id)) {
            for &id in &trigger.remembered {
                if let Some(o) = st.objects.get(&id) {
                    // The player whose untap step phases it in may
                    // have changed after a departure (CR 702.26n).
                    let player = if o.zone == Zone::PhasedOut {
                        o.last_controller
                    } else {
                        crate::layers::controller_of(st, id)
                    };
                    recipients |= 1 << player.0;
                }
            }
        }
        st.apnap_order()
            .into_iter()
            .filter(|p| recipients & (1 << p.0) != 0)
            .filter_map(|p| Proposed::draws(p, count))
            .collect()
    }

    /// CR 608.2b, 701.12c. An illegal target can't supply a life
    /// total, including for a subsequent instruction using both.
    pub(super) fn life_pair(
        &self,
        st: &GameState,
        k: usize,
        rule: &card_model::LifeExchange,
    ) -> Option<[PlayerId; 2]> {
        use card_model::LifeExchange;
        let (a, b) = match rule {
            LifeExchange::Players | LifeExchange::TokenForDifference { .. } => {
                (PlayerRef::Target(0), PlayerRef::Target(1))
            }
            LifeExchange::Opponent | LifeExchange::DrawForLoss => {
                (PlayerRef::You, PlayerRef::Target(0))
            }
        };
        let a = self.player(st, k, a)?;
        let b = self.player(st, k, b)?;
        (a != b).then_some([a, b])
    }

    pub(super) fn can_exchange_totals(st: &GameState, [a, b]: [PlayerId; 2]) -> bool {
        crate::players::can_exchange_life(st, a, st.player(b).life)
            && crate::players::can_exchange_life(st, b, st.player(a).life)
    }

    pub(super) fn eval_exchange_totals(
        &mut self,
        st: &GameState,
        k: usize,
        rule: card_model::LifeExchange,
    ) -> Vec<Proposed> {
        use card_model::LifeExchange;
        let Some(players @ [a, b]) = self.life_pair(st, k, &rule) else {
            return Vec::new();
        };
        let allowed = Self::can_exchange_totals(st, players);
        match rule {
            // Both targets are legal. Even if life changes are
            // prohibited, the two totals still have a difference.
            LifeExchange::TokenForDifference { token } => {
                self.work
                    .push(Work::LifeDifferenceToken { k, players, token });
            }
            LifeExchange::DrawForLoss if allowed => {
                self.queue_effect(
                    k,
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::LifeLostThisWay,
                    },
                );
                self.work.push(Work::LifeLost {
                    before: vec![(a, st.player(a).life)],
                });
            }
            _ => {}
        }
        if !allowed {
            return Vec::new();
        }
        // CR 119.5, 701.12c. Derive both changes from the same
        // state, then process them together through replacements.
        Proposed::set_life(st, a, st.player(b).life)
            .into_iter()
            .chain(Proposed::set_life(st, b, st.player(a).life))
            .collect()
    }

    pub(super) fn eval_exchange_life_with_stat(
        &mut self,
        st: &mut GameState,
        k: usize,
        who: PlayerRef,
        stat: card_model::CreatureStat,
    ) -> Vec<Proposed> {
        let Some(player) = self.player(st, k, who) else {
            return Vec::new();
        };
        if st
            .objects
            .get(&self.source)
            .is_none_or(|o| o.zone != Zone::Battlefield)
        {
            return Vec::new();
        }
        let c = chars(st, self.source);
        let value = match stat {
            card_model::CreatureStat::Power => c.power,
            card_model::CreatureStat::Toughness => c.toughness,
        };
        let Some(total) = value.filter(|_| c.is(CardType::Creature)) else {
            return Vec::new();
        };
        if !crate::players::can_exchange_life(st, player, total) {
            return Vec::new();
        }
        let change = Proposed::SetBaseStat {
            object: self.source,
            controller: self.controller,
            card: self.card,
            stat,
            value: st.player(player).life,
        };
        Proposed::set_life(st, player, total)
            .into_iter()
            .chain(core::iter::once(change))
            .collect()
    }

    pub(super) fn eval_set_life(
        &mut self,
        st: &mut GameState,
        k: usize,
        who: PlayerRef,
        amount: Amount,
    ) -> Vec<Proposed> {
        let players = self.players_apnap(st, k, who);
        // CR 107.1b, 701.10d. Doubling and comparing
        // life totals preserve negative values.
        match &amount {
            Amount::Calc(base, card_model::Calc::Times(2)) if **base == Amount::LifeOf(who) => {
                players
                    .into_iter()
                    .filter_map(|p| Proposed::set_life(st, p, st.player(p).life.saturating_mul(2)))
                    .collect()
            }
            Amount::Among {
                of,
                what: card_model::Aggregate::TotalToughness,
            } => {
                let total =
                    self.matching(st, of)
                        .into_iter()
                        .map(|id| i64::from(chars(st, id).toughness.unwrap_or(0)))
                        .sum::<i64>()
                        .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
                players
                    .into_iter()
                    .filter_map(|p| Proposed::set_life(st, p, total))
                    .collect()
            }
            Amount::LifeAmong {
                players: card_model::Who::Any,
                highest,
            } => {
                let lives = players.iter().map(|&p| st.player(p).life);
                let Some(total) = (if *highest { lives.max() } else { lives.min() }) else {
                    return Vec::new();
                };
                players
                    .into_iter()
                    .filter_map(|p| Proposed::set_life(st, p, total))
                    .collect()
            }
            _ => self
                .amounts_for(st, k, &amount, players)
                .into_iter()
                .filter_map(|(p, n)| {
                    Proposed::set_life(st, p, i32::try_from(n).unwrap_or(i32::MAX))
                })
                .collect(),
        }
    }
}
