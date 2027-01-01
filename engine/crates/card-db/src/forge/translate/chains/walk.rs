//! Read a bounded sequence and carry target and memory bindings from link to link.

use super::super::{Chain, ExileChoice, ModeInput, Rd, Record, Tx, require_fields};
use card_model::{
    Amount, ContinuousEffect, DamageBy, DelayWindow, Effect, ObjRef, PlayerRef, TargetRef, Trigger,
};

impl<'a> Tx<'a> {
    /// CR 603.7a. Transfer this resolution's choice directly to its
    /// delayed ability. No chosen player remains on the source.
    fn chosen_end_step(&mut self, rec: &'a Record, chain: &mut Chain) -> Option<Effect> {
        let choice = rec.get("Choices")?;
        let next = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("DB", "ChoosePlayer"),
                ("Defined", "You"),
                ("Choices", choice),
                ("SubAbility", next),
            ],
        )?;
        let delay = self.sub(next)?;
        let clear = delay.get("SubAbility")?;
        require_fields(
            delay,
            &[
                ("DB", "DelayedTrigger"),
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("ValidPlayer", "Player.IsTriggerRemembered"),
                ("RememberObjects", "ChosenPlayer"),
                ("Execute", delay.get("Execute")?),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearChosenPlayer", "True")],
        )?;
        self.delayed_tail(
            &Rd::new(delay, "DelayedTrigger"),
            chain,
            Trigger::ChosenOpponentEndStep,
            DelayWindow::Next,
        )
    }

    pub(super) fn read_chain(
        &mut self,
        input: ModeInput<'a, '_>,
        chain: &mut Chain,
        mut kind: &str,
        mut next: Option<&'a Record>,
    ) -> Option<()> {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        let mut ok = true;
        let mut steps = 0;
        let mut batch = matches!(first.head(), Some((_, "DealDamage")))
            && first.get("DamageMap") == Some("True");
        while let Some(rec) = next {
            steps += 1;
            if steps > 32 {
                self.block("chain:too-long");
                return None;
            }
            // D-2354. Finish the preceding instruction before a public
            // vote. A separator alone never suppresses a rules effect.
            if !triggered
                && !priced_mode
                && root == "SP"
                && kind == "DB"
                && rec.head() == Some(("DB", "BlankLine"))
                && !self.memory
                && !chain.effects.is_empty()
            {
                let Some(vote) = self.planeswalk_vote(rec) else {
                    self.block("BlankLine:unsupported ballot");
                    return None;
                };
                chain.effects.push(vote);
                break;
            }
            // D-2109. The loyalty ability adds mana before the
            // mandatory exile choice, all in one resolution.
            if !triggered
                && !priced_mode
                && root == "AB"
                && kind == "DB"
                && first.head() == Some(("AB", "Mana"))
                && first.get("Planeswalker") == Some("True")
                && matches!(
                    chain.effects.as_slice(),
                    [Effect::AddMana {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1..),
                        ..
                    }]
                )
                && rec.head() == Some(("DB", "Dig"))
                && rec.get("DestinationZone") == Some("Exile")
                && rec.get("SubAbility").is_some_and(|k| {
                    self.records.iter().any(|(name, r)| {
                        name == k
                            && r.head() == Some(("DB", "ChooseCard"))
                            && r.get("ChoiceZone") == Some("Exile")
                    })
                })
            {
                let Some(rest) = self.one_exiled_permission(rec, ExileChoice::AfterMana) else {
                    self.block("Dig:unsupported choice after mana production");
                    return None;
                };
                chain.effects.extend(rest);
                break;
            }
            // CR 400.7j. These last three links refer to the
            // resolving spell and its new exile identity alone.
            if !batch
                && !triggered
                && !priced_mode
                && root == "SP"
                && kind == "DB"
                && rec.head() == Some(("DB", "ChangeZone"))
                && rec.get("Origin") == Some("Stack")
                && rec.get("RememberChanged").is_some()
                && rec.get("ConditionPresent") == Some("Card.wasCastFromGraveyard")
            {
                let Some(effect) = self.transformed_spell_return(rec) else {
                    self.block("ChangeZone:unsupported transformed spell return");
                    return None;
                };
                chain.effects.push(effect);
                break;
            }
            // CR 118.12. The draw tests the same switched payment
            // during resolution. It belongs only to the paid branch.
            if !batch
                && kind == "DB"
                && rec.head() == Some(("DB", "Draw"))
                && rec.get("ConditionDefined") == Some("Sacrificed")
                && first.get("UnlessSwitched") == Some("True")
                && let [
                    Effect::Pay {
                        who: PlayerRef::You,
                        cost,
                        paid,
                        unpaid,
                    },
                ] = chain.effects.as_mut_slice()
                && cost.sacrifice.as_ref().is_some_and(|s| s.count == 1)
                && matches!(unpaid.as_ref(),Effect::Seq(v) if v.is_empty())
            {
                let mut fields = vec![
                    ("DB", "Draw"),
                    ("ConditionDefined", "Sacrificed"),
                    ("ConditionPresent", "Card"),
                ];
                if rec.get("ConditionCompare").is_some() {
                    fields.push(("ConditionCompare", "GE1"));
                }
                if rec.get("Defined").is_some() {
                    fields.push(("Defined", "You"));
                }
                if let Some(n) = rec.get("NumCards") {
                    fields.push(("NumCards", n));
                }
                let Some(n) = rec
                    .get("NumCards")
                    .unwrap_or("1")
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n > 0)
                    .filter(|_| require_fields(rec, &fields).is_some())
                else {
                    self.block("Draw:unsupported follow-up to sacrifice payment");
                    return None;
                };
                let first = std::mem::replace(paid.as_mut(), Effect::Seq(Vec::new()));
                **paid = Effect::Seq(vec![
                    first,
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(n),
                    },
                ]);
                break;
            }
            // D-1096. The equipped creature receives only Forge's
            // recommendation to block. There is no second effect.
            if kind == "DB"
                && self.equipment
                && self.granting == 0
                && matches!(chain.effects.as_slice(),[Effect::Apply{what:ObjRef::This,effects,..}]
                    if matches!(effects.as_slice(),[ContinuousEffect::GrantAbilities(_)]))
                && require_fields(
                    rec,
                    &[
                        ("DB", "Animate"),
                        ("Defined", "Equipped"),
                        ("sVars", "MustBeBlocked"),
                    ],
                )
                .is_some()
                && self.svar("MustBeBlocked") == Some("True")
            {
                break;
            }
            chain.damage_map_start = batch && steps == 1;
            if batch && steps == 3 {
                // A shared table is consumed exactly once. The marker
                // can have a continuation, e.g. “Draw a card.”
                // D-255. The exile replacement follows the whole
                // damage event, still before state-based actions.
                let after = if first.get("ReplaceDyingDefined").is_some()
                    && let Some(Effect::Seq(parts)) = chain.effects.first_mut()
                    && matches!(
                        parts.as_slice(),
                        [Effect::DealDamage { .. }, Effect::Lasting { .. }]
                    ) {
                    let after = parts.pop();
                    chain.effects[0] = parts.pop()?;
                    after
                } else {
                    None
                };
                if rec.head() != Some(("DB", "DamageResolve"))
                    || !matches!(
                        chain.effects.as_slice(),
                        [
                            Effect::DealDamage {
                                by: DamageBy::This,
                                to: TargetRef::Target(_) | TargetRef::Object(_),
                                ..
                            },
                            Effect::DealDamage {
                                by: DamageBy::This,
                                ..
                            } | Effect::DamageEach { .. }
                        ]
                    )
                {
                    self.block("DamageMap:expected a source pair and DamageResolve");
                    return None;
                }
                let marker = Rd::new(rec, "DamageResolve");
                marker.get("SubAbility");
                marker.finish(&mut self.blockers);
                let hits = std::mem::take(&mut chain.effects);
                chain.effects.push(Effect::Together(hits));
                chain.effects.extend(after);
                // A shared quantity first used on the second link
                // is also read before the simultaneous damage event.
                chain.x_at = 0;
                batch = false;
            } else if kind == "DB"
                && triggered
                && self.trig.spell
                && matches!(
                    chain.effects.as_slice(),
                    [Effect::CopySpell {
                        what: ObjRef::Triggering,
                        ..
                    }]
                )
                && rec.head() == Some(("DB", "ChangeZone"))
                && rec.get("Origin") == Some("Stack")
                && rec.get("Destination") == Some("Exile")
            {
                let Some(effect) = self.suspend_copied(rec) else {
                    self.block("ChangeZone:unsupported exile after copying a spell");
                    return None;
                };
                chain.effects.push(effect);
                break;
            } else if kind == "DB"
                && rec.head() == Some(("DB", "ChangeZone"))
                && rec.get("Optional").is_some()
                && rec.get("ForgetChanged").is_some()
                && rec.get("Defined") == Some("Remembered")
            {
                let Some(choice) = self.optional_return(rec, chain, triggered) else {
                    self.block("ChangeZone:unsupported optional return");
                    return None;
                };
                chain.effects.push(choice);
                break;
            } else if kind == "DB"
                && rec.head() == Some(("DB", "RepeatEach"))
                && rec.get("RepeatSubAbility").is_some_and(|key| {
                    self.records.iter().any(|(name, r)| {
                        name == key
                            && r.head() == Some(("DB", "ChooseCard"))
                            && matches!(
                                r.get("Choices"),
                                Some(
                                    "Creature.greatestPowerControlledByRemembered"
                                        | "Creature.greatestCMC_CreatureControlledByRemembered"
                                )
                            )
                    })
                })
            {
                if rec.get("RepeatTargeted").is_some() {
                    self.block("RepeatEach:targeted sacrifice must begin its own mode");
                    return None;
                }
                let choose = self.sub(rec.get("RepeatSubAbility")?)?;
                if choose.get("ImprintChosen").is_some() && (steps != 1 || chain.noted_at.is_some())
                {
                    self.block("RepeatEach:imprinted choices require a fresh chain");
                    return None;
                }
                let mode = if choose.get("Choices")
                    == Some("Creature.greatestCMC_CreatureControlledByRemembered")
                {
                    self.greatest_mana_return(rec)
                } else {
                    self.greatest_sacrifice(rec)
                };
                let Some(mode) = mode else {
                    self.block("RepeatEach:unsupported greatest power or mana value instruction");
                    return None;
                };
                chain.effects.push(mode.effect);
                break;
            } else if kind == "DB"
                && rec.head() == Some(("DB", "ChooseCard"))
                && rec
                    .get("Choices")
                    .is_some_and(|s| s.starts_with("Creature.attacking+NotDefinedTargeted+powerLT"))
            {
                let Some(grant) = self.choose_weaker_attacker(rec, chain) else {
                    self.block("ChooseCard:expected a weaker attacker and a keyword grant");
                    return None;
                };
                chain.effects.push(grant);
                break;
            } else if kind == "DB"
                && rec.head() == Some(("DB", "ChoosePlayer"))
                && matches!(rec.get("Choices"), Some("Opponent" | "Player.Opponent"))
            {
                let result = if rec.get("SubAbility").is_some_and(|n| {
                    self.records
                        .iter()
                        .any(|(name, r)| name == n && r.head() == Some(("DB", "DelayedTrigger")))
                }) {
                    self.chosen_end_step(rec, chain)
                } else {
                    self.opponent_action(rec)
                };
                let Some(effect) = result else {
                    self.block("ChoosePlayer:unsupported opponent instruction");
                    return None;
                };
                chain.effects.push(effect);
                break;
            } else if kind == "DB"
                && rec.head() == Some(("DB", "ChooseNumber"))
                && rec
                    .get("Max")
                    .is_some_and(|name| self.svar(name) == Some("Count$YourCountersEnergy"))
            {
                let Some(action) = self.spend_energy(rec, chain) else {
                    self.block("ChooseNumber:unsupported variable energy instruction");
                    return None;
                };
                chain.targets.extend(action.target());
                chain.effects.push(Effect::SpendEnergy(action));
                break;
            } else if kind == "DB"
                && rec.head() == Some(("DB", "ChooseNumber"))
                && rec.get("Max") == Some("Count$YourCountersEnergy")
            {
                let Some(effect) = self.pay_energy_for_token(rec) else {
                    self.block("ChooseNumber:unsupported energy payment");
                    return None;
                };
                chain.effects.push(effect);
                break;
            } else {
                let follow = rec.get("UnlessResolveSubs");
                match self.effect(
                    rec,
                    chain,
                    triggered,
                    kind,
                    priced_mode && std::ptr::eq(rec, first),
                    follow.is_some(),
                ) {
                    Some(mut e) if follow.is_some() => {
                        if self
                            .payment_follow_up(rec, &mut e, chain, triggered)
                            .is_none()
                        {
                            self.block("unless:unsupported payment follow-up");
                            return None;
                        }
                        chain.effects.push(e);
                        break;
                    }
                    // (`Cleanup` at the end of a chain that remembers: nothing to do.)
                    Some(Effect::Seq(v)) if v.is_empty() => {}
                    Some(e) => chain.effects.push(e),
                    None => ok = false,
                }
            }
            kind = "DB";
            next = match Self::continuation(rec) {
                None => None,
                Some(name) => match self.sub(name) {
                    Some(r) => Some(r),
                    None => {
                        ok = false;
                        None
                    }
                },
            };
        }
        if batch {
            self.block("DamageMap:missing DamageResolve");
            return None;
        }

        self.check_chain_targets(chain, ok)
    }
}
