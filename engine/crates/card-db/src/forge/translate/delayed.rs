//! Compile delayed and reflexive triggers, their timing and the objects
//! the triggering instruction remembers.

use super::{
    Chain, Named, Rd, Record, TrigCtx, Tx, at_eot, color, keywords, mana_cost, notes_one,
    phase_step, positive_keyword_number, require_fields, shape,
};
use card_model::{
    AbilityDef, ActivationZone, AffectZone, Amount, Body, Calc, CardDest, CardType, CardZone, Cmp,
    Color, Condition, ContinuousEffect, CopyExcept, CopyWhat, CounterKind, DamageBy, DelayWindow,
    Effect, HandShown, Keyword, ManaCost, Measure, Mode, ObjFilter, ObjRef, Picker, PlayerRef,
    ReplaceWith, Replaces, Selector, TargetFilter, TargetGroup, TargetRef, Trigger, TriggerStep,
    Who,
};

impl<'a> Tx<'a> {
    /// CR 603.7a–c,e. The script puts a temporary trigger on the
    /// permanent. Require wording that creates a delayed trigger
    /// controlled by the activating player for the whole interval.
    pub(super) fn combat_damage_watch(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::{DamagePer, DamageTo};
        let key = first.get("Triggers")?;
        require_fields(
            first,
            &[
                ("AB", "Animate"),
                ("Cost", first.get("Cost")?),
                ("Planeswalker", "True"),
                ("Defined", "Self"),
                ("Triggers", key),
                ("Duration", "UntilYourNextTurn"),
            ],
        )?;
        let watch = self.sub(key)?;
        let exec = watch.get("Execute")?;
        require_fields(
            watch,
            &[
                ("Mode", "DamageDone"),
                ("ValidSource", "Creature"),
                ("ValidTarget", "Card.Self"),
                ("TriggerZones", "Battlefield"),
                ("CombatDamage", "True"),
                ("Execute", exec),
            ],
        )?;
        require_fields(
            self.sub(exec)?,
            &[("DB", "Destroy"), ("Defined", "TriggeredSourceLKICopy")],
        )?;
        let name = self.face.name.to_lowercase().replace('’', "'");
        if ![name.as_str(), "this planeswalker"].into_iter().any(|recipient|
            self.oracle_says(&format!("until your next turn, whenever a creature deals combat damage to {recipient}, destroy that creature."))
        ) {
            return None;
        }
        // CR 510.2. One receiver is fixed, so grouping by source
        // yields the individual dealers as the triggering objects.
        let ability = self.give(vec![AbilityDef::Triggered {
            when: Trigger::Damage {
                by: Some(ObjFilter::Matching(Selector {
                    types: vec![CardType::Creature],
                    ..Selector::default()
                })),
                to: DamageTo::Permanent(ObjFilter::This),
                combat: Some(true),
                per: DamagePer::Source,
            },
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Destroy {
                    what: ObjRef::Triggering,
                },
            }),
            intervening_if: None,
            once_each_turn: false,
        }])[0];
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DelayedTrigger {
                ability,
                window: DelayWindow::UntilYourTurn,
                player: None,
                amount: None,
                objects: None,
                one: false,
                every_time: true,
            },
        })
    }

    /// `[instruction]. [Sacrifice / exile] them at the beginning of the next end step`
    /// (Forge's `AtEOT$`): the instruction is noted, and a delayed triggered ability about
    /// what it made is created (CR 603.7, 603.7c), its text on the card's `granted` list.
    pub(super) fn at_end_of_turn(
        &mut self,
        first: Effect,
        what: &str,
        step: TriggerStep,
        whose: Who,
    ) -> Effect {
        let one = matches!(
            match &first {
                Effect::GrantCreatedTokens { create, .. } => create.as_ref(),
                other => other,
            },
            Effect::CopyPermanent {
                what: CopyWhat::Obj(_)
                    | CopyWhat::Populate
                    | CopyWhat::Choose(_)
                    | CopyWhat::LinkedCard
                    | CopyWhat::AttackingSamePlayer,
                count: Amount::Fixed(1),
                ..
            } | Effect::CreateToken {
                count: Amount::Fixed(1),
                ..
            } | Effect::CreateTappedToken {
                count: Amount::Fixed(1),
                ..
            } | Effect::CreateSizedToken {
                count: Amount::Fixed(1),
                ..
            } | Effect::CreateAttackingToken {
                count: Amount::Fixed(1),
                ..
            }
        );
        let delayed = self.delayed_ending(what, step, whose, ObjRef::Noted, one);
        Effect::Seq(vec![Effect::Note(Box::new(first)), delayed])
    }

    /// The delayed triggered ability of `AtEOT$` (CR 603.7): at the beginning of the next end
    /// step (or `step`, of `whose` turn), [what] happens to `objects`, fixed as it is created
    /// (CR 603.7c: the same objects, only while each is still where it was). Its controller is
    /// the controller of the spell or ability that made it (CR 603.7d).
    pub(super) fn delayed_ending(
        &mut self,
        what: &str,
        step: TriggerStep,
        whose: Who,
        objects: ObjRef,
        one: bool,
    ) -> Effect {
        let effect = match what {
            "Sacrifice" => Effect::SacrificeIt {
                what: ObjRef::Noted,
            },
            "Destroy" => Effect::Destroy {
                what: ObjRef::Noted,
            },
            "Hand" => Effect::ReturnToHand {
                what: ObjRef::Noted,
            },
            _ => Effect::Exile {
                what: ObjRef::Noted,
            },
        };
        self.next_step_for(step, whose, objects, one, effect)
    }

    pub(super) fn next_step_for(
        &mut self,
        step: TriggerStep,
        whose: Who,
        objects: ObjRef,
        one: bool,
        effect: Effect,
    ) -> Effect {
        let ability = self.granted.len() as u16;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::BeginningOf { step, whose },
            intervening_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                effect,
                groups: Vec::new(),
            }),
            once_each_turn: false,
        });
        Effect::DelayedTrigger {
            ability,
            window: DelayWindow::Next,
            player: None,
            amount: None,
            objects: Some(objects),
            one,
            every_time: false,
        }
    }

    /// D-299. The return belongs to the player who earthbent the
    /// land, even if it changes controller or dies immediately.
    pub(super) fn earthbend(&mut self, what: ObjRef, count: Amount) -> Effect {
        let ability = self.granted.len() as u16;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::ChangesZone {
                from: vec![AffectZone::Battlefield],
                to: vec![AffectZone::Graveyard, AffectZone::Exile],
                what: ObjFilter::Remembered,
                one_or_more: false,
            },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::PutInto {
                    what: ObjRef::TriggeringCard,
                    to: CardDest::Battlefield { tapped: true },
                    controller: Some(PlayerRef::You),
                    counters: Vec::new(),
                    shuffle: false,
                    transformed: false,
                    below: 0,
                    entering: Vec::new(),
                },
            }),
        });
        Effect::earthbend(what, count, ability)
    }

    /// D-118: Forge's `AtEOT$` on a `Token`, `Pump`, `Animate` or `ChangeZone`: a delayed
    /// triggered ability (CR 603.7) about the objects the instruction was about or made —
    /// "Sacrifice it at the beginning of the next end step". The tokens (or the cards moved)
    /// are noted and handed to it, as for a copy (CR 603.7c); a creature pumped or animated is
    /// the target or the source itself, fixed as the ability is created.
    pub(super) fn eot_rider(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        api: &str,
        out: Effect,
    ) -> Option<Effect> {
        // (Not `Effect` objects, `PumpAll`, `AnimateAll`: none is about one object made or acted on.)
        if !matches!(api, "Token" | "ChangeZone" | "Pump" | "Animate") {
            self.block(format!("param:{api}.AtEOT"));
            return None;
        }
        let what = rd.get("AtEOT")?;
        if rd.rec.get("AtEOTCondition").is_some() {
            self.block(format!("param:{api}.AtEOTCondition"));
            return None;
        }
        // (Only the text Forge shows on the stack.)
        rd.get("AtEOTDesc");
        let Some((action, step, whose)) = at_eot(what) else {
            self.block(format!("param:{api}.AtEOT {what}"));
            return None;
        };
        // A token that goes to a hand ceases to exist (CR 111.7): not what any card means.
        if api == "Token" && action == "Hand" {
            self.block("param:Token.AtEOT Hand");
            return None;
        }
        // D-1561. CR 611.2a. An instruction to sacrifice them
        // later is not the duration of the animation itself.
        if api == "Animate"
            && self.in_trigger
            && self.trig.entered
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && chain.fresh_group == Some((0, 1))
            && chain.groups.len() == 1
            && chain.groups[0].variable == Some(card_model::VariableTargets::AnyNumber)
            && what == "Sacrifice"
        {
            let max = rd.rec.get("TargetMax")?;
            let power = rd.rec.get("Power")?;
            let toughness = rd.rec.get("Toughness")?;
            require_fields(
                rd.rec,
                &[
                    ("DB", "Animate"),
                    ("ValidTgts", "Artifact.nonCreature+YouCtrl"),
                    ("TargetMin", "0"),
                    ("TargetMax", max),
                    ("Power", power),
                    ("Toughness", toughness),
                    ("Types", "Creature"),
                    ("AtEOT", "Sacrifice"),
                ],
            )?;
            let text = format!(
                "any number of target noncreature artifacts you control become {power}/{toughness} artifact creatures. sacrifice them at the beginning of the next end step"
            );
            if self.svar(max)? != "Count$Valid Artifact.nonCreature+YouCtrl"
                || !self.oracle_says(&text)
            {
                self.block(
                    "Animate:expected animation without a duration and one delayed sacrifice",
                );
                return None;
            }
            let Effect::Apply {
                what: ObjRef::Target(0),
                effects,
                ..
            } = out
            else {
                return None;
            };
            let animation = Effect::Apply {
                what: ObjRef::Target(0),
                effects,
                until_end_of_turn: false,
            };
            animation.fixed_creature_animation()?;
            // The single instruction and its rider consume the group.
            chain.fresh_group = None;
            let animate = Effect::EachTarget(Box::new(animation));
            let delayed = self.delayed_ending(action, step, whose, ObjRef::Noted, false);
            return Some(Effect::Seq(vec![Effect::Note(Box::new(animate)), delayed]));
        }
        if chain.fresh_group.is_some_and(|(_, n)| n > 1) {
            self.block(format!("{api}:AtEOT of several targets"));
            return None;
        }
        match api {
            "Token" | "ChangeZone" => {
                if self.memory {
                    self.block(format!("{api}:AtEOT in a chain that remembers"));
                    return None;
                }
                let instruction = match &out {
                    Effect::GrantCreatedTokens { create, .. } => create.as_ref(),
                    other => other,
                };
                match instruction {
                    Effect::CreateToken { who, .. }
                    | Effect::CreateTappedToken { who, .. }
                    | Effect::CreateSizedToken { who, .. }
                    | Effect::CreateAttackingToken { who, .. }
                        if *who != PlayerRef::You =>
                    {
                        self.block("Token:AtEOT for tokens another player creates");
                        return None;
                    }
                    _ => {}
                }
                let one = match instruction {
                    Effect::May(inner) => matches!(
                        **inner,
                        Effect::ChooseCards {
                            count: Amount::Fixed(1),
                            ..
                        } | Effect::PutInto {
                            what: ObjRef::Target(_),
                            ..
                        }
                    ),
                    Effect::CreateToken { count, .. }
                    | Effect::CreateTappedToken { count, .. }
                    | Effect::CreateSizedToken { count, .. }
                    | Effect::CreateAttackingToken { count, .. } => *count == Amount::Fixed(1),
                    Effect::PutInto {
                        what: ObjRef::Target(_),
                        ..
                    }
                    | Effect::ReturnToBattlefield {
                        what: ObjRef::Target(_),
                    } => true,
                    Effect::ChooseCards { count, .. } => *count == Amount::Fixed(1),
                    _ => false,
                };
                if api == "ChangeZone"
                    && !matches!(
                        &out,
                        Effect::PutInto { .. }
                            | Effect::ReturnToBattlefield { .. }
                            | Effect::ChooseCards { .. }
                            | Effect::May(_)
                    )
                {
                    self.block("ChangeZone:AtEOT of this shape");
                    return None;
                }
                let noted = if api == "Token" {
                    Effect::Note(Box::new(out))
                } else {
                    self.note(out, api, chain)?
                };
                let delayed = self.delayed_ending(action, step, whose, ObjRef::Noted, one);
                Some(Effect::Seq(vec![noted, delayed]))
            }
            "Pump" | "Animate" => {
                // What the instruction did something to: one object, the same in each part.
                fn about(e: &Effect) -> Option<ObjRef> {
                    match e {
                        Effect::Apply { what, .. } => Some(*what),
                        Effect::Lasting { about, .. } => *about,
                        Effect::Seq(parts) => {
                            let mut all = parts.iter().map(about);
                            let first = all.next()??;
                            all.all(|x| x == Some(first)).then_some(first)
                        }
                        _ => None,
                    }
                }
                let object =
                    if api == "Pump" && matches!(&out,Effect::Seq(parts) if parts.is_empty()) {
                        rd.get("Defined").and_then(|d| match d {
                            "Self"
                                if !self.in_spell
                                    && !self.in_effect
                                    && self.from_zone == ActivationZone::Battlefield =>
                            {
                                Some(ObjRef::This)
                            }
                            "Targeted" | "ParentTarget" if chain.groups.is_empty() => {
                                if d == "Targeted" {
                                    chain.refers_to_targets.set(true);
                                }
                                self.parent_permanent(chain).map(ObjRef::Target)
                            }
                            _ => None,
                        })
                    } else {
                        about(&out)
                    };
                let (objects, one) = match object {
                    Some(o @ (ObjRef::Target(_) | ObjRef::This)) => (o, true),
                    // "Return target card from a graveyard to the battlefield. It gains haste.
                    // Sacrifice it at …": what the chain noted is what the instruction is about.
                    // CR 400.7j, 603.7c. The targeted card now on the battlefield
                    // is noted when the complete chain is assembled below.
                    Some(ObjRef::Noted)
                        if chain.note_moved_target.get()
                            && matches!(chain.target_moved, Some((_, "Battlefield")))
                            // D-2567. A single optional slot also
                            // supplies at most one new object.
                            && matches!(chain.groups.as_slice(), [] | [TargetGroup {
                                first: 0, count: 1, min: 0, variable: None,
                                one_graveyard: false, division: None, pair: None,
                            }]) =>
                    {
                        (ObjRef::Noted, true)
                    }
                    Some(ObjRef::Noted) if self.memory && chain.noted_at.is_some() => {
                        // (One card chosen, as a search finds it, is one too.)
                        let chose_one = chain.effects.iter().rev().find_map(|e| match e {
                            Effect::Note(inner) => Some(
                                matches!(
                                    &**inner,
                                    Effect::ChooseCards {
                                        count: Amount::Fixed(1),
                                        ..
                                    } | Effect::ReturnToBattlefield {
                                        what: ObjRef::Target(_)
                                    }
                                ) && chain.groups.is_empty(),
                            ),
                            _ => None,
                        });
                        (ObjRef::Noted, notes_one(chain) || chose_one == Some(true))
                    }
                    _ => {
                        self.block(format!("{api}:AtEOT of this shape"));
                        return None;
                    }
                };
                let delayed = self.delayed_ending(action, step, whose, objects, one);
                Some(match out {
                    Effect::Seq(mut parts) => {
                        parts.push(delayed);
                        Effect::Seq(parts)
                    }
                    first => Effect::Seq(vec![first, delayed]),
                })
            }
            _ => unreachable!("checked above"),
        }
    }

    /// D-803. CR 400.7j, 603.7e. The delayed ability receives
    /// just the exiled card. The second list refers only to the
    /// permanent returned immediately before the condition.
    pub(super) fn delayed_entry_counter(&mut self, first: &'a Record) -> Option<Mode> {
        let exile = Rd::new(first, "ChangeZone");
        let delay = self.sub(exile.get("SubAbility")?)?;
        let action = delay.get("Execute")?;
        let clear = delay.get("SubAbility")?;
        if self.in_effect
            || self.in_delayed
            || exile.get("Origin") != Some("Battlefield")
            || exile.get("Destination") != Some("Exile")
            || exile.get("RememberChanged") != Some("True")
        {
            return None;
        }
        let mut chain = Chain::default();
        let target = self.target(&exile, &mut chain, false)?;
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::Creature | TargetFilter::Permanent(_)]
        ) || chain.groups.iter().any(|g| g.variable.is_some())
        {
            return None;
        }
        exile.finish(&mut self.blockers);
        require_fields(
            delay,
            &[
                ("DB", "DelayedTrigger"),
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("Execute", action),
                ("RememberObjects", "RememberedLKI"),
                ("SubAbility", clear),
            ],
        )?;
        let enter = self.sub(action)?;
        let follow = enter.get("SubAbility")?;
        require_fields(
            enter,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("Defined", "DelayTriggerRememberedLKI"),
                ("Imprint", "True"),
                ("SubAbility", follow),
            ],
        )?;
        let put = self.sub(follow)?;
        let kind = put.get("CounterType")?;
        let count = put.get("CounterNum")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Self"),
                ("CounterType", kind),
                ("CounterNum", count),
                ("ConditionDefined", "Imprinted"),
                ("ConditionPresent", "Card.YouCtrl+ThisTurnEntered"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearImprinted", "True"),
            ],
        )?;
        let delayed = Effect::Seq(vec![
            Effect::PutInto {
                what: ObjRef::Noted,
                to: CardDest::Battlefield { tapped: false },
                controller: None,
                counters: Vec::new(),
                shuffle: false,
                transformed: false,
                below: 0,
                entering: Vec::new(),
            },
            Effect::If {
                test: Condition::ReturnedUnderYou,
                then: Box::new(Effect::PutCounters {
                    what: ObjRef::This,
                    kind: self.counter_kind(Some(kind))?,
                    count: Amount::Fixed(count.parse::<u32>().ok().filter(|&n| n > 0)?),
                }),
            },
        ]);
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Exile {
                    what: ObjRef::Target(target),
                })),
                self.next_step_for(TriggerStep::EndStep, Who::Any, ObjRef::Noted, true, delayed),
            ]),
        })
    }

    /// D-655. The death trigger finds both graveyard objects. Only the
    /// permanent returned by the first instruction can be the later host.
    pub(super) fn delayed_aura_return(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("Defined", "TriggeredNewCardLKICopy"),
                ("RememberChanged", "True"),
                ("ForgetOtherRemembered", "True"),
                ("SubAbility", next),
            ],
        )?;
        let later = self.sub(next)?;
        let bring = later.get("Execute")?;
        let clear = later.get("SubAbility")?;
        require_fields(
            later,
            &[
                ("DB", "DelayedTrigger"),
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("Execute", bring),
                ("SubAbility", clear),
                ("RememberObjects", "Remembered"),
            ],
        )?;
        require_fields(
            self.sub(bring)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("Defined", "Self"),
                ("AttachedTo", "DelayTriggerRememberedLKI"),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let ability = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::BeginningOf {
                step: TriggerStep::EndStep,
                whose: Who::Any,
            },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::ReturnDepartedAura,
            }),
        });
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ReturnToBattlefield {
                    what: ObjRef::TriggeringCard,
                })),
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
        })
    }

    // D-2219. The shorthand EffectOwner gives both occurrences of
    // "you" to the defender. The trigger still belongs to the controller
    // of the ability creating it (CR 603.7e).
    pub(super) fn defender_cast_watch(&mut self, first: &'a Record) -> Option<Mode> {
        let listener = first.get("Triggers")?;
        require_fields(
            first,
            &[
                ("DB", "Effect"),
                ("Duration", "UntilTheEndOfYourNextTurn"),
                ("Triggers", listener),
                ("EffectOwner", "TriggeredDefendingPlayer"),
            ],
        )?;
        let cast = self.sub(listener)?;
        let execute = cast.get("Execute")?;
        require_fields(
            cast,
            &[
                ("Mode", "SpellCast"),
                ("ValidCard", "Card"),
                ("ValidActivatingPlayer", "You"),
                ("Execute", execute),
            ],
        )?;
        let counters = self.sub(execute)?;
        let n = counters.get("Num")?;
        require_fields(
            counters,
            &[("DB", "Radiation"), ("Defined", "You"), ("Num", n)],
        )?;
        let count = Amount::Fixed(positive_keyword_number(n)?);
        let ability = self.granted.len() as u16;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::WatchedPlayerCasts,
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::PlayerCounters {
                    who: PlayerRef::TriggeringPlayer,
                    kind: CounterKind::RAD,
                    count,
                },
            }),
        });
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DelayedTrigger {
                ability,
                window: DelayWindow::ThroughNextTurn,
                player: Some(PlayerRef::TriggeringPlayer),
                amount: None,
                objects: None,
                one: false,
                every_time: true,
            },
        })
    }

    /// CR 603.12a. Forge's RememberOriginalTokens records the
    /// matching template, not every token the event creates.
    pub(super) fn token_reflexive(&mut self, first: &'a Record, root: &str) -> Option<Mode> {
        let token = first.get("TokenScript")?;
        if token.is_empty()
            || !token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return None;
        }
        let next = first.get("SubAbility")?;
        let mut fields = vec![
            (root, "Token"),
            ("TokenScript", token),
            ("RememberOriginalTokens", "True"),
            ("SubAbility", next),
        ];
        if root == "AB" {
            fields.push(("Cost", first.get("Cost")?));
            fields.push(("Planeswalker", "True"));
        }
        if first.get("TokenOwner").is_some() {
            fields.push(("TokenOwner", "You"));
        }
        let count = if let Some(n) = first.get("TokenAmount") {
            fields.push(("TokenAmount", n));
            n.parse::<u32>().ok().filter(|&v| v > 0)?
        } else {
            1
        };
        require_fields(first, &fields)?;
        let after = self.sub(next)?;
        let close = after.get("SubAbility")?;
        let execute = after.get("Execute")?;
        let times = if count == 1 {
            "Remembered$Amount".to_string()
        } else {
            format!("Remembered$Amount/DivideEvenlyDown.{count}")
        };
        let mut fields = vec![
            ("DB", "ImmediateTrigger"),
            ("TriggerAmount", times.as_str()),
            ("Execute", execute),
            ("SubAbility", close),
        ];
        if let Some(test) = after.get("ConditionPresent") {
            fields.push(("ConditionPresent", test));
        }
        require_fields(after, &fields)?;
        require_fields(
            self.sub(close)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let action = self.sub(execute)?;
        if let Some(test) = after.get("ConditionPresent") {
            // CR 603.4, 603.12. A repeated guard on the trigger
            // and the damage is one intervening-if clause.
            let shade = test
                .strip_prefix("Permanent.")?
                .strip_suffix("+YouCtrl+Other")?;
            color(shade)?;
            let name = action.get("NumDmg")?;
            require_fields(
                action,
                &[
                    ("DB", "DealDamage"),
                    ("NumDmg", name),
                    ("ValidTgts", "Any"),
                    ("ConditionPresent", test),
                ],
            )?;
            if root != "AB"
                || !self.oracle_says(&format!(
                    "when you do, if you control a {} permanent other than ",
                    shade.to_lowercase()
                ))
                || self.svar(name)? != "Count$Valid Creature.YouCtrl"
            {
                return None;
            }
            let what = self.count_selector(test)?;
            let amount = self.expr(name)?;
            self.ordinary_token(token);
            let ability = self.granted.len() as u16;
            self.granted.push(AbilityDef::Triggered {
                when: Trigger::Reflexive,
                intervening_if: Some(Condition::Control { what, at_least: 1 }),
                body: Body::Effect(Mode {
                    targets: vec![TargetFilter::AnyTarget],
                    groups: Vec::new(),
                    effect: Effect::DealDamage {
                        to: TargetRef::Target(0),
                        amount,
                        by: DamageBy::This,
                    },
                }),
                once_each_turn: false,
            });
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::DelayedTrigger {
                    ability,
                    window: DelayWindow::ReflexiveTokens {
                        token: token.into(),
                        count,
                    },
                    player: None,
                    amount: None,
                    objects: None,
                    one: false,
                    every_time: false,
                },
            });
        }
        if action.get("ValidTgts").is_none()
            || action.get("SubAbility").is_some()
            || !matches!(
                action.head(),
                Some(("DB", "Token" | "Pump" | "Tap" | "ChangeZone"))
            )
        {
            return None;
        }
        self.ordinary_token(token);
        let ability = self.delayed_tail(
            &Rd::new(after, "ImmediateTrigger"),
            &mut Chain::default(),
            Trigger::Reflexive,
            DelayWindow::ReflexiveTokens {
                token: token.into(),
                count,
            },
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: ability,
        })
    }

    /// D-982. A separate, targeted trigger for every counter
    /// actually placed. Both guards describe one intervening if.
    pub(super) fn counter_reflexive(&mut self, first: &'a Record) -> Option<Mode> {
        let kind = first.get("CounterType")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Self"),
                ("CounterType", kind),
                ("CounterNum", "1"),
                ("RememberAmount", "True"),
                ("SubAbility", next),
            ],
        )?;
        let after = self.sub(next)?;
        let action = after.get("Execute")?;
        let close = after.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ImmediateTrigger"),
            ("Execute", action),
            ("TriggerAmount", "Count$RememberedNumber"),
            ("SubAbility", close),
        ];
        let kind = self.counter_kind(Some(kind))?;
        let intervening_if = if let Some(test) = after.get("IsPresent") {
            fields.extend([("IsPresent", test), ("ConditionPresent", test)]);
            let (n, k) = test
                .strip_prefix("Card.Self+counters_GE")?
                .split_once('_')?;
            let n = n.parse::<u32>().ok()?;
            if n == 0 || k.contains([',', '+', '.', '/']) || self.counter_kind(Some(k))? != kind {
                return None;
            }
            Some(Condition::Compare {
                amount: Amount::CountersOnThis(kind),
                cmp: Cmp::AtLeast,
                n,
            })
        } else {
            None
        };
        require_fields(after, &fields)?;
        require_fields(
            self.sub(close)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let action = self.sub(action)?;
        if action.get("ValidTgts").is_none()
            || !matches!(action.head(), Some(("DB", "PutCounter" | "ChangeZone")))
        {
            return None;
        }
        // D-983. The reflexive ability inherits the attack's player
        // through Spawner, not through an event of its own.
        let outer = self.trig;
        self.trig = TrigCtx::NOTHING;
        if outer.it_is_this && outer.is_player("TriggeredDefendingPlayer") {
            self.trig.players = &["Spawner>TriggeredDefendingPlayer"];
        }
        let mode = self.chain_mode(action, true, "DB", false);
        self.trig = outer;
        let mode = mode?;
        let ability = self.granted.len() as u16;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::Reflexive,
            intervening_if,
            body: Body::Effect(mode),
            once_each_turn: false,
        });
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DelayedTrigger {
                ability,
                window: DelayWindow::ReflexiveCounter(kind),
                player: None,
                amount: None,
                objects: None,
                one: false,
                every_time: false,
            },
        })
    }

    // D-1562. CR 603.12. The targeted player must actually
    // gain control. The activator controls the reflexive trigger.
    pub(super) fn control_reflexive(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.permanent() || self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        let link = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "GainControl"),
                ("Cost", first.get("Cost")?),
                ("Defined", "Self"),
                ("ValidTgts", "Opponent"),
                ("SubAbility", link),
                ("PlayerTurn", "True"),
            ],
        )?;
        let after = self.sub(link)?;
        let draw = after.get("Execute")?;
        require_fields(
            after,
            &[
                ("DB", "ImmediateTrigger"),
                ("ConditionDefined", "Self"),
                ("ConditionPresent", "Card.ControlledBy ParentTarget"),
                ("Execute", draw),
            ],
        )?;
        let draw = self.sub(draw)?;
        let n = draw.get("NumCards")?;
        let place = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[("DB", "Draw"), ("NumCards", n), ("SubAbility", place)],
        )?;
        let n = n.parse::<u32>().ok().filter(|&n| n > 0)?;
        let place = self.sub(place)?;
        let kind = place.get("CounterType")?;
        require_fields(
            place,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Self"),
                ("CounterType", kind),
                ("CounterNum", "1"),
            ],
        )?;
        let kind = self.counter_kind(Some(kind))?;
        let reward = Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::Seq(vec![
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(n),
                },
                Effect::PutCounters {
                    what: ObjRef::This,
                    kind,
                    count: Amount::Fixed(1),
                },
            ]),
        };
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: vec![],
            effect: Effect::IfDone {
                first: Box::new(Effect::GiveControlToTarget(0)),
                then: Box::new(self.reflexive_action(reward, None)),
            },
        })
    }

    /// D-2815. CR 603.12, 701.27g, 701.28a. The only reader
    /// of the transformation record is the reflexive trigger.
    /// Its graveyard target belongs to a second stack object.
    pub(super) fn transform_for_return(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "SetState"),
                ("Mode", "Transform"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let trigger = self.sub(next)?;
        let exec = trigger.get("Execute")?;
        require_fields(
            trigger,
            &[
                ("DB", "ImmediateTrigger"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card.Self"),
                ("ConditionCompare", "GE1"),
                ("Execute", exec),
            ],
        )?;
        let back = self.sub(exec)?;
        let clear = back.get("SubAbility")?;
        require_fields(
            back,
            &[
                ("DB", "ChangeZone"),
                ("ValidTgts", back.get("ValidTgts")?),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("Tapped", "True"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut chain = Chain::default();
        let effect =
            self.change_zone(&Rd::new(back, "ChangeZone"), &mut chain, true, true, false)?;
        let [
            TargetFilter::CardInGraveyard {
                cards,
                whose: Who::You,
            },
        ] = chain.targets.as_slice()
        else {
            return None;
        };
        // The comparison uses life gained this turn and cannot
        // depend on characteristics of the previous trigger's source.
        if !matches!(
            cards.mana_value_test.as_deref(),
            Some(card_model::ManaValueTest::AtMostLifeGained)
        ) || !chain.groups.is_empty()
            || !matches!(
                effect,
                Effect::PutInto {
                    what: ObjRef::Target(0),
                    to: CardDest::Battlefield { tapped: true },
                    ..
                }
            )
        {
            return None;
        }
        let reward = Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect,
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::IfDone {
                first: Box::new(Effect::Transform { what: ObjRef::This }),
                then: Box::new(self.reflexive_action(reward, None)),
            },
        })
    }

    /// D-2310. The trigger controller may discard without a legal
    /// target. Only an actual discard creates the targeted ability.
    pub(super) fn discard_defender_trigger(&mut self, first: &'a Record) -> Option<Mode> {
        if self.granting != 0
            || !self.oracle_says(
                "you may discard a card. when you do, target creature defending player controls",
            )
        {
            return None;
        }
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Discard"),
                ("Defined", "You"),
                ("Mode", "TgtChoose"),
                ("RememberDiscarded", "True"),
                ("SubAbility", next),
            ],
        )?;
        let reflexive = self.sub(next)?;
        let effect = reflexive.get("Execute")?;
        require_fields(
            reflexive,
            &[
                ("DB", "ImmediateTrigger"),
                ("Execute", effect),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "GE1"),
            ],
        )?;
        let pump = self.sub(effect)?;
        let x = pump.get("NumAtt")?;
        let end = pump.get("SubAbility")?;
        require_fields(
            pump,
            &[
                ("DB", "Pump"),
                ("ValidTgts", "Creature.DefenderCtrl"),
                ("NumAtt", x),
                ("NumDef", x),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        // Keep the attack's defender for the reflexive trigger. Its
        // amount expression belongs entirely to the new resolution.
        let old = std::mem::replace(&mut self.memory, true);
        let child = self.chain_mode(pump, true, "DB", false);
        self.memory = old;
        let trigger = self.reflexive_action(child?, None);
        let discard = Effect::Discard {
            who: PlayerRef::You,
            amount: Amount::Fixed(1),
            by: Picker::Owner,
            shown: HandShown::No,
            cards: vec![],
            unless: vec![],
        };
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(discard)),
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::Noted(vec![]),
                        cmp: Cmp::AtLeast,
                        n: 1,
                    },
                    then: Box::new(trigger),
                },
            ]),
        })
    }

    /// D-1524. A single reflexive trigger carries the number of
    /// public nonland discards, not the identities of the discarded
    /// cards. The regular link condition checks for at least one.
    fn discarded_nonland_trigger(&mut self, rd: &Rd<'a>, chain: &Chain) -> Option<Effect> {
        if !self.memory
            || !self.in_trigger
            || self.in_effect
            || self.in_delayed
            || !self.trig.entered
            || chain.noted_at != Some("Graveyard")
            || rd.rec.get("ConditionDefined") != Some("Remembered")
            || rd.rec.get("ConditionPresent") != Some("Card.nonLand")
            || rd.rec.get("ConditionCompare").is_some()
            || !matches!(chain.effects.as_slice(),
                [Effect::Draw{who:PlayerRef::You,amount:Amount::Fixed(1..)},Effect::Note(discard)]
                if matches!(discard.as_ref(),Effect::Discard{
                    who:PlayerRef::You,amount:Amount::Fixed(1..),by:Picker::Owner,
                    shown:HandShown::No,cards,unless
                } if cards.is_empty() && unless.is_empty()))
        {
            return None;
        }
        let tap = self.sub(rd.get("Execute")?)?;
        let max = tap.get("TargetMax")?;
        let counters = tap.get("SubAbility")?;
        require_fields(
            tap,
            &[
                ("DB", "Tap"),
                ("ValidTgts", "Creature"),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("SubAbility", counters),
            ],
        )?;
        if self.svar(max)? != "TriggerRemembered$Valid Card.nonLand" {
            return None;
        }
        require_fields(
            self.sub(counters)?,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Targeted"),
                ("CounterType", "STUN"),
                ("CounterNum", "1"),
            ],
        )?;
        require_fields(
            self.sub(rd.rec.get("SubAbility")?)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        rd.get("RememberObjects");
        let what = ObjRef::Target(0);
        let mode = Mode {
            targets: vec![TargetFilter::Creature],
            groups: vec![TargetGroup {
                first: 0,
                count: 1,
                min: 0,
                one_graveyard: false,
                division: None,
                pair: None,
                variable: Some(card_model::VariableTargets::UpToTriggeringAmount),
            }],
            effect: Effect::Seq(vec![
                Effect::EachTarget(Box::new(Effect::Tap { what })),
                Effect::EachTarget(Box::new(Effect::PutCounters {
                    what,
                    kind: CounterKind::STUN,
                    count: Amount::Fixed(1),
                })),
            ]),
        };
        Some(self.reflexive_action(
            mode,
            Some(Amount::Noted(vec![Selector {
                not_types: vec![CardType::Land],
                ..Selector::default()
            }])),
        ))
    }

    /// D-2482. The first trigger has the target. Its mana value is
    /// the energy price and the second trigger has no target.
    pub(super) fn reflexive_target_energy(&mut self, first: &'a Record) -> Option<Mode> {
        let execute = first.get("Execute")?;
        require_fields(
            first,
            &[
                ("DB", "ImmediateTrigger"),
                ("RememberObjects", "Targeted"),
                ("ValidTgts", "Permanent.nonLand"),
                ("UnlessCost", "PayEnergy<X>"),
                ("UnlessPayer", "You"),
                ("UnlessSwitched", "True"),
                ("Execute", execute),
            ],
        )?;
        if self.svar("X")? != "Targeted$CardManaCost" {
            return None;
        }
        require_fields(
            self.sub(execute)?,
            &[("DB", "Destroy"), ("Defined", "DelayTriggerRememberedLKI")],
        )?;
        let ability = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::Reflexive,
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Destroy {
                    what: ObjRef::Noted,
                },
            }),
        });
        Some(Mode {
            targets: vec![TargetFilter::Permanent(vec![Selector {
                not_types: vec![CardType::Land],
                ..Selector::default()
            }])],
            groups: Vec::new(),
            effect: Effect::PayTargetEnergy(Box::new(Effect::DelayedTrigger {
                ability,
                window: DelayWindow::Reflexive,
                player: None,
                amount: None,
                objects: Some(ObjRef::Target(0)),
                one: true,
                every_time: false,
            })),
        })
    }

    /// CR 603.12, 608.2h. Check the player's life once, before the
    /// payment. The second trigger inherits only the event player.
    pub(super) fn life_checked_payment(&mut self, first: &'a Record) -> Option<Mode> {
        let life = first.get("ConditionCheckSVar")?;
        let cmp = first.get("ConditionSVarCompare")?;
        let price = first.get("UnlessCost")?;
        let execute = first.get("Execute")?;
        require_fields(
            first,
            &[
                ("DB", "ImmediateTrigger"),
                ("ConditionCheckSVar", life),
                ("ConditionSVarCompare", cmp),
                ("UnlessCost", price),
                ("UnlessPayer", "You"),
                ("UnlessSwitched", "True"),
                ("Execute", execute),
            ],
        )?;
        let limit = i32::try_from(positive_keyword_number(cmp.strip_prefix("LE")?)?).ok()?;
        let mana = mana_cost(price).ok()??;
        if self.svar(life)? != "TriggeredTarget$LifeTotal"
            || mana.has_x()
            || mana.has_hybrid()
            || mana.has_phyrexian()
            || mana.symbols.is_empty()
        {
            return None;
        }
        require_fields(
            self.sub(execute)?,
            &[("DB", "LosesGame"), ("Defined", "Spawner>TriggeredTarget")],
        )?;
        let trigger = self.reflexive_action(
            Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::LoseGame {
                    who: PlayerRef::TriggeringPlayer,
                    at_life: None,
                },
            },
            None,
        );
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::If {
                test: Condition::TriggeringPlayerLifeAtMost(limit),
                then: Box::new(Effect::Pay {
                    who: PlayerRef::You,
                    cost: card_model::Cost {
                        mana: Some(mana),
                        ..Default::default()
                    },
                    paid: Box::new(trigger),
                    unpaid: Box::new(Effect::Seq(Vec::new())),
                }),
            },
        })
    }

    /// CR 603.12. Freeze the amount and the choice of consequence
    /// before state-based actions can remove a sacrificed token.
    pub(super) fn reflexive_action(&mut self, mode: Mode, amount: Option<Amount>) -> Effect {
        self.reflexive_instruction(mode, amount, DelayWindow::Reflexive)
    }

    fn reflexive_instruction(
        &mut self,
        mode: Mode,
        amount: Option<Amount>,
        window: DelayWindow,
    ) -> Effect {
        let ability = self.granted.len() as u16;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::Reflexive,
            body: Body::Effect(mode),
            intervening_if: None,
            once_each_turn: false,
        });
        Effect::DelayedTrigger {
            ability,
            window,
            player: None,
            amount,
            objects: None,
            one: false,
            every_time: false,
        }
    }

    // CR 603.12a. The price, positive-count test and modal ceiling
    // must all use the same announced variable.
    pub(super) fn repeated_payment_modes(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.in_trigger
            || !self.trig.entered
            || self.in_delayed
            || self.in_effect
            || self.has_x_cost
            || self.optional_trigger
            || self.memory
            || self.granting != 0
        {
            return None;
        }
        let price = first.get("Cost")?;
        let (symbol, count) = price
            .strip_prefix("Mana<")?
            .strip_suffix('>')?
            .split_once('\\')?;
        let mana = mana_cost(symbol).ok()??;
        let [card_model::ManaSymbol::Colored(color)] = mana.symbols.as_slice() else {
            return None;
        };
        let cap = first.get("AnnounceMax")?;
        let max = cap.parse::<u8>().ok()?;
        let next = first.get("Execute")?;
        require_fields(
            first,
            &[
                ("AB", "ImmediateTrigger"),
                ("Cost", price),
                ("Announce", count),
                ("AnnounceMax", cap),
                ("ConditionCheckSVar", count),
                ("RememberSVarAmount", count),
                ("Execute", next),
            ],
        )?;
        let charm = self.sub(next)?;
        let choices = charm.get("Choices")?;
        require_fields(
            charm,
            &[
                ("DB", "Charm"),
                ("MinCharmNum", "0"),
                ("CharmNum", "Count$TriggerRememberAmount"),
                ("Choices", choices),
            ],
        )?;
        let names: Vec<_> = choices.split(',').map(str::trim).collect();
        if count.is_empty()
            || max == 0
            || names.len() < 2
            || usize::from(max) > names.len()
            || names
                .iter()
                .enumerate()
                .any(|(i, n)| n.is_empty() || names[..i].contains(n))
        {
            return None;
        }
        // Only the number is remembered. Do not let a mode refer
        // to the entering permanent as the payment event's subject.
        let saved = std::mem::take(&mut self.trig);
        let modes = names
            .into_iter()
            .map(|name| {
                let record = self.sub(name)?;
                self.mode(record, true, "DB", false)
            })
            .collect::<Option<Vec<_>>>();
        self.trig = saved;
        let ability = self.granted.len() as u16;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::PaidModes,
            body: Body::Modal {
                min: 0,
                max,
                modes: modes?,
                more: None,
                repeat: false,
                pawprints: vec![],
                restriction: None,
                mode_costs: vec![],
                escalate: None,
                escalate_action: None,
            },
            intervening_if: None,
            once_each_turn: false,
        });
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::DelayedTrigger {
                ability,
                window: DelayWindow::PaidModes { color: *color, max },
                player: None,
                amount: None,
                objects: None,
                one: false,
                every_time: false,
            },
        })
    }

    /// CR 603.12. The payment remembers X and the damaged player,
    /// not the total mana value exiled or a snapshot of permanents.
    pub(super) fn evidence_after_damage(&mut self, rec: &Record, exec: &str) -> Option<AbilityDef> {
        if self.granting != 0
            || self.in_effect
            || self.in_delayed
            || self.has_x_cost
            || !self.permanent()
        {
            return None;
        }
        require_fields(
            rec,
            &[
                ("Mode", "DamageDone"),
                ("ValidSource", "Card.Self"),
                ("ValidTarget", "Player"),
                ("CombatDamage", "True"),
                ("Execute", exec),
            ],
        )?;
        let cost = self.sub(exec)?;
        let next = cost.get("Execute")?;
        require_fields(
            cost,
            &[
                ("AB", "ImmediateTrigger"),
                ("Cost", "CollectEvidence<X>"),
                ("RememberSVarAmount", "X"),
                ("Execute", next),
            ],
        )?;
        if self.svar("X")? != "Count$xPaid" {
            return None;
        }
        require_fields(
            self.sub(next)?,
            &[
                ("DB", "DamageAll"),
                ("NumDmg", "Count$TriggerRememberAmount"),
                (
                    "ValidCards",
                    "Creature.ControlledBy Spawner>TriggeredTarget,Planeswalker.ControlledBy Spawner>TriggeredTarget",
                ),
            ],
        )?;
        let damage = Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DamageEach {
                each: Selector {
                    types: vec![CardType::Creature, CardType::Planeswalker],
                    combat_relation: Some(card_model::CombatRelation::ControlledByTriggeringPlayer),
                    ..Default::default()
                },
                amount: Amount::TriggeringAmount,
            },
        };
        let paid = self.reflexive_instruction(damage, None, DelayWindow::CollectEvidenceX);
        Some(AbilityDef::Triggered {
            when: Trigger::Damage {
                by: Some(ObjFilter::This),
                to: card_model::DamageTo::Player(Who::Any),
                combat: Some(true),
                per: card_model::DamagePer::Each,
            },
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::May(Box::new(paid)),
            }),
            intervening_if: None,
            once_each_turn: false,
        })
    }

    // D-2214. The entry trigger's subject already follows the
    // entering object. Only the amount needs to cross the payment.
    pub(super) fn entry_x_counters(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.in_trigger
            || !self.trig.entered
            || self.in_delayed
            || self.in_effect
            || self.has_x_cost
            || self.optional_trigger
            || !matches!(self.trig.named("TriggeredCard"), Some(Named::It))
            || self.svar("X")? != "Count$xPaid"
        {
            return None;
        }
        let next = first.get("Execute")?;
        require_fields(
            first,
            &[
                ("AB", "ImmediateTrigger"),
                ("Cost", "X"),
                ("Execute", next),
                ("RememberObjects", "TriggeredCardLKICopy"),
            ],
        )?;
        let put = self.sub(next)?;
        let k = put.get("CounterType")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("Defined", "DelayTriggerRememberedLKI"),
                ("CounterType", k),
                ("CounterNum", "X"),
            ],
        )?;
        let kind = self.counter_kind(Some(k))?;
        let mode = Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::PutCounters {
                what: ObjRef::Triggering,
                kind,
                count: Amount::TriggeringAmount,
            },
        };
        let trigger = self.reflexive_instruction(mode, None, DelayWindow::PaidX(None));
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::May(Box::new(trigger)),
        })
    }

    // D-1297. Forge expresses this optional sacrifice as a price
    // on the reflexive ability. It occurs while the parent resolves.
    pub(super) fn sacrifice_power_trigger(&mut self, r: &'a Record) -> Option<Mode> {
        if self.optional_trigger || self.delayed_noted.is_some() {
            return None;
        }
        let name = r.get("Execute")?;
        let price = r.get("Cost")?;
        if !matches!(
            price,
            "Sac<1/Creature.Other/another creature>"
                | "Sac<1/Creature.StrictlyOther/another creature>"
        ) {
            return None;
        }
        let mut fields = vec![
            ("AB", "ImmediateTrigger"),
            ("Execute", name),
            ("Cost", price),
        ];
        let remembered = r.get("RememberObjects").is_some();
        if remembered {
            fields.push(("RememberObjects", "Sacrificed"));
        }
        require_fields(r, &fields)?;
        let damage = self.sub(name)?;
        let power = damage.get("NumDmg")?;
        if self.svar(power)?
            != if remembered {
                "TriggerRemembered$CardPower"
            } else {
                "Spawner>Sacrificed$CardPower"
            }
        {
            return None;
        }
        let mut fields = vec![
            ("DB", "DealDamage"),
            ("ValidTgts", "Any"),
            ("NumDmg", power),
        ];
        let hit = Effect::DealDamage {
            to: TargetRef::Target(0),
            amount: Amount::TriggeringAmount,
            by: DamageBy::This,
        };
        let effect = if let Some(next) = damage.get("SubAbility") {
            fields.push(("SubAbility", next));
            let make = self.sub(next)?;
            let token = make.get("TokenScript")?;
            let count = make.get("TokenAmount")?;
            require_fields(
                make,
                &[
                    ("DB", "Token"),
                    ("TokenAmount", count),
                    ("TokenScript", token),
                ],
            )?;
            let count = count.parse::<u32>().ok().filter(|n| *n > 0)?;
            self.ordinary_token(token);
            Effect::Seq(vec![
                hit,
                Effect::CreateToken {
                    who: PlayerRef::You,
                    token: token.into(),
                    count: Amount::Fixed(count),
                },
            ])
        } else {
            hit
        };
        require_fields(damage, &fields)?;
        let trigger = self.reflexive_action(
            Mode {
                targets: vec![TargetFilter::AnyTarget],
                groups: Vec::new(),
                effect,
            },
            Some(Amount::NotedTotal(Measure::Power)),
        );
        Some(Self::after_sacrifice(
            self.selector("Creature.Other")?,
            false,
            true,
            trigger,
        ))
    }

    pub(super) fn sacrifice_reflexive(&mut self, first: &'a Record) -> Option<Mode> {
        let own = Rd::new(first, "Sacrifice");
        if first.head() == Some(("AB", "Sacrifice")) {
            own.get("Cost");
            if own.get("Planeswalker").is_some_and(|v| v != "True") {
                return None;
            }
        }
        own.get("AILogic");
        let after = Rd::new(self.sub(own.get("SubAbility")?)?, "ImmediateTrigger");
        let action = self.sub(after.get("Execute")?)?;
        let valid = own.get("SacValid")?;
        let sel = self.selector(valid)?;
        let optional = match own.get("Optional") {
            None | Some("False") => false,
            Some("True") => true,
            _ => return None,
        };
        let many = match own.get("Amount").unwrap_or("1") {
            "1" => false,
            name if optional && self.svar(name)? == format!("Count$Valid {valid}.YouCtrl") => true,
            _ => return None,
        };
        let remember = after.get("RememberObjects");
        if !self.local_memory(first).0
            || self.delayed_noted.is_some()
            || own.get("Defined").unwrap_or("You") != "You"
            || own.get("RememberSacrificed") != Some("True")
            || after.get("ConditionDefined") != Some("RememberedLKI")
            || !(after.get("ConditionPresent") == Some("Card")
                || (after.get("ConditionPresent") == Some("Creature") && valid == "Creature"))
            || after.get("ConditionCompare").unwrap_or("GE1") != "GE1"
            || !matches!(remember, None | Some("RememberedLKI"))
        {
            return None;
        }
        if let Some(cleanup) = after.get("SubAbility") {
            require_fields(
                self.sub(cleanup)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
        }
        own.finish(&mut self.blockers);
        after.finish(&mut self.blockers);
        let counted = |sels| Condition::Compare {
            amount: Amount::Noted(sels),
            cmp: Cmp::AtLeast,
            n: 1,
        };
        let delayed = match action.head()? {
            ("DB", "DealDamage") if !many => {
                let number = action.get("NumDmg")?;
                let next = action.get("SubAbility")?;
                require_fields(
                    action,
                    &[
                        ("DB", "DealDamage"),
                        ("ValidTgts", "Any"),
                        ("NumDmg", number),
                        ("SubAbility", next),
                    ],
                )?;
                let tail = self.sub(next)?;
                let hit = |amount| Effect::DealDamage {
                    to: TargetRef::Target(0),
                    amount,
                    by: DamageBy::This,
                };
                let targeted = |effect| Mode {
                    targets: vec![TargetFilter::AnyTarget],
                    groups: Vec::new(),
                    effect,
                };
                match tail.head()? {
                    ("DB", "GainLife") => {
                        let life = tail.get("LifeAmount")?;
                        require_fields(tail, &[("DB", "GainLife"), ("LifeAmount", life)])?;
                        self.reflexive_action(
                            targeted(Effect::Seq(vec![
                                hit(Amount::Fixed(number.parse().ok()?)),
                                Effect::GainLife {
                                    who: PlayerRef::You,
                                    amount: Amount::Fixed(life.parse().ok()?),
                                },
                            ])),
                            None,
                        )
                    }
                    ("DB", "Draw")
                        if remember.is_some()
                            && self.svar(number)? == "TriggerRemembered$CardPower" =>
                    {
                        let kind = tail.get("ConditionPresent")?;
                        require_fields(
                            tail,
                            &[
                                ("DB", "Draw"),
                                ("ConditionDefined", "DelayTriggerRememberedLKI"),
                                ("ConditionPresent", kind),
                                ("NumCards", number),
                            ],
                        )?;
                        let selector = self.selector(kind)?;
                        if selector
                            != (Selector {
                                subtypes: vec![kind.to_string()],
                                ..Selector::default()
                            })
                        {
                            return None;
                        }
                        let power = Some(Amount::NotedTotal(Measure::Power));
                        let damage = hit(Amount::TriggeringAmount);
                        let draw = Effect::Draw {
                            who: PlayerRef::You,
                            amount: Amount::TriggeringAmount,
                        };
                        Effect::IfElse {
                            test: counted(vec![selector]),
                            then: Box::new(self.reflexive_action(
                                targeted(Effect::Seq(vec![damage.clone(), draw])),
                                power.clone(),
                            )),
                            otherwise: Box::new(self.reflexive_action(targeted(damage), power)),
                        }
                    }
                    _ => return None,
                }
            }
            // CR 603.12, 608.2h. The amount is fixed before
            // priority. The set of creatures waits for resolution.
            ("DB", "PumpAll")
                if !many && !optional && remember.is_some() && valid == "Creature" =>
            {
                let decrease = action.get("NumAtt")?;
                require_fields(
                    action,
                    &[
                        ("DB", "PumpAll"),
                        ("ValidCards", "Creature"),
                        ("NumAtt", decrease),
                        ("NumDef", decrease),
                    ],
                )?;
                if self.svar(decrease.strip_prefix('-')?)? != "TriggerRemembered$CardToughness" {
                    return None;
                }
                let loss = Box::new(card_model::Signed {
                    amount: Amount::TriggeringAmount,
                    negative: true,
                });
                self.reflexive_action(
                    Mode {
                        targets: Vec::new(),
                        groups: Vec::new(),
                        effect: Effect::ApplyAll {
                            affected: sel.clone(),
                            effects: vec![ContinuousEffect::ModifyPTBy {
                                power: loss.clone(),
                                toughness: loss,
                            }],
                            until_end_of_turn: true,
                        },
                    },
                    Some(Amount::NotedTotal(Measure::Toughness)),
                )
            }
            ("DB", "Pump") if many && remember.is_some() => {
                let max = action.get("TargetMax")?;
                let kw = action.get("KW")?;
                require_fields(
                    action,
                    &[
                        ("DB", "Pump"),
                        ("ValidTgts", "Creature"),
                        ("TargetMin", "0"),
                        ("TargetMax", max),
                        ("KW", kw),
                    ],
                )?;
                if self.svar(max)? != "TriggerRemembered$Amount" {
                    return None;
                }
                let mode = Mode {
                    targets: vec![TargetFilter::Creature],
                    groups: vec![TargetGroup {
                        first: 0,
                        count: 1,
                        min: 0,
                        one_graveyard: false,
                        division: None,
                        pair: None,
                        variable: Some(card_model::VariableTargets::UpToTriggeringAmount),
                    }],
                    effect: Effect::EachTarget(Box::new(Effect::Apply {
                        what: ObjRef::Target(0),
                        effects: vec![ContinuousEffect::AddKeywords(keywords(kw)?)],
                        until_end_of_turn: true,
                    })),
                };
                self.reflexive_action(mode, Some(Amount::Noted(vec![])))
            }
            _ => return None,
        };
        Some(Self::after_sacrifice(sel, many, optional, delayed))
    }

    fn after_sacrifice(sel: Selector, many: bool, optional: bool, delayed: Effect) -> Mode {
        Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::SacrificeChoice {
                    who: PlayerRef::You,
                    greatest_mana_value: false,
                    cards: vec![sel],
                    amount: (!many).then_some(Amount::Fixed(1)),
                    up_to: optional,
                })),
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::Noted(vec![]),
                        cmp: Cmp::AtLeast,
                        n: 1,
                    },
                    then: Box::new(delayed),
                },
            ]),
        }
    }

    /// D-654. Resolve a delayed trigger to install the replacement
    /// on one particular spell, even if its source has since left.
    pub(super) fn next_cast_entry(
        &mut self,
        first: &'a Record,
        root: &str,
        from_mana: bool,
    ) -> Option<Mode> {
        let event = first.get("Triggers")?;
        require_fields(first, &[(root, "Effect"), ("Triggers", event)])?;
        let cast = self.sub(event)?;
        let name = cast.get("Execute")?;
        let link = self.sub(name)?;
        if from_mana && cast.get("Mode") == Some("SpellAbilityCast") {
            require_fields(
                cast,
                &[
                    ("Mode", "SpellAbilityCast"),
                    ("ValidSA", "Activated,Spell"),
                    ("ValidActivatingPlayer", "You"),
                    ("HasXManaCost", "True"),
                    ("OneOff", "True"),
                    ("Execute", name),
                ],
            )?;
            return self.delayed_next_action(
                Trigger::NextCastOrActivateWithX,
                Self::copy_triggering_action(link)?,
            );
        }
        // CR 107.3e. This watches spells only. The cast supplies
        // X to the delayed effect even when the source has left.
        if from_mana && cast.get("HasXManaCost") == Some("True") {
            require_fields(
                cast,
                &[
                    ("Mode", "SpellCast"),
                    ("ValidActivatingPlayer", "You"),
                    ("ValidSA", "Spell"),
                    ("OneOff", "True"),
                    ("HasXManaCost", "True"),
                    ("Execute", name),
                ],
            )?;
            let next = link.get("SubAbility")?;
            require_fields(link, &[("DB", "Draw"), ("SubAbility", next)])?;
            let gain = self.sub(next)?;
            let amount = gain.get("LifeAmount")?;
            require_fields(gain, &[("DB", "GainLife"), ("LifeAmount", amount)])?;
            let x = self
                .svar(amount)?
                .strip_prefix("SVar$")?
                .strip_suffix("/HalfDown")?;
            if self.svar(x)? != "Count$xPaid" {
                return None;
            }
            return self.delayed_next_action(
                Trigger::Cast {
                    by: Who::You,
                    types: vec![],
                    spells: vec![Selector {
                        mana_test: Some(card_model::ManaTest::CostContainsX),
                        ..Default::default()
                    }],
                    nth: None,
                    copies: false,
                },
                Effect::Seq(vec![
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1),
                    },
                    Effect::GainLife {
                        who: PlayerRef::You,
                        amount: Amount::Calc(Box::new(Amount::TriggeringSpellX), Calc::HalfDown),
                    },
                ]),
            );
        }
        if from_mana && cast.get("ValidCard") == Some("Artifact") {
            require_fields(
                cast,
                &[
                    ("Mode", "SpellCast"),
                    ("ValidCard", "Artifact"),
                    ("ValidActivatingPlayer", "You"),
                    ("OneOff", "True"),
                    ("TriggerZones", "Command"),
                    ("Execute", name),
                ],
            )?;
            let grant = self.spell_sunburst(link)?;
            return self.delayed_cast_entry(CardType::Artifact, grant);
        }
        let change = link.get("ReplacementEffects")?;
        let entry = self.sub(change)?;
        let add = entry.get("ReplaceWith")?;
        let put = self.sub(add)?;
        let mut watch = vec![
            ("Mode", "SpellCast"),
            ("ValidCard", "Creature"),
            ("ValidActivatingPlayer", "You"),
            ("OneOff", "True"),
            ("Execute", name),
        ];
        let mut install = vec![
            ("DB", "Effect"),
            ("RememberObjects", "TriggeredCard"),
            ("ReplacementEffects", change),
        ];
        let mut replace = vec![
            ("Event", "Moved"),
            ("ValidCard", "Card.IsRemembered"),
            ("Destination", "Battlefield"),
            ("ReplaceWith", add),
            ("ReplacementResult", "Updated"),
        ];
        let mut counters = vec![
            ("DB", "PutCounter"),
            ("Defined", "ReplacedCard"),
            ("CounterType", "P1P1"),
            ("ETB", "True"),
        ];
        let n = if from_mana {
            // D-1138. The explicit cleanup removes the command-zone
            // effect, not the permanent entering from the stack.
            watch.push(("TriggerZones", "Command"));
            replace.push(("Origin", "Stack"));
            let cleanup = put.get("SubAbility")?;
            require_fields(
                self.sub(cleanup)?,
                &[
                    ("DB", "ChangeZone"),
                    ("Defined", "Self"),
                    ("Origin", "Command"),
                    ("Destination", "Exile"),
                ],
            )?;
            let count = put.get("CounterNum")?;
            counters.extend([("CounterNum", count), ("SubAbility", cleanup)]);
            count.parse::<u32>().ok().filter(|n| *n > 0)?
        } else {
            install.push(("ExileOnMoved", "Stack"));
            counters.push(("CounterNum", "1"));
            1
        };
        require_fields(cast, &watch)?;
        require_fields(link, &install)?;
        require_fields(entry, &replace)?;
        require_fields(put, &counters)?;
        let replace = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Replacement {
            replaces: Replaces::RememberedEnters {
                per_command_cast: false,
            },
            with: ReplaceWith::EntersWithCounters {
                kind: CounterKind::PlusOne,
                n,
            },
        });
        self.delayed_cast_entry(
            CardType::Creature,
            Effect::Lasting {
                abilities: vec![replace],
                about: Some(ObjRef::Triggering),
                until_end_of_turn: false,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        )
    }

    /// D-2183. Keep the cast spell as the subject of the delayed
    /// trigger. Its mana value includes the X announced on the stack.
    pub(super) fn next_creature_search(&mut self, event: &'a str) -> Option<Effect> {
        let cast = self.sub(event)?;
        let key = cast.get("Execute")?;
        require_fields(
            cast,
            &[
                ("Mode", "SpellCast"),
                ("ValidCard", "Creature"),
                ("ValidActivatingPlayer", "You"),
                ("OneOff", "True"),
                ("TriggerZones", "Command"),
                ("Execute", key),
            ],
        )?;
        let search = self.sub(key)?;
        let valid = search.get("ChangeType")?;
        require_fields(
            search,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("ChangeType", valid),
                ("ChangeNum", "1"),
            ],
        )?;
        if self.svar(valid.strip_prefix("Creature.cmcLT")?)?
            != "TriggeredSpellAbility$CardManaCostLKI"
        {
            return None;
        }
        let effect = Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Library,
            cards: vec![Selector {
                types: vec![CardType::Creature],
                mana_value_test: Some(Box::new(card_model::ManaValueTest::LessThan(
                    Amount::TriggeringSpellManaValue,
                ))),
                ..Selector::default()
            }],
            count: Amount::Fixed(1),
            must: false,
            to: CardDest::Battlefield { tapped: false },
            reveal: false,
            shuffle: true,
            optional: false,
            share_land_type: false,
            selection: None,
            by: card_model::Picker::Owner,
            shown: card_model::HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        Some(self.delayed_cast_entry(CardType::Creature, effect)?.effect)
    }

    fn delayed_cast_entry(&mut self, kind: CardType, effect: Effect) -> Option<Mode> {
        self.delayed_next_action(
            Trigger::Cast {
                by: Who::You,
                types: vec![kind],
                spells: Vec::new(),
                nth: None,
                copies: false,
            },
            effect,
        )
    }

    fn delayed_next_action(&mut self, when: Trigger, effect: Effect) -> Option<Mode> {
        let ability = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Triggered {
            when,
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect,
            }),
        });
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DelayedTrigger {
                ability,
                window: DelayWindow::ThisTurn,
                player: None,
                amount: None,
                objects: None,
                one: false,
                every_time: false,
            },
        })
    }

    /// D-339. The immediate listener represents a rule that applies to
    /// the spell as it becomes cast, without putting an ability on the stack.
    fn protect_next_spell(&mut self, rd: &Rd<'a>, when: Trigger) -> Option<Effect> {
        let Trigger::Cast { types, spells, .. } = when else {
            return None;
        };
        if !spells.is_empty()
            || !self.oracle_says("the next ")
            || !self.oracle_says("spell you cast this turn can't be countered")
        {
            return None;
        }
        let effect = self.sub(rd.get("Execute")?)?;
        let grant = Rd::new(effect, "next spell");
        if effect.head() != Some(("DB", "Effect"))
            || grant.get("RememberObjects") != Some("TriggeredCard")
            || grant.get("ForgetOnMoved") != Some("Stack")
        {
            return None;
        }
        let prohibit = self.sub(grant.get("ReplacementEffects")?)?;
        let rule = Rd::new(prohibit, "next spell counter");
        if rule.get("Event") != Some("Counter")
            || rule.get("ValidCard") != Some("Card.IsRemembered")
            || rule.get("ValidSA") != Some("Spell")
            || rule.get("Layer") != Some("CantHappen")
            || effect.params.iter().any(|(k, _)| {
                !matches!(
                    k.as_str(),
                    "DB" | "ReplacementEffects"
                        | "RememberObjects"
                        | "ForgetOnMoved"
                        | "SpellDescription"
                )
            })
            || prohibit.params.iter().any(|(k, _)| {
                !matches!(
                    k.as_str(),
                    "Event" | "ValidCard" | "ValidSA" | "Layer" | "Description"
                )
            })
        {
            return None;
        }
        grant.finish(&mut self.blockers);
        rule.finish(&mut self.blockers);
        Some(Effect::ProtectNextSpell { types })
    }

    /// The body of a spell, activated ability or trigger: a single mode, or a Charm.
    /// A delayed triggered ability (docs/forge/effects.md §24, CR 603.7): so far "at the
    /// beginning of [step]", remembering nothing, the countered spell's mana value, or its
    /// controller. The line is the trigger: `Mode$`, `Phase$`, `ValidPlayer$`, `Execute$`.
    pub(super) fn delayed_trigger(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        reflexive: bool,
    ) -> Option<Effect> {
        if reflexive {
            return self.reflexive_trigger(rd, chain);
        }
        // CR 603.2c. This is one listener. Whichever qualifying
        // event occurs first consumes the spell's registration.
        if rd.rec.get("Mode") == Some("SpellAbilityCast") {
            rd.get("Mode");
            if !self.in_spell
                || self.in_delayed
                || self.in_trigger
                || self.in_effect
                || rd.rec.get("SP") != Some("DelayedTrigger")
                || rd.get("ValidSA") != Some("Spell.Instant,Spell.Sorcery,Activated.Loyalty")
                || rd.get("ValidActivatingPlayer") != Some("You")
                || rd.get("ThisTurn") != Some("True")
                || !self.oracle_says("when you next cast")
            {
                self.block("DelayedTrigger:expected the next spell or loyalty activation");
                return None;
            }
            let copy = self.sub(rd.get("Execute")?)?;
            require_fields(
                copy,
                &[
                    ("DB", "CopySpellAbility"),
                    ("Defined", "TriggeredSpellAbility"),
                    ("Amount", "2"),
                    ("MayChooseTarget", "True"),
                ],
            )?;
            let when = Trigger::Any(vec![
                Trigger::Cast {
                    by: Who::You,
                    types: vec![CardType::Instant, CardType::Sorcery],
                    spells: Vec::new(),
                    copies: false,
                    nth: None,
                },
                Trigger::ActivateLoyalty,
            ]);
            let mode = self.delayed_next_action(
                when,
                Effect::copies_with_new_targets(ObjRef::Triggering, 2),
            )?;
            return Some(mode.effect);
        }
        if rd.rec.get("Mode") == Some("ChangesZone") {
            // CR 603.7c, 603.10a, 700.4. The trigger watches one
            // specific permanent. Only the actual graveyard move counts.
            rd.get("Mode");
            // D-2622. The activation's source is independent of
            // the fight target. Keep its identity through the end
            // of the turn, including a death from lethal damage.
            let watches_source = rd.rec.get("RememberObjects") == Some("Self")
                && !self.in_spell
                && !self.in_trigger
                && !self.in_delayed
                && !self.in_effect
                && self.granting == 0
                && self.from_zone == ActivationZone::Battlefield
                && rd.rec.get("ValidTgts").is_none()
                && matches!(
                    chain.effects.as_slice(),
                    [Effect::Fight {
                        first: ObjRef::This,
                        second: ObjRef::Target(0)
                    }]
                );
            if rd.get("Origin") != Some("Battlefield")
                || rd.get("Destination") != Some("Graveyard")
                || rd.get("ValidCard") != Some("Card.IsTriggerRemembered")
                || rd.get("ThisTurn") != Some("True")
                || (!watches_source && rd.rec.get("RememberObjects") != Some("Targeted"))
                || rd.rec.get("RememberNumber").is_some()
            {
                self.block("DelayedTrigger:expected death of one target this turn");
                return None;
            }
            if rd.rec.get("ValidTgts").is_some() {
                self.target(rd, chain, false)?;
            }
            if !matches!(
                chain.targets.as_slice(),
                [TargetFilter::Creature | TargetFilter::Permanent(_)]
            ) || chain.target_moved.is_some()
                || !chain.groups.is_empty()
            {
                self.block("DelayedTrigger:death of one permanent target");
                return None;
            }
            return self.delayed_tail(
                rd,
                chain,
                Trigger::Dies(ObjFilter::Remembered),
                DelayWindow::ThisTurn,
            );
        }
        if rd.rec.get("Mode") == Some("AttackersDeclared") {
            // D-1315. The ability watches the next actual declaration,
            // independent of any combat granted by the same effect.
            rd.get("Mode");
            let when = self.trigger_event(rd)?;
            if !matches!(
                when,
                Trigger::PlayerAttacks {
                    by: Who::You,
                    with: None,
                    at_least: 1
                }
            ) || rd.get("ThisTurn") != Some("True")
                || rd.get("TriggerZones") != Some("Battlefield")
                || rd.rec.get("RememberObjects").is_some()
                || rd.rec.get("RememberNumber").is_some()
                || !self.oracle_says("when you next attack this turn")
            {
                self.block("DelayedTrigger:expected your next attack this turn");
                return None;
            }
            return self.delayed_tail(rd, chain, when, DelayWindow::ThisTurn);
        }
        if rd.rec.get("Mode") == Some("SpellCast") {
            // D-259. A one-shot trigger, distinct from a lasting
            // effect on every spell or a replacement for countering.
            let when = self.trigger_event(rd)?;
            if !matches!(
                when,
                Trigger::Cast {
                    by: Who::You,
                    nth: None,
                    copies: false,
                    ..
                }
            ) || rd.get("ThisTurn") != Some("True")
                || rd.rec.get("RememberObjects").is_some()
                || rd.rec.get("RememberNumber").is_some()
                || !self.oracle_says("next")
            {
                self.block("DelayedTrigger:expected the next spell this turn");
                return None;
            }
            if rd.get("Static") == Some("True") {
                let result = self.protect_next_spell(rd, when);
                if result.is_none() {
                    self.block("DelayedTrigger:unsupported immediate cast instruction");
                }
                return result;
            }
            if rd.rec.get("Static").is_some() {
                self.block("DelayedTrigger:unknown static flag");
                return None;
            }
            let delayed = self.delayed_tail(rd, chain, when, DelayWindow::ThisTurn)?;
            let Effect::DelayedTrigger {
                ability, amount, ..
            } = &delayed
            else {
                return None;
            };
            // CR 702.88. Only a hand cast can receive this grant.
            // The usual delayed trigger supplies the spell object.
            if amount.is_none()
                && rd.rec.get("AB") == Some("DelayedTrigger")
                && rd.rec.get("ValidCard")
                    == Some("Instant.wasCastFromYourHand,Sorcery.wasCastFromYourHand")
                && matches!(rd.get("Stackable"), None | Some("False"))
                && self.oracle_says("from your hand this turn")
                && self.oracle_says("gains rebound")
                && self.sub(rd.get("Execute")?).is_some_and(|grant| {
                    require_fields(
                        grant,
                        &[
                            ("DB", "Pump"),
                            ("Defined", "TriggeredCard"),
                            ("KW", "Rebound"),
                            ("PumpZone", "Stack"),
                        ],
                    )
                    .is_some()
                })
            {
                return Some(delayed);
            }
            // CR 400.7a. Use the ordinary cast trigger's grant to
            // carry haste from the spell to its permanent.
            if amount.is_none()
                && rd.rec.get("ValidCard") == Some("Creature")
                && let AbilityDef::Triggered { body: Body::Effect(Mode {
                    targets, groups, effect: Effect::Apply{
                        what: ObjRef::Triggering, effects, until_end_of_turn:true,
                    },
                }), .. } = &self.granted[*ability as usize]
                && targets.is_empty() && groups.is_empty()
                && matches!(effects.as_slice(), [ContinuousEffect::AddKeywords(k)] if k == &[Keyword::Haste])
                && self.oracle_says("when you next cast a creature spell this turn, it gains haste until end of turn")
            {
                return Some(delayed);
            }
            if !matches!(
                &self.granted[*ability as usize],
                AbilityDef::Triggered {
                    body: Body::Effect(Mode {
                        effect: Effect::CopySpell {
                            what: ObjRef::Triggering,
                            count,
                            ..
                        },
                        ..
                    }),
                    ..
                } if matches!((count,amount),(Amount::Fixed(1..) | Amount::CommanderCasts,None) | (Amount::X,Some(Amount::X)))
            ) {
                self.block("DelayedTrigger:next spell needs a direct copy count");
                return None;
            }
            return Some(delayed);
        }
        if rd.rec.get("Mode") != Some("Phase") {
            self.block(format!(
                "DelayedTrigger:mode {}",
                rd.rec.get("Mode").unwrap_or("?")
            ));
            return None;
        }
        rd.get("Mode");
        let mut steps = Vec::new();
        for name in rd.get("Phase").unwrap_or("").split(',') {
            match phase_step(name.trim()) {
                Some(s) => steps.push(s),
                None => {
                    self.block(format!("trig:Phase {}", name.trim()));
                    return None;
                }
            }
        }
        // D-677. Only these cards, at the next end step.
        if rd.rec.get("IsPresent") == Some("Card.IsTriggerRemembered") {
            if steps.as_slice() != [TriggerStep::EndStep]
                || chain.noted_at != Some("Exile")
                || rd.get("PresentZone") != Some("Exile")
                || rd.rec.get("RememberObjects") != Some("Remembered")
            {
                self.block("DelayedTrigger:expected the exiled group at the next end step");
                return None;
            }
            rd.get("IsPresent");
            return self.delayed_tail(rd, chain, Trigger::EndStepIfStillExiled, DelayWindow::Next);
        }
        if steps.as_slice() == [TriggerStep::EndStep]
            && rd.rec.get("ValidPlayer") == Some("Player.IsTriggerRemembered")
            && rd.rec.get("RememberObjects") == Some("TargetedOwner & RememberedLKI")
        {
            rd.get("ValidPlayer");
            return self.delayed_tail(
                rd,
                chain,
                Trigger::ExiledCardOwnerEndStep,
                DelayWindow::Next,
            );
        }
        let whose = match rd.get("ValidPlayer") {
            None | Some("Player") => Who::Any,
            Some("You") => Who::You,
            Some("Opponent" | "Player.Opponent") => Who::Opponent,
            Some(other) => {
                self.block(format!("trig:Phase player {other}"));
                return None;
            }
        };
        let events: Vec<Trigger> = steps
            .into_iter()
            .map(|step| Trigger::BeginningOf { step, whose })
            .collect();
        let when = match events.len() {
            0 => {
                self.block("DelayedTrigger:no phase");
                return None;
            }
            1 => events.into_iter().next().expect("one"),
            _ => Trigger::Any(events),
        };
        let window = match (rd.get("ThisTurn").is_some(), rd.get("NextTurn").is_some()) {
            (false, false) => DelayWindow::Next,
            (true, false) => DelayWindow::ThisTurn,
            (false, true) => DelayWindow::NextTurn,
            (true, true) => {
                self.block("DelayedTrigger:this turn and next turn");
                return None;
            }
        };
        // CR 603.7b: one with a stated duration ("this turn") triggers each time; Forge's
        // (and the engine's) triggers once. Two different steps of one turn ("your main
        // phase this turn") differ, unless the card says "next".
        if window == DelayWindow::ThisTurn
            && matches!(when, Trigger::Any(_))
            && !self
                .face
                .oracle
                .as_deref()
                .is_some_and(|o| o.to_lowercase().contains("next"))
        {
            self.block("DelayedTrigger:this turn, more than once");
            return None;
        }
        self.delayed_tail(rd, chain, when, window)
    }

    /// CR 603.12: "When you do, …" (Forge's `ImmediateTrigger`, D-106). It is created where
    /// the instruction is reached — on the branch where what it waits for happened (a cost
    /// paid, a condition on what was just done) — and triggers at once; its targets are
    /// chosen as it is put on the stack, after this resolution.
    fn reflexive_trigger(&mut self, rd: &Rd<'a>, chain: &mut Chain) -> Option<Effect> {
        // "Create N separate triggers" (603.12a: once for each time it happened).
        if let Some(n) = rd.get("TriggerAmount")
            && n != "1"
        {
            self.block(format!("ImmediateTrigger:TriggerAmount {}", shape(n)));
            return None;
        }
        if let Some(name) = rd.get("RememberSVarAmount")
            && (name.is_empty()
                || self.outcome != Some((name, card_model::Outcome::Roll))
                || self.trig.amount == Some("Count$TriggerRememberAmount")
                || rd.rec.head() != Some(("DB", "ImmediateTrigger"))
                || rd.rec.get("RememberNumber").is_some()
                || rd.rec.get("RememberObjects").is_some())
        {
            self.block("ImmediateTrigger:RememberSVarAmount");
            return None;
        }
        if rd.get("RememberEach").is_some() {
            self.block("ImmediateTrigger:RememberEach");
            return None;
        }
        // (A hint for Forge's AI only.)
        rd.get("AILogic");
        rd.get("Secondary");
        if self.in_trigger
            && rd.rec.head() == Some(("AB", "ImmediateTrigger"))
            && rd.rec.get("Cost") == Some("X")
        {
            let color = match (rd.get("XColor"), rd.get("XAnnounceTitle")) {
                (None, None) => None,
                (Some("R"), None | Some("any amount of red mana to pay")) => Some(Color::Red),
                _ => {
                    self.block("trigger:reflexive X denomination");
                    return None;
                }
            };
            let then =
                self.delayed_tail(rd, chain, Trigger::Reflexive, DelayWindow::PaidX(color))?;
            return Some(Effect::May(Box::new(then)));
        }
        if rd.rec.get("RememberObjects") == Some("RememberedCard")
            && rd.rec.get("ConditionPresent") == Some("Card.nonLand")
            && rd.rec.head() == Some(("DB", "ImmediateTrigger"))
        {
            let result = self.discarded_nonland_trigger(rd, chain);
            if result.is_none() {
                self.block("ImmediateTrigger:nonland discard group");
            }
            return result;
        }
        self.delayed_tail(rd, chain, Trigger::Reflexive, DelayWindow::Reflexive)
    }

    /// D-614. Read only objects fixed for this delayed trigger.
    /// The amount is measured when damage resolves (CR 603.7c).
    fn delayed_exile_damage(&mut self, r: &'a Record) -> Option<Body> {
        let name = r.get("NumDmg")?;
        let who = r.get("ValidPlayers")?;
        require_fields(
            r,
            &[("DB", "DamageAll"), ("ValidPlayers", who), ("NumDmg", name)],
        )?;
        let factor = match self.svar(name)? {
            "Count$ValidExile Card.IsTriggerRemembered" => 1,
            "Count$ValidExile Card.IsTriggerRemembered/Twice" => 2,
            _ => return None,
        };
        if !matches!(who,"Player.Opponent" | "Opponent") ||
            !self.oracle_says(&format!("deals {factor} damage to each opponent for each of those cards that are still exiled")) {
            return None;
        }
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DealDamage {
                to: TargetRef::Players(PlayerRef::EachOpponent),
                amount: Amount::PerCardStillExiled(factor),
                by: DamageBy::This,
            },
        }))
    }

    /// D-971. The remembered group returns together. The cleanup
    /// confines this replacement to those entry events alone.
    fn delayed_return_with_types(&mut self, r: &'a Record) -> Option<Body> {
        let replacement = r.get("ReplacementEffects")?;
        let back = r.get("SubAbility")?;
        require_fields(
            r,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "DelayTriggerRememberedLKI"),
                ("ReplacementEffects", replacement),
                ("ImprintOnHost", "True"),
                ("ForgetOnMoved", "Exile"),
                ("SubAbility", back),
            ],
        )?;
        let on_entry = self.sub(replacement)?;
        let add = on_entry.get("ReplaceWith")?;
        require_fields(
            on_entry,
            &[
                ("Event", "Moved"),
                (
                    "ValidCard",
                    "Creature.IsRemembered,Planeswalker.IsRemembered",
                ),
                ("Destination", "Battlefield"),
                ("ReplaceWith", add),
                ("ReplacementResult", "Updated"),
            ],
        )?;
        let creature = self.sub(add)?;
        let loyalty = creature.get("SubAbility")?;
        require_fields(
            creature,
            &[
                ("DB", "PutCounter"),
                ("Defined", "ReplacedNewCard.Creature"),
                ("ETB", "True"),
                ("CounterType", "P1P1"),
                ("CounterNum", "1"),
                ("SubAbility", loyalty),
            ],
        )?;
        require_fields(
            self.sub(loyalty)?,
            &[
                ("DB", "PutCounter"),
                ("Defined", "ReplacedNewCard.Planeswalker"),
                ("ETB", "True"),
                ("CounterType", "LOYALTY"),
                ("CounterNum", "1"),
            ],
        )?;
        let returning = self.sub(back)?;
        let clean = returning.get("SubAbility")?;
        require_fields(
            returning,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "DelayTriggerRememberedLKI"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("SubAbility", clean),
            ],
        )?;
        let expires = self.sub(clean)?;
        let finish = expires.get("SubAbility")?;
        require_fields(
            expires,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Imprinted"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
                ("SubAbility", finish),
            ],
        )?;
        require_fields(
            self.sub(finish)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;
        Some(Body::Effect(Mode {
            effect: Effect::ReturnWithTypeCounters,
            targets: Vec::new(),
            groups: Vec::new(),
        }))
    }

    /// D-1040. Only the delayed return move is subject to this
    /// entry replacement. Both refer to the remembered exile object.
    fn delayed_return_with_type(&mut self, r: &'a Record) -> Option<Body> {
        let replacement = r.get("ReplacementEffects")?;
        let back = r.get("SubAbility")?;
        require_fields(
            r,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "DelayTriggerRememberedLKI & Self"),
                ("ReplacementEffects", replacement),
                ("ExileOnMoved", "Exile,Stack"),
                ("SubAbility", back),
            ],
        )?;
        require_fields(
            self.sub(back)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "DelayTriggerRememberedLKI"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
            ],
        )?;
        let (as_type, kind) = self.return_entry_counter(replacement, true)?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ReturnWithCounterIf { as_type, kind },
        }))
    }

    /// CR 603.7c, 608.2h. Spawner refers back to the permanent
    /// in the death event. The delayed trigger supplies only
    /// the new graveyard object and the amount calculated here.
    fn delayed_counter_return(&mut self, r: &'a Record) -> Option<(Body, Amount)> {
        let name = r.get("WithCountersAmount")?;
        let kind = r.get("WithCountersType")?;
        require_fields(
            r,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "DelayTriggerRememberedLKI"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("GainControl", "True"),
                ("WithCountersType", kind),
                ("WithCountersAmount", name),
            ],
        )?;
        if self.svar(name)? != format!("Spawner>TriggeredCard$CardCounters.{kind}/Minus.1") {
            return None;
        }
        let kind = self.counter_kind(Some(kind))?;
        // CR 110.2a. The controller of the delayed ability
        // returns the card. An explicit owner instruction differs.
        if !self.oracle_says(&format!(
            "to the battlefield with one fewer {} counter on it",
            card_model::describe::counter(kind)
        )) {
            return None;
        }
        Some((
            Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::ReturnWithFewerCounters(kind),
            }),
            Amount::Calc(
                Box::new(Amount::DepartedCounters(Some(kind))),
                Calc::Minus(1),
            ),
        ))
    }

    /// CR 603.7c, 611.2c. The delay tracks the cards exiled by
    /// the parent. The grant tracks only the resulting permanents.
    fn delayed_return_with_haste(&mut self, first: &'a Record) -> Option<Body> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZoneAll"),
                ("ChangeType", "Card.IsTriggerRemembered"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let give = self.sub(next)?;
        let clear = give.get("SubAbility")?;
        require_fields(
            give,
            &[
                ("DB", "PumpAll"),
                ("ValidCards", "Card.IsRemembered"),
                ("KW", "Haste"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::PutInto {
                    what: ObjRef::Noted,
                    to: CardDest::Battlefield { tapped: false },
                    shuffle: false,
                    controller: None,
                    counters: Vec::new(),
                    transformed: false,
                    entering: Vec::new(),
                    below: 0,
                })),
                Effect::Apply {
                    what: ObjRef::Noted,
                    effects: vec![ContinuousEffect::AddKeywords(vec![Keyword::Haste])],
                    until_end_of_turn: true,
                },
            ]),
        }))
    }

    /// D-677. The trigger remembers the original group in exile.
    /// The token instruction counts the new group in the graveyard.
    fn delayed_exile_tokens(&mut self, first: &'a Record) -> Option<Body> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "DelayTriggerRememberedLKI"),
                ("Origin", "Exile"),
                ("Destination", "Graveyard"),
                ("RememberChanged", "True"),
                ("ForgetOtherRemembered", "True"),
                ("SubAbility", next),
            ],
        )?;
        let give = self.sub(next)?;
        let token = give.get("TokenScript")?;
        let count = give.get("TokenAmount")?;
        let clear = give.get("SubAbility")?;
        require_fields(
            give,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("TokenOwner", "You"),
                ("TokenAmount", count),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if token.is_empty() || token.contains(',') || self.svar(count)? != "Remembered$Amount" {
            return None;
        }
        self.ordinary_token(token);
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::PutInto {
                    what: ObjRef::Noted,
                    to: CardDest::Graveyard,
                    shuffle: false,
                    controller: None,
                    counters: Vec::new(),
                    transformed: false,
                    entering: Vec::new(),
                    below: 0,
                })),
                Effect::CreateToken {
                    who: PlayerRef::You,
                    token: token.to_string(),
                    count: Amount::Noted(Vec::new()),
                },
            ]),
        }))
    }

    /// CR 608.2h, 707.2. A delayed copy can count the same kind of
    /// counter the departing permanent had to set the entry amount.
    fn departure_copy(&mut self, r: &Record) -> Option<Body> {
        let mut fields = vec![
            ("DB", "CopyPermanent"),
            ("Defined", "DelayTriggerRememberedLKI"),
        ];
        let half_counters = match (r.get("WithCountersType"), r.get("WithCountersAmount")) {
            (None, None) => None,
            (Some(kind), Some(n))
                if self.svar(n)
                    == Some(format!("TriggerRemembered$CardCounters.{kind}/HalfDown").as_str()) =>
            {
                fields.extend([("WithCountersType", kind), ("WithCountersAmount", n)]);
                Some(self.counter_kind(Some(kind))?)
            }
            _ => return None,
        };
        require_fields(r, &fields)?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::CopyPermanent {
                what: CopyWhat::DelayedDeparture { half_counters },
                count: Amount::Fixed(1),
                tapped: false,
                attacking: false,
                except: Vec::new(),
                gains: Vec::new(),
            },
        }))
    }

    /// CR 603.7c. When the remembered permanent is the trigger source,
    /// its original object ID already crosses the delay, even if it left.
    fn delayed_source_counters(&mut self, r: &Record) -> Option<Body> {
        let kind = r.get("CounterType")?;
        let count = r.get("CounterNum")?;
        require_fields(
            r,
            &[
                ("DB", "PutCounter"),
                ("Defined", "DelayTriggerRememberedLKI"),
                ("CounterType", kind),
                ("CounterNum", count),
            ],
        )?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PutCounters {
                what: ObjRef::This,
                kind: self.counter_kind(Some(kind))?,
                count: Amount::Fixed(positive_keyword_number(count)?),
            },
        }))
    }

    /// What a delayed (or reflexive) triggered ability remembers and does.
    pub(super) fn delayed_tail(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        when: Trigger,
        window: DelayWindow,
    ) -> Option<Effect> {
        let reflexive = matches!(
            window,
            DelayWindow::Reflexive
                | DelayWindow::ReflexiveSearch
                | DelayWindow::PaidX(_)
                | DelayWindow::ReflexiveTokens { .. }
        );
        // What it remembers, fixed as it is created (CR 603.7c).
        let mut player = None;
        let mut amount =
            if window == DelayWindow::Reflexive && rd.rec.get("RememberSVarAmount").is_some() {
                Some(Amount::Outcome(card_model::Outcome::Roll))
            } else {
                None
            };
        if rd.get("RememberNumber").is_some() {
            match chain.countered {
                // "That spell's mana value": as it last was on the stack (CR 608.2h).
                Some((slot, _, true)) => {
                    amount = Some(Amount::OfTarget {
                        slot,
                        what: Measure::ManaValue,
                    });
                }
                _ => {
                    self.block("DelayedTrigger:RememberNumber of something else");
                    return None;
                }
            }
        }
        // The objects it is about (CR 603.7c), and the zone they are in: in the delayed
        // ability they are "those cards".
        let mut objects: Option<(ObjRef, &'static str)> = None;
        // They are one object ("it"), as far as the text goes.
        let mut one = false;
        let mut event_subject = false;
        match rd.get("RememberObjects") {
            None => {}
            // CR 603.7, 603.10a. Distinguish a copy of a departed
            // subject from an instruction on the original source.
            Some("TriggeredCardLKICopy")
                if self.in_trigger
                    && !self.in_effect
                    && !self.in_delayed
                    && (self.trig.died
                        || self.trig.sacrificed
                        || (self.trig.it_is_this
                            && matches!(
                                self.trig.named("TriggeredCardLKICopy"),
                                Some(Named::This)
                            )))
                    && chain.targets.is_empty()
                    && chain.effects.is_empty()
                    && amount.is_none()
                    && window == DelayWindow::Next
                    && matches!(
                        when,
                        Trigger::BeginningOf {
                            step: TriggerStep::EndStep,
                            whose: Who::Any
                        }
                    ) =>
            {
                event_subject = true;
            }
            Some("ChosenPlayer") if when == Trigger::ChosenOpponentEndStep => {}
            Some("TargetedOwner & RememberedLKI")
                if when == Trigger::ExiledCardOwnerEndStep
                    && self.memory
                    && !self.in_effect
                    && chain.targets.len() == 1
                    && chain.noted_at == Some("Exile")
                    && chain.target_moved == Some((0, "Exile")) =>
            {
                player = Some(PlayerRef::OwnerOf(0));
                objects = Some((ObjRef::Noted, "Exile"));
                one = true;
            }
            // D-1741. A single face-up card supplies both the event and its
            // mana value. Save the latter now, before the permission can
            // be used in response to the reflexive ability (CR 608.2h).
            Some("RememberedCard")
                if window == DelayWindow::Reflexive
                    && self.memory
                    && !self.in_effect
                    && !self.in_delayed
                    && chain.noted_at == Some("Exile")
                    && amount.is_none()
                    && rd.rec.get("ConditionDefined") == Some("Remembered")
                    && rd.rec.get("ConditionPresent") == Some("Card")
                    && rd.rec.get("ConditionCompare").is_none()
                    && matches!(chain.effects.as_slice(),
                        [.., Effect::Note(top)] |
                        [.., Effect::Note(top), Effect::Lasting { about: Some(ObjRef::Noted), .. }]
                        if matches!(top.as_ref(), Effect::ExileTop {who: PlayerRef::You, count: Amount::Fixed(1)}))
                    && self.svar("X") == Some("TriggerRemembered$CardManaCost")
                    && rd
                        .rec
                        .get("Execute")
                        .and_then(|exec| self.sub(exec))
                        .is_some_and(|r| {
                            r.head() == Some(("DB", "Pump"))
                                && r.get("NumAtt") == Some("+X")
                                && r.get("SubAbility").is_none()
                        }) =>
            {
                amount = Some(Amount::NotedTotal(Measure::ManaValue));
                objects = Some((ObjRef::Noted, "Exile"));
                one = true;
            }
            // D-2352. Test for one public nonland independently of its
            // mana value. A zero-value nonland still creates the trigger.
            Some("Remembered")
                if window == DelayWindow::Reflexive
                    && self.memory
                    && !self.in_effect
                    && !self.in_delayed
                    && amount.is_none()
                    && player.is_none()
                    && chain.noted_at == Some("Graveyard")
                    && rd.rec.get("ConditionDefined") == Some("Remembered")
                    && rd.rec.get("ConditionPresent") == Some("Card.nonLand")
                    && rd.rec.get("ConditionCompare") == Some("EQ1")
                    && matches!(chain.effects.as_slice(),
                        [Effect::Draw{who:PlayerRef::You,amount:Amount::Fixed(1)}, Effect::Note(discard)]
                        if matches!(discard.as_ref(), Effect::DiscardUpTo{limit:Some(1)}))
                    && self.svar("X") == Some("TriggerRemembered$CardManaCost")
                    && rd
                        .rec
                        .get("Execute")
                        .and_then(|name| self.sub(name))
                        .is_some_and(|r| {
                            require_fields(
                                r,
                                &[
                                    ("DB", "DealDamage"),
                                    ("NumDmg", "X"),
                                    ("ValidTgts", "Creature,Planeswalker"),
                                ],
                            )
                            .is_some()
                        }) =>
            {
                amount = Some(Amount::NotedTotal(Measure::ManaValue));
            }
            // CR 603.12, 701.9c. The condition counts the actual
            // discard, including one redirected to a hidden zone.
            // Only its value is needed on the reflexive trigger.
            Some("Remembered")
                if window == DelayWindow::Reflexive
                    && self.memory
                    && !self.in_effect
                    && !self.in_delayed
                    && amount.is_none()
                    && player.is_none()
                    && chain.noted_at == Some("Graveyard")
                    && rd.rec.get("ConditionDefined") == Some("Remembered")
                    && rd.rec.get("ConditionPresent") == Some("Card")
                    && matches!(rd.rec.get("ConditionCompare"),None | Some("GE1"))
                    // D-1850. A loot or rummage can each supply one
                    // discard. The draw itself does not mark any cards.
                    && matches!(chain.effects.as_slice(),
                        [Effect::Note(discard), Effect::Draw{who:PlayerRef::You,amount:Amount::Fixed(1..)}]
                        | [Effect::Draw{who:PlayerRef::You,amount:Amount::Fixed(1..)}, Effect::Note(discard)]
                        if matches!(discard.as_ref(), Effect::Discard{
                            who: PlayerRef::You, amount: Amount::Fixed(1), by:Picker::Owner,
                            shown:HandShown::No,cards,unless
                        } if cards.is_empty() && unless.is_empty()))
                    && self.svar("X") == Some("TriggerRemembered$CardManaCost")
                    && rd
                        .rec
                        .get("Execute")
                        .and_then(|name| self.sub(name))
                        .is_some_and(|r| {
                            require_fields(
                                r,
                                &[
                                    ("DB", "DamageAll"),
                                    ("ValidPlayers", "Player.Opponent"),
                                    ("NumDmg", "X"),
                                ],
                            )
                            .is_some() || require_fields(r,&[
                                ("DB","Mill"),("NumCards","X"),("ValidTgts","Player")
                            ]).is_some()
                        }) =>
            {
                amount = Some(Amount::NotedTotal(Measure::ManaValue));
            }
            // What this chain has just moved or made (D-069).
            Some("Remembered" | "RememberedLKI") if self.memory && !self.in_effect => {
                one = notes_one(chain);
                match chain.noted_at {
                    Some(at) => objects = Some((ObjRef::Noted, at)),
                    None => {
                        self.block("remember:read before anything is remembered");
                        return None;
                    }
                }
            }
            // D-1597. The shortened spelling in a host's death
            // trigger refers to the card that host became, not the
            // attachment or any new object it becomes after that.
            Some(name @ ("TriggeredNewCardLKICopy" | "TriggeredCard"))
                if self.in_trigger && self.trig.died =>
            {
                if name == "TriggeredCard"
                    && (!self.trig.host_left
                        || self.in_delayed
                        || self.in_effect
                        || window != DelayWindow::Next
                        || !matches!(
                            when,
                            Trigger::BeginningOf {
                                step: TriggerStep::EndStep,
                                whose: Who::Any
                            }
                        )
                        || require_fields(
                            self.sub(rd.rec.get("Execute")?)?,
                            &[
                                ("DB", "ChangeZone"),
                                ("Origin", "Graveyard"),
                                ("Destination", "Battlefield"),
                                ("Defined", "DelayTriggerRememberedLKI"),
                            ],
                        )
                        .is_none())
                {
                    self.block("DelayedTrigger:expected the return of a host that died");
                    return None;
                }
                objects = Some((ObjRef::TriggeringCard, "Graveyard"));
                one = true;
            }
            // The permanent the event is about — "that creature" that blocked or became
            // blocked, as it was then (Forge's `…LKICopy`); the delayed ability affects it
            // only while it is still that permanent (CR 603.7c).
            Some(name)
                if self.in_trigger
                    && !self.trig.died
                    && matches!(
                        name,
                        "TriggeredAttackerLKICopy"
                            | "TriggeredBlockerLKICopy"
                            | "TriggeredTargetLKICopy"
                    )
                    && self.trig.named(name).is_some() =>
            {
                let r = match self.trig.named(name) {
                    Some(Named::This) => ObjRef::This,
                    _ => ObjRef::Triggering,
                };
                objects = Some((r, "Battlefield"));
                one = true;
            }
            // D-2622. The death event supplies the new graveyard
            // object for any instruction moving the card.
            Some("Self")
                if matches!(when, Trigger::Dies(ObjFilter::Remembered))
                    && window == DelayWindow::ThisTurn =>
            {
                objects = Some((ObjRef::This, "Battlefield"));
                one = true;
            }
            // The chain's one target, which no link moved ("destroy it at the beginning of
            // the next end step"): affected while it is still that object (CR 603.7c).
            Some("Targeted" | "ParentTarget")
                if chain.targets.len() == 1 && chain.target_moved.is_none() =>
            {
                chain.refers_to_targets.set(true);
                let at = match chain.targets[0] {
                    TargetFilter::CardInGraveyard { .. } => "Graveyard",
                    TargetFilter::Spell | TargetFilter::SpellMatching(_) => {
                        self.block("DelayedTrigger:remembers a spell");
                        return None;
                    }
                    _ if chain.targets[0].allows_players() => {
                        self.block("DelayedTrigger:remembers a target that may be a player");
                        return None;
                    }
                    _ => "Battlefield",
                };
                objects = Some((ObjRef::Target(0), at));
                one = true;
            }
            // "Its controller": of the countered spell's target.
            Some("RememberedController") => match chain.countered {
                Some((slot, true, _)) => player = Some(PlayerRef::ControllerOf(slot)),
                _ => {
                    self.block("DelayedTrigger:remembers the controller of something else");
                    return None;
                }
            },
            Some(other) => {
                // Remembered cards of a chain that doesn't keep them to itself (D-069:
                // they would outlive it), or of an effect object, are named as such.
                let why = match other {
                    "Remembered" | "RememberedLKI" if self.in_effect => " (in an effect)",
                    "Remembered" | "RememberedLKI" => " (not noted by this chain)",
                    "Targeted" | "ParentTarget" if chain.target_moved.is_some() => {
                        " (a target the chain moved)"
                    }
                    "Targeted" | "ParentTarget" => " (not the chain's one target)",
                    _ => "",
                };
                self.block(format!("DelayedTrigger:remembers {}{why}", shape(other)));
                return None;
            }
        }
        // The delayed ability: compiled as a trigger with that event, whose "that
        // player" / "that much" are what it remembers.
        let exec = rd.get("Execute").unwrap_or("");
        let saved = (
            self.in_trigger,
            self.optional_trigger,
            std::mem::take(&mut self.trig),
            self.memory,
        );
        self.in_trigger = true;
        self.optional_trigger = false;
        self.memory = false;
        // Its objects are "those cards" from the start (CR 603.7c).
        self.delayed_noted = objects.map(|(_, at)| at);
        let was_delayed = std::mem::replace(&mut self.in_delayed, objects.is_some());
        let mut trig = if reflexive && saved.0 {
            // (Its event is that of the triggered ability making it: "that creature" stays
            // what it is there. A spell's or an activated ability's has none.)
            saved.2
        } else {
            TrigCtx::of(&when)
        };
        if player.is_some() {
            trig.players = &["DelayTriggerRemembered"];
            trig.player_is_you = false;
        }
        if matches!(amount, Some(Amount::NotedTotal(Measure::ManaValue))) {
            trig.amount = Some("TriggerRemembered$CardManaCost");
        } else if amount.is_some() {
            trig.amount = Some("Count$TriggerRememberAmount");
        }
        if matches!(window, DelayWindow::PaidX(_)) {
            // D-1395. A validated ChooseNumber payment instead
            // references the remembered value of that same X.
            trig.amount = Some(if rd.rec.get("RememberSVarAmount").is_some() {
                "Count$TriggerRememberAmount"
            } else {
                "Count$xPaid"
            });
        }
        // D-1502. The copy count is the X of the spell creating
        // the delayed ability. It is independent of the next cast.
        if trig.instant_or_sorcery
            && window == DelayWindow::ThisTurn
            && !saved.0
            && self.in_spell
            && !self.permanent()
            && self.has_x_cost
            && !self.in_effect
            && self.granting == 0
            && amount.is_none()
            && objects.is_none()
            && player.is_none()
            && let Some(r) = self.sub(exec)
            && r.head() == Some(("DB", "CopySpellAbility"))
            && r.get("Defined") == Some("TriggeredSpellAbility")
            && r.get("Amount") == Some("X")
            && self.svar("X") == Some("Count$xPaid")
        {
            amount = Some(Amount::X);
            trig.amount = Some("Count$xPaid");
        }
        self.trig = trig;
        let body = match self.sub(exec) {
            Some(r) if event_subject => {
                let body = if saved.2.died || saved.2.sacrificed {
                    self.departure_copy(r)
                } else {
                    self.delayed_source_counters(r)
                };
                if body.is_none() {
                    self.block(
                        "DelayedTrigger:unsupported instruction on one remembered permanent",
                    );
                }
                body
            }
            // CR 118.12a. This price is computed from the actual
            // tokens when the delayed ability resolves.
            Some(r)
                if window == DelayWindow::Next
                    && matches!(
                        when,
                        Trigger::BeginningOf {
                            step: TriggerStep::EndStep,
                            whose: Who::Any
                        }
                    )
                    && objects == Some((ObjRef::Noted, "Battlefield"))
                    && one
                    && player.is_none()
                    && amount.is_none()
                    && saved.0
                    && saved.2.it_is_this
                    && saved.2.it.contains(&"TriggeredAttacker")
                    && crate::validation::links::energy_after_copy(&chain.effects)
                    && require_fields(
                        r,
                        &[
                            ("DB", "SacrificeAll"),
                            ("Defined", "DelayTriggerRememberedLKI"),
                            ("Controller", "You"),
                            ("UnlessCost", "PayEnergy<X>"),
                            ("UnlessPayer", "You"),
                        ],
                    )
                    .is_some()
                    && self.svar("X") == Some("TriggerRemembered$CardManaCost") =>
            {
                Some(Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::SacrificeUnlessEnergy,
                }))
            }
            // CR 603.12. The parent has no targets. The reflexive
            // ability remembers precisely the objects just exiled.
            Some(r)
                if window == DelayWindow::Reflexive
                    && objects == Some((ObjRef::Noted, "Exile"))
                    && player.is_none()
                    && amount.is_none()
                    && !one
                    && !saved.0
                    && self.in_spell
                    && matches!(chain.effects.as_slice(),[Effect::Note(moved)] if
                    matches!(moved.as_ref(),Effect::MoveAll{from:CardZone::Graveyard,to:CardDest::Exile,..}))
                    && require_fields(
                        r,
                        &[
                            ("DB", "CopyPermanent"),
                            ("ValidTgts", "Creature.IsTriggerRemembered"),
                            ("TgtZone", "Exile"),
                            ("TargetMin", "0"),
                            ("TargetMax", "1"),
                            ("AddTypes", "Artifact"),
                            ("RemoveCardTypes", "True"),
                        ],
                    )
                    .is_some() =>
            {
                Some(Body::Effect(Mode {
                    targets: vec![TargetFilter::CreatureExiledThisWay],
                    groups: vec![TargetGroup {
                        first: 0,
                        count: 1,
                        min: 0,
                        one_graveyard: false,
                        division: None,
                        variable: None,
                        pair: None,
                    }],
                    effect: Effect::CopyPermanent {
                        what: CopyWhat::Obj(ObjRef::Target(0)),
                        count: Amount::Fixed(1),
                        except: vec![CopyExcept::ArtifactOnly],
                        gains: Vec::new(),
                        tapped: false,
                        attacking: false,
                    },
                }))
            }
            Some(r)
                if !self.in_effect
                    && objects == Some((ObjRef::Noted, "Exile"))
                    && player.is_none()
                    && amount.is_none()
                    && window == DelayWindow::Next
                    && matches!(
                        when,
                        Trigger::BeginningOf {
                            step: TriggerStep::BeginCombat,
                            whose: Who::Any
                        }
                    )
                    && !one
                    && r.head() == Some(("DB", "ChangeZoneAll"))
                    && r.get("ChangeType") == Some("Card.IsTriggerRemembered") =>
            {
                let result = self.delayed_return_with_haste(r);
                if result.is_none() {
                    self.block("DelayedTrigger:expected haste on the returning permanents");
                }
                result
            }
            Some(r) if when == Trigger::EndStepIfStillExiled => {
                let result = (objects == Some((ObjRef::Noted, "Exile"))
                    && player.is_none()
                    && amount.is_none()
                    && window == DelayWindow::Next)
                    .then(|| self.delayed_exile_tokens(r))
                    .flatten();
                if result.is_none() {
                    self.block(
                        "DelayedTrigger:expected tokens for the cards put into the graveyard",
                    );
                }
                result
            }
            Some(r)
                if !self.in_effect
                    && objects == Some((ObjRef::Noted, "Exile"))
                    && player.is_none()
                    && amount.is_none()
                    && window == DelayWindow::Next
                    && matches!(
                        when,
                        Trigger::BeginningOf {
                            step: TriggerStep::EndStep,
                            whose: Who::Any
                        }
                    )
                    && r.head() == Some(("DB", "Effect"))
                    && r.get("ReplacementEffects").is_some() =>
            {
                let result = if one {
                    self.delayed_return_with_type(r)
                } else {
                    self.delayed_return_with_types(r)
                };
                if result.is_none() {
                    self.block("Effect:expected conditional counters on returning cards");
                }
                result
            }
            Some(r)
                if !self.in_effect
                    && saved.2.died_self
                    && objects == Some((ObjRef::TriggeringCard, "Graveyard"))
                    && player.is_none()
                    && amount.is_none()
                    && window == DelayWindow::Next
                    && matches!(
                        when,
                        Trigger::BeginningOf {
                            step: TriggerStep::EndStep,
                            whose: Who::Any
                        }
                    )
                    && r.get("WithCountersAmount")
                        .and_then(|n| self.face.svars.get(n))
                        .is_some_and(|v| v.starts_with("Spawner>")) =>
            {
                match self.delayed_counter_return(r) {
                    Some((body, n)) => {
                        amount = Some(n);
                        Some(body)
                    }
                    None => {
                        self.block("ChangeZone:unsupported delayed counter return");
                        None
                    }
                }
            }
            Some(r)
                if objects == Some((ObjRef::Noted, "Exile"))
                    && player.is_none()
                    && amount.is_none()
                    && window == DelayWindow::Next
                    && matches!(
                        when,
                        Trigger::BeginningOf {
                            step: TriggerStep::EndStep,
                            whose: Who::You
                        }
                    )
                    && r.head() == Some(("DB", "DamageAll"))
                    && r.get("NumDmg")
                        .and_then(|n| self.face.svars.get(n))
                        .is_some_and(|v| {
                            v.starts_with("Count$ValidExile Card.IsTriggerRemembered")
                        }) =>
            {
                let result = self.delayed_exile_damage(r);
                if result.is_none() {
                    self.block("DamageAll:expected delayed damage for each card still in exile");
                }
                result
            }
            // CR 400.7f. A delayed return with no host specified
            // follows the Aura's own graveyard identity. The entering
            // controller will choose what to enchant (CR 303.4f).
            Some(r)
                if !self.in_effect
                    && !saved.1
                    && saved.2.host_left
                    && saved.2.died
                    && self.enchant.is_some()
                    && objects.is_none()
                    && player.is_none()
                    && amount.is_none()
                    && window == DelayWindow::Next
                    && matches!(
                        when,
                        Trigger::BeginningOf {
                            step: TriggerStep::EndStep,
                            whose: Who::Any
                        }
                    )
                    && require_fields(
                        r,
                        &[
                            ("DB", "ChangeZone"),
                            ("Defined", "Self"),
                            ("Origin", "Graveyard"),
                            ("Destination", "Battlefield"),
                            ("GainControl", "True"),
                        ],
                    )
                    .is_some() =>
            {
                self.trig.host_left = true;
                self.body(r, true, "DB")
            }
            // D-826. These objects belong to the delayed
            // trigger. A command-zone source does not need
            // to carry any memory of its own.
            Some(r)
                if self.in_effect
                    && objects == Some((ObjRef::TriggeringCard, "Graveyard"))
                    && player.is_none()
                    && amount.is_none()
                    && window == DelayWindow::Next
                    && matches!(
                        when,
                        Trigger::BeginningOf {
                            step: TriggerStep::EndStep,
                            whose: Who::Any
                        }
                    )
                    && {
                        let mut fields = vec![
                            ("DB", "ChangeZone"),
                            ("Defined", "DelayTriggerRememberedLKI"),
                            ("Origin", "Graveyard"),
                            ("Destination", "Battlefield"),
                        ];
                        // D-1245. The delayed trigger's controller
                        // may be different from the card's owner.
                        if r.get("GainControl").is_some() {
                            fields.push(("GainControl", "True"));
                        }
                        require_fields(r, &fields).is_some()
                    } =>
            {
                let outer = std::mem::take(&mut self.in_effect);
                let body = self.body(r, true, "DB");
                self.in_effect = outer;
                body
            }
            // CR 118.3c and 118.12. Forge uses UnlessCost even
            // for the compulsory cost in "pay … If you don't, …".
            // Disambiguate from the exact trigger description.
            Some(r) if r.head() == Some(("DB", "LosesGame")) && r.get("UnlessCost").is_some() => {
                let cost = r
                    .get("UnlessCost")
                    .and_then(|t| mana_cost(t).ok().flatten());
                let mandatory = |m: &ManaCost| {
                    let description = format!(
                        "At the beginning of your next upkeep, pay {}. If you don't, you lose the game.",
                        m.to_text()
                    );
                    !m.has_x()
                        && !m.has_phyrexian()
                        && r.params.len() == 4
                        && r.get("Defined") == Some("You")
                        && r.get("UnlessPayer") == Some("You")
                        && matches!(
                            when,
                            Trigger::BeginningOf {
                                step: TriggerStep::Upkeep,
                                whose: Who::You
                            }
                        )
                        && window == DelayWindow::Next
                        && rd.rec.get("TriggerDescription") == Some(description.as_str())
                };
                if let Some(mana) = cost.filter(mandatory) {
                    Some(Body::Effect(Mode {
                        targets: Vec::new(),
                        groups: Vec::new(),
                        effect: Effect::PayOrLose(mana),
                    }))
                } else {
                    self.block("LosesGame:delayed payment");
                    None
                }
            }
            Some(r) => self.body(r, true, "DB"),
            None => {
                self.block(if reflexive {
                    "ImmediateTrigger:no Execute"
                } else {
                    "DelayedTrigger:no Execute"
                });
                None
            }
        };
        (
            self.in_trigger,
            self.optional_trigger,
            self.trig,
            self.memory,
        ) = saved;
        self.delayed_noted = None;
        self.in_delayed = was_delayed;
        let index = self.granted.len() as u16;
        self.granted.push(AbilityDef::Triggered {
            when,
            intervening_if: None,
            body: body?,
            once_each_turn: false,
        });
        let delayed = Effect::DelayedTrigger {
            ability: index,
            window,
            player,
            amount,
            objects: objects.map(|(r, _)| r),
            one: objects.is_some() && one,
            every_time: false,
        };
        // Forge's CounterEffect remembers the mana value before it tries to counter
        // ("should remember even that spell cannot be countered"): the delayed trigger is
        // made whether or not the spell was countered, with its mana value as it last was
        // on the stack (`OfTarget`, X included). A target illegal on resolution makes the
        // whole spell do nothing (CR 608.2b).
        Some(delayed)
    }
}
