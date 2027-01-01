//! Read state changes, control, animation, protection and boosts to permanents.

use super::super::{Chain, Given, Hidden, Rd, Tx, color, keyword_blocker, keywords, shape};
use card_model::{
    AbilityDef, Affected, CardDest, CardType, ChoiceOf, Color, CombatRule, ContinuousEffect,
    Effect, Keyword, ObjRef, PlayerRule, Quality, ReplaceWith, Replaces, Selector, TargetFilter,
    Who,
};

impl<'a> Tx<'a> {
    pub(super) fn turn_face_up(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        Some(if let Some(choices) = rd.get("Choices") {
            let what = self.selector(choices)?;
            if what.face_down != Some(true) || what.controller != Who::You {
                self.block("SetState:unsupported choice for turning face up");
                return None;
            }
            rd.get("ChoiceTitle");
            let optional = match rd.get("Optional") {
                Some("True") => true,
                None => false,
                Some(_) => {
                    self.block("SetState:Optional");
                    return None;
                }
            };
            Effect::ChooseTurnUp { what, optional }
        } else {
            let what = self.permanent_ref(rd, chain, triggered)?;
            let reveal_creature = match (
                rd.get("RevealFirst"),
                rd.get("ValidNewFace"),
                rd.get("Optional"),
            ) {
                (None, None, None) => false,
                (Some("True"), Some("Creature"), Some("True"))
                    if matches!(what, ObjRef::Target(_)) =>
                {
                    true
                }
                _ => {
                    self.block("SetState:unsupported reveal or turn-up condition");
                    return None;
                }
            };
            Effect::TurnFaceUp {
                what,
                reveal_creature,
            }
        })
    }

    pub(super) fn transform_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        if rd.get("Mode") != Some("Transform") {
            self.block(format!(
                "SetState:mode {}",
                rd.rec.get("Mode").unwrap_or("none")
            ));
            return None;
        }
        Some(
            match (
                rd.rec.get("ValidTgts"),
                rd.rec.get("Defined"),
                rd.rec.get("Choices"),
            ) {
                (Some(_), None, None) => {
                    let slot = self.target(rd, chain, false)?;
                    let filter = &chain.targets[slot as usize];
                    if !filter.allows_permanents()
                        || filter.allows_players()
                        || chain.fresh_group.is_some_and(|(_, n)| n > 1)
                    {
                        self.block("SetState:not a single permanent");
                        return None;
                    }
                    Effect::Transform {
                        what: ObjRef::Target(slot),
                    }
                }
                // D-1194. A bare creature type on a permanent
                // also matches kindred noncreatures (CR 308.2).
                (None, Some(s), None)
                    if let Some(filter) = s.strip_prefix("Valid ")
                        && (filter == "Incubator.token+YouCtrl"
                            || filter
                                .strip_prefix("Permanent.")
                                .is_some_and(card_model::is_creature_type)) =>
                {
                    rd.get("Defined");
                    Effect::TransformMatching {
                        what: self.permanent_selector(filter)?,
                        choose_one: false,
                    }
                }
                (None, None, Some(filter))
                    if rd.rec.get("Mandatory").is_none()
                        && rd.get("MinAmount") == Some("0")
                        && let Some(amount) = rd.get("Amount")
                        && let Some(pair) = filter.strip_suffix("+YouCtrl+CanTransform")
                        && let Some(mut what) = Self::paired_subtypes(pair)
                        && self
                            .svar(amount)
                            .and_then(|s| s.strip_prefix("Count$Valid "))
                            == Some(filter) =>
                {
                    rd.get("Choices");
                    rd.get("ChoiceTitle");
                    what.controller = Who::You;
                    let phrase = card_model::describe::transform_any_text(&what);
                    if !self.oracle_says(&format!("{}.", phrase.to_lowercase())) {
                        self.block("SetState:unconfirmed transform group");
                        return None;
                    }
                    Effect::TransformAny(what)
                }
                (None, None, Some(filter))
                    if rd.get("Mandatory") == Some("True")
                        && filter == "Incubator.token+YouCtrl" =>
                {
                    rd.get("Choices");
                    rd.get("ChoiceTitle");
                    Effect::TransformMatching {
                        what: self.permanent_selector(filter)?,
                        choose_one: true,
                    }
                }
                (None, None | Some("Self"), None) => {
                    let transform = Effect::Transform {
                        what: self.object(rd, chain, triggered)?,
                    };
                    match rd.get("Optional") {
                        None => transform,
                        Some("True")
                            if triggered
                                && self.in_trigger
                                && !self.in_delayed
                                && !self.in_effect
                                && !self.optional_trigger
                                && self.granting == 0
                                && chain.targets.is_empty()
                                && rd.rec.get("Defined") == Some("Self")
                                && rd.rec.get("SubAbility").is_none() =>
                        {
                            Effect::May(Box::new(transform))
                        }
                        _ => {
                            self.block("SetState:unsupported optional transformation");
                            return None;
                        }
                    }
                }
                _ => {
                    self.block("SetState:transform subject");
                    return None;
                }
            },
        )
    }

    pub(super) fn gain_control(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        for k in [
            "Choices",
            "Optional",
            "RememberControlled",
            "ForgetControlled",
            "StaticCommandCheckSVar",
        ] {
            if rd.rec.get(k).is_some() {
                self.block(format!("param:GainControl.{k}"));
                return None;
            }
        }
        if !matches!(rd.get("NewController"), None | Some("You")) {
            self.block(format!(
                "GainControl:NewController {}",
                shape(rd.get("NewController").unwrap_or("?"))
            ));
            return None;
        }
        use card_model::EffectBoundary;
        let (until_end_of_turn, boundary) = match rd.get("LoseControl") {
            None => (false, None),
            Some("EOT") => (true, None),
            // D-1187. The source can change controllers without
            // ending this duration. Confirm the distinction in
            // the presence-only wording of the ability.
            Some("LeavesPlay")
                if self.permanent()
                    && !self.in_spell
                    && !self.in_delayed
                    && !self.in_effect
                    && self.oracle_says("remains on the battlefield")
                    && rd.rec.get("ValidTgts").is_some()
                    && ["Defined", "AllValid", "AddKWs", "Untap", "SubAbility"]
                        .iter()
                        .all(|key| rd.rec.get(key).is_none()) =>
            {
                (false, Some(EffectBoundary::WhileSourceOnBattlefield))
            }
            // D-582. A control effect on one object. Durations of
            // additional keywords need separate interpretation.
            Some(until @ ("UntilTheEndOfYourNextTurn" | "LeavesPlay,LoseControl"))
                if ["AllValid", "AddKWs", "Untap"]
                    .iter()
                    .all(|key| rd.rec.get(key).is_none()) =>
            {
                // D-712. Forge checks both conditions before
                // starting the effect and throughout its duration.
                let boundary = if until == "LeavesPlay,LoseControl" {
                    EffectBoundary::WhileYouControlSource
                } else {
                    EffectBoundary::EndOfYourNextTurn
                };
                (false, Some(boundary))
            }
            Some(other) => {
                self.block(format!("GainControl:LoseControl {other}"));
                return None;
            }
        };
        let mut grants = Vec::new();
        let keywords = match rd.get("AddKWs") {
            None => Vec::new(),
            Some(ks) => {
                let mut out = Vec::new();
                for k in ks.split('&').map(str::trim) {
                    match keywords(k) {
                        Some(k) => out.extend(k),
                        None if (k == "Myriad" || k.starts_with("Annihilator:"))
                            && rd.rec.get("AllValid").is_none() =>
                        {
                            let Some(ability) = self.granted_keyword(k) else {
                                self.block(format!("GainControl:keyword {k}"));
                                return None;
                            };
                            grants.push(self.granted.len() as u16);
                            self.granted.push(ability);
                        }
                        None => {
                            self.block(format!("GainControl:keyword {k}"));
                            return None;
                        }
                    }
                }
                out
            }
        };
        let untap = rd.get("Untap").is_some();
        let mut parts = Vec::new();
        if rd.rec.get("AllValid") == Some("Creature.TargetedPlayerCtrl")
            && rd.rec.get("ValidTgts") == Some("Player")
            && !untap
            && rd.rec.get("Untap").is_none()
            && !until_end_of_turn
            && boundary.is_none()
            && keywords.is_empty()
            && grants.is_empty()
            && rd.rec.get("TargetMin").is_none()
            && rd.rec.get("TargetMax").is_none()
        {
            rd.get("AllValid");
            let slot = self.target(rd, chain, false)?;
            parts.push(Effect::GainTargetPlayersCreatures(slot));
        } else if let Some(all) = rd.get("AllValid") {
            // D-213. Event-relative groups still stand alone.
            let affected = if !untap
                && keywords.is_empty()
                && let Some(s) = self.battlefield_relation(all)?
            {
                s
            } else {
                self.selector(all)?
            };
            let gain = Effect::ApplyAll {
                affected: affected.clone(),
                effects: vec![ContinuousEffect::GainControl],
                until_end_of_turn,
            };
            if keywords.is_empty() {
                parts.push(gain);
                if untap {
                    // D-1370. The standalone subtype form repeats
                    // "all [subtype]s" after the control change.
                    if until_end_of_turn
                        || affected
                            != (Selector {
                                subtypes: vec![all.into()],
                                ..Selector::default()
                            })
                    {
                        self.block("GainControl:unclear untap group");
                        return None;
                    }
                    parts.push(Effect::UntapAll(affected));
                }
            } else {
                // CR 608.2c, 611.2c. Both instructions refer to
                // the same set even after a change of control.
                if self.memory || chain.noted_at.is_some() {
                    self.block("GainControl:overlapping groups");
                    return None;
                }
                parts.push(Effect::Note(Box::new(gain)));
                if untap {
                    parts.push(Effect::Untap {
                        what: ObjRef::Noted,
                    });
                }
                parts.push(Effect::Apply {
                    what: ObjRef::Noted,
                    effects: vec![ContinuousEffect::AddKeywords(keywords)],
                    until_end_of_turn: true,
                });
            }
        } else {
            let what = match self.target(rd, chain, false) {
                Some(i) => Some(ObjRef::Target(i)),
                None => self.object(rd, chain, triggered),
            }?;
            let effects = vec![ContinuousEffect::GainControl];
            parts.push(if let Some(until) = boundary {
                Effect::ApplyUntil {
                    what,
                    effects,
                    until,
                }
            } else {
                Effect::Apply {
                    what,
                    effects,
                    until_end_of_turn,
                }
            });
            if untap {
                parts.push(Effect::Untap { what });
            }
            let mut effects = Vec::new();
            if !keywords.is_empty() {
                effects.push(ContinuousEffect::AddKeywords(keywords));
            }
            if !grants.is_empty() {
                effects.push(ContinuousEffect::GrantAbilities(grants));
            }
            if !effects.is_empty() {
                parts.push(Effect::Apply {
                    what,
                    effects,
                    until_end_of_turn: true,
                });
            }
        }
        Some(if parts.len() == 1 {
            parts.remove(0)
        } else {
            Effect::Seq(parts)
        })
    }

    pub(super) fn animate_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        kind: &str,
        api: &str,
        root: bool,
    ) -> Option<Effect> {
        let mut effects = self.type_changes(rd, false)?;
        let equipment = effects.iter().any(ContinuousEffect::makes_equipment);
        if api == "Animate"
            && let Some(name) = rd.get("Name")
        {
            if name.is_empty()
                || name == "ChosenName"
                || name.contains("CARDNAME")
                || name.chars().any(|c| c.is_control() || c == '$')
            {
                self.block("Animate:unsupported name change");
                return None;
            }
            effects.insert(0, ContinuousEffect::SetName(name.to_string()));
        }
        // CR 105.3, 613.1e. Some Forge scripts omit
        // OverwriteColors even though Oracle sets a color.
        // Retaining a type does not retain an old color.
        if let Some(colors) = rd.get("Colors") {
            let overwrite = match rd.get("OverwriteColors") {
                Some("True") => true,
                None if colors == "All" => true,
                None if colors != "Colorless"
                    && ["its", "their"].iter().any(|who| {
                        ["colors", "types and colors"].iter().any(|which| {
                            self.oracle_says(&format!("in addition to {who} other {which}"))
                        })
                    }) =>
                {
                    false
                }
                None => {
                    self.block("Animate:unconfirmed added colors");
                    return None;
                }
                _ => {
                    self.block("Animate:invalid OverwriteColors");
                    return None;
                }
            };
            let cs = match colors {
                "All" => Color::ALL.to_vec(),
                "Colorless" => Vec::new(),
                _ => {
                    let mut cs = Vec::new();
                    for name in colors.split(',').map(str::trim) {
                        let Some(c) = color(name) else {
                            self.block(format!("Animate:color {}", shape(name)));
                            return None;
                        };
                        cs.push(c);
                    }
                    cs.sort();
                    cs.dedup();
                    cs
                }
            };
            effects.push(if overwrite {
                ContinuousEffect::SetColors(cs)
            } else {
                ContinuousEffect::AddColors(cs)
            });
        }
        // Layer 6. Remove a list of keywords from the
        // objects selected as this instruction resolves.
        if let Some(list) = rd.get("RemoveKeywords") {
            if rd.rec.get("RemoveAllAbilities").is_some() || rd.rec.get("Keywords").is_some() {
                self.block("Animate:ambiguous keyword changes");
                return None;
            }
            if rd.rec.get("CantHaveKeyword").is_none()
                && list
                    .split('&')
                    .any(|k| matches!(k.trim(), "Ward" | "Protection"))
            {
                let mut lose = Vec::new();
                for k in list.split('&').map(str::trim) {
                    match k {
                        "Protection" => effects.push(ContinuousEffect::LoseProtection),
                        "Ward" => effects.push(ContinuousEffect::LoseWard),
                        _ => {
                            let Some(ks) = keywords(k) else {
                                self.block(keyword_blocker(k));
                                return None;
                            };
                            lose.extend(ks);
                        }
                    }
                }
                if !lose.is_empty() {
                    effects.push(ContinuousEffect::LoseKeywords(lose));
                }
            } else {
                effects.push(self.keyword_loss(rd, list)?);
            }
        }
        if let Some(remove) = rd.get("RemoveAllAbilities") {
            if remove != "True" {
                self.block("Animate:invalid RemoveAllAbilities");
                return None;
            }
            effects.push(ContinuousEffect::LoseAllAbilities);
        }
        let mut given = Vec::new();
        if let Some(kw) = rd.get("Keywords") {
            let mut ks = Vec::new();
            for k in kw.split('&').map(str::trim) {
                if k.starts_with("Ward:") || (equipment && k.starts_with("Equip:")) {
                    let ability = self.granted_keyword(k)?;
                    given.push(self.granted.len() as u16);
                    self.granted.push(ability);
                    continue;
                }
                match keywords(k) {
                    Some(k) => ks.extend(k),
                    None => {
                        self.block(keyword_blocker(k));
                        return None;
                    }
                }
            }
            if !ks.is_empty() {
                effects.push(ContinuousEffect::AddKeywords(ks));
            }
        }
        // D-1096. An Equipment granting itself a trigger
        // keeps the reference to its own current host.
        let trigger = if api == "Animate"
            && self.equipment
            && self.granting == 0
            && !self.in_effect
            && rd.rec.get("Defined") == Some("Self")
            && rd.rec.get("ValidTgts").is_none()
        {
            Given::EquipmentTrigger
        } else {
            Given::Triggered
        };
        // "… and gains \"[ability]\"".
        for (key, kind) in [
            ("Abilities", Given::Activated),
            ("Triggers", trigger),
            ("staticAbilities", Given::AnimatedStatic { equipment }),
            ("Replacements", Given::Replacement),
        ] {
            if let Some(names) = rd.get(key) {
                given.extend(self.grant(kind, names, ',')?);
            }
        }
        if !given.is_empty() {
            effects.push(ContinuousEffect::GrantAbilities(given));
        }
        // D-558. The animation's base can use the mana
        // value of the permanent selected by this link.
        let slot = if api == "Animate" {
            let slot = self.target(rd, chain, false);
            // CR 508.3e, 608.2b. One player from the attack
            // declaration supplies this trigger's sole target.
            if triggered
                && self.trig.direct_attack.is_some()
                && !self.in_delayed
                && !self.in_effect
                && rd.rec.get("TargetsWithDefinedController") == Some("TriggeredAttackedTarget")
                && slot == Some(0)
                && chain.targets == [TargetFilter::Creature]
                && chain.groups.is_empty()
            {
                rd.get("TargetsWithDefinedController");
                chain.targets[0] = TargetFilter::AttackedPlayersCreature;
            }
            slot
        } else {
            None
        };
        // Layer 7b (CR 613.4b): base power and toughness. Two numbers are `SetPT`;
        // otherwise (D-119) `SetBasePT`, whose amounts are counted as the effect
        // begins and then stay fixed (CR 608.2h; Forge's `AnimateEffect` computes them
        // once), and which may set only one of the two ("has base power 3").
        let (power, toughness) = (rd.get("Power"), rd.get("Toughness"));
        match (
            power.map(|t| t.parse::<i32>()),
            toughness.map(|t| t.parse::<i32>()),
        ) {
            (None, None) => {}
            (Some(Ok(p)), Some(Ok(t))) => effects.push(ContinuousEffect::SetPT(p, t)),
            // CR 107.1b. These two quantities can be negative.
            // Keep the pair intact through resolution.
            (Some(Err(_)), Some(Err(_)))
                if power
                    .and_then(|n| self.face.svars.get(n))
                    .map(String::as_str)
                    == Some("Count$CardPower")
                    && toughness
                        .and_then(|n| self.face.svars.get(n))
                        .map(String::as_str)
                        == Some("Count$CardToughness") =>
            {
                let p = self.expr(power?)?;
                let t = self.expr(toughness?)?;
                effects.push(ContinuousEffect::SetBasePT {
                    power: Some(Box::new(p)),
                    toughness: Some(Box::new(t)),
                });
            }
            _ => {
                let p = self.base_pt_half(power, chain);
                let t = self.base_pt_half(toughness, chain);
                effects.push(ContinuousEffect::SetBasePT {
                    power: p?,
                    toughness: t?,
                });
            }
        }
        if effects.is_empty() {
            self.block("Animate:nothing");
            return None;
        }
        let while_controlled = rd.rec.get("Duration") == Some("AsLongAsControl");
        let while_source = rd.rec.get("Duration") == Some("AsLongAsInPlay");
        let next_turn = rd.rec.get("Duration") == Some("UntilYourNextTurn");
        let until_end_of_turn = match rd.get("Duration") {
            None | Some("UntilEndOfTurn") => true,
            Some("Permanent") => false,
            // CR 611.2a,c. Only supported permanent references
            // and sets without a player target use this boundary.
            Some("UntilYourNextTurn")
                if rd.rec.get("LeaveBattlefield").is_none()
                    && match api {
                        "Animate" => {
                            slot.is_some()
                                || rd.filtered_target.is_some()
                                || matches!(rd.rec.get("Defined"), Some("Self" | "Targeted"))
                        }
                        "AnimateAll" => rd.rec.get("ValidTgts").is_none(),
                        _ => false,
                    } =>
            {
                false
            }
            // CR 205.1b. A [creature type] artifact creature
            // loses its other creature types, including on kindred
            // noncreatures. Other types and subtypes remain.
            Some("AsLongAsControl")
                if api == "Animate"
                    && triggered
                    && self.permanent()
                    && !self.in_delayed
                    && !self.in_effect
                    && slot == Some(0)
                    && matches!(
                        chain.groups.last().and_then(|g| g.variable),
                        Some(card_model::VariableTargets::PerOpponent { required: false })
                    )
                    && rd.rec.get("SubAbility").is_none()
                    && rd.rec.get("LeaveBattlefield").is_none()
                    && let [
                        ContinuousEffect::LoseCreatureTypes,
                        ContinuousEffect::AddTypes {
                            card_types,
                            subtypes,
                            land_types,
                        },
                        ContinuousEffect::AddKeywords(_),
                        ContinuousEffect::SetPT(_, _),
                    ] = effects.as_slice()
                    && card_types.len() == 2
                    && card_types.contains(&CardType::Artifact)
                    && card_types.contains(&CardType::Creature)
                    && land_types.is_empty()
                    && let [ty] = subtypes.as_slice()
                    && card_model::is_creature_type(ty) =>
            {
                false
            }
            Some("AsLongAsInPlay")
                if api == "Animate"
                    && triggered
                    && self.permanent()
                    && !self.in_delayed
                    && slot == Some(0)
                    && matches!(
                        chain.groups.last().and_then(|g| g.variable),
                        Some(card_model::VariableTargets::PerPlayer)
                    )
                    && rd.rec.get("SubAbility").is_none()
                    && effects.iter().all(|e| {
                        matches!(
                            e,
                            ContinuousEffect::SetTypes { .. }
                                | ContinuousEffect::LoseAllAbilities
                                | ContinuousEffect::GrantAbilities(_)
                        )
                    }) =>
            {
                false
            }
            Some(other) => {
                self.block(format!("Animate:duration {other}"));
                return None;
            }
        };
        Some(
            if api == "Animate"
                && triggered
                && self.trig.spell
                && slot.is_none()
                && rd.rec.get("Defined") == Some("TriggeredCardLKICopy")
                && !while_source
                && (matches!(effects.as_slice(),[ContinuousEffect::AddKeywords(list)]
                    if list.as_slice()==[Keyword::Haste])
                    || matches!(effects.as_slice(),[ContinuousEffect::GrantAbilities(list)]
                    if list.len()==1 && rd.rec.get("Triggers").is_some()))
            {
                // CR 400.7a. Follow the spell only for a grant
                // of abilities, never for an animation of the card.
                rd.get("Defined");
                Effect::Apply {
                    what: ObjRef::Triggering,
                    effects,
                    until_end_of_turn,
                }
            } else if api == "AnimateAll" {
                let sel = self.valid_cards(rd, api)?;
                if next_turn {
                    Effect::ApplyAllUntil {
                        affected: sel,
                        effects,
                        until: card_model::EffectBoundary::YourNextTurn,
                    }
                } else {
                    self.apply_to_all(rd, chain, sel, effects, until_end_of_turn)?
                }
            } else {
                let what = match slot {
                    Some(i) => Some(ObjRef::Target(i)),
                    None => self.object(rd, chain, triggered),
                };
                let what = what?;
                // D-1064. A recommendation to block a creature
                // gaining a trigger is not a combat requirement.
                if api == "Animate"
                    && what == ObjRef::This
                    && self.permanent()
                    && rd.rec.get("Duration") == Some("Permanent")
                    && rd.rec.get("Triggers").is_some()
                    && matches!(effects.as_slice(), [ContinuousEffect::GrantAbilities(_)])
                    && let Some(var) = rd.get("sVars")
                    && self.svar(var) != Some("SVar:MustBeBlocked:True")
                {
                    self.block("Animate:unsupported trigger SVar");
                    return None;
                }
                let change = if while_source || next_turn || while_controlled {
                    Effect::ApplyUntil {
                        what,
                        effects,
                        until: if next_turn {
                            card_model::EffectBoundary::YourNextTurn
                        } else if while_controlled {
                            card_model::EffectBoundary::WhileYouControlSource
                        } else {
                            card_model::EffectBoundary::WhileSourceOnBattlefield
                        },
                    }
                } else {
                    Effect::Apply {
                        what,
                        effects,
                        until_end_of_turn,
                    }
                };
                if let Some(dest) = rd.get("LeaveBattlefield") {
                    // CR 400.7j, 614.1a. This replacement is
                    // created by the resolving ability, not
                    // granted to the returned permanent.
                    if dest != "Exile"
                        || until_end_of_turn
                        || what != ObjRef::Noted
                        || !chain.groups.is_empty()
                        || !matches!(chain.effects.last(),Some(Effect::Note(moved))
                        if matches!(&**moved,Effect::ReturnToBattlefield { what: ObjRef::Target(_) }
                            | Effect::PutInto {what:ObjRef::Target(_),to:CardDest::Battlefield {..},..}))
                    {
                        self.block("Animate:LeaveBattlefield needs a single returned target");
                        return None;
                    }
                    // Forge AiAttackController reads this SVar
                    // to recommend attacks. A rules requirement
                    // would need a separate static ability.
                    if let Some(var) = rd.get("sVars")
                        && self.svar(var) != Some("SVar:MustAttack:True")
                    {
                        self.block("Animate:unsupported SVar");
                        return None;
                    }
                    let index = self.granted.len() as u16;
                    self.granted.push(AbilityDef::Replacement {
                        replaces: Replaces::RememberedLeaves,
                        with: ReplaceWith::Exile,
                    });
                    Effect::Seq(vec![
                        change,
                        Effect::Lasting {
                            abilities: vec![index],
                            about: Some(what),
                            until_end_of_turn: false,
                            while_source: false,
                            until_your_next_turn: false,
                            until_your_turn_begins: false,
                            until_your_next_end_step: false,
                        },
                    ])
                } else if api == "Animate"
                    && (what == ObjRef::This
                    // D-2019. One choice on resolution affects only
                    // the attacker responsible for this trigger.
                    || (kind=="DB" && root && triggered && what==ObjRef::Triggering
                        && rd.rec.get("Defined")==Some("TriggeredAttackerLKICopy")
                        && !self.in_delayed && !self.in_effect
                        && slot.is_none() && chain.targets.is_empty() && until_end_of_turn)
                    // D-1851. The preceding untap is mandatory.
                    // Decide only the animation on resolution.
                    || (kind=="DB" && !root && what==ObjRef::Target(0)
                        && slot.is_none() && rd.rec.get("Defined")==Some("Targeted")
                        && until_end_of_turn && chain.groups.is_empty()
                        && chain.targets.len()==1
                        && matches!(chain.effects.as_slice(),[Effect::Untap{what:ObjRef::Target(0)}])))
                    && self.permanent()
                    && rd.rec.get("SubAbility").is_none()
                    && rd.rec.get("Optional") == Some("True")
                {
                    rd.get("Optional");
                    rd.get("OptionQuestion");
                    Effect::May(Box::new(change))
                } else {
                    change
                }
            },
        )
    }

    pub(super) fn protection_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        api: &str,
    ) -> Option<Effect> {
        let (choose, keywords) = self.protection_gains(rd)?;
        let until_end_of_turn = match rd.get("Duration") {
            None => true,
            Some("Permanent") => false,
            Some(other) => {
                self.block(format!("{api}:duration {other}"));
                return None;
            }
        };
        let effects = vec![ContinuousEffect::AddKeywords(keywords.clone())];
        let mut parts = Vec::new();
        if choose {
            parts.push(Effect::Choose(ChoiceOf::Color));
        }
        if api == "ProtectionAll" {
            if rd.rec.get("ValidCards").is_some() {
                parts.push(Effect::ApplyAll {
                    affected: self.valid_cards(rd, api)?,
                    effects,
                    until_end_of_turn,
                });
            }
            match rd.get("ValidPlayers") {
                None => {}
                // CR 702.16b, 702.16e: "you gain protection from …" — a rule about the
                // player for the turn (CR 611.2c, 613.10).
                Some("You") if !choose && until_end_of_turn => {
                    let rules: Vec<AbilityDef> = keywords
                        .iter()
                        .filter_map(|k| match k {
                            Keyword::Protection(q) => Some(AbilityDef::PlayerRule {
                                who: Who::You,
                                rule: PlayerRule::Protection(*q),
                                only_if: None,
                            }),
                            _ => None,
                        })
                        .collect();
                    if keywords.contains(&Keyword::Protection(Quality::ChosenColor)) {
                        self.block("ProtectionAll:a player from the chosen color");
                        return None;
                    }
                    let abilities = self.give(rules);
                    parts.push(Effect::Lasting {
                        abilities,
                        about: None,
                        until_end_of_turn: true,
                        while_source: false,
                        until_your_next_turn: false,
                        until_your_turn_begins: false,
                        until_your_next_end_step: false,
                    });
                }
                Some(other) => {
                    self.block(format!("ProtectionAll:players {other}"));
                    return None;
                }
            }
            if parts.len() == usize::from(choose) {
                self.block("ProtectionAll:no-ValidCards");
                return None;
            }
        } else {
            let slot = self.target(rd, chain, false);
            let what = match slot {
                Some(i) => Some(ObjRef::Target(i)),
                None => self.object(rd, chain, triggered),
            }?;
            parts.push(Effect::Apply {
                what,
                effects,
                until_end_of_turn,
            });
        }
        Some(if parts.len() == 1 {
            parts.remove(0)
        } else {
            Effect::Seq(parts)
        })
    }

    pub(super) fn pump_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        api: &str,
    ) -> Option<Effect> {
        let rec = rd.rec;
        // Forge PumpEffect does not read CounterNum. Accept
        // the redundant unit only alongside the explicit
        // placement of the very same quantity by the next link.
        if api == "Pump"
            && rec.head() == Some(("AB", "Pump"))
            && rec.get("CounterNum") == Some("1")
            && rec.get("KW").is_some()
            && rec.get("ValidTgts").is_some()
            && rec.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(key, link)| {
                    key == name
                        && link.head() == Some(("DB", "PutCounter"))
                        && link.get("Defined") == Some("Self & Targeted")
                        && link.get("CounterNum") == Some("1")
                        && link.get("CounterTypes").is_some()
                })
            })
        {
            rd.get("CounterNum");
        }
        // D-558. Bind the target before reading an amount
        // such as Targeted$CardPower on this same link.
        let slot = if api == "Pump" {
            self.target(rd, chain, false)
        } else {
            None
        };
        let (effects, rules) = self.pump_effects(rd, chain)?;
        use card_model::EffectBoundary;
        // CR 611.2a. A change to characteristics can last
        // indefinitely on its original object. Use the
        // controller of the instruction for turn boundaries.
        // Player rules have a separate duration check below.
        let (until_end_of_turn, until) = match rd.rec.get("Duration") {
            None => (true, None),
            Some(_) if rd.rec.get("Defined") == Some("You") => (true, None),
            Some("Permanent") if rules.is_empty() => {
                rd.get("Duration");
                (false, None)
            }
            Some("AsLongAsControl")
                if api == "Pump"
                    && triggered
                    && !self.in_effect
                    && self.permanent()
                    && (slot.is_some() || rd.rec.get("Defined") == Some("Targeted"))
                    && rules
                        .iter()
                        .all(|rule| matches!(rule, Hidden::CantBlock | Hidden::CantAttack)) =>
            {
                rd.get("Duration");
                (false, Some(EffectBoundary::WhileYouControlSource))
            }
            Some("UntilYourNextTurn") => {
                rd.get("Duration");
                (false, Some(EffectBoundary::YourNextTurn))
            }
            Some("UntilEndOfCombat")
                if chain.combat_only
                    || (triggered
                        && self.trig.phase == Some(card_model::PhaseBoundary::Combat)) =>
            {
                rd.get("Duration");
                (false, Some(EffectBoundary::EndOfCombat))
            }
            Some(_) => {
                self.block(format!("param:{api}.Duration"));
                return None;
            }
        };
        // The rules are no change to the creatures (CR 113.12): they hold for
        // the turn as a lasting effect — about the one creature, or (CR 611.2c:
        // a rule isn't locked in) about whatever matches meanwhile.
        let mut parts = Vec::new();
        // `Pump` with `Defined$ Valid <filter>` is `PumpAll` of those permanents
        // (the set is locked in as it resolves, CR 611.2c): "double the power of each
        // creature you control".
        let valid_defined = (api == "Pump" && rd.rec.get("ValidTgts").is_none())
            .then(|| rd.get("Defined"))
            .flatten()
            .and_then(|d| d.strip_prefix("Valid "));
        let all = if api == "PumpAll" {
            Some(self.valid_cards(rd, api)?)
        } else if let Some(filter) = valid_defined {
            Some(self.selector(filter)?)
        } else {
            None
        };
        if let Some(sel) = all {
            if !effects.is_empty() {
                let affected = sel.clone();
                parts.push(match until {
                    // "Those creatures" are the ones in
                    // the preceding batch. A counter can
                    // change whether the filter matches.
                    Some(until)
                        if self.oracle_says("those creatures gain")
                            && matches!(chain.effects.as_slice(),
                            [Effect::PutCountersAll{what,..}] if *what==affected)
                            && affected.types == [CardType::Creature] =>
                    {
                        if chain.noted_at.is_some()
                            || !rules.is_empty()
                            || rd.rec.get("SubAbility").is_some()
                        {
                            self.block("PumpAll:overlapping remembered sets");
                            return None;
                        }
                        let batch = chain.effects.pop().expect("one counter batch");
                        chain.effects.push(Effect::Note(Box::new(batch)));
                        Effect::ApplyUntil {
                            what: ObjRef::Noted,
                            effects,
                            until,
                        }
                    }
                    Some(until) => Effect::ApplyAllUntil {
                        affected,
                        effects,
                        until,
                    },
                    None if rules.is_empty() => {
                        self.apply_to_all(rd, chain, affected, effects, until_end_of_turn)?
                    }
                    None => Effect::ApplyAll {
                        affected,
                        effects,
                        until_end_of_turn,
                    },
                });
            }
            if !rules.is_empty() {
                if until == Some(EffectBoundary::EndOfCombat) {
                    self.block("PumpAll:end-of-combat rules");
                    return None;
                }
                let abilities = self.carry(&rules, &Affected::All(sel))?;
                parts.push(Effect::Lasting {
                    abilities,
                    about: None,
                    until_end_of_turn,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: until == Some(EffectBoundary::YourNextTurn),
                    until_your_next_end_step: false,
                });
            }
        } else if api == "Pump"
            && slot.is_none()
            && rd.rec.get("Defined") == Some("Targeted & Self")
        {
            let target = self.target_and_source(chain)?;
            if !until_end_of_turn
                || !rules.is_empty()
                || !effects.iter().all(|e| {
                    matches!(
                        e,
                        ContinuousEffect::AddKeywords(_) | ContinuousEffect::ModifyPT(..)
                    )
                })
            {
                self.block("Pump:expected fixed bonuses this turn for a source and target");
                return None;
            }
            for what in [ObjRef::This, target] {
                parts.push(Effect::Apply {
                    what,
                    effects: effects.clone(),
                    until_end_of_turn,
                });
            }
        } else if api == "Pump"
            && rd.rec.get("ValidTgts").is_none()
            && rd
                .rec
                .get("Defined")
                .is_some_and(|d| matches!(d, "You" | "Player") || d.starts_with("You & Valid "))
        {
            // "You gain hexproof / protection from everything until end of turn"
            // (CR 702.11c, 702.18a, 702.16b, 702.16e; 611.2c: a rule about the player,
            // not a change to an object, D-108): a lasting effect carrying the rule.
            let defined = rd.get("Defined")?;
            let who = if defined == "Player" {
                if rd.rec.get("KW") != Some("Hexproof") || rd.rec.get("Duration").is_some() {
                    self.block("Pump:expected hexproof this turn for all players");
                    return None;
                }
                Who::Any
            } else {
                Who::You
            };
            let mut abilities = Vec::new();
            for e in &effects {
                let ContinuousEffect::AddKeywords(ks) = e else {
                    self.block("Pump:a player's power");
                    return None;
                };
                for k in ks {
                    let rule = match k {
                        Keyword::Hexproof => PlayerRule::Hexproof,
                        Keyword::HexproofFrom(q) => PlayerRule::HexproofFrom(*q),
                        Keyword::Shroud => PlayerRule::Shroud,
                        Keyword::Protection(q) if *q != Quality::ChosenColor => {
                            PlayerRule::Protection(*q)
                        }
                        other => {
                            self.block(format!("player keyword:{other:?}"));
                            return None;
                        }
                    };
                    abilities.push(AbilityDef::PlayerRule {
                        who,
                        rule,
                        only_if: None,
                    });
                }
            }
            if !rules.is_empty() || abilities.is_empty() {
                self.block("Pump:a player's rule");
                return None;
            }
            // CR 611.2c. Only the indicated permanents already
            // on the battlefield gain the player’s keywords.
            if let Some(selector) = defined.strip_prefix("You & Valid ") {
                if rd.rec.get("Duration").is_some() {
                    self.block("Pump:player and permanent duration");
                    return None;
                }
                parts.push(Effect::ApplyAll {
                    affected: self.permanent_selector(selector)?,
                    effects,
                    until_end_of_turn: true,
                });
            }
            // D-109: "… until your next turn" (CR 500.4, 800.4m: ends as its
            // controller's next turn begins). Any other duration stays unread.
            let until_your_turn_begins = rd.rec.get("Duration") == Some("UntilYourNextTurn");
            if until_your_turn_begins {
                rd.get("Duration");
            }
            let abilities = self.give(abilities);
            parts.push(Effect::Lasting {
                abilities,
                about: None,
                until_end_of_turn: !until_your_turn_begins,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins,
                until_your_next_end_step: false,
            });
        } else {
            let what = match slot {
                Some(i) => Some(ObjRef::Target(i)),
                None => self.group_or_object(rd, chain, triggered),
            }?;
            if !effects.is_empty() {
                parts.push(match until {
                    Some(until) => Effect::ApplyUntil {
                        what,
                        effects,
                        until,
                    },
                    None => Effect::Apply {
                        what,
                        effects,
                        until_end_of_turn,
                    },
                });
            }
            if !rules.is_empty() {
                let abilities = self.carry(&rules, &Affected::Remembered)?;
                if until == Some(EffectBoundary::WhileYouControlSource) {
                    if !matches!(what, ObjRef::Target(_)) {
                        self.block("Pump:control duration requires one target");
                        return None;
                    }
                    parts.push(Effect::SourceControlLasting {
                        abilities,
                        about: Some(what),
                    });
                } else if until == Some(EffectBoundary::EndOfCombat)
                    // Forge can omit Duration when the rule lasts this
                    // combat but a power change lasts the whole turn.
                    || (until_end_of_turn
                        && triggered
                        && self.trig.phase == Some(card_model::PhaseBoundary::Combat)
                        && matches!(rules.as_slice(), [Hidden::Combat(rule)] if **rule == CombatRule::MustBeBlocked)
                        && self.oracle_says("must be blocked this combat if able"))
                {
                    if what == ObjRef::Noted {
                        self.block("Pump:combat rule on remembered cards");
                        return None;
                    }
                    parts.push(Effect::CombatLasting {
                        abilities,
                        about: Some(what),
                    });
                } else {
                    parts.push(Effect::Lasting {
                        abilities,
                        about: Some(what),
                        until_end_of_turn,
                        while_source: false,
                        until_your_next_turn: false,
                        until_your_turn_begins: until == Some(EffectBoundary::YourNextTurn),
                        until_your_next_end_step: false,
                    });
                }
            }
        }
        Some(if parts.len() == 1 {
            parts.remove(0)
        } else {
            Effect::Seq(parts)
        })
    }

    pub(super) fn give_trigger_control(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("NewController");
        let give = Effect::GiveControlToTriggeringPlayer;
        Some(match rd.get("Untap") {
            None => give,
            // D-1394. Forge encodes both orders with the
            // same Untap flag. Keep an explicit untap first.
            Some("True")
                if rd.rec.get("SpellDescription").is_some_and(|d| {
                    let d = d.to_ascii_lowercase();
                    d.starts_with("untap ") && d.contains(" and gain control")
                }) =>
            {
                Effect::Seq(vec![Effect::Untap { what: ObjRef::This }, give])
            }
            Some("True") => Effect::Seq(vec![give, Effect::Untap { what: ObjRef::This }]),
            _ => {
                self.block("GainControl:triggering player untap");
                return None;
            }
        })
    }

    pub(super) fn restore_owner_control(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let affected = self.selector(rd.get("AllValid")?)?;
        if affected.controller != Who::Any {
            self.block("GainControlVariant:relative controller");
            return None;
        }
        Some(Effect::ApplyAll {
            affected,
            effects: vec![ContinuousEffect::OwnerControl],
            until_end_of_turn: false,
        })
    }

    pub(super) fn change_type_word(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let Some(to) = rd
            .get("ChangeTypeWord")
            .and_then(|s| s.strip_prefix("ChooseCreatureType "))
            .and_then(card_model::CreatureType::named)
        else {
            self.block("ChangeText:expected choice of creature type and fixed replacement");
            return None;
        };
        self.parent_permanent(chain)?;
        Some(Effect::ChangeTypeWord { to })
    }

    pub(super) fn gain_goaded_or_suspected(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        for key in ["AllValid", "LoseControl", "Untap", "AddKWs"] {
            rd.get(key);
        }
        Some(Effect::Seq(vec![
            Effect::Note(Box::new(Effect::GainGoadedOrSuspected)),
            Effect::Untap {
                what: ObjRef::Noted,
            },
            Effect::Apply {
                what: ObjRef::Noted,
                effects: vec![ContinuousEffect::AddKeywords(vec![Keyword::Haste])],
                until_end_of_turn: true,
            },
        ]))
    }
}
