//! Translate activated abilities, including the zones and circumstances
//! that allow an activation.

use super::{
    Rd, Record, TEXT_ONLY, Tx, card_type, color, cost_tokens, mana_cost, mana_letter,
    require_fields, zone_cost_fits,
};
use card_model::{
    AbilityDef, ActivationLimit, ActivationZone, Amount, Body, CardDest, CardType, CardZone,
    Condition, Cost, CostChoice, CounterKind, Effect, HandShown, ManaCost, ManaProduce, ManaType,
    Mode, Picker, PlayerRef, Selector, Timing, Trigger, TriggerStep, Who,
};

impl<'a> Tx<'a> {
    // D-2704. Some scripts use an ASCII separator on the keyword
    // line. Accept this spelling only for the matching mana price.
    fn printed_exhaust(&self, cost: Option<&Cost>) -> bool {
        if self.oracle_says("exhaust —") {
            return true;
        }
        let Some(mana) = cost.filter(|c| c.only_mana()).and_then(|c| c.mana.as_ref()) else {
            return false;
        };
        self.face.oracle.as_ref().is_some_and(|text| {
            text.split("\\n").any(|line| {
                line.trim()
                    .strip_prefix("Exhaust - ")
                    .and_then(|rest| rest.split_once(':'))
                    .and_then(|(price, _)| ManaCost::parse(price).ok())
                    .as_ref()
                    == Some(mana)
            })
        })
    }

    // CR 702.141a. A granted ability's delayed trigger belongs
    // to its defining card. Its source is the receiving card.
    pub(super) fn encore(&mut self, mana: ManaCost) -> AbilityDef {
        AbilityDef::Activated {
            cost: Cost {
                mana: Some(mana),
                exile_self: true,
                ..Cost::default()
            },
            timing: Timing::Sorcery,
            only_if: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: self.at_end_of_turn(
                    Effect::Encore,
                    "Sacrifice",
                    TriggerStep::EndStep,
                    Who::Any,
                ),
            }),
            from: ActivationZone::Graveyard,
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
        }
    }

    // CR 702.84a. The delayed trigger and lasting effect belong to this
    // resolution even after the graveyard card has changed zones.
    pub(super) fn unearth(&mut self, text: &str) -> Option<AbilityDef> {
        let cost = if let Some(n) = text
            .strip_prefix("PayEnergy<")
            .and_then(|v| v.strip_suffix('>'))
            && let Ok(energy) = n.parse::<u32>()
            && energy > 0
        {
            Cost {
                energy,
                ..Cost::default()
            }
        } else if !text.trim().is_empty()
            && let Ok(Some(mana)) = mana_cost(text)
            && !mana.has_x()
        {
            Cost {
                mana: Some(mana),
                ..Cost::default()
            }
        } else {
            self.block("kw:Unearth cost");
            return None;
        };
        let i = self.granted.len() as u16;
        let [activation, end, leave] = card_model::unearth(cost, i, i + 1);
        self.granted.extend([end, leave]);
        Some(activation)
    }

    /// D-1594. Sacrifice one creature that saddled this object, draw
    /// its power, then put up to that many lands from hand onto the field.
    pub(super) fn rider_draw(&mut self, first: &Record, text: &str) -> Option<Mode> {
        let filter = text.strip_prefix("Sac<1/")?.strip_suffix('>')?;
        let filter = match filter.split_once('/') {
            Some((name, label)) if !label.is_empty() && !label.contains(['<', '>', '/']) => name,
            None => filter,
            _ => return None,
        };
        let rider = self.battlefield_relation(filter)??;
        let next = first.get("SubAbility")?;
        let power = "Sacrificed$CardPower";
        require_fields(
            first,
            &[
                ("AB", "Draw"),
                ("Cost", text),
                ("NumCards", power),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(next)?,
            &[
                ("DB", "ChangeZone"),
                ("ConditionDefined", "Sacrificed"),
                ("ConditionPresent", "Card"),
                ("Origin", "Hand"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Land"),
                ("ChangeNum", power),
                ("Tapped", "True"),
            ],
        )?;
        let lands = Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Hand,
            cards: vec![Selector {
                types: vec![CardType::Land],
                ..Selector::default()
            }],
            count: Amount::SacrificedPower,
            must: false,
            to: CardDest::Battlefield { tapped: true },
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: Picker::Owner,
            shown: HandShown::No,
            from_all: false,
            gain_control: false,
            search_also: Vec::new(),
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Pay {
                who: PlayerRef::You,
                cost: Cost {
                    sacrifice: Some(CostChoice {
                        count: 1,
                        what: vec![rider],
                    }),
                    ..Cost::default()
                },
                paid: Box::new(Effect::Seq(vec![
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::SacrificedPower,
                    },
                    lands,
                ])),
                unpaid: Box::new(Effect::Seq(Vec::new())),
            },
        })
    }

    /// D-2255. CR 508.3 and 701.42. A conditional meld after
    /// the attack trigger's life changes. No intervening condition.
    pub(super) fn meld_attack(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if self.granting != 0 || self.in_delayed || self.in_effect || !self.permanent() {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "AttackersDeclared"),
                ("AttackingPlayer", "You"),
                ("Execute", exec),
                ("TriggerZones", "Battlefield"),
            ],
        )?;
        let drain = self.sub(exec)?;
        let n = drain.get("LifeAmount")?;
        let gain = drain.get("SubAbility")?;
        require_fields(
            drain,
            &[
                ("DB", "LoseLife"),
                ("Defined", "Player.Opponent"),
                ("LifeAmount", n),
                ("SubAbility", gain),
            ],
        )?;
        if self.svar(n)? != "Count$Valid Creature.attacking+YouCtrl" {
            return None;
        }
        let gain = self.sub(gain)?;
        let pair = gain.get("SubAbility")?;
        require_fields(
            gain,
            &[("DB", "GainLife"), ("LifeAmount", n), ("SubAbility", pair)],
        )?;
        let pair = self.sub(pair)?;
        let check = pair.get("ConditionCheckSVar")?;
        let primary = self.face.name.as_str();
        let partner = pair.get("Secondary")?;
        let result = pair.get("Name")?;
        require_fields(
            pair,
            &[
                ("DB", "Meld"),
                ("ConditionPresent", "Card.Self+YouCtrl+YouOwn+attacking"),
                ("ConditionCheckSVar", check),
                ("Name", result),
                ("Tapped", "True"),
                ("Attacking", "True"),
                ("Primary", primary),
                ("Secondary", partner),
            ],
        )?;
        if self.svar(check)?
            != format!(
                "Count$Valid Creature.YouCtrl+YouOwn+named{}+attacking",
                partner.replace(',', ";")
            )
        {
            return None;
        }
        Some((
            exec,
            card_model::MeldPair {
                primary: primary.into(),
                partner: partner.into(),
                result: result.into(),
            }
            .attack_trigger(),
        ))
    }

    /// CR 603.4 and 701.42. Only the phase trigger owns both parts of the
    /// intervening condition. The activated version checks on resolution.
    pub(super) fn meld_phase(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if self.granting != 0 || self.in_delayed || self.in_effect || !self.permanent() {
            return None;
        }
        let exec = rec.get("Execute")?;
        let phase = rec.get("Phase")?;
        let action = self.sub(exec)?;
        let partner = action.get("Secondary")?;
        let primary = self.face.name.as_str();
        let result = action.get("Name")?;
        let mut pair = vec![
            ("DB", "Meld"),
            ("Name", result),
            ("Primary", primary),
            ("Secondary", partner),
        ];
        let mut fields = vec![
            ("Mode", "Phase"),
            ("Phase", phase),
            ("ValidPlayer", "You"),
            ("TriggerZones", "Battlefield"),
            ("IsPresent", "Card.Self+YouCtrl+YouOwn"),
            ("Execute", exec),
        ];
        let (step, kind, graveyard_lands) = match phase {
            "End of Turn" => (TriggerStep::EndStep, CardType::Creature, None),
            "BeginCombat" => (TriggerStep::BeginCombat, CardType::Creature, None),
            // D-1480. The battlefield and graveyard checks form
            // a single intervening condition on the same trigger.
            "Upkeep" => {
                let check = rec.get("CheckSVar")?;
                let cmp = rec.get("SVarCompare")?;
                let n = cmp.strip_prefix("GE")?.parse::<u32>().ok()?;
                if n == 0 || self.svar(check) != Some("Count$ValidGraveyard Land.YouOwn") {
                    return None;
                }
                fields.extend([("CheckSVar", check), ("SVarCompare", cmp)]);
                pair.push(("SecondaryType", "Land"));
                (TriggerStep::Upkeep, CardType::Land, Some(n))
            }
            _ => return None,
        };
        let card_type = if kind == CardType::Land {
            "Land"
        } else {
            "Creature"
        };
        let test = format!(
            "{card_type}.YouCtrl+YouOwn+named{}",
            partner.replace(',', ";")
        );
        fields.push(("IsPresent2", &test));
        require_fields(action, &pair)?;
        require_fields(rec, &fields)?;
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::BeginningOf {
                    step,
                    whose: Who::You,
                },
                intervening_if: Some(Condition::MeldPartner {
                    kind,
                    name: partner.into(),
                    graveyard_lands,
                }),
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::Meld {
                        primary: primary.into(),
                        partner: partner.into(),
                        kind,
                        result: result.into(),
                    },
                }),
                once_each_turn: false,
            },
        ))
    }

    // CR 607.2a, 728. One verified group. The two exiling
    // activations keep their ordinary cost, targeting and choice code.
    // The final instruction runs after setup, not as a normal sequence.
    fn restart_body(&mut self, rec: &'a Record) -> Option<Body> {
        if self.granting != 0 || self.in_delayed || self.in_effect || !self.permanent() {
            return None;
        }
        let [hand, permanent, last] = self.face.abilities.as_slice() else {
            return None;
        };
        if last != rec {
            return None;
        }
        require_fields(
            hand,
            &[
                ("AB", "ChangeZone"),
                ("Cost", hand.get("Cost")?),
                ("Planeswalker", "True"),
                ("ValidTgts", "Player"),
                ("Origin", "Hand"),
                ("Destination", "Exile"),
                ("ChangeType", "Card"),
                ("ChangeNum", "1"),
                ("Chooser", "Targeted"),
                ("Hidden", "True"),
                ("Mandatory", "True"),
            ],
        )?;
        require_fields(
            permanent,
            &[
                ("AB", "ChangeZone"),
                ("Cost", permanent.get("Cost")?),
                ("Planeswalker", "True"),
                ("ValidTgts", "Permanent"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
            ],
        )?;
        let then = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("AB", "RestartGame"),
                ("Cost", rec.get("Cost")?),
                ("Planeswalker", "True"),
                ("Ultimate", "True"),
                ("RestrictFromZone", "Exile"),
                (
                    "RestrictFromValid",
                    "Card.!ExiledWithSource,Spell,Card.Aura",
                ),
                ("SubAbility", then),
            ],
        )?;
        require_fields(
            self.sub(then)?,
            &[
                ("DB", "ChangeZoneAll"),
                ("ChangeType", "Permanent.nonAura+ExiledWithSource"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("GainControl", "True"),
            ],
        )?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::RestartWithLinkedPermanents,
        }))
    }

    fn meld_activated(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        if self.granting != 0 || self.in_delayed || self.in_effect || !self.permanent() {
            return None;
        }
        let primary = self.face.name.as_str();
        let partner = rec.get("Secondary")?;
        let result = rec.get("Name")?;
        let check = rec.get("ConditionCheckSVar")?;
        let price = rec.get("Cost")?;
        let mut fields = vec![
            ("AB", "Meld"),
            ("Name", result),
            ("Primary", primary),
            ("Secondary", partner),
            ("ConditionPresent", "Card.Self+YouCtrl+YouOwn"),
            ("ConditionCheckSVar", check),
            ("Cost", price),
        ];
        let (kind, prefix) = if rec.get("SecondaryType") == Some("Artifact") {
            fields.push(("SecondaryType", "Artifact"));
            (CardType::Artifact, "Artifact")
        } else {
            (CardType::Creature, "Creature")
        };
        let timing = if rec.get("SorcerySpeed") == Some("True") {
            fields.push(("SorcerySpeed", "True"));
            Timing::Sorcery
        } else {
            Timing::Instant
        };
        require_fields(rec, &fields)?;
        if self.svar(check)?
            != format!(
                "Count$Valid {prefix}.YouCtrl+YouOwn+named{}",
                partner.replace(',', ";")
            )
        {
            return None;
        }
        let cost = self.activation_cost(price)?;
        if cost
            != (Cost {
                mana: cost.mana.clone(),
                tap: cost.tap,
                ..Default::default()
            })
            || cost.mana.as_ref().is_some_and(|m| m.has_x())
        {
            return None;
        }
        Some(AbilityDef::Activated {
            cost,
            timing,
            only_if: None,
            from: ActivationZone::Battlefield,
            cycling: false,
            equip: false,
            reduce: None,
            limit: None,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::If {
                    test: Condition::MeldPartner {
                        kind,
                        name: partner.into(),
                        graveyard_lands: None,
                    },
                    then: Box::new(Effect::Meld {
                        primary: primary.into(),
                        partner: partner.into(),
                        kind,
                        result: result.into(),
                    }),
                },
            }),
        })
    }

    // D-1291. The printed controller of this permanent and the player
    // who activated its ability are independent resolution references.
    fn controller_loss_and_draw(&mut self, rec: &'a Record) -> Option<Body> {
        let next = rec.get("SubAbility")?;
        let loss = rec.get("LifeAmount")?;
        require_fields(
            rec,
            &[
                ("AB", "LoseLife"),
                ("Cost", rec.get("Cost")?),
                ("LifeAmount", loss),
                ("Defined", "CardController"),
                ("Activator", "Player"),
                ("SubAbility", next),
            ],
        )?;
        let draw = self.sub(next)?;
        let cards = draw.get("NumCards")?;
        require_fields(
            draw,
            &[("DB", "Draw"), ("NumCards", cards), ("Defined", "You")],
        )?;
        let loss = loss.parse::<u32>().ok().filter(|n| *n > 0)?;
        let cards = cards.parse::<u32>().ok().filter(|n| *n > 0)?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::LoseLife {
                    who: PlayerRef::SourceController,
                    amount: Amount::Fixed(loss),
                },
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(cards),
                },
            ]),
        }))
    }

    /// D-2814. The first link selects the Aura's host. It must
    /// not modify that creature before the Aura attempts to enter.
    fn targeted_aura_return(&mut self, rec: &'a Record) -> Option<Body> {
        if self.enchant != Some("Creature")
            || self.granting != 0
            || self.in_effect
            || self.in_delayed
        {
            return None;
        }
        let next = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("AB", "Pump"),
                ("Cost", rec.get("Cost")?),
                ("ActivationZone", "Graveyard"),
                ("ValidTgts", "Creature"),
                ("SorcerySpeed", "True"),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(next)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Self"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("AttachedTo", "ParentTarget"),
            ],
        )?;
        Some(Body::Effect(Mode {
            targets: vec![card_model::TargetFilter::Creature],
            groups: Vec::new(),
            effect: Effect::ReturnAuraOnTarget,
        }))
    }

    pub(super) fn ability(&mut self, rec: &'a Record) -> Option<AbilityDef> {
        self.ability_in(rec, false)
    }

    pub(super) fn ability_in(&mut self, rec: &'a Record, emblem: bool) -> Option<AbilityDef> {
        if !emblem
            && self.granting == 0
            && self.permanent()
            && !self.in_effect
            && !self.in_delayed
            && rec.head() == Some(("AB", "Effect"))
            && rec.get("RememberObjects") == Some("ExiledCards")
            && rec.get("Cost") == Some("Exile<1/Permanent.faceDown>")
        {
            let ability = self.play_face_down_exile(rec);
            if ability.is_none() {
                self.block("Effect:unsupported permission on an exiled face-down payment");
            }
            return ability;
        }
        if rec.head() == Some(("AB", "Meld")) {
            let ability = self.meld_activated(rec);
            if ability.is_none() {
                self.block("Meld:unsupported activation");
            }
            return ability;
        }
        let (kind, api) = rec.head().or_else(|| {
            self.block("ability:no-head");
            None
        })?;
        match kind {
            "AB" if !emblem && rec.get("ActivationZone") == Some("Command") => {
                let result = (|| {
                    let cost = rec.get("Cost")?;
                    require_fields(
                        rec,
                        &[
                            ("AB", "ChangeZone"),
                            ("Cost", cost),
                            ("ActivationZone", "Command"),
                            ("Origin", "Command"),
                            ("Destination", "Battlefield"),
                        ],
                    )?;
                    let mana = mana_cost(cost).ok()??;
                    if self.granting != 0
                        || self.in_effect
                        || !self.face.types.iter().any(|t| t == "Creature")
                        || self.face.types.iter().any(|t| t == "Aura")
                        || mana.has_x()
                        || mana.symbols.is_empty()
                    {
                        return None;
                    }
                    Some(AbilityDef::command_entry(mana))
                })();
                if result.is_none() {
                    self.block("activated:unsupported command zone ability");
                }
                result
            }
            "SP" if rec.get("PrecostDesc") == Some("Cleave") => {
                let changed = self.cleave(rec);
                if changed.is_none() {
                    self.block("spell:unsupported cleave branch");
                }
                changed
            }
            "SP" => {
                if rec.get("Cost").is_some_and(|s| s.contains(" Reveal<"))
                    && let Some(ability) = self.reveal_price(rec)
                {
                    return Some(ability);
                }
                if let Some(timing) = self.timing_limit(&Rd::new(rec, "spell"))? {
                    self.additional.push(AbilityDef::CastTiming(timing));
                }
                if let Some(text) = rec.get("Cost") {
                    let printed = self.face.mana_cost.as_deref().unwrap_or("no cost");
                    // CR 107.3a. The bound qualifies the printed
                    // mana cost. Never add its symbols a second time.
                    let mut tokens = text.split_whitespace();
                    if tokens.next() == Some("XMin1")
                        && tokens.eq(printed.split_whitespace())
                        && self.has_x_cost
                        && !self.permanent()
                        && self.granting == 0
                        && self.svar("X") == Some("Count$xPaid")
                    {
                        self.additional.push(AbilityDef::XMinimumOne);
                    } else if !text.split_whitespace().eq(printed.split_whitespace()) {
                        let cost = self.additional_cost(text)?;
                        self.additional.push(AbilityDef::AdditionalCost(cost));
                    }
                }
                self.in_spell = true;
                let body = self.body(rec, false, "SP");
                self.in_spell = false;
                body.map(AbilityDef::Spell)
            }
            "AB" if api == "Effect"
                && rec.get("ActivationZone") == Some("Hand")
                && rec
                    .get("Cost")
                    .is_some_and(|cost| cost.contains("ExileFromHand<1/CARDNAME>")) =>
            {
                let ability = self.hand_land_mana(rec);
                if ability.is_none() {
                    self.block("Effect:unsupported hand exile land grant");
                }
                ability
            }
            // CR 605.1a, 606.2. Route ordinary loyalty
            // effects adding mana through the stack below.
            "AB" if rec.get("Planeswalker").is_some()
                && api.starts_with("Mana")
                && (api != "Mana"
                    || rec
                        .get("ActivationZone")
                        .is_some_and(|z| z != "Battlefield")) =>
            {
                self.block("loyalty:unsupported mana source or zone");
                None
            }
            "AB" if rec.get("RememberCostMana").is_some()
                || rec.get("Produced") == Some("Special LastNotedType") =>
            {
                let ability = self.noted_mana(rec.get("RememberCostMana").is_some());
                if ability.is_none() {
                    self.block("Mana:unmatched noted type");
                }
                ability
            }
            // D-1144. The source gets the counter as an effect.
            // Resolve the mana instruction from its new total.
            "AB" if api == "PutCounter"
                && rec.get("SubAbility").is_some_and(|name| {
                    self.records
                        .iter()
                        .any(|(n, r)| n == name && r.head() == Some(("DB", "Mana")))
                }) =>
            {
                let ability = (|| {
                    let counter = rec.get("CounterType")?;
                    let add = rec.get("SubAbility")?;
                    require_fields(
                        rec,
                        &[
                            ("AB", "PutCounter"),
                            ("Cost", "T"),
                            ("CounterType", counter),
                            ("CounterNum", "1"),
                            ("SubAbility", add),
                        ],
                    )?;
                    let kind = self.counter_kind(Some(counter))?;
                    if !matches!(kind, CounterKind::Named(_)) || kind.keyword().is_some() {
                        return None;
                    }
                    let mana = self.sub(add)?;
                    let amount = mana.get("Amount")?;
                    require_fields(
                        mana,
                        &[("DB", "Mana"), ("Produced", "Any"), ("Amount", amount)],
                    )?;
                    if self.svar(amount)?.strip_prefix("Count$CardCounters.")? != counter {
                        return None;
                    }
                    Some(AbilityDef::Mana {
                        cost: Cost {
                            tap: true,
                            ..Cost::default()
                        },
                        produce: ManaProduce::CounterThenMana(kind),
                        instant_speed: false,
                        once_each_turn: false,
                        only_if: None,
                        then: None,
                        spend: None,
                        riders: Default::default(),
                    })
                })();
                if ability.is_none() {
                    self.block("Mana:unsupported placement before production");
                }
                ability
            }
            // D-1141. The reveal is an instruction, not a cost.
            "AB" if api == "Reveal"
                && rec.get("SubAbility").is_some_and(|name| {
                    self.records
                        .iter()
                        .any(|(n, r)| n == name && r.head() == Some(("DB", "Mana")))
                }) =>
            {
                let ability = (|| {
                    let filter = rec.get("RevealValid")?;
                    let add = rec.get("SubAbility")?;
                    require_fields(
                        rec,
                        &[
                            ("AB", "Reveal"),
                            ("Cost", "T"),
                            ("RevealValid", filter),
                            ("AnyNumber", "True"),
                            ("RememberRevealed", "True"),
                            ("SubAbility", add),
                        ],
                    )?;
                    let kind = card_type(filter.strip_prefix("Card.")?.strip_suffix("+YouCtrl")?)?;
                    let mana = self.sub(add)?;
                    let amount = mana.get("Amount")?;
                    let end = mana.get("SubAbility")?;
                    require_fields(
                        mana,
                        &[
                            ("DB", "Mana"),
                            ("Produced", "C"),
                            ("Amount", amount),
                            ("SubAbility", end),
                        ],
                    )?;
                    let each = match self.svar(amount)? {
                        "Remembered$Amount" => 1,
                        "Remembered$Amount/Twice" => 2,
                        _ => return None,
                    };
                    require_fields(
                        self.sub(end)?,
                        &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                    )?;
                    Some(AbilityDef::Mana {
                        cost: Cost {
                            tap: true,
                            ..Cost::default()
                        },
                        produce: ManaProduce::RevealForColorless { kind, each },
                        instant_speed: false,
                        once_each_turn: false,
                        only_if: None,
                        then: None,
                        spend: None,
                        riders: Default::default(),
                    })
                })();
                if ability.is_none() {
                    self.block("Mana:unsupported reveal instruction");
                }
                ability
            }
            // D-1139. "A player of your choice" has no target.
            "AB" if api == "ChoosePlayer"
                && rec.get("SubAbility").is_some_and(|name| {
                    self.records
                        .iter()
                        .any(|(n, r)| n == name && r.head() == Some(("DB", "Mana")))
                }) =>
            {
                let mana = (|| {
                    let name = rec.get("SubAbility")?;
                    let mut fields = vec![
                        ("AB", "ChoosePlayer"),
                        ("Cost", "T"),
                        ("Defined", "You"),
                        ("Choices", "Player"),
                        ("SubAbility", name),
                    ];
                    if let Some(title) = rec.get("ChoiceTitle") {
                        fields.push(("ChoiceTitle", title));
                    }
                    require_fields(rec, &fields)?;
                    let add = self.sub(name)?;
                    let symbol = add.get("Produced")?;
                    require_fields(
                        add,
                        &[
                            ("DB", "Mana"),
                            ("Produced", symbol),
                            ("Defined", "ChosenPlayer"),
                        ],
                    )?;
                    // D-2731. The production flag alone does not state
                    // which player chooses the color.
                    if symbol == "Any" {
                        self.oracle_says("that player adds one mana of any color they choose")
                            .then_some(ManaProduce::AnyForPlayer)
                    } else {
                        mana_letter(symbol).map(ManaProduce::ForPlayer)
                    }
                })();
                if mana.is_none() {
                    self.block("Mana:unsupported player choice");
                }
                Some(AbilityDef::Mana {
                    instant_speed: false,
                    once_each_turn: false,
                    cost: Cost {
                        tap: true,
                        ..Default::default()
                    },
                    produce: mana?,
                    only_if: None,
                    spend: None,
                    then: None,
                    riders: Default::default(),
                })
            }
            "AB" if api == "ChooseColor"
                && rec.get("SubAbility").is_some_and(|name| {
                    self.records
                        .iter()
                        .any(|(n, r)| n == name && r.head() == Some(("DB", "Mana")))
                }) =>
            {
                self.devotion_mana(rec)
            }
            "AB" if api == "Mana" && rec.get("ActivationZone") == Some("Hand") => {
                // CR 602.2a, 605.3. Only the source itself, with no
                // additional costs or instructions.
                let rd = Rd::new(rec, "Mana");
                rd.get("ActivationZone");
                let cost = rd.get("Cost");
                let produce = rd.get("Produced");
                rd.finish(&mut self.blockers);
                if self.granting == 0
                    && cost == Some("ExileFromHand<1/CARDNAME>")
                    && let Some(t) = ManaType::ALL
                        .into_iter()
                        .find(|t| Some(t.symbol().trim_matches(['{', '}'])) == produce)
                {
                    Some(AbilityDef::ExileHandForMana(t))
                } else {
                    self.block("Mana:hand exile cost or yield");
                    None
                }
            }
            // CR 605.1a (2026-11-06). A target, a library-moving
            // cost or a direct draw makes this a stack activation.
            // D-1821. Only a plain draw. Do not change classification
            // based on conditional, optional or delayed instructions.
            "AB" if api == "ManaReflected"
                || api == "Mana"
                    && rec.get("ValidTgts").is_none()
                    && rec.get("Planeswalker").is_none()
                    && !rec.get("SubAbility").is_some_and(|link| {
                        self.records.iter().any(|(name, draw)| {
                            name == link
                                && draw.head() == Some(("DB", "Draw"))
                                && draw.params.iter().all(|(key, value)| match key.as_str() {
                                    "DB" => true,
                                    "Defined" => value == "You",
                                    "NumCards" => value.parse::<u32>().is_ok_and(|n| n > 0),
                                    other => TEXT_ONLY.contains(&other),
                                })
                        })
                    })
                    && !rec
                        .get("Cost")
                        .is_some_and(|c| cost_tokens(c).iter().any(|t| t.starts_with("Mill<"))) =>
            {
                self.mana_ability(rec, api)
            }
            "AB" if api == "ChangeZone"
                && rec
                    .get("Cost")
                    .is_some_and(|s| s.contains("Sac<1/Creature.Other+cmcEQX")) =>
            {
                let result = self.sacrifice_mana_value(rec);
                if result.is_none() {
                    self.block("activated:unsupported mana value sacrifice");
                }
                result
            }
            "AB" if rec
                .get("Cost")
                .is_some_and(|s| s.contains("Discard<1/Card.cmcEQX")) =>
            {
                let result = self.discard_mana_value(rec);
                if result.is_none() {
                    self.block("activated:unsupported mana value discard");
                }
                result
            }
            "AB" => {
                // D-992. Two checks can observe different values
                // after a counter changes a continuous effect. Do
                // not infer a single shared condition or reverse the
                // order of the instructions.
                if api == "PutCounter"
                    && rec.get("ConditionDefined") == Some("Self")
                    && rec.get("ConditionPresent").is_some()
                    && rec.get("SubAbility").is_some_and(|link| {
                        self.records.iter().any(|(name, next)| {
                            name == link
                                && next.get("ConditionDefined") == Some("Self")
                                && next.get("ConditionPresent") == rec.get("ConditionPresent")
                        })
                    })
                {
                    self.block("activated:repeated condition across counter placement");
                    return None;
                }
                // D-992. A single resolution-time choice must not
                // become two separately announced activations.
                if api == "PutCounter"
                    && self.oracle_says(" counter or a ")
                    && self.face.abilities.iter().any(|other| {
                        other.head() == Some(("AB", "PutCounter"))
                            && other.get("Cost") == rec.get("Cost")
                            && other.get("ValidTgts") == rec.get("ValidTgts")
                            && other.get("CounterType") != rec.get("CounterType")
                    })
                {
                    self.block("activated:split counter choice");
                    return None;
                }
                let rd = Rd::new(rec, "activated");
                let cost = rd.get("Cost").and_then(|c| {
                    // D-1598. This activation announces a positive X.
                    // Keep resolution payments and spell additions fixed.
                    if c == "Waterbend<X>" {
                        if rd.get("XMin") != Some("1")
                            || self.svar("X") != Some("Count$xPaid")
                            || !self.permanent()
                            || self.in_effect
                            || self.granting != 0
                        {
                            self.block("cost:waterbend X needs a positive announced X");
                            return None;
                        }
                        return Some(Cost {
                            mana: Some(ManaCost {
                                symbols: vec![card_model::ManaSymbol::X],
                            }),
                            waterbend: true,
                            positive_x: true,
                            ..Cost::default()
                        });
                    }
                    // D-1277. Only the printed nonmana activation path.
                    if c == "Forage" || c.ends_with(" Forage") {
                        let mut cost = if c == "Forage" {
                            Cost::default()
                        } else {
                            let cost = self.cost(c.strip_suffix(" Forage")?)?;
                            if !cost.only_mana() || cost.mana.as_ref().is_some_and(ManaCost::has_x)
                            {
                                self.block("cost:unsupported combination with forage");
                                return None;
                            }
                            cost
                        };
                        cost.forage = true;
                        return Some(cost);
                    }
                    // CR 701.3. Only a printed nonmana activation of
                    // the Equipment itself, with an optional mana price.
                    if self.equipment
                        && self.granting == 0
                        && !self.in_effect
                        && let Some(rest) = c.strip_suffix("Unattach<CARDNAME/CARDNAME>")
                        && (rest.is_empty() || rest.ends_with(' '))
                    {
                        let mut cost = if rest.trim().is_empty() {
                            Cost::default()
                        } else {
                            let cost = self.cost(rest.trim())?;
                            if !cost.only_mana() || cost.mana.as_ref().is_some_and(ManaCost::has_x)
                            {
                                self.block("cost:Unattach combination");
                                return None;
                            }
                            cost
                        };
                        cost.unattach_self = true;
                        return Some(cost);
                    }
                    let mut tokens = cost_tokens(c);
                    // CR 107.5, 701.67b. Reserve the source for its
                    // own tap symbol independently of the waterbend amount.
                    if let ["T", bend] | [bend, "T"] = tokens.as_slice()
                        && let Some(mut cost) = Self::waterbend(bend)
                        && self.permanent()
                        && self.granting == 0
                        && !self.in_effect
                        && !emblem
                    {
                        cost.tap = true;
                        return Some(cost);
                    }
                    // D-1470. This payment uses the activated permanent,
                    // independent of any exertion offered on attack.
                    if self.permanent()
                        && self.granting == 0
                        && !self.in_effect
                        && let Some(i) = tokens
                            .iter()
                            .position(|&t| matches!(t, "Exert<1/CARDNAME>" | "Exert<1/NICKNAME>"))
                    {
                        tokens.remove(i);
                        let mut cost = self.cost(&tokens.join(" "))?;
                        cost.exert_self = true;
                        if tokens.iter().filter(|t| **t == "T").count() != 1
                            || !crate::validation::costs::tap_exert_cost(&cost)
                        {
                            self.block("cost:exert needs a tap and optional fixed mana");
                            return None;
                        }
                        return Some(cost);
                    }
                    if let Some(i) = tokens.iter().position(|&t| t == "XMin1") {
                        tokens.remove(i);
                    } else if rd.rec.get("XMin") == Some("1") {
                        rd.get("XMin");
                    } else {
                        return self.activation_cost(c);
                    }
                    let mut cost = self.activation_cost(&tokens.join(" "))?;
                    if self.svar("X") != Some("Count$xPaid")
                        || !(cost.mana.as_ref().is_some_and(ManaCost::has_x)
                            || cost.remove_x_counters.is_some()
                            || cost.choice_x.is_some())
                    {
                        self.block("cost:XMin1 needs an announced X");
                        return None;
                    }
                    cost.positive_x = true;
                    Some(cost)
                });
                let mut only_if = self.activation_condition(&rd);
                let mut timing = match rd.get("SorcerySpeed") {
                    None => Timing::Instant,
                    Some("True") => Timing::Sorcery,
                    Some(_) => {
                        self.block("param:activated.SorcerySpeed");
                        return None;
                    }
                };
                if let Some(limit) = self.timing_limit(&rd)? {
                    if timing != Timing::Instant {
                        self.block("activated:two timing conditions");
                        return None;
                    }
                    timing = limit;
                }
                // CR 606.2: a loyalty ability (`Planeswalker$`, tested for presence). Its
                // cost is exactly one loyalty symbol: "+N", "−N", "0" or "−X". `Ultimate$`
                // is an AI and achievement tag only.
                rd.get("Ultimate");
                if rd.get("Planeswalker").is_some() {
                    let one_symbol = cost.as_ref().is_none_or(|c| {
                        let loyalty = |k: CounterKind| k == CounterKind::LOYALTY;
                        let symbols = [
                            c.add_counters.is_some_and(|(k, _)| loyalty(k)),
                            c.remove_counters.is_some_and(|(k, _)| loyalty(k)),
                            c.remove_x_counters.is_some_and(loyalty),
                        ];
                        symbols.iter().filter(|b| **b).count() == 1
                            && *c
                                == Cost {
                                    add_counters: c.add_counters,
                                    remove_counters: c.remove_counters,
                                    remove_x_counters: c.remove_x_counters,
                                    ..Cost::default()
                                }
                    });
                    if !one_symbol || timing != Timing::Instant {
                        self.block("loyalty:cost other than one loyalty symbol");
                        return None;
                    }
                    timing = Timing::Loyalty;
                }
                // CR 107.3a, 107.3k. This activation has its own X.
                // A spell's X cannot supply an unrelated ability.
                let outer_x = self.has_x_cost;
                self.has_x_cost = cost.as_ref().is_some_and(|c| {
                    c.remove_x_counters.is_some()
                        || c.choice_x.is_some()
                        || c.mana.as_ref().is_some_and(ManaCost::has_x)
                });
                // Where the card must be (CR 113.6); the battlefield unless stated.
                let from = match rd.get("ActivationZone") {
                    None | Some("Battlefield") => Some(ActivationZone::Battlefield),
                    Some("Hand") => Some(ActivationZone::Hand),
                    Some("Graveyard") => Some(ActivationZone::Graveyard),
                    Some("Command") if emblem => Some(ActivationZone::Command),
                    Some(other) => {
                        self.block(format!("activated:zone {other}"));
                        None
                    }
                };
                self.from_zone = from.unwrap_or_default();
                // "This ability costs {1} less to activate for each …" (Forge's
                // CostAdjustment: `ReduceCost$` less generic mana; with `ReduceAmount$` it
                // would be other mana, not compiled). Counted as the cost is determined.
                let reduce = match (rec.get("ReduceCost"), rec.get("ReduceAmount")) {
                    (None, _) => Some(None),
                    (Some(_), Some(_)) => {
                        self.block("param:activated.ReduceAmount");
                        None
                    }
                    (Some(n), None)
                        if self.face.svars.get(n).map(String::as_str)
                            == Some("PlayerCountPropertyYou$HasPropertyActive") =>
                    {
                        self.svar(n)?;
                        Some(Some(card_model::ActivationCut::YourTurn))
                    }
                    (Some(n), None) => match n.parse::<u32>() {
                        Ok(n) => Some(Some(card_model::ActivationCut::Count(Box::new(
                            Amount::Fixed(n),
                        )))),
                        Err(_) => match if n.starts_with("Count$Valid ") {
                            self.expr_text(n, 0)
                        } else {
                            self.expr(n)
                        } {
                            Some(a) if a.stands_alone() => {
                                Some(Some(card_model::ActivationCut::Count(Box::new(a))))
                            }
                            Some(_) => {
                                self.block("param:activated.ReduceCost not countable");
                                None
                            }
                            None => None,
                        },
                    },
                };
                // "Activate only once each turn" / "… only twice each turn" (Forge's
                // `ActivationLimit$`, per turn) and "Activate only once" (`GameActivationLimit$`,
                // per game): CR 602.5b, counted per object and ability (D-119). Literal numbers
                // only. A loyalty ability has its own once-each-turn rule (CR 606.3).
                let boast = rd.get("Boast");
                let exhaust = rd.get("Exhaust");
                let limit = match (rd.get("ActivationLimit"), rd.get("GameActivationLimit")) {
                    (None, None)
                        if exhaust == Some("True")
                            && boast.is_none()
                            && !self.in_effect
                            && self.granting == 0
                            && self.permanent()
                            && timing != Timing::Loyalty
                            && from == Some(ActivationZone::Battlefield)
                            && self.printed_exhaust(cost.as_ref()) =>
                    {
                        Some(Some(ActivationLimit {
                            times: 1,
                            each_turn: false,
                            boast: false,
                            exhaust: true,
                        }))
                    }
                    _ if exhaust.is_some() => {
                        self.block("activated:unsupported exhaust limit");
                        None
                    }
                    (None, None) if boast == Some("True") => Some(Some(ActivationLimit {
                        times: 1,
                        each_turn: true,
                        boast: true,
                        exhaust: false,
                    })),
                    _ if boast.is_some() => {
                        self.block("activated:Boast activation limit");
                        None
                    }
                    (None, None) => Some(None),
                    (Some(_), Some(_)) => {
                        self.block("activated:ActivationLimit and GameActivationLimit");
                        None
                    }
                    _ if timing == Timing::Loyalty => {
                        self.block("loyalty:ActivationLimit");
                        None
                    }
                    (turn, game) => match turn.or(game).and_then(|n| n.parse::<u32>().ok()) {
                        Some(times) if times > 0 => Some(Some(ActivationLimit {
                            times,
                            each_turn: turn.is_some(),
                            boast: false,
                            exhaust: false,
                        })),
                        _ => {
                            self.block("activated:ActivationLimit not a number");
                            None
                        }
                    },
                };
                let activator = rd.get("Activator");
                let body = if api == "Pump"
                    && self.from_zone == ActivationZone::Graveyard
                    && self.enchant.is_some()
                    && rec.get("SubAbility").is_some_and(|key| {
                        self.records.iter().any(|(name, r)| {
                            key == name && r.get("AttachedTo") == Some("ParentTarget")
                        })
                    }) {
                    let body = self.targeted_aura_return(rec);
                    if body.is_none() {
                        self.block("activated:unsupported targeted Aura return");
                    }
                    body
                } else if api == "RestartGame" {
                    let b = self.restart_body(rec);
                    if b.is_none() {
                        self.block("RestartGame:unsupported linked group or continuation");
                    }
                    b
                } else if activator == Some("Player") && api == "LoseLife" {
                    let b = self.controller_loss_and_draw(rec);
                    if b.is_none() {
                        self.block("activated:unsupported controller loss and draw");
                    }
                    b
                } else {
                    self.body(rec, false, "AB")
                };
                self.has_x_cost = outer_x;
                self.from_zone = ActivationZone::Battlefield;
                let (mut cost, from, limit) = (cost?, from?, limit?);
                // CR 102.1, 800.4j. A controller can be nonactive
                // even when no opponent is active. Retain the normal
                // controller-only activation rule.
                if activator == Some("You.!Active") {
                    if timing != Timing::Instant
                        || !matches!(only_if, Some(None))
                        || self.in_effect
                        || self.granting != 0
                        || !self.permanent()
                        || from != ActivationZone::Battlefield
                        || emblem
                    {
                        self.block("activated:unsupported nonactive scope");
                        return None;
                    }
                    only_if = Some(Some(Condition::NotYourTurn));
                } else if let Some(by) = activator {
                    let plain = matches!(api, "Pump" | "Debuff" | "PutCounter")
                        && matches!(rec.get("Defined"), None | Some("Self"))
                        && rec.get("SubAbility").is_none()
                        && rec.get("ValidTgts").is_none();
                    let opponents = by == "Player.Opponent"
                        && timing == Timing::Sorcery
                        && (plain || matches!(api, "Draw" | "Destroy"))
                        && rec.get("ValidTgts").is_none();
                    let anyone =
                        by == "Player" && timing == Timing::Instant && (plain || api == "LoseLife");
                    if !(opponents || anyone)
                        || self.in_effect
                        || self.granting != 0
                        || !self.permanent()
                        || from != ActivationZone::Battlefield
                        || !matches!(only_if, Some(None))
                        || !matches!(reduce, Some(None))
                        || limit.is_some()
                        || !cost.only_mana()
                        || cost.mana.as_ref().is_some_and(ManaCost::has_x)
                        || rec.get("ManaRestriction").is_some()
                    {
                        self.block("activated:unsupported activator");
                        return None;
                    }
                    timing = if opponents {
                        Timing::OpponentSorcery
                    } else {
                        Timing::AnyPlayer
                    };
                }
                if let Some(restriction) = rec.get("ManaRestriction") {
                    if restriction != "ChosenColor"
                        || self.in_effect
                        || self.granting != 0
                        || from != ActivationZone::Battlefield
                        || !self.permanent()
                    {
                        self.block("activated:unsupported mana restriction");
                        return None;
                    }
                    cost.spend_chosen = true;
                }
                if let Some(restriction) = rec.get("XColor") {
                    if self.in_effect
                        || self.granting != 0
                        || !self.permanent()
                        || from != ActivationZone::Battlefield
                        || self.svar("X") != Some("Count$xPaid")
                        || !cost.mana.as_ref().is_some_and(|m| {
                            matches!(m.symbols.as_slice(), [card_model::ManaSymbol::X])
                        })
                        || color(restriction).is_none()
                    {
                        self.block("activated:unsupported X color restriction");
                        return None;
                    }
                    cost.spend_x_color = color(restriction);
                }
                // A hand activation excludes its source from a chosen exile cost. A
                // script that doesn't say "another" would let it (D-072).
                if from == ActivationZone::Hand
                    && cost
                        .exile_from_hand
                        .as_ref()
                        .is_some_and(|c| c.what.iter().any(|s| !s.other))
                {
                    self.block("cost:ExileFromHand-maybe-itself");
                    return None;
                }
                // D-1768. The activation and its full cost are checked
                // together by emblem_activation after parsing.
                if !emblem && !zone_cost_fits(&cost, from) {
                    self.block("activated:cost does not fit the zone");
                    return None;
                }
                // D-461. An explicit reveal as a cost is separate
                // from the automatic reveal on announcement.
                if from == ActivationZone::Hand
                    && !cost.discard_self
                    && rec.get("CostDesc").is_some()
                {
                    self.block("activated:explicit hand cost description");
                    return None;
                }
                let mut reduce = reduce?;
                if let Some(text) = rec.get("AlternateCost") {
                    let other = self.activation_cost(text)?;
                    if emblem
                        || self.granting != 0
                        || self.in_effect
                        || !self.permanent()
                        || from != ActivationZone::Battlefield
                        || !matches!(timing, Timing::Instant | Timing::Sorcery)
                        || reduce.is_some()
                        || !crate::validation::costs::tap_alternative(&cost, &other)
                    {
                        self.block("activated:unsupported alternate price");
                        return None;
                    }
                    reduce = Some(card_model::ActivationCut::TapAlternative(Box::new(other)));
                }
                Some(AbilityDef::Activated {
                    cost,
                    timing,
                    only_if: only_if?,
                    body: body?,
                    from,
                    cycling: false,
                    equip: false,
                    reduce,
                    limit,
                })
            }
            _ => {
                self.block(format!("ability:{kind}"));
                None
            }
        }
    }
}
