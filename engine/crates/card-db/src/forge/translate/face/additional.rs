//! Strive, splice and additional costs, including kicker and buyback.

use super::super::{Tx, cost_tokens, mana_cost};
use super::PrintedFace;
use card_model::{AbilityDef, Cost};

impl PrintedFace {
    pub(super) fn additional_keyword<'a>(&mut self, tx: &mut Tx<'a>, k: &'a str) -> bool {
        if let Some(price) = k.strip_prefix("Strive:") {
            if let Ok(Some(mana)) = mana_cost(price)
                && mana.mana_value() > 0
                && !mana.has_x()
                && !mana.has_hybrid()
                && !mana.has_phyrexian()
            {
                self.abilities.push((0, AbilityDef::Strive(mana)));
            } else {
                tx.block("kw:Strive expected fixed mana");
            }
            return true;
        }
        if let Some(price) = k.strip_prefix("Splice:Arcane:") {
            if let Some(cost) = tx.cost(price)
                && cost.only_mana()
                && let Some(mana) = cost.mana
            {
                self.abilities.push((0, AbilityDef::SpliceArcane(mana)));
            } else {
                tx.block("keyword:Splice price");
            }
            return true;
        }
        if let Some(power) = k.strip_prefix("Casualty:") {
            if let Some(n) = power.parse::<u16>().ok().filter(|n| *n > 0) {
                self.abilities.push((
                    0,
                    AbilityDef::OptionalCost {
                        kind: card_model::OptionalCostKind::Casualty(n),
                        cost: card_model::casualty_cost(n),
                    },
                ));
                self.abilities.push((0, card_model::casualty_trigger()));
            } else {
                tx.block("kw:Casualty needs a positive fixed power");
            }
            return true;
        }
        if k == "Bargain" {
            self.abilities.push((
                0,
                AbilityDef::OptionalCost {
                    kind: card_model::OptionalCostKind::Bargain,
                    cost: card_model::bargain_cost(),
                },
            ));
            return true;
        }
        // CR 702.33b,f. The numbered tests refer to printed order.
        if let Some((left, right)) = k
            .strip_prefix("Kicker:")
            .and_then(|costs| costs.split_once(':'))
        {
            if let (Ok(Some(a)), Ok(Some(b))) = (mana_cost(left), mana_cost(right)) {
                self.abilities.push((0, AbilityDef::KickerPair([a, b])));
            } else {
                tx.block("keyword:expected two mana kickers");
            }
            return true;
        }
        // CR 702.27a, 702.33a, 702.42a. Keep the kind with the quoted cost.
        if let Some((kind, text)) = k.split_once(':').and_then(|(keyword, cost)| {
            use card_model::OptionalCostKind::*;
            Some((
                match keyword {
                    "Buyback" => Buyback,
                    "Entwine" => Entwine,
                    "Kicker" => Kicker,
                    "Multikicker" => Multikicker(0),
                    "Squad" => Squad(0),
                    "Replicate" => Replicate(0),
                    "Offspring" => Offspring,
                    "MayFlashCost" => PayForFlash,
                    _ => return None,
                },
                cost,
            ))
        }) {
            let before = tx.blockers.len();
            // CR 107.3a, 702.33. Announce the variable additional
            // payment only if the caster chooses this kicker.
            let mut tokens = cost_tokens(text);
            let cost = if kind == card_model::OptionalCostKind::Kicker
                && tokens.contains(&"X")
                && tx.permanent()
                && !tx.has_x_cost
                && tx.svar("X") == Some("Count$xPaid")
            {
                let positive = tokens.iter().position(|&t| t == "XMin1");
                if let Some(i) = positive {
                    tokens.remove(i);
                }
                tx.parse_cost(&tokens.join(" "), true)
                    .filter(Cost::only_mana)
                    .map(|mut cost| {
                        cost.positive_x = positive.is_some();
                        tx.has_x_cost = true;
                        cost
                    })
            } else {
                tx.cost(text)
            };
            if let Some(cost) = cost {
                self.abilities
                    .push((0, AbilityDef::OptionalCost { kind, cost }));
                // CR 702.175. Each cost is linked to its own trigger.
                // The single optional-payment slot rejects a second instance.
                if kind == card_model::OptionalCostKind::Replicate(0) {
                    self.abilities.push((0, card_model::replicate_trigger()));
                }
                if kind == card_model::OptionalCostKind::Squad(0) {
                    self.abilities.push((0, card_model::squad_trigger()));
                }
                if kind == card_model::OptionalCostKind::Offspring {
                    self.abilities.push((0, card_model::offspring_trigger()));
                }
            } else {
                tx.explained(before, "keyword");
            }
            return true;
        }
        false
    }
}
