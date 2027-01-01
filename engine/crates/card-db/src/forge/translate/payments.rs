//! Read payments during resolution and the actions that depend on them.

use super::{
    Chain, Rd, Record, Tx, card_type, draw_price, may_draw_then, positive_keyword_number,
    require_fields,
};
use card_model::{
    AbilityDef, Amount, Body, Cmp, Condition, DelayWindow, Effect, Mode, ObjRef, PlayerRef,
    TargetFilter, Trigger,
};

impl<'a> Tx<'a> {
    /// D-2485. One card and one chooser across the move and
    /// damage. Only a unanimous decline leaves the card on top.
    pub(super) fn offer_top_for_damage(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "PeekAndReveal"),
                ("PeekAmount", "1"),
                ("RevealValid", "Card"),
                ("ImprintRevealed", "True"),
                ("SubAbility", next),
            ],
        )?;
        let ask = self.sub(next)?;
        let choices = ask.get("Choices")?;
        let (accept, decline) = choices.split_once(',')?;
        let hand = ask.get("SubAbility")?;
        require_fields(
            ask,
            &[
                ("DB", "GenericChoice"),
                ("Defined", "Opponent"),
                ("TempRemember", "Chooser"),
                ("Choices", choices),
                ("ChoicePrompt", ask.get("ChoicePrompt")?),
                ("ConditionDefined", "Imprinted"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ1"),
                ("SubAbility", hand),
            ],
        )?;
        require_fields(self.sub(decline)?, &[("DB", "Cleanup")])?;
        let grave = self.sub(accept)?;
        let hit = grave.get("SubAbility")?;
        require_fields(
            grave,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Graveyard"),
                ("Defined", "Imprinted"),
                ("SubAbility", hit),
            ],
        )?;
        let hit = self.sub(hit)?;
        let value = hit.get("NumDmg")?;
        let clear = hit.get("SubAbility")?;
        require_fields(
            hit,
            &[
                ("DB", "DealDamage"),
                ("Defined", "Remembered"),
                ("NumDmg", value),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(hand)?,
            &[
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("ChangeValid", "Card"),
                ("DestinationZone", "Hand"),
                ("ConditionDefined", "Imprinted"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ1"),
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
        if self.svar(value)? != "Imprinted$CardManaCost"
            || !self.oracle_says("any opponent may have you put")
        {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::OfferTopForDamage,
        })
    }

    /// D-2471. The remembered player pays for the single revealed
    /// card. Exile forgets the paid card before the fallback move.
    pub(super) fn opponents_pay_to_exile(&mut self, first: &'a Record) -> Option<Mode> {
        let reveal = first.get("RepeatSubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Opponent"),
                ("StartingWith", "Opponent"),
                ("RepeatSubAbility", reveal),
            ],
        )?;
        let reveal = self.sub(reveal)?;
        let exile = reveal.get("SubAbility")?;
        require_fields(
            reveal,
            &[
                ("DB", "PeekAndReveal"),
                ("PeekAmount", "1"),
                ("NoPeek", "True"),
                ("RememberRevealed", "True"),
                ("SubAbility", exile),
            ],
        )?;
        let exile = self.sub(exile)?;
        let price = exile.get("UnlessCost")?;
        let value = price.strip_prefix("PayLife<")?.strip_suffix('>')?;
        let hand = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("UnlessCost", price),
                ("UnlessPayer", "Remembered"),
                ("UnlessSwitched", "True"),
                ("Defined", "Remembered"),
                ("Origin", "Library"),
                ("Destination", "Exile"),
                ("ForgetChanged", "True"),
                ("SubAbility", hand),
            ],
        )?;
        require_fields(
            self.sub(hand)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("ForgetChanged", "True"),
            ],
        )?;
        if self.svar(value)? != "Remembered$CardManaCost"
            || !self.oracle_says("pay life equal to that card's mana value")
        {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::OpponentsPayLifeToExileTop,
        })
    }

    /// D-2543. Verify the round counter, separate per-player
    /// accumulator and both resets before replacing the script loop.
    pub(super) fn life_rounds_for_tokens(&mut self, first: &'a Record) -> Option<Mode> {
        let start = first.get("RepeatSubAbility")?;
        let finish = first.get("SubAbility")?;
        let passes = first.get("RepeatCheckSVar")?;
        let total = first.get("RepeatSVarCompare")?.strip_prefix("LT")?;
        require_fields(
            first,
            &[
                ("SP", "Repeat"),
                ("RepeatSubAbility", start),
                ("RepeatCheckSVar", passes),
                ("RepeatSVarCompare", &format!("LT{total}")),
                ("SubAbility", finish),
            ],
        )?;
        if self.svar(passes)? != "Number$0"
            || self.svar(total)? != "PlayerCountPlayers$Amount"
            || self.svar("X")? != "Count$ChosenNumber"
        {
            return None;
        }
        let reset = self.sub(start)?;
        let each = reset.get("SubAbility")?;
        require_fields(
            reset,
            &[
                ("DB", "StoreSVar"),
                ("SVar", passes),
                ("Type", "Number"),
                ("Expression", "0"),
                ("SubAbility", each),
            ],
        )?;
        let each = self.sub(each)?;
        let choose = each.get("RepeatSubAbility")?;
        require_fields(
            each,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("StartingWith", "You"),
                ("RepeatSubAbility", choose),
            ],
        )?;
        let choose = self.sub(choose)?;
        let limit = choose.get("Max")?;
        let count = choose.get("SubAbility")?;
        require_fields(
            choose,
            &[
                ("DB", "ChooseNumber"),
                ("Defined", "Remembered"),
                ("Max", limit),
                ("ListTitle", choose.get("ListTitle")?),
                ("SubAbility", count),
            ],
        )?;
        if self.svar(limit)? != "PlayerCountRemembered$LifeTotal" {
            return None;
        }
        let count = self.sub(count)?;
        let store = count.get("SubAbility")?;
        let increment = format!("{passes}/Plus.1");
        require_fields(
            count,
            &[
                ("DB", "StoreSVar"),
                ("SVar", passes),
                ("Type", "CountSVar"),
                ("Expression", &increment),
                ("ConditionCheckSVar", "X"),
                ("ConditionSVarCompare", "EQ0"),
                ("SubAbility", store),
            ],
        )?;
        let store = self.sub(store)?;
        let declined = store.get("SubAbility")?;
        require_fields(
            store,
            &[
                ("DB", "StoreSVar"),
                ("SVar", "EachPlayer"),
                ("Type", "AdditiveForEach"),
                ("Expression", "X"),
                ("ConditionCheckSVar", "X"),
                ("UnlessCost", "PayLife<X>"),
                ("UnlessPayer", "Remembered"),
                ("UnlessSwitched", "True"),
                ("UnlessResolveSubs", "WhenNotPaid"),
                ("SubAbility", declined),
            ],
        )?;
        require_fields(
            self.sub(declined)?,
            &[
                ("DB", "StoreSVar"),
                ("SVar", passes),
                ("Type", "CountSVar"),
                ("Expression", &increment),
                ("ConditionCheckSVar", "X"),
                ("ConditionSVarCompare", "GE1"),
            ],
        )?;

        let finish = self.sub(finish)?;
        let make = finish.get("RepeatSubAbility")?;
        let clear = finish.get("SubAbility")?;
        require_fields(
            finish,
            &[
                ("DB", "RepeatEach"),
                ("ChangeZoneTable", "True"),
                ("RepeatSubAbility", make),
                ("RepeatPlayers", "Player"),
                ("SubAbility", clear),
            ],
        )?;
        let make = self.sub(make)?;
        let amount = make.get("TokenAmount")?;
        let token = make.get("TokenScript")?;
        require_fields(
            make,
            &[
                ("DB", "Token"),
                ("TokenAmount", amount),
                ("TokenScript", token),
                ("TokenOwner", "Remembered"),
            ],
        )?;
        if self.svar(amount)? != "PlayerCountRemembered$SVarAmount" {
            return None;
        }
        let clear = self.sub(clear)?;
        let cleanup = clear.get("SubAbility")?;
        require_fields(
            clear,
            &[
                ("DB", "StoreSVar"),
                ("SVar", passes),
                ("Type", "Number"),
                ("Expression", "0"),
                ("SubAbility", cleanup),
            ],
        )?;
        let cleanup = self.sub(cleanup)?;
        let zero = cleanup.get("RepeatSubAbility")?;
        require_fields(
            cleanup,
            &[
                ("DB", "RepeatEach"),
                ("RepeatSubAbility", zero),
                ("RepeatPlayers", "Player"),
            ],
        )?;
        require_fields(
            self.sub(zero)?,
            &[
                ("DB", "StoreSVar"),
                ("SVar", "EachPlayer"),
                ("Type", "Number"),
                ("Expression", "0"),
            ],
        )?;
        self.ordinary_token(token);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::LifeRoundsForTokens {
                token: token.into(),
            },
        })
    }

    /// CR 118.12, 603.8 (2026-11-06). A single self-exile followed
    /// by a check that this very object moved. No persistent link.
    pub(super) fn exile_self_for_life(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("Defined", "Self"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let gain = self.sub(next)?;
        let n = gain.get("LifeAmount")?;
        require_fields(
            gain,
            &[
                ("DB", "GainLife"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card.Self"),
                ("ConditionCompare", "GE1"),
                ("LifeAmount", n),
            ],
        )?;
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::IfDone {
                first: Box::new(Effect::Exile { what: ObjRef::This }),
                then: Box::new(Effect::GainLife {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(positive_keyword_number(n)?),
                }),
            },
        })
    }

    /// D-593. The chosen number is used for both a generic
    /// payment and its draw, bounded by the actual gain.
    pub(super) fn life_gain_payment(&mut self, first: &'a Record) -> Option<Mode> {
        let choose = Rd::new(first, "ChooseNumber");
        let draw = Rd::new(self.sub(choose.get("SubAbility")?)?, "Draw");
        choose.get("ListTitle");
        if !self.trig.player_is_you
            || self.trig.amount != Some("TriggerCount$LifeAmount")
            || choose.get("Defined") != Some("You")
            || choose.get("Min") != Some("0")
            || self.svar(choose.get("Max")?)? != "TriggerCount$LifeAmount"
            || draw.rec.head() != Some(("DB", "Draw"))
            || draw.get("Defined") != Some("You")
            || draw.get("UnlessSwitched") != Some("True")
            || draw.get("UnlessPayer") != Some("You")
            || draw.get("UnlessCost") != Some("X")
            || draw.get("NumCards") != Some("X")
            || self.svar("X")? != "Count$ChosenNumber"
            || !self.oracle_says("where x is less than or equal to the amount of life you gained")
        {
            return None;
        }
        for rd in [choose, draw] {
            rd.finish(&mut self.blockers);
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::May(Box::new(Effect::PayForLifeGainDraw)),
        })
    }

    /// D-2382. Only a single optional payment immediately followed
    /// by a matching draw for the same player.
    pub(super) fn mana_for_draw(&mut self, first: &'a Record, cost: &str) -> Option<Mode> {
        if self.optional_trigger || self.svar("X")? != "Count$xPaid" {
            return None;
        }
        require_fields(first, &[("AB", "Draw"), ("Cost", cost), ("NumCards", "X")])?;
        let mana = super::mana_cost(cost).ok()??;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::May(Box::new(Effect::PayManaForDraw(mana))),
        })
    }

    // D-1303. Read the entire price and the matching relative
    // reduction together. No other use of the announced quantity.
    pub(super) fn nonland_sacrifice_discount(&mut self, rec: &Record) -> Option<AbilityDef> {
        let cost = rec.get("Cost")?;
        let parts = cost.strip_suffix(" Sac<X/Permanent.nonLand/nonland permanent>")?;
        require_fields(
            rec,
            &[
                ("SP", "PermanentCreature"),
                ("Cost", cost),
                ("AdditionalDesc", rec.get("AdditionalDesc")?),
            ],
        )?;
        if parts != self.face.mana_cost.as_deref()?
            || self.face.abilities.len() != 1
            || self.face.statics.len() != 1
            || self.svar("X")? != "Count$xPaid"
        {
            return None;
        }
        require_fields(
            &self.face.statics[0],
            &[
                ("Mode", "ReduceCost"),
                ("ValidCard", "Card.Self"),
                ("Type", "Spell"),
                ("Amount", "X"),
                ("EffectZone", "All"),
                ("Relative", "True"),
            ],
        )?;
        Some(AbilityDef::SacrificeNonlandDiscount)
    }

    /// D-1395. The first N resolutions make a token. Later
    /// resolutions let the controller pay a chosen X for a separate
    /// trigger. All three instructions must agree on the cutoff.
    pub(super) fn later_payment(&mut self, first: &'a Record) -> Option<Mode> {
        let token = first.get("TokenScript")?;
        let times = first.get("ConditionCheckSVar")?;
        let cmp = first.get("ConditionSVarCompare")?;
        let n = cmp.strip_prefix("LE")?.parse::<u32>().ok()?;
        let next = first.get("SubAbility")?;
        if self.svar(times)? != "Count$ResolvedThisTurn" {
            return None;
        }
        require_fields(
            first,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("ConditionCheckSVar", times),
                ("ConditionSVarCompare", cmp),
                ("SubAbility", next),
            ],
        )?;
        let pick = self.sub(next)?;
        let pay = pick.get("SubAbility")?;
        let later = format!("GT{n}");
        let mut fields = vec![
            ("DB", "ChooseNumber"),
            ("ChooseAnyNumber", "True"),
            ("ConditionCheckSVar", times),
            ("ConditionSVarCompare", &later),
            ("SubAbility", pay),
        ];
        if let Some(title) = pick.get("ListTitle") {
            fields.push(("ListTitle", title));
        }
        require_fields(pick, &fields)?;
        let fee = self.sub(pay)?;
        let action = fee.get("Execute")?;
        let x = fee.get("UnlessCost")?;
        if x != "X" || self.svar(x)? != "Count$ChosenNumber" {
            return None;
        }
        require_fields(
            fee,
            &[
                ("DB", "ImmediateTrigger"),
                ("UnlessCost", x),
                ("UnlessPayer", "You"),
                ("UnlessSwitched", "True"),
                ("ConditionCheckSVar", times),
                ("ConditionSVarCompare", &later),
                ("Execute", action),
                ("RememberSVarAmount", x),
            ],
        )?;
        let hit = self.sub(action)?;
        let amount = hit.get("NumDmg")?;
        if self.svar(amount)? != "Count$TriggerRememberAmount" {
            return None;
        }
        require_fields(
            hit,
            &[
                ("DB", "DealDamage"),
                ("ValidTgts", hit.get("ValidTgts")?),
                ("NumDmg", amount),
            ],
        )?;
        let paid = self.delayed_tail(
            &Rd::new(fee, "ImmediateTrigger"),
            &mut Chain::default(),
            Trigger::Reflexive,
            DelayWindow::PaidX(None),
        )?;
        self.ordinary_token(token);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::IfElse {
                test: Condition::Compare {
                    amount: Amount::ResolvedThisTurn,
                    cmp: Cmp::AtMost,
                    n,
                },
                then: Box::new(Effect::CreateToken {
                    who: PlayerRef::You,
                    token: token.into(),
                    count: Amount::Fixed(1),
                }),
                otherwise: Box::new(Effect::May(Box::new(paid))),
            },
        })
    }

    /// D-338. A closed, private choice and loop. The cost represents the
    /// optional draw. The later instructions still run through replacements.
    pub(super) fn drawn_card_price(&mut self, first: &'a Record) -> Option<Mode> {
        let pick = Rd::new(first, "ChooseCard");
        let draw = draw_price(pick.get("Cost")?)?.parse::<u32>().ok()?;
        let count = pick.get("Amount")?.parse::<u8>().ok()?;
        if count == 0
            || !self.trig.player_is_you
            || !self.trig.is_player("TriggeredPlayer")
            || pick.get("ChoiceZone") != Some("Hand")
            || pick.get("Choices") != Some("Card.YouOwn+DrawnThisTurn")
            || pick.get("Mandatory") != Some("True")
        {
            return None;
        }
        let repeat = Rd::new(self.sub(pick.get("SubAbility")?)?, "RepeatEach");
        if repeat.rec.head() != Some(("DB", "RepeatEach"))
            || repeat.get("RepeatCards") != Some("Card.ChosenCard")
            || repeat.get("Zone") != Some("Hand")
            || repeat.get("ChooseOrder") != Some("True")
        {
            return None;
        }
        let put = Rd::new(self.sub(repeat.get("RepeatSubAbility")?)?, "ChangeZone");
        let life = put
            .get("UnlessCost")?
            .strip_prefix("PayLife<")?
            .strip_suffix('>')?
            .parse::<u32>()
            .ok()?;
        if put.rec.head() != Some(("DB", "ChangeZone"))
            || life == 0
            || life > i32::MAX as u32
            || put.get("Origin") != Some("Hand")
            || put.get("Destination") != Some("Library")
            || put.get("ChangeType") != Some("Card.ChosenCard")
            || put.get("UnlessPayer") != Some("TriggeredPlayer")
            || put.get("Mandatory") != Some("True")
            || put.get("NoReveal") != Some("True")
        {
            return None;
        }
        let end = Rd::new(self.sub(repeat.get("SubAbility")?)?, "Cleanup");
        if end.rec.head() != Some(("DB", "Cleanup")) || end.get("ClearChosenCard") != Some("True") {
            return None;
        }
        for rd in [pick, repeat, put, end] {
            rd.finish(&mut self.blockers);
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: may_draw_then(Amount::Fixed(draw), Effect::PayForDrawn { count, life }),
        })
    }

    /// A result binding owns the continuation that reads it.
    /// Do not enqueue that chain a second time.
    // D-1780, CR 118.12. The payment gates this instruction
    // independently of which side ran the previous instruction.
    pub(super) fn payment_follow_up(
        &mut self,
        rec: &'a Record,
        effect: &mut Effect,
        chain: &Chain,
        triggered: bool,
    ) -> Option<()> {
        let Effect::Pay { paid, unpaid, .. } = effect else {
            return None;
        };
        let branch = match rec.get("UnlessResolveSubs")? {
            "WhenPaid" => paid,
            "WhenNotPaid" => unpaid,
            _ => return None,
        };
        let tail = self.sub(Self::continuation(rec)?)?;
        if rec.get("UnlessCost").is_none()
            || !matches!(rec.get("UnlessSwitched"), None | Some("True"))
            || [
                "Cost",
                "UnlessCost",
                "UnlessPayer",
                "UnlessSwitched",
                "SubAbility",
            ]
            .iter()
            .any(|key| tail.get(key).is_some())
        {
            return None;
        }
        // A final, independent instruction with no additional targets.
        // Keep any X the parent has already bound. Evaluate a new X
        // only when the branch runs, after the preceding effect.
        let mut local = Chain {
            x: chain.x.clone(),
            ..Chain::default()
        };
        let then = self.effect(tail, &mut local, triggered, "DB", false, false)?;
        if !local.targets.is_empty()
            || !local.effects.is_empty()
            || local.noted_at.is_some()
            || local.refers_to_targets.get()
            || matches!(&then, Effect::Seq(v) if v.is_empty())
        {
            return None;
        }
        let mut seq = Vec::new();
        if !matches!(branch.as_ref(), Effect::Seq(v) if v.is_empty()) {
            seq.push(std::mem::replace(branch.as_mut(), Effect::Seq(vec![])));
        }
        if chain.x.is_none()
            && let Some((_, amount)) = local.x
        {
            seq.push(Effect::SetX(amount));
        }
        **branch = if seq.is_empty() {
            then
        } else {
            seq.push(then);
            Effect::Seq(seq)
        };
        Some(())
    }

    /// D-2300. Both loops bind the same player and the same pool.
    /// Accept only a cost of X times the size of that player's selection.
    pub(super) fn pay_x_life_to_keep(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.has_x_cost || self.svar("X")? != "Count$xPaid" {
            return None;
        }
        let select = first.get("RepeatSubAbility")?;
        let payers = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", select),
                ("SubAbility", payers),
            ],
        )?;
        let select = self.sub(select)?;
        let choices = select.get("Choices")?;
        let ty = choices.strip_suffix(".RememberedPlayerCtrl")?;
        let kind = card_type(ty).filter(|k| card_model::KeepByType::PERMANENT_TYPES.contains(k))?;
        require_fields(
            select,
            &[
                ("DB", "ChooseCard"),
                ("Defined", "Remembered"),
                ("Choices", choices),
                ("MinAmount", "0"),
                ("Amount", &format!("Count$Valid {choices}")),
                ("RememberChosen", "True"),
            ],
        )?;
        let payers = self.sub(payers)?;
        let pay = payers.get("RepeatSubAbility")?;
        let sacrifice = payers.get("SubAbility")?;
        require_fields(
            payers,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("LoseLifeMap", "True"),
                ("RepeatSubAbility", pay),
                ("SubAbility", sacrifice),
            ],
        )?;
        let pay = self.sub(pay)?;
        let cost = pay.get("UnlessCost")?;
        require_fields(
            pay,
            &[
                ("DB", "Pump"),
                ("ForgetObjects", &format!("Valid {choices}")),
                ("UnlessCost", cost),
                ("UnlessPayer", "Remembered"),
            ],
        )?;
        let variable = cost.strip_prefix("PayLife<")?.strip_suffix('>')?;
        let count = self.svar(variable)?.strip_prefix("SVar$X/Times.")?;
        if self.svar(count)? != format!("Count$Valid {choices}+IsRemembered") {
            return None;
        }
        let sacrifice = self.sub(sacrifice)?;
        let clear = sacrifice.get("SubAbility")?;
        require_fields(
            sacrifice,
            &[
                ("DB", "SacrificeAll"),
                ("ValidCards", &format!("{ty}.!IsRemembered")),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::PayXLifeToKeep(kind),
        })
    }

    /// CR 101.4, 118.12. Repeat a group of unless choices. The two
    /// payments must lead to exactly the same loss as the fallback.
    pub(super) fn repeated_payments(&mut self, first: &'a Record) -> Option<Mode> {
        let repeat = first.get("RepeatSubAbility")?;
        let times = first.get("MaxRepeat")?;
        require_fields(
            first,
            &[
                ("SP", "Repeat"),
                ("MaxRepeat", times),
                ("RepeatSubAbility", repeat),
            ],
        )?;
        if self.svar(times)? != "Count$xPaid" {
            return None;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RepeatedPayments {
                life: self.repeated_payment_loss(repeat)?,
            },
        })
    }

    // D-1303. Complete the counter event before evaluating the
    // repeat count. A replacement can change the resulting count.
    pub(super) fn counter_payments(&mut self, first: &'a Record) -> Option<Mode> {
        let kind = first.get("CounterType")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "PutCounter"),
                ("CounterType", kind),
                ("CounterNum", "1"),
                ("SubAbility", next),
            ],
        )?;
        let loop_ = self.sub(next)?;
        let repeat = loop_.get("RepeatSubAbility")?;
        let times = loop_.get("MaxRepeat")?;
        require_fields(
            loop_,
            &[
                ("DB", "Repeat"),
                ("MaxRepeat", times),
                ("RepeatSubAbility", repeat),
            ],
        )?;
        if self.svar(times)?.strip_prefix("Count$CardCounters.")? != kind {
            return None;
        }
        let kind = self.counter_kind(Some(kind))?;
        let life = self.repeated_payment_loss(repeat)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::PutCounters {
                    what: ObjRef::This,
                    kind,
                    count: Amount::Fixed(1),
                },
                Effect::PaymentsPerCounter { kind, life },
            ]),
        })
    }

    fn repeated_payment_loss(&mut self, repeat: &'a str) -> Option<u32> {
        let choose = self.sub(repeat)?;
        self.payment_round(choose)
    }

    pub(super) fn payment_round(&mut self, choose: &'a Record) -> Option<u32> {
        let choices = choose.get("Choices")?;
        let fallback = choose.get("FallbackAbility")?;
        require_fields(
            choose,
            &[
                ("DB", "GenericChoice"),
                ("Defined", "Opponent"),
                ("TempRemember", "Chooser"),
                ("Choices", choices),
                ("FallbackAbility", fallback),
            ],
        )?;
        self.loss_unless_payment(choices, fallback, "Remembered")
    }

    /// D-835. The Pump solely names a player. The two choices
    /// and the fallback must concern that one player.
    pub(super) fn targeted_payment(&mut self, first: &'a Record) -> Option<Mode> {
        let sub = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "Pump"),
                ("Cost", first.get("Cost")?),
                ("ValidTgts", "Player"),
                ("SubAbility", sub),
            ],
        )?;
        let choose = self.sub(sub)?;
        let choices = choose.get("Choices")?;
        let fallback = choose.get("FallbackAbility")?;
        require_fields(
            choose,
            &[
                ("DB", "GenericChoice"),
                ("Defined", "Targeted"),
                ("Choices", choices),
                ("FallbackAbility", fallback),
            ],
        )?;
        Some(Mode {
            targets: vec![TargetFilter::Player],
            groups: Vec::new(),
            effect: Effect::LossUnlessPayment {
                who: PlayerRef::Target(0),
                life: self.loss_unless_payment(choices, fallback, "Targeted")?,
            },
        })
    }

    fn loss_unless_payment(
        &mut self,
        choices: &'a str,
        fallback: &'a str,
        payer: &str,
    ) -> Option<u32> {
        let loss = self.sub(fallback)?;
        let amount = loss.get("LifeAmount")?;
        require_fields(
            loss,
            &[
                ("DB", "LoseLife"),
                ("Defined", payer),
                ("LifeAmount", amount),
            ],
        )?;
        let mut costs = Vec::new();
        for name in choices.split(',') {
            let payment = self.sub(name.trim())?;
            let cost = payment.get("UnlessCost")?;
            require_fields(
                payment,
                &[
                    ("DB", "LoseLife"),
                    ("Defined", payer),
                    ("LifeAmount", amount),
                    ("UnlessCost", cost),
                    ("UnlessPayer", payer),
                ],
            )?;
            costs.push(cost);
        }
        costs.sort_unstable();
        if costs
            != [
                "Discard<1/Card>",
                "Sac<1/Permanent.nonLand/nonland permanent>",
            ]
        {
            return None;
        }
        positive_keyword_number(amount)
    }

    /// D-1770. A final, optional energy payment whose amount is
    /// copied into both characteristics of the resulting token.
    pub(super) fn pay_energy_for_token(&mut self, rec: &'a Record) -> Option<Effect> {
        let next = rec.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChooseNumber"),
            ("Max", "Count$YourCountersEnergy"),
            ("SubAbility", next),
        ];
        if let Some(title) = rec.get("ListTitle") {
            fields.push(("ListTitle", title));
        }
        require_fields(rec, &fields)?;
        let make = self.sub(next)?;
        let token = make.get("TokenScript")?;
        let var = make.get("ConditionCheckSVar")?;
        let cost = make.get("UnlessCost")?;
        if !matches!(var, "X" | "Y")
            || self.svar(var)? != "Count$ChosenNumber"
            || cost != format!("Mandatory PayEnergy<{var}>")
            || !self.known.sized_tokens.contains(token)
            || self.known.aura_tokens.contains(token)
        {
            return None;
        }
        require_fields(
            make,
            &[
                ("DB", "Token"),
                ("ConditionCheckSVar", var),
                ("UnlessCost", cost),
                ("UnlessPayer", "You"),
                ("UnlessSwitched", "True"),
                ("TokenScript", token),
                ("TokenPower", var),
                ("TokenToughness", var),
            ],
        )?;
        self.token_script(token);
        Some(Effect::PayEnergyForToken {
            token: token.into(),
        })
    }

    /// D-2185. The parent chooses the target for its child. The
    /// energy grant itself goes to the spell controller.
    pub(super) fn energy_return(&mut self, first: &'a Record) -> Option<Mode> {
        let n = first.get("CounterNum")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "PutCounter"),
                ("Defined", "You"),
                ("CounterType", "ENERGY"),
                ("CounterNum", n),
                ("ValidTgts", "Artifact.YouOwn,Creature.YouOwn"),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("TgtZone", "Graveyard"),
                ("SubAbility", next),
            ],
        )?;
        let offer = self.sub(next)?;
        let price = offer.get("UnlessCost")?;
        let var = price.strip_prefix("PayEnergy<")?.strip_suffix('>')?;
        if self.svar(var)? != "Targeted$CardManaCost" {
            return None;
        }
        require_fields(
            offer,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Targeted"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("UnlessCost", price),
                ("UnlessPayer", "You"),
                ("UnlessSwitched", "True"),
            ],
        )?;
        Some(Mode::return_for_energy(positive_keyword_number(n)?))
    }

    /// D-816. Both follow-up instructions require a successful exchange.
    pub(super) fn exchange_for_energy(&mut self, rec: &'a Record) -> Option<Body> {
        let valid = rec.get("ValidTgts")?;
        if !matches!(
            valid,
            "Creature" | "Creature.OppCtrl" | "Creature.YouDontCtrl"
        ) {
            return None;
        }
        let next = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("DB", "ExchangeControl"),
                ("Defined", "Self"),
                ("ValidTgts", valid),
                ("RememberExchanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let add = self.sub(next)?;
        let num = add.get("CounterNum")?;
        let grant = num.parse::<u32>().ok().filter(|&n| n > 0)?;
        let next = add.get("SubAbility")?;
        require_fields(
            add,
            &[
                ("DB", "PutCounter"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("Defined", "You"),
                ("CounterType", "ENERGY"),
                ("CounterNum", num),
                ("SubAbility", next),
            ],
        )?;
        let sacrifice = self.sub(next)?;
        let price = sacrifice.get("UnlessCost")?;
        let var = price.strip_prefix("PayEnergy<")?.strip_suffix('>')?;
        if self.svar(var)? != "Targeted$CardManaCost" {
            return None;
        }
        let next = sacrifice.get("SubAbility")?;
        require_fields(
            sacrifice,
            &[
                ("DB", "SacrificeAll"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("Defined", "Targeted"),
                ("UnlessCost", price),
                ("UnlessPayer", "You"),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(next)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let mut chain = Chain::default();
        self.target_slots_of(valid, 1, 1, &mut chain, false, false)?;
        Some(Body::Effect(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::ExchangeForEnergy { grant },
        }))
    }
}
