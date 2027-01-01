//! Trigger costs and modes which consume their first instruction immediately.

use super::super::{Chain, ExileChoice, ModeInput, Named, Rd, Tx, draw_price, require_fields};
use super::{ChainPayment, PendingChain};
use card_model::{
    Amount, CardType, Cost, CounterKind, Effect, Mode, ObjRef, PlayerRef, Selector, TargetFilter,
    Who,
};
use core::ops::ControlFlow::{self, Break, Continue};

impl<'a> Tx<'a> {
    /// Some payment records describe an entire mode. Otherwise keep
    /// the price, first unconsumed record and expected root together.
    pub(super) fn start_chain<'r>(
        &mut self,
        input: ModeInput<'a, 'r>,
        chain: &mut Chain,
    ) -> Option<ControlFlow<Mode, PendingChain<'a, 'r>>> {
        let ModeInput {
            first,
            triggered,
            root,
            priced_mode,
        } = input;
        let mut kind = root;

        let mut payment = ChainPayment::None;
        if triggered
            && root == "DB"
            && first.head().map(|h| h.0) == Some("AB")
            && let Some(text) = first.get("Cost")
        {
            kind = "AB";
            // CR 107.3f. This payment owns X. Do not reuse an
            // announced X from the triggering action.
            if text.starts_with("X ") && first.head() == Some(("AB", "Draw")) {
                let mode = self.mana_for_draw(first, text);
                if mode.is_none() {
                    self.block("trigger:unsupported X mana payment and draw");
                }
                return mode.map(Break);
            }
            // D-1594. Both amounts read the same creature from the
            // resolution cost. The second choice follows the entire draw.
            if first.head() == Some(("AB", "Draw"))
                && (text == "Sac<1/Creature.SaddledThisTurn>"
                    || text.starts_with("Sac<1/Creature.SaddledThisTurn/"))
            {
                let mode = self.rider_draw(first, text);
                if mode.is_none() {
                    self.block("trigger:unsupported saddle payment and draw");
                }
                return mode.map(Break);
            }
            // D-1165. Keep this result scoped to the payment and
            // read the number actually discarded after replacements.
            if matches!(text, "Discard<0/Hand>" | "Discard<1/Hand>")
                && first.head() == Some(("AB", "Draw"))
                && let Some(key) = first.get("NumCards")
                && self.face.svars.get(key).map(String::as_str) == Some("Discarded$Amount")
            {
                let rd = Rd::new(first, "discard payment redraw");
                rd.get("Cost");
                self.svar(rd.get("NumCards")?)?;
                if !matches!(rd.get("Defined"), None | Some("You")) {
                    self.block("trigger:discard payment needs the same drawer");
                    return None;
                }
                rd.finish(&mut self.blockers);
                return Some(Break(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::Pay {
                        who: PlayerRef::You,
                        cost: self.resolution_cost(text)?,
                        paid: Box::new(Effect::Draw {
                            who: PlayerRef::You,
                            amount: Amount::Outcome(card_model::Outcome::HandDiscards),
                        }),
                        unpaid: Box::new(Effect::Seq(Vec::new())),
                    },
                }));
            }
            // CR 118.12 and 608.2c. The same resolved price is used
            // for all tokens created by the paid instruction.
            if text == "PayLife<X>" && first.head() == Some(("AB", "Token")) {
                let mode = self.life_token(first);
                if mode.is_none() {
                    self.block("trigger:unsupported payment for a token");
                }
                return mode.map(Break);
            }
            // CR 118.12. Determine X before offering the life
            // payment and use the same value for the draw.
            if text == "PayLife<X>"
                && first.head() == Some(("AB", "Draw"))
                && !self.optional_trigger
            {
                let rd = Rd::new(first, "triggered life payment");
                rd.get("Cost");
                let own = matches!(rd.get("Defined"), None | Some("You"));
                let x = rd.get("NumCards") == Some("X");
                rd.finish(&mut self.blockers);
                if !own || !x {
                    self.block("trigger:life payment draw amount or player");
                    return None;
                }
                let amount = match self.svar("X")? {
                    // CR 107.3f. The payment itself sets the draw
                    // amount. X is not chosen on announcement.
                    "Count$xPaid"
                        if !self.has_x_cost
                            && self.trig.player_is_you
                            && self.granting == 0
                            && !self.in_delayed
                            && !self.in_effect
                            && self.oracle_says(
                                "you may pay any amount of life. if you do, draw that many cards",
                            ) =>
                    {
                        return Some(Break(Mode {
                            targets: Vec::new(),
                            groups: Vec::new(),
                            effect: Effect::May(Box::new(Effect::PayLifeForDraw)),
                        }));
                    }
                    "TriggerCount$LifeAmount"
                        if self.trig.amount == Some("TriggerCount$LifeAmount")
                            && self.trig.player_is_you =>
                    {
                        Amount::TriggeringAmount
                    }
                    "TriggeredCard$CardPower"
                        if self.trig.left
                            && matches!(self.trig.named("TriggeredCard"), Some(Named::It)) =>
                    {
                        Amount::TriggeringPower
                    }
                    "PlayerCountRegisteredOpponents$HasPropertywasDealtCombatDamageThisTurn" => {
                        Amount::OpponentsDealtCombatDamage
                    }
                    _ => {
                        self.block("trigger:unsupported life payment amount");
                        return None;
                    }
                };
                let effect = Effect::Seq(vec![
                    Effect::SetX(amount),
                    Effect::Pay {
                        who: PlayerRef::You,
                        cost: Cost {
                            life_x: true,
                            ..Default::default()
                        },
                        paid: Box::new(Effect::Draw {
                            who: PlayerRef::You,
                            amount: Amount::X,
                        }),
                        unpaid: Box::new(Effect::Seq(Vec::new())),
                    },
                ]);
                return Some(Break(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect,
                }));
            }
            if let Some(n) = draw_price(text) {
                let amount = self.amount(n, chain)?;
                payment = ChainPayment::Draw(amount);
            } else if text.starts_with("Mana<") && first.head() == Some(("AB", "ImmediateTrigger"))
            {
                let mode = self.repeated_payment_modes(first);
                if mode.is_none() {
                    self.block("trigger:unsupported repeated payment or mode count");
                }
                return mode.map(Break);
            } else if text == "X" && first.head() == Some(("AB", "ImmediateTrigger")) {
                if first.get("RememberObjects") == Some("TriggeredCardLKICopy") {
                    let mode = self.entry_x_counters(first);
                    if mode.is_none() {
                        self.block("trigger:unsupported paid counters for entering permanent");
                    }
                    return mode.map(Break);
                }
                // CR 107.3f. The price is part of the reflexive
                // instruction below, fixed only on resolution.
                if self.has_x_cost
                    || self.optional_trigger
                    || self.svar("X") != Some("Count$xPaid")
                    || first.get("SubAbility").is_some()
                    || first.get("RememberObjects").is_some()
                {
                    self.block("trigger:reflexive X with another choice or memory");
                    return None;
                }
            } else if text == "tapXType<1/Card.Self/CARDNAME>" {
                // CR 302.6, 701.26a. The entering permanent can tap
                // during resolution even if it just became a creature.
                if self.optional_trigger
                    || !self.trig.entered
                    || !self.trig.it_is_this
                    || self.in_effect
                    || self.in_delayed
                    || self.granting != 0
                    || !self.permanent()
                    || !matches!(
                        first.head(),
                        Some(("AB", "ImmediateTrigger" | "Proliferate"))
                    )
                    || first.get("SubAbility").is_some()
                {
                    self.block("trigger:unsupported self tap payment");
                    return None;
                }
                payment = ChainPayment::TapSource;
            } else if text.starts_with("tapXType<X/") {
                if !self.optional_trigger
                    || !self.trig.it_is_this
                    || !self.trig.it.contains(&"TriggeredAttacker")
                    || self.svar("X")? != "Count$xPaid"
                {
                    self.block("trigger:variable tap requires an optional self attack");
                    return None;
                }
                let mut cost = self.activation_cost(text)?;
                let Some(card_model::ActivationChoice::Tap(what)) =
                    cost.choice_x.take().as_deref().cloned()
                else {
                    self.block("trigger:expected a variable tap payment");
                    return None;
                };
                if cost != Cost::default() {
                    self.block("trigger:another payment alongside variable taps");
                    return None;
                }
                payment = ChainPayment::Tap(what);
                chain.tap_x = true;
            } else {
                let cost = self.resolution_cost(text)?;
                if cost == Cost::default() || cost.discard_self || cost.exile_self {
                    self.block("trigger:cost");
                    return None;
                }
                payment = ChainPayment::Pay(cost);
            }
        }
        if triggered
            && !priced_mode
            && root == "DB"
            && kind == "AB"
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && !self.optional_trigger
            && first.head() == Some(("AB", "ChooseCard"))
            && first.get("Choices") == Some("Land.YouCtrl")
        {
            let mode = self.matching_land_search(first, payment.into_cost()?);
            if mode.is_none() {
                self.block("ChooseCard:unsupported land choice or matching search");
            }
            return mode.map(Break);
        }
        // CR 701.26a. Only creatures that actually become
        // tapped can receive counters under this instruction.
        if !triggered
            && !priced_mode
            && root == "SP"
            && self.in_spell
            && !self.in_effect
            && self.granting == 0
            && first.head() == Some(("SP", "TapAll"))
            && first.get("RememberTapped") == Some("True")
        {
            let mode = self.tap_then_spend_energy(first);
            if mode.is_none() {
                self.block("TapAll:unsupported energy payment or stun recipients");
            }
            return mode.map(Break);
        }
        // D-1514. Remember the whole group before the tap, including
        // creatures already tapped. The price belongs to this trigger.
        if triggered
            && !priced_mode
            && root == "DB"
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && first.head() == Some(("AB", "TapAll"))
            && first.get("RememberTapped") == Some("True")
        {
            let result = (|| {
                let cost = first.get("Cost")?;
                let next = first.get("SubAbility")?;
                if cost.parse::<u32>().ok()? == 0 {
                    return None;
                }
                require_fields(
                    first,
                    &[
                        ("AB", "TapAll"),
                        ("Cost", cost),
                        ("ValidCards", "Creature.OppCtrl"),
                        ("RememberTapped", "True"),
                        ("SubAbility", next),
                    ],
                )?;
                let stun = self.sub(next)?;
                let end = stun.get("SubAbility")?;
                require_fields(
                    stun,
                    &[
                        ("DB", "PutCounter"),
                        ("CounterType", "STUN"),
                        ("CounterNum", "1"),
                        ("Defined", "Remembered"),
                        ("SubAbility", end),
                    ],
                )?;
                require_fields(
                    self.sub(end)?,
                    &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                )?;
                let group = Selector {
                    types: vec![CardType::Creature],
                    controller: Who::Opponent,
                    ..Selector::default()
                };
                Some(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::Pay {
                        who: PlayerRef::You,
                        cost: payment.into_cost()?,
                        paid: Box::new(Effect::Seq(vec![
                            Effect::Note(Box::new(Effect::TapAll(group))),
                            Effect::PutCounters {
                                what: ObjRef::Noted,
                                kind: CounterKind::STUN,
                                count: Amount::Fixed(1),
                            },
                        ])),
                        unpaid: Box::new(Effect::Seq(Vec::new())),
                    },
                })
            })();
            if result.is_none() {
                self.block("TapAll:unsupported saved group or stun instruction");
            }
            return result.map(Break);
        }
        // D-1515. The activation fixes X. Its controller chooses the
        // mixture of counters and how many to leave on resolution.
        if !triggered
            && !priced_mode
            && root == "AB"
            && self.has_x_cost
            && self.permanent()
            && self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && first.head() == Some(("AB", "RemoveCounter"))
            && first.get("RememberRemoved") == Some("True")
            && first.get("CounterType") == Some("Any")
        {
            let outcome = (|| {
                let cost = first.get("Cost")?;
                let next = first.get("SubAbility")?;
                require_fields(
                    first,
                    &[
                        ("AB", "RemoveCounter"),
                        ("Cost", cost),
                        ("ValidTgts", "Permanent"),
                        ("CounterType", "Any"),
                        ("CounterNum", "X"),
                        ("UpTo", "True"),
                        ("RememberRemoved", "True"),
                        ("SubAbility", next),
                    ],
                )?;
                if self.svar("X")? != "Count$xPaid" {
                    return None;
                }
                let grow = self.sub(next)?;
                let end = grow.get("SubAbility")?;
                let power = grow.get("NumAtt")?;
                if self.svar(power.strip_prefix('+')?)? != "Count$RememberedSize" {
                    return None;
                }
                require_fields(
                    grow,
                    &[
                        ("DB", "Pump"),
                        ("NumAtt", power),
                        ("Defined", "Self"),
                        ("SubAbility", end),
                    ],
                )?;
                require_fields(
                    self.sub(end)?,
                    &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                )?;
                Some(Mode {
                    targets: vec![TargetFilter::Permanent(vec![Selector::default()])],
                    groups: Vec::new(),
                    effect: Effect::RemoveCountersForPower,
                })
            })();
            if outcome.is_none() {
                self.block("RemoveCounter:unsupported variable removal or power bonus");
            }
            return outcome.map(Break);
        }
        // D-1277. The optional payment may be the whole instruction.
        if first.head() == Some(("AB", "Pump"))
            && triggered
            && root == "DB"
            && kind == "AB"
            && matches!(&payment, ChainPayment::Pay(c) if c.forage)
            && require_fields(first, &[("AB", "Pump"), ("Cost", "Forage")]).is_some()
        {
            return Some(Break(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Pay {
                    who: PlayerRef::You,
                    cost: payment.into_cost()?,
                    paid: Box::new(Effect::Seq(Vec::new())),
                    unpaid: Box::new(Effect::Seq(Vec::new())),
                },
            }));
        }
        let mut next = Some(first);
        if triggered
            && root == "DB"
            && (kind == "AB"
                || (kind == "DB" && !self.in_effect && !self.in_delayed && !priced_mode))
            && first.head() == Some((kind, "Dig"))
            && first.get("SubAbility").is_some_and(|k| {
                self.records.iter().any(|(name, r)| {
                    name == k
                        && r.head() == Some(("DB", "ChooseCard"))
                        && r.get("ChoiceZone") == Some("Exile")
                })
            })
        {
            let Some(effects) = self.one_exiled_permission(
                first,
                if kind == "AB" {
                    ExileChoice::Discard
                } else {
                    ExileChoice::Own
                },
            ) else {
                self.block("Dig:unsupported choice of one exiled card");
                return None;
            };
            chain.effects = effects;
            next = None;
        }
        if root == "SP"
            && first.head() == Some(("SP", "Dig"))
            && first.get("DigNum") == Some("3")
            && first.get("SkipReorder").is_some()
        {
            let Some(continuation) = self.divide_three(first, chain) else {
                self.block("Dig:unsupported three-card division");
                return None;
            };
            next = continuation;
            kind = "DB";
        }

        Some(Continue(PendingChain {
            kind,
            next,
            payment,
        }))
    }
}
