//! Keywords, granted abilities and rule changes contributed by a continuous ability.

use super::super::{
    AI_HINTS, Given, Hidden, Rd, Tx, annihilator, bushido, hidden_rules, keyword, keyword_blocker,
    keywords, mana_cost, only_ai_hints, player_counter_kind, protection,
};
use super::{ContinuousScope, reaches_other_zones};
use card_model::{
    AbilityDef, AffectZone, Affected, AltCost, AltKind, Amount, CardType, CombatRule,
    ContinuousEffect, Cost, CounterKind, Keyword, ManaCost, Quality, Selector, Signed,
};

/// CR 702.16n,p. A fourth protection field says exactly which
/// attachments the grant spares. A generic keyword has no source
/// with which to bind such an exception.
fn aura_protection(keyword: &str, affected: Option<&str>) -> Option<ContinuousEffect> {
    match (keyword, affected) {
        ("Protection:Card.nonColorless:each color:Aura", Some("Creature")) => {
            Some(ContinuousEffect::ProtectionKeepingAuras)
        }
        ("Protection:Card.ColorsYouCtrl:colorsYouCtrl:Card.CardUID_HostCardUID", None) => {
            Some(ContinuousEffect::ProtectionFromControlledColors)
        }
        (
            concat!(
                "Protection:Card.ChosenColor:chosenColor:",
                "Aura.ControlledBy Player.PlayerUID_HostCardControllerUID,",
                "Equipment.ControlledBy Player.PlayerUID_HostCardControllerUID:SBA"
            ),
            Some("Creature"),
        ) => Some(ContinuousEffect::ProtectionKeepingAttachments),
        (_, Some("Creature")) => {
            let base = keyword.strip_suffix(":Card.CardUID_HostCardUID")?;
            let qualities = protection(base)?;
            let [
                q @ (Quality::Color(_)
                | Quality::ChosenColor
                | Quality::CardType(CardType::Enchantment)),
            ] = qualities.as_slice()
            else {
                return None;
            };
            Some(ContinuousEffect::AuraProtection(*q))
        }
        _ => None,
    }
}

impl<'a> Tx<'a> {
    pub(super) fn continuous_grants(
        &mut self,
        rd: &Rd<'a>,
        animated: bool,
        scope: &ContinuousScope,
        effects: &mut Vec<ContinuousEffect>,
    ) -> Option<Vec<Hidden>> {
        let rec = rd.rec;
        let zones = &scope.zones;
        let affected = &scope.affected;
        let attached_grant = scope.attached_grant;
        // What one ability both takes away and gives is given ("loses all other
        // abilities and has flying"): Forge removes first.
        // (Some "keywords" are rules about the creatures, not abilities they have:
        // "can't block", "prevent all damage that would be dealt to [them]".)
        let mut rules = Vec::new();
        self.additional_blocks(rd, &mut rules)?;
        match rd.get("Goad") {
            Some("True") => rules.push(Hidden::Combat(Box::new(CombatRule::Goad))),
            None => {}
            Some(_) => {
                self.block("static:Goad value");
                return None;
            }
        }

        let elsewhere = reaches_other_zones(zones.as_deref());
        let mut keyword_abilities: Vec<u16> = Vec::new();
        for key in ["AddKeyword", "AddHiddenKeyword"] {
            let Some(kw) = rd.get(key) else { continue };
            let mut ks = Vec::new();
            for k in kw.split('&').map(str::trim) {
                if key == "AddKeyword"
                    && !elsewhere
                    && self.enchant == Some("Creature")
                    && rd.rec.get("AffectedDefined") == Some("Enchanted")
                    && let Some(grant) = aura_protection(k, rd.rec.get("Affected"))
                {
                    effects.push(grant);
                    continue;
                }
                if key == "AddKeyword" && !elsewhere && k == "Hexproof:CardColors" {
                    effects.push(ContinuousEffect::HexproofFromOwnColors);
                    continue;
                }
                if key == "AddKeyword" && !elsewhere && k == "Protection from NotCommanderColorID" {
                    effects.push(ContinuousEffect::ProtectionOutsideIdentity);
                    continue;
                }
                if key == "AddKeyword"
                    && !elsewhere
                    && k == "Ward:X"
                    && rd.rec.get("AffectedDefined") == Some("Self")
                    && rd.rec.get("Affected").is_none()
                    && let Some(kind) = self
                        .svar("X")
                        .and_then(|s| s.strip_prefix("Count$YourCounters"))
                        .and_then(|s| player_counter_kind(Some(&s.to_ascii_uppercase())))
                {
                    keyword_abilities.push(self.granted.len() as u16);
                    self.granted.push(card_model::ward_per_player_counter(kind));
                    continue;
                }
                // CR 608.2h. Count all attackers as the trigger
                // resolves. The resulting increase is then fixed.
                if key == "AddKeyword"
                    && !elsewhere
                    && k == "Bushido:X"
                    && rd.rec.get("AffectedDefined") == Some("Self")
                    && rd.rec.get("Affected").is_none()
                    && self.svar("X") == Some("Count$Valid Creature.attacking")
                {
                    let bonus = Box::new(Signed {
                        negative: false,
                        amount: Amount::Count(Selector {
                            types: vec![CardType::Creature],
                            attacking: Some(true),
                            ..Default::default()
                        }),
                    });
                    keyword_abilities.push(u16::try_from(self.granted.len()).ok()?);
                    self.granted.push(bushido(ContinuousEffect::ModifyPTBy {
                        power: bonus.clone(),
                        toughness: bonus,
                    }));
                    continue;
                }
                if key == "AddKeyword"
                    && !elsewhere
                    && k == "Annihilator:X"
                    && rd.rec.get("AffectedDefined") == Some("Self")
                    && self.svar("X") == Some("Count$CardCounters.P1P1")
                {
                    keyword_abilities.push(self.granted.len() as u16);
                    self.granted
                        .push(annihilator(Amount::CountersOnThis(CounterKind::PlusOne)));
                    continue;
                }
                if key == "AddKeyword"
                    && !elsewhere
                    && let Some(a) = self.granted_keyword(k)
                {
                    keyword_abilities.push(self.granted.len() as u16);
                    self.granted.push(a);
                    continue;
                }
                // CR 702.49a. Grant an ordinary activation to each
                // qualifying card while the permanent is on the battlefield.
                if key == "AddKeyword"
                    && zones.as_deref() == Some(&[AffectZone::Hand][..])
                    && rd.rec.get("Affected") == Some("Creature.YouOwn")
                    && rd.rec.get("AffectedDefined").is_none()
                    && let Some(text) = k.strip_prefix("Ninjutsu:")
                {
                    let Ok(Some(mana)) = mana_cost(text) else {
                        self.block("kw:Ninjutsu grant cost");
                        return None;
                    };
                    if mana.symbols.is_empty()
                        || mana.has_x()
                        || !self.oracle_says(&format!(
                            "each creature card in your hand has ninjutsu {}.",
                            mana.to_text().to_lowercase()
                        ))
                    {
                        self.block("kw:Ninjutsu grant form");
                        return None;
                    }
                    keyword_abilities.push(self.granted.len() as u16);
                    self.granted.push(AbilityDef::ninjutsu(mana, false));
                    continue;
                }
                // D-2316. Only a creature card in the owner's
                // graveyard may receive this mana-value grant.
                if key == "AddKeyword"
                    && k == "Encore:X:XAlternative$ Number$ConvertedManaCost"
                    && zones.as_deref() == Some(&[AffectZone::Graveyard][..])
                    && !self.in_effect
                    && !animated
                    && matches!(rd.rec.get("EffectZone"), None | Some("Battlefield"))
                    && rd.rec.get("Affected").is_some_and(|s| {
                        s == "Creature.YouCtrl"
                            || s.strip_suffix(".Creature+YouCtrl")
                                .is_some_and(card_model::is_creature_type)
                    })
                    && self.oracle_says("has encore {x}, where x is its mana value")
                {
                    let activation = self.encore(ManaCost {
                        symbols: vec![card_model::ManaSymbol::X],
                    });
                    keyword_abilities.push(self.granted.len() as u16);
                    self.granted.push(activation);
                    continue;
                }
                // CR 702.84a (D-146): unearth is an ordinary ability the
                // graveyard card can activate while this effect applies.
                if key == "AddKeyword"
                    && zones.as_deref() == Some(&[AffectZone::Graveyard][..])
                    && let Some(text) = k.strip_prefix("Unearth:")
                {
                    let activation = self.unearth(text)?;
                    keyword_abilities.push(self.granted.len() as u16);
                    self.granted.push(activation);
                    continue;
                }
                if key == "AddKeyword"
                    && zones.as_deref() == Some(&[AffectZone::Graveyard][..])
                    && let Some(text) = k.strip_prefix("Escape:")
                {
                    let Some(escape) = self.escape(text, true) else {
                        self.block("kw:Escape grant cost");
                        return None;
                    };
                    // D-1478. Keep the zone, ownership and card
                    // type on the grant, not on the cards exiled.
                    let recipient = rd.rec.get("Affected");
                    let subtype = recipient
                        .and_then(|s| s.strip_suffix(".YouOwn"))
                        .is_some_and(card_model::is_creature_type);
                    if (!subtype
                        && !matches!(
                            recipient,
                            Some("Card.YouOwn+nonLand" | "Enchantment.YouOwn")
                        ))
                        || rd.rec.get("AffectedDefined").is_some()
                    {
                        self.block("kw:Escape grant cards");
                        return None;
                    }
                    keyword_abilities.push(self.granted.len() as u16);
                    self.granted.push(escape);
                    continue;
                }
                // CR 702.187b. The recipient's mana cost supplies
                // the price. Its own discard history gates casting.
                if key == "AddKeyword"
                    && k == "Mayhem:CardManaCost"
                    && zones.as_deref() == Some(&[AffectZone::Graveyard][..])
                    && rd.rec.get("Affected") == Some("Card.YouOwn+nonLand")
                    && rd.rec.get("AffectedDefined").is_none()
                {
                    keyword_abilities.push(self.granted.len() as u16);
                    self.granted.push(AbilityDef::AlternativeCost(AltCost {
                        kind: AltKind::Mayhem,
                        cost: Cost::default(),
                        only_if: None,
                        own_mana: true,
                    }));
                    continue;
                }
                // CR 702.34a: flashback given to cards in a graveyard ("each instant
                // and sorcery card in your graveyard has flashback"; without a cost,
                // the flashback cost is the card's mana cost). An alternative cost
                // the card is cast with (D-072).
                if key == "AddKeyword"
                    && zones.as_deref() == Some(&[AffectZone::Graveyard][..])
                    && (k == "Flashback" || k.starts_with("Flashback:"))
                {
                    let (cost, own_mana) = match k.strip_prefix("Flashback:") {
                        None => (Some(Cost::default()), true),
                        Some(text) => (self.alt_cost_of(text), false),
                    };
                    let cost = cost?;
                    keyword_abilities.push(self.granted.len() as u16);
                    self.granted.push(AbilityDef::AlternativeCost(AltCost {
                        kind: AltKind::Flashback,
                        cost,
                        only_if: None,
                        own_mana,
                    }));
                    continue;
                }
                // The mana planner doesn't include cross-zone
                // grants of convoke or improvise. Timing checks
                // do see flash in the card's current zone.
                if elsewhere && matches!(keyword(k), Some(Keyword::Convoke | Keyword::Improvise)) {
                    self.block(format!("AffectedZone:{k} given off the battlefield"));
                    return None;
                }
                match (keywords(k), hidden_rules(k)) {
                    (Some(k), _) if key == "AddKeyword" => ks.extend(k),
                    // CR 613.1f. A quoted prevention ability is
                    // given to the recipient. A separate sentence
                    // about damage is a rule of the attachment.
                    (_, Some(hidden))
                        if key == "AddKeyword"
                            && !elsewhere
                            && k.trim_end_matches('.')
                                == "Prevent all damage that would be dealt to CARDNAME"
                            && self.oracle_says(
                                "\"prevent all damage that would be dealt to this creature.\"",
                            ) =>
                    {
                        keyword_abilities.extend(self.carry(&hidden, &Affected::This)?);
                    }
                    (_, Some(hidden)) => rules.extend(hidden),
                    _ => {
                        self.block(keyword_blocker(k));
                        return None;
                    }
                }
            }
            if !ks.is_empty() {
                effects.push(ContinuousEffect::AddKeywords(ks));
            }
        }
        // "Has \"[ability]\"" (CR 113.2c): script variables holding the abilities,
        // read as abilities of whatever is affected.
        let mut given = Vec::new();
        let static_kind = if !animated
            && !self.in_effect
            && self.granting == 0
            && zones.is_none()
            && affected
                .as_ref()
                .is_some_and(|a| effects.iter().any(|x| x.equips_group(a)))
        {
            Given::AnimatedStatic { equipment: true }
        } else if !animated
            && !self.in_effect
            && self.granting == 0
            && self.enchant.is_some()
            && zones.is_none()
            && affected.as_ref().is_some_and(Affected::is_equipment_host)
        {
            Given::EquipmentStatic
        } else {
            Given::Static
        };
        for (key, kind) in [
            ("AddAbility", Given::Activated),
            (
                "AddTrigger",
                if attached_grant {
                    Given::EquipmentTrigger
                } else {
                    Given::Triggered
                },
            ),
            ("AddStaticAbility", static_kind),
            ("AddReplacementEffect", Given::Replacement),
        ] {
            if let Some(names) = rd.get(key) {
                given.extend(self.grant(kind, names, '&')?);
            }
        }
        given.extend(keyword_abilities);
        if !given.is_empty() {
            effects.push(ContinuousEffect::GrantAbilities(given));
        }
        // `AddSVar$` copies script variables to the affected card so that what it
        // is given finds them there. Here they are found on this card anyway —
        // unless the copy goes by another name, which only hints for Forge's AI do.
        if let Some(names) = rd.get("AddSVar") {
            let mut hints_only = true;
            for name in names.split('&').map(str::trim) {
                let renamed = self
                    .svar(name)
                    .and_then(|v| v.strip_prefix("SVar:"))
                    .map(|v| v.split(':').next().unwrap_or(v));
                if renamed.is_some_and(|n| !AI_HINTS.contains(&n)) {
                    self.block("static:AddSVar under another name");
                    return None;
                }
                hints_only &= renamed.is_some();
            }
            if hints_only && only_ai_hints(rec) && rec.get("Secondary") == Some("True") {
                rd.get("Secondary");
            }
        }
        // Layer 7b: "have base power and toughness N/N" (not a
        // characteristic-defining ability, which is read above).
        if rd.rec.get("CharacteristicDefining").is_none() {
            use card_model::StaticBase;
            let (power, toughness) = (rd.get("SetPower"), rd.get("SetToughness"));
            match (power, toughness) {
                (None, None) => {}
                (Some(p), Some(t)) if let (Ok(p), Ok(t)) = (p.parse(), t.parse()) => {
                    effects.push(ContinuousEffect::SetPT(p, t))
                }
                (Some(n), None) | (None, Some(n))
                    if let Ok(n) = n.parse::<u32>()
                        && i32::try_from(n).is_ok() =>
                {
                    let fixed = |_| Box::new(Amount::Fixed(n));
                    effects.push(ContinuousEffect::SetBasePT {
                        power: power.map(fixed),
                        toughness: toughness.map(fixed),
                    });
                }
                (Some(key @ ("AffectedX" | "X")), Some(t))
                    if key == t && !animated && !self.in_effect =>
                {
                    let value = match (key, self.svar(key)) {
                        ("AffectedX", Some("Count$CardManaCost")) => StaticBase::ManaValue,
                        ("AffectedX", Some(s))
                            if let Some(kind) = s.strip_prefix("Count$CardCounters.") =>
                        {
                            StaticBase::Counters(self.counter_kind(Some(kind))?)
                        }
                        ("X", Some("Count$YourLifeTotal")) => StaticBase::LifeTotal,
                        ("X", Some("Count$Valid Creature.YouCtrl")) => {
                            StaticBase::CreaturesYouControl
                        }
                        _ => {
                            self.block("static:base power and toughness amount");
                            return None;
                        }
                    };
                    effects.push(ContinuousEffect::SetBaseEqual(value));
                }
                _ => {
                    self.block("static:base power and toughness");
                    return None;
                }
            }
        }
        // "You control [it]" (layer 2).
        match rd.get("GainControl") {
            None => {}
            Some("You") => effects.insert(0, ContinuousEffect::GainControl),
            Some(other) => {
                self.block(format!("param:static Continuous.GainControl={other}"));
                return None;
            }
        }
        if effects.is_empty() && rules.is_empty() {
            // Name what wasn't understood: the parameters that weren't read.
            let before = self.blockers.len();
            rd.finish(&mut self.blockers);
            if self.blockers.len() > before {
                return None;
            }
            // A line that only copies hints for Forge's AI to what it affects
            // (`AddSVar$`, checked above) says nothing about the rules.
            if rd.rec.get("AddSVar").is_some() && only_ai_hints(rd.rec) {
                self.nothing = true;
                return None;
            }
            self.block("static:Continuous-nothing");
            return None;
        }

        Some(rules)
    }
}
