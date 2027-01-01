//! Track the cards eligible to be cast from a graveyard and the
//! replacement that applies when the spell leaves the stack.

use super::{Chain, Rd, Record, Tx, require_fields};
use card_model::{
    AbilityDef, Amount, Body, CardType, Cmp, Condition, CounterKind, DelayWindow, Effect, Mode,
    ObjRef, PlaySource, PlayerRef, PlayerRule, ReplaceWith, Replaces, Selector, TargetFilter,
    Trigger, Who,
};

impl<'a> Tx<'a> {
    /// D-1236, D-1848. A permission creates an entry replacement
    /// for each successful cast, identified by the spell object.
    pub(super) fn finality_replacement(&mut self, replacement: &str) -> Option<u16> {
        let entry = self.sub(replacement)?;
        let counter = entry.get("ReplaceWith")?;
        require_fields(
            entry,
            &[
                ("Event", "Moved"),
                ("Origin", "Stack"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.IsRemembered"),
                ("ReplaceWith", counter),
                ("ReplacementResult", "Updated"),
            ],
        )?;
        let apply = self.sub(counter)?;
        let end = apply.get("SubAbility")?;
        require_fields(
            apply,
            &[
                ("DB", "PutCounter"),
                ("ETB", "True"),
                ("Defined", "ReplacedCard"),
                ("CounterType", "FINALITY"),
                ("CounterNum", "1"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Self"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
            ],
        )?;
        let replacement = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Replacement {
            replaces: Replaces::RememberedEnters {
                per_command_cast: false,
            },
            with: ReplaceWith::EntersWithCounters {
                kind: CounterKind::FINALITY,
                n: 1,
            },
        });
        Some(replacement)
    }

    /// D-1236. The marker and type are applied to the particular
    /// spell cast using the permission, not the card at activation.
    pub(super) fn graveyard_creature_finality(&mut self, first: &'a Record) -> Option<Mode> {
        let permission = first.get("StaticAbilities")?;
        let trigger = first.get("Triggers")?;
        require_fields(
            first,
            &[
                ("AB", "Effect"),
                ("Cost", first.get("Cost")?),
                ("StaticAbilities", permission),
                ("Triggers", trigger),
            ],
        )?;
        let permission = self.sub(permission)?;
        let scope = if permission.get("RaiseCost").is_some() {
            self.forage_finality(permission, trigger)?
        } else {
            self.single_creature_finality(permission, trigger)?
        };
        let rule = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::You,
            only_if: None,
            rule: PlayerRule::ZoneSpell(scope),
        });
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Lasting {
                abilities: vec![rule],
                about: None,
                until_end_of_turn: true,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        })
    }

    /// D-2230. Every cast using this rule forages and receives
    /// its own external entry replacement, with no one-use limit.
    fn forage_finality(
        &mut self,
        permission: &'a Record,
        trigger: &str,
    ) -> Option<card_model::ZoneSpell> {
        require_fields(
            permission,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Creature.nonLand+YouOwn"),
                ("MayPlay", "True"),
                ("RaiseCost", "Forage"),
                ("AffectedZone", "Graveyard"),
            ],
        )?;
        let cast = self.sub(trigger)?;
        let next = cast.get("Execute")?;
        require_fields(
            cast,
            &[
                ("Mode", "SpellCast"),
                ("Static", "True"),
                ("ValidCard", "Card.CastSa Spell.MayPlaySource"),
                ("TriggerZones", "Command"),
                ("Execute", next),
            ],
        )?;
        let grant = self.sub(next)?;
        let replacement = grant.get("ReplacementEffects")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("ReplacementEffects", replacement),
                ("RememberObjects", "TriggeredCard"),
            ],
        )?;
        Some(card_model::ZoneSpell::GraveyardCreatureForage {
            replacement: self.finality_replacement(replacement)?,
        })
    }

    fn single_creature_finality(
        &mut self,
        permission: &'a Record,
        trigger: &str,
    ) -> Option<card_model::ZoneSpell> {
        require_fields(
            permission,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Creature.nonLand+YouOwn"),
                ("MayPlay", "True"),
                ("MayPlayLimit", "1"),
                ("AffectedZone", "Graveyard"),
            ],
        )?;
        let cast = self.sub(trigger)?;
        let next = cast.get("Execute")?;
        require_fields(
            cast,
            &[
                ("Mode", "SpellCast"),
                ("Static", "True"),
                ("ValidSA", "Spell.MayPlaySource"),
                ("ValidActivatingPlayer", "You"),
                ("OneOff", "True"),
                ("TriggerZones", "Command"),
                ("Execute", next),
            ],
        )?;
        let grant = self.sub(next)?;
        let replacement = grant.get("ReplacementEffects")?;
        let change = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("ReplacementEffects", replacement),
                ("RememberObjects", "TriggeredCard"),
                ("SubAbility", change),
            ],
        )?;
        let add = self.sub(change)?;
        let kind = card_model::CreatureType::named(add.get("Types")?)?;
        require_fields(
            add,
            &[
                ("DB", "Animate"),
                ("Defined", "TriggeredCardLKICopy"),
                ("Types", kind.name()),
                ("Duration", "Permanent"),
            ],
        )?;
        let replacement = self.finality_replacement(replacement)?;
        Some(card_model::ZoneSpell::GraveyardCreatureFinality { kind, replacement })
    }

    /// D-2523. Verify the whole permission, delayed cast trigger
    /// and LKI grant before installing either part in the catalog.
    pub(super) fn graveyard_cast_activations(&mut self, first: &'a Record) -> Option<Mode> {
        let play = first.get("StaticAbilities")?;
        let watch = first.get("Triggers")?;
        let mut fields = vec![
            ("AB", "Effect"),
            ("Cost", first.get("Cost")?),
            ("ValidTgts", "Creature"),
            ("TgtZone", "Graveyard"),
            ("StaticAbilities", play),
            ("Triggers", watch),
            ("RememberObjects", "Targeted"),
            ("ExileOnMoved", "Graveyard"),
        ];
        // A display name for the effect in the command zone.
        if let Some(name) = first.get("Name") {
            fields.push(("Name", name));
        }
        require_fields(first, &fields)?;
        require_fields(
            self.sub(play)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Graveyard"),
            ],
        )?;
        let trigger = self.sub(watch)?;
        let execute = trigger.get("Execute")?;
        require_fields(
            trigger,
            &[
                ("Mode", "SpellCast"),
                ("ValidCard", "Card.IsRemembered+nonLand"),
                ("Execute", execute),
            ],
        )?;
        let action = self.sub(execute)?;
        let gain = action.get("StaticAbilities")?;
        require_fields(
            action,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "TriggeredCard"),
                ("StaticAbilities", gain),
            ],
        )?;
        require_fields(
            self.sub(gain)?,
            &[
                ("Mode", "Continuous"),
                ("AffectedDefined", "EffectSource"),
                ("GainsAbilitiesOfDefined", "RememberedLKI"),
            ],
        )?;
        let permission = u16::try_from(self.granted.len()).ok()?;
        let delayed = permission.checked_add(1)?;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::ZoneSpell(card_model::ZoneSpell::RememberedGraveyardCard),
            only_if: None,
        });
        self.granted.push(AbilityDef::graveyard_cast_watch());
        Some(Mode::graveyard_cast_with_activations(permission, delayed))
    }

    /// D-2015. CR 400.7h. The stack replacement and the initial
    /// graveyard permission both refer to the very same target.
    pub(super) fn linked_target_graveyard_spell(&mut self, first: &'a Record) -> Option<Mode> {
        let play = first.get("StaticAbilities")?;
        let next = first.get("SubAbility")?;
        let mut fields = vec![
            ("AB", "Effect"),
            ("Cost", first.get("Cost")?),
            ("ValidTgts", "Instant.YouCtrl,Sorcery.YouCtrl"),
            ("TgtZone", "Graveyard"),
            ("RememberObjects", "Targeted"),
            ("StaticAbilities", play),
            ("ExileOnMoved", "Graveyard"),
            ("SubAbility", next),
        ];
        if first.get("Planeswalker").is_some() {
            fields.push(("Planeswalker", "True"));
        }
        require_fields(first, &fields)?;
        require_fields(
            self.sub(play)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("Affected", "Card.IsRemembered+nonLand"),
                ("AffectedZone", "Graveyard"),
            ],
        )?;
        let watch = self.sub(next)?;
        let replace = watch.get("ReplacementEffects")?;
        require_fields(
            watch,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Targeted"),
                ("ExileOnMoved", "Stack"),
                ("ReplacementEffects", replace),
            ],
        )?;
        self.check_spell_exile(replace, true)?;
        let mut chain = Chain::default();
        self.target(&Rd::new(first, "Effect"), &mut chain, true)?;
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: self.install_spell_exile(Some(ObjRef::Target(0)), |exile| {
                card_model::ZoneSpell::GraveyardTargetThisTurn { exile }
            }),
        })
    }

    pub(super) fn target_graveyard_spell(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
    ) -> Option<Effect> {
        if rd.get("TgtZone") != Some("Graveyard")
            || rd.get("RememberObjects") != Some("Targeted")
            || rd.rec.get("ValidTgts") != Some("Instant.YouOwn,Sorcery.YouOwn")
            || rd.rec.get("SubAbility").is_some()
            || self.in_trigger
            || !chain.targets.is_empty()
            || self.target(rd, chain, true) != Some(0)
            || !chain.groups.is_empty()
            || chain.targets.len() != 1
        {
            return None;
        }
        let play = self.sub(rd.get("StaticAbilities")?)?;
        require_fields(
            play,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Graveyard"),
            ],
        )?;
        let rule = self.sub(rd.get("ReplacementEffects")?)?;
        let change = rule.get("ReplaceWith")?;
        require_fields(
            rule,
            &[
                ("Event", "Moved"),
                ("ValidCard", "Card.IsRemembered"),
                ("Destination", "Graveyard"),
                ("ReplaceWith", change),
            ],
        )?;
        require_fields(
            self.sub(change)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "ReplacedCard"),
                ("Origin", "All"),
                ("Destination", "Exile"),
            ],
        )?;
        Some(self.install_spell_exile(Some(ObjRef::Target(0)), |exile| {
            card_model::ZoneSpell::GraveyardTargetThisTurn { exile }
        }))
    }

    /// D-2182. The entry trigger's OptionalDecider already wraps the
    /// payment in a May. Optional here belongs only to the later cast.
    pub(super) fn paid_graveyard_spell(&mut self, first: &'a Record) -> Option<Body> {
        let key = first.get("Execute")?;
        require_fields(
            first,
            &[("AB", "ImmediateTrigger"), ("Cost", "X"), ("Execute", key)],
        )?;
        let cast = self.sub(key)?;
        let cards = cast.get("ValidTgts")?;
        if !matches!(
            cards,
            "Instant.cmcEQX,Sorcery.cmcEQX" | "Sorcery.cmcEQX,Instant.cmcEQX"
        ) || self.svar("X")? != "Count$xPaid"
        {
            return None;
        }
        require_fields(
            cast,
            &[
                ("DB", "Play"),
                ("TgtZone", "Graveyard"),
                ("WithoutManaCost", "True"),
                ("ValidSA", "Spell"),
                ("ValidTgts", cards),
                ("Optional", "True"),
                ("ReplaceGraveyard", "Exile"),
            ],
        )?;
        let exile = self.granted.len() as u16;
        self.granted.push(AbilityDef::Replacement {
            replaces: Replaces::RememberedSpellToGraveyard,
            with: ReplaceWith::Exile,
        });
        let ability = self.granted.len() as u16;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::Reflexive,
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: vec![TargetFilter::paid_graveyard_spell()],
                groups: Vec::new(),
                effect: Effect::PlayNow {
                    from: card_model::PlaySource::GraveyardTargets { exile },
                    cast_only: true,
                    spells: Vec::new(),
                    free: true,
                    optional: true,
                    count: Some(1),
                },
            }),
        });
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DelayedTrigger {
                ability,
                window: DelayWindow::PaidX(None),
                player: None,
                amount: None,
                objects: None,
                one: false,
                every_time: false,
            },
        }))
    }

    /// CR 611.2c, 614.1. Require the matching stack-only
    /// replacement and bind it just to casts through this permission.
    pub(super) fn any_graveyard_spells(
        &mut self,
        permission: &str,
        replacement: &str,
    ) -> Option<Effect> {
        let play = self.sub(permission)?;
        require_fields(
            play,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.Instant,Card.Sorcery"),
                ("AffectedZone", "Graveyard"),
                ("MayPlay", "True"),
            ],
        )?;
        self.grant_spell_exile(replacement, false)
    }

    /// D-975. CR 400.7h,j. The same resolution exiles the card
    /// and binds the permission and the spell's replacement.
    pub(super) fn cast_exiled_with_replacement(&mut self, first: &'a Record) -> Option<Mode> {
        if self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        let give = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("ValidTgts", "Instant.OppOwn,Sorcery.OppOwn"),
                ("RememberChanged", "True"),
                ("SubAbility", give),
            ],
        )?;
        let effect = self.sub(give)?;
        let play = effect.get("StaticAbilities")?;
        let next = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Remembered"),
                ("StaticAbilities", play),
                ("ExileOnMoved", "Exile"),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(play)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("MayPlayIgnoreType", "True"),
                ("Affected", "Card.nonLand+IsRemembered"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let track = self.sub(next)?;
        let replacement = track.get("ReplacementEffects")?;
        let clean = track.get("SubAbility")?;
        require_fields(
            track,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Remembered"),
                ("ExileOnMoved", "Stack"),
                ("ReplacementEffects", replacement),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut chain = Chain::default();
        let target = self.target(&Rd::new(first, "ChangeZone"), &mut chain, true)?;
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::CardInGraveyard {
                whose: Who::Opponent,
                ..
            }]
        ) {
            return None;
        }
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Exile {
                    what: ObjRef::Target(target),
                })),
                self.grant_spell_exile(replacement, true)?,
            ]),
        })
    }

    pub(super) fn chosen_graveyard_spell(&mut self, first: &'a Record) -> Option<Mode> {
        let amount = first.get("Amount")?;
        let choose = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Surveil"),
                ("Amount", amount),
                ("SubAbility", choose),
            ],
        )?;
        let amount = amount.parse::<u32>().ok().filter(|&n| n > 0)?;
        let action = self.sub(choose)?;
        let effect = action.get("SubAbility")?;
        require_fields(
            action,
            &[
                ("DB", "ChooseCard"),
                ("Choices", "Instant.YouCtrl,Sorcery.YouCtrl"),
                ("ChoiceZone", "Graveyard"),
                ("Mandatory", "True"),
                ("SubAbility", effect),
            ],
        )?;
        let grant = self.sub(effect)?;
        let play = grant.get("StaticAbilities")?;
        let replace = grant.get("ReplacementEffects")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "ChosenCard"),
                ("StaticAbilities", play),
                ("ExileOnMoved", "Stack"),
                ("ReplacementEffects", replace),
            ],
        )?;
        require_fields(
            self.sub(play)?,
            &[
                ("Mode", "Continuous"),
                ("MayPlay", "True"),
                ("Affected", "Card.IsRemembered+nonLand"),
                ("AffectedZone", "Graveyard"),
            ],
        )?;
        self.check_spell_exile(replace, true)?;
        let lasting = self.install_spell_exile(Some(ObjRef::Noted), |exile| {
            card_model::ZoneSpell::GraveyardTargetThisTurn { exile }
        });
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Surveil {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(amount),
                },
                Effect::Note(Box::new(Effect::graveyard_spell_choice())),
                lasting,
            ]),
        })
    }

    fn check_spell_exile(&mut self, replacement: &str, remembered: bool) -> Option<()> {
        let rule = self.sub(replacement)?;
        let move_name = rule.get("ReplaceWith")?;
        require_fields(
            rule,
            &[
                ("Event", "Moved"),
                if remembered {
                    ("ValidCard", "Card.IsRemembered")
                } else {
                    ("ValidLKI", "Card.CastSa Spell.MayPlaySource")
                },
                ("Origin", "Stack"),
                ("Destination", "Graveyard"),
                ("ReplaceWith", move_name),
            ],
        )?;
        let redirect = self.sub(move_name)?;
        require_fields(
            redirect,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "ReplacedCard"),
                ("Origin", "Stack"),
                ("Destination", "Exile"),
            ],
        )?;
        Some(())
    }

    fn grant_spell_exile(&mut self, replacement: &str, exiled: bool) -> Option<Effect> {
        self.check_spell_exile(replacement, exiled)?;
        Some(
            self.install_spell_exile(exiled.then_some(ObjRef::Noted), |exile| {
                if exiled {
                    card_model::ZoneSpell::ExiledThisTurn { exile }
                } else {
                    card_model::ZoneSpell::AnyGraveyardSpellsThisTurn { exile }
                }
            }),
        )
    }

    fn install_spell_exile(
        &mut self,
        about: Option<ObjRef>,
        scope: impl FnOnce(u16) -> card_model::ZoneSpell,
    ) -> Effect {
        let exile = self.granted.len() as u16;
        self.granted.push(AbilityDef::Replacement {
            replaces: Replaces::RememberedSpellToGraveyard,
            with: ReplaceWith::Exile,
        });
        let grant = self.granted.len() as u16;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::ZoneSpell(scope(exile)),
            only_if: None,
        });
        Effect::Lasting {
            abilities: vec![grant],
            about,
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        }
    }

    /// D-870. The return and the subsequent rule refer to the same
    /// permanent. Its name and owner are captured before the zone change.
    pub(super) fn returned_name_restriction(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Hand"),
                ("ValidTgts", "Creature.OppCtrl"),
                ("RememberLKI", "True"),
                ("SubAbility", next),
            ],
        )?;
        let effect = self.sub(next)?;
        let ban = effect.get("StaticAbilities")?;
        let clear = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("Duration", "UntilYourNextTurn"),
                ("StaticAbilities", ban),
                ("RememberObjects", "RememberedLKI & RememberedOwner"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(ban)?,
            &[
                ("Mode", "CantBeCast"),
                ("ValidCard", "Card.nonLand+sharesNameWith RememberedLKI"),
                ("Caster", "Player.IsRemembered"),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let rule = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(card_model::returned_name_ban());
        Some(Mode {
            targets: vec![TargetFilter::Permanent(vec![Selector {
                controller: Who::Opponent,
                types: vec![CardType::Creature],
                ..Selector::default()
            }])],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::ReturnToHand {
                    what: ObjRef::Target(0),
                },
                Effect::RestrictReturnedName { rule },
            ]),
        })
    }

    /// D-466. A targeted play is conditional at resolution. Only its
    /// successful cast imposes the follow-up rule on the activator.
    pub(super) fn first_spell_from_graveyard(&mut self, first: &'a Record) -> Option<Mode> {
        let count = first.get("ConditionCheckSVar")?;
        let grant = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "Play"),
                ("Cost", first.get("Cost")?),
                ("ValidSA", "Spell"),
                ("SorcerySpeed", "True"),
                ("ConditionCheckSVar", count),
                ("ConditionSVarCompare", "EQ0"),
                ("TgtZone", "Graveyard"),
                ("ValidTgts", "Permanent.nonLand+YouOwn"),
                ("RememberPlayed", "True"),
                ("Optional", "True"),
                ("SubAbility", grant),
            ],
        )?;
        if self.svar(count)? != "Count$ThisTurnCast_Card.YouCtrl" {
            return None;
        }
        let record = self.sub(grant)?;
        let limit = record.get("StaticAbilities")?;
        let clear = record.get("SubAbility")?;
        require_fields(
            record,
            &[
                ("DB", "Effect"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("StaticAbilities", limit),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(limit)?,
            &[
                ("Mode", "CantBeCast"),
                ("ValidCard", "Card"),
                ("Caster", "You"),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut chain = Chain::default();
        let slot = self.target(&Rd::new(first, "Play"), &mut chain, true)?;
        let test = Condition::Compare {
            amount: self.cast_this_turn("Card.YouCtrl")?,
            cmp: Cmp::Exactly,
            n: 0,
        };
        let index = self.granted.len() as u16;
        self.granted.push(AbilityDef::PlayerRule {
            who: Who::You,
            rule: PlayerRule::CantCast {
                spells: Vec::new(),
                from: Vec::new(),
                more_than: None,
                unless_sorcery_timing: false,
            },
            only_if: None,
        });
        let cast = Effect::PlayNow {
            from: PlaySource::Objects(ObjRef::Target(slot)),
            cast_only: true,
            spells: Vec::new(),
            free: false,
            optional: true,
            count: Some(1),
        };
        let stop = Effect::Lasting {
            abilities: vec![index],
            about: None,
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        };
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::If {
                test,
                then: Box::new(Effect::IfDone {
                    first: Box::new(cast),
                    then: Box::new(stop),
                }),
            },
        })
    }
}
