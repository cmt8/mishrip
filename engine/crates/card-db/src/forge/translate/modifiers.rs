//! Decode changes to characteristics and combat capabilities shared by
//! continuous and resolving effects.

use super::{
    Chain, Given, Hidden, Rd, Record, Tx, card_type, color, hidden_rules, keyword, keyword_blocker,
    keywords, protection, require_fields, shape,
};
use card_model::{
    AbilityDef, ActivationZone, Amount, BasicLandType, Body, CardType, Color, CombatRule,
    ContinuousEffect, DelayWindow, Effect, Keyword, Measure, Mode, ObjFilter, ObjRef, PlayerRef,
    Quality, Selector, Signed, TargetFilter, Trigger,
};

impl<'a> Tx<'a> {
    /// CR 113.10–11. Both Continuous and Animate can remove
    /// keywords, optionally forbidding them for the same duration.
    pub(super) fn keyword_loss(&mut self, rd: &Rd<'a>, list: &str) -> Option<ContinuousEffect> {
        let mut lose = Vec::new();
        for k in list.split('&').map(str::trim) {
            let Some(ks) = keywords(k) else {
                self.block(keyword_blocker(k));
                return None;
            };
            lose.extend(ks);
        }
        if let Some(cant) = rd.get("CantHaveKeyword") {
            // Forge's prohibition names keyword kinds. Accept paired
            // unqualified names, without simultaneous grants.
            if cant != list
                || cant
                    .split('&')
                    .map(str::trim)
                    .any(|k| k.contains(':') || keyword(k).is_none())
                || rd.rec.get("AddKeyword").is_some()
                || rd.rec.get("AddHiddenKeyword").is_some()
                || rd.rec.get("RemoveAllAbilities").is_some()
            {
                self.block("CantHaveKeyword:unpaired or qualified");
                return None;
            }
            Some(ContinuousEffect::CantHaveKeywords(lose))
        } else {
            Some(ContinuousEffect::LoseKeywords(lose))
        }
    }

    /// D-1041. Adding a basic land type already gives its intrinsic
    /// ability. The removal form explicitly grants a new tap ability
    /// in layer 6 after removing the old abilities.
    pub(super) fn counter_land_changes(
        &mut self,
        rule: &'a Record,
    ) -> Option<Vec<ContinuousEffect>> {
        use ContinuousEffect::*;
        if let Some(name) = rule.get("AddType") {
            require_fields(
                rule,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "Card.IsRemembered"),
                    ("AddType", name),
                ],
            )?;
            let added = self.added_types(std::iter::once(name))?;
            if matches!(&added, AddTypes {card_types,subtypes,land_types} if card_types.is_empty() && subtypes.is_empty() && land_types.len()==1)
            {
                return Some(vec![added]);
            }
            return None;
        }
        let ability = rule.get("AddAbility")?;
        require_fields(
            rule,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.IsRemembered"),
                ("RemoveLandTypes", "True"),
                ("RemoveAllAbilities", "True"),
                ("AddAbility", ability),
            ],
        )?;
        let mana = self.sub(ability)?;
        let produced = mana.get("Produced")?;
        if !matches!(produced, "W" | "U" | "B" | "R" | "G" | "C") {
            return None;
        }
        require_fields(
            mana,
            &[("AB", "Mana"), ("Cost", "T"), ("Produced", produced)],
        )?;
        let granted = self.grant(Given::Activated, ability, '&')?;
        Some(vec![
            SetLandTypes(Vec::new()),
            LoseAllAbilities,
            GrantAbilities(granted),
        ])
    }

    /// CR 205.1a–b, 613.1d. Both Forge effect families remove
    /// the specified type sets before adding the new types. Card
    /// types and creature types are independent sets.
    pub(super) fn type_changes(
        &mut self,
        rd: &Rd<'a>,
        continuous: bool,
    ) -> Option<Vec<ContinuousEffect>> {
        use ContinuousEffect::*;
        let (add, remove, sep) = if continuous {
            ("AddType", "RemoveType", '&')
        } else {
            ("Types", "RemoveTypes", ',')
        };
        let mut parts = Vec::new();
        let replace = match rd.get("RemoveCardTypes") {
            None => false,
            Some("True") => true,
            Some(_) => {
                self.block("types:RemoveCardTypes value");
                return None;
            }
        };
        match rd.get("RemoveCreatureTypes") {
            Some("True") => parts.push(LoseCreatureTypes),
            None => {}
            Some(_) => {
                self.block("types:RemoveCreatureTypes value");
                return None;
            }
        }
        if let Some(types) = rd.get(add) {
            if !continuous && types.split(sep).any(|t| t.trim() == "ChosenType") {
                self.block("Animate:Types ChosenType");
                return None;
            }
            // CR 205.4. Adding legendary is independent of replacing
            // card types or creature types in this same layer.
            let legendary = types.split(sep).any(|ty| ty.trim() == "Legendary");
            let added = self.added_types(
                types
                    .split(sep)
                    .filter(|ty| !legendary || ty.trim() != "Legendary"),
            )?;
            if legendary {
                parts.push(MakeLegendary);
            }
            if continuous
                && !replace
                && parts.is_empty()
                && rd.rec.get(remove).is_none()
                && added == AddChosenType
                && rd.rec.get("RemoveLandTypes") == Some("True")
            {
                rd.get("RemoveLandTypes");
                parts.push(SetChosenLandType);
            } else if rd.rec.get("RemoveLandTypes") == Some("True")
                && !replace
                && parts.is_empty()
                && rd.rec.get(remove).is_none()
                && let AddTypes {
                    card_types,
                    subtypes,
                    land_types,
                } = &added
                && card_types.is_empty()
                && subtypes.is_empty()
                && !land_types.is_empty()
            {
                rd.get("RemoveLandTypes");
                parts.push(SetLandTypes(land_types.clone()));
            } else if replace {
                let AddTypes {
                    card_types,
                    subtypes,
                    land_types,
                } = added
                else {
                    self.block("types:replacement needs card types");
                    return None;
                };
                // CR 205.1a, 305.7. Making the permanent a land
                // and setting its land subtype are separate operations.
                let land = continuous
                    && card_types == [CardType::Land]
                    && subtypes.is_empty()
                    && parts.is_empty()
                    && rd.rec.get(remove).is_none()
                    && match rd.rec.get("RemoveLandTypes") {
                        None => land_types.is_empty(),
                        Some("True") => !land_types.is_empty(),
                        _ => false,
                    };
                // D-730. Setting an artifact subtype replaces
                // previous artifact subtypes (CR 205.1a), even
                // without an additional explicit removal flag.
                let artifact = card_types == [CardType::Artifact]
                    && !subtypes.is_empty()
                    && land_types.is_empty()
                    && parts.is_empty()
                    && rd.rec.get(remove).is_none()
                    && subtypes
                        .iter()
                        .all(|s| card_model::supports_subtype(&card_types, s));
                if artifact && !matches!(rd.get("RemoveArtifactTypes"), None | Some("True")) {
                    self.block("types:ambiguous artifact type replacement");
                    return None;
                }
                if !land
                    && !artifact
                    && (card_types.is_empty()
                        || !land_types.is_empty()
                        || card_types.iter().any(|t| {
                            !matches!(
                                t,
                                CardType::Artifact | CardType::Creature | CardType::Enchantment
                            )
                        })
                        || subtypes.iter().any(|t| {
                            !card_model::is_creature_type(t)
                                || !card_types.contains(&CardType::Creature)
                        }))
                {
                    self.block("types:unsupported card type replacement");
                    return None;
                }
                parts.push(SetTypes {
                    card_types,
                    subtypes,
                });
                if land && !land_types.is_empty() {
                    rd.get("RemoveLandTypes");
                    parts.push(SetLandTypes(land_types));
                }
            } else if !matches!(&added, AddTypes { card_types, subtypes, land_types } if card_types.is_empty() && subtypes.is_empty() && land_types.is_empty())
            {
                parts.push(added);
            }
        } else if replace {
            self.block("types:replacement needs card types");
            return None;
        } else if rd.rec.get("RemoveLandTypes") == Some("True")
            && parts.is_empty()
            && rd.rec.get(remove).is_none()
        {
            rd.get("RemoveLandTypes");
            parts.push(SetLandTypes(Vec::new()));
        }
        if let Some(types) = rd.get(remove) {
            let mut ts = Vec::new();
            for t in types.split(sep).map(str::trim) {
                match t {
                    "Equipment" => parts.push(RemoveSubtypes(vec![t.to_string()])),
                    "Snow" => parts.push(LoseSnow),
                    _ => match card_type(t) {
                        Some(ty)
                            if !replace && !matches!(ty, CardType::Instant | CardType::Sorcery) =>
                        {
                            ts.push(ty)
                        }
                        _ => {
                            self.block(format!("types:{remove} {}", shape(t)));
                            return None;
                        }
                    },
                }
            }
            if !ts.is_empty() {
                parts.push(RemoveTypes(ts));
            }
        }
        // CR 205.3d, 613.1d. An animation can supply Creature
        // itself, so test the resulting card types in layer four.
        match rd.get("AddAllCreatureTypes") {
            Some("True") if rd.rec.get("RemoveCreatureTypes").is_none() => {
                parts.push(AddAllCreatureTypes)
            }
            None => {}
            Some(_) => {
                self.block("types:AddAllCreatureTypes value or removal");
                return None;
            }
        }
        Some(parts)
    }

    /// CR 105.3, layer 5. A fixed set or additions to existing colors.
    pub(super) fn static_colors(
        &mut self,
        rd: &Rd<'a>,
        parts: &mut Vec<ContinuousEffect>,
    ) -> Option<()> {
        let (names, separator, add) = match (rd.get("SetColor"), rd.get("AddColor")) {
            (None, None) => return Some(()),
            (Some("Colorless"), None) if rd.rec.get("CharacteristicDefining").is_none() => {
                parts.push(ContinuousEffect::SetColors(Vec::new()));
                return Some(());
            }
            (Some(names), None) if names.contains('&') => (names, '&', false),
            (Some(names), None) => (names, ',', false),
            (None, Some(names)) => (names, '&', true),
            _ => {
                self.block("static:both setting and adding colors");
                return None;
            }
        };
        if names == "All" && !add {
            parts.push(ContinuousEffect::SetColors(Color::ALL.to_vec()));
            return Some(());
        }
        let mut colors = Vec::new();
        for c in names.split(separator).map(str::trim) {
            let Some(name) = color(c) else {
                self.block(format!("static:color {}", shape(c)));
                return None;
            };
            colors.push(name);
        }
        colors.sort();
        colors.dedup();
        parts.push(if add {
            ContinuousEffect::AddColors(colors)
        } else {
            ContinuousEffect::SetColors(colors)
        });
        Some(())
    }

    /// Types an effect adds ("is a creature in addition to its other types"): card types,
    /// basic land types and known subtypes. Handle supertypes separately.
    pub(super) fn added_types<'t>(
        &mut self,
        words: impl Iterator<Item = &'t str>,
    ) -> Option<ContinuousEffect> {
        let words: Vec<&str> = words.map(str::trim).collect();
        // "Is the chosen type in addition to its other types" (CR 607.2d, 205.3d).
        if words.contains(&"ChosenType") {
            if words.len() == 1 {
                return Some(ContinuousEffect::AddChosenType);
            }
            self.block("type added:ChosenType and others");
            return None;
        }
        let (mut card_types, mut subtypes, mut land_types) = (Vec::new(), Vec::new(), Vec::new());
        for word in words {
            if let Some(t) = card_type(word) {
                card_types.push(t);
                continue;
            }
            match word {
                "Plains" => land_types.push(BasicLandType::Plains),
                "Island" => land_types.push(BasicLandType::Island),
                "Swamp" => land_types.push(BasicLandType::Swamp),
                "Mountain" => land_types.push(BasicLandType::Mountain),
                "Forest" => land_types.push(BasicLandType::Forest),
                // D-1706. Additive layer-four effects use the rules
                // list. Only basic types grant mana abilities (CR 305.6).
                "AllNonBasicLandType" => subtypes.extend(
                    card_model::LAND_TYPES
                        .into_iter()
                        .filter(|name| BasicLandType::named(name).is_none())
                        .map(String::from),
                ),
                // "Every basic land type" (CR 205.3i).
                "AllBasicLandType" => land_types.extend(BasicLandType::ALL),
                w if self.known.subtypes.contains(w) => subtypes.push(w.to_string()),
                w => {
                    self.block(format!("type added:{}", shape(w)));
                    return None;
                }
            }
        }
        Some(ContinuousEffect::AddTypes {
            card_types,
            subtypes,
            land_types,
        })
    }

    /// D-119: one half of "has base power and toughness …" of an `Animate`: none, a number,
    /// or an amount counted as the effect begins (never negative).
    pub(super) fn base_pt_half(
        &mut self,
        text: Option<&str>,
        chain: &mut Chain,
    ) -> Option<Option<Box<Amount>>> {
        let Some(text) = text else {
            return Some(None);
        };
        if text.starts_with('-') {
            self.block("Animate:negative base power or toughness counted as it resolves");
            return None;
        }
        let amount = match text.parse::<u32>() {
            Ok(n) => Amount::Fixed(n),
            Err(_) => self.amount(text, chain)?,
        };
        if matches!(
            amount,
            Amount::OfTarget {
                what: Measure::Power | Measure::Toughness,
                ..
            }
        ) {
            self.block("Animate:signed targeted base");
            return None;
        }
        Some(Some(Box::new(amount)))
    }

    /// Forge PumpEffect: the ability's controller names one
    /// keyword for the entire set as the instruction is applied.
    pub(super) fn pump_choice(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let mut choices = Vec::new();
        for word in rd.get("KWChoice")?.split(',').map(str::trim) {
            let Some(k) = keyword(word) else {
                self.block(keyword_blocker(word));
                return None;
            };
            if choices.contains(&k) {
                self.block("Pump:duplicate keyword choice");
                return None;
            }
            choices.push(k);
        }
        if !(2..=255).contains(&choices.len()) {
            self.block("Pump:keyword choice count");
            return None;
        }
        let source_possible =
            !self.in_spell && !self.in_effect && self.from_zone == ActivationZone::Battlefield;
        let also_self = rd.rec.get("ThisDefinedAndTgts") == Some("Self");
        let mut one = None;
        let mut all = None;
        if rd.rec.get("ValidTgts").is_some() {
            let slot = self.target(rd, chain, false)?;
            if !matches!(
                chain.targets[slot as usize],
                TargetFilter::Creature | TargetFilter::Permanent(_)
            ) || !(chain.targets.len() == 1
                || (!also_self
                    && slot == 1
                    && matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::Player | TargetFilter::Opponent, _]
                    )))
                || (!chain.groups.is_empty() && !also_self)
            {
                self.block("Pump:keyword choice needs one permanent target");
                return None;
            }
            if also_self {
                if !(source_possible
                    && triggered
                    && matches!(&chain.targets[slot as usize],
                        TargetFilter::Permanent(v) if v.iter().all(|s|s.other)))
                {
                    self.block("Pump:keyword choice needs another permanent");
                    return None;
                }
                rd.get("ThisDefinedAndTgts");
            }
            one = Some(ObjRef::Target(slot));
        } else if triggered
            && !also_self
            && !self.in_delayed
            && !self.in_effect
            && chain.targets == [TargetFilter::Creature]
            && chain.groups.is_empty()
            && chain.target_moved.is_none()
            && rd.rec.get("Defined") == Some("Targeted")
        {
            rd.get("Defined");
            one = Some(ObjRef::Target(0));
        } else if let Some(f) = rd.rec.get("Defined").and_then(|s| s.strip_prefix("Valid ")) {
            rd.get("Defined");
            all = Some(self.selector(f)?);
        } else if source_possible && matches!(rd.rec.get("Defined"), None | Some("Self")) {
            rd.get("Defined");
            one = Some(ObjRef::This);
        } else {
            self.block("Pump:keyword choice recipient");
            return None;
        }
        let options = choices
            .into_iter()
            .map(|k| {
                let effects = vec![ContinuousEffect::AddKeywords(vec![k])];
                let apply = |what| Effect::Apply {
                    what,
                    effects: effects.clone(),
                    until_end_of_turn: true,
                };
                match one {
                    Some(what) if also_self => {
                        Effect::Together(vec![apply(ObjRef::This), apply(what)])
                    }
                    Some(what) => apply(what),
                    None => Effect::ApplyAll {
                        affected: all.clone().expect("checked selector"),
                        effects,
                        until_end_of_turn: true,
                    },
                }
            })
            .collect();
        Some(Effect::ChooseOne {
            who: PlayerRef::You,
            options,
        })
    }

    /// CR 702.1c. Restrict this to a one-time grant lasting
    /// through the turn. Static grants need layer dependencies.
    pub(super) fn share_keywords(&mut self, rd: &Rd<'a>, api: &str) -> Option<Effect> {
        let self_only = api == "Pump";
        if rd.get("SharedRestrictions") != Some("Creature.YouCtrl")
            || (self_only && rd.get("Defined") != Some("Self"))
            || (!self_only && rd.get("ValidCards") != Some("Creature.YouCtrl"))
        {
            self.block("shared keywords:unsupported source or recipient");
            return None;
        }
        let from_graveyard = match rd.get("SharedKeywordsZone") {
            Some("Battlefield") => false,
            Some("Graveyard") => true,
            _ => {
                self.block("shared keywords:unsupported source zone");
                return None;
            }
        };
        let Some(words) = rd.get("KW") else {
            self.block("shared keywords:missing list");
            return None;
        };
        Some(Effect::ShareKeywords {
            from_graveyard,
            self_only,
            listed: self.shared_keyword_list(words)?,
        })
    }

    pub(super) fn shared_keyword_list(
        &mut self,
        words: &str,
    ) -> Option<Vec<card_model::SharedKeyword>> {
        use card_model::SharedKeyword as K;
        let mut listed = Vec::new();
        for word in words.split('&').map(str::trim) {
            let entry = match word {
                "Hexproof" => K::Hexproof,
                "Landwalk" => K::Landwalk,
                "Protection" => K::Protection,
                "Deathtouch" | "Double Strike" | "Fear" | "First Strike" | "Flying" | "Haste"
                | "Indestructible" | "Lifelink" | "Menace" | "Reach" | "Shroud" | "Skulk"
                | "Trample" | "Vigilance" => K::Exact(keyword(word)?),
                _ => {
                    self.block(format!("shared keywords:{}", shape(word)));
                    return None;
                }
            };
            if !listed.contains(&entry) {
                listed.push(entry);
            }
        }
        Some(listed)
    }

    /// CR 603.7b,e. The original source is part of every delayed
    /// trigger. It need not also be a surviving remembered object.
    pub(super) fn death_modifier_excluding_source(
        &mut self,
        trigger: &'a Record,
        apply: &'a Record,
    ) -> Option<Effect> {
        require_fields(
            trigger,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Graveyard"),
                ("ValidCard", "Creature"),
                ("Execute", trigger.get("Execute")?),
            ],
        )?;
        let (power, toughness) = (apply.get("NumAtt")?, apply.get("NumDef")?);
        require_fields(
            apply,
            &[
                ("DB", "PumpAll"),
                ("NumAtt", power),
                ("NumDef", toughness),
                ("ValidCards", "Creature.!IsRemembered"),
            ],
        )?;
        let (power, toughness) = (power.parse().ok()?, toughness.parse().ok()?);
        if (power, toughness) == (0, 0) {
            return None;
        }
        let ability = u16::try_from(self.granted.len()).ok()?;
        let creatures = self.selector("Creature")?;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::Dies(ObjFilter::Matching(creatures.clone())),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::ApplyAll {
                    affected: Selector {
                        other: true,
                        ..creatures
                    },
                    effects: vec![ContinuousEffect::ModifyPT(power, toughness)],
                    until_end_of_turn: true,
                },
            }),
        });
        Some(Effect::DelayedTrigger {
            ability,
            window: DelayWindow::ThisTurn,
            player: None,
            amount: None,
            objects: None,
            one: false,
            every_time: true,
        })
    }

    /// CR 509.1a. A static permission or a resolving effect can
    /// raise the default capacity. Count each grant separately.
    pub(super) fn additional_blocks(&mut self, rd: &Rd<'a>, rules: &mut Vec<Hidden>) -> Option<()> {
        let additional = match (rd.get("CanBlockAmount"), rd.get("CanBlockAny")) {
            (None, None) => return Some(()),
            (None, Some("True")) => None,
            (Some(n), None) if n.parse::<u32>().is_ok_and(|v| v > 0) => Some(n.parse().ok()?),
            _ => {
                self.block("combat:unsupported additional blocks");
                return None;
            }
        };
        rules.push(Hidden::Combat(Box::new(CombatRule::AdditionalBlocks(
            additional,
        ))));
        Some(())
    }

    /// `NumAtt$` / `NumDef$` / `KW$` of Pump and PumpAll:
    /// what changes about the creatures, and the rules that hold for them meanwhile
    /// ("can't block this turn").
    pub(super) fn pump_effects(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<(Vec<ContinuousEffect>, Vec<Hidden>)> {
        let int =
            |t: Option<&str>| t.map_or(Some(0), |t| t.trim_start_matches('+').parse::<i32>().ok());
        let (att, def) = (rd.get("NumAtt"), rd.get("NumDef"));
        let mut effects = Vec::new();
        // "Double its power (and toughness)": `NumAtt$ Double` / `NumDef$ Double` (Forge
        // `PumpEffect`: the target's net power as it is applied; CR 701.10b). The other half
        // is nothing or doubled too (D-105).
        let doubled = |t: Option<&str>| t == Some("Double");
        if att == Some("Triple") || def == Some("Triple") {
            if !matches!(rd.rec.head(), Some((_, "Pump")))
                || !matches!(att, None | Some("Triple"))
                || !matches!(def, None | Some("Triple"))
            {
                self.block("Pump:Triple with another amount or scope");
                return None;
            }
            effects.push(ContinuousEffect::TriplePT {
                power: att.is_some(),
                toughness: def.is_some(),
            });
        } else if doubled(att) || doubled(def) {
            if !(doubled(att) || att.is_none()) || !(doubled(def) || def.is_none()) {
                self.block("Pump:Double with another amount");
                return None;
            }
            effects.push(ContinuousEffect::DoublePT {
                power: doubled(att),
                toughness: doubled(def),
            });
        } else {
            match (int(att), int(def)) {
                (Some(p), Some(t)) => {
                    if (p, t) != (0, 0) {
                        effects.push(ContinuousEffect::ModifyPT(p, t));
                    }
                }
                // "+X/+X", "-X/-0": worked out as the effect resolves.
                _ => {
                    let mut part = |text: Option<&str>| -> Option<Signed> {
                        let text = text.unwrap_or("0");
                        let negative = text.starts_with('-');
                        let amount = self.amount(text.trim_start_matches(['+', '-']), chain)?;
                        Some(Signed { negative, amount })
                    };
                    // D-1518. One +Y/+Y modifier uses one quantity,
                    // including when an earlier instruction already bound X.
                    // Keep the separate-instruction binding guard intact.
                    let power = part(att);
                    let toughness = if att == def { power.clone() } else { part(def) };
                    effects.push(ContinuousEffect::ModifyPTBy {
                        power: Box::new(power?),
                        toughness: Box::new(toughness?),
                    });
                }
            }
        }
        let mut rules = Vec::new();
        if matches!(rd.rec.head(), Some((_, "Pump"))) && rd.rec.get("Duration").is_none() {
            self.additional_blocks(rd, &mut rules)?;
        }
        if let Some(kw) = rd.get("KW") {
            let mut ks = Vec::new();
            for k in kw.split('&').map(str::trim) {
                // CR 613.4d. Forge carries this instruction as a
                // hidden keyword. It acts in 7d, after counters and
                // modifications, and grants no ability in layer six.
                if k == "HIDDEN CARDNAME's power and toughness are switched" {
                    effects.push(ContinuousEffect::SwitchPT);
                    continue;
                }
                if let Some(a) = self.granted_keyword(k) {
                    effects.push(ContinuousEffect::GrantAbilities(vec![
                        self.granted.len() as u16
                    ]));
                    self.granted.push(a);
                    continue;
                }
                match (keywords(k), hidden_rules(k)) {
                    (Some(k), _) => ks.extend(k),
                    (None, Some(hidden)) => rules.extend(hidden),
                    (None, None) => {
                        self.block(keyword_blocker(k));
                        return None;
                    }
                }
            }
            if !ks.is_empty() {
                effects.push(ContinuousEffect::AddKeywords(ks));
            }
        }
        if effects.is_empty() && rules.is_empty() {
            self.block("Pump:nothing");
            return None;
        }
        Some((effects, rules))
    }

    /// What `Gains$` of a `Protection` / `ProtectionAll` gives (Forge `ProtectEffect`): a list
    /// of qualities (a color, `colorless`, a card type), the color chosen for the source
    /// (`ChosenColor`), or `Choice` with `Choices$ AnyColor` — "the color of your choice",
    /// chosen as it resolves (`true`). Forge doesn't keep that choice on the card, and the
    /// engine keeps it only for the resolution: so nothing after it in the chain may read a
    /// chosen color (it would read this one, not the card's).
    pub(super) fn protection_gains(&mut self, rd: &Rd<'a>) -> Option<(bool, Vec<Keyword>)> {
        let gains = rd.get("Gains").unwrap_or_default();
        if gains == "Choice" {
            if rd.get("Choices") != Some("AnyColor") {
                self.block(format!(
                    "Protection:a choice of {}",
                    rd.rec.get("Choices").unwrap_or("?")
                ));
                return None;
            }
            if self.later_link_mentions(rd.rec, "Chosen") {
                self.block("Protection:a choice before a chosen color");
                return None;
            }
            return Some((true, vec![Keyword::Protection(Quality::ChosenColor)]));
        }
        if gains == "ChosenColor" {
            return Some((false, vec![Keyword::Protection(Quality::ChosenColor)]));
        }
        let mut out = Vec::new();
        for g in gains.split(',').map(str::trim) {
            // Forge: a card type is `Protection:<type>`, anything else `Protection from <it>`.
            let k = match card_type(g) {
                Some(t) => vec![Keyword::Protection(Quality::CardType(t))],
                None => match protection(&format!("Protection from {g}")) {
                    Some(qs) => qs.into_iter().map(Keyword::Protection).collect(),
                    None => {
                        self.block(format!("Protection:gains {}", shape(g)));
                        return None;
                    }
                },
            };
            out.extend(k);
        }
        if out.is_empty() {
            self.block("Protection:gains nothing");
            return None;
        }
        Some((false, out))
    }
}
