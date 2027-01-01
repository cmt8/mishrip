//! Power, toughness, types, colors, names and ability loss.

use super::super::{Rd, Tx, card_type, color, require_fields, shape};
use super::ContinuousScope;
use card_model::{AffectZone, Affected, Amount, ContinuousEffect, Signed};

impl<'a> Tx<'a> {
    pub(super) fn continuous_modifiers(
        &mut self,
        rd: &Rd<'a>,
        animated: bool,
        scope: &ContinuousScope,
    ) -> Option<Vec<ContinuousEffect>> {
        let rec = rd.rec;
        let zones = &scope.zones;
        let affected = &scope.affected;
        let from_graveyard = scope.from_graveyard;
        let int =
            |t: Option<&str>| t.map_or(Some(0), |t| t.trim_start_matches('+').parse::<i32>().ok());
        let (att, def) = (rd.get("AddPower"), rd.get("AddToughness"));
        let mut effects = Vec::new();
        // "This creature's power and toughness are each equal to …" (CR 604.3).
        // CR 604.3a. An ability granting a self-only
        // activation at max speed does not define a
        // characteristic. Some grants carry this flag.
        if rd.get("CharacteristicDefining") == Some("True")
            && *affected == Some(Affected::This)
            && rd.rec.get("Condition") == Some("MaxSpeed")
            && rd.rec.get("AddAbility").is_some()
            && !animated
        {
            // Leave any P/T or zone operands unread, hence blocked.
        } else if rd.rec.get("CharacteristicDefining").is_some() {
            // It works everywhere, whatever zone the script names.
            rd.get("EffectZone");
            let part = |tx: &mut Self, key: &'a str| -> Option<Option<Box<Amount>>> {
                let Some(text) = rd.get(key) else {
                    return Some(None);
                };
                let amount =
                    match text.parse::<u32>() {
                        Ok(n) => Amount::Fixed(n),
                        Err(_)
                            if !animated
                                && tx.granting == 0
                                && !tx.in_effect
                                && rd.rec.get("CharacteristicDefining") == Some("True")
                                && tx.face.svars.get(text).is_some_and(|s| {
                                    s == "Count$ValidExile Card.ExiledWithSource"
                                }) =>
                        {
                            tx.svar(text)?;
                            Amount::LinkedCardCount
                        }
                        Err(_)
                            if !animated
                                && tx.granting == 0
                                && !tx.in_effect
                                && rd.rec.get("CharacteristicDefining") == Some("True")
                                && tx.face.svars.get(text).is_some_and(|s| {
                                    s == "Count$ValidGraveyard Card.ChosenCtrl"
                                }) =>
                        {
                            tx.svar(text)?;
                            Amount::ChosenGraveyardSize
                        }
                        Err(_) => tx.expr(text)?,
                    };
                if !amount.countable_in_layers() {
                    tx.block("static:characteristic-defining amount");
                    return None;
                }
                Some(Some(Box::new(amount)))
            };
            let (power, toughness) = (part(self, "SetPower"), part(self, "SetToughness"));
            if *affected != Some(Affected::This) {
                self.block("static:characteristic-defining not Self");
                return None;
            }
            let (power, toughness) = (power?, toughness?);
            if animated {
                if rd.rec.get("CharacteristicDefining") != Some("True")
                    || !matches!(rd.rec.get("EffectZone"), None | Some("All" | "Battlefield"))
                    || (power.is_none() && toughness.is_none())
                {
                    self.block("Animate:granted base stats");
                    return None;
                }
                // CR 604.3a, 613.4b. An existing permanent
                // granted this text by an animation gets a
                // layer 7b ability. It counts continuously.
                effects.push(ContinuousEffect::SetBasePT { power, toughness });
            } else {
                effects.push(ContinuousEffect::SetPTBy { power, toughness });
            }
        }
        match (int(att), int(def)) {
            (Some(p), Some(t)) => {
                if (p, t) != (0, 0) {
                    effects.push(ContinuousEffect::ModifyPT(p, t));
                }
            }
            // D-1681. A source-relative defender is the recipient's
            // own defender only when it is itself the attacker.
            _ if !animated
                && !self.in_effect
                && self.granting == 0
                && !from_graveyard
                && zones.is_none()
                && rec.get("AffectedDefined") == Some("Self")
                && matches!(
                    rec.get("Affected"),
                    Some("Creature.attacking" | "Card.attacking")
                )
                && let Some(name) = att.or(def)
                && [att, def].into_iter().flatten().all(|v| v == name)
                && let Some(kind) = self
                    .face
                    .svars
                    .get(name)
                    .and_then(|s| s.strip_prefix("Count$Valid "))
                    .and_then(|s| s.strip_suffix(".DefenderCtrl"))
                    .and_then(card_type) =>
            {
                self.svar(name)?;
                effects.push(ContinuousEffect::ModifyEach {
                    power: i32::from(att.is_some()),
                    toughness: i32::from(def.is_some()),
                    per: card_model::AffectedCount::DefenderControls(kind),
                });
            }
            _ if !animated
                && !self.in_effect
                && self.granting == 0
                && zones.is_none()
                && self.equipment
                && rec.get("AffectedDefined") == Some("Equipped")
                && *affected == Some(Affected::Enchanted)
                && let Some(name) = att
                && att == def
                && self
                    .face
                    .svars
                    .get(name)
                    .is_some_and(|s| s == "Equipped$CardCounters.ALL") =>
            {
                self.svar(name)?;
                effects.push(ContinuousEffect::ModifyEach {
                    power: 1,
                    toughness: 1,
                    per: card_model::AffectedCount::AllCounters,
                });
            }
            _ if !animated
                && !self.in_effect
                && self.granting == 0
                && zones.is_none()
                && [att, def].into_iter().flatten().any(|name| {
                    self.face
                        .svars
                        .get(name)
                        .is_some_and(|s| s.contains(".AttachedTo Creature."))
                })
                && matches!(rec.get("AffectedDefined"), Some("Equipped" | "Enchanted"))
                && matches!(rec.get("Affected"), None | Some("Creature"))
                && (rec.get("AffectedDefined") == Some("Equipped")
                    || rec.get("Affected") == Some("Creature")
                    || self.enchant == Some("Creature")) =>
            {
                let host = if rec.get("AffectedDefined") == Some("Equipped") {
                    "EquippedBy"
                } else {
                    "EnchantedBy"
                };
                let Some(effect) = self.host_modifier(att, def, host) else {
                    self.block("static:unsupported count on attachment host");
                    return None;
                };
                effects.push(effect);
            }
            _ if [att, def]
                .into_iter()
                .flatten()
                .any(|v| matches!(v, "AffectedX" | "-AffectedX" | "+AffectedX")) =>
            {
                if animated
                    || self.in_effect
                    || zones
                        .as_ref()
                        .is_some_and(|z| z.iter().any(|z| *z != AffectZone::Battlefield))
                {
                    self.block("static:per affected modifier outside battlefield");
                    return None;
                }
                effects.push(self.affected_modifier(att, def)?);
            }
            // "+1/+1 for each [permanent]", "+X/+X, where X is the number of cards in
            // your graveyard": counted continuously, at every moment (CR 611.3a), in
            // layer 7c (613.4c) — so only what the layer walk can count in place
            // including completed base stats (CR 208.4b).
            _ => {
                let mut part = |text: Option<&str>| -> Option<Signed> {
                    let text = text.unwrap_or("0");
                    let negative = text.starts_with('-');
                    let name = text.trim_start_matches(['+', '-']);
                    let amount = match name.parse::<u32>() {
                        Ok(n) => Amount::Fixed(n),
                        Err(_) => self.expr(name)?,
                    };
                    if !amount.countable_in_7c() {
                        self.block("static:variable-pt");
                        return None;
                    }
                    // Forge evaluates these on each recipient, not the host.
                    if name.contains("Affected") {
                        self.block("static:variable-pt per affected object");
                        return None;
                    }
                    Some(Signed { negative, amount })
                };
                let (power, toughness) = (part(att), part(def));
                effects.push(ContinuousEffect::ModifyPTBy {
                    power: Box::new(power?),
                    toughness: Box::new(toughness?),
                });
            }
        }
        effects.splice(0..0, self.type_changes(rd, true)?);
        if rec.get("SetColor") == Some("ChosenColor") {
            let scope = match (affected, self.enchant) {
                (Some(Affected::This), _) => ("AffectedDefined", "Self"),
                (Some(Affected::Enchanted), Some("Land")) => ("AffectedDefined", "AttachedBy Self"),
                (Some(Affected::All(_)), _) => ("Affected", "Permanent.nonLand"),
                _ => return None,
            };
            if animated
                || self.in_effect
                || self.granting != 0
                || !self.permanent()
                || require_fields(
                    rec,
                    &[("Mode", "Continuous"), scope, ("SetColor", "ChosenColor")],
                )
                .is_none()
            {
                self.block("static:unsupported chosen color setting");
                return None;
            }
            rd.get("SetColor");
            effects.push(ContinuousEffect::SetChosenColor);
        } else if rec.get("AddColor") == Some("ChosenColor") {
            // D-2544. One static addition, sourced by the
            // linked as-entry choice on this permanent.
            if require_fields(
                rec,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "Card"),
                    ("AffectedZone", "All"),
                    ("AddColor", "ChosenColor"),
                ],
            )
            .is_none()
            {
                self.block("static:unsupported chosen color addition");
                return None;
            }
            rd.get("AddColor");
            effects.push(ContinuousEffect::AddChosenColor);
        } else {
            self.static_colors(rd, &mut effects)?;
        }
        // CR 612.8, 613.1c. A literal name replacing
        // that of an enchanted creature.
        if let Some(name) = rd.get("SetName") {
            if self.in_effect
                || animated
                || self.granting != 0
                || self.enchant != Some("Creature")
                || *affected != Some(Affected::Enchanted)
                || rd.rec.get("AffectedDefined") != Some("Enchanted")
                || name.is_empty()
                || name == "ChosenName"
                || name.contains("CARDNAME")
                || name.chars().any(|c| c.is_control() || c == '$')
            {
                self.block("static:unsupported name change");
                return None;
            }
            effects.insert(0, ContinuousEffect::SetName(name.to_string()));
        }
        // Layer 6: "lose [keyword]", "lose all abilities".
        if let Some(kw) = rd.get("RemoveKeyword") {
            effects.push(self.keyword_loss(rd, kw)?);
        }
        if rd.get("RemoveAllAbilities").is_some() {
            effects.push(ContinuousEffect::LoseAllAbilities);
        }

        Some(effects)
    }
    /// D-392. StaticAbilityContinuous evaluates AffectedX once per
    /// recipient. Restrict inputs to values settled before layer 7c.
    fn affected_modifier(
        &mut self,
        att: Option<&str>,
        def: Option<&str>,
    ) -> Option<ContinuousEffect> {
        use card_model::AffectedCount::*;
        let half = |value| match value {
            None | Some("0") => Some(0),
            Some("AffectedX" | "+AffectedX") => Some(1),
            Some("-AffectedX") => Some(-1),
            _ => None,
        };
        let (Some(p), Some(t)) = (half(att), half(def)) else {
            self.block("static:mixed per affected modifier");
            return None;
        };
        let Some(raw) = self
            .svar("AffectedX")
            .and_then(|s| s.strip_prefix("Count$"))
        else {
            self.block("static:missing per affected count");
            return None;
        };
        let (expr, factor) = match raw.split_once("/Times.") {
            None => (raw, 1),
            Some((expr, n))
                if let Ok(n) = n.parse::<u8>()
                    && n > 0 =>
            {
                (expr, i32::from(n))
            }
            _ => {
                self.block("static:per affected multiplier");
                return None;
            }
        };
        let per = match expr {
            "Valid Creature.sharesCreatureTypeWith+Other" => {
                SharingCreatureType { you_control: false }
            }
            "Valid Creature.sharesCreatureTypeWith+Other+YouCtrl" => {
                SharingCreatureType { you_control: true }
            }
            "Valid Creature.Other+sharesNameWith+YouCtrl" => SameNameYouControl,
            "Valid Creature.Legendary+Other+YouCtrl" => LegendaryYouControl,
            "Valid Equipment.Attached" => Equipment,
            "CardNumColors" => Colors,
            "CardNumAttacksThisTurn" => AttacksThisTurn,
            "CardCounters.ALL" => AllCounters,
            s if let Some(kind) = s.strip_prefix("CardCounters.") => {
                Counters(self.counter_kind(Some(kind))?)
            }
            s if let Some(c) = s.strip_prefix("ChromaSource.").and_then(color) => ManaSymbols(c),
            _ => {
                self.block(format!("static:per affected count {}", shape(expr)));
                return None;
            }
        };
        Some(ContinuousEffect::ModifyEach {
            power: p * factor,
            toughness: t * factor,
            per,
        })
    }

    // D-786. For the attachment's own host, these nested
    // selectors count attachments of the affected creature.
    fn host_modifier(
        &mut self,
        att: Option<&str>,
        def: Option<&str>,
        host: &str,
    ) -> Option<ContinuousEffect> {
        use card_model::AffectedCount;
        let name = att.filter(|&s| s != "0").or(def)?;
        let raw = self.svar(name)?.strip_prefix("Count$Valid ")?;
        let (filters, multiplier) = match raw.split_once('/') {
            None => (raw.to_owned(), 1),
            Some((left, m)) if m.starts_with("Times.") => {
                let n = m
                    .strip_prefix("Times.")?
                    .parse::<u8>()
                    .ok()
                    .filter(|&v| v > 0)?;
                (left.to_owned(), i32::from(n))
            }
            Some((left, m)) if self.oracle_says("for each aura and equipment attached to it") => {
                let right = self
                    .svar(m.strip_prefix("Plus.")?)?
                    .strip_prefix("Count$Valid ")?;
                if left.contains(',') || right.contains(',') || left == right {
                    return None;
                }
                (format!("{left},{right}"), 1)
            }
            _ => return None,
        };
        let mut kinds = Vec::new();
        for filter in filters.split(',') {
            let (kind, relation) = filter.trim().split_once(".AttachedTo Creature.")?;
            if relation != host || kinds.contains(&kind) {
                return None;
            }
            kinds.push(kind);
        }
        let per = match kinds.as_slice() {
            ["Equipment"] => AffectedCount::Equipment,
            ["Aura"] => AffectedCount::Aura,
            ["Equipment", "Aura"] | ["Aura", "Equipment"] => AffectedCount::AuraOrEquipment,
            _ => return None,
        };
        let part = |s| match s {
            None | Some("0") => Some(0),
            Some(v) if v == name => Some(multiplier),
            _ => None,
        };
        Some(ContinuousEffect::ModifyEach {
            power: part(att)?,
            toughness: part(def)?,
            per,
        })
    }
}
