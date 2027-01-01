//! Spell reductions and tests for eligible spells, targets and timing.

use super::super::{Rd, SourceCheck, Tx, card_type, color, require_fields};
use card_model::{
    AbilityDef, Amount, CardType, CardZone, CastTarget, Cmp, Condition, Effect, ManaType,
    PlayerRule, Selector, TargetFilter, Who,
};

impl<'a> Tx<'a> {
    pub(super) fn reduce_spell_cost(&mut self, rd: &Rd<'a>, animated: bool) -> Option<AbilityDef> {
        if rd.get("Type") != Some("Spell") {
            self.block("static:ReduceCost-type");
            return None;
        }
        let amount = rd.get("Amount").unwrap_or("1");
        let only_if = self.reduction_condition(rd)?;
        match (
            rd.get("ValidCard"),
            rd.get("EffectZone"),
            rd.get("Activator"),
        ) {
            (Some("Card.Self"), Some("All"), None)
                if only_if.is_none()
                    && let Some(valid) = rd.get("ValidTarget") =>
            {
                self.target_reduction(valid, amount)
            }
            (Some("Card.Self"), Some("All"), None)
                if only_if.is_none() && rd.rec.get("Relative").is_some() =>
            {
                if rd.get("Relative") == Some("True")
                    && let Some(reduction) = self.stack_target_reduction(amount)
                {
                    Some(reduction)
                } else {
                    self.block("static:ReduceCost unsupported relative target condition");
                    None
                }
            }
            (Some("Aura"), None | Some("Battlefield"), Some("You"))
                if self.enchant.is_some()
                    && !self.in_effect
                    && self.granting == 0
                    && only_if.is_none()
                    && rd.rec.get("ValidTarget") == Some("Creature.EnchantedBy") =>
            {
                rd.get("ValidTarget");
                if let Ok(n @ 1..) = amount.parse::<u32>() {
                    Some(AbilityDef::EnchantedAuraDiscount(n))
                } else {
                    self.block("static:ReduceCost expected fixed Aura target discount");
                    None
                }
            }
            (None | Some("Card"), None | Some("Battlefield"), Some("You"))
                if self.permanent()
                    && !self.in_effect
                    && self.granting == 0
                    && only_if.is_none()
                    && rd.rec.get("ValidTarget") == Some("Card.Creature") =>
            {
                rd.get("ValidTarget");
                let Some(n) = amount.parse::<u32>().ok().filter(|&n| n > 0) else {
                    self.block("static:ReduceCost-target-variable");
                    return None;
                };
                Some(AbilityDef::PlayerRule {
                    who: Who::You,
                    rule: PlayerRule::CreatureTargetDiscount(n),
                    only_if: None,
                })
            }
            (Some(filter), None | Some("Battlefield"), Some("You"))
                if self.permanent()
                    && !self.in_effect
                    && !animated
                    && only_if.is_none()
                    && let Some(origin) = Self::origin_filter(filter, "Card.") =>
            {
                if let Ok(amount @ 1..) = amount.parse::<u32>() {
                    Some(AbilityDef::OriginReduction { origin, amount })
                } else {
                    self.block("static:ReduceCost unsupported origin amount");
                    None
                }
            }
            // CR 103.4, 601.2f. Verify both operands of
            // starting life minus current life, and the guard.
            (Some("Card.Self"), Some("All"), None)
                if matches!(
                    only_if,
                    Some(Condition::PlayerComparison(
                        card_model::PlayerComparison::LifeBelowStarting
                    ))
                ) && let Some((starting, current)) = self
                    .svar(amount)
                    .and_then(|s| s.strip_prefix("SVar$"))
                    .and_then(|s| s.split_once("/Minus."))
                    && self.svar(starting) == Some("Count$YourStartingLife")
                    && self.svar(current) == Some("Count$YourLifeTotal") =>
            {
                Some(AbilityDef::SelfCostReduction(Amount::LifeBelowStarting))
            }
            // D-157. Independent reductions sometimes share a
            // sentence. Each must pass its own condition.
            shape if only_if.is_some() => {
                let spells = match shape {
                    (Some("Card.Self"), Some("All"), None) => None,
                    (None, None | Some("Battlefield"), Some("You")) => Some(Selector::default()),
                    (Some(f), None | Some("Battlefield"), Some("You")) => {
                        Some(self.card_selector(f)?)
                    }
                    _ => {
                        self.block("static:ReduceCost-conditional");
                        return None;
                    }
                };
                if !matches!(rd.get("Secondary"), None | Some("True" | "False")) {
                    self.block("static:ReduceCost-Secondary");
                    return None;
                }
                // D-2412. Test the cast snapshot and proposed spell against the same filter.
                if let Ok(amount) = amount.parse::<u32>() {
                    Some(AbilityDef::ConditionalReduction {
                        spells,
                        amount,
                        only_if: Box::new(only_if?),
                    })
                } else if self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && let Some(spells) = spells
                    && let Some(Condition::Compare {
                        amount:
                            Amount::CastThisTurn {
                                by: Who::You,
                                spells: prior,
                                from_your_hand: false,
                                card_types: false,
                            },
                        cmp: Cmp::Exactly,
                        n: 0,
                    }) = only_if
                    && prior.as_slice() == core::slice::from_ref(&spells)
                    && crate::validation::targets::cast_history_filter(&spells, Who::Any)
                    && let Some(Amount::CountersOnThis(kind)) = self.expr(amount)
                {
                    Some(AbilityDef::FirstSpellCounterReduction { spells, kind })
                } else {
                    self.block("static:ReduceCost-conditional-variable");
                    None
                }
            }
            // D-1533. Keep this within cast pricing, outside
            // selectors that can themselves govern mana abilities.
            (Some("Card.Self"), Some("All"), None)
                if let Some(kind) = self.face.svars.get(amount).and_then(|s| {
                    s.strip_prefix("Count$Valid Land.OppCtrl+canProduceManaColor ")
                }) =>
            {
                let mana = if kind == "Colorless" {
                    ManaType::Colorless
                } else if let Some(c) = color(kind) {
                    ManaType::from_color(c)
                } else {
                    self.block("ReduceCost:unsupported land production type");
                    return None;
                };
                self.used_svars.insert(amount.to_string());
                Some(AbilityDef::OpposingLandReduction(mana))
            }
            // "This spell costs {N} less to cast."
            (Some("Card.Self"), Some("All"), None) => match amount.parse::<u32>() {
                Ok(n) => Some(Amount::Fixed(n)),
                Err(_)
                    if self.svar(amount)
                        == Some("PlayerCountRegisteredOpponents$NonCombatDamageDealtThisTurn") =>
                {
                    Some(Amount::NoncombatDamageToOpponents)
                }
                Err(_) if amount == "Count$YouDrewThisTurn" => self.expr_text(amount, 0),
                Err(_) => self.expr(amount),
            }
            .map(AbilityDef::SelfCostReduction),
            // "[These] spells you cast cost {N} less to cast." / with no `Activator$`,
            // anyone's spells ("creature spells of the chosen type cost {2} less").
            (None, None | Some("Battlefield"), Some("You")) if self.permanent() => {
                let Ok(n @ 1..) = amount.parse::<u32>() else {
                    self.block("static:ReduceCost-variable");
                    return None;
                };
                Some(AbilityDef::CostReduction {
                    spells: Selector::default(),
                    amount: n,
                    anyone: false,
                })
            }
            (Some(valid), Some("Battlefield,Command"), Some("You"))
                if self.permanent() && self.granting == 0 && !self.in_effect =>
            {
                if let Some(t) = valid.strip_suffix(".Other")
                    && card_model::is_creature_type(t)
                    && let Ok(n @ 1..) = amount.parse::<u32>()
                {
                    Some(AbilityDef::CommandReduction {
                        spells: self.card_selector(valid)?,
                        amount: n,
                    })
                } else {
                    self.block("static:ReduceCost-command");
                    None
                }
            }
            (Some(valid), None | Some("Battlefield"), Some("You"))
                if self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && self.svar(amount).is_some_and(|s| {
                        s.starts_with("Count$CardCounters.") || s.starts_with("Count$YourCounters")
                    }) =>
            {
                if let Some(
                    count @ (Amount::CountersOnThis(_)
                    | Amount::PlayerCounters {
                        players: Who::You,
                        highest: false,
                        ..
                    }),
                ) = self.expr(amount)
                {
                    Some(AbilityDef::CountedReduction {
                        spells: self.card_selector(valid)?,
                        count: Box::new(count),
                        your_turn: false,
                    })
                } else {
                    self.block("static:ReduceCost-counter");
                    None
                }
            }
            (Some("Card"), None | Some("Battlefield"), Some("You"))
                if self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && self.svar(amount)
                        == Some("Count$TypesSharedWith ValidExile Card.ExiledWithSource") =>
            {
                Some(AbilityDef::SharedExiledTypeReduction)
            }
            (Some(f), None | Some("Battlefield"), activator @ (Some("You") | None)) => {
                let anyone = activator.is_none();
                // D-1692. The spell is on the stack for CR 601.2f.
                // The cost preview projects it there before comparing.
                let spells = if f == "Creature.powerLTtoughness" {
                    self.selector(f)
                } else {
                    self.card_selector(f)
                };
                if anyone
                    && spells
                        .as_ref()
                        .is_some_and(|s| s.controller != Who::Any || s.owner != Who::Any)
                {
                    self.block("static:ReduceCost-whose");
                    return None;
                }
                let n = amount.parse::<u32>().ok().or_else(|| {
                    self.block("static:ReduceCost-variable");
                    None
                });
                Some(AbilityDef::CostReduction {
                    spells: spells?,
                    amount: n?,
                    anyone,
                })
            }
            _ => {
                self.block("static:ReduceCost-shape");
                None
            }
        }
    }

    /// D-1526. A color-qualified discount with a single value,
    /// measured once and independent of any object after resolution.
    pub(in super::super) fn life_gain_discount(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        let chosen = rd.get("SetChosenNumber")?;
        if self.svar(chosen)? != "Count$LifeYouGainedThisTurn" || rd.rec.get("SubAbility").is_some()
        {
            return None;
        }
        let grant = self.sub(rd.get("StaticAbilities")?)?;
        let valid = grant.get("ValidCard")?;
        let n = grant.get("Amount")?;
        require_fields(
            grant,
            &[
                ("Mode", "ReduceCost"),
                ("ValidCard", valid),
                ("Type", "Spell"),
                ("Activator", "You"),
                ("Amount", n),
            ],
        )?;
        if self.svar(n)? != "Count$ChosenNumber" {
            return None;
        }
        let colors = valid
            .split(',')
            .map(|v| color(v.strip_prefix("Card.")?))
            .collect::<Option<Vec<_>>>()?;
        if colors.is_empty()
            || colors
                .iter()
                .enumerate()
                .any(|(i, c)| colors[..i].contains(c))
        {
            return None;
        }
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::CountedReduction {
            spells: Selector {
                colors,
                ..Default::default()
            },
            count: Box::new(Amount::LifeThisTurn {
                players: Who::You,
                gained: true,
            }),
            your_turn: false,
        });
        Some(Effect::Lasting {
            abilities: vec![index],
            about: None,
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        })
    }

    /// Forge ValidTarget inspects every target in the chain. Preserve
    /// the zone of the object the spell targets. A Spell filter
    /// checks a spell on the stack, not its future permanent.
    fn target_reduction(&mut self, text: &str, amount: &str) -> Option<AbilityDef> {
        let Ok(amount) = amount.parse::<u32>() else {
            self.block("static:ReduceCost-target-variable");
            return None;
        };
        let valid = if let Some(word) = text.strip_prefix("Spell.") {
            if word.is_empty() || word.contains([',', '.']) {
                self.block("static:ReduceCost-target-spell");
                return None;
            }
            if card_type(word).is_some() {
                self.spell_target(word, "ReduceCost", false)?
            } else {
                self.spell_target(&format!("Card.{word}"), "ReduceCost", false)?
            }
        } else if self.face.abilities.iter().any(|r| {
            matches!(r.head(), Some(("SP", _)))
                && r.get("Origin") == Some("Graveyard")
                && r.get("ValidTgts").is_some()
        }) {
            let cards = self.card_selector(text)?;
            if cards.controller != Who::Any
                || cards.owner != Who::Any
                || !cards.asks_only_characteristics()
            {
                self.block("static:ReduceCost-target-graveyard");
                return None;
            }
            TargetFilter::CardInGraveyard {
                cards,
                whose: Who::Any,
            }
        } else {
            let filters = text
                .split(',')
                .map(|word| self.selector(word.trim()))
                .collect::<Option<Vec<_>>>()?;
            TargetFilter::Permanent(filters)
        };
        Some(AbilityDef::TargetReduction {
            valid: Box::new(valid),
            amount,
        })
    }

    pub(in super::super) fn origin_filter(
        text: &str,
        prefix: &str,
    ) -> Option<card_model::CastOrigin> {
        use card_model::CastOrigin::*;
        let mut parts = text.split(',').map(|s| s.strip_prefix(prefix));
        let first = parts.next()??;
        Some(match (first, parts.next(), parts.next()) {
            ("wasCastFromYourGraveyard", None, None) => YourGraveyard,
            ("wasCastFromExile", None, None) => Exile,
            ("wasCastFromYourGraveyard", Some(Some("wasCastFromExile")), None)
            | ("wasCastFromExile", Some(Some("wasCastFromYourGraveyard")), None) => {
                YourGraveyardOrExile
            }
            ("!wasCastFromYourHand", None, None) => OutsideYourHand,
            _ => return None,
        })
    }

    /// D-886. The proposed spell targets a stack object. One
    /// qualifying target of that object earns the reduction once.
    fn stack_target_reduction(&mut self, amount: &str) -> Option<AbilityDef> {
        let (variable, rate) = self
            .svar(amount)?
            .strip_prefix("Count$Compare ")?
            .split_once(' ')?;
        let amount = rate
            .strip_prefix("GE1.")?
            .strip_suffix(".0")?
            .parse::<u32>()
            .ok()
            .filter(|&n| n > 0)?;
        let power_min = self
            .svar(variable)?
            .strip_prefix("TargetedByTarget$Valid Card.powerGE")?
            .strip_suffix("+YouCtrl")?
            .parse::<i32>()
            .ok()?;
        let creature = Selector {
            types: vec![CardType::Creature],
            controller: Who::You,
            power_min: Some(power_min),
            ..Default::default()
        };
        Some(AbilityDef::TargetReduction {
            valid: Box::new(TargetFilter::Targeting {
                base: Box::new(TargetFilter::OnStack {
                    abilities: true,
                    single_target: false,
                }),
                targets: vec![CastTarget::Permanent(Box::new(creature))],
            }),
            amount,
        })
    }

    /// CR 601.2f. A static cost condition is tested against the finished
    /// characteristics, outside the layer walk. E.g. a test of a creature's
    /// power here is legal, as is a count of earlier spells this turn.
    fn reduction_condition(&mut self, rd: &Rd<'a>) -> Option<Option<Condition>> {
        // D-1498. Keep the turn condition and the count of earlier
        // matching spell snapshots together. The current cast has
        // not yet been recorded at CR 601.2f.
        if rd.rec.get("Condition") == Some("PlayerTurn")
            && rd.rec.get("Activator") == Some("You")
            && self.permanent()
            && self.granting == 0
            && !self.in_effect
            && rd.rec.get("SVarCompare") == Some("EQ0")
            && let Some(valid) = rd.rec.get("ValidCard")
            && valid
                .strip_prefix("Creature.non")
                .and_then(|s| s.strip_suffix("+withFlying+YouCtrl"))
                .is_some_and(card_model::is_creature_type)
            && let Some(key) = rd.rec.get("CheckSVar")
            && self
                .svar(key)
                .and_then(|s| s.strip_prefix("Count$ThisTurnCast_"))
                == Some(valid)
        {
            rd.get("Condition");
            rd.get("SVarCompare");
            rd.get("CheckSVar");
            let filter = self.card_selector(valid)?;
            return Some(Some(Condition::DuringTurn {
                yours: true,
                other: Box::new(Condition::Compare {
                    amount: Amount::CastThisTurn {
                        by: Who::You,
                        spells: vec![filter],
                        from_your_hand: false,
                        card_types: false,
                    },
                    cmp: Cmp::Exactly,
                    n: 0,
                }),
            }));
        }
        if let Some(first) = rd.get("OnlyFirstSpell") {
            // CR 601.2f,i. Count earlier casts matching the same
            // filter as the proposed spell, in the caster's history.
            let (Some(f), Some("You"), "True") =
                (rd.rec.get("ValidCard"), rd.rec.get("Activator"), first)
            else {
                self.block("static:ReduceCost-first caster or filter");
                return None;
            };
            let s = self.card_selector(f)?;
            // Retain only tests that can be evaluated identically on
            // the proposed spell and on a cast-time snapshot.
            let allowed = Selector {
                types: s.types.clone(),
                supertypes: s.supertypes.clone(),
                historic: s.historic,
                subtypes: s.subtypes.clone(),
                colors: s.colors.clone(),
                face_down: s.face_down,
                ..Selector::default()
            };
            if s != allowed {
                self.block("static:ReduceCost-first filter");
                return None;
            }
            return Some(Some(Condition::Compare {
                amount: Amount::CastThisTurn {
                    by: Who::You,
                    spells: vec![s],
                    from_your_hand: false,
                    card_types: false,
                },
                cmp: Cmp::Exactly,
                n: 0,
            }));
        }
        if rd.rec.get("Condition").is_some() {
            return self.static_condition(rd);
        }
        // A test of cards in your hand is private, like the decision of
        // whether to cast the spell. Don't inspect other players' hands.
        if rd.rec.get("PresentZone") == Some("Hand")
            && let Some(filter) = rd.get("IsPresent")
        {
            rd.get("PresentZone");
            let cards = self.card_selector(filter)?;
            if cards.controller != Who::You || rd.rec.get("CheckSVar").is_some() {
                self.block("static:ReduceCost-hand");
                return None;
            }
            let (cmp, n) = self.compare(rd.get("PresentCompare").unwrap_or("GE1"))?;
            return Some(Some(Condition::Compare {
                amount: Amount::CardsIn {
                    zone: CardZone::Hand,
                    cards: vec![cards],
                },
                cmp,
                n,
            }));
        }
        self.live_condition(rd, SourceCheck::Static)
    }
}
