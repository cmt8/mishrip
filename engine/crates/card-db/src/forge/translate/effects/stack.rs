//! Translate instructions that counter a stack object or change its targets.

use super::super::{Chain, Rd, Tx, card_type, require_fields, shape, stack_alternatives};
use super::Link;
use card_model::{
    Amount, CardDest, Condition, Effect, ObjRef, PlayerRef, Selector, TargetFilter, TargetRef,
};

impl<'a> Tx<'a> {
    pub(super) fn counter_stack_ability(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        let kinds: Vec<&str> = rd
            .get("TargetType")
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .collect();
        let (spell, activated, triggered) = (
            kinds.contains(&"Spell"),
            kinds.contains(&"Activated"),
            kinds.contains(&"Triggered"),
        );
        let qualified = if kinds
            .iter()
            .any(|k| !matches!(*k, "Spell" | "Activated" | "Triggered"))
        {
            let Some(filter) = stack_alternatives(&kinds) else {
                self.block("Counter:TargetType");
                return None;
            };
            Some(filter)
        } else {
            None
        };
        if rd.get("Destination").is_some_and(|d| d != "Graveyard") {
            self.block("param:Counter.Destination");
            return None;
        }
        for k in ["Defined", "TargetMin", "TargetMax"] {
            if rd.rec.get(k).is_some() {
                self.block(format!("param:Counter.{k}"));
                return None;
            }
        }
        // "Spell, activated ability, or triggered ability" is everything on the stack; a
        // spell and only one kind of ability has no filter here.
        if spell && !(activated && triggered) {
            self.block("Counter:TargetType");
            return None;
        }
        let filter = if let Some(filter) = qualified {
            if rd.get("ValidTgts") != Some("Card,Emblem") {
                self.block("Counter:qualified spell and ability sources");
                return None;
            }
            filter
        } else {
            match (rd.get("ValidTgts"), spell) {
                // Spells and abilities of any source.
                (Some("Card,Emblem"), true) => TargetFilter::OnStack {
                    abilities: true,
                    single_target: false,
                },
                (Some(valid), false)
                    if activated
                        && triggered
                        && let Some((a, b)) = valid.split_once(',')
                        && let (Some(first), Some(second)) = (card_type(a), card_type(b))
                        && first != second =>
                {
                    TargetFilter::AbilityFromEitherType(first, second)
                }
                // D-1819. The script restricts the source but
                // omits the loyalty-cost qualifier on the ability.
                (Some("Planeswalker"), false)
                    if activated
                        && !triggered
                        && rd.rec.get("DestroyPermanent").is_none()
                        && self
                            .oracle_says("counter target loyalty ability of a planeswalker.") =>
                {
                    TargetFilter::PlaneswalkerLoyalty
                }
                (Some(valid @ ("Card" | "Card,Emblem")), false) => TargetFilter::AbilityOnStack {
                    activated,
                    triggered,
                    yours: false,
                    from_cards: valid == "Card",
                },
                (valid, _) => {
                    self.block(format!(
                        "Counter:ability target {}",
                        valid.map(shape).unwrap_or_else(|| "?".into())
                    ));
                    return None;
                }
            }
        };
        // D-1372. This flag supplies the stack target to the
        // immediate controller draw. No lasting memory is needed.
        if rd.rec.get("RememberForCounter") == Some("True")
            && matches!(
                filter,
                TargetFilter::OnStack {
                    abilities: true,
                    ..
                }
            )
            && let Some(draw) = rd.rec.get("SubAbility").and_then(|n| self.sub(n))
            && let Some(count) = draw.get("NumCards")
            && require_fields(
                draw,
                &[
                    ("DB", "Draw"),
                    ("Defined", "TargetedController"),
                    ("NumCards", count),
                ],
            )
            .is_some()
        {
            rd.get("RememberForCounter");
        }
        let ability = matches!(
            filter,
            TargetFilter::AbilityFromEitherType(_, _) | TargetFilter::AbilityOnStack { .. }
        );
        chain.targets.push(self.targeting_filter(rd, filter)?);
        let what = TargetRef::Target(chain.targets.len() as u8 - 1);
        Some(
            if ability && rd.rec.get("DestroyPermanent") == Some("True") {
                rd.get("DestroyPermanent");
                Effect::CounterAndDestroySource { what }
            } else {
                Effect::Counter { what }
            },
        )
    }

    pub(super) fn counter_stack_spell(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        // Only spells, and only as a target.
        if rd.get("TargetType") != Some("Spell") {
            self.block("Counter:not-a-spell-target");
            return None;
        }
        // CR 614.15, 701.6a. This changes the move of a
        // successfully countered spell, never its target legality.
        let to = match rd.get("Destination") {
            None | Some("Graveyard") => None,
            Some("Exile") => Some(CardDest::Exile),
            Some("Hand") => Some(CardDest::Hand),
            Some("TopOfLibrary") => Some(CardDest::LibraryTop),
            Some("BottomOfLibrary") => Some(CardDest::LibraryBottom),
            _ => {
                self.block("param:Counter.Destination");
                return None;
            }
        };
        if rd.get("Defined").is_some() {
            self.block("param:Counter.Defined");
            return None;
        }
        let min = match (rd.get("TargetMin"), rd.get("TargetMax")) {
            (None, None) => 1,
            (Some("0"), Some("1")) => 0,
            _ => {
                self.block("param:Counter.TargetMin");
                return None;
            }
        };
        let filter = match rd.get("ValidTgts") {
            Some("Card") => TargetFilter::Spell,
            Some("Card.cmcEQX")
                if self.in_spell
                    && !self.in_trigger
                    && self.has_x_cost
                    && self.svar("X") == Some("Count$xPaid")
                    && min == 1 =>
            {
                TargetFilter::SpellMatching(Selector {
                    mana_value_test: Some(Box::new(card_model::ManaValueTest::Exactly(Amount::X))),
                    ..Selector::default()
                })
            }
            Some(text) => self.spell_target(text, "Counter", false)?,
            None => {
                self.block("Counter:no-target");
                return None;
            }
        };
        let filter = self.graveyard_limit(rd, filter)?;
        let filter = self.targeting_filter(rd, filter)?;
        let slot = self.append_targets(chain, filter, min, 1)?;
        // What a later delayed trigger of the chain remembers of it (CR 603.7c):
        // only in a chain that forgets at its end.
        let (targets, cmc) = (
            rd.get("RememberTargets").is_some(),
            rd.get("RememberCounteredCMC").is_some(),
        );
        if targets || cmc {
            if !self.memory {
                self.block("param:Counter.Remember… kept after the chain");
                return None;
            }
            chain.countered = Some((slot, targets, cmc));
        }
        let what = TargetRef::Target(slot);
        Some(match to {
            None => Effect::Counter { what },
            Some(to) => Effect::CounterTo { what, to },
        })
    }

    pub(super) fn redirect_to_source(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        // D-378. One specific new target, with no general retarget choice.
        let (filter, all) = match (
            rd.get("DefinedMagnet"),
            rd.get("TargetType"),
            rd.get("ValidTgts"),
            rd.get("ChangeSingleTarget"),
            rd.get("TargetValidTargeting"),
        ) {
            (
                Some("Self"),
                Some("Spell,Activated,Triggered"),
                Some("Card,Emblem"),
                Some("True"),
                None,
            ) => (
                TargetFilter::OnStack {
                    abilities: true,
                    single_target: false,
                },
                false,
            ),
            (
                Some("Self"),
                Some("Instant.singleTarget,Sorcery.singleTarget"),
                Some("Card"),
                Some("True"),
                None,
            ) => (TargetFilter::SingleTargetInstantOrSorcery, false),
            (
                Some("Self"),
                Some("Spell.numTargets EQ1"),
                Some("Card"),
                None,
                Some("Creature.inRealZoneBattlefield"),
            ) => (TargetFilter::TargetsOnlyOneCreature, true),
            _ => {
                self.block("ChangeTargets:unsupported magnet or target restriction");
                return None;
            }
        };
        rd.get("TgtPrompt");
        chain.targets.push(filter);
        Some(Effect::RedirectToSource {
            what: TargetRef::Target(chain.targets.len() as u8 - 1),
            all,
        })
    }

    pub(super) fn change_targets(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        let kind = rd.get("TargetType");
        let optional = match rd.get("Optional") {
            None => false,
            Some("True") => true,
            Some(_) => {
                self.block("param:ChangeTargets.Optional");
                return None;
            }
        };
        let valid = rd.get("ValidTgts");
        let (abilities, single_target) = match kind {
            Some("Spell") => (false, false),
            Some("Spell.singleTarget") => (false, true),
            Some("Spell,Activated,Triggered") => (true, false),
            Some("SpellAbility.singleTarget") => (true, true),
            other => {
                self.block(format!("ChangeTargets:TargetType {}", other.unwrap_or("?")));
                return None;
            }
        };
        let filter = match valid {
            Some("Card" | "Card,Emblem" | "Spell") => TargetFilter::OnStack {
                abilities,
                single_target,
            },
            Some(text @ "Instant,Sorcery") if !abilities && !single_target => {
                self.spell_target(text, "ChangeTargets", false)?
            }
            _ => {
                self.block(format!("ChangeTargets:ValidTgts {}", valid.unwrap_or("?")));
                return None;
            }
        };
        // "You may choose new targets" (115.7d) or "change the target" of a spell
        // with one (115.7a); not the other two pairings.
        let single = match (optional, single_target) {
            (true, false) => false,
            (false, true) => true,
            _ => {
                self.block("ChangeTargets:Optional with singleTarget");
                return None;
            }
        };
        rd.get("TgtPrompt");
        chain.targets.push(filter);
        Some(Effect::ChangeTargets {
            what: TargetRef::Target(chain.targets.len() as u8 - 1),
            single,
        })
    }

    pub(super) fn counter_stack_group(&mut self, rd: &Rd<'a>, scope: &str) -> Option<Effect> {
        use card_model::CounterGroup::*;
        rd.get("Defined");
        let group = match scope {
            "Spell.Other" => OtherSpells,
            "Activated,Triggered" => OtherAbilities,
            "Activated.OppCtrl,Triggered.OppCtrl" => OpposingAbilities,
            "Spell.OppCtrl,Activated.OppCtrl,Triggered.OppCtrl" => OpposingSpellsAndAbilities,
            _ => {
                self.block("Counter:unsupported stack group");
                return None;
            }
        };
        Some(Effect::CounterStack {
            group,
            count: false,
        })
    }

    pub(super) fn counter_trigger_source(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("Defined");
        if rd.get("Destination").is_some_and(|d| d != "Graveyard") {
            self.block("param:Counter.Destination");
            return None;
        }
        Some(Effect::CounterIt {
            what: ObjRef::Triggering,
        })
    }

    pub(super) fn counter_trigger_spell(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("Defined");
        if rd.get("Destination").is_some_and(|d| d != "Graveyard") {
            self.block("param:Counter.Destination");
            return None;
        }
        Some(Effect::CounterIt {
            what: ObjRef::Triggering,
        })
    }

    pub(super) fn copy_targeted_spells(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
    ) -> Option<Effect> {
        rd.get("TargetMin");
        rd.get("TargetMax");
        rd.get("TargetType");
        rd.get("TgtPrompt");
        rd.get("MayChooseTarget");
        let filter = self.spell_target(rd.get("ValidTgts")?, api, false)?;
        self.append_targets(chain, filter, 0, 1)?;
        chain.groups.last_mut().expect("optional group").variable =
            Some(card_model::VariableTargets::AnyNumber);
        Some(Effect::CopyTargetedSpells)
    }

    pub(super) fn copy_controlled_stack(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        if rd.get("MayChooseTarget") != Some("True") || rd.get("IgnoreFreeze") != Some("True") {
            self.block("CopySpellAbility:unsupported stack group");
            return None;
        }
        Some(Effect::CopyControlledStack {
            abilities: rd.get("Defined") == Some("ValidStack Ability.YouCtrl+otherAbility"),
        })
    }

    pub(super) fn copy_for_each_target(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        rd.get("Defined");
        let group = rd.get("CopyForEachCanTarget")?;
        let (affected, by_caster) = match rd.get("Controller") {
            Some("You") => (self.selector(group)?, false),
            Some("TriggeredActivator") if group.ends_with(".ControlledBy TriggeredActivator") => {
                let kind = group.strip_suffix(".ControlledBy TriggeredActivator")?;
                (self.selector(&format!("{kind}.YouCtrl"))?, true)
            }
            Some("TriggeredSpellAbilityController") if group.ends_with(".inZoneBattlefield") => (
                self.selector(group.strip_suffix(".inZoneBattlefield")?)?,
                true,
            ),
            _ => {
                self.block("CopySpellAbility:copier for a target group");
                return None;
            }
        };
        Some(Effect::CopySpellForEach {
            affected,
            by_caster,
        })
    }

    pub(super) fn copy_spell_link(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        condition: &Option<Condition>,
        unless: (Option<&str>, Option<&str>, bool),
        link: Link<'_>,
    ) -> Option<Effect> {
        let Link {
            kind,
            triggered,
            root,
        } = link;
        let controller = rd.get("Controller");
        for k in [
            "CopyForEachCanTarget",
            "DefinedTarget",
            "SingleChoice",
            "RememberCopies",
            "IgnoreFreeze",
            "Epic",
            "UseOriginalHost",
            "RememberNewCard",
            "ChooseOnlyOne",
        ] {
            if rd.rec.get(k).is_some() {
                self.block(format!("param:CopySpellAbility.{k}"));
                return None;
            }
        }
        let optional = match rd.get("Optional") {
            None => false,
            Some("True")
                if (rd.rec.get("Defined") == Some("Parent")
                    || (self.in_trigger
                        && self.trig.spell
                        && rd.rec.get("Defined") == Some("TriggeredSpellAbility")
                        && controller == Some("You")
                        && unless.0.is_some()
                        && unless.1 == Some("TriggeredActivator")
                        && !unless.2))
                    && rd.rec.get("ValidTgts").is_none() =>
            {
                true
            }
            Some(_) => {
                self.block("param:CopySpellAbility.Optional");
                return None;
            }
        };
        let new_targets = match rd.get("MayChooseTarget") {
            None => false,
            Some("True") => true,
            Some(_) => {
                self.block("param:CopySpellAbility.MayChooseTarget");
                return None;
            }
        };
        let count = match rd.get("Amount") {
            None => Some(Amount::Fixed(1)),
            Some(a) => self.amount(a, chain),
        };
        let except = self.copy_except(rd);
        let what = match (rd.get("ValidTgts"), rd.get("Defined")) {
            (Some(valid), _) => {
                rd.get("TgtPrompt");
                let filter = match (rd.get("TargetType"), valid) {
                    (Some("Spell"), "Card") => Some(TargetFilter::Spell),
                    (Some("Spell"), text)
                    | (None, text @ ("Instant,Sorcery" | "Instant.YouCtrl,Sorcery.YouCtrl")) => {
                        self.spell_target(text, "CopySpellAbility", true)
                    }
                    (Some("Activated,Triggered,Instant,Sorcery"), "Card,Emblem") => {
                        Some(TargetFilter::InstantSorceryOrAbility)
                    }
                    (Some("Activated.YouCtrl,Triggered.YouCtrl"), "Card.Colorless,Emblem") => {
                        Some(TargetFilter::YourAbilityFromColorless)
                    }
                    (
                        Some("Activated.YouCtrl,Triggered.YouCtrl"),
                        "Card.Legendary+Other+!IsCommander",
                    ) => Some(TargetFilter::YourAbilityFromOtherLegendaryNoncommander),
                    (
                        Some("Activated.YouCtrl,Triggered.YouCtrl"),
                        name @ ("Enchantment" | "Artifact" | "Card.Creature"),
                    ) => {
                        let kind = card_type(name.strip_prefix("Card.").unwrap_or(name))?;
                        Some(TargetFilter::YourAbilityFrom(kind))
                    }
                    (Some(kind), "Card" | "Card,Emblem") => {
                        let (mut activated, mut triggered, mut yours) = (false, false, None);
                        for k in kind.split(',') {
                            let (head, mine) = match k.strip_suffix(".YouCtrl") {
                                Some(h) => (h, true),
                                None => (k, false),
                            };
                            match head {
                                "Activated" => activated = true,
                                "Triggered" => triggered = true,
                                _ => {
                                    self.block(format!(
                                        "CopySpellAbility:TargetType {}",
                                        shape(kind)
                                    ));
                                    return None;
                                }
                            }
                            if yours.is_some_and(|y| y != mine) {
                                self.block("CopySpellAbility:TargetType mixed");
                                return None;
                            }
                            yours = Some(mine);
                        }
                        Some(TargetFilter::AbilityOnStack {
                            activated,
                            triggered,
                            yours: yours.unwrap_or(false),
                            from_cards: false,
                        })
                    }
                    (kind, _) => {
                        self.block(format!(
                            "CopySpellAbility:TargetType {} ValidTgts {}",
                            kind.map(shape).unwrap_or_else(|| "?".into()),
                            shape(valid)
                        ));
                        None
                    }
                };
                chain.targets.push(self.targeting_filter(rd, filter?)?);
                Some(ObjRef::Target(chain.targets.len() as u8 - 1))
            }
            // D-1402. Copy the same spell after the first retargeting.
            (None, Some("Targeted"))
                if !root
                    && kind == "DB"
                    && self.in_spell
                    && matches!(
                        chain.effects.as_slice(),
                        [Effect::ChangeTargets {
                            what: TargetRef::Target(0),
                            single: false
                        }]
                    )
                    && matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::SpellMatching(_)
                            | TargetFilter::OnStack {
                                abilities: false,
                                ..
                            }]
                    )
                    && chain.groups.is_empty() =>
            {
                chain.refers_to_targets.set(true);
                Some(ObjRef::Target(0))
            }
            // CR 707.10. This is the resolving spell, not its target.
            // A mandatory recursive copy needs a positive cast guard.
            // D-477. Another player's explicit choice can end a chain.
            (None, Some("Parent"))
                if self.in_spell
                    && !self.in_effect
                    && !self.in_trigger
                    && !root
                    && kind == "DB"
                    && (matches!(
                        &condition,
                        Some(Condition::SpellWasCast {
                            test: card_model::CastTest { negated: false, .. },
                            ..
                        })
                    ) || optional
                        && matches!(
                            controller,
                            Some("TargetedController" | "TargetedPlayer" | "TargetedOrController")
                        )
                        && chain.targets.len() == 1
                        && chain.groups.is_empty()) =>
            {
                Some(ObjRef::This)
            }
            // "Copy that spell" of a "whenever … casts" trigger.
            (None, Some("TriggeredSpellAbility"))
                if self.in_trigger
                    && self.trig.cast_this
                    && self.granting == 0
                    && ((self.has_x_cost && count == Some(Amount::X))
                    || count == Some(Amount::CommanderCasts)
                    // D-2405. A copy placed directly on the stack
                    // neither triggers nor contributes another cast.
                    || (new_targets && controller.is_none()
                        && except.as_ref().is_some_and(Vec::is_empty)
                        && count == Some(Amount::X)
                        && chain.x.as_ref().is_some_and(|(_, amount)|
                            *amount == Self::other_instant_sorcery_count()))
                    // D-1828. A single cast trigger can copy
                    // its own spell. A copy isn't cast (CR 707.10).
                    // A token made directly as a nonlegendary
                    // copy is a different instruction.
                    || (count == Some(Amount::Fixed(1)) && except.as_ref().is_some_and(Vec::is_empty))) =>
            {
                Some(ObjRef::This)
            }
            (None, Some("TriggeredSpellAbility")) if self.in_trigger && self.trig.spell => {
                Some(ObjRef::Triggering)
            }
            (None, d) => {
                self.block(format!(
                    "CopySpellAbility:Defined {}",
                    d.map(shape).unwrap_or_else(|| "?".into())
                ));
                None
            }
        };
        let what = what?;
        let copier = match controller {
            None | Some("You") => None,
            Some("TargetedOrController")
                if what == ObjRef::This
                    && optional
                    && matches!(unless, (Some(_), Some("TargetedOrController"), true))
                    && rd.rec.get("UnlessSwitched") == Some("True") =>
            {
                Some(self.one_player(
                    "TargetedOrController",
                    chain,
                    triggered,
                    "param:CopySpellAbility.Controller ",
                )?)
            }
            Some("TargetedPlayer")
                if what == ObjRef::This
                    && matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::Player | TargetFilter::Opponent]
                    ) =>
            {
                chain.refers_to_targets.set(true);
                Some(PlayerRef::Target(0))
            }
            Some("TargetedController")
                if matches!(what, ObjRef::This | ObjRef::Target(0))
                    && matches!(
                        chain.targets.as_slice(),
                        [TargetFilter::Permanent(_)
                            | TargetFilter::Creature
                            | TargetFilter::Spell
                            | TargetFilter::SpellMatching(_)
                            | TargetFilter::OnStack {
                                abilities: false,
                                ..
                            }]
                    ) =>
            {
                Some(self.named_player("TargetedController", chain, triggered)?)
            }
            Some("NonTriggeredCardController")
                if what == ObjRef::Triggering
                    && self.trig.spell
                    && triggered
                    && root
                    && !optional
                    && !self.in_effect
                    && !self.in_delayed
                    && rd.rec.get("SubAbility").is_none() =>
            {
                Some(PlayerRef::ExceptCaster)
            }
            Some("TriggeredCardController") if what == ObjRef::Triggering && self.trig.spell => {
                Some(self.named_player("TriggeredCardController", chain, true)?)
            }
            _ => {
                self.block("param:CopySpellAbility.Controller");
                return None;
            }
        }
        .filter(|p| *p != PlayerRef::You);
        let uncopyable = match rd.get("CantCopy") {
            None => false,
            Some("True")
                if root
                    && kind == "AB"
                    && !triggered
                    && !self.in_trigger
                    && !self.in_spell
                    && !optional
                    && rd.rec.get("SubAbility").is_none() =>
            {
                true
            }
            _ => {
                self.block("param:CopySpellAbility.CantCopy");
                return None;
            }
        };
        let copy = Effect::CopySpell {
            haste_and_sacrifice: None,
            uncopyable,
            copier,
            what,
            count: count?,
            new_targets,
            except: except?,
        };
        Some(match (optional, copier) {
            (true, Some(who)) => Effect::PlayerMay {
                who,
                effect: Box::new(copy),
            },
            (true, None) => Effect::May(Box::new(copy)),
            (false, _) => copy,
        })
    }
}
