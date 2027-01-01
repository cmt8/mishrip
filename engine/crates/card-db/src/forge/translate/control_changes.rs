//! Translate temporary changes of control, exchanges and instructions
//! that refer to the objects whose controller changed.

use super::{Record, Tx, require_fields};
use card_model::{AbilityDef, Amount, Cmp, Condition, Effect, Mode, ObjRef, TargetFilter};

impl<'a> Tx<'a> {
    /// CR 602.2b, 608.2b–d. The permanent is the only target.
    /// Preserve which side of the draw the recipient is chosen on.
    pub(super) fn draw_and_give_target(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::{Measure, OpponentAction, PlayerRef};
        let give = Effect::ChooseOpponent(OpponentAction::GainControlOfTarget);
        let draw = |amount| Effect::Draw {
            who: PlayerRef::You,
            amount,
        };
        let next = first.get("SubAbility")?;
        let (filter, steps) = match first.head()? {
            ("AB", "ChoosePlayer") => {
                let mut fields = vec![
                    ("AB", "ChoosePlayer"),
                    ("Cost", first.get("Cost")?),
                    ("Choices", "Player.Other"),
                    ("SubAbility", next),
                ];
                if let Some(label) = first.get("ChoiceTitle") {
                    fields.push(("ChoiceTitle", label));
                }
                require_fields(first, &fields)?;
                let move_to = self.sub(next)?;
                let filter = move_to.get("ValidTgts")?;
                let after = move_to.get("SubAbility")?;
                require_fields(
                    move_to,
                    &[
                        ("DB", "GainControl"),
                        ("NewController", "Player.Chosen"),
                        ("ValidTgts", filter),
                        ("SubAbility", after),
                    ],
                )?;
                require_fields(self.sub(after)?, &[("DB", "Draw")])?;
                (filter, vec![give, draw(Amount::Fixed(1))])
            }
            ("SP", "Pump") => {
                let filter = first.get("ValidTgts")?;
                require_fields(
                    first,
                    &[("SP", "Pump"), ("ValidTgts", filter), ("SubAbility", next)],
                )?;
                let take = self.sub(next)?;
                let x = take.get("NumCards")?;
                let choose = take.get("SubAbility")?;
                require_fields(
                    take,
                    &[("DB", "Draw"), ("NumCards", x), ("SubAbility", choose)],
                )?;
                if self.svar(x)? != "Targeted$CardManaCost" {
                    return None;
                }
                let choose = self.sub(choose)?;
                let transfer = choose.get("SubAbility")?;
                let mut fields = vec![
                    ("DB", "ChoosePlayer"),
                    ("Defined", "You"),
                    ("Choices", "Player.Opponent"),
                    ("SubAbility", transfer),
                ];
                if let Some(label) = choose.get("ChoiceTitle") {
                    fields.push(("ChoiceTitle", label));
                }
                require_fields(choose, &fields)?;
                require_fields(
                    self.sub(transfer)?,
                    &[
                        ("DB", "GainControl"),
                        ("NewController", "Player.Chosen"),
                        ("Defined", "Targeted"),
                    ],
                )?;
                (
                    filter,
                    vec![
                        draw(Amount::OfTarget {
                            slot: 0,
                            what: Measure::ManaValue,
                        }),
                        give,
                    ],
                )
            }
            _ => return None,
        };
        let selected = self.permanent_selector(filter)?;
        if selected.controller != card_model::Who::You {
            return None;
        }
        Some(Mode {
            targets: vec![TargetFilter::Permanent(vec![selected])],
            groups: vec![],
            effect: Effect::Seq(steps),
        })
    }

    /// CR 611.2c. The attack restriction concerns all your creatures,
    /// the sacrifice restriction only the group whose control changed.
    pub(super) fn borrow_opponent_creatures(&mut self, first: &'a Record) -> Option<Mode> {
        if self.permanent()
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.oracle_says("you can't attack that player this turn")
            || !self.oracle_says("you can't sacrifice those creatures this turn")
        {
            return None;
        }
        let effect = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "GainControl"),
                ("ValidTgts", "Opponent"),
                ("AllValid", "Creature.TargetedPlayerCtrl"),
                ("AddKWs", "Haste"),
                ("Untap", "True"),
                ("NewController", "You"),
                ("LoseControl", "EOT"),
                ("RememberControlled", "True"),
                ("SubAbility", effect),
            ],
        )?;
        let effect = self.sub(effect)?;
        let rules = effect.get("StaticAbilities")?;
        let cleanup = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "TargetedPlayer & RememberedCard"),
                ("StaticAbilities", rules),
                ("SubAbility", cleanup),
            ],
        )?;
        let (sacrifice, attack) = rules.split_once(',')?;
        require_fields(
            self.sub(sacrifice)?,
            &[
                ("Mode", "CantSacrifice"),
                ("ValidCard", "Card.IsRemembered+YouCtrl"),
            ],
        )?;
        require_fields(
            self.sub(attack)?,
            &[
                ("Mode", "CantAttack"),
                ("ValidCard", "Creature.YouCtrl"),
                ("Target", "Player.IsRemembered"),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let attack = self.granted.len() as u16;
        self.granted.push(card_model::player_attack_restriction());
        let sacrifice = self.granted.len() as u16;
        self.granted
            .push(AbilityDef::CantSacrifice { equipped: false });
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::BorrowOpponentCreatures { attack, sacrifice },
        })
    }

    /// D-2802. CR 118.12, 603.3a. The recipient must be able to
    /// take control. The entire payoff belongs to the original
    /// trigger controller and reads the original damage amount.
    pub(super) fn give_to_damaged_player(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::PlayerRef;
        if !self.permanent()
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.trig.is_player("TriggeredTarget")
            || self.trig.amount != Some("TriggerCount$DamageAmount")
        {
            return None;
        }
        let mut next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "GainControl"),
                ("Defined", "Self"),
                ("NewController", "TriggeredTarget"),
                ("RememberControlled", "True"),
                ("SubAbility", next),
            ],
        )?;
        let mut effects = Vec::new();
        let who = PlayerRef::You;
        loop {
            let step = self.sub(next)?;
            if require_fields(step, &[("DB", "Cleanup"), ("ClearRemembered", "True")]).is_some() {
                break;
            }
            if effects.len() >= 32 {
                return None;
            }
            next = step.get("SubAbility")?;
            let api = step.get("DB")?;
            let mut fields = vec![
                ("DB", api),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "GE1"),
                ("SubAbility", next),
            ];
            let amount = Amount::TriggeringAmount;
            let (key, effect) = match api {
                "Draw" => ("NumCards", Effect::Draw { who, amount }),
                "LoseLife" => {
                    fields.push(("Defined", "You"));
                    ("LifeAmount", Effect::LoseLife { who, amount })
                }
                "Token" => {
                    let script = step.get("TokenScript")?;
                    fields.push(("TokenScript", script));
                    self.ordinary_token(script);
                    let token = script.into();
                    let count = amount;
                    let effect = if step.get("TokenTapped").is_some() {
                        fields.push(("TokenTapped", "True"));
                        Effect::CreateTappedToken { token, count, who }
                    } else {
                        Effect::CreateToken { token, count, who }
                    };
                    ("TokenAmount", effect)
                }
                _ => return None,
            };
            let n = step.get(key)?;
            if self.svar(n) != self.trig.amount {
                return None;
            }
            fields.push((key, n));
            require_fields(step, &fields)?;
            effects.push(effect);
        }
        if effects.is_empty() {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::GiveControlToTriggeringPlayer)),
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::Noted(Vec::new()),
                        cmp: Cmp::AtLeast,
                        n: 1,
                    },
                    then: Box::new(Effect::Seq(effects)),
                },
            ]),
        })
    }

    /// D-1388. Keep the gain of control as the decision and note
    /// exactly that object. An impossible transfer also falls back.
    pub(super) fn lend_or_transform(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.permanent() || !self.trig.is_player("TriggeredPlayer") {
            return None;
        }
        let goad = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "GainControl"),
                ("Optional", "True"),
                ("NewController", "TriggeredPlayer"),
                ("LoseControl", "EOT"),
                ("Untap", "True"),
                ("RememberControlled", "True"),
                ("SubAbility", goad),
            ],
        )?;
        let goad = self.sub(goad)?;
        let rule = goad.get("SubAbility")?;
        require_fields(
            goad,
            &[
                ("DB", "Goad"),
                ("Defined", "Remembered"),
                ("SubAbility", rule),
            ],
        )?;
        let rule = self.sub(rule)?;
        let prevent = rule.get("StaticAbilities")?;
        let change = rule.get("SubAbility")?;
        require_fields(
            rule,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Remembered"),
                ("ForgetOnMoved", "Battlefield"),
                ("EffectOwner", "TriggeredPlayer"),
                ("StaticAbilities", prevent),
                ("SubAbility", change),
            ],
        )?;
        require_fields(
            self.sub(prevent)?,
            &[
                ("Mode", "CantSacrifice"),
                ("ValidCard", "Card.IsRemembered"),
            ],
        )?;
        let change = self.sub(change)?;
        let clear = change.get("SubAbility")?;
        require_fields(
            change,
            &[
                ("DB", "SetState"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ0"),
                ("Mode", "Transform"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let index = self.granted.len() as u16;
        self.granted
            .push(AbilityDef::CantSacrifice { equipped: false });
        let accept = Effect::Seq(vec![
            Effect::Note(Box::new(Effect::LendToTriggeringPlayer)),
            Effect::Untap { what: ObjRef::This },
            Effect::Goad { what: ObjRef::This },
            Effect::Lasting {
                abilities: vec![index],
                about: Some(ObjRef::This),
                until_end_of_turn: true,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        ]);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::May(Box::new(accept)),
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::Noted(Vec::new()),
                        cmp: Cmp::Exactly,
                        n: 0,
                    },
                    then: Box::new(Effect::Transform { what: ObjRef::This }),
                },
            ]),
        })
    }

    /// D-775. Untap the exact creature that got the control
    /// effect. The condition and memory cannot be reused.
    pub(super) fn lend_equipped(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.equipment || !self.trig.is_player("TriggeredPlayer") {
            return None;
        }
        let untap = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "GainControl"),
                ("Defined", "Equipped"),
                ("NewController", "TriggeredPlayer"),
                ("LoseControl", "EOT"),
                ("RememberControlled", "True"),
                ("SubAbility", untap),
            ],
        )?;
        let next = self.sub(untap)?;
        let end = next.get("SubAbility")?;
        require_fields(
            next,
            &[
                ("DB", "Untap"),
                ("Defined", "Equipped"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Creature"),
                ("ConditionCompare", "GE1"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::LendEquippedCreature,
        })
    }

    /// D-1573. The reciprocal gain clauses use the same
    /// group determined by the two prior controllers. The second
    /// excludes the first group even after the first changes hands.
    pub(super) fn temporary_control_groups(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        let filter = first.get("ValidCards")?;
        if !matches!(filter, "Creature" | "Artifact" | "Land" | "Permanent") {
            return None;
        }
        require_fields(
            first,
            &[
                ("SP", "UntapAll"),
                ("ValidTgts", "Opponent"),
                ("Defined", "TargetedAndYou"),
                ("ValidCards", filter),
                ("SubAbility", next),
            ],
        )?;
        let take = self.sub(next)?;
        let give = self.sub(take.get("SubAbility")?)?;
        let haste = take.get("AddKWs") == Some("Haste");
        for (link, suffix, recipient, remember) in [
            (take, "TargetedPlayerCtrl", "You", true),
            (give, "!IsRemembered+YouCtrl", "Targeted", false),
        ] {
            let scope = format!("{filter}.{suffix}");
            let mut fields = vec![
                ("DB", "GainControl"),
                ("AllValid", scope.as_str()),
                ("NewController", recipient),
                ("LoseControl", "EOT"),
                ("SubAbility", link.get("SubAbility")?),
            ];
            if remember {
                fields.push(("RememberControlled", "True"));
            }
            if haste {
                fields.push(("AddKWs", "Haste"));
            }
            require_fields(link, &fields)?;
        }
        require_fields(
            self.sub(give.get("SubAbility")?)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let what = self.permanent_selector(filter)?;
        Some(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::TapControlled {
                    player: 0,
                    what: what.clone(),
                    action: card_model::TapAction::UntapBoth,
                },
                Effect::TradeControlForTurn {
                    player: 0,
                    what,
                    haste,
                },
            ]),
        })
    }

    // D-1320. Recognize the two independent remembered objects and
    // the entire chain of complementary comparison and payment branches.
    pub(super) fn exchange_artifact(&mut self, first: &'a Record) -> Option<Mode> {
        let start = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Sacrifice"),
                ("SacValid", "Artifact"),
                ("RememberSacrificed", "True"),
                ("SubAbility", start),
            ],
        )?;
        let init = self.sub(start)?;
        let credit = init.get("SVar")?;
        let store = init.get("SubAbility")?;
        require_fields(
            init,
            &[
                ("DB", "StoreSVar"),
                ("SVar", credit),
                ("Type", "Number"),
                ("Expression", "-1"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ0"),
                ("SubAbility", store),
            ],
        )?;
        let measure = self.sub(store)?;
        let value = measure.get("Expression")?;
        let clear = measure.get("SubAbility")?;
        require_fields(
            measure,
            &[
                ("DB", "StoreSVar"),
                ("SVar", credit),
                ("Type", "Calculate"),
                ("Expression", value),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "GE1"),
                ("SubAbility", clear),
            ],
        )?;
        let clean = self.sub(clear)?;
        let search = clean.get("SubAbility")?;
        require_fields(
            clean,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("SubAbility", search),
            ],
        )?;
        let find = self.sub(search)?;
        let compare = find.get("SubAbility")?;
        require_fields(
            find,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Library"),
                ("ChangeType", "Artifact"),
                ("ChangeNum", "1"),
                ("RememberChanged", "True"),
                ("ConditionCheckSVar", credit),
                ("ConditionSVarCompare", "GE0"),
                ("SubAbility", compare),
            ],
        )?;
        let cheap = self.sub(compare)?;
        let pay = cheap.get("SubAbility")?;
        let common = [
            ("DB", "ChangeZone"),
            ("Origin", "Library"),
            ("NoLooking", "True"),
            ("Mandatory", "True"),
            ("Defined", "Remembered"),
            ("ChangeNum", "1"),
            ("ConditionCheckSVar", credit),
        ];
        let ge = format!("GE{value}");
        let lt = format!("LT{value}");
        let mut fields = common.to_vec();
        fields.extend([
            ("Destination", "Battlefield"),
            ("ConditionSVarCompare", ge.as_str()),
            ("SubAbility", pay),
        ]);
        require_fields(cheap, &fields)?;
        let expensive = self.sub(pay)?;
        let x = expensive.get("UnlessCost")?;
        let fail = expensive.get("SubAbility")?;
        if self.svar(credit)? != "Number$0"
            || self.svar(value)? != "RememberedLKI$CardManaCost"
            || self.svar(x)? != format!("SVar${value}/Minus.{credit}")
        {
            return None;
        }
        let mut extra = common.to_vec();
        extra.extend([
            ("ConditionSVarCompare", lt.as_str()),
            ("ConditionDefined", "Remembered"),
            ("ConditionPresent", "Card"),
            ("ConditionCompare", "GE1"),
        ]);
        let mut paid = extra.clone();
        paid.extend([
            ("Destination", "Battlefield"),
            ("UnlessCost", x),
            ("UnlessPayer", "You"),
            ("UnlessSwitched", "True"),
            ("UnlessResolveSubs", "WhenNotPaid"),
            ("SubAbility", fail),
        ]);
        require_fields(expensive, &paid)?;
        extra.push(("Destination", "Graveyard"));
        require_fields(self.sub(fail)?, &extra)?;
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::ExchangeArtifact,
        })
    }
}
