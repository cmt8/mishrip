//! Build a spell or ability body, including alternative modes, optional
//! spells and choices that affect more than one mode.

use super::{
    OptionalPath, Rd, Record, Tx, cost_tokens, keyword, mana_cost, modal_price_keyword,
    require_fields, shape,
};
use card_model::{
    AbilityDef, Amount, Body, ChoiceOf, Cmp, Color, Condition, Effect, Keyword, Mode, OfChosen,
    PlayerRef, Selector, TargetFilter,
};
use std::collections::BTreeSet;

impl<'a> Tx<'a> {
    /// CR 702.174. Only the standard gift definitions. The designated
    /// player owns the token and selects no targets for the gift.
    pub(super) fn gift(&mut self) -> Option<card_model::Gift> {
        use card_model::Gift;
        let rd = Rd::new(self.sub("GiftAbility")?, "Gift");
        let gift = match rd.rec.head()? {
            ("DB", "AddTurn")
                if rd.get("Defined") == Some("Promised") && rd.get("NumTurns") == Some("1") =>
            {
                Gift::ExtraTurn
            }
            ("DB", "Draw") if rd.get("Defined") == Some("Promised") => Gift::Card,
            ("DB", "Token") if rd.get("TokenOwner") == Some("Promised") => {
                let script = rd.get("TokenScript")?;
                let gift = [Gift::TappedFish, Gift::Food, Gift::Treasure, Gift::Octopus]
                    .into_iter()
                    .find(|g| g.token() == Some(script))?;
                if (gift == Gift::TappedFish && rd.get("TokenTapped") != Some("True"))
                    || (matches!(gift, Gift::TappedFish | Gift::Octopus)
                        && rd.get("LockTokenScript") != Some("True"))
                {
                    return None;
                }
                self.ordinary_token(script);
                gift
            }
            _ => return None,
        };
        if rd.get("GiftDescription") != Some(gift.name())
            || rd
                .rec
                .params
                .iter()
                .any(|(k, _)| matches!(k.as_str(), "Mode" | "Event" | "AB" | "SP" | "ST"))
        {
            return None;
        }
        rd.finish(&mut self.blockers);
        Some(gift)
    }

    pub(super) fn optional_spell(
        &mut self,
        normal: &'a OptionalPath,
        promised: &'a OptionalPath,
    ) -> Option<AbilityDef> {
        let gift = if self.has_kicker() {
            None
        } else {
            Some(self.gift()?)
        };
        if normal.root.get("Cost") != promised.root.get("Cost")
            || self.timing_limit(&Rd::new(&normal.root, "spell"))?
                != self.timing_limit(&Rd::new(&promised.root, "spell"))?
        {
            return None;
        }
        let original = self.records;
        self.used_svars
            .extend(normal.promoted.iter().chain(&promised.promoted).cloned());
        self.records = &normal.records;
        let spell = self.ability(&normal.root);
        // Both paths have the same costs, read once. Reuse the
        // translation context for granted abilities, tokens and SVars.
        self.records = &promised.records;
        self.in_spell = true;
        let body = self.body(&promised.root, false, "SP");
        self.in_spell = false;
        self.records = original;
        self.additional.push(match gift {
            Some(gift) => AbilityDef::Gift {
                gift,
                promised: body?,
            },
            None => AbilityDef::KickedSpell(body?),
        });
        spell
    }

    /// CR 118.12. The controller of each chosen creature is the
    /// chooser. Retain those players through the batch of payments.
    fn counters_for_protection(&mut self, rec: &'a Record) -> Option<Body> {
        let choice = rec.get("RepeatSubAbility")?;
        let place = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", choice),
                ("SubAbility", place),
            ],
        )?;
        require_fields(
            self.sub(choice)?,
            &[
                ("DB", "ChooseCard"),
                ("Defined", "RememberedPlayer"),
                ("Amount", "1"),
                ("MinAmount", "0"),
                ("Choices", "Creature.RememberedPlayerCtrl"),
                ("RememberChosen", "True"),
            ],
        )?;
        let action = self.sub(place)?;
        let counter = action.get("CounterType")?;
        let n = action.get("CounterNum")?;
        let protect = action.get("SubAbility")?;
        require_fields(
            action,
            &[
                ("DB", "PutCounterAll"),
                ("Placer", "Controller"),
                ("ValidCards", "Creature.IsRemembered"),
                ("CounterType", counter),
                ("CounterNum", n),
                ("SubAbility", protect),
            ],
        )?;
        let effect = self.sub(protect)?;
        let clear = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Pump"),
                ("Defined", "You"),
                (
                    "KW",
                    "Protection:Player.PlayerUID_ChosenPlayerUID:ChosenPlayerName",
                ),
                ("DefinedKW", "RememberedController.Opponent"),
                ("Duration", "UntilYourNextTurn"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[
                ("DB", "Cleanup"),
                ("ClearChosenCard", "True"),
                ("ClearRemembered", "True"),
            ],
        )?;
        let kind = self.counter_kind(Some(counter))?;
        let count = n.parse().ok().filter(|&n| n > 0)?;
        // Multiple events of one trigger share the same lasting rule.
        let ability = card_model::chosen_player_protection();
        let index = self
            .granted
            .iter()
            .position(|a| *a == ability)
            .unwrap_or_else(|| {
                self.granted.push(ability);
                self.granted.len() - 1
            });
        let rule = u16::try_from(index).ok()?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::EachMayChoose(card_model::PermanentChoice::CountersWithProtection {
                kind,
                count,
                rule,
            }),
        }))
    }

    /// D-1369. The chooser owns the commander. A change of
    /// control never changes either the chooser or their options.
    fn chosen_commander_value(&mut self, rec: &'a Record) -> Option<Body> {
        let draw = rec.get("SubAbility")?;
        let zones = rec.get("ChoiceZone")?;
        if !matches!(zones, "Command,Battlefield" | "Battlefield,Command") {
            return None;
        }
        let mut fields = vec![
            ("SP", "ChooseCard"),
            ("Choices", "Card.IsCommander+YouOwn"),
            ("ChoiceZone", zones),
            ("Mandatory", "True"),
            ("SubAbility", draw),
        ];
        if let Some(title) = rec.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(rec, &fields)?;
        let draw = self.sub(draw)?;
        let n = draw.get("NumCards")?;
        let loss = draw.get("SubAbility")?;
        require_fields(
            draw,
            &[("DB", "Draw"), ("NumCards", n), ("SubAbility", loss)],
        )?;
        require_fields(self.sub(loss)?, &[("DB", "LoseLife"), ("LifeAmount", n)])?;
        if self.svar(n)? != "ChosenCard$CardManaCost" {
            return None;
        }
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::ChooseCommanderManaValue,
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::X,
                },
                Effect::LoseLife {
                    who: PlayerRef::You,
                    amount: Amount::X,
                },
            ]),
        }))
    }

    fn choose_color_exile(&mut self, rec: &'a Record) -> Option<Body> {
        // D-1829. The choice belongs to this one resolution. Bind
        // the selector after choosing and count only actual exiles.
        if self.in_effect
            || self.granting != 0
            || !self.permanent()
            || !self.has_x_cost
            || self.svar("X")? != "Count$xPaid"
        {
            return None;
        }
        let first = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("AB", "ChooseColor"),
                ("Cost", rec.get("Cost")?),
                ("Defined", "You"),
                ("SubAbility", first),
            ],
        )?;
        let dig = self.sub(first)?;
        let next = dig.get("SubAbility")?;
        require_fields(
            dig,
            &[
                ("DB", "Dig"),
                ("ValidTgts", "Opponent"),
                ("DigNum", "X"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let make = self.sub(next)?;
        let token = make.get("TokenScript")?;
        let n = make.get("TokenAmount")?;
        let end = make.get("SubAbility")?;
        require_fields(
            make,
            &[
                ("DB", "Token"),
                ("TokenAmount", n),
                ("TokenScript", token),
                ("TokenOwner", "You"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if self.svar(n)? != "Remembered$Valid Card.ChosenColor"
            || token.is_empty()
            || token.contains(',')
            || token == "Chosen"
        {
            return None;
        }
        self.ordinary_token(token);
        Some(Body::Effect(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Choose(ChoiceOf::Color),
                Effect::Note(Box::new(Effect::ExileTop {
                    who: PlayerRef::Target(0),
                    count: Amount::X,
                })),
                Effect::CreateToken {
                    token: token.into(),
                    who: PlayerRef::You,
                    count: Amount::Noted(vec![Selector {
                        chosen: Some(OfChosen::Color),
                        ..Selector::default()
                    }]),
                },
            ]),
        }))
    }

    // D-719. Cleanup scopes this choice to one resolution. Require
    // the same color in the granted keyword and the blocking rule.
    fn choose_color_evasion(&mut self, rec: &'a Record) -> Option<Body> {
        if self.in_effect || self.granting != 0 || !self.permanent() {
            return None;
        }
        let pump = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("AB", "ChooseColor"),
                ("Cost", rec.get("Cost")?),
                ("Defined", "You"),
                ("SubAbility", pump),
            ],
        )?;
        let grant = self.sub(pump)?;
        let valid = grant.get("ValidTgts")?;
        let kws = grant.get("KW")?;
        let effect = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Pump"),
                ("Defined", "Targeted"),
                ("ValidTgts", valid),
                ("KW", kws),
                ("DefinedKW", "ChosenColor"),
                ("SubAbility", effect),
            ],
        )?;
        let toxic = match kws.split(" & ").collect::<Vec<_>>().as_slice() {
            ["Hexproof:ChosenColor"] => None,
            ["Hexproof:ChosenColor", extra] | [extra, "Hexproof:ChosenColor"] => {
                match keyword(extra)? {
                    Keyword::Toxic(n) => Some(n),
                    _ => return None,
                }
            }
            _ => return None,
        };
        let lasting = self.sub(effect)?;
        let rule = lasting.get("StaticAbilities")?;
        let cleanup = lasting.get("SubAbility")?;
        require_fields(
            lasting,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Targeted"),
                ("StaticAbilities", rule),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "CantBlockBy"),
                ("ValidAttacker", "Creature.IsRemembered"),
                ("ValidBlocker", "Creature.ChosenColor"),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearChosenColor", "True")],
        )?;
        if !matches!(
            valid,
            "Creature.YouCtrl+Other" | "Creature.YouCtrl" | "Creature"
        ) {
            return None;
        }
        let selector = self.permanent_selector(valid)?;
        let restrictions = Color::ALL.map(|color| {
            let index = self.granted.len() as u16;
            self.granted.push(card_model::color_evasion(color));
            index
        });
        Some(Body::Effect(Mode {
            targets: vec![TargetFilter::Permanent(vec![selector])],
            groups: Vec::new(),
            effect: Effect::ChooseColorEvasion {
                toxic,
                restrictions,
            },
        }))
    }

    /// D-2385. A common heading contributes no extra instruction
    /// only when every tier supplies the same grant and its own
    /// base values. Each mode still goes through the Animate reader.
    fn tiered_base_heading(&mut self, names: &[&str], text: &str) -> Option<()> {
        let shared = text
            .strip_prefix("Until end of turn, target creature you control gains \"")?
            .strip_suffix("\" and has the chosen base power and toughness.")?;
        let trigger = self.sub(names.first()?)?.get("Triggers")?;
        let description = self.sub(trigger)?.get("TriggerDescription")?;
        if description.trim_end_matches('.') != shared || !self.oracle_says(&text.to_lowercase()) {
            return None;
        }
        for name in names {
            let mode = self.sub(name)?;
            let power = mode.get("Power")?;
            let toughness = mode.get("Toughness")?;
            power.parse::<i32>().ok()?;
            toughness.parse::<i32>().ok()?;
            require_fields(
                mode,
                &[
                    ("DB", "Animate"),
                    ("ModeCost", mode.get("ModeCost")?),
                    ("ValidTgts", "Creature.YouCtrl"),
                    ("Triggers", trigger),
                    ("Power", power),
                    ("Toughness", toughness),
                ],
            )?;
        }
        Some(())
    }

    pub(super) fn body(&mut self, rec: &'a Record, triggered: bool, root: &str) -> Option<Body> {
        if !triggered
            && root == "SP"
            && rec.head() == Some(("SP", "ChangeZone"))
            && rec.get("ConditionDefined") == Some("Collected")
        {
            let mode = self.evidence_search(rec);
            if mode.is_none() {
                self.block("ChangeZone:unsupported evidence search");
            }
            return mode.map(Body::Effect);
        }
        if !triggered
            && root == "SP"
            && rec.head() == Some(("SP", "ChangeZone"))
            && rec.get("DifferentNames") == Some("True")
            && rec.get("Destination") == Some("Exile")
        {
            let mode = self.search_distinct_then_cast(rec);
            if mode.is_none() {
                self.block("ChangeZone:unsupported distinct exile and cast");
            }
            return mode.map(Body::Effect);
        }
        if !triggered
            && root == "SP"
            && rec.head() == Some(("SP", "RepeatEach"))
            && rec.get("RepeatSubAbility").is_some_and(|key| {
                self.records.iter().any(|(n, r)| {
                    n == key
                        && r.get("ChangeType") == Some("Permanent.RememberedPlayerOwn")
                        && r.get("Destination") == Some("Library")
                })
            })
        {
            let body = self.shuffle_owned_permanents(rec);
            if body.is_none() {
                self.block("RepeatEach:unsupported permanent shuffle and reveal");
            }
            return body;
        }
        if triggered
            && root == "DB"
            && self.trig.it_is_this
            && self.trig.is_player("TriggeredDefendingPlayer")
            && rec.head() == Some(("DB", "ChooseCard"))
            && rec.get("Defined") == Some("TriggeredDefendingPlayer")
            && rec.get("ChoiceZone") == Some("Graveyard")
        {
            let body = self.defender_return(rec);
            if body.is_none() {
                self.block("ChooseCard:unsupported defender graveyard choice");
            }
            return body;
        }
        if !triggered
            && root == "AB"
            && !self.in_effect
            && self.granting == 0
            && rec.head() == Some(("AB", "ChooseNumber"))
            && rec.get("ChooseAnyNumber") == Some("True")
        {
            let mode = self.paid_look(rec);
            if mode.is_none() {
                self.block("ChooseNumber:unsupported payment or look");
            }
            return mode.map(Body::Effect);
        }
        if triggered
            && root == "DB"
            && !self.in_effect
            && !self.in_delayed
            && self.granting == 0
            && rec.head() == Some(("DB", "PutCounter"))
            && rec.get("ValidTgts") == Some("Land")
            && rec.get("SubAbility").is_some()
            && rec.get("TargetMin") == Some("0")
            && let Some(body) = self.optional_counter_pair(rec)
        {
            return Some(body);
        }
        if triggered
            && root == "DB"
            && rec.head() == Some(("DB", "Pump"))
            && rec.get("RememberTargets") == Some("True")
            && let Some(body) = self.paired_counter_targets(rec)
        {
            return Some(body);
        }
        if triggered
            && root == "DB"
            && rec.head() == Some(("AB", "ImmediateTrigger"))
            && rec
                .get("Cost")
                .is_some_and(|s| s.starts_with("Sac<1/Creature."))
            && rec.get("Execute").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "DealDamage"))
                        && r.get("ValidTgts") == Some("Any")
                        && r.get("NumDmg").and_then(|k| self.svar(k)).is_some_and(|s| {
                            matches!(
                                s,
                                "TriggerRemembered$CardPower" | "Spawner>Sacrificed$CardPower"
                            )
                        })
                })
            })
        {
            let body = self.sacrifice_power_trigger(rec);
            if body.is_none() {
                self.block("ImmediateTrigger:unsupported sacrifice damage");
            }
            return body.map(Body::Effect);
        }
        if triggered
            && root == "DB"
            && rec.head() == Some(("DB", "ControlPlayer"))
            && rec.get("SubAbility").is_some()
        {
            let body = self.control_and_return_turn(rec);
            if body.is_none() {
                self.block("ControlPlayer:unrecognized follow-up turn");
            }
            return body;
        }
        if triggered
            && root == "DB"
            && rec.head() == Some(("DB", "ExchangeControl"))
            && rec.get("RememberExchanged").is_some()
            && rec.get("Defined") == Some("Self")
        {
            let result = self.exchange_for_energy(rec);
            if result.is_none() {
                self.block("ExchangeControl:unsupported remembered exchange");
            }
            return result;
        }
        if triggered
            && root == "DB"
            && rec.head() == Some(("DB", "Pump"))
            && rec.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(k, r)| {
                    k == name
                        && r.get("UnlessCost").is_some_and(|cost| {
                            cost.starts_with("Sac<") && cost.contains("targetedBy")
                        })
                })
            })
        {
            let body = self.target_sacrifice_or_damage(rec);
            if body.is_none() {
                self.block("unless:expected the target's controller to sacrifice that permanent or take damage")
            }
            return body;
        }
        if triggered
            && root == "DB"
            && rec.head() == Some(("DB", "ExchangeControl"))
            && rec.get("CantFizzle").is_some()
        {
            let result = self.exchange_or_sacrifice(rec);
            if result.is_none() {
                self.block("ExchangeControl:expected optional target and sacrifice on failure");
            }
            return result;
        }
        if matches!((root, triggered), ("SP", false) | ("DB", true))
            && rec.head() == Some((root, "GenericChoice"))
            && rec.get("Defined") == Some("Opponent")
            && rec.get("TempRemember") == Some("Chooser")
        {
            let result = self.opponents_choose(rec, root);
            if result.is_none() {
                self.block("GenericChoice:unsupported opponent decisions");
            }
            return result;
        }
        if root == "AB"
            && !triggered
            && rec.head() == Some(("AB", "Pump"))
            && rec.get("RememberObjects") == Some("ThisTargetedCard")
            && rec.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(name, r)| {
                    name == next
                        && r.get("TargetsWithDefinedController") == Some("ParentTargetedController")
                })
            })
        {
            let result = self.sacrifice_and_return(rec);
            if result.is_none() {
                self.block("Pump:unsupported controller and graveyard pair");
            }
            return result;
        }
        if !triggered && root == "AB" && rec.head() == Some(("AB", "ChooseColor")) {
            let body = if rec.get("SubAbility").is_some_and(|next| {
                self.records
                    .iter()
                    .any(|(name, r)| name == next && r.head() == Some(("DB", "Dig")))
            }) {
                self.choose_color_exile(rec)
            } else {
                self.choose_color_evasion(rec)
            };
            if body.is_none() {
                self.block("ChooseColor:unsupported activation or color-dependent grants");
            }
            return body;
        }
        if matches!((root, triggered), ("AB", false) | ("DB", true))
            && rec.head() == Some((root, "PeekAndReveal"))
            && rec.get("Defined") == Some("Player")
            && rec.get("RememberRevealed") == Some("True")
            && rec.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && matches!(
                            r.get("DB"),
                            Some("Mana" | "PutCounter" | "Token" | "Investigate")
                        )
                })
            })
        {
            let body = self.parley(rec, root);
            if body.is_none() {
                self.block("PeekAndReveal:unsupported parley");
            }
            return body;
        }
        if root == "DB"
            && triggered
            && rec.head() == Some(("DB", "PeekAndReveal"))
            && rec.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.get("DB") == Some("Sacrifice"))
            })
        {
            let body = self.sacrifice_after_look(rec);
            if body.is_none() {
                self.block("PeekAndReveal:unsupported sacrifice");
            }
            return body;
        }
        if root == "DB"
            && triggered
            && rec.head() == Some(("DB", "Sacrifice"))
            && rec.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(n, r)| {
                    n == next && r.get("Defined") == Some("OppNonRememberedController")
                })
            })
        {
            let mode = self.sacrifice_or_lose(rec);
            if mode.is_none() {
                self.block("Sacrifice:unsupported follow-up for opponents who didn't sacrifice");
            }
            return mode.map(Body::Effect);
        }
        if matches!((root, triggered), ("AB" | "SP", false) | ("DB", true))
            && rec.head() == Some((root, "Sacrifice"))
            && rec.get("RememberSacrificed") == Some("True")
            && rec.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(name, r)| {
                    name == next
                        && r.head() == Some(("DB", "ImmediateTrigger"))
                        && r.get("ConditionDefined") == Some("RememberedLKI")
                })
            })
        {
            let body = self.sacrifice_reflexive(rec);
            if body.is_none() {
                self.block("Sacrifice:unsupported reflexive trigger");
            }
            return body.map(Body::Effect);
        }
        if root == "DB"
            && triggered
            && rec.head() == Some(("DB", "PeekAndReveal"))
            && (rec.get("ImprintRevealed").is_some()
                || rec.get("Defined") == Some("TargetedAndYou"))
            && rec.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.get("DB") == Some("RepeatEach"))
            })
        {
            let body = self.public_reveal_group(rec);
            if body.is_none() {
                self.block("PeekAndReveal:unsupported public group");
            }
            return body;
        }
        if root == "DB"
            && triggered
            && rec.head() == Some(("DB", "Dig"))
            && rec.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.get("DB") == Some("Counter")
                        && r.get("Defined") == Some("TriggeredSpellAbility")
                        && r.get("ConditionDefined") == Some("TriggeredCard")
                })
            })
        {
            let body = self.reveal_and_counter(rec);
            if body.is_none() {
                self.block("Dig:unsupported reveal and counter");
            }
            return body;
        }
        if matches!((root, triggered), ("AB", false) | ("DB", true))
            && rec.head() == Some((root, "PeekAndReveal"))
            && rec.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.get("DB") == Some("Play")
                        && r.get("WithoutManaCost") == Some("True")
                })
            })
        {
            let body = self.library_cast(rec, root);
            if body.is_none() {
                self.block("PeekAndReveal:unsupported library cast");
            }
            return body;
        }
        if root == "DB"
            && triggered
            && rec.head() == Some(("DB", "Clone"))
            && rec.get("Optional").is_some()
            && rec.get("ConditionCheckSVar").is_some()
        {
            let mode = self.conditional_copy(rec);
            if mode.is_none() {
                self.block("Clone:unsupported conditional copy");
            }
            return mode.map(Body::Effect);
        }
        if root == "SP"
            && !triggered
            && rec.head() == Some(("SP", "ChooseCard"))
            && rec.get("Choices") == Some("Card.IsCommander+YouOwn")
        {
            let body = self.chosen_commander_value(rec);
            if body.is_none() {
                self.block("ChooseCard:unsupported commander choice");
            }
            return body;
        }
        if root == "DB"
            && triggered
            && rec.head() == Some(("DB", "RepeatEach"))
            && rec.get("RepeatPlayers") == Some("Player")
            && rec.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(n, r)| {
                    n == next
                        && r.get("DB") == Some("PutCounterAll")
                        && r.get("ValidCards") == Some("Creature.IsRemembered")
                })
            })
        {
            let body = self.counters_for_protection(rec);
            if body.is_none() {
                self.block("RepeatEach:unsupported counter protection");
            }
            return body;
        }
        if rec.head() == Some((root, "ChooseCard"))
            && rec.get("Defined") == Some("Player")
            && rec.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(name, r)| {
                    name == next
                        && match (root, triggered, r.get("DB")) {
                            ("DB", true, Some("Destroy" | "PutCounterAll")) => true,
                            ("SP", false, Some("DestroyAll")) => {
                                rec.get("StartingWith") == Some("Opponent")
                            }
                            _ => false,
                        }
                })
            })
        {
            let body = self.each_permanent_choice(rec, root);
            if body.is_none() {
                self.block("ChooseCard:unsupported each-player permanent choices");
            }
            return body;
        }
        // D-1510. Only the opponent is targeted. Their creature
        // and their graveyard are exiled in one batch.
        if !triggered
            && root == "SP"
            && rec.head() == Some(("SP", "ChooseCard"))
            && rec.get("Choices") == Some("Creature.TargetedPlayerCtrl")
            && let Some(next) = rec.get("SubAbility")
            && require_fields(
                rec,
                &[
                    ("SP", "ChooseCard"),
                    ("ValidTgts", "Opponent"),
                    ("Mandatory", "True"),
                    ("Choices", "Creature.TargetedPlayerCtrl"),
                    ("SubAbility", next),
                ],
            )
            .is_some()
            && self
                .oracle_says("target opponent exiles a creature they control and their graveyard")
            && require_fields(
                self.sub(next)?,
                &[
                    ("DB", "ChangeZoneAll"),
                    ("Origin", "Battlefield,Graveyard"),
                    ("Destination", "Exile"),
                    ("DefinedPlayer", "Targeted"),
                    (
                        "ChangeType",
                        "Card.ChosenCard,Card.TargetedPlayerOwn+inZoneGraveyard",
                    ),
                ],
            )
            .is_some()
        {
            return Some(Body::Effect(Mode {
                targets: vec![TargetFilter::Opponent],
                groups: Vec::new(),
                effect: Effect::ExileCreatureAndGraveyard {
                    who: PlayerRef::Target(0),
                },
            }));
        }
        if rec.head() == Some((root, "ChooseCard"))
            && rec.get("ChooseEach").is_none()
            && matches!((root, triggered), ("SP" | "AB", false) | ("DB", true))
            && rec.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(n, r)| {
                    n == next
                        && matches!(
                            r.get("DB"),
                            Some("SacrificeAll" | "DestroyAll" | "ChangeZoneAll")
                        )
                        && r.get("ValidCards")
                            .or_else(|| r.get("ChangeType"))
                            .is_some_and(|v| v.contains("ChosenCard"))
                })
            })
        {
            let body = self.keep_some(rec, root, triggered);
            if body.is_none() {
                self.block("ChooseCard:unsupported survivor choice");
            }
            return body;
        }
        if root == "AB"
            && !triggered
            && rec.head() == Some(("AB", "ChangeZone"))
            && rec.get("Origin") == Some("Hand")
            && rec.get("Destination") == Some("Exile")
            && rec.get("RememberChanged") == Some("True")
            && self.oracle_says("exile any number of cards from your hand face down")
        {
            let body = self.exchange_hand_top(rec);
            if body.is_none() {
                self.block("ChangeZone:unsupported hand and library exchange");
            }
            return body;
        }
        if root == "AB"
            && !triggered
            && rec.head() == Some(("AB", "Token"))
            && rec.get("ImprintTokens").is_some()
        {
            let body = self.token_then_mill(rec);
            if body.is_none() {
                self.block("Token:unsupported token and mill connection");
            }
            return body;
        }
        if root == "AB"
            && !triggered
            && rec.head() == Some(("AB", "Token"))
            && rec.get("SubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name && r.get("RememberObjects") == Some("ExiledCards.Other")
                })
            })
        {
            let body = self.exile_cost_for_token(rec);
            if body.is_none() {
                self.block("Token:unsupported cost exile and token departure");
            }
            return body;
        }
        if root == "AB"
            && !triggered
            && rec.head() == Some(("AB", "Dig"))
            && rec.get("ExileFaceDown") == Some("True")
            && rec.get("RememberChanged") == Some("True")
            && self
                .records
                .iter()
                .any(|(_, r)| r.get("ImprintTokens").is_some())
        {
            let body = self.exile_top_for_token(rec);
            if body.is_none() {
                self.block("Dig:unsupported face-down card and token departure");
            }
            return body;
        }
        if root == "SP"
            && !triggered
            && rec.head() == Some(("SP", "RepeatEach"))
            && rec.get("RepeatSubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.get("CounterType") == Some("VOW"))
            })
        {
            let body = self.vow_choice(rec);
            if body.is_none() {
                self.block("RepeatEach:unsupported creature vow");
            }
            return body;
        }
        if !triggered
            && root == "AB"
            && rec.head() == Some(("AB", "RepeatEach"))
            && rec.get("Planeswalker") == Some("True")
            && rec.get("RepeatSubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.get("ImprintChosen") == Some("True"))
            })
        {
            let body = self.keep_creatures(rec);
            if body.is_none() {
                self.block("ChooseCard:unsupported survivors");
            }
            return body;
        }
        if root == "SP"
            && !triggered
            && rec.head() == Some(("SP", "RepeatEach"))
            && rec.get("RepeatSubAbility").is_some_and(|name| {
                self.records.iter().any(|(n, r)| {
                    n == name
                        && r.head() == Some(("DB", "ChooseCard"))
                        && r.get("Choices") == Some("Creature")
                })
            })
            && rec.get("SubAbility").is_some_and(|name| {
                self.records
                    .iter()
                    .any(|(n, r)| n == name && r.get("DefinedCards") == Some("Remembered"))
            })
        {
            let body = self.keep_shared_creatures(rec);
            if body.is_none() {
                self.block("ChooseCard:unsupported shared creature type sacrifice");
            }
            return body;
        }
        if (rec.head() == Some((root, "ChooseCard")) && rec.get("ChooseEach").is_some()
            || root == "SP"
                && rec.head() == Some(("SP", "RepeatEach"))
                && rec.get("RepeatSubAbility").is_some_and(|name| {
                    self.records
                        .iter()
                        .any(|(n, r)| n == name && r.get("ChooseEach").is_some())
                }))
            && matches!((root, triggered), ("SP" | "AB", false) | ("DB", true))
        {
            let body = self.keep_by_type(rec, root);
            if body.is_none() {
                self.block("ChooseCard:unsupported type choices and sacrifice");
            }
            return body;
        }
        if rec.head().map(|h| h.1) != Some("Charm") {
            return self.mode(rec, triggered, root, false).map(Body::Effect);
        }
        if rec.head().map(|h| h.0) != Some(root) {
            self.block(format!("record:Charm not {root}$"));
            return None;
        }
        let rd = Rd::new(rec, "Charm");
        rd.get("Cost");
        if root == "SP" && !triggered && self.in_spell {
            // The spell already carries the restriction as CastTiming.
            self.timing_limit(&rd)?;
        }
        if root == "AB" && !triggered {
            // The enclosing ability checks the activation timing
            // and cost before any of the modes may be chosen.
            rd.get("XColor");
            if rd.get("SorcerySpeed") == Some("True")
                || (self.has_x_cost
                    && rec
                        .get("Cost")
                        .is_some_and(|text| cost_tokens(text).contains(&"XMin1")))
            {
                rd.get("AdditionalDescription");
            }
        }
        if root == "SP"
            && !triggered
            && self.has_x_cost
            && rec.get("Announce") == Some("X")
            && self.svar("X") == Some("Count$xPaid")
        {
            rd.get("Announce");
        }
        let names: Vec<&str> = rd
            .get("Choices")
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .collect();
        let num = rd.get("CharmNum").unwrap_or("1");
        // CR 603.3c, 700.2b. Randomize among legal modes of the
        // triggered ability before asking for the selected mode's targets.
        if triggered
            && !self.optional_trigger
            && root == "DB"
            && num == "1"
            && rec.get("Random") == Some("True")
            && rec.get("Cost").is_none()
            && (2..=usize::from(u8::MAX)).contains(&names.len())
            && rec
                .get("Choices")
                .is_some_and(|v| v.split(',').count() == names.len())
            && names.iter().collect::<BTreeSet<_>>().len() == names.len()
        {
            rd.get("Random");
            let mut modes = Vec::new();
            for name in names {
                let sub = self.sub(name)?;
                modes.push(self.mode(sub, true, "DB", false)?);
            }
            // Token modes may share a description. Each complete
            // token definition already supplies the characteristics.
            if modes.iter().all(|m| {
                matches!(
                    m.effect,
                    Effect::CreateToken {
                        who: PlayerRef::You,
                        count: Amount::Fixed(1),
                        ..
                    }
                )
            }) {
                rd.get("AdditionalDescription");
            }
            rd.finish(&mut self.blockers);
            return Some(Body::RandomMode(modes));
        }
        // CR 603.3c. Either one optional pair or a mandatory
        // nonempty set bounded by available opponent targets.
        let opponents = rec.get("MinCharmNum") == Some("1")
            && self
                .face
                .svars
                .get(num)
                .is_some_and(|n| n == "PlayerCountOpponents$Amount")
            && self.oracle_says("each mode must target a different player");
        if triggered
            && !self.optional_trigger
            && root == "DB"
            && (opponents || (num == "2" && rec.get("Optional") == Some("True")))
            && self.distinct_player_mode.is_none()
            && (2..=usize::from(u8::MAX)).contains(&names.len())
        {
            let (valid, filter) = if opponents {
                rd.get("MinCharmNum");
                self.svar(num)?;
                ("Opponent", TargetFilter::Opponent)
            } else {
                rd.get("Optional");
                ("Player", TargetFilter::Player)
            };
            rd.get("AdditionalDescription");
            rd.finish(&mut self.blockers);
            let mut modes = Vec::new();
            for name in names {
                let rec = self.sub(name)?;
                if rec.get("ValidTgts") != Some(valid) || rec.get("TargetUnique") != Some("True") {
                    self.block("Charm:requires a different target player for every mode");
                    return None;
                }
                self.distinct_player_mode = Some(rec);
                let mode = self.mode(rec, true, "DB", false);
                self.distinct_player_mode = None;
                let mode = mode?;
                if mode.targets.as_slice() != std::slice::from_ref(&filter)
                    || !mode.groups.is_empty()
                {
                    self.block("Charm:expected exactly one player per mode");
                    return None;
                }
                modes.push(mode);
            }
            return Some(if opponents {
                Body::DistinctOpponentModes(modes)
            } else {
                Body::OptionalPlayerPair(modes)
            });
        }
        // D-1027. One list of modes and targets, two possible
        // bounds. The second branch can legally choose none.
        let kicked_modes = root == "SP"
            && !triggered
            && self.has_kicker()
            && self.face.keywords.len() == 1
            && (2..=255).contains(&names.len())
            && rd
                .get("MinCharmNum")
                .and_then(|n| self.face.svars.get(n))
                .is_some_and(|v| v == "Count$Kicked.0.1")
            && self
                .face
                .svars
                .get(num)
                .is_some_and(|v| *v == format!("Count$Kicked.{}.1", names.len()));
        let num = if root == "SP" && !triggered && self.blight_all_modes(rec) {
            self.svar(num)?;
            rd.get("AdditionalDescription");
            "1"
        } else if kicked_modes {
            self.svar(rd.get("MinCharmNum")?)?;
            self.svar(num)?;
            rd.get("AdditionalDescription");
            "1"
        } else {
            num
        };
        // "Choose one. If you control a commander as you cast this spell, you may choose both
        // instead" (Forge: `CharmNum$ Count$Compare Y GE1.2.1`, `MinCharmNum$ 1`, D-111): `b`
        // modes, or `a` while the comparison holds as the modes are chosen (CR 601.2b).
        let mut more = None;
        let max = match num.parse::<u8>() {
            Ok(n) => Some(n),
            Err(_) => match self.more_modes(num) {
                Some((m, base)) => {
                    more = Some(m);
                    rd.get("AdditionalDescription");
                    Some(base)
                }
                None => None,
            },
        };
        let min = match rd.get("MinCharmNum") {
            _ if kicked_modes => Some(1),
            None if more.is_some() => None,
            None => max,
            Some(n) => n.parse::<u8>().ok(),
        };
        let restriction = match rd.get("ChoiceRestriction") {
            None => None,
            Some(value)
                if (triggered && root == "DB" || !triggered && root == "AB")
                    && min == Some(1)
                    && max == Some(1)
                    && more.is_none() =>
            {
                Some(match value {
                    "ThisTurn" => card_model::ModeRestriction::ThisTurn,
                    "ThisGame" => card_model::ModeRestriction::ThisGame,
                    _ => {
                        self.block("param:Charm.ChoiceRestriction");
                        return None;
                    }
                })
            }
            Some(_) => {
                self.block("param:Charm.ChoiceRestriction");
                return None;
            }
        };
        let weighted = rd.get("Pawprint").is_some();
        let repeat = match rd.get("CanRepeatModes") {
            None if !weighted => false,
            Some("True")
                if root == "SP"
                    && !triggered
                    && (if weighted {
                        min == Some(0)
                            && matches!(max, Some(1..=5))
                            && rec.get("Pawprint") == Some(num)
                    } else {
                        min == max && matches!(max, Some(2..=5))
                    })
                    && (2..=5).contains(&names.len())
                    && more.is_none()
                    && restriction.is_none() =>
            {
                true
            }
            _ => {
                self.block("param:Charm.CanRepeatModes");
                return None;
            }
        };
        if root == "SP"
            && !triggered
            && self.face.keywords.iter().any(|k| k == "Tiered")
            && let Some(text) = rec.get("AdditionalDescription")
            && self.tiered_base_heading(&names, text).is_some()
        {
            rd.get("AdditionalDescription");
        }
        // D-2740. Forge can repeat a common instruction in the
        // mode records and add only its description to the charm.
        // Require the identical link on every mode and a no-op tail.
        if root == "SP"
            && self.in_spell
            && !triggered
            && min == Some(1)
            && max == Some(1)
            && let Some(tail) = rec.get("SubAbility")
            && let Some((first, rest)) = names.split_first()
        {
            let shared = |name: &&str| {
                self.records
                    .iter()
                    .find(|(key, _)| key == name)
                    .and_then(|(_, record)| record.get("SubAbility"))
            };
            if let Some(link) = shared(first)
                && rest.iter().all(|other| shared(other) == Some(link))
                && let Some(cleanup) = self.sub(tail)
                && require_fields(cleanup, &[("DB", "Cleanup")]).is_some()
            {
                rd.get("SubAbility");
            }
        }
        rd.finish(&mut self.blockers);
        let (Some(min), Some(max)) = (min, max) else {
            self.block("Charm:variable-count");
            return None;
        };
        let mut modes = Vec::new();
        let key = (root == "SP")
            .then(|| {
                self.face
                    .keywords
                    .iter()
                    .map(String::as_str)
                    .find(|k| modal_price_keyword(k))
            })
            .flatten();
        let priced = matches!(key, Some("Spree" | "Tiered"));
        let mut pawprints = Vec::new();
        let mut mode_costs = Vec::new();
        let mut escalate = None;
        let mut escalate_action = None;
        if let Some(keyword) = key {
            let tiered = keyword == "Tiered";
            if min != 1
                || usize::from(max) != if tiered { 1 } else { names.len() }
                || more.is_some()
            {
                self.block("Charm:incompatible priced mode count");
                return None;
            }
            if let Some(amount) = keyword.strip_prefix("Escalate:") {
                use card_model::EscalateAction;
                match amount {
                    "tapXType<1/Creature>" => escalate_action = Some(EscalateAction::TapCreature),
                    "Discard<1/Card>" => escalate_action = Some(EscalateAction::Discard),
                    _ => {
                        let Some(price) = mana_cost(amount).ok().flatten() else {
                            self.block("kw:Escalate payment");
                            return None;
                        };
                        escalate = Some(price);
                    }
                }
            }
        }
        for n in names {
            let rec = self.sub(n)?;
            if weighted {
                let Some(weight) = rec
                    .get("Pawprint")
                    .and_then(|w| w.parse::<u8>().ok())
                    .filter(|&w| w > 0 && w <= max && rec.get("ModeCost").is_none())
                else {
                    self.block("Charm:missing or invalid pawprint weight");
                    return None;
                };
                pawprints.push(weight);
            } else if rec.get("Pawprint").is_some() {
                self.block("Charm:pawprint weight without budget");
                return None;
            }
            if priced {
                let Some(cost) = rec
                    .get("ModeCost")
                    .and_then(|s| mana_cost(s).ok().flatten())
                else {
                    self.block("Charm:missing or unsupported mode price");
                    return None;
                };
                mode_costs.push(cost);
            }
            modes.push(self.mode(rec, triggered, "DB", priced || weighted)?);
        }
        // D-1521, D-2186. Trigger modes lock as the ability goes on
        // the stack. Cast-only comparisons still require a spell.
        if more.is_some()
            && root != "SP"
            && !(triggered
                && root == "DB"
                && self.in_trigger
                && (num.starts_with("Count$Hellbent.")
                    || matches!(&more,
                    Some(card_model::MoreModes{only_if:Condition::ControlCommander{own:false},max:2}) if modes.len()==2))
                && min == 1
                && max == 1
                && !self.in_delayed
                && !self.in_effect
                && self.granting == 0)
        {
            self.block("Charm:variable count not of a spell");
            return None;
        }
        let body = Body::Modal {
            repeat,
            pawprints,
            min,
            max,
            modes,
            more,
            restriction,
            mode_costs,
            escalate,
            escalate_action,
        };
        if kicked_modes {
            let mut paid = body.clone();
            if let Body::Modal {
                min, max, modes, ..
            } = &mut paid
            {
                *min = 0;
                *max = u8::try_from(modes.len()).ok()?;
            }
            self.additional.push(AbilityDef::KickedSpell(paid));
        }
        Some(body)
    }

    /// `Count$Compare <var> <cmp><n>.<a>.<b>` as a number of modes: `a` modes while the
    /// comparison holds, else `b` (Forge's `Count$Compare`, `AbilityUtils.xCount`). With
    /// fewer modes when it holds, or a variable that isn't a stand-alone count, blocked.
    fn more_modes(&mut self, num: &str) -> Option<(card_model::MoreModes, u8)> {
        // D-1521. Trigger modes lock when the ability goes onto
        // the stack. Later changes to hand size do not revisit them.
        if self.in_trigger
            && let Some((empty, ordinary)) = num
                .strip_prefix("Count$Hellbent.")
                .and_then(|s| s.split_once('.'))
            && let (Ok(max), Ok(base)) = (empty.parse::<u8>(), ordinary.parse::<u8>())
            && base > 0
            && max > base
        {
            return Some((
                card_model::MoreModes {
                    only_if: Condition::Compare {
                        amount: Amount::HandSize,
                        cmp: Cmp::Exactly,
                        n: 0,
                    },
                    max,
                },
                base,
            ));
        }
        // D-1017. The comparison may be an SVar. Read it once,
        // preserving the same fixed-branch checks as the inline form.
        let num = if self
            .face
            .svars
            .get(num)
            .is_some_and(|s| s.starts_with("Count$Compare "))
        {
            self.svar(num)?
        } else {
            num
        };
        let parsed = num.strip_prefix("Count$Compare ").and_then(|rest| {
            let (var, test) = rest.split_once(' ')?;
            let mut parts = test.split('.');
            let (cmp, a, b) = (parts.next()?, parts.next()?, parts.next()?);
            if parts.next().is_some() {
                return None;
            }
            Some((var, cmp, a.parse::<u8>().ok()?, b.parse::<u8>().ok()?))
        });
        let Some((var, cmp, a, b)) = parsed else {
            self.block(format!("Charm:variable-count {}", shape(num)));
            return None;
        };
        if a <= b {
            self.block("Charm:variable-count fewer");
            return None;
        }
        let only_if = match (self.face.svars.get(var).map(String::as_str), cmp) {
            // "If you control a commander" (CR 903.3d).
            (Some("Count$Valid Card.IsCommander+YouCtrl"), "GE1") => {
                self.used_svars.insert(var.to_string());
                Condition::ControlCommander { own: false }
            }
            _ => {
                let (cmp, n) = self.compare(cmp)?;
                let amount = self.expr(var)?;
                if !amount.stands_alone() {
                    self.block("Charm:variable-count needs the spell");
                    return None;
                }
                Condition::Compare { amount, cmp, n }
            }
        };
        Some((card_model::MoreModes { only_if, max: a }, b))
    }
}
