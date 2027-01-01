//! Build choices and conditional branches in their own target context.

use super::{
    Chain, Rd, Record, Tx, card_type, positive_keyword_number, require_fields, when_you_do,
};
use card_model::{
    AbilityDef, Amount, Body, CounterKind, DamageBy, DelayWindow, Effect, Measure, Mode, ObjFilter,
    ObjRef, PlayerRef, TargetFilter, TargetRef, Trigger,
};

/// D-2529. These actions may require resources the player doesn't have.
/// Apply the same exclusion inside nested branches and per-player actions.
fn may_require_payment(option: &Effect) -> bool {
    use card_model::{
        EachPlayerAction, ExileForCast, FriendOrFoe, NumberedSweep, OpponentAction, RemainingAction,
    };
    let rules = crate::rules::Rules::of(option);
    rules.has(|e| {
        matches!(
            e,
            Effect::Pay { .. }
                | Effect::Discard { .. }
                | Effect::DiscardHand { .. }
                | Effect::DiscardUpTo { .. }
                | Effect::OpponentsDiscardOrLose { .. }
                | Effect::DiscardOrSacrificeToDraw { .. }
                | Effect::OpponentsSacrificeOrDiscard(_)
                | Effect::Sacrifice { .. }
                | Effect::SacrificeThis
                | Effect::ControllerSacrificesThis
                | Effect::SacrificeIt { .. }
                | Effect::SacrificeAll(_)
                | Effect::MatchingSacrifices { .. }
                | Effect::SacrificeChoice { .. }
                | Effect::ControllerSacrifices { .. }
                | Effect::TriggeringPlayerSacrifices
                | Effect::LookThenSacrifice { .. }
                | Effect::SacrificeAndReturn
                | Effect::ExchangeOrSacrifice
                | Effect::OpponentsSacrificeStrongest
                | Effect::TargetedSacrificeStrongest
                | Effect::OpponentsSacrificeOrLose { .. }
                | Effect::SacrificePile
                | Effect::OpponentsWhoLostLifeSacrificeStrongest
                | Effect::SacrificeDealerForKin
                | Effect::ReturnOneDealer(_)
                | Effect::SacrificeTargetOrDamage { .. }
                | Effect::SacrificeToTap { .. }
                | Effect::TokenUnlessSacrifice { .. }
                | Effect::SacrificeUnlessEnergy
        )
    }) || rules.has(|a| {
        matches!(
            a,
            EachPlayerAction::Discard(_) | EachPlayerAction::SacrificeCreature(_)
        )
    }) || rules.has(|a| matches!(a, NumberedSweep::Sacrifice))
        || rules.has(|a| {
            matches!(
                a,
                RemainingAction::Sacrifice | RemainingAction::EventPlayerSacrifice
            )
        })
        || rules.has(|a| matches!(a, OpponentAction::SacrificeCreature))
        || rules.has(|a| {
            matches!(
                a,
                FriendOrFoe::SearchOrSacrifice | FriendOrFoe::RecoverOrSacrifice
            )
        })
        || rules.has(|a| matches!(a, ExileForCast::DiscardForNonland))
}

impl<'a> Tx<'a> {
    /// One half of a `Branch`: the chain that starts at the ability variable `name`, as one
    /// instruction. It may not target, note, or define the chain's `X` of its own: those
    /// belong to the chain as a whole.
    /// `DB$ GenericChoice` (D-113, Forge `ChooseGenericEffect`): one player — `Defined$`
    /// (default: the activator) or the chain's target player (`ValidTgts$`) — chooses one of
    /// `Choices$` as it resolves (CR 608.2d), and it happens. Read: `ShowChoice$` (the choice
    /// is always public here), `ChoicePrompt$`, `FallbackAbility$` (Forge resolves it only
    /// when no option is offered; every option read here always is — none has a restriction
    /// or an unless-cost — so it never happens). Everything else is a named blocker: several
    /// choosers (CR 101.4 makes them choose in turn, then act at once; Forge resolves each
    /// before the next chooses), a random choice, `TempRemember$`, an option with a target,
    /// an option that may not be offered.
    // D-682. A single resolution-time count with the same scope
    // in both branches. The sign is chosen, the target is not.
    pub(super) fn shared_pump_options(&self, names: &[&str]) -> bool {
        names.len() == 2
            && names[0] != names[1]
            && self
                .face
                .svars
                .get("X")
                .is_some_and(|s| s.starts_with("Count$Valid "))
            && names.iter().all(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "Pump"))
                        && r.get("Defined") == Some("Targeted")
                        && matches!(r.get("NumAtt"), Some("+X" | "-X"))
                        && r.get("NumAtt") == r.get("NumDef")
                        && r.get("SubAbility").is_none()
                })
            })
    }

    pub(super) fn generic_choice(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
    ) -> Option<Effect> {
        rd.get("ShowChoice");
        rd.get("ChoicePrompt");
        if let Some(fallback) = rd.get("FallbackAbility") {
            self.used_svars.insert(fallback.to_string());
        }
        let who = match (rd.rec.get("ValidTgts"), rd.rec.get("Defined")) {
            // D-1120. The controller chooses an instruction. Both
            // alternatives refer to a permanent already targeted.
            (Some(_), Some("You"))
                if chain.targets.is_empty()
                    && rd.rec.get("ConditionDefined") == Some("Targeted")
                    && rd.rec.get("ConditionPresent") == Some("Card")
                    && rd.rec.get("ConditionCompare").unwrap_or("GE1") == "GE1" =>
            {
                rd.get("Defined");
                self.target_slots(rd, chain, false)?;
                if !matches!(
                    chain.targets.as_slice(),
                    [TargetFilter::Permanent(_) | TargetFilter::Creature]
                ) {
                    self.block("GenericChoice:expected a single permanent target");
                    return None;
                }
                PlayerRef::You
            }
            (Some(_), _) => {
                let slot = self.target(rd, chain, false)?;
                if !matches!(
                    chain.targets.get(slot as usize),
                    Some(TargetFilter::Player | TargetFilter::Opponent)
                ) {
                    self.block("GenericChoice:a chooser that isn't a player target");
                    return None;
                }
                PlayerRef::Target(slot)
            }
            (None, _) => self.player(rd, chain, triggered)?,
        };
        if matches!(who, PlayerRef::Each | PlayerRef::EachOpponent) {
            self.block("GenericChoice:several choosers (CR 101.4)");
            return None;
        }
        let names: Vec<&str> = rd
            .get("Choices")
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .collect();
        // CR 608.2d, 708.3. Neither face is chosen before
        // resolution. The printed graveyard trigger is checked
        // alongside the complete optional choice.
        if self.from_zone == card_model::ActivationZone::Graveyard
            && triggered
            && self.optional_trigger
            && who == PlayerRef::You
            && let [up, down] = names.as_slice()
            && chain.effects.is_empty()
            && chain.targets.is_empty()
        {
            require_fields(
                rd.rec,
                &[("DB", "GenericChoice"), ("Choices", rd.rec.get("Choices")?)],
            )?;
            let mut fields = vec![
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
            ];
            require_fields(self.sub(up)?, &fields)?;
            fields.push(("FaceDown", "True"));
            require_fields(self.sub(down)?, &fields)?;
            return Some(Effect::ChooseOne {
                who,
                options: vec![
                    Effect::ReturnToBattlefield {
                        what: ObjRef::ThisCard,
                    },
                    Effect::ReturnThisCardFaceDown,
                ],
            });
        }
        if names.len() < 2 {
            self.block("GenericChoice:fewer than two choices");
            return None;
        }
        if !triggered
            && who == PlayerRef::You
            && matches!(rd.rec.head(), Some(("SP" | "AB", "GenericChoice")))
            && chain.targets.is_empty()
            && names.len() == 2
            && names.iter().all(|name| {
                self.sub(name).is_some_and(|r| {
                    r.head() == Some(("DB", "Draw")) && r.get("UnlessCost").is_some()
                })
            })
        {
            // CR 118.12. Both branches are ways of paying a single
            // optional price. A player may also decline both.
            let payment = (|| {
                // D-2217. Only the activation price is paid up
                // front. The two draw prices remain optional.
                let (root, api) = rd.rec.head()?;
                let mut required = vec![(root, api), ("Choices", rd.rec.get("Choices")?)];
                if root == "AB" {
                    required.push(("Cost", rd.rec.get("Cost")?));
                    if rd.rec.get("Planeswalker").is_some() {
                        required.push(("Planeswalker", "True"));
                    }
                }
                require_fields(rd.rec, &required)?;
                let mut discard = false;
                let mut sacrifice = None;
                let mut count = None;
                for name in names {
                    let r = self.sub(name)?;
                    let cost = r.get("UnlessCost")?;
                    let mut fields = vec![
                        ("DB", "Draw"),
                        ("UnlessCost", cost),
                        ("UnlessPayer", "You"),
                        ("UnlessSwitched", "True"),
                    ];
                    if let Some(n) = r.get("NumCards") {
                        fields.push(("NumCards", n));
                    }
                    require_fields(r, &fields)?;
                    let n = positive_keyword_number(r.get("NumCards").unwrap_or("1"))?;
                    if count.replace(n).is_some_and(|prior| prior != n) {
                        return None;
                    }
                    if cost == "Discard<1/Card>" {
                        discard = true;
                    } else {
                        let what = card_type(cost.strip_prefix("Sac<1/")?.strip_suffix('>')?)?;
                        if !card_model::KeepByType::PERMANENT_TYPES.contains(&what) {
                            return None;
                        }
                        sacrifice = Some(what);
                    }
                }
                discard.then_some(Effect::DiscardOrSacrificeToDraw {
                    what: sacrifice?,
                    count: count?,
                })
            })();
            if payment.is_none() {
                self.block("GenericChoice:unsupported draw payment");
            }
            return payment;
        }
        if triggered
            && who == PlayerRef::Target(0)
            && rd.rec.head() == Some(("DB", "GenericChoice"))
            && chain.targets == [TargetFilter::Opponent]
            && chain.groups.is_empty()
            && names.len() == 2
            && let Some(fallback) = rd.get("FallbackAbility")
            && names.iter().any(|name| {
                self.sub(name)
                    .is_some_and(|r| r.get("UnlessCost").is_some())
            })
        {
            // D-1406. A single conditional draw. Both possible
            // payments must suppress that same draw.
            let price = (|| {
                require_fields(self.sub(fallback)?, &[("DB", "Draw")])?;
                let mut life = None;
                let mut sacrifice = false;
                for name in names {
                    let r = self.sub(name)?;
                    let cost = r.get("UnlessCost")?;
                    require_fields(
                        r,
                        &[
                            ("DB", "Draw"),
                            ("Defined", "You"),
                            ("UnlessCost", cost),
                            ("UnlessPayer", "Targeted"),
                        ],
                    )?;
                    if cost == "Sac<1/Creature>" {
                        sacrifice = true;
                    } else {
                        life = Some(positive_keyword_number(
                            cost.strip_prefix("PayLife<")?.strip_suffix('>')?,
                        )?);
                    }
                }
                life.filter(|_| sacrifice)
            })();
            if price.is_none() {
                self.block("GenericChoice:inconsistent draw or alternative payment");
            }
            return price.map(|life| Effect::DrawUnlessPayment { who, life });
        }
        if who == PlayerRef::You
            && chain.targets == [TargetFilter::Creature]
            && chain.groups.is_empty()
            && chain.x.is_none()
            && self.shared_pump_options(&names)
        {
            self.amount("X", chain)?;
        }
        let mut options = Vec::new();
        for name in names {
            if let Some(rec) = self.sub(name) {
                // D-944. Test the exact same set of legal choices when
                // presenting the instruction and when performing it.
                if who == PlayerRef::You
                    && let Some(filter) = rec.get("IsPresent")
                {
                    let opt = Rd::new(rec, "GenericChoice");
                    opt.get("IsPresent");
                    let e = match rec.head() {
                        Some(("DB", "UnlockDoor"))
                            if opt.get("Mode") == Some("Unlock")
                                && filter == "Room.YouCtrl+!FullyUnlocked"
                                && opt.get("Choices") == Some(filter) =>
                        {
                            Effect::ChangeDoor {
                                room: None,
                                allow_lock: false,
                            }
                        }
                        Some(("DB", "ChangeZone"))
                            if opt.get("PresentZone") == Some("Graveyard")
                                && rec.get("Origin") == Some("Graveyard")
                                && rec.get("Destination") == Some("Hand")
                                && rec.get("Mandatory") == Some("True")
                                && rec.get("Hidden") == Some("True")
                                && rec.get("ChangeType") == Some(filter)
                                && filter.strip_suffix(".YouOwn").and_then(card_type).is_some()
                                && rec.params.iter().all(|(k, _)| {
                                    matches!(
                                        k.as_str(),
                                        "DB" | "IsPresent"
                                            | "PresentZone"
                                            | "Origin"
                                            | "Destination"
                                            | "Mandatory"
                                            | "Hidden"
                                            | "ChangeType"
                                            | "SpellDescription"
                                    )
                                }) =>
                        {
                            self.choose_cards(&opt, chain, triggered)?
                        }
                        _ => {
                            self.block("GenericChoice:unrecognized presence requirement");
                            return None;
                        }
                    };
                    opt.finish(&mut self.blockers);
                    options.push(e);
                    continue;
                }
                for key in ["UnlessCost", "IsPresent", "CheckSVar", "ActivationLimit"] {
                    if rec.get(key).is_some() {
                        self.block(format!(
                            "GenericChoice:an option that may not be offered ({key})"
                        ));
                        return None;
                    }
                }
            }
            let option = self.branch(name, chain, triggered, "GenericChoice")?;
            // CR 608.2d: "The player can't choose an option that's illegal or impossible" —
            // which a sacrifice, a discard or a payment with nothing to give could be; such
            // options aren't told apart yet.
            if may_require_payment(&option) {
                self.block("GenericChoice:an option that can be impossible (CR 608.2d)");
                return None;
            }
            options.push(option);
        }
        Some(Effect::ChooseOne { who, options })
    }

    /// CR 603.7c. Forge's permanent effect watches for death
    /// and exiles itself after any departure. The delayed trigger
    /// can instead follow the exact object that entered.
    fn reanimate_with_death_loss(
        &mut self,
        first: &'a Record,
        chain: &mut Chain,
    ) -> Option<Effect> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("Hidden", "True"),
                ("Mandatory", "True"),
                ("ChangeType", "Creature"),
                ("GainControl", "True"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let watch = self.sub(next)?;
        let trigs = watch.get("Triggers")?;
        let cleanup = watch.get("SubAbility")?;
        require_fields(
            watch,
            &[
                ("DB", "Effect"),
                ("Triggers", trigs),
                ("RememberObjects", "RememberedCard"),
                ("Duration", "Permanent"),
                ("SubAbility", cleanup),
            ],
        )?;
        let (other, death) = trigs.split_once(',')?;
        let other = self.sub(other)?;
        let exile = other.get("Execute")?;
        require_fields(
            other,
            &[
                ("Mode", "ChangesZone"),
                ("ValidCard", "Card.IsRemembered"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("ExcludedDestinations", "Graveyard"),
                ("Execute", exile),
                ("Static", "True"),
            ],
        )?;
        let death = self.sub(death)?;
        let lose = death.get("Execute")?;
        require_fields(
            death,
            &[
                ("Mode", "ChangesZone"),
                ("ValidCard", "Card.IsRemembered"),
                ("Origin", "Battlefield"),
                ("Destination", "Graveyard"),
                ("Execute", lose),
            ],
        )?;
        require_fields(
            self.sub(lose)?,
            &[
                ("DB", "LosesGame"),
                ("Defined", "RememberedOwner"),
                ("SubAbility", exile),
            ],
        )?;
        require_fields(
            self.sub(exile)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Self"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[
                ("DB", "Cleanup"),
                ("ClearChosenCard", "True"),
                ("ClearRemembered", "True"),
            ],
        )?;
        if !self.oracle_says("when that creature dies, its owner loses the game") {
            return None;
        }
        let choose = self.choose_cards(&Rd::new(first, "ChangeZone"), chain, false)?;
        let ability = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::Dies(ObjFilter::Remembered),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::LoseGame {
                    who: PlayerRef::DepartedOwner,
                    at_life: None,
                },
            }),
        });
        Some(Effect::Seq(vec![
            Effect::Note(Box::new(choose)),
            Effect::DelayedTrigger {
                ability,
                window: DelayWindow::Next,
                objects: Some(ObjRef::Noted),
                one: true,
                every_time: false,
                player: None,
                amount: None,
            },
        ]))
    }

    /// CR 303.4j. The host exclusion is relative to the Aura at
    /// this instruction. Damage, if any, has its own recipient.
    fn attach_to_another_opponent(&mut self, first: &'a Record) -> Option<Effect> {
        if !matches!(
            self.enchant,
            Some("Player" | "Opponent" | "Player.Opponent")
        ) || self.granting != 0
            || self.in_effect
            || self.in_delayed
        {
            return None;
        }
        let attach = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChoosePlayer"),
                ("Defined", "You"),
                ("Choices", "Player.Opponent+!EnchantedBy"),
                ("Random", "True"),
                ("SubAbility", attach),
            ],
        )?;
        let attach = self.sub(attach)?;
        let clear = attach.get("SubAbility")?;
        require_fields(
            attach,
            &[
                ("DB", "Attach"),
                ("Defined", "ChosenPlayer"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearChosenPlayer", "True")],
        )?;
        Some(Effect::AttachToAnotherOpponent)
    }

    /// CR 608.2h. One instruction reads counters on its own
    /// source. Only the subsequent loss can read the mill.
    fn mill_for_life(&mut self, first: &'a Record, kind: CounterKind) -> Option<Effect> {
        let count = first.get("NumCards")?;
        let loss = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Mill"),
                ("Defined", "You"),
                ("NumCards", count),
                ("RememberMilled", "True"),
                ("SubAbility", loss),
            ],
        )?;
        if self.expr(count)? != Amount::CountersOnThis(kind) {
            return None;
        }
        let loss = self.sub(loss)?;
        let amount = loss.get("LifeAmount")?;
        let done = loss.get("SubAbility")?;
        require_fields(
            loss,
            &[
                ("DB", "LoseLife"),
                ("Defined", "ParentTarget"),
                ("LifeAmount", amount),
                ("SubAbility", done),
            ],
        )?;
        require_fields(
            self.sub(done)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if self.svar(amount)? != "Remembered$CardManaCost" {
            return None;
        }
        Some(Effect::Seq(vec![
            Effect::Note(Box::new(Effect::Mill {
                who: PlayerRef::You,
                amount: Amount::CountersOnThis(kind),
            })),
            Effect::LoseLife {
                who: PlayerRef::Target(0),
                amount: Amount::NotedTotal(Measure::ManaValue),
            },
        ]))
    }

    /// CR 608.2d, 611.2c. A local, non-target choice. The
    /// upper bound must count exactly the offered creatures.
    fn choose_combat_requirement(&mut self, first: &Record) -> Option<Effect> {
        let next = first.get("SubAbility")?;
        let amount = first.get("Amount")?;
        let choices = first.get("Choices")?;
        let mut fields = vec![
            ("DB", "ChooseCard"),
            ("Choices", choices),
            ("Amount", amount),
            ("MinAmount", "0"),
            ("SubAbility", next),
        ];
        if let Some(title) = first.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(first, &fields)?;
        if !matches!(
            choices,
            "Creature" | "Creature.YouCtrl" | "Creature.OppCtrl"
        ) || self.svar(amount)? != format!("Count$Valid {choices}")
        {
            return None;
        }
        let what = self.permanent_selector(choices)?;
        let effect = self.sub(next)?;
        let name = effect.get("StaticAbilities")?;
        require_fields(effect, &[("DB", "Effect"), ("StaticAbilities", name)])?;
        let ability = self.sub(name)?;
        let mode = ability.get("Mode")?;
        require_fields(
            ability,
            &[("Mode", mode), ("ValidCreature", "Card.ChosenCardStrict")],
        )?;
        let requirement = match mode {
            "MustAttack" => card_model::CombatRule::MustAttack,
            "MustBlock" => card_model::CombatRule::MustBlock,
            _ => return None,
        };
        let rule = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::CombatRule {
            affected: card_model::Affected::Remembered,
            rule: requirement,
        });
        Some(Effect::ChooseForCombat { what, rule })
    }

    pub(super) fn branch(
        &mut self,
        name: &str,
        chain: &mut Chain,
        triggered: bool,
        what: &str,
    ) -> Option<Effect> {
        let state = |chain: &Chain| {
            (
                chain.targets.len(),
                chain.target_moved,
                chain.noted_at,
                chain.x.is_some(),
                chain.countered,
                chain.groups.len(),
            )
        };
        let before = state(chain);
        let saved = std::mem::take(&mut chain.effects);
        let mut next = self.sub(name);
        if what == "RollDice"
            && !triggered
            && self.in_spell
            && !self.memory
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && saved.is_empty()
            && chain.targets.is_empty()
            && chain.groups.is_empty()
            && chain.noted_at.is_none()
            && let Some(first) = next
            && first.head() == Some(("DB", "ChooseCard"))
            && first.get("MinAmount") == Some("0")
            && first.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "Effect"))
                        && r.get("StaticAbilities").is_some()
                })
            })
        {
            chain.effects = saved;
            let effect = self.choose_combat_requirement(first);
            if effect.is_none() {
                self.block("RollDice:unsupported combat requirement");
            }
            return effect;
        }
        // D-2023. A die row may choose an opponent or have every
        // opponent choose a strongest creature. Both chains consume
        // their choices locally and have no target slots.
        if what == "RollDice"
            && !triggered
            && self.in_spell
            && !self.memory
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && saved.is_empty()
            && chain.targets.is_empty()
            && chain.noted_at.is_none()
            && let Some(first) = next
            && (first.head() == Some(("DB", "ChoosePlayer"))
                && first.get("Choices") == Some("Player.Opponent")
                || first.head() == Some(("DB", "RepeatEach"))
                    && first.get("RepeatPlayers") == Some("Player.Opponent")
                    && first.get("RepeatSubAbility").is_some_and(|name| {
                        self.records.iter().any(|(key, r)| {
                            key == name
                                && r.get("Choices")
                                    == Some("Creature.greatestPowerControlledByRemembered")
                        })
                    }))
        {
            chain.effects = saved;
            let effect = if first.head() == Some(("DB", "ChoosePlayer")) {
                self.opponent_action(first).filter(|e| {
                    matches!(
                        e,
                        Effect::ChooseOpponent(card_model::OpponentAction::SacrificeCreature)
                    )
                })
            } else {
                self.greatest_sacrifice(first)
                    .filter(|m| {
                        m.targets.is_empty()
                            && m.groups.is_empty()
                            && matches!(m.effect, Effect::OpponentsSacrificeStrongest)
                    })
                    .map(|m| m.effect)
            };
            if effect.is_none() {
                self.block("RollDice:unsupported opponent sacrifice");
            }
            return effect;
        }
        // D-1196. The entrant is remembered only within this
        // untargeted row, then by a single delayed death trigger.
        if what == "RollDice"
            && !triggered
            && !self.memory
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && saved.is_empty()
            && chain.targets.is_empty()
            && chain.noted_at.is_none()
            && let Some(first) = next
            && first.head() == Some(("DB", "ChangeZone"))
            && first.get("Origin") == Some("Graveyard")
            && first.get("Destination") == Some("Battlefield")
            && first.get("RememberChanged") == Some("True")
        {
            chain.effects = saved;
            let effect = self.reanimate_with_death_loss(first, chain);
            if effect.is_none() {
                self.block("RollDice:unsupported remembered entry");
            }
            return effect;
        }
        // D-824. Counter placement and scry precede the
        // opponent's choice. This option has its own local
        // mill and reads the updated counter total when chosen.
        if what == "GenericChoice"
            && triggered
            && !self.memory
            && !self.in_effect
            && !self.in_delayed
            && chain.noted_at.is_none()
            && chain.targets == [TargetFilter::Opponent]
            && chain.groups.is_empty()
            && let [
                Effect::PutCounters {
                    what: ObjRef::This,
                    kind,
                    count: Amount::Fixed(1..),
                },
                Effect::Scry {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1..),
                },
            ] = saved.as_slice()
            && let Some(first) = next
            && first.head() == Some(("DB", "Mill"))
            && first.get("RememberMilled") == Some("True")
        {
            let kind = *kind;
            chain.effects = saved;
            let option = self.mill_for_life(first, kind);
            if option.is_none() {
                self.block("GenericChoice:unsupported counter-based mill");
            }
            return option;
        }
        // D-592. The sole player target is both the chooser
        // and recipient of damage. A branch that ends by clearing
        // its milled cards keeps the note local to this choice.
        let local_mill = what == "GenericChoice"
            && triggered
            && !self.memory
            && !self.in_effect
            && !self.in_delayed
            && saved.is_empty()
            && chain.noted_at.is_none()
            && chain.targets == [TargetFilter::Opponent]
            && chain.groups.is_empty()
            && next.is_some_and(|first| {
                first.head() == Some(("DB", "Mill"))
                    && first.get("RememberMilled") == Some("True")
                    && self.local_memory(first).0
            });
        if local_mill {
            self.memory = true;
        }
        let (mut ok, mut steps) = (next.is_some(), 0);
        while let Some(rec) = next {
            steps += 1;
            if steps > 32 {
                self.block("chain:too-long");
                ok = false;
                break;
            }
            // D-1106. The random choice is private to this final
            // attach instruction. No later instruction can read it.
            if what == "RollDice continuation"
                && triggered
                && rec.head() == Some(("DB", "ChoosePlayer"))
                && rec.get("Choices") == Some("Player.Opponent+!EnchantedBy")
            {
                if let Some(e) = self.attach_to_another_opponent(rec) {
                    chain.effects.push(e);
                } else {
                    self.block("ChoosePlayer:incomplete random Aura move");
                    ok = false;
                }
                break;
            }
            // D-984. The result is local to this continuation.
            if what == "RemoveCounter" && rec.head() == Some(("DB", "Cleanup")) {
                break;
            }
            match self.effect(rec, chain, triggered, "DB", false, false) {
                Some(Effect::Seq(v)) if v.is_empty() => {}
                Some(e) => chain.effects.push(e),
                None => ok = false,
            }
            next = match Self::continuation(rec) {
                None => None,
                Some(name) => {
                    let r = self.sub(name);
                    ok &= r.is_some();
                    r
                }
            };
        }
        let mut effects = std::mem::replace(&mut chain.effects, saved);
        when_you_do(&mut effects);
        if local_mill {
            self.memory = false;
            let valid = matches!(effects.as_slice(), [
                Effect::Note(mill),
                Effect::DealDamage {
                    to: TargetRef::Players(PlayerRef::Target(0)),
                    amount: Amount::NotedTotal(Measure::ManaValue),
                    by: DamageBy::This,
                },
            ] if matches!(**mill, Effect::Mill {
                who: PlayerRef::You, amount: Amount::Fixed(1..),
            }));
            if !valid || steps != 3 {
                self.block("GenericChoice:unsupported use of the milled cards");
                return None;
            }
            chain.noted_at = None;
        }
        // What a link records about the chain (a target slot, a moved target and its place in
        // `effects`, a note, the X and where it is first used, a countered spell) belongs to the
        // chain as a whole: a half that records any of it is not built.
        // CR 706.4. A roll's unconditional continuation may itself
        // target. This is the one mandatory target for the whole chain,
        // announced before the roll. A table row cannot add a target.
        let mut expected = before;
        let targeted_tally = what == "RollDice tallies"
            && self.in_spell
            && !triggered
            && !self.in_effect
            && !self.in_delayed
            && chain.targets == [TargetFilter::Creature]
            && chain.groups.is_empty()
            && matches!(
                effects.first(),
                Some(Effect::PutCounters {
                    what: ObjRef::Target(0),
                    ..
                })
            );
        if ((what == "RollDice continuation" && steps == 1) || targeted_tally)
            && expected.0 == 0
            && chain.targets.len() == 1
        {
            expected.0 = 1;
        }
        if state(chain) != expected {
            self.block(if what == "Branch" {
                "Branch:a half that targets, notes or sets X".to_string()
            } else {
                format!("{what}:an option that targets, notes or sets X")
            });
            return None;
        }
        if !ok {
            return None;
        }
        Some(if effects.len() == 1 {
            effects.remove(0)
        } else {
            Effect::Seq(effects)
        })
    }
}

#[test]
fn generic_choices_test_the_action_even_when_nested() {
    let option = Effect::CreateToken {
        token: "Test Discard Sacrifice Pay {".into(),
        count: Amount::Fixed(1),
        who: PlayerRef::You,
    };
    assert!(!may_require_payment(&option));
    let nested = Effect::May(Box::new(Effect::Seq(vec![option, Effect::SacrificeThis])));
    assert!(may_require_payment(&nested));
}
