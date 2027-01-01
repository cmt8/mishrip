//! CR 706. Dice outcomes and the instructions that use them.

use super::*;

impl ResolveFrame {
    /// CR 706.1–4 (2026-11-06). No new mode, target selection
    /// or priority between the roll, its table and its continuation.
    pub(super) fn finish_roll(
        &mut self,
        st: &mut GameState,
        k: usize,
        player: PlayerId,
        roll: card_model::DiceRoll,
        natural: Vec<u32>,
    ) {
        use crate::events::die_result;
        // CR 107.1b, 706.2. A negative modifier can reduce a die
        // result. Only the final value has a floor of zero.
        let modifier = match &roll.modifier {
            Amount::YourSacrificedToughness => i64::from(self.your_sacrificed_toughness()),
            Amount::Greatest {
                of,
                what: card_model::Measure::Power,
            } => crate::layers::matching(st, of, self.source, self.controller)
                .into_iter()
                .filter_map(|id| chars(st, id).power)
                .map(i64::from)
                .max()
                .unwrap_or(0),
            other => i64::from(self.amount(st, k, other)),
        };
        let modifier = if roll.subtract { -modifier } else { modifier };
        let sides = roll.sides;
        let result = if roll.difference {
            natural[0].abs_diff(natural[1])
        } else {
            natural
                .iter()
                .fold(0u32, |sum, n| sum.saturating_add(die_result(*n, modifier)))
        };
        st.emit(Event::DiceRolled {
            player,
            sides,
            natural: natural.clone(),
            modifier,
        });
        crate::triggers::detect_dice(st, player, sides, &natural, modifier);
        if let Some(Work::EntryCounters { total, .. }) = self.work.last_mut() {
            *total = result;
            return;
        }
        if let Some(Work::AttackRolls { results, .. }) = self.work.last_mut() {
            results.push(result);
            return;
        }
        if roll.tally.is_some() && !roll.highest_only {
            // CR 706.4. The batch itself may be the entire effect.
            let Some(effect) = roll.then else { return };
            let even = natural.iter().filter(|&&n| n % 2 == 0).count() as u32;
            let maximum = natural.iter().filter(|&&n| n == u32::from(sides)).count() as u32;
            self.work.push(Work::DiceCounts {
                odd: natural.len() as u32 - even,
                even,
                maximum,
            });
            self.work.push(Work::Eval { k, effect });
            return;
        }
        if roll.each_with_doubles {
            // CR 706.5–6. Ignored dice have already left the batch.
            // Match each retained result independently. Stack the
            // bonus first so it runs after both matching rows.
            let results = [
                die_result(natural[0], modifier),
                die_result(natural[1], modifier),
            ];
            if results[0] == results[1]
                && let Some(effect) = roll.then
            {
                self.work.push(Work::Eval { k, effect });
            }
            for result in results.into_iter().rev() {
                if let Some(row) = roll
                    .rows
                    .iter()
                    .find(|r| (r.low..=r.high).contains(&result))
                {
                    self.queue_effect(k, row.effect.clone());
                }
            }
            return;
        }
        if roll.choose {
            self.work.push(Work::ChooseRoll {
                k,
                results: [
                    die_result(natural[0], modifier),
                    die_result(natural[1], modifier),
                ],
                then: roll.then.expect("validated two-die continuation"),
            });
            return;
        }

        let mut roll = roll;
        let row = roll
            .rows
            .iter()
            .position(|r| (r.low..=r.high).contains(&result));
        if row.is_some_and(|i| roll.rows[i].may_roll_again) {
            // CR 706.3–4. Finish this row (and retire its result)
            // before asking. A further roll keeps the same target.
            self.queue_effect(
                k,
                Effect::May(Box::new(Effect::RollDice(Box::new(roll.clone())))),
            );
        }
        let selected = row
            .map(|i| Box::new(roll.rows.swap_remove(i).effect))
            .or(roll.otherwise);
        if selected.is_some() || roll.then.is_some() {
            self.work.push(Work::Outcome(result));
            for effect in [roll.then, selected].into_iter().flatten() {
                self.work.push(Work::Eval { k, effect });
            }
        }
    }

    pub(super) fn eval_roll_dice(
        &mut self,
        st: &mut GameState,
        k: usize,
        mut roll: Box<card_model::DiceRoll>,
    ) -> Vec<Proposed> {
        if !st.in_game(self.controller) {
            return Vec::new();
        }
        // CR 608.2h. Lock in the size of this batch before
        // any replacement choices. Zero dice is no roll.
        if let Some(count) = roll.tally.as_deref_mut() {
            let n = self.amount(st, k, count);
            if n == 0 {
                if let Some(effect) = roll.then {
                    self.work.push(Work::DiceCounts {
                        odd: 0,
                        even: 0,
                        maximum: 0,
                    });
                    self.work.push(Work::Eval { k, effect });
                }
                return Vec::new();
            }
            *count = Amount::Fixed(n);
        }
        vec![Proposed::RollDice {
            player: self.controller,
            k,
            roll,
            extra: 0,
        }]
    }
}
