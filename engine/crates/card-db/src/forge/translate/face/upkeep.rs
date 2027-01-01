//! Echo and cumulative upkeep.

use super::super::{Tx, mana_letter};
use super::PrintedFace;
use card_model::{
    AbilityDef, Amount, Body, Calc, Condition, Cost, Effect, Mode, ObjRef, PlayerRef, Trigger,
    TriggerStep, Who,
};

impl PrintedFace {
    pub(super) fn upkeep_keyword<'a>(&mut self, tx: &mut Tx<'a>, k: &'a str) -> bool {
        // CR 702.30a, 118.12a (D-137): the trigger is about control history.
        // The cost is paid at resolution by the trigger's controller.
        if let Some(text) = k.strip_prefix("Echo:") {
            let before = tx.blockers.len();
            let Some(cost) = tx.cost(text) else {
                tx.explained(before, "keyword");
                return true;
            };
            // Fixed mana or a single choice of cards to discard or permanents
            // to sacrifice. X and extra parameters have no defined value here.
            let plain = Cost {
                mana: cost.mana.clone(),
                discard: cost.discard.clone(),
                sacrifice: cost.sacrifice.clone(),
                ..Cost::default()
            };
            if cost == Cost::default()
                || cost != plain
                || text.contains(':')
                || cost.mana.as_ref().is_some_and(|m| m.has_x())
                || cost.discard.is_some() && cost.sacrifice.is_some()
            {
                tx.block("kw:Echo cost");
                return true;
            }
            self.abilities.push((
                0,
                AbilityDef::Triggered {
                    when: Trigger::Echo,
                    intervening_if: None,
                    body: Body::Effect(Mode {
                        targets: Vec::new(),
                        effect: Effect::Pay {
                            who: PlayerRef::You,
                            cost,
                            paid: Box::new(Effect::Seq(Vec::new())),
                            unpaid: Box::new(Effect::SacrificeThis),
                        },
                        groups: Vec::new(),
                    }),
                    once_each_turn: false,
                },
            ));
            return true;
        }
        // CR 702.24a (D-113): "Cumulative upkeep [cost]" means "At the beginning of your
        // upkeep, if this permanent is on the battlefield, put an age counter on this
        // permanent. Then you may pay [cost] for each age counter on it. If you don't,
        // sacrifice it." Includes mana, life and sacrificing permanents.
        if let Some(text) = k.strip_prefix("Cumulative upkeep:") {
            // `PayLife<1>:Pay 1 life.`: the words after the cost are its description, text only
            // (Forge's `CardFactoryUtil` reads `k[1]`, the cost).
            let text = text.split_once(':').map_or(text, |(cost, _)| cost);
            let before = tx.blockers.len();
            let Some(age) = tx.counter_kind(Some("AGE")) else {
                tx.explained(before, "keyword");
                return true;
            };
            let adding = text.starts_with("AddMana<");
            let payment = if adding {
                // CR 702.24a. One choice after all replacements on
                // the age counter. No mana must be available to pay.
                let parsed = text
                    .strip_prefix("AddMana<")
                    .and_then(|s| s.strip_suffix('>'))
                    .and_then(|s| s.split_once('/'));
                let Some((n, mana)) = parsed
                    .and_then(|(n, t)| Some((n.parse::<u8>().ok()?, mana_letter(t)?)))
                    .filter(|(n, _)| *n > 0)
                else {
                    tx.block("kw:Cumulative upkeep cost AddMana");
                    return true;
                };
                let counters = Amount::CountersOnThis(age);
                let amount = if n == 1 {
                    counters
                } else {
                    Amount::Calc(Box::new(counters), Calc::Times(n.into()))
                };
                Effect::ChooseOne {
                    who: PlayerRef::You,
                    options: vec![
                        Effect::AddMana {
                            who: PlayerRef::You,
                            mana,
                            amount,
                        },
                        Effect::SacrificeThis,
                    ],
                }
            } else {
                let Some(cost) = tx.cost(text) else {
                    tx.explained(before, "keyword");
                    return true;
                };
                if !cost.repeatable_per_counter() {
                    tx.block(format!(
                        "kw:Cumulative upkeep cost {}",
                        text.split('<').next().unwrap_or(text)
                    ));
                    return true;
                }
                Effect::PayForEachCounter {
                    kind: age,
                    cost,
                    unpaid: Box::new(Effect::SacrificeThis),
                }
            };
            self.abilities.push((
                0,
                AbilityDef::Triggered {
                    when: Trigger::BeginningOf {
                        step: TriggerStep::Upkeep,
                        whose: Who::You,
                    },
                    intervening_if: adding.then_some(Condition::SourceOnBattlefield),
                    body: Body::Effect(Mode {
                        targets: Vec::new(),
                        effect: Effect::Seq(vec![
                            Effect::PutCounters {
                                what: ObjRef::This,
                                kind: age,
                                count: Amount::Fixed(1),
                            },
                            payment,
                        ]),
                        groups: Vec::new(),
                    }),
                    once_each_turn: false,
                },
            ));
            return true;
        }
        false
    }
}
