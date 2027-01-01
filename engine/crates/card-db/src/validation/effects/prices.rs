//! Conditional payments, rolls, coin flips and mana.

use super::{
    Amount, CardType, Cost, Effect, EffectCheck, ObjRef, PlayerRef, TargetFilter, check_cost,
    check_effect, check_waterbend,
};

/// D-2270, D-2392. Every possible retained face has exactly one row.
fn highest_table(roll: &card_model::DiceRoll) -> bool {
    roll.sides > 0
        && !roll.difference
        && !roll.choose
        && !roll.subtract
        && roll.modifier == Amount::Fixed(0)
        && roll.otherwise.is_none()
        && roll.then.is_none()
        && roll.rows.first().is_some_and(|r| r.low == 1)
        && roll
            .rows
            .last()
            .is_some_and(|r| r.high == u32::from(roll.sides))
        && roll
            .rows
            .windows(2)
            .all(|pair| pair[0].high.checked_add(1) == Some(pair[1].low))
        && roll.rows.iter().all(|row| !row.may_roll_again)
}

fn highest_attack_table(roll: &card_model::DiceRoll) -> bool {
    use card_model::{AttackCount, DamageBy, TargetRef};
    roll.tally.as_deref() == Some(&Amount::PlayersBeingAttacked(AttackCount::Players))
        && roll.count == 0
        && highest_table(roll)
        && roll.rows.iter().all(|row| {
            matches!(
                row.effect,
                Effect::DealDamage {
                    by: DamageBy::This,
                    to: TargetRef::Players(
                        PlayerRef::You | PlayerRef::DefendingPlayer | PlayerRef::EachOpponent
                    ),
                    amount: Amount::SourcePower,
                }
            )
        })
}

impl EffectCheck<'_> {
    pub(super) fn roll_dice(&self, roll: &card_model::DiceRoll, p: &mut dyn FnMut(String)) {
        let Self { mode, has_x, .. } = *self;
        if roll.subtract
            && (roll.count != 1
                || roll.modifier != Amount::HandSize
                || roll.rows.is_empty()
                || roll.rows.iter().any(|r| r.low == 0)
                || roll.otherwise.is_none()
                || roll.then.is_some())
        {
            p("subtracting hand size needs one die, positive rows and a fallback".into());
        }
        if roll.each_with_doubles {
            use card_model::ContinuousEffect::{AddKeywords, ModifyPT};
            let bonus = |effect: &Effect| {
                let Effect::Apply {
                    what: ObjRef::This,
                    effects,
                    until_end_of_turn: true,
                } = effect
                else {
                    return false;
                };
                !effects.is_empty()
                    && effects.iter().all(|change| match change {
                        AddKeywords(words) => !words.is_empty(),
                        ModifyPT(..) => true,
                        _ => false,
                    })
            };
            if roll.count != 2
                || roll.highest_only
                || roll.difference
                || roll.choose
                || roll.subtract
                || roll.tally.is_some()
                || roll.otherwise.is_some()
                || roll.rows.is_empty()
                || roll
                    .rows
                    .iter()
                    .any(|r| r.may_roll_again || !bonus(&r.effect))
                || !roll.then.as_deref().is_some_and(bonus)
                || !mode.targets.is_empty()
                || !mode.groups.is_empty()
            {
                p("a per-die table needs two dice and temporary bonuses on its source for each result and doubles".into());
            }
        }
        if roll.highest_only {
            if roll.tally.is_none() {
                if roll.count != 2 || !highest_table(roll) {
                    p("ignoring the lower result requires a pair of unmodified dice and a complete results table".into());
                }
            } else if !highest_attack_table(roll) {
                p("a highest attack roll requires one unmodified source-power table over every face".into());
            }
        } else if let Some(count) = roll.tally.as_deref() {
            if roll.count != 0
                || roll.sides == 0
                || roll.difference
                || roll.choose
                || roll.modifier != Amount::Fixed(0)
                || !roll.rows.is_empty()
                || roll.otherwise.is_some()
                || if roll.activation_dice().is_some() {
                    roll.then.is_some() || !mode.targets.is_empty() || !mode.groups.is_empty()
                } else {
                    roll.then.is_none()
                        || !matches!(count, Amount::Count(_) | Amount::X | Amount::Fixed(1..=255))
                }
            {
                p("a die tally requires a supported count and continuation, or a standalone activation roll".into());
            }
            self.amount(count, p);
        } else if roll.count == 0 || roll.sides == 0 || (roll.difference && roll.count != 2) {
            p("a die roll requires positive numbers of dice and sides, a difference exactly two dice".into());
        }
        if !roll.rows.is_empty() && roll.rows.iter().all(|row| row.may_roll_again) {
            p("a repeated die table needs a stopping row".into());
        }
        for (i, row) in roll.rows.iter().enumerate() {
            if row.may_roll_again
                && (roll.count != 1
                    || roll.then.is_some()
                    || roll.modifier != Amount::Fixed(0)
                    || roll.otherwise.is_some())
            {
                p("optional further rolls need one unmodified die and no continuation or fallback".into());
            }
            if row.low > row.high
                || roll.rows[..i]
                    .iter()
                    .any(|r| r.low <= row.high && row.low <= r.high)
            {
                p("inverted or overlapping die result ranges".into());
            }
        }
        self.amount(&roll.modifier, p);
        let binding = if roll.tally.is_some() && !roll.highest_only {
            card_model::Outcome::OddDice
        } else if roll.choose {
            if roll.count != 2
                || roll.difference
                || !roll.rows.is_empty()
                || roll.otherwise.is_some()
                || roll.then.is_none()
            {
                p("choosing a result needs two dice and an unconditional continuation".into());
            }
            card_model::Outcome::ChosenRoll
        } else {
            card_model::Outcome::Roll
        };
        for e in roll.instructions() {
            check_effect(e, mode, has_x, Some(binding), p);
        }
    }

    pub(super) fn flip_coin(
        &self,
        who: &card_model::PlayerRef,
        count: &Option<u32>,
        no_call: &bool,
        won_or_heads: &card_model::Effect,
        lost_or_tails: &card_model::Effect,
        p: &mut dyn FnMut(String),
    ) {
        let Self { mode, has_x, .. } = *self;
        if who.may_refer_to_many() {
            p("a coin is flipped by one player".into());
        } else {
            self.player(who, p);
        }
        if count == &Some(0) || (*no_call && count.is_none()) {
            p("flip a positive number of coins, or call until a loss".into());
        }
        use card_model::Outcome;
        let (yes, no) = if *no_call {
            (Outcome::Heads, Outcome::Tails)
        } else {
            (Outcome::Wins, Outcome::Losses)
        };
        check_effect(won_or_heads, mode, has_x, Some(yes), p);
        check_effect(lost_or_tails, mode, has_x, Some(no), p);
    }

    pub(super) fn pay(
        &self,
        who: &card_model::PlayerRef,
        cost: &card_model::Cost,
        paid: &card_model::Effect,
        unpaid: &card_model::Effect,
        p: &mut dyn FnMut(String),
    ) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        let counter_offer = *who == PlayerRef::Each
            && cost.counter_offer()
            && matches!(
                *paid,
                Effect::CounterIt {
                    what: ObjRef::Triggering
                }
            )
            && matches!(unpaid,Effect::Seq(empty) if empty.is_empty());
        match who {
            PlayerRef::Each if counter_offer => {}
            group if group.may_refer_to_many() => {
                p("a cost paid on resolution is paid by one player".into())
            }
            other => self.player(other, p),
        }
        if *cost == Cost::default() {
            p("a cost of nothing".into());
        }
        if cost.discard_self {
            p("a cost paid on resolution can't discard its source from hand".into());
        }
        if cost.exile_self
            && (*cost
                != (Cost {
                    exile_self: true,
                    ..Cost::default()
                })
                || *who != PlayerRef::You
                || !matches!(&mode.effect, Effect::Pay{cost,..} if cost.exile_self)
                || !matches!(
                    paid,
                    Effect::DelayedTrigger {
                        window: card_model::DelayWindow::Reflexive,
                        ..
                    }
                )
                || !matches!(unpaid,Effect::Seq(v) if v.is_empty()))
        {
            p("a graveyard exile payment needs a single reflexive trigger".into());
        }
        if cost.life_x
            && (!has_x
                || *cost
                    != (Cost {
                        life_x: true,
                        ..Default::default()
                    }))
        {
            p("paying X life during resolution requires a bound amount and no other cost".into());
        }
        if cost.remove_x_counters.is_some() || cost.exile_x() {
            p("no X is announced for a cost paid on resolution".into());
        }
        // `{T}` and "sacrifice this" are the ability's source: its controller's.
        if (cost.tap
            || cost.sacrifice_self
            || cost.exiles_or_returns_source()
            || cost.exiles_dying_source())
            && *who != PlayerRef::You
        {
            p("only the ability's controller can tap or move its source".into());
        }
        if cost.waterbend {
            check_waterbend(cost, p);
        } else if cost.discard_hand {
            if *cost
                != (Cost {
                    discard_hand: true,
                    ..Cost::default()
                })
            {
                p("discarding a hand during resolution must be the entire cost".into());
            }
        } else if !counter_offer || cost.life_by.is_none() {
            check_cost(cost, false, p);
        }
        let payment_result = if cost.discard_hand
            && *who == PlayerRef::You
            && matches!(
                *paid,
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Outcome(card_model::Outcome::HandDiscards)
                }
            ) {
            if bound.is_some()
                || !mode.targets.is_empty()
                || !matches!(unpaid,Effect::Seq(v) if v.is_empty())
            {
                p("a discard payment redraw needs an independent untargeted choice".into());
            }
            Some(card_model::Outcome::HandDiscards)
        } else {
            bound
        };
        check_effect(paid, mode, has_x, payment_result, p);
        check_effect(unpaid, mode, has_x, bound, p);
    }

    pub(super) fn exchange_for_energy(&self, grant: &u32, p: &mut dyn FnMut(String)) {
        let mode = self.mode;
        let creature = match mode.targets.as_slice() {
            [TargetFilter::Creature] => true,
            [TargetFilter::Permanent(options)] => {
                !options.is_empty() && options.iter().all(|s| s.types == [CardType::Creature])
            }
            _ => false,
        };
        if *grant == 0 || !creature || !mode.groups.is_empty() {
            p("exchange for energy needs a positive amount and one creature target".into());
        }
    }

    pub(super) fn persistent_mana(
        &self,
        m: &card_model::PersistentMana,
        p: &mut dyn FnMut(String),
    ) {
        let Self {
            mode, has_x, bound, ..
        } = *self;
        let valid = |e: &Effect| {
            matches!(
                e,
                Effect::AddMana {
                    who: PlayerRef::You,
                    ..
                } | Effect::AddManaOf {
                    who: PlayerRef::You,
                    ..
                } | Effect::AddManaCombination {
                    who: PlayerRef::You,
                    ..
                }
            )
        };
        if !valid(&m.add)
            && !matches!(&m.add,Effect::Seq(v) if !v.is_empty() && v.iter().all(valid))
        {
            p("persistent mana must add mana to the controller's pool".into());
        } else {
            check_effect(&m.add, mode, has_x, bound, p);
        }
        if m.empties_normally {
            if m.until_combat_end
                || !m.spend.as_ref().is_some_and(|s| {
                    if *s
                        == (card_model::ManaRestriction {
                            sources: vec![card_model::Selector::default()],
                            ..Default::default()
                        })
                    {
                        return true;
                    }
                    if !s.spells.is_empty()
                        && s.spells.iter().all(|spell| {
                            spell.types.len() + spell.not_types.len() + spell.subtypes.len() == 1
                                && *spell
                                    == (card_model::Selector {
                                        types: spell.types.clone(),
                                        not_types: spell.not_types.clone(),
                                        subtypes: spell.subtypes.clone(),
                                        ..Default::default()
                                    })
                        })
                    {
                        return *s
                            == (card_model::ManaRestriction {
                                spells: s.spells.clone(),
                                ..Default::default()
                            });
                    }
                    let [spell] = s.spells.as_slice() else {
                        return false;
                    };
                    spell.mana_value_min.is_some_and(|n| n > 0)
                        && *s
                            == (card_model::ManaRestriction {
                                spells: vec![card_model::Selector {
                                    mana_value_min: spell.mana_value_min,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            })
                })
            {
                p("unsupported spending restriction on ordinary stack mana".into());
            }
        } else if let Some(s) = &m.spend
            && *s
                != (card_model::ManaRestriction {
                    spells: vec![card_model::Selector::default()],
                    ..Default::default()
                })
            && *s
                != (card_model::ManaRestriction {
                    cant_cast_nonartifact: true,
                    ..Default::default()
                })
        {
            p("unsupported persistent mana restriction".into());
        }
    }

    pub(super) fn add_mana_combination(
        &self,
        who: &card_model::PlayerRef,
        of: &[card_model::ManaType],
        a: &card_model::Amount,
        p: &mut dyn FnMut(String),
    ) {
        match who {
            group if group.may_refer_to_many() => p("a mana combination needs one player".into()),
            _ => self.player(who, p),
        }
        self.amount(a, p);
        if of.len() < 2 || of.iter().enumerate().any(|(i, t)| of[..i].contains(t)) {
            p("a mana combination needs distinct types".into());
        }
    }
}
