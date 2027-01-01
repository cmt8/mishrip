//! Lasting rules, player permissions and characteristics.

use super::super::{
    Chain, Given, Rd, Tx, card_type, keyword, keyword_blocker, keywords, require_fields,
};
use super::Link;
use card_model::{
    AbilityDef, ActivationZone, AltCost, AltKind, CardType, ContinuousEffect, Cost, Effect,
    Keyword, ObjRef, PlayerRef, Quality, TargetFilter, TargetRef, Who,
};

impl<'a> Tx<'a> {
    pub(super) fn grant_graveyard_plays(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let filter = rd.get("Defined")?.strip_prefix("ValidGraveyard ")?;
        let supertype = if filter == "Creature.YouOwn" {
            None
        } else {
            let Some(body) = filter.strip_suffix("+YouOwn") else {
                self.block("grant:expected cards in your graveyard");
                return None;
            };
            let Some(super::super::Alt::Sel(cards)) = self.alt(body) else {
                return None;
            };
            Some(cards.sole_supertype()?)
        };
        let grant = self.sub(rd.get("staticAbilities")?)?;
        require_fields(
            grant,
            &[
                ("Mode", "Continuous"),
                (
                    "Affected",
                    if supertype.is_some() {
                        "Card.Self"
                    } else {
                        "Card.Self+nonLand"
                    },
                ),
                ("AffectedZone", "Graveyard"),
                ("EffectZone", "Graveyard"),
                ("MayPlay", "True"),
            ],
        )?;
        let ability = self.granted.len() as u16;
        Some(if let Some(kind) = supertype {
            self.granted.push(card_model::graveyard_play_grant());
            Effect::GrantGraveyardPlays { kind, ability }
        } else {
            self.granted.push(card_model::graveyard_cast_grant());
            Effect::GrantCreatureGraveyardCasts(ability)
        })
    }

    pub(super) fn protect_spell(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        link: Link<'_>,
    ) -> Option<Effect> {
        let Link {
            kind,
            triggered,
            root,
        } = link;
        let exact = kind == "AB"
            && root
            && self.granting == 0
            && !triggered
            && self.permanent()
            && chain.targets.is_empty()
            && chain.groups.is_empty()
            && rd.get("RememberObjects") == Some("TargetedSource")
            && rd.get("ForgetOnMoved") == Some("Stack")
            && rd.get("ValidTgts") == Some("Card")
            && rd.get("TargetType") == Some("Spell")
            && rd.get("TgtZone") == Some("Stack")
            && self.oracle_says("target spell can't be countered")
            && rd
                .get("ReplacementEffects")
                .and_then(|key| self.sub(key))
                .and_then(|r| {
                    require_fields(
                        r,
                        &[
                            ("Event", "Counter"),
                            ("ValidCard", "Card.IsRemembered"),
                            ("ValidSA", "Spell"),
                            ("Layer", "CantHappen"),
                        ],
                    )
                })
                .is_some();
        if !exact {
            self.block("Effect:expected protection for one spell on the stack");
            return None;
        }
        chain.targets.push(TargetFilter::Spell);
        Some(Effect::ProtectSpell {
            what: TargetRef::Target(0),
        })
    }

    pub(super) fn grant_basic_land_types(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("RememberObjects");
        let types = self.sub(rd.get("StaticAbilities")?)?;
        if require_fields(
            types,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Permanent.IsRemembered"),
                ("AddType", "AllBasicLandType"),
            ],
        )
        .is_none()
        {
            self.block("Effect:unsupported land type grant");
            return None;
        }
        Some(Effect::ApplyAll {
            affected: self.permanent_selector("Land.YouCtrl")?,
            effects: vec![self.added_types(core::iter::once("AllBasicLandType"))?],
            until_end_of_turn: true,
        })
    }

    pub(super) fn next_spell_flash(&mut self, rd: &Rd<'a>, kind: &str) -> Option<Effect> {
        let rule = self.sub(rd.get("StaticAbilities")?)?;
        let valid = rule.get("ValidCard")?;
        require_fields(
            rule,
            &[
                ("Mode", "CastWithFlash"),
                ("ValidCard", valid),
                ("ValidSA", "Spell"),
                ("Caster", "You"),
            ],
        )?;
        let expire = rd.get("ForgetOnCast")?;
        let spell_type =
            if valid == "Card.ChosenType" && kind == "AB" && expire == "Card.ChosenType+YouCtrl" {
                None
            } else {
                let t = card_type(valid)?;
                if t == CardType::Land || expire.strip_suffix(".YouCtrl") != Some(valid) {
                    self.block("Effect:inconsistent next spell type");
                    return None;
                }
                Some(t)
            };
        if !matches!(rd.get("Duration"), None | Some("EndOfTurn")) {
            self.block("Effect:next spell flash duration");
            return None;
        }
        Some(Effect::NextFlash { spell_type })
    }

    pub(super) fn restrict_targeting(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let rule = self.sub(rd.get("StaticAbilities")?)?;
        rd.get("RememberObjects");
        if rd.get("Defined") != Some("Targeted")
            || rd.get("ExileOnMoved") != Some("Battlefield")
            || !matches!(
                rd.get("Duration"),
                None | Some("EndOfTurn" | "UntilEndOfTurn")
            )
            || require_fields(
                rule,
                &[
                    ("Mode", "CantTarget"),
                    ("ValidTarget", "Card.IsRemembered"),
                    ("Activator", "Player.Opponent"),
                ],
            )
            .is_none()
        {
            self.block("Effect:unsupported target restriction");
            return None;
        }
        chain.refers_to_targets.set(true);
        Some(Effect::Lasting {
            abilities: self.give(vec![AbilityDef::OpponentsCantTarget]),
            about: Some(ObjRef::Target(0)),
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        })
    }

    pub(super) fn grant_to_remembered(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        rd.get("RememberObjects");
        if !matches!(
            rd.get("Duration"),
            None | Some("EndOfTurn" | "UntilEndOfTurn")
        ) {
            self.block("Effect:unsupported target grant duration");
            return None;
        }
        let rule = Rd::new(self.sub(rd.get("StaticAbilities")?)?, "target grant");
        rule.get("Affected");
        let mut effects = Vec::new();
        if let Some(names) = rule.get("AddKeyword") {
            let mut added = Vec::new();
            for name in names.split('&').map(str::trim) {
                let Some(ks) = keywords(name) else {
                    self.block(keyword_blocker(name));
                    return None;
                };
                added.extend(ks);
            }
            effects.push(ContinuousEffect::AddKeywords(added));
        }
        let grants = self.grant(Given::Triggered, rule.get("AddTrigger")?, '&')?;
        rule.finish(&mut self.blockers);
        effects.push(ContinuousEffect::GrantAbilities(grants));
        chain.refers_to_targets.set(true);
        Some(Effect::Apply {
            what: ObjRef::Target(0),
            effects,
            until_end_of_turn: true,
        })
    }

    pub(super) fn allow_graveyard_spells(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let permission = rd.get("StaticAbilities")?;
        let replacement = rd.get("ReplacementEffects")?;
        if !matches!(rd.get("Ultimate"), None | Some("True"))
            || !matches!(
                rd.get("Duration"),
                None | Some("EndOfTurn" | "UntilEndOfTurn")
            )
        {
            self.block("Effect:expected end of turn casting permission");
            return None;
        }
        let result = self.any_graveyard_spells(permission, replacement);
        if result.is_none() {
            self.block("Effect:unsupported graveyard spell or replacement scope");
        }
        result
    }

    pub(super) fn phase_out_group(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let all = match (rd.get("AllValid"), rd.rec.get("Defined")) {
            (Some(f), _) => Some(f),
            (None, Some(d)) if d.starts_with("Valid ") && rd.rec.get("ValidTgts").is_none() => {
                rd.get("Defined");
                Some(&d["Valid ".len()..])
            }
            _ => None,
        };
        Some(match all {
            Some("Creature.TargetedPlayerCtrl") if rec.get("ValidTgts") == Some("Player") => {
                let slot = self.target(rd, chain, false)?;
                Effect::PhaseOutCreatures(PlayerRef::Target(slot))
            }
            Some(filter) => Effect::PhaseOutAll(self.selector(filter)?),
            None => {
                let what = match self.target(rd, chain, false) {
                    Some(slot) => Some(ObjRef::Target(slot)),
                    None => self.object(rd, chain, triggered),
                }?;
                Effect::PhaseOut { what }
            }
        })
    }

    pub(super) fn choose_protection(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        link: Link<'_>,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let Link {
            kind,
            triggered,
            root,
        } = link;
        rd.get("Gains");
        let qualities = match rd.get("Choices") {
            Some("CardType") => &Quality::CARD_TYPE_CHOICES[..],
            Some("AnyColor,Artifact") => &Quality::COLOR_OR_ARTIFACT[..],
            _ => &Quality::COLOR_OR_COLORLESS[..],
        };
        // D-2487. A self-grant has no targets. Every other
        // grant here must name one permanent at announcement.
        let what = if kind == "AB"
            && root
            && !triggered
            && self.permanent()
            && self.from_zone == ActivationZone::Battlefield
            && rec.get("Choices") == Some("AnyColor,Artifact")
            && rec.get("ValidTgts").is_none()
            && rec.get("Defined").is_none()
            && rec.get("SubAbility").is_none()
        {
            ObjRef::This
        } else if let Some(slot) = self.target(rd, chain, false)
            && chain.targets.len() == 1
            && chain.groups.is_empty()
            && matches!(
                chain.targets[slot as usize],
                TargetFilter::Creature | TargetFilter::Permanent(_)
            )
        {
            ObjRef::Target(slot)
        } else {
            self.block("Protection:quality choice needs one permanent target");
            return None;
        };
        Some(Effect::ChooseOne {
            who: PlayerRef::You,
            options: qualities
                .iter()
                .map(|&q| Effect::Apply {
                    what,
                    effects: vec![ContinuousEffect::AddKeywords(vec![Keyword::Protection(q)])],
                    until_end_of_turn: true,
                })
                .collect(),
        })
    }

    pub(super) fn skip_untap(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("Step");
        rd.get("Defined");
        Some(Effect::Lasting {
            abilities: self.give(vec![AbilityDef::SkipNextUntapStep]),
            about: None,
            until_end_of_turn: false,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        })
    }

    pub(super) fn grant_stack_keyword(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("PumpZone");
        rd.get("Defined");
        let mut grants = Vec::new();
        for name in rd.get("KW")?.split(" & ") {
            match keyword(name) {
                Some(k @ (Keyword::Deathtouch | Keyword::Lifelink)) if !grants.contains(&k) => {
                    grants.push(k)
                }
                _ => {
                    self.block("Pump:unsupported damage keyword on a spell");
                    return None;
                }
            }
        }
        Some(Effect::Apply {
            what: ObjRef::Triggering,
            effects: vec![ContinuousEffect::AddKeywords(grants)],
            until_end_of_turn: false,
        })
    }

    pub(super) fn rebound_for_triggered_spell(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("PumpZone");
        rd.get("KW");
        rd.get("Defined");
        Some(Effect::Apply {
            what: ObjRef::Triggering,
            effects: vec![self.grant_rebound()?],
            until_end_of_turn: false,
        })
    }

    pub(super) fn grant_embalm(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        link: Link<'_>,
    ) -> Option<Effect> {
        let Link {
            kind,
            triggered,
            root,
        } = link;
        if !root
            || triggered
            || kind != "AB"
            || self.granting != 0
            || self.in_effect
            || !self.permanent()
            || self.from_zone != ActivationZone::Battlefield
            || rd.get("PumpZone") != Some("Graveyard")
            || rd.get("TgtZone") != Some("Graveyard")
            || rd.rec.get("ValidTgts") != Some("Creature.YouOwn")
            || rd.rec.get("TargetMin").unwrap_or("1") != "1"
            || rd.rec.get("TargetMax").unwrap_or("1") != "1"
            || rd.rec.get("SubAbility").is_some()
        {
            self.block("Pump:embalm needs one creature card in your graveyard");
            return None;
        }
        rd.get("KW");
        let slot = self.target(rd, chain, true)?;
        let ability = self.granted.len() as u16;
        self.granted.push(AbilityDef::Activated {
            cost: Cost {
                exile_self: true,
                ..Cost::default()
            },
            timing: card_model::Timing::Sorcery,
            only_if: None,
            body: card_model::Body::Effect(card_model::Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::EmbalmAtManaCost,
            }),
            from: ActivationZone::Graveyard,
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        });
        Some(Effect::Apply {
            what: ObjRef::Target(slot),
            effects: vec![ContinuousEffect::GrantAbilities(vec![ability])],
            until_end_of_turn: true,
        })
    }

    pub(super) fn grant_flashback(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
    ) -> Option<Effect> {
        rd.get("PumpZone");
        rd.get("KW");
        let target = if api == "Pump" {
            if rd.get("TgtZone") != Some("Graveyard")
                || rd.rec.get("TargetMin").unwrap_or("1") != "1"
                || rd.rec.get("TargetMax").unwrap_or("1") != "1"
            {
                self.block("Pump:flashback needs one graveyard target");
                return None;
            }
            Some(self.target(rd, chain, true)?)
        } else {
            let filter = self.card_selector(rd.get("ValidCards")?)?;
            if !crate::validation::targets::flashback_cards(&filter, Who::You) {
                self.block("PumpAll:flashback needs your instants and sorceries");
                return None;
            }
            None
        };
        let ability = self.granted.len() as u16;
        self.granted.push(AbilityDef::AlternativeCost(AltCost {
            kind: AltKind::Flashback,
            cost: Cost::default(),
            only_if: None,
            own_mana: true,
        }));
        Some(Effect::GrantFlashback { ability, target })
    }

    pub(super) fn pump_remembered(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let (effects, rules) = self.pump_effects(rd, chain)?;
        if !rules.is_empty() || !matches!(effects.as_slice(), [ContinuousEffect::AddKeywords(_)]) {
            self.block("PumpAll:unsupported linked return grant");
            return None;
        }
        Some(Effect::Apply {
            what: ObjRef::Noted,
            effects,
            until_end_of_turn: false,
        })
    }

    pub(super) fn pump_shared_type(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        rd.get("ValidCards");
        let (effects, rules) = self.pump_effects(rd, chain)?;
        if !rules.is_empty()
            || !effects.iter().all(|effect| {
                matches!(
                    effect,
                    ContinuousEffect::ModifyPT(..)
                        | ContinuousEffect::AddKeywords(_)
                        | ContinuousEffect::GrantAbilities(_)
                )
            })
        {
            self.block("PumpAll:unsupported change to creatures sharing a type");
            return None;
        }
        Some(Effect::ApplyWithSharedType(effects))
    }

    pub(super) fn pump_player_group(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let n = rd
            .get("ValidCards")?
            .strip_prefix("Creature.YouCtrl+powerLE")?;
        let (effects, rules) = self.pump_effects(rd, chain)?;
        if self.svar(n) != Some("Targeted$CardPower")
            || !matches!(chain.targets.as_slice(),[f] if f.requires_creature() || f.requires_land())
            || !chain.groups.is_empty()
            || !rules.is_empty()
            || effects.is_empty()
            || !effects.iter().all(|e| {
                matches!(
                    e,
                    ContinuousEffect::ModifyPT(..) | ContinuousEffect::AddKeywords(_)
                )
            })
        {
            self.block("PumpAll:unsupported comparison to a target's power");
            return None;
        }
        chain.refers_to_targets.set(true);
        Some(Effect::ApplyWithinTargetPower(effects))
    }
}
