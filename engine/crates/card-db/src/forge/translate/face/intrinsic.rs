//! Opening hand, hideaway, escape, advancement and day or night.

use super::super::{Tx, firebending, independent_keyword, mana_cost, positive_keyword_number};
use super::PrintedFace;
use card_model::{
    AbilityDef, AltCost, AltKind, Body, Cost, Effect, Keyword, Mode, ObjFilter, ReplaceWith,
    Replaces, Trigger,
};

impl PrintedFace {
    pub(super) fn intrinsic_keyword<'a>(&mut self, tx: &mut Tx<'a>, k: &'a str) -> bool {
        if let Some(text) = k.strip_prefix("Hideaway:") {
            if let Ok(n @ 1..) = text.parse::<u32>()
                && tx.permanent()
            {
                self.abilities.push((
                    0,
                    AbilityDef::Triggered {
                        when: Trigger::Enters(ObjFilter::This),
                        intervening_if: None,
                        body: Body::Effect(Mode {
                            targets: Vec::new(),
                            groups: Vec::new(),
                            effect: Effect::Hideaway(n),
                        }),
                        once_each_turn: false,
                    },
                ));
            } else {
                tx.block("kw:Hideaway count or card type");
            }
            return true;
        }
        if let Some(text) = k.strip_prefix("Escape:") {
            if let Some(a) = tx.escape(text, false) {
                self.abilities.push((usize::MAX, a));
            } else {
                tx.block("kw:Escape cost");
            }
            return true;
        }
        if let Some(text) = k.strip_prefix("MayEffectFromOpeningHand:") {
            if let Some(a) = tx.opening_action(text) {
                self.abilities.push((0, a));
            } else {
                tx.block("kw:MayEffectFromOpeningHand");
            }
            return true;
        }
        // CR 702.87. The level symbols are separate conditional
        // statics. Only this activation puts a counter on the source.
        if let Some(text) = k.strip_prefix("Level up:") {
            if tx.permanent()
                && let Ok(Some(mana)) = mana_cost(text)
                && !mana.has_x()
                && !mana.has_phyrexian()
                && !mana.has_hybrid()
                && mana.mana_value() > 0
            {
                self.abilities.push((0, AbilityDef::level_up(mana)));
            } else {
                tx.block("kw:Level up cost or card type");
            }
            return true;
        }
        if let Some(bar) = k.strip_prefix("Class:") {
            if let Some(pair) = tx.class_bar(bar, self.next_class_level) {
                self.abilities
                    .extend(pair.into_iter().map(|a| (usize::MAX, a)));
            }
            self.next_class_level = self.next_class_level.saturating_add(1);
            return true;
        }
        // CR 702.145. Printed opposite faces only. The card-level
        // check also verifies there is exactly one of each.
        if k == "Daybound" {
            self.def.keywords.push(Keyword::Daybound);
            self.abilities.push((
                0,
                AbilityDef::Replacement {
                    replaces: Replaces::ThisEnters,
                    with: ReplaceWith::Daybound,
                },
            ));
            return true;
        }
        if k == "Nightbound" {
            self.def.keywords.push(Keyword::Nightbound);
            return true;
        }
        false
    }

    pub(super) fn creature_keyword<'a>(&mut self, tx: &mut Tx<'a>, k: &'a str) -> bool {
        let face = tx.face;
        if let Some(n) = k.strip_prefix("Afterlife:") {
            if let Some(a) = tx.afterlife(n) {
                self.abilities.push((0, a));
            }
            return true;
        }
        if let Some(n) = k.strip_prefix("Fabricate:") {
            if let Some(a) = tx.fabricate(n) {
                self.abilities.push((0, a));
            }
            return true;
        }
        if let Some(n) = k.strip_prefix("Mobilize:") {
            if let Some(a) = tx.mobilize(n) {
                self.abilities.push((0, a));
            }
            return true;
        }
        if let Some(text) = k.strip_prefix("Impending:") {
            if let Some((n, price)) = text.split_once(':')
                && let Some(time) = positive_keyword_number(n)
                && !price.contains(':')
                && let Ok(Some(mana)) = mana_cost(price)
                && !mana.symbols.is_empty()
                && !mana.has_x()
                && face.types.iter().any(|t| t == "Creature")
                && face.types.iter().any(|t| t == "Enchantment")
            {
                self.abilities.push((
                    0,
                    AbilityDef::AlternativeCost(AltCost {
                        kind: AltKind::Impending { time },
                        cost: Cost {
                            mana: Some(mana),
                            ..Cost::default()
                        },
                        only_if: None,
                        own_mana: false,
                    }),
                ));
                self.abilities
                    .extend(card_model::impending(time).into_iter().map(|a| (0, a)));
            } else {
                tx.block("kw:Impending cost, count or type");
            }
            return true;
        }
        if k == "Myriad" {
            self.abilities.push((0, tx.myriad()));
            return true;
        }
        if k == "Umbra armor" && !face.types.iter().any(|t| t == "Aura") {
            tx.block("kw:Umbra armor on a non-Aura");
            return true;
        }
        if let Some(details) = k.strip_prefix("Devour:") {
            use card_model::DevourQuality;
            let (amount, quality) = details.split_once(':').unwrap_or((details, "Creature"));
            let quality = match quality {
                "Creature" => Some(DevourQuality::Creature),
                "Artifact" => Some(DevourQuality::Artifact),
                "Food" => Some(DevourQuality::Food),
                "Land" => Some(DevourQuality::Land),
                _ => None,
            };
            if tx.permanent()
                && let Some(n) = positive_keyword_number(amount)
                && let Some(quality) = quality
            {
                self.abilities.push((
                    0,
                    AbilityDef::Replacement {
                        replaces: Replaces::ThisEnters,
                        with: ReplaceWith::Devour { n, quality },
                    },
                ));
            } else {
                tx.block("kw:Devour amount or quality");
            }
            return true;
        }
        if k == "Vanishing" || k.starts_with("Vanishing:") {
            let number = k
                .strip_prefix("Vanishing:")
                .and_then(positive_keyword_number);
            if !tx.permanent() || (k != "Vanishing" && number.is_none()) {
                tx.block("kw:Vanishing number or card type");
            } else {
                self.abilities
                    .extend(card_model::vanishing(number).into_iter().map(|a| (0, a)));
            }
            return true;
        }
        if let Some(variable) = k.strip_prefix("Firebending:X") {
            if tx.permanent()
                && (variable.is_empty()
                    || variable
                        .strip_prefix(':')
                        .is_some_and(|s| !s.contains(['$', ':'])))
                && matches!(
                    tx.svar("X"),
                    Some(
                        "Count$CardPower"
                            | "Count$Valid Creature.YouCtrl"
                            | "Count$YourCountersExperience"
                    )
                )
                && let Some(amount) = tx.expr("X")
            {
                self.abilities.push((0, firebending(amount)));
            } else {
                tx.block("kw:Firebending variable");
            }
            return true;
        }
        if k.starts_with("Firebending:") && !tx.permanent() {
            tx.block("kw:Firebending card type");
            return true;
        }
        if let Some(a) = independent_keyword(k) {
            self.abilities.push((0, a));
            return true;
        }
        false
    }
}
