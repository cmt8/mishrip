//! Translate instructions that return specific objects or groups,
//! including temporary exile and phasing.

use super::{
    Chain, Rd, Record, Tx, card_type, positive_keyword_number, require_fields, spell_cast_test,
};
use card_model::{
    AbilityDef, Amount, Body, CardDest, CardType, CardZone, Condition, CounterKind, Effect,
    HandShown, Mode, ObjRef, Picker, PlayerRef, Selector, TargetFilter, TargetGroup, Trigger,
    TriggerStep, Who,
};

impl<'a> Tx<'a> {
    /// CR 611.2b. Match all restrictions and the same entry counter.
    pub(super) fn return_with_goad(&mut self, first: &'a Record) -> Option<Mode> {
        let name = first.get("WithCountersType")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("RememberChanged", "True"),
                ("ValidTgts", "Creature.OppOwn"),
                ("SubAbility", next),
                ("WithCountersType", name),
            ],
        )?;
        let effect = self.sub(next)?;
        let abilities = effect.get("StaticAbilities")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Remembered"),
                ("StaticAbilities", abilities),
                ("ForgetOnMoved", "Battlefield"),
                ("ForgetCounter", name),
                ("Duration", "Permanent"),
            ],
        )?;
        let parts = abilities.split(',').collect::<Vec<_>>();
        let [goad, blocking, attack] = parts.as_slice() else {
            return None;
        };
        require_fields(
            self.sub(goad)?,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Creature.IsRemembered"),
                ("Goad", "True"),
            ],
        )?;
        require_fields(
            self.sub(blocking)?,
            &[
                ("Mode", "CantBlockBy"),
                ("ValidAttacker", "Creature.YouCtrl"),
                ("ValidBlocker", "Creature.IsRemembered"),
                ("Secondary", "True"),
            ],
        )?;
        require_fields(
            self.sub(attack)?,
            &[
                ("Mode", "CantAttack"),
                ("ValidCard", "Card.IsRemembered"),
                ("Target", "You,Permanent.YouCtrl"),
                ("Secondary", "True"),
            ],
        )?;
        let kind = self.counter_kind(Some(name))?;
        let rules = self
            .give(card_model::counter_goad_rules().into())
            .try_into()
            .ok()?;
        Some(Mode::return_with_goad(kind, rules))
    }

    /// D-1831. The subsequent trigger belongs to the returned
    /// creature and looks at its controller, independently of the
    /// attacker that originally returned it.
    pub(super) fn returning_attacker(&mut self, first: &'a Record) -> Option<Mode> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.trig.it_is_this
            || !self.trig.it.contains(&"TriggeredAttacker")
        {
            return None;
        }
        let animate = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("ValidTgts", "Creature.YouOwn"),
                ("Tapped", "True"),
                ("Attacking", "True"),
                ("RememberChanged", "True"),
                ("SubAbility", animate),
            ],
        )?;
        let grant = self.sub(animate)?;
        let name = grant.get("Triggers")?;
        let clear = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Animate"),
                ("Defined", "Remembered"),
                ("Duration", "Permanent"),
                ("Triggers", name),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let trigger = self.sub(name)?;
        let filter = trigger.get("IsPresent")?;
        let action = trigger.get("Execute")?;
        require_fields(
            trigger,
            &[
                ("Mode", "Always"),
                ("TriggerZones", "Battlefield"),
                ("IsPresent", filter),
                ("PresentCompare", "EQ0"),
                ("Execute", action),
            ],
        )?;
        require_fields(
            self.sub(action)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Self"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
            ],
        )?;
        let what = self.selector(filter)?;
        if what.controller != Who::You || what.chosen.is_some() || !what.asks_only_characteristics()
        {
            return None;
        }
        let index = self.granted.len() as u16;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::ControlsNone(what),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Exile { what: ObjRef::This },
            }),
        });
        Some(Mode::return_attacking_with(index))
    }

    /// CR 611.2e. One X sets both the number of targets and the
    /// ceiling on each card, independent of the animation condition.
    pub(super) fn animated_return(&mut self, first: &'a Record) -> Option<Mode> {
        let valid = first.get("ValidTgts")?;
        let animation = first.get("StaticEffect")?;
        let check = first.get("StaticEffectSVarCompare")?;
        let at_x = check
            .strip_prefix("GE")?
            .parse::<u32>()
            .ok()
            .filter(|&n| n > 0)?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("ValidTgts", valid),
                ("TargetMin", "0"),
                ("TargetMax", "X"),
                ("StaticEffect", animation),
                ("StaticEffectCheckSVar", "X"),
                ("StaticEffectSVarCompare", check),
            ],
        )?;
        if !self.has_x_cost || self.svar("X")? != "Count$xPaid" {
            return None;
        }
        let rule = self.sub(animation)?;
        let p = rule.get("SetPower")?;
        let t = rule.get("SetToughness")?;
        require_fields(
            rule,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.IsRemembered"),
                ("AddType", "Creature"),
                ("SetPower", p),
                ("SetToughness", t),
            ],
        )?;
        let branches = valid
            .split(',')
            .map(|text| {
                let (kind, props) = text.trim().split_once('.')?;
                match (kind, props) {
                    (
                        "Artifact" | "Creature" | "Land" | "Planeswalker",
                        "cmcLEX+YouOwn" | "YouOwn+cmcLEX",
                    ) => Some(kind),
                    ("Enchantment", "cmcLEX+YouOwn+nonAura" | "nonAura+YouOwn+cmcLEX") => {
                        Some("Enchantment.nonAura")
                    }
                    _ => None,
                }
            })
            .collect::<Option<Vec<_>>>()?;
        let mut cards = self.graveyard_target_selector(&branches.join(","))?;
        cards.mana_value_at_most = Some(Box::new(Amount::X));
        Some(Mode {
            targets: vec![TargetFilter::CardInGraveyard {
                cards,
                whose: Who::You,
            }],
            groups: vec![TargetGroup {
                first: 0,
                min: 0,
                count: 1,
                pair: None,
                one_graveyard: false,
                division: None,
                variable: Some(card_model::VariableTargets::UpToX),
            }],
            effect: Effect::ReturnAnimated {
                at_x,
                power: p.parse().ok()?,
                toughness: t.parse().ok()?,
            },
        })
    }

    /// D-1705. A second permanent defines the duration of this
    /// exile. Require the static return and both cleanup records.
    pub(super) fn exile_until_target_leaves(
        &mut self,
        first: &'a Record,
        effect: &'a Record,
    ) -> Option<Mode> {
        let mut fields = vec![
            ("AB", "ChangeZone"),
            ("Cost", first.get("Cost")?),
            ("ValidTgts", first.get("ValidTgts")?),
            ("Origin", "Battlefield"),
            ("Destination", "Exile"),
            ("RememberChanged", "True"),
            ("SubAbility", first.get("SubAbility")?),
        ];
        if first.get("Planeswalker").is_some() {
            fields.push(("Planeswalker", "True"));
        }
        require_fields(first, &fields)?;
        let change = effect.get("Triggers")?;
        let clear = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("ValidTgts", effect.get("ValidTgts")?),
                ("Triggers", change),
                ("RememberObjects", "Remembered"),
                ("ImprintCards", "ThisTargetedCard"),
                ("Duration", "Permanent"),
                ("ForgetOnMoved", "Exile"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let when = self.sub(change)?;
        let bring = when.get("Execute")?;
        require_fields(
            when,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("ValidCard", "Card.IsImprinted"),
                ("Execute", bring),
                ("TriggerZones", "Command"),
                ("TriggerController", "TriggeredCardController"),
                ("Static", "True"),
            ],
        )?;
        let back = self.sub(bring)?;
        let cleanup = back.get("SubAbility")?;
        require_fields(
            back,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("Defined", "Remembered"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
                ("Defined", "Self"),
            ],
        )?;
        let mut chain = Chain::default();
        self.target(&Rd::new(first, "ChangeZone"), &mut chain, false)?;
        self.target(&Rd::new(effect, "Effect"), &mut chain, false)?;
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::ExileUntilTargetLeaves,
        })
    }

    /// D-969. CR 610.3b. The command-zone effect encodes an
    /// immediate return, not a trigger that uses the stack.
    pub(super) fn exile_until_monarch(
        &mut self,
        first: &'a Record,
        effect: &'a Record,
    ) -> Option<Mode> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("ValidTgts", "Creature.OppCtrl"),
                ("SubAbility", first.get("SubAbility")?),
            ],
        )?;
        let change = effect.get("Triggers")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("Triggers", change),
                ("RememberObjects", "You & Targeted"),
                ("Duration", "Permanent"),
                ("EffectOwner", "TargetedOwner"),
                ("ForgetOnMoved", "Exile"),
            ],
        )?;
        let when = self.sub(change)?;
        let bring = when.get("Execute")?;
        require_fields(
            when,
            &[
                ("Mode", "BecomeMonarch"),
                ("ValidPlayer", "Player.OpponentOf Remembered"),
                ("Execute", bring),
                ("TriggerZones", "Command"),
                ("Static", "True"),
            ],
        )?;
        let back = self.sub(bring)?;
        let cleanup = back.get("SubAbility")?;
        require_fields(
            back,
            &[
                ("DB", "ChangeZoneAll"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Card.IsRemembered"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
                ("Defined", "Self"),
            ],
        )?;
        let mut chain = Chain::default();
        self.target(&Rd::new(first, "ChangeZone"), &mut chain, false)?;
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::ExileUntilOpponentMonarch,
        })
    }

    /// CR 610.4. Forge models the phase-in as a command-zone effect.
    /// Consume it only with its exact departure, return and cleanup.
    pub(super) fn phase_until_source(&mut self, first: &'a Record) -> Option<Mode> {
        let entry = Rd::new(first, first.head()?.1);
        let untap = first.head() != Some(("DB", "Phases"));
        let phase = if untap {
            self.sub(entry.get("SubAbility")?)?
        } else {
            first
        };
        let fade = Rd::new(phase, "Phases");
        let effect = self.sub(fade.get("SubAbility")?)?;
        let listener = effect.get("Triggers")?;
        let mut fields = vec![
            ("DB", "Effect"),
            ("Triggers", listener),
            (
                "RememberObjects",
                if untap { "Remembered" } else { "Targeted" },
            ),
            ("ImprintCards", "Self"),
            ("ConditionPresent", "Card.Self"),
            ("Duration", "Permanent"),
            ("ForgetOnPhasedIn", "True"),
        ];
        let after = effect.get("SubAbility");
        if let Some(next) = after {
            fields.push(("SubAbility", next));
        }
        require_fields(effect, &fields)?;
        let leaves = self.sub(listener)?;
        let back = leaves.get("Execute")?;
        require_fields(
            leaves,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("ValidCard", "Card.IsImprinted"),
                ("Execute", back),
                ("TriggerZones", "Command"),
                ("TriggerController", "TriggeredCardController"),
                ("Static", "True"),
            ],
        )?;
        let back = self.sub(back)?;
        let clear = back.get("SubAbility")?;
        let tap_on_return = back.get("Tapped").is_some();
        let mut fields = vec![
            ("DB", "Phases"),
            ("Defined", "Remembered"),
            ("PhaseInOrOut", "True"),
            ("SubAbility", clear),
        ];
        if tap_on_return {
            fields.push(("Tapped", "True"));
        }
        require_fields(back, &fields)?;
        require_fields(
            self.sub(clear)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
                ("Defined", "Self"),
            ],
        )?;
        if fade.get("WontPhaseInNormal") != Some("True")
            || fade.get("ConditionPresent") != Some("Card.Self")
            || (untap && fade.get("RememberAffected") != Some("True"))
        {
            return None;
        }
        let mut chain = Chain::default();
        let effect = match first.head()? {
            ("DB", "UntapAll") if !tap_on_return => {
                let valid = entry.get("ValidCards")?;
                if fade.get("AllValid") != Some(valid) {
                    return None;
                }
                let put = self.sub(after?)?;
                let kind = put.get("CounterType")?;
                let n = put.get("CounterNum")?;
                let clear = put.get("SubAbility")?;
                require_fields(
                    put,
                    &[
                        ("DB", "PutCounter"),
                        ("CounterType", kind),
                        ("CounterNum", n),
                        ("SubAbility", clear),
                    ],
                )?;
                require_fields(
                    self.sub(clear)?,
                    &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                )?;
                if self.svar(n) != Some("Count$RememberedSize") {
                    return None;
                }
                Effect::UntapAndPhaseUntilSourceLeaves {
                    affected: Box::new(self.permanent_selector(valid)?),
                    counter: self.counter_kind(Some(kind))?,
                }
            }
            ("DB", "Phases") | ("AB", "Untap") if after.is_none() => {
                if untap {
                    entry.get("Cost");
                    if fade.get("Defined") != Some("Targeted") {
                        return None;
                    }
                }
                let slot = self.target(if untap { &entry } else { &fade }, &mut chain, false)?;
                if !matches!(
                    chain.targets.as_slice(),
                    [TargetFilter::Creature | TargetFilter::Permanent(_)]
                ) || !chain.groups.is_empty()
                {
                    return None;
                }
                let what = ObjRef::Target(slot);
                let out = Effect::PhaseUntilSourceLeaves {
                    what,
                    tap_on_return,
                };
                if untap {
                    Effect::Seq(vec![Effect::Untap { what }, out])
                } else {
                    out
                }
            }
            _ => return None,
        };
        if untap {
            entry.finish(&mut self.blockers);
        }
        fade.finish(&mut self.blockers);
        Some(Mode {
            targets: chain.targets,
            groups: Vec::new(),
            effect,
        })
    }

    /// D-2486. The target is the only possible exclusion from
    /// this turn's deaths. It need not actually be destroyed.
    pub(super) fn draw_for_other_death(&mut self, first: &'a Record) -> Option<Mode> {
        let draw = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Destroy"),
                ("ValidTgts", "Creature"),
                ("RememberDestroyed", "True"),
                ("SubAbility", draw),
            ],
        )?;
        let draw = self.sub(draw)?;
        let deaths = draw.get("ConditionCheckSVar")?;
        let clear = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("ConditionCheckSVar", deaths),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if self.svar(deaths)?
            != "Count$ThisTurnEntered_Graveyard_from_Battlefield_Creature.!IsRemembered"
        {
            return None;
        }
        Some(Mode {
            targets: vec![TargetFilter::Creature],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Destroy {
                    what: ObjRef::Target(0),
                },
                Effect::If {
                    test: Condition::CreatureDiedOtherThanTarget,
                    then: Box::new(Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1),
                    }),
                },
            ]),
        })
    }

    /// D-2367. The same X sizes the sweep, the loss and the test.
    /// A graveyard return is mandatory when the test succeeds.
    fn destroy_and_lose_life(&mut self, first: &'a Record, loss: &'a Record) -> Option<Mode> {
        let valid = first.get("ValidCards")?;
        let (stat, relation, x) = Self::stat_term(valid.strip_prefix("Creature.")?)?;
        if self.svar(x)? != "Count$xPaid" {
            return None;
        }
        require_fields(
            first,
            &[
                ("SP", "DestroyAll"),
                ("ValidCards", valid),
                ("RememberDestroyed", "True"),
                ("SubAbility", first.get("SubAbility")?),
            ],
        )?;
        let restore = loss.get("SubAbility")?;
        require_fields(
            loss,
            &[
                ("DB", "LoseLife"),
                ("Defined", "You"),
                ("LifeAmount", x),
                ("SubAbility", restore),
            ],
        )?;
        let back = self.sub(restore)?;
        let limit = back.get("ConditionSVarCompare")?;
        let n = limit.strip_prefix("GE")?.parse().ok()?;
        if n == 0 {
            return None;
        }
        let clean = back.get("SubAbility")?;
        require_fields(
            back,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Creature.!token+IsRemembered"),
                ("ChangeNum", "1"),
                ("Hidden", "True"),
                ("GainControl", "True"),
                ("Mandatory", "True"),
                ("ConditionCheckSVar", x),
                ("ConditionSVarCompare", limit),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let sweep = Effect::DestroyCreaturesByStat(Box::new(card_model::StatComparison {
            stat,
            relation,
            count: Amount::X,
        }));
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(sweep)),
                Effect::LoseLife {
                    who: PlayerRef::You,
                    amount: Amount::X,
                },
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::X,
                        cmp: card_model::Cmp::AtLeast,
                        n,
                    },
                    then: Box::new(Effect::ReturnDestroyedCreatures {
                        choose_one: true,
                        entering: Vec::new(),
                    }),
                },
            ]),
        })
    }

    /// D-1384. Follow creature cards actually put in graveyards by
    /// this destruction. A single target can still split into two.
    pub(super) fn return_destroyed(&mut self, first: &'a Record) -> Option<Mode> {
        let change = first.get("SubAbility")?;
        let back = self.sub(change)?;
        if back.head() == Some(("DB", "LoseLife")) {
            return self.destroy_and_lose_life(first, back);
        }
        let clean = back.get("SubAbility")?;
        let cleanup = self.sub(clean)?;
        let (targets, destroy, restore, end) = if first.head() == Some(("SP", "DestroyAll")) {
            let valid = first.get("ValidCards")?;
            require_fields(
                first,
                &[
                    ("SP", "DestroyAll"),
                    ("ValidCards", valid),
                    ("RememberDestroyed", "True"),
                    ("SubAbility", change),
                ],
            )?;
            let name = back.get("StaticEffect")?;
            require_fields(
                back,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", "Graveyard"),
                    ("Destination", "Battlefield"),
                    ("ChangeType", "Creature.!token+IsRemembered"),
                    ("ChangeNum", "1"),
                    ("Hidden", "True"),
                    ("GainControl", "True"),
                    ("StaticEffect", name),
                    ("SubAbility", clean),
                ],
            )?;
            let depart = cleanup.get("SubAbility")?;
            require_fields(
                cleanup,
                &[
                    ("DB", "Cleanup"),
                    ("ClearRemembered", "True"),
                    ("SubAbility", depart),
                ],
            )?;
            require_fields(
                self.sub(depart)?,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", "Stack"),
                    ("Destination", "Exile"),
                ],
            )?;
            (
                Vec::new(),
                Effect::DestroyAll(self.selector(valid)?),
                Effect::ReturnDestroyedCreatures {
                    choose_one: true,
                    entering: self.entry_effect(name)?,
                },
                Effect::ThisSpellTo {
                    to: CardDest::Exile,
                    shuffle: false,
                },
            )
        } else {
            require_fields(
                first,
                &[
                    ("SP", "Destroy"),
                    ("ValidTgts", "Creature"),
                    ("RememberDestroyed", "True"),
                    ("SubAbility", change),
                ],
            )?;
            require_fields(
                back,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", "Graveyard"),
                    ("Destination", "Battlefield"),
                    ("Defined", "Remembered"),
                    ("ConditionDefined", "Remembered"),
                    ("ConditionPresent", "Card.Creature"),
                    ("GainControl", "True"),
                    ("AtEOT", "YourSacrifice"),
                    ("SubAbility", clean),
                ],
            )?;
            require_fields(cleanup, &[("DB", "Cleanup"), ("ClearRemembered", "True")])?;
            (
                vec![TargetFilter::Creature],
                Effect::Destroy {
                    what: ObjRef::Target(0),
                },
                Effect::Note(Box::new(Effect::ReturnDestroyedCreatures {
                    choose_one: false,
                    entering: Vec::new(),
                })),
                self.delayed_ending(
                    "Sacrifice",
                    TriggerStep::EndStep,
                    Who::You,
                    ObjRef::Noted,
                    false,
                ),
            )
        };
        Some(Mode {
            targets,
            groups: Vec::new(),
            effect: Effect::Seq(vec![Effect::Note(Box::new(destroy)), restore, end]),
        })
    }

    /// CR 608.2c. Both branches refer to the one random selection.
    pub(super) fn recover_random_graveyard(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.oracle_says("at random") {
            return None;
        }
        let creature = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChooseCard"),
                ("ChoiceZone", "Graveyard"),
                ("AtRandom", "True"),
                ("Choices", "Card.YouOwn"),
                ("SubAbility", creature),
            ],
        )?;
        let creature = self.sub(creature)?;
        let other = creature.get("SubAbility")?;
        require_fields(
            creature,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("Defined", "ChosenCard"),
                ("ConditionDefined", "ChosenCard"),
                ("ConditionPresent", "Creature"),
                ("ConditionCompare", "GE1"),
                ("SubAbility", other),
            ],
        )?;
        require_fields(
            self.sub(other)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Hand"),
                ("Defined", "ChosenCard"),
                ("ConditionDefined", "ChosenCard"),
                ("ConditionPresent", "Creature"),
                ("ConditionCompare", "EQ0"),
            ],
        )?;
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::RecoverRandomGraveyard,
        })
    }

    /// D-1398. The attachment cards are targeted immediately.
    /// The host is the new object returned by the first instruction.
    pub(super) fn return_with_attachments(&mut self, first: &'a Record) -> Option<Mode> {
        let after = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("ValidTgts", "Creature.YouCtrl"),
                ("SubAbility", after),
            ],
        )?;
        let group = self.sub(after)?;
        let filter = group.get("ValidTgts")?;
        let count = group.get("TargetMax")?;
        if !matches!(
            filter,
            "Aura.YouCtrl,Equipment.YouCtrl" | "Equipment.YouCtrl,Aura.YouCtrl"
        ) {
            return None;
        }
        require_fields(
            group,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("ValidTgts", filter),
                ("AttachedTo", "ParentTarget"),
                ("TargetMin", "0"),
                ("TargetMax", count),
            ],
        )?;
        Mode::return_with_attachments(count.parse().ok()?)
    }

    /// CR 608.2c,m. Forge can place its self-exile link after the
    /// draws. Only restore the printed order for a complete match.
    pub(super) fn exile_before_shuffle(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::describe::num;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZoneAll"),
                ("ChangeType", "Card"),
                ("Origin", first.get("Origin")?),
                ("Destination", "Library"),
                ("Shuffle", "True"),
                ("UseAllOriginZones", "True"),
                ("SubAbility", next),
            ],
        )?;
        let draw = self.sub(next)?;
        let cards = draw.get("NumCards")?;
        let link = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("Defined", "Player"),
                ("NumCards", cards),
                ("SubAbility", link),
            ],
        )?;
        let amount = positive_keyword_number(cards)?;
        let exile = self.sub(link)?;
        let mut fields = vec![
            ("DB", "ChangeZone"),
            ("Origin", "Stack"),
            ("Destination", "Exile"),
        ];
        let mut effects = vec![
            Effect::ExileResolvingSpell,
            Effect::ShuffleHandAndGraveyard {
                who: PlayerRef::Each,
            },
            Effect::Draw {
                who: PlayerRef::Each,
                amount: Amount::Fixed(amount),
            },
        ];
        let quantity = if amount == 1 {
            "a card".to_string()
        } else {
            format!("{} cards", num(amount))
        };
        let mut body = format!(
            "Each player shuffles their hand and graveyard into their library, then draws {quantity}."
        );
        if let Some(last) = exile.get("SubAbility") {
            fields.push(("SubAbility", last));
            let untap = self.sub(last)?;
            let lands = untap.get("Amount")?;
            require_fields(
                untap,
                &[
                    ("DB", "Untap"),
                    ("UntapUpTo", "True"),
                    ("UntapType", "Land"),
                    ("Amount", lands),
                ],
            )?;
            let n = positive_keyword_number(lands)?;
            let noun = if n == 1 { "land" } else { "lands" };
            body.push_str(&format!(" You untap up to {} {noun}.", num(n)));
            effects.push(Effect::UntapChosen {
                what: self.selector("Land")?,
                must: false,
                count: Amount::Fixed(n),
            });
        }
        require_fields(exile, &fields)?;
        let printed = self.face.oracle.as_deref()?.trim();
        if ![self.face.name.as_str(), "this spell"]
            .iter()
            .any(|name| printed == format!("Exile {name}. {body}"))
        {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(effects),
        })
    }

    pub(super) fn return_then_shuffle(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "ChangeZone"),
                ("Cost", first.get("Cost")?),
                ("Planeswalker", "True"),
                ("Ultimate", "True"),
                ("ValidTgts", "Opponent"),
                ("Origin", "Battlefield"),
                ("Destination", "Hand"),
                ("Hidden", "True"),
                ("Mandatory", "True"),
                ("ChangeType", "Permanent.TargetedPlayerCtrl"),
                ("Chooser", "Targeted"),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(next)?,
            &[
                ("DB", "ChangeZoneAll"),
                ("ChangeType", "Permanent.nonLand+TargetedPlayerCtrl"),
                ("Origin", "Battlefield"),
                ("Destination", "Library"),
                ("Shuffle", "True"),
            ],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::ReturnThenShuffleNonlands,
        })
    }

    /// D-1453. The target identities only matter for the current
    /// resolution. Track the actual graveyard cards as a group.
    pub(super) fn destroy_and_recover(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "Destroy"),
                ("Cost", first.get("Cost")?),
                ("Planeswalker", "True"),
                ("Ultimate", "True"),
                ("ValidTgts", "Creature,Planeswalker.Other"),
                ("TargetMin", "0"),
                ("TargetMax", "3"),
                ("RememberTargets", "True"),
                ("ForgetOtherTargets", "True"),
                ("SubAbility", next),
            ],
        )?;
        let recover = self.sub(next)?;
        let cleanup = recover.get("SubAbility")?;
        require_fields(
            recover,
            &[
                ("DB", "ChangeZoneAll"),
                ("ChangeType", "Card.IsRemembered"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("GainControl", "True"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut chain = Chain::default();
        self.target_slots(&Rd::new(first, "Destroy"), &mut chain, false)?;
        let moves = (0..3)
            .map(|i| Effect::Destroy {
                what: ObjRef::Target(i),
            })
            .collect();
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Together(moves))),
                Effect::ReturnDestroyedTargets,
            ]),
        })
    }

    /// D-1818. CR 118.12. Forge's AB here is a resolution cost.
    /// The subsequent choice ranges over the entire graveyard.
    pub(super) fn mill_to_recover(&self, r: &Record) -> Option<Body> {
        use card_model::describe::num;
        let cost = r.get("Cost")?;
        let kind = r.get("ChangeType")?;
        let count = r.get("ChangeNum")?;
        let fields = [
            ("AB", "ChangeZone"),
            ("Cost", cost),
            ("Origin", "Graveyard"),
            ("Destination", "Hand"),
            ("ChangeType", kind),
            ("ChangeNum", count),
            ("Hidden", "True"),
        ];
        require_fields(r, &fields)?;
        let mill = positive_keyword_number(cost.strip_prefix("Mill<")?.strip_suffix('>')?)?;
        let n = positive_keyword_number(count)?;
        let subtype = card_model::CreatureType::named(kind.strip_suffix(".Creature+YouOwn")?)?;
        // ChangeNum alone cannot distinguish "up to" from a mandatory return.
        let mill_count = if mill == 1 {
            "a card".to_string()
        } else {
            format!("{} cards", num(mill))
        };
        let phrase = format!(
            "you may mill {mill_count}. if you do, return up to {} {} creature card{} from your graveyard to your hand.",
            num(n),
            subtype.name().to_lowercase(),
            if n == 1 { "" } else { "s" }
        );
        if !self.oracle_says(&phrase) {
            return None;
        }
        let choose = Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Graveyard,
            cards: vec![Selector {
                types: vec![CardType::Creature],
                subtypes: vec![subtype.name().into()],
                ..Selector::default()
            }],
            count: Amount::Fixed(n),
            must: false,
            to: CardDest::Hand,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: Picker::Owner,
            shown: HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::May(Box::new(Effect::Seq(vec![
                Effect::Mill {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(mill),
                },
                choose,
            ]))),
        }))
    }

    /// CR 608.2c. Remember actual recipients for one immediately
    /// following phasing instruction, then clear the set.
    pub(super) fn phase_after_proliferating(&mut self, first: &'a Record) -> Option<Mode> {
        let put = Rd::new(first, "Proliferate");
        let phase = Rd::new(self.sub(put.get("SubAbility")?)?, "Phases");
        let clear = Rd::new(self.sub(phase.get("SubAbility")?)?, "Cleanup");
        if put.get("RememberPut") != Some("True")
            || phase.rec.head() != Some(("DB", "Phases"))
            || phase.get("Defined") != Some("Valid Permanent.IsRemembered+YouCtrl")
            || phase.get("AnyNumber") != Some("True")
            || clear.rec.head() != Some(("DB", "Cleanup"))
            || clear.get("ClearRemembered") != Some("True")
        {
            return None;
        }
        for rd in [put, phase, clear] {
            rd.finish(&mut self.blockers);
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ProliferateThenPhase,
        })
    }

    /// D-624. No changes to the graveyards occur between choices.
    /// The union of the remembered sets is the set of creatures
    /// matching at least one of the chosen types.
    pub(super) fn return_chosen_types(&mut self, first: &'a Record) -> Option<Mode> {
        let pick = first.get("RepeatSubAbility")?;
        let put = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", pick),
                ("SubAbility", put),
            ],
        )?;
        let choose = self.sub(pick)?;
        let remember = choose.get("SubAbility")?;
        require_fields(
            choose,
            &[
                ("DB", "ChooseType"),
                ("Defined", "Player.IsRemembered"),
                ("Type", "Creature"),
                ("SubAbility", remember),
            ],
        )?;
        require_fields(
            self.sub(remember)?,
            &[
                ("DB", "PumpAll"),
                ("ValidCards", "Creature.ChosenType"),
                ("RememberPumped", "True"),
                ("PumpZone", "Graveyard"),
            ],
        )?;
        let put = self.sub(put)?;
        let cleanup = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "ChangeZoneAll"),
                ("ChangeType", "Creature.IsRemembered"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ReturnChosenTypes,
        })
    }

    pub(super) fn transformed_spell_return(&mut self, exile: &'a Record) -> Option<Effect> {
        let back = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Stack"),
                ("Destination", "Exile"),
                ("RememberChanged", "True"),
                ("ConditionDefined", "Self"),
                ("ConditionPresent", "Card.wasCastFromGraveyard"),
                ("SubAbility", back),
            ],
        )?;
        let back = self.sub(back)?;
        let clean = back.get("SubAbility")?;
        require_fields(
            back,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("Transformed", "True"),
                ("WithCountersType", "FINALITY"),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Effect::If {
            test: Condition::SpellWasCast {
                test: spell_cast_test("wasCastFromGraveyard")?,
                main_phase: false,
            },
            then: Box::new(Effect::ThisSpellToTransformed {
                counter: CounterKind::FINALITY,
            }),
        })
    }

    /// D-810. Two target-only links followed by an explicit
    /// check of both. Neither link changes characteristics.
    pub(super) fn sacrifice_and_return(&mut self, first: &'a Record) -> Option<Body> {
        let kind = first.get("ValidTgts")?;
        if !matches!(
            card_type(kind)?,
            CardType::Artifact
                | CardType::Creature
                | CardType::Enchantment
                | CardType::Battle
                | CardType::Planeswalker
                | CardType::Land
        ) {
            return None;
        }
        let second = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "Pump"),
                ("Cost", first.get("Cost")?),
                ("ValidTgts", kind),
                ("RememberObjects", "ThisTargetedCard"),
                ("SubAbility", second),
            ],
        )?;
        let yard = self.sub(second)?;
        let test = yard.get("SubAbility")?;
        require_fields(
            yard,
            &[
                ("DB", "Pump"),
                ("ValidTgts", kind),
                ("TargetsWithDefinedController", "ParentTargetedController"),
                ("TgtZone", "Graveyard"),
                ("PumpZone", "Graveyard"),
                ("ImprintCards", "ThisTargetedCard"),
                ("SubAbility", test),
            ],
        )?;
        let branch = self.sub(test)?;
        let sum = branch.get("BranchConditionSVar")?;
        let success = branch.get("TrueSubAbility")?;
        let done = branch.get("FalseSubAbility")?;
        require_fields(
            branch,
            &[
                ("DB", "Branch"),
                ("BranchConditionSVar", sum),
                ("BranchConditionSVarCompare", "GE2"),
                ("TrueSubAbility", success),
                ("FalseSubAbility", done),
            ],
        )?;
        let (left, right) = self
            .svar(sum)?
            .strip_prefix("SVar$")?
            .split_once("/Plus.")?;
        if self.svar(left)? != format!("Remembered$Valid {kind}.sharesControllerWith Imprinted")
            || self.svar(right)?
                != format!("Imprinted$Valid {kind}.sharesControllerWith Remembered")
        {
            return None;
        }
        let sac = self.sub(success)?;
        let bring = sac.get("SubAbility")?;
        require_fields(
            sac,
            &[
                ("DB", "SacrificeAll"),
                ("ValidCards", "Card.IsRemembered"),
                ("SubAbility", bring),
            ],
        )?;
        require_fields(
            self.sub(bring)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Imprinted"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("SubAbility", done),
            ],
        )?;
        require_fields(
            self.sub(done)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearImprinted", "True"),
            ],
        )?;
        let mut chain = Chain::default();
        self.target_slots_of(kind, 1, 1, &mut chain, false, false)?;
        self.target_slots_of(kind, 1, 1, &mut chain, true, false)?;
        Some(Body::Effect(Mode {
            targets: chain.targets,
            groups: vec![TargetGroup {
                first: 0,
                count: 2,
                min: 2,
                variable: None,
                one_graveyard: false,
                division: None,
                pair: Some(card_model::TargetRelation::ControllersGraveyard),
            }],
            effect: Effect::SacrificeAndReturn,
        }))
    }

    // CR 508.5. The defender is the picker, not the graveyard owner.
    pub(super) fn defender_return(&mut self, pick: &'a Record) -> Option<Body> {
        let choices = pick.get("Choices")?;
        let next = pick.get("SubAbility")?;
        if choices == "Creature.YouOwn+nonLegendary" && pick.get("RememberChosen").is_none() {
            let fields = [
                ("DB", "ChooseCard"),
                ("Defined", "TriggeredDefendingPlayer"),
                ("Choices", choices),
                ("ChoiceZone", "Graveyard"),
                ("Mandatory", "True"),
                ("SubAbility", next),
            ];
            require_fields(pick, &fields)?;
            let ret = self.sub(next)?;
            let effect = ret.get("StaticEffect")?;
            require_fields(
                ret,
                &[
                    ("DB", "ChangeZone"),
                    ("Defined", "ChosenCard"),
                    ("Origin", "Graveyard"),
                    ("Destination", "Battlefield"),
                    ("WithCountersType", "P1P1"),
                    ("StaticEffect", effect),
                ],
            )?;
            let animation = self.sub(effect)?;
            let subtype = animation.get("AddType")?;
            require_fields(
                animation,
                &[
                    ("Mode", "Continuous"),
                    ("Affected", "Card.IsRemembered"),
                    ("AddType", subtype),
                ],
            )?;
            return Some(Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::defender_reanimate(card_model::CreatureType::named(subtype)?),
            }));
        }
        require_fields(
            pick,
            &[
                ("DB", "ChooseCard"),
                ("Defined", "TriggeredDefendingPlayer"),
                ("Choices", choices),
                ("ChoiceZone", "Graveyard"),
                ("Mandatory", "True"),
                ("RememberChosen", "True"),
                ("SubAbility", next),
            ],
        )?;
        let ret = self.sub(next)?;
        let boost = ret.get("SubAbility")?;
        require_fields(
            ret,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "ChosenCard"),
                ("Origin", "Graveyard"),
                ("Destination", "Hand"),
                ("SubAbility", boost),
            ],
        )?;
        let pump = self.sub(boost)?;
        let power = pump.get("NumAtt")?;
        let clear = pump.get("SubAbility")?;
        require_fields(
            pump,
            &[
                ("DB", "Pump"),
                ("Defined", "Self"),
                ("NumAtt", power),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearChosenCard", "True"),
            ],
        )?;
        if self.svar(power.strip_prefix('+')?)? != "Remembered$CardManaCost" {
            return None;
        }
        // An owner test on a single selector sets the entire pool.
        // The zone is already scoped to the ability's controller.
        if choices.contains(',')
            || !choices.split(['.', '+']).any(|p| p == "YouOwn")
            || choices.split(['.', '+']).any(|p| p.ends_with("Ctrl"))
        {
            return None;
        }
        let mut filter = self.card_selector(choices)?;
        if filter.controller != Who::You {
            return None;
        }
        filter.controller = Who::Any;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::defender_return(filter),
        }))
    }
}
