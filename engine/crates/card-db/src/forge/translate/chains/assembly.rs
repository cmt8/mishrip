//! Freeze X, combine simultaneous effects and wrap the final instructions in their payment.

use super::super::{Chain, Record, Tx, may_draw_then, paired_move, when_you_do};
use super::ChainPayment;
use card_model::{
    Amount, CardZone, ContinuousEffect, DamageBy, DelayWindow, Effect, Mode, ObjRef, Picker,
    PlayerRef, Selector, Who,
};

impl<'a> Tx<'a> {
    pub(super) fn assemble_chain(
        &mut self,
        first: &'a Record,
        chain: Chain,
        payment: ChainPayment,
    ) -> Option<Mode> {
        let mut effects = chain.effects;
        // CR 611.2c. Forge can split a stat bonus and a simultaneous
        // keyword loss or type grant into two links. Determine the
        // affected set once. Keep separate instructions separate.
        if first.head().is_some_and(|(_, api)| api == "PumpAll")
            && let Some(text) = first.get("SpellDescription").map(str::to_lowercase)
            && let [
                Effect::ApplyAll {
                    affected: left,
                    effects: stats,
                    until_end_of_turn: true,
                },
                Effect::ApplyAll {
                    affected: right,
                    effects: other,
                    until_end_of_turn: true,
                },
            ] = effects.as_mut_slice()
            && left == right
            && matches!(
                stats.as_slice(),
                [ContinuousEffect::ModifyPT(..) | ContinuousEffect::ModifyPTBy { .. }]
            )
            && match other.as_slice() {
                [ContinuousEffect::LoseKeywords(_)] => text.contains(" and lose "),
                [ContinuousEffect::AddAllCreatureTypes] => {
                    text.contains(" and gain all creature types")
                }
                _ => false,
            }
        {
            stats.append(other);
            effects.pop();
        }
        // "Tap target … If you do, it deals damage …" (D-133). The
        // instruction depends on the tap actually happening (CR 608.2c).
        if first
            .get("SpellDescription")
            .is_some_and(|d| d.to_lowercase().contains("if you do"))
            && let [
                Effect::Tap {
                    what: ObjRef::Target(i),
                },
                Effect::DealDamage {
                    by: DamageBy::Target(j),
                    ..
                },
            ] = effects.as_slice()
            && i == j
            && chain.x.is_none()
        {
            let then = Box::new(effects.pop().expect("two instructions"));
            let first = Box::new(effects.pop().expect("the tap"));
            effects.push(Effect::IfDone { first, then });
        }
        // A shared X is frozen for the draw and its follow-up. Other
        // expressions are still computed where first needed in the chain.
        let mut before_draw = None;
        if let Some((_, amount)) = chain.x {
            // D-462. A single search for as many matching cards as
            // there are matches is a search for any number. No hidden
            // count is needed to establish the upper bound.
            if !matches!(payment, ChainPayment::Draw(_))
                && chain.x_at == 0
                && let Amount::CardsIn {
                    zone: CardZone::Library,
                    cards: counted,
                } = &amount
                && let [
                    Effect::ChooseCards {
                        from: CardZone::Library,
                        who: PlayerRef::You,
                        by: Picker::Owner,
                        cards,
                        count,
                        must: false,
                        search_also,
                        ..
                    },
                ] = effects.as_mut_slice()
                && *count == Amount::X
                && search_also.is_empty()
                && let ([limit], [filter]) = (counted.as_slice(), cards.as_slice())
                && !filter.names.is_empty()
                && limit.controller == Who::You
                && matches!(filter.controller, Who::You | Who::Any)
                && *limit
                    == (Selector {
                        controller: Who::You,
                        ..filter.clone()
                    })
            {
                *count = Amount::LibraryOf(PlayerRef::You);
            } else if !matches!(payment, ChainPayment::Draw(_))
                && chain.x_at == 0
                && matches!(
                    amount,
                    Amount::CountersOnThis(_) | Amount::AllCountersOnThis
                )
                && let [Effect::Pay { cost, paid, .. }] = effects.as_mut_slice()
                && cost.add_counters.is_some()
                && let Effect::AddMana { amount: value, .. } = paid.as_mut()
                && *value == Amount::X
            {
                // D-764. The optional payment places a counter before
                // we count for the resulting mana (CR 118.12, 608.2h).
                *value = amount;
            } else if matches!(payment, ChainPayment::Draw(Amount::X)) && chain.x_at == 0 {
                before_draw = Some(Effect::SetX(amount));
            } else {
                effects.insert(chain.x_at.min(effects.len()), Effect::SetX(amount));
            }
        }
        when_you_do(&mut effects);
        let effect = if effects.len() == 1 {
            effects.remove(0)
        } else if chain.groups.is_empty()
            && chain.targets.len() == 2
            && first
                .get("SpellDescription")
                .is_some_and(|text| paired_move(text, &effects))
        {
            Effect::Together(effects)
        } else {
            Effect::Seq(effects)
        };
        let effect = match payment {
            ChainPayment::Draw(amount) => {
                let choice = may_draw_then(amount, effect);
                match before_draw {
                    Some(set) => Effect::Seq(vec![set, choice]),
                    None => choice,
                }
            }
            ChainPayment::Tap(what) => {
                if !chain.targets.is_empty() || !chain.groups.is_empty() {
                    self.block("trigger:variable taps with targets");
                    return None;
                }
                Effect::TapForX {
                    what,
                    paid: Box::new(effect),
                }
            }
            ChainPayment::TapSource => {
                // CR 603.12. Only the follow-up trigger can have targets.
                if !chain.targets.is_empty()
                    || !chain.groups.is_empty()
                    || !matches!(
                        effect,
                        Effect::Proliferate
                            | Effect::DelayedTrigger {
                                window: DelayWindow::Reflexive,
                                ..
                            }
                    )
                {
                    self.block("trigger:unsupported self tap outcome");
                    return None;
                }
                Effect::May(Box::new(Effect::IfDone {
                    first: Box::new(Effect::Tap { what: ObjRef::This }),
                    then: Box::new(effect),
                }))
            }
            ChainPayment::None => effect,
            ChainPayment::Pay(cost) => Effect::Pay {
                who: PlayerRef::You,
                cost,
                paid: Box::new(effect),
                unpaid: Box::new(Effect::Seq(Vec::new())),
            },
        };
        Some(Mode {
            targets: chain.targets,
            effect,
            groups: chain.groups,
        })
    }
}
