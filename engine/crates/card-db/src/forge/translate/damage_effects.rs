//! Translate damage redirection and instructions that depend on damage
//! dealt or the player who took it.

use super::{Chain, Given, Rd, Record, Tx, require_fields};
use card_model::{
    AbilityDef, Amount, Cmp, Color, Condition, DamageBy, DamageTo, Effect, ManaType, Measure, Mode,
    ObjRef, PlayerRef, PlayerRule, ReplaceWith, Replaces, Selector, TargetFilter, TargetGroup,
    TargetRef, Who,
};

impl<'a> Tx<'a> {
    /// D-486. A single damage event with a required primary target
    /// and one or two optional *other* targets. Target uniqueness
    /// spans both instructions. The amounts never move between slots.
    pub(super) fn damage_to_others(&mut self, first: &'a Record) -> Option<Mode> {
        let rd = Rd::new(first, "primary damage");
        if rd.get("ValidTgts") != Some("Any") || rd.get("DamageMap") != Some("True") {
            return None;
        }
        let primary = rd.get("NumDmg")?.parse::<u32>().ok()?;
        let next = self.sub(rd.get("SubAbility")?)?;
        rd.finish(&mut self.blockers);
        let extra = Rd::new(next, "damage to other targets");
        if next.head() != Some(("DB", "DealDamage"))
            || extra.get("ValidTgts") != Some("Any")
            || extra.get("TargetMin") != Some("0")
            || extra.get("TargetUnique") != Some("True")
        {
            return None;
        }
        let others = extra.get("TargetMax")?.parse::<u8>().ok()?;
        let rest = extra.get("NumDmg")?.parse::<u32>().ok()?;
        if !(1..=2).contains(&others) || primary == 0 || rest == 0 {
            return None;
        }
        let end = self.sub(extra.get("SubAbility")?)?;
        extra.finish(&mut self.blockers);
        if end.head() != Some(("DB", "DamageResolve")) || end.params.len() != 1 {
            return None;
        }
        let count = others + 1;
        Some(Mode {
            targets: vec![TargetFilter::AnyTarget; usize::from(count)],
            groups: vec![TargetGroup {
                first: 0,
                min: 1,
                count,
                one_graveyard: false,
                division: None,
                variable: None,
                pair: None,
            }],
            effect: Effect::Together(
                (0..count)
                    .map(|slot| Effect::DealDamage {
                        by: DamageBy::This,
                        amount: Amount::Fixed(if slot == 0 { primary } else { rest }),
                        to: TargetRef::Target(slot),
                    })
                    .collect(),
            ),
        })
    }

    /// D-857. The event supplies the affected player. The
    /// replacement itself uses the normal damage filter and math.
    pub(super) fn damage_recipient_effect(&mut self, first: &'a Record) -> Option<Mode> {
        let name = first.get("ReplacementEffects")?;
        require_fields(
            first,
            &[
                ("DB", "Effect"),
                ("ReplacementEffects", name),
                ("RememberObjects", "TriggeredTarget"),
                ("Duration", "UntilYourNextTurn"),
            ],
        )?;
        if !self.trig.is_player("TriggeredTarget")
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
        {
            return None;
        }
        self.in_effect = true;
        let abilities = self.grant(Given::Replacement, name, ',');
        self.in_effect = false;
        let abilities = abilities?;
        let [rule] = abilities.as_slice() else {
            return None;
        };
        if !matches!(
            self.granted[*rule as usize],
            AbilityDef::Replacement {
                replaces: Replaces::Damage {
                    to: DamageTo::RememberedPlayerOrPermanents,
                    ..
                },
                with: ReplaceWith::Scale(_),
            }
        ) {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ScaleDamageToRecipient { rule: *rule },
        })
    }

    /// D-770. The same target must supply the affected player
    /// for the entire duration of the prohibition.
    pub(super) fn damaged_player_restriction(&mut self, first: &'a Record) -> Option<Mode> {
        let rule = first.get("StaticAbilities")?;
        require_fields(
            first,
            &[
                ("AB", "Effect"),
                ("Cost", first.get("Cost")?),
                ("ValidTgts", "Player.wasDealtCombatDamageThisTurnBySource"),
                ("StaticAbilities", rule),
                ("RememberObjects", "Targeted"),
                ("Duration", "UntilYourNextTurn"),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "CantBeCast"),
                ("ValidCard", "Card.nonCreature"),
                ("Caster", "Player.IsRemembered"),
            ],
        )?;
        let rule = self.granted.len() as u16;
        self.granted.push(card_model::noncreature_cast_ban());
        Some(Mode {
            targets: vec![TargetFilter::PlayerHitBySource],
            groups: Vec::new(),
            effect: Effect::RestrictDamagedPlayer { rule },
        })
    }

    /// D-491. The fate of the temporary effect and the source of
    /// the new damage are both semantic. Check the entire chain.
    pub(super) fn reflect_next(&mut self, first: &'a Record) -> Option<Mode> {
        let grant = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChooseSource"),
                ("Choices", "Card,Emblem"),
                ("SubAbility", grant),
            ],
        )?;
        let grant = self.sub(grant)?;
        let prevent = grant.get("ReplacementEffects")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("ReplacementEffects", prevent),
                ("ConditionDefined", "ChosenCard"),
                ("ConditionPresent", "Card,Emblem"),
            ],
        )?;
        let prevent = self.sub(prevent)?;
        let damage = prevent.get("ReplaceWith")?;
        require_fields(
            prevent,
            &[
                ("Event", "DamageDone"),
                ("ValidSource", "Card.ChosenCardStrict,Emblem.ChosenCard"),
                ("ValidTarget", "You"),
                ("ReplaceWith", damage),
                ("PreventionEffect", "True"),
            ],
        )?;
        let damage = self.sub(damage)?;
        let end = damage.get("SubAbility")?;
        let amount = damage.get("NumDmg")?;
        require_fields(
            damage,
            &[
                ("DB", "DealDamage"),
                ("Defined", "ChosenCardController"),
                ("DamageSource", "EffectSource"),
                ("NumDmg", amount),
                ("SubAbility", end),
            ],
        )?;
        if self.svar(amount)? != "ReplaceCount$DamageAmount" {
            return None;
        }
        require_fields(
            self.sub(end)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Self"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
            ],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ReflectNext,
        })
    }

    /// D-657. The follow-up refers to damage actually dealt by this
    /// instruction. The printed X, if any, is read before this local X.
    pub(super) fn excess_damage(&mut self, first: &'a Record) -> Option<Mode> {
        let mut targets = Vec::new();
        let mut steps = Vec::new();
        let mut groups = Vec::new();
        let (hit, record, only) = if first.head() == Some(("SP", "Pump")) {
            let link = first.get("SubAbility")?;
            require_fields(
                first,
                &[
                    ("SP", "Pump"),
                    ("ValidTgts", "Creature.YouCtrl"),
                    ("SubAbility", link),
                ],
            )?;
            targets.push(TargetFilter::Permanent(vec![
                self.selector("Creature.YouCtrl")?,
            ]));
            let rec = self.sub(link)?;
            let next = rec.get("SubAbility")?;
            let (hit, other, only) = match rec.head()? {
                ("DB", "Fight") => {
                    require_fields(
                        rec,
                        &[
                            ("DB", "Fight"),
                            ("Defined", "ParentTarget"),
                            ("ValidTgts", "Creature.OppCtrl"),
                            ("ExcessSVar", "Excess"),
                            ("ExcessSVarCondition", "Creature.targetedBy+OppCtrl"),
                            ("SubAbility", next),
                        ],
                    )?;
                    (
                        Effect::Fight {
                            first: ObjRef::Target(0),
                            second: ObjRef::Target(1),
                        },
                        "Creature.OppCtrl",
                        Some(1),
                    )
                }
                ("DB", "DealDamage") => {
                    let target = rec.get("ValidTgts")?;
                    let mut fields = vec![
                        ("DB", "DealDamage"),
                        ("DamageSource", "ParentTarget"),
                        ("ValidTgts", target),
                        ("ExcessSVar", "Excess"),
                        ("NumDmg", "X"),
                        ("SubAbility", next),
                    ];
                    match target {
                        // D-1630. You may control both creatures.
                        // The source cannot be its own recipient.
                        "Creature" => {
                            fields.push(("TargetUnique", "True"));
                            groups.push(TargetGroup {
                                first: 0,
                                count: 2,
                                min: 2,
                                one_graveyard: false,
                                variable: None,
                                division: None,
                                pair: None,
                            });
                        }
                        "Creature.YouDontCtrl" => {}
                        _ => return None,
                    }
                    require_fields(rec, &fields)?;
                    if self.svar("X")? != "ParentTargeted$CardPower" {
                        return None;
                    }
                    (
                        Effect::DealDamage {
                            to: TargetRef::Target(1),
                            by: DamageBy::Target(0),
                            amount: Amount::OfTarget {
                                slot: 0,
                                what: Measure::Power,
                            },
                        },
                        target,
                        None,
                    )
                }
                _ => return None,
            };
            targets.push(TargetFilter::Permanent(vec![self.selector(other)?]));
            (hit, rec, only)
        } else {
            let valid = first.get("ValidTgts")?;
            let n = first.get("NumDmg")?;
            let variable = first.get("ExcessSVar")?;
            let mut fields = vec![
                ("SP", "DealDamage"),
                ("ValidTgts", valid),
                ("NumDmg", n),
                ("ExcessSVar", variable),
                ("SubAbility", first.get("SubAbility")?),
            ];
            let only = if first.get("ExcessSVarCondition").is_some() {
                fields.push(("ExcessSVarCondition", "Card.targetedBy"));
                Some(0)
            } else {
                None
            };
            require_fields(first, &fields)?;
            targets.push(match valid {
                "Creature" => TargetFilter::Creature,
                "Any" => TargetFilter::AnyTarget,
                "Creature.attacking,Creature.blocking" => TargetFilter::Permanent(vec![
                    self.selector("Creature.attacking")?,
                    self.selector("Creature.blocking")?,
                ]),
                _ => return None,
            });
            let amount = match n {
                "X" if variable != "X" && self.svar(n)? == "Count$xPaid" => Amount::X,
                _ => Amount::Fixed(n.parse::<u32>().ok().filter(|n| *n > 0)?),
            };
            (
                Effect::DealDamage {
                    to: TargetRef::Target(0),
                    amount,
                    by: DamageBy::This,
                },
                first,
                only,
            )
        };
        let value = record.get("ExcessSVar")?;
        if !matches!(value, "Excess" | "X") {
            return None;
        }
        let then = self.sub(record.get("SubAbility")?)?;
        let fight = matches!(hit, Effect::Fight { .. });
        steps.push(Effect::MeasureExcess {
            damage: Box::new(hit),
            only,
        });
        match then.head()? {
            ("DB", "Mana") if fight => {
                let link = then.get("SubAbility")?;
                require_fields(
                    then,
                    &[
                        ("DB", "Mana"),
                        ("Produced", "R"),
                        ("Amount", value),
                        ("SubAbility", link),
                    ],
                )?;
                let effect = self.sub(link)?;
                let retain = effect.get("StaticAbilities")?;
                require_fields(effect, &[("DB", "Effect"), ("StaticAbilities", retain)])?;
                require_fields(
                    self.sub(retain)?,
                    &[
                        ("Mode", "UnspentMana"),
                        ("ValidPlayer", "You"),
                        ("ManaType", "Red"),
                    ],
                )?;
                steps.push(Effect::AddMana {
                    who: PlayerRef::You,
                    mana: ManaType::Red,
                    amount: Amount::X,
                });
                steps.push(Effect::Lasting {
                    abilities: self.give(vec![AbilityDef::PlayerRule {
                        who: Who::You,
                        rule: PlayerRule::KeepUnspent(Some(Color::Red)),
                        only_if: None,
                    }]),
                    about: None,
                    until_end_of_turn: true,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                });
            }
            ("DB", "Token") if !fight => {
                let token = then.get("TokenScript")?;
                let mut fields = vec![("DB", "Token"), ("TokenScript", token)];
                let one = then.get("ConditionCheckSVar").is_some();
                let count = if one {
                    fields.push(("ConditionCheckSVar", value));
                    Amount::Fixed(1)
                } else {
                    fields.push(("TokenAmount", value));
                    Amount::X
                };
                let tapped = then.get("TokenTapped").is_some();
                if tapped {
                    fields.push(("TokenTapped", "True"));
                }
                require_fields(then, &fields)?;
                self.ordinary_token(token);
                let who = PlayerRef::You;
                let create = if tapped {
                    Effect::CreateTappedToken {
                        token: token.into(),
                        count,
                        who,
                    }
                } else {
                    Effect::CreateToken {
                        token: token.into(),
                        count,
                        who,
                    }
                };
                steps.push(if one {
                    Effect::If {
                        test: Condition::Compare {
                            amount: Amount::X,
                            cmp: Cmp::AtLeast,
                            n: 1,
                        },
                        then: Box::new(create),
                    }
                } else {
                    create
                });
            }
            // CR 120.10, 611.2c. Trample is unconditional. Resolve
            // the power increase once for the entire current group.
            ("DB", "PumpAll") if !fight => {
                use card_model::{ContinuousEffect, Keyword, Signed};
                let power = format!("+{value}");
                require_fields(
                    then,
                    &[
                        ("DB", "PumpAll"),
                        ("ValidCards", "Creature.YouCtrl"),
                        ("KW", "Trample"),
                        ("NumAtt", power.as_str()),
                    ],
                )?;
                let positive = |amount| {
                    Box::new(Signed {
                        negative: false,
                        amount,
                    })
                };
                steps.push(Effect::ApplyAll {
                    affected: self.selector("Creature.YouCtrl")?,
                    effects: vec![
                        ContinuousEffect::ModifyPTBy {
                            power: positive(Amount::X),
                            toughness: positive(Amount::Fixed(0)),
                        },
                        ContinuousEffect::AddKeywords(vec![Keyword::Trample]),
                    ],
                    until_end_of_turn: true,
                });
            }
            ("DB", "Discover") if !fight => {
                require_fields(
                    then,
                    &[
                        ("DB", "Discover"),
                        ("Num", value),
                        ("ConditionCheckSVar", value),
                    ],
                )?;
                steps.push(Effect::If {
                    test: Condition::Compare {
                        amount: Amount::X,
                        cmp: Cmp::AtLeast,
                        n: 1,
                    },
                    then: Box::new(Effect::Discover(Amount::X)),
                });
            }
            ("DB", "GainLife") if !fight => {
                require_fields(
                    then,
                    &[
                        ("DB", "GainLife"),
                        ("Defined", "You"),
                        ("LifeAmount", value),
                    ],
                )?;
                steps.push(Effect::GainLife {
                    who: PlayerRef::You,
                    amount: Amount::X,
                });
            }
            _ => return None,
        }
        Some(Mode {
            targets,
            groups,
            effect: Effect::Seq(steps),
        })
    }

    /// D-823. A single damage batch followed by one life gain.
    pub(super) fn gain_damage_dealt(&mut self, first: &'a Record) -> Option<Mode> {
        let amount = first.get("NumDmg")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "DealDamage"),
                ("Defined", "Opponent"),
                ("NumDmg", amount),
                ("RememberAmount", "True"),
                ("SubAbility", next),
            ],
        )?;
        let next = self.sub(next)?;
        let value = next.get("LifeAmount")?;
        let cleanup = next.get("SubAbility")?;
        require_fields(
            next,
            &[
                ("DB", "GainLife"),
                ("LifeAmount", value),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if self.svar(value)? != "Count$RememberedNumber" {
            return None;
        }
        let amount = amount.parse::<u32>().ok().filter(|&n| n > 0)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DamageOpponentsAndGain(amount),
        })
    }

    /// D-1632. A remembered permanent supplies both the dealer
    /// and its power. The opening Pump changes no characteristics.
    pub(super) fn remembered_damage(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Pump"),
                ("RememberObjects", "TriggeredTargetLKICopy"),
                ("SubAbility", next),
            ],
        )?;
        let hit = self.sub(next)?;
        let amount = hit.get("NumDmg")?;
        let target = hit.get("ValidTgts")?;
        let cleanup = hit.get("SubAbility")?;
        require_fields(
            hit,
            &[
                ("DB", "DealDamage"),
                ("ValidTgts", target),
                ("DamageSource", "TriggeredTargetLKICopy"),
                ("NumDmg", amount),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if self.svar(amount)? != "RememberedLKI$CardPower"
            || !matches!(
                target,
                "Player,Planeswalker" | "Any" | "Creature" | "Player"
            )
        {
            return None;
        }
        let mut chain = Chain::default();
        self.target_slots_of(target, 1, 1, &mut chain, false, false)?;
        Some(Mode {
            targets: chain.targets,
            groups: Vec::new(),
            effect: Effect::DealDamage {
                to: TargetRef::Target(0),
                amount: Amount::TriggeringPower,
                by: DamageBy::Triggering,
            },
        })
    }

    /// CR 603.3d, 608.2b. This event supplies both the player
    /// and the number of distinct targets. Count only moved cards.
    pub(super) fn damaged_graveyard(&mut self, first: &'a Record) -> Option<Mode> {
        let max = first.get("TargetMax")?;
        let put = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("TgtZone", "Graveyard"),
                ("ValidTgts", "Card.OwnedBy TriggeredTarget"),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("RememberChanged", "True"),
                ("SubAbility", put),
            ],
        )?;
        if !self.trig.is_player("TriggeredTarget")
            || self.trig.amount != Some("TriggerCount$DamageAmount")
            || self.svar(max)? != "TriggerCount$DamageAmount"
        {
            return None;
        }
        let put = self.sub(put)?;
        let gain = put.get("SubAbility")?;
        let types = put.get("CounterType")?;
        let counter = put.get("CounterNum")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("CounterType", types),
                ("CounterNum", counter),
                ("SubAbility", gain),
            ],
        )?;
        let gain = self.sub(gain)?;
        let life = gain.get("LifeAmount")?;
        let clear = gain.get("SubAbility")?;
        require_fields(
            gain,
            &[
                ("DB", "GainLife"),
                ("LifeAmount", life),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if self.svar(counter)? != "Remembered$Valid Creature"
            || self.svar(life)? != "Remembered$Valid Card.nonCreature"
        {
            return None;
        }
        Some(Mode::exile_after_damage(self.counter_kind(Some(types))?))
    }

    /// D-1817. One mandatory choice, followed by a turn-long
    /// replacement with that exact object as its new recipient.
    pub(super) fn choose_damage_redirect(&mut self, first: &'a Record) -> Option<Mode> {
        let choices = first.get("Choices")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChooseCard"),
                ("Choices", choices),
                ("Mandatory", "True"),
                ("SubAbility", next),
            ],
        )?;
        let what = self.permanent_selector(choices)?;
        let effect = self.sub(next)?;
        let name = effect.get("ReplacementEffects")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("ReplacementEffects", name),
                ("ExileOnMoved", "Battlefield"),
                ("RememberObjects", "ChosenCard"),
            ],
        )?;
        if self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        self.in_effect = true;
        let grants = self.grant(Given::Replacement, name, ',');
        self.in_effect = false;
        let grants = grants?;
        let [rule] = grants.as_slice() else {
            return None;
        };
        if !matches!(
            self.granted[*rule as usize],
            AbilityDef::Replacement {
                replaces: Replaces::Damage { .. },
                with: ReplaceWith::Redirect(card_model::DamageRedirect::Remembered)
            }
        ) {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ChooseDamageRedirect { what, rule: *rule },
        })
    }

    // CR 118.11, 118.12a (2026-11-06). First the controller
    // decides. Replacing the damage cannot undo that decision.
    pub(super) fn destroy_or_take_damage(&mut self, first: &'a Record) -> Option<Mode> {
        let cost = first.get("UnlessCost")?;
        let amount = cost.strip_prefix("DamageYou<")?.strip_suffix('>')?;
        require_fields(
            first,
            &[
                ("DB", "Destroy"),
                ("ValidTgts", "Permanent"),
                ("UnlessCost", cost),
            ],
        )?;
        if self.svar(amount)? != "Count$CardPower" {
            return None;
        }
        let who = PlayerRef::ControllerOf(0);
        Some(Mode {
            targets: vec![TargetFilter::Permanent(vec![Selector::default()])],
            groups: vec![],
            effect: Effect::ChooseOne {
                who,
                options: vec![
                    Effect::DealDamage {
                        to: TargetRef::Players(who),
                        by: DamageBy::This,
                        amount: Amount::SourcePower,
                    },
                    Effect::Destroy {
                        what: ObjRef::Target(0),
                    },
                ],
            },
        })
    }

    // D-1569. This is a continuous restriction on the specific
    // additional combat. No trigger is put on the stack.
    pub(super) fn redirect_combat(&mut self, first: &'a Record) -> Option<Mode> {
        let untap = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "RemoveFromCombat"),
                ("Defined", "Valid Creature.attacking"),
                ("ActivationPhases", "Declare Blockers"),
                ("OpponentTurn", "True"),
                ("RememberRemovedFromCombat", "True"),
                ("SubAbility", untap),
            ],
        )?;
        let untap = self.sub(untap)?;
        let phase = untap.get("SubAbility")?;
        require_fields(
            untap,
            &[
                ("DB", "Untap"),
                ("Defined", "Remembered"),
                ("SubAbility", phase),
            ],
        )?;
        let phase = self.sub(phase)?;
        let bind = phase.get("SubAbility")?;
        require_fields(
            phase,
            &[
                ("DB", "AddPhase"),
                ("ExtraPhase", "Combat"),
                ("AfterPhase", "EndCombat"),
                ("SubAbility", bind),
            ],
        )?;
        let bind = self.sub(bind)?;
        let grant = bind.get("Execute")?;
        require_fields(
            bind,
            &[
                ("DB", "DelayedTrigger"),
                ("Mode", "Phase"),
                ("Phase", "BeginCombat"),
                ("Execute", grant),
                ("Static", "True"),
            ],
        )?;
        let grant = self.sub(grant)?;
        let clean = grant.get("SubAbility")?;
        let rules = grant.get("StaticAbilities")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Remembered"),
                ("StaticAbilities", rules),
                ("SubAbility", clean),
                ("Duration", "UntilEndOfCombat"),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let (cant, must) = rules.split_once(',')?;
        require_fields(
            self.sub(cant)?,
            &[
                ("Mode", "CantAttack"),
                ("ValidCard", "Creature.IsRemembered"),
                ("Target", "You,Planeswalker.YouCtrl"),
            ],
        )?;
        require_fields(
            self.sub(must)?,
            &[
                ("Mode", "MustAttack"),
                ("ValidCreature", "Creature.IsRemembered"),
            ],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RedirectCombat,
        })
    }
}
