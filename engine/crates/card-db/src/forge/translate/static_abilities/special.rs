//! Replacement rules, player counters, coin flips and unusual taxes.

use super::super::{Record, Tx, mana_cost, require_fields};
use card_model::{
    AbilityDef, Affected, Amount, Color, CombatRule, ContinuousEffect, ManaType, PlayerRule,
    ReplaceWith, Replaces, Who,
};
use core::ops::ControlFlow::{self, Break, Continue};

impl<'a> Tx<'a> {
    pub(super) fn special_static_rules(
        &mut self,
        rec: &'a Record,
        animated: bool,
    ) -> Option<ControlFlow<AbilityDef>> {
        if rec
            .get("DefenderNotNearestToYouInChosenDirection")
            .is_some()
        {
            let linked = self
                .face
                .keywords
                .iter()
                .filter_map(|keyword| keyword.strip_prefix("ETBReplacement:Other:"))
                .filter(|key| {
                    self.records
                        .iter()
                        .any(|(name, r)| name == key && r.head() == Some(("DB", "ChooseDirection")))
                })
                .count();
            if animated
                || self.in_effect
                || self.in_delayed
                || self.granting != 0
                || !self.permanent()
                || linked != 1
                || require_fields(
                    rec,
                    &[
                        ("Mode", "CantAttack"),
                        ("DefenderNotNearestToYouInChosenDirection", "True"),
                    ],
                )
                .is_none()
            {
                self.block("static:unsupported attack direction or missing entry choice");
                return None;
            }
            return Some(Break(AbilityDef::CombatRule {
                affected: self.affected("Creature")?,
                rule: CombatRule::ChosenAttackDirection,
            }));
        }
        // CR 729.1. This changes one part of the inherent trigger.
        if rec.get("Mode") == Some("GainLifeRadiation") {
            if animated
                || self.in_effect
                || self.in_delayed
                || self.granting != 0
                || !self.permanent()
                || require_fields(
                    rec,
                    &[("Mode", "GainLifeRadiation"), ("ValidPlayer", "You")],
                )
                .is_none()
            {
                self.block("static:unsupported radiation gain");
                return None;
            }
            return Some(Break(AbilityDef::PlayerRule {
                who: Who::You,
                only_if: None,
                rule: PlayerRule::RadiationGain,
            }));
        }
        // CR 700.5a. A printed devotion modifier must already exist before layer four.
        if rec.get("Mode") == Some("Devotion") {
            if animated
                || self.in_effect
                || self.in_delayed
                || self.granting != 0
                || !self.permanent()
                || require_fields(rec, &[("Mode", "Devotion"), ("ValidPlayer", "You")]).is_none()
            {
                self.block("static:unsupported devotion modifier");
                return None;
            }
            return Some(Break(AbilityDef::DevotionBonus));
        }
        // CR 614.1a, 705.2. The flipper's own replacement,
        // applied independently to each coin of a batch.
        if rec.get("Mode") == Some("FlipCoinDoubler") {
            if animated
                || self.in_effect
                || self.granting != 0
                || !self.permanent()
                || require_fields(rec, &[("Mode", "FlipCoinDoubler"), ("ValidPlayer", "You")])
                    .is_none()
            {
                self.block("static:unsupported coin flip replacement");
                return None;
            }
            return Some(Break(AbilityDef::Replacement {
                replaces: Replaces::FlipCoin,
                with: ReplaceWith::DoubleCoins,
            }));
        }
        // CR 601.2f. Forge spells can spell out the same extra
        // target cost as strive. The default unit is one generic.
        if rec.get("Mode") == Some("RaiseCost")
            && rec.get("ValidCard") == Some("Card.Self")
            && rec.get("Relative") == Some("True")
            && !self.permanent()
        {
            if animated || self.in_effect || self.granting != 0 {
                return None;
            }
            let n = rec.get("Amount")?;
            let mut fields = vec![
                ("Mode", "RaiseCost"),
                ("ValidCard", "Card.Self"),
                ("Type", "Spell"),
                ("Amount", n),
                ("Relative", "True"),
                ("EffectZone", "All"),
            ];
            let price = if let Some(cost) = rec.get("Cost") {
                fields.push(("Cost", cost));
                cost
            } else {
                "1"
            };
            require_fields(rec, &fields)?;
            if self.svar(n)? != "TargetedObjects$Amount/Minus.1" {
                return None;
            }
            return Some(Break(AbilityDef::ExtraTargetCost(mana_cost(price).ok()??)));
        }
        Some(Continue(()))
    }

    pub(super) fn zone_static_rules(
        &mut self,
        rec: &'a Record,
        animated: bool,
    ) -> Option<ControlFlow<AbilityDef>> {
        // CR 402.3, 701.20. All players can see every card
        // in each affected hand. No permission to play them.
        if rec.get("AffectedZone") == Some("Hand") && rec.get("MayLookAt") == Some("Player") {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                self.block("static:unsupported hand reveal");
                return None;
            }
            let mut fields = vec![
                ("Mode", "Continuous"),
                ("AffectedZone", "Hand"),
                ("MayLookAt", "Player"),
            ];
            let who = match rec.get("Affected") {
                Some(affected) => {
                    fields.push(("Affected", affected));
                    match affected {
                        "Card.OppOwn" => Who::Opponent,
                        "Card.YouOwn" => Who::You,
                        "Card" => Who::Any,
                        _ => {
                            self.block("static:filtered hand reveal");
                            return None;
                        }
                    }
                }
                None => Who::Any,
            };
            require_fields(rec, &fields)?;
            return Some(Break(AbilityDef::PlayerRule {
                who,
                rule: PlayerRule::HandRevealed,
                only_if: None,
            }));
        }
        // CR 702.143. The bare keyword grants the fixed reduction.
        if rec.get("AddKeyword") == Some("Foretell") {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "Card.nonLand+YouOwn+withoutForetell"),
                    ("AffectedZone", "Hand"),
                    ("AddKeyword", "Foretell"),
                ],
            )?;
            return Some(Break(AbilityDef::PlayerRule {
                who: Who::You,
                rule: PlayerRule::ForetellHand,
                only_if: None,
            }));
        }
        if rec.get("AddType") == Some("ImprintedCreatureType") {
            if animated || self.in_effect || self.granting != 0 || !self.permanent() {
                return None;
            }
            let count = rec.get("CheckSVar")?;
            let power = rec.get("SetPower")?;
            let toughness = rec.get("SetToughness")?;
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("AffectedDefined", "Self"),
                    ("AddType", "ImprintedCreatureType"),
                    ("CheckSVar", count),
                    ("SVarCompare", "EQ1"),
                    ("SetPower", power),
                    ("SetToughness", toughness),
                ],
            )?;
            if self.svar(count)? != "Count$ValidExile Creature.IsImprinted"
                || self.svar(power)? != "Imprinted$CardPower"
                || self.svar(toughness)? != "Imprinted$CardToughness"
            {
                return None;
            }
            // The script stores the last card. CR 607.3 requires the
            // last *creature card* among all surviving links instead.
            return Some(Break(AbilityDef::Static {
                affected: Affected::This,
                only_if: None,
                effects: vec![
                    ContinuousEffect::AddLinkedCreatureTypes,
                    ContinuousEffect::SetLinkedBase,
                ],
            }));
        }
        if rec.get("Mode") == Some("ReduceCost")
            && rec.get("Color").is_some()
            && rec.get("OnlyFirstSpell").is_some()
        {
            // D-970. CR 118.7b–c. Unlike an IgnoreGeneric reduction
            // this one uses its excess against the generic component.
            if animated || self.granting != 0 || self.in_effect || !self.permanent() {
                return None;
            }
            let symbol = rec.get("Color")?;
            let n = rec.get("Amount")?;
            require_fields(
                rec,
                &[
                    ("Mode", "ReduceCost"),
                    ("EffectZone", "Battlefield"),
                    ("Type", "Spell"),
                    ("Activator", "You"),
                    ("ValidCard", "Instant,Sorcery"),
                    ("OnlyFirstSpell", "True"),
                    ("Color", symbol),
                    ("Amount", n),
                ],
            )?;
            let color = Color::ALL
                .into_iter()
                .find(|&c| ManaType::from_color(c).symbol().trim_matches(['{', '}']) == symbol)?;
            let Amount::Count(for_each) = self.expr(n)? else {
                return None;
            };
            return Some(Break(AbilityDef::FirstInstantSorceryReduction {
                color,
                for_each: Box::new(for_each),
            }));
        }
        if rec.get("ControlOpponentsSearchingLibrary").is_some() {
            if animated || self.granting != 0 || !self.permanent() {
                return None;
            }
            require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "Opponent"),
                    ("ControlOpponentsSearchingLibrary", "You"),
                ],
            )?;
            return Some(Break(AbilityDef::PlayerRule {
                who: Who::Opponent,
                rule: card_model::PlayerRule::ControlSearch,
                only_if: None,
            }));
        }
        Some(Continue(()))
    }
}
