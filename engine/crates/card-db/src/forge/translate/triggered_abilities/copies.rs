//! Copies of triggers, activated abilities, spells and permanents.

use super::super::{Record, Tx, mana_cost, positive_keyword_number, require_fields};
use card_model::{
    AbilityDef, Amount, AttackCheck, Attacked, Body, CardType, Condition, CopyExcept, CopyWhat,
    Cost, DelayWindow, Effect, Keyword, Mode, ObjFilter, ObjRef, PlayerRef, Trigger, TriggerStep,
    Who,
};

impl<'a> Tx<'a> {
    /// D-1073. The event is another ability triggering. Only
    /// the source creature's own attack or entry qualifies.
    pub(super) fn copy_creature_trigger(
        &mut self,
        rec: &'a Record,
    ) -> Option<(&'a str, AbilityDef)> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let exec = rec.get("Execute")?;
        let source = rec.get("ValidSource")?;
        let by = match source {
            "Creature.YouCtrl" => Who::You,
            "Creature.OppCtrl" => Who::Opponent,
            _ => return None,
        };
        let mode = rec.get("ValidMode")?;
        let mut fields = vec![
            ("Mode", "AbilityTriggered"),
            ("TriggerZones", "Battlefield"),
            ("ValidMode", mode),
            ("Execute", exec),
            ("ValidSource", source),
            ("TriggeredOwnAbility", "True"),
        ];
        let entering = match mode {
            "ChangesZone,ChangesZoneAll" => {
                fields.push(("ValidDestination", "Battlefield"));
                true
            }
            "Attacks,AttackersDeclared,AttackersDeclaredOneTarget" => false,
            _ => return None,
        };
        require_fields(rec, &fields)?;
        let mut copy = self.sub(exec)?;
        let mut fields = vec![
            ("DB", "CopySpellAbility"),
            ("Defined", "TriggeredSpellAbility"),
            ("Optional", "True"),
            ("MayChooseTarget", "True"),
        ];
        let threshold = if copy.head() == Some(("DB", "PutCounter")) {
            let kind = copy.get("CounterType")?;
            let sub = copy.get("SubAbility")?;
            require_fields(
                copy,
                &[
                    ("DB", "PutCounter"),
                    ("Defined", "Self"),
                    ("CounterType", kind),
                    ("CounterNum", "1"),
                    ("SubAbility", sub),
                ],
            )?;
            copy = self.sub(sub)?;
            let condition = copy.get("ConditionPresent")?;
            let (n, name) = condition
                .strip_prefix("Card.Self+counters_GE")?
                .split_once('_')?;
            let n = n.parse::<u32>().ok().filter(|n| *n > 1)?;
            if name != kind {
                return None;
            }
            fields.push(("ConditionPresent", condition));
            Some((self.counter_kind(Some(kind))?, n))
        } else {
            None
        };
        require_fields(copy, &fields)?;
        Some((
            exec,
            card_model::copy_creature_trigger(entering, by, threshold),
        ))
    }

    pub(in super::super) fn copy_triggering_action(sub: &Record) -> Option<Effect> {
        require_fields(
            sub,
            &[
                ("DB", "CopySpellAbility"),
                ("Defined", "TriggeredSpellAbility"),
                ("MayChooseTarget", "True"),
            ],
        )?;
        Some(Effect::copy_triggering_spell_or_ability())
    }

    /// D-599, D-605. The triggered object is the activated ability
    /// on the stack. A stated cost is paid at resolution.
    pub(super) fn copy_activation(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
            || rec.get("Mode") != Some("AbilityCast")
            || !self.oracle_says("you may choose new targets for the copy")
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        let mut fields = vec![
            ("Mode", "AbilityCast"),
            ("ValidSA", "SpellAbility.!ManaAbility"),
            ("TriggerZones", "Battlefield"),
            ("Execute", exec),
        ];
        let when=match rec.get("ValidCard"){
            Some(valid@"Creature.EquippedBy+inRealZoneBattlefield") if self.equipment
              && self.oracle_says("whenever an ability of equipped creature is activated, if it isn't a mana ability,")=>{
                fields.extend([("ValidCard",valid),("OptionalDecider","You")]);
                Trigger::ActivateEquipped
            }
            Some("Artifact") if self.oracle_says("whenever you activate an ability of an artifact, if it isn't a mana ability,")=>{
                fields.extend([("ValidCard","Artifact"),("ValidActivatingPlayer","You")]);
                Trigger::ActivatePermanent{by:Who::You,of:vec![CardType::Artifact]}
            }
            None if rec.get("OptionalDecider").is_none() && self.oracle_says("whenever you activate an ability that isn't a mana ability, copy it.") => {
                fields.push(("ValidActivatingPlayer", "You"));
                Trigger::ActivateNonmana
            }
            None=>{
                fields.extend([("ValidActivatingPlayer","You"),("OptionalDecider","You")]);
                Trigger::ActivateNonmana
            }
            _=>return None,
        };
        require_fields(rec, &fields)?;
        let copy = self.sub(exec)?;
        let make = Effect::CopySpell {
            haste_and_sacrifice: None,
            uncopyable: false,
            copier: None,
            what: ObjRef::Triggering,
            count: Amount::Fixed(1),
            new_targets: true,
            except: Vec::new(),
        };
        let effect = if let Some(cost) = copy.get("Cost") {
            if when == Trigger::ActivateNonmana && rec.get("OptionalDecider").is_none() {
                return None;
            }
            require_fields(
                copy,
                &[
                    ("AB", "CopySpellAbility"),
                    ("Cost", cost),
                    ("Defined", "TriggeredSpellAbility"),
                    ("MayChooseTarget", "True"),
                ],
            )?;
            if !(positive_keyword_number(cost).is_some()
                || matches!(cost, "W" | "U" | "B" | "R" | "G"))
                || !self.oracle_says(
                    &format!("you may pay {{{cost}}}. if you do, copy that ability.")
                        .to_lowercase(),
                )
            {
                return None;
            }
            Effect::Pay {
                who: PlayerRef::You,
                cost: self.cost(cost)?,
                paid: Box::new(make),
                unpaid: Box::new(Effect::Seq(Vec::new())),
            }
        } else {
            // Forge also uses OptionalDecider for choosing new
            // targets. The instruction to copy is mandatory here.
            require_fields(
                copy,
                &[
                    ("DB", "CopySpellAbility"),
                    ("Defined", "TriggeredSpellAbility"),
                    ("MayChooseTarget", "True"),
                ],
            )?;
            match when {
                Trigger::ActivateEquipped
                    if self.oracle_says("if it isn't a mana ability, copy that ability.") => {}
                Trigger::ActivateNonmana if rec.get("OptionalDecider").is_none() => {}
                _ => return None,
            }
            make
        };
        Some((
            exec,
            AbilityDef::Triggered {
                when,
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect,
                }),
            },
        ))
    }

    /// D-1840. Preserve the sacrificed permanent's copiable values,
    /// then remember only the tokens that were actually created.
    pub(super) fn temporary_sacrifice_copy(
        &mut self,
        rec: &Record,
        exec: &str,
        r: &'a Record,
    ) -> Option<Body> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        require_fields(
            rec,
            &[
                ("Mode", "Sacrificed"),
                ("ValidCard", rec.get("ValidCard")?),
                ("ValidPlayer", "You"),
                ("Execute", exec),
                ("TriggerZones", "Battlefield"),
            ],
        )?;
        let delay = r.get("SubAbility")?;
        require_fields(
            r,
            &[
                ("DB", "CopyPermanent"),
                ("Defined", "TriggeredCardLKICopy"),
                ("PumpKeywords", "Haste"),
                ("PumpDuration", "EOT"),
                ("RememberTokens", "True"),
                ("SubAbility", delay),
            ],
        )?;
        let next = self.sub(delay)?;
        let pay = next.get("Execute")?;
        let cleanup = next.get("SubAbility")?;
        require_fields(
            next,
            &[
                ("DB", "DelayedTrigger"),
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("ValidPlayer", "You"),
                ("Execute", pay),
                ("RememberObjects", "Remembered"),
                ("SubAbility", cleanup),
            ],
        )?;
        let sacrifice = self.sub(pay)?;
        let price = sacrifice.get("UnlessCost")?;
        require_fields(
            sacrifice,
            &[
                ("DB", "SacrificeAll"),
                ("Defined", "DelayTriggerRememberedLKI"),
                ("UnlessCost", price),
                ("UnlessPayer", "You"),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mana = mana_cost(price).ok()??;
        if mana.has_x() || mana.symbols.is_empty() {
            return None;
        }
        let ability = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::BeginningOf {
                step: TriggerStep::EndStep,
                whose: Who::You,
            },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Pay {
                    who: PlayerRef::You,
                    cost: Cost {
                        mana: Some(mana),
                        ..Cost::default()
                    },
                    paid: Box::new(Effect::Seq(Vec::new())),
                    unpaid: Box::new(Effect::SacrificeIt {
                        what: ObjRef::Noted,
                    }),
                },
            }),
        });
        let tokens = Effect::GrantCreatedTokens {
            create: Box::new(Effect::CopyPermanent {
                what: CopyWhat::Obj(ObjRef::Triggering),
                count: Amount::Fixed(1),
                except: Vec::new(),
                gains: Vec::new(),
                tapped: false,
                attacking: false,
            }),
            keywords: vec![Keyword::Haste],
            until_end_of_turn: true,
        };
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(tokens)),
                Effect::DelayedTrigger {
                    ability,
                    window: DelayWindow::Next,
                    player: None,
                    amount: None,
                    objects: Some(ObjRef::Noted),
                    one: true,
                    every_time: false,
                },
            ]),
        }))
    }

    /// D-596. TriggeredCards identifies the tokens in this
    /// entry event. Their copiable values are determined later.
    pub(super) fn triggered_token_copies(
        &mut self,
        rec: &Record,
        exec: &str,
        r: &Record,
    ) -> Option<Body> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || require_fields(
                rec,
                &[
                    ("Mode", "ChangesZoneAll"),
                    ("Origin", "Any"),
                    ("Destination", "Battlefield"),
                    ("ValidCards", "Card.token+OppCtrl"),
                    ("TriggerZones", "Battlefield"),
                    ("ActivationLimit", "1"),
                    ("Execute", exec),
                ],
            )
            .is_none()
            || require_fields(
                r,
                &[
                    ("DB", "CopyPermanent"),
                    ("Defined", "TriggeredCards"),
                    ("TokenTapped", "True"),
                ],
            )
            .is_none()
        {
            self.block("CopyPermanent:unsupported group of triggering tokens");
            return None;
        }
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::CopyPermanent {
                what: CopyWhat::EnteringTokens,
                count: Amount::Fixed(1),
                except: Vec::new(),
                gains: Vec::new(),
                tapped: true,
                attacking: false,
            },
        }))
    }

    /// CR 608.2d. The same player makes all the choices, in order.
    /// Nothing may intervene before the copy uses the chosen set.
    pub(super) fn combined_creature(&mut self, first: &Record) -> Option<Body> {
        let choose = first.get("RepeatSubAbility")?;
        let copy = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Opponent"),
                ("RepeatSubAbility", choose),
                ("SubAbility", copy),
            ],
        )?;
        let choosing = self.sub(choose)?;
        let mut fields = vec![
            ("DB", "ChooseCard"),
            ("Choices", "Creature.RememberedPlayerCtrl"),
            ("Mandatory", "True"),
            ("Amount", "1"),
            ("ImprintChosen", "True"),
        ];
        if let Some(prompt) = choosing.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", prompt));
        }
        require_fields(choosing, &fields)?;
        let copying = self.sub(copy)?;
        let types = copying.get("AddTypes")?;
        let kind = card_model::CreatureType::named(types.strip_prefix("Creature & ")?)?;
        let cleanup = copying.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "CopyPermanent"),
            ("Choices", "Creature.IsImprinted"),
            ("SetPower", "Imprinted$CardPower"),
            ("SetToughness", "Imprinted$CardToughness"),
            ("SetColor", "Colorless"),
            ("AddTypes", types),
            ("RemoveCardTypes", "True"),
            ("RemoveSubTypes", "True"),
            ("SubAbility", cleanup),
        ];
        if let Some(prompt) = copying.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", prompt));
        }
        require_fields(copying, &fields)?;
        require_fields(
            self.sub(cleanup)?,
            &[
                ("DB", "Cleanup"),
                ("ClearChosenCard", "True"),
                ("ClearImprinted", "True"),
            ],
        )?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::CopyPermanent {
                what: CopyWhat::CombinedCreature(kind),
                count: Amount::Fixed(1),
                except: Vec::new(),
                gains: Vec::new(),
                tapped: false,
                attacking: false,
            },
        }))
    }

    /// D-575. Forge's fallback on nonpayment is also required
    /// when the copy failed to create a token (Oracle).
    pub(super) fn pay_to_copy_host(&mut self, r: &'a Record) -> Option<Body> {
        let cost = r.get("UnlessCost")?;
        let sub = r.get("SubAbility")?;
        let next = self.sub(sub)?;
        let token = next.get("TokenScript")?;
        if self.enchant.is_none() || !self.oracle_says("if you didn't create a token this way") {
            return None;
        }
        require_fields(
            r,
            &[
                ("DB", "CopyPermanent"),
                ("Defined", "Enchanted"),
                ("ConditionPresent", "Card.Self+AttachedTo Creature.YouCtrl"),
                ("ConditionCompare", "GE1"),
                ("UnlessCost", cost),
                ("UnlessPayer", "You"),
                ("UnlessSwitched", "True"),
                ("UnlessResolveSubs", "WhenNotPaid"),
                ("SubAbility", sub),
            ],
        )?;
        require_fields(
            next,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("TokenOwner", "You"),
            ],
        )?;
        let mana = mana_cost(cost).ok()??;
        if mana.symbols.is_empty() || mana.has_x() {
            return None;
        }
        self.ordinary_token(token);
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PayToCopyHost {
                mana,
                token: token.into(),
            },
        }))
    }

    /// CR 508.4, 603.7c. The repeat assigns one defender per
    /// copy, then records the whole group for one delayed trigger.
    pub(super) fn copies_for_other_opponents(
        &mut self,
        rec: &'a Record,
        exec: &'a str,
    ) -> Option<AbilityDef> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        require_fields(
            rec,
            &[
                ("Mode", "Attacks"),
                ("ValidCard", "Card.Self"),
                ("TriggerZones", "Battlefield"),
                ("Attacked", "Player"),
                ("Execute", exec),
            ],
        )?;
        let cycle = self.sub(exec)?;
        let copy = cycle.get("RepeatSubAbility")?;
        let later = cycle.get("SubAbility")?;
        require_fields(
            cycle,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "OppNonTriggeredDefender"),
                ("RepeatSubAbility", copy),
                ("ChangeZoneTable", "True"),
                ("SubAbility", later),
            ],
        )?;
        require_fields(
            self.sub(copy)?,
            &[
                ("DB", "CopyPermanent"),
                ("Defined", "TriggeredAttackerLKICopy"),
                ("TokenAttacking", "Remembered"),
                ("TokenTapped", "True"),
                ("ImprintTokens", "True"),
                ("NonLegendary", "True"),
            ],
        )?;
        let later = self.sub(later)?;
        let sac = later.get("Execute")?;
        let clean = later.get("SubAbility")?;
        require_fields(
            later,
            &[
                ("DB", "DelayedTrigger"),
                ("Mode", "Phase"),
                ("Phase", "EndCombat"),
                ("Execute", sac),
                ("RememberObjects", "ImprintedLKI"),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(sac)?,
            &[
                ("DB", "SacrificeAll"),
                ("Defined", "DelayTriggerRememberedLKI"),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;
        let copy = Effect::CopyPermanent {
            what: CopyWhat::AttackingOtherOpponents,
            count: Amount::Fixed(1),
            tapped: true,
            attacking: true,
            except: vec![CopyExcept::NotLegendary],
            gains: Vec::new(),
        };
        Some(AbilityDef::Triggered {
            when: Trigger::AttacksWhen {
                attacker: ObjFilter::This,
                check: Box::new(AttackCheck::Against(Attacked::Player(Who::Any))),
            },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: self.at_end_of_turn(copy, "Sacrifice", TriggerStep::EndCombat, Who::Any),
            }),
        })
    }

    /// D-1744. Both the intervening condition and the model choice
    /// must refer to the same targets of the same spell.
    pub(super) fn copy_another_spell_target(
        &mut self,
        rec: &'a Record,
        exec: &'a str,
    ) -> Option<AbilityDef> {
        if !self.permanent() || self.in_effect || self.granting != 0 || self.in_delayed {
            return None;
        }
        require_fields(
            rec,
            &[
                ("Mode", "SpellCast"),
                ("ValidCard", "Instant,Sorcery"),
                ("ValidActivatingPlayer", "You"),
                ("TriggerZones", "Battlefield"),
                ("TargetsValid", "Permanent.YouCtrl+Other+inZoneBattlefield"),
                ("Execute", exec),
            ],
        )?;
        require_fields(
            self.sub(exec)?,
            &[
                ("DB", "CopyPermanent"),
                ("Defined", "TriggeredSpellAbilityTargets"),
                ("Choices", "Permanent.YouCtrl+Other"),
                ("ConditionDefined", "TriggeredSpellAbility"),
                (
                    "ConditionPresent",
                    "Spell.IsTargeting Valid Permanent.YouCtrl~Other",
                ),
            ],
        )?;
        Some(AbilityDef::Triggered {
            when: Trigger::Cast {
                by: Who::You,
                types: vec![CardType::Instant, CardType::Sorcery],
                spells: Vec::new(),
                nth: None,
                copies: false,
            },
            intervening_if: Some(Condition::TargetsAnotherYouControl),
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::CopyOtherSpellTarget,
            }),
            once_each_turn: false,
        })
    }
}
