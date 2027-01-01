//! Departure triggers, returning cards and linked exile.

use super::super::{Chain, Rd, Record, Tx, mana_cost, positive_keyword_number, require_fields};
use card_model::{
    AbilityDef, Amount, Body, CardDest, CardType, CardZone, Condition, Cost, DamageBy, DelayWindow,
    Effect, ManaCost, Measure, Mode, ObjFilter, ObjRef, PlayerRef, Selector, TargetFilter,
    TargetRef, Trigger, TriggerStep, Who,
};

impl<'a> Tx<'a> {
    /// CR 603.10a, 608.2c. Issue a token instruction independently
    /// of whether the departed creature can still be exiled.
    pub(super) fn exile_then_token(
        &mut self,
        rec: &Record,
        exec: &str,
        exile: &Record,
    ) -> Option<Body> {
        require_fields(
            rec,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Graveyard"),
                ("ValidCard", "Creature.EnchantedPlayerCtrl+!token"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        let sub = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "TriggeredCard"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("SubAbility", sub),
            ],
        )?;
        let make = self.sub(sub)?;
        let token = make.get("TokenScript")?;
        require_fields(make, &[("DB", "Token"), ("TokenScript", token)])?;
        if token.is_empty() || token.contains(',') {
            return None;
        }
        self.ordinary_token(token);
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Exile {
                    what: ObjRef::EventGraveyardCard,
                },
                Effect::CreateToken {
                    who: PlayerRef::You,
                    token: token.into(),
                    count: Amount::Fixed(1),
                },
            ]),
        }))
    }

    /// D-2467. Ownership in exile and the source's mandatory owner
    /// shuffle are explicit in the printed instructions. CR 701.24c
    /// still requires a shuffle when the card cannot be moved.
    pub(super) fn marked_exile_loss(
        &mut self,
        rec: &Record,
        exec: &str,
        r: &Record,
    ) -> Option<Body> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.oracle_says("owner shuffles")
            || !self.oracle_says("if they own ")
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
        let name = r.get("WithCountersType")?;
        let loss = r.get("SubAbility")?;
        require_fields(
            r,
            &[
                ("DB", "ChangeZone"),
                ("ValidTgts", "Creature.ControlledBy TriggeredTarget"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("WithCountersType", name),
                ("SubAbility", loss),
            ],
        )?;
        let lose = self.sub(loss)?;
        let cmp = lose.get("ConditionSVarCompare")?;
        let count = lose.get("ConditionCheckSVar")?;
        let shuffle = lose.get("SubAbility")?;
        require_fields(
            lose,
            &[
                ("DB", "LosesGame"),
                ("Defined", "TriggeredTarget"),
                ("ConditionCheckSVar", count),
                ("ConditionSVarCompare", cmp),
                ("SubAbility", shuffle),
            ],
        )?;
        let n = positive_keyword_number(cmp.strip_prefix("GE")?)?;
        if self.svar(count)?
            != format!("Count$ValidExile Card.counters_GE1_{name}+ControlledBy TriggeredTarget")
        {
            return None;
        }
        require_fields(
            self.sub(shuffle)?,
            &[
                ("DB", "ChangeZone"),
                ("ConditionPresent", "Card.Self"),
                ("Origin", "Battlefield"),
                ("Destination", "Library"),
                ("Shuffle", "True"),
            ],
        )?;
        let kind = self.counter_kind(Some(name))?;
        Some(Body::Effect(Mode::mark_exile_and_shuffle_source(kind, n)))
    }

    /// D-1116, D-2466. The opponent is the sole target. The death
    /// event identifies the graveyard object regardless of their choice.
    pub(super) fn opponent_return_choice(
        &self,
        rec: &Record,
        exec: &str,
        r: &Record,
    ) -> Option<Body> {
        if self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        let filter = rec.get("ValidCard")?;
        require_fields(
            rec,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Graveyard"),
                ("ValidCard", filter),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        let price = r.get("UnlessCost")?;
        require_fields(
            r,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "TriggeredNewCardLKICopy"),
                ("Origin", "Graveyard"),
                ("Destination", "Hand"),
                ("UnlessCost", price),
                ("UnlessPayer", "Targeted"),
                ("ValidTgts", "Opponent"),
                ("Hidden", "True"),
                ("DefinedPlayer", "You"),
            ],
        )?;
        let price = price.strip_suffix('>')?;
        let who = PlayerRef::Target(0);
        let back = Effect::ReturnToHand {
            what: ObjRef::TriggeringCard,
        };
        let effect = match filter {
            "Creature.YouOwn+Other" => Effect::Pay {
                who,
                cost: Cost {
                    life: positive_keyword_number(price.strip_prefix("PayLife<")?)?,
                    ..Cost::default()
                },
                paid: Box::new(Effect::Seq(Vec::new())),
                unpaid: Box::new(back),
            },
            // CR 118.12. Choosing damage closes the return branch
            // even if all the damage is subsequently prevented.
            "Artifact.YouOwn+!token" => Effect::ChooseOne {
                who,
                options: vec![
                    Effect::DealDamage {
                        by: DamageBy::This,
                        to: TargetRef::Target(0),
                        amount: Amount::Fixed(positive_keyword_number(
                            price.strip_prefix("DamageYou<")?,
                        )?),
                    },
                    back,
                ],
            },
            _ => return None,
        };
        Some(Body::Effect(Mode {
            targets: vec![TargetFilter::Opponent],
            groups: Vec::new(),
            effect,
        }))
    }

    /// D-977. Link a single printed pair. Forge's local lists
    /// identify the link but cannot override CR 607.3 when the
    /// enters trigger has resolved more than once.
    pub(super) fn departure_returns(&self) -> bool {
        // D-1558. A departure can instead refer to a cast cost.
        // An unrelated second trigger does not provide the link.
        self.face.triggers.len() == 2
            && !self.face.statics.iter().any(|s| {
                s.get("Mode") == Some("RaiseCost")
                    && s.get("Cost").is_some_and(|c| c.starts_with("BeholdExile<"))
            })
            && self.face.triggers.iter().any(|trigger| {
                trigger.get("Origin") == Some("Battlefield")
                    && trigger.get("Destination") == Some("Any")
                    && trigger.get("Execute").is_some_and(|name| {
                        self.records.iter().any(|(n, r)| {
                            n == name
                                && r.get("Origin") == Some("Exile")
                                && matches!(r.get("Destination"), Some("Battlefield" | "Hand"))
                                && (matches!(
                                    r.get("Defined"),
                                    Some("DirectRemembered" | "ExiledWith" | "Remembered")
                                ) || r.get("ChangeType") == Some("Card.ExiledWithSource"))
                        })
                    })
            })
    }

    pub(super) fn entry_exile_and_return(&mut self, exec: &str) -> Option<Body> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let [a, b] = self.face.triggers.as_slice() else {
            return None;
        };
        let (entry, departure) = if a.get("Origin") == Some("Any") {
            (a, b)
        } else {
            (b, a)
        };
        let take = entry.get("Execute")?;
        let put = departure.get("Execute")?;
        if take == put || (exec != take && exec != put) {
            return None;
        }
        let landfall = entry.get("ValidCard") == Some("Land.YouCtrl");
        let mut fields = vec![
            ("Mode", "ChangesZone"),
            ("Origin", "Any"),
            ("Destination", "Battlefield"),
            ("Execute", take),
        ];
        if landfall {
            fields.extend([
                ("ValidCard", "Land.YouCtrl"),
                ("TriggerZones", "Battlefield"),
            ]);
        } else {
            fields.push(("ValidCard", "Card.Self"));
        }
        if landfall || entry.get("OptionalDecider").is_some() {
            fields.push(("OptionalDecider", "You"));
        }
        require_fields(entry, &fields)?;
        require_fields(
            departure,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("ValidCard", "Card.Self"),
                ("Execute", put),
            ],
        )?;
        let exile = self.sub(take)?;
        let back = self.sub(put)?;
        if landfall {
            // D-2820. All earlier exiles on this source survive until
            // the distinct departure trigger returns the whole group.
            let targets = exile.get("ValidTgts")?;
            if !matches!(
                targets,
                "Permanent.Other+nonLand" | "Permanent.nonLand+Other"
            ) {
                return None;
            }
            require_fields(
                exile,
                &[
                    ("DB", "ChangeZone"),
                    ("ValidTgts", targets),
                    ("Origin", "Battlefield"),
                    ("Destination", "Exile"),
                    ("RememberTargets", "True"),
                ],
            )?;
            let cleanup = back.get("SubAbility")?;
            require_fields(
                back,
                &[
                    ("DB", "ChangeZone"),
                    ("Defined", "Remembered"),
                    ("Origin", "Exile"),
                    ("Destination", "Battlefield"),
                    ("SubAbility", cleanup),
                ],
            )?;
            require_fields(
                self.sub(cleanup)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            let mut chain = Chain::default();
            let effect = if exec == put {
                Effect::LinkedToBattlefield { tapped: false }
            } else {
                self.target_slots_of(targets, 1, 1, &mut chain, false, false)?;
                Effect::Imprint(Box::new(Effect::Exile {
                    what: ObjRef::Target(0),
                }))
            };
            return Some(Body::Effect(Mode {
                targets: chain.targets,
                groups: chain.groups,
                effect,
            }));
        }
        if back.get("Destination") == Some("Hand") {
            // D-1213. A single group of creatures and creature
            // cards from either public zone, any number of owners.
            let max = exile.get("TargetMax")?;
            let count = max.parse::<u8>().ok().filter(|n| (1..=10).contains(n))?;
            require_fields(
                exile,
                &[
                    ("DB", "ChangeZone"),
                    ("ValidTgts", "Creature.Other"),
                    ("Origin", "Battlefield,Graveyard"),
                    ("Destination", "Exile"),
                    ("RememberChanged", "True"),
                    ("TargetMin", "0"),
                    ("TargetMax", max),
                ],
            )?;
            let clear = back.get("SubAbility")?;
            require_fields(
                back,
                &[
                    ("DB", "ChangeZone"),
                    ("Defined", "Remembered"),
                    ("Origin", "Exile"),
                    ("Destination", "Hand"),
                    ("SubAbility", clear),
                ],
            )?;
            require_fields(
                self.sub(clear)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            let mut chain = Chain::default();
            let effect = if exec == put {
                Effect::LinkedGroupToHands
            } else {
                self.append_targets(
                    &mut chain,
                    TargetFilter::OtherCreatureOrGraveyardCreature,
                    0,
                    count,
                )?;
                let exiles = (0..count)
                    .map(|i| Effect::Exile {
                        what: ObjRef::Target(i),
                    })
                    .collect();
                Effect::Imprint(Box::new(Effect::Together(exiles)))
            };
            return Some(Body::Effect(Mode {
                targets: chain.targets,
                groups: chain.groups,
                effect,
            }));
        }
        let remembered = match (exile.get("RememberChanged"), exile.get("RememberTargets")) {
            (None, None) => None,
            (Some("True"), None) => Some(("RememberChanged", "ForgetOtherRemembered")),
            (None, Some("True")) => Some(("RememberTargets", "ForgetOtherTargets")),
            _ => return None,
        };
        let mut fields = vec![("Origin", "Exile"), ("Destination", "Battlefield")];
        match (back.head(), back.get("Defined")) {
            (
                Some(("DB", "ChangeZone")),
                Some(v @ ("ExiledWith" | "Remembered" | "DirectRemembered")),
            ) if v == "ExiledWith" || remembered.is_some() => {
                fields.extend([("DB", "ChangeZone"), ("Defined", v)])
            }
            (Some(("DB", "ChangeZoneAll")), None) => fields.extend([
                ("DB", "ChangeZoneAll"),
                ("ChangeType", "Card.ExiledWithSource"),
            ]),
            _ => return None,
        }
        let tapped = back.get("Tapped").is_some();
        if tapped {
            fields.push(("Tapped", "True"));
        }
        require_fields(back, &fields)?;
        let mut chain = Chain::default();
        let effect = if exec == put {
            Effect::LinkedToBattlefield { tapped }
        } else {
            let mut fields = vec![("Origin", "Battlefield"), ("Destination", "Exile")];
            if let Some((keep, forget)) = remembered {
                fields.extend([(keep, "True"), (forget, "True")]);
            }
            let move_cards =
                match exile.head() {
                    Some(("DB", "ChangeZone")) => {
                        let text = exile.get("ValidTgts")?;
                        fields.extend([("DB", "ChangeZone"), ("ValidTgts", text)]);
                        for key in ["TargetMin", "TargetMax"] {
                            if let Some(v) = exile.get(key) {
                                fields.push((key, v));
                            }
                        }
                        let count = match (
                            exile.get("TargetMin").unwrap_or("1"),
                            exile.get("TargetMax").unwrap_or("1"),
                        ) {
                            ("1", "1") => 1,
                            ("2", "2") => 2,
                            _ => return None,
                        };
                        self.target_slots_of(text, count, count, &mut chain, false, false)?;
                        if !chain.targets.iter().all(|t| {
                            matches!(t, TargetFilter::Creature | TargetFilter::Permanent(_))
                        }) {
                            return None;
                        }
                        let move_one = |slot| Effect::Exile {
                            what: ObjRef::Target(slot),
                        };
                        if count == 1 {
                            move_one(0)
                        } else {
                            Effect::Together((0..count).map(move_one).collect())
                        }
                    }
                    Some(("DB", "ChangeZoneAll")) if remembered.is_none() => {
                        let filter = exile.get("ChangeType")?;
                        fields.extend([("DB", "ChangeZoneAll"), ("ChangeType", filter)]);
                        let (cards, stat) = self.battlefield_move_filter(filter)?;
                        if stat.is_some() {
                            return None;
                        }
                        Effect::MoveAll {
                            from: CardZone::Battlefield,
                            whose: PlayerRef::Each,
                            cards,
                            to: CardDest::Exile,
                            controller: None,
                            shuffle: false,
                            random_bottom: false,
                            stat: None,
                        }
                    }
                    _ => return None,
                };
            require_fields(exile, &fields)?;
            Effect::Imprint(Box::new(move_cards))
        };
        Some(Body::Effect(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect,
        }))
    }

    /// D-579. RememberChanged survives the entering trigger only
    /// as the link between this pair of printed abilities.
    pub(super) fn exile_and_owner_effect(&mut self, exec: &str) -> Option<Body> {
        if self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        let [first, second] = self.face.triggers.as_slice() else {
            return None;
        };
        let (entry, exit) = if first.get("Origin") == Some("Any") {
            (first, second)
        } else {
            (second, first)
        };
        let a = entry.get("Execute")?;
        let b = exit.get("Execute")?;
        if a == b || (exec != a && exec != b) {
            return None;
        }
        require_fields(
            entry,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("Execute", a),
            ],
        )?;
        require_fields(
            exit,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("ValidCard", "Card.Self"),
                ("Execute", b),
            ],
        )?;
        let exile = self.sub(a)?;
        let make = self.sub(b)?;
        let targets = exile.get("ValidTgts")?;
        let min = exile.get("TargetMin")?;
        if !matches!(min, "0" | "1") {
            return None;
        }
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("RememberChanged", "True"),
                ("ValidTgts", targets),
                ("TargetMin", min),
                ("TargetMax", "1"),
            ],
        )?;
        let sub = make.get("SubAbility")?;
        require_fields(
            self.sub(sub)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        // D-2473. Both linked abilities ask only about the owners
        // of cards still in exile when the departure resolves.
        let departure = if make.head() == Some(("DB", "ManifestDread")) {
            require_fields(
                make,
                &[
                    ("DB", "ManifestDread"),
                    ("DefinedPlayer", "RememberedOwner"),
                    ("SubAbility", sub),
                ],
            )?;
            Effect::LinkedOwnersManifestDread
        } else {
            let script = make.get("TokenScript")?;
            let x = make.get("TokenPower")?;
            require_fields(
                make,
                &[
                    ("DB", "Token"),
                    ("TokenScript", script),
                    ("TokenOwner", "RememberedOwner"),
                    ("ConditionDefined", "Remembered"),
                    ("ConditionPresent", "Card.ExiledWithSource"),
                    ("TokenPower", x),
                    ("TokenToughness", x),
                    ("SubAbility", sub),
                ],
            )?;
            if self.svar(x) != Some("Remembered$CardManaCost")
                || !self.known.sized_tokens.contains(script)
            {
                return None;
            }
            if exec == b {
                self.token_script(script);
            }
            Effect::LinkedOwnerTokens {
                token: script.into(),
            }
        };
        let mut chain = Chain::default();
        let effect = if exec == a {
            self.target_slots_of(targets, min.parse().ok()?, 1, &mut chain, false, false)?;
            if !matches!(
                chain.targets.as_slice(),
                [TargetFilter::Creature | TargetFilter::Permanent(_)]
            ) {
                return None;
            }
            Effect::ExileForOwnerToken
        } else {
            departure
        };
        Some(Body::Effect(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect,
        }))
    }

    /// CR 400.7e, 400.7k. Only a card now in a graveyard is eligible.
    /// The unrestricted sacrifice trigger in D-550 also writes Origin.
    pub(super) fn return_event_card(
        &mut self,
        rec: &Record,
        exec: &str,
        r: &Record,
    ) -> Option<Body> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.oracle_says("that card from a graveyard")
            || require_fields(
                rec,
                &[
                    ("Mode", rec.get("Mode")?),
                    ("ValidCard", "Permanent.!token+OppCtrl"),
                    ("OptionalDecider", "You"),
                    ("TriggerZones", "Battlefield"),
                    ("Execute", exec),
                ],
            )
            .is_none()
            || require_fields(
                r,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", "Graveyard"),
                    ("Destination", "Battlefield"),
                    ("GainControl", "True"),
                    ("Defined", "TriggeredCard"),
                ],
            )
            .is_none()
        {
            self.block("ChangeZone:unsupported return from a graveyard");
            return None;
        }
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::PutInto {
                what: ObjRef::EventGraveyardCard,
                to: CardDest::Battlefield { tapped: false },
                shuffle: false,
                controller: Some(PlayerRef::You),
                counters: Vec::new(),
                transformed: false,
                below: 0,
                entering: Vec::new(),
            },
        }))
    }

    /// D-1758. Only the actual card exiled by this upkeep gains
    /// the land trigger, and the marker count is read before return.
    pub(super) fn exile_with_land_trigger(
        &mut self,
        rec: &'a Record,
    ) -> Option<(&'a str, AbilityDef)> {
        if self.granting != 0 || self.in_effect || self.in_delayed || !self.permanent() {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "Phase"),
                ("Phase", "Upkeep"),
                ("ValidPlayer", "You"),
                ("TriggerZones", "Battlefield"),
                ("OptionalDecider", "You"),
                ("Execute", exec),
            ],
        )?;
        if !self.records.iter().any(|(n, r)| {
            n == exec
                && r.head() == Some(("DB", "ChangeZone"))
                && r.get("Destination") == Some("Exile")
                && r.get("RememberChanged") == Some("True")
        }) {
            return None;
        }
        let leave = self.sub(exec)?;
        let grant = leave.get("SubAbility")?;
        require_fields(
            leave,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", grant),
            ],
        )?;
        let grant = self.sub(grant)?;
        let trigger = grant.get("Triggers")?;
        let clear = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Animate"),
                ("Defined", "Remembered"),
                ("Duration", "Permanent"),
                ("Triggers", trigger),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let when = self.sub(trigger)?;
        let put = when.get("Execute")?;
        require_fields(
            when,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("TriggerZones", "Exile"),
                ("ValidCard", "Land.YouCtrl"),
                ("Execute", put),
            ],
        )?;
        let put = self.sub(put)?;
        let kind = put.get("CounterType")?;
        let back = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("Optional", "True"),
                ("Defined", "Self"),
                ("CounterType", kind),
                ("CounterNum", "1"),
                ("RememberAmount", "True"),
                ("SubAbility", back),
            ],
        )?;
        let back = self.sub(back)?;
        let check = back.get("ConditionCheckSVar")?;
        let count = back.get("WithCountersAmount")?;
        let draw = back.get("SubAbility")?;
        require_fields(
            back,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Self"),
                ("ConditionCheckSVar", check),
                ("ConditionSVarCompare", "LT1"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("RememberLKI", "True"),
                ("WithCountersType", "P1P1"),
                ("WithCountersAmount", count),
                ("SubAbility", draw),
            ],
        )?;
        require_fields(
            self.sub(draw)?,
            &[
                ("DB", "Draw"),
                ("ConditionCheckSVar", check),
                ("ConditionSVarCompare", "LT1"),
                ("Defined", "You"),
                ("NumCards", count),
                ("SubAbility", clear),
            ],
        )?;
        if self.svar(check)? != "Count$RememberedNumber"
            || self.svar(count)? != format!("RememberedLKI$CardCounters.{kind}")
        {
            return None;
        }
        let marker = self.counter_kind(Some(kind))?;
        let granted = self.give(vec![card_model::exiled_land_trigger(marker)]);
        Some((exec, card_model::exile_with_entry_trigger(granted[0])))
    }

    // D-790. CorrectedSelf is only the card that this
    // ability exiled. In this template Forge sets GainControl
    // even though Oracle explicitly specifies the owner.
    pub(super) fn granted_upkeep_return(
        &mut self,
        rec: &'a Record,
    ) -> Option<(&'a str, AbilityDef)> {
        if self.granting == 0
            || !self.oracle_says("return it to the battlefield under its owner's control")
            || self.oracle_says("return it to the battlefield under your control")
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "Phase"),
                ("Phase", "Upkeep"),
                ("ValidPlayer", "You"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
                ("OptionalDecider", "You"),
                ("IsPresent", "Card.Self"),
            ],
        )?;
        let exile = self.sub(exec)?;
        let sub = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Self"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("SubAbility", sub),
            ],
        )?;
        require_fields(
            self.sub(sub)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "CorrectedSelf"),
                ("Origin", "All"),
                ("Destination", "Battlefield"),
                ("GainControl", "True"),
            ],
        )?;
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::BeginningOf {
                    step: TriggerStep::Upkeep,
                    whose: Who::You,
                },
                intervening_if: Some(Condition::SourceOnBattlefield),
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: vec![],
                    groups: vec![],
                    effect: Effect::May(Box::new(Effect::Seq(vec![
                        Effect::Note(Box::new(Effect::Exile { what: ObjRef::This })),
                        Effect::PutInto {
                            what: ObjRef::Noted,
                            to: CardDest::Battlefield { tapped: false },
                            controller: None,
                            shuffle: false,
                            counters: vec![],
                            transformed: false,
                            below: 0,
                            entering: vec![],
                        },
                    ]))),
                }),
            },
        ))
    }

    /// CR 113.6m. These printed triggers move this object from
    /// its owner's graveyard. The mill condition is checked again.
    pub(super) fn graveyard_card_return(
        &mut self,
        rec: &'a Record,
        exec: &'a str,
    ) -> Option<AbilityDef> {
        use card_model::{GraveyardCast as Cast, MillFilter};
        if self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        let mut fields = vec![("TriggerZones", "Graveyard"), ("Execute", exec)];
        let optional = rec.get("OptionalDecider").is_some();
        if optional {
            fields.push(("OptionalDecider", "You"));
        }
        let when = match rec.get("Mode")? {
            "Drawn" => {
                let ordinal = rec.get("Number")?;
                fields.extend([("Mode", "Drawn"), ("Number", ordinal)]);
                let who = match (rec.get("ValidPlayer"), rec.get("ValidCard")) {
                    (Some("Player.Opponent"), None) => {
                        fields.push(("ValidPlayer", "Player.Opponent"));
                        Who::Opponent
                    }
                    (None, Some("Card.YouCtrl")) => {
                        fields.push(("ValidCard", "Card.YouCtrl"));
                        Who::You
                    }
                    _ => return None,
                };
                Trigger::DrawWhileInGraveyard {
                    who,
                    nth: positive_keyword_number(ordinal)?,
                }
            }
            "Proliferate" if !optional => {
                fields.extend([
                    ("Mode", "Proliferate"),
                    ("ValidPlayer", "You"),
                    ("IsPresent", "Card.StrictlySelf"),
                    ("PresentZone", "Graveyard"),
                    ("PresentPlayer", "You"),
                ]);
                Trigger::ProliferatesWhileInGraveyard
            }
            "RingTemptsYou" if !optional => {
                fields.extend([("Mode", "RingTemptsYou"), ("ValidPlayer", "You")]);
                Trigger::RingTemptedWhileInGraveyard
            }
            "SpellCast" => {
                let valid = rec.get("ValidCard")?;
                fields.extend([("Mode", "SpellCast"), ("ValidCard", valid)]);
                let colorless = valid
                    .strip_prefix("Card.Colorless+cmcGE")
                    .and_then(|v| v.strip_suffix("+YouCtrl"))
                    .and_then(|n| n.parse::<u32>().ok());
                if colorless.is_none() || rec.get("ValidActivatingPlayer").is_some() {
                    fields.push(("ValidActivatingPlayer", "You"));
                }
                Trigger::CastWhileInGraveyard(match valid {
                    _ if let Some(n) = colorless => Cast::ColorlessManaValueAtLeast(n),
                    "Card.withCascade" => Cast::Cascade,
                    "Card.MultiColor" => Cast::Multicolored,
                    "Card.nonCreature" => Cast::Noncreature,
                    "Card.Historic" => Cast::Historic,
                    "Card.IsCommander+YouOwn" => Cast::YourCommander,
                    "Card.!wasCastFromYourHand" => Cast::OutsideYourHand,
                    "Card.Planeswalker" => Cast::Planeswalker,
                    "Creature" if rec.get("CheckSVar").is_some() => {
                        let key = rec.get("CheckSVar")?;
                        fields.extend([
                            ("CheckSVar", key),
                            ("SVarCompare", "EQ2"),
                            ("NoResolvingCheck", "True"),
                        ]);
                        if self.svar(key)? != "Count$ThisTurnCast_Creature.YouCtrl" {
                            return None;
                        }
                        Cast::SecondCreature
                    }
                    "Creature" => Cast::Creature,
                    _ => return None,
                })
            }
            "Milled" => {
                let valid = rec.get("ValidCard")?;
                fields.extend([
                    ("Mode", "Milled"),
                    ("ValidCard", valid),
                    ("PresentZone", "Graveyard"),
                    ("IsPresent", "Card.StrictlySelf"),
                ]);
                let who = rec.get("ValidPlayer")?;
                fields.push(("ValidPlayer", who));
                Trigger::MilledWhileInGraveyard {
                    who: match who {
                        "Player" => Who::Any,
                        "Opponent" => Who::Opponent,
                        "You" => Who::You,
                        _ => return None,
                    },
                    cards: match valid {
                        "Card" => MillFilter::Any,
                        "Card.nonLand" => MillFilter::Nonland,
                        "Creature" => MillFilter::Creature,
                        _ => return None,
                    },
                }
            }
            _ => return None,
        };
        require_fields(rec, &fields)?;
        let action = self.sub(exec)?;
        if matches!(
            when,
            Trigger::RingTemptedWhileInGraveyard | Trigger::ProliferatesWhileInGraveyard
        ) && (action.head() != Some(("DB", "ChangeZone"))
            || action.get("Defined") != Some("Self")
            || action.get("Destination") != Some("Hand")
            || !self.oracle_says("from your graveyard to your hand"))
        {
            return None;
        }
        // CR 118.12, 603.12. Exiling this object is the payment.
        // Its reflexive trigger goes on the stack as a separate ability.
        if matches!(when, Trigger::CastWhileInGraveyard(_))
            && action.head() == Some(("AB", "ImmediateTrigger"))
            && !optional
            && self.oracle_says("you may exile ")
            && self.oracle_says(" from your graveyard. when you do, ")
        {
            let next = action.get("Execute")?;
            require_fields(
                action,
                &[
                    ("AB", "ImmediateTrigger"),
                    ("Cost", "ExileFromGrave<1/CARDNAME>"),
                    ("Execute", next),
                ],
            )?;
            let move_all = self.sub(next)?;
            require_fields(
                move_all,
                &[
                    ("DB", "ChangeZoneAll"),
                    ("Origin", "Battlefield"),
                    ("Destination", "Hand"),
                    ("ChangeType", move_all.get("ChangeType")?),
                ],
            )?;
            let paid = self.delayed_tail(
                &Rd::new(action, "ImmediateTrigger"),
                &mut Chain::default(),
                Trigger::Reflexive,
                DelayWindow::Reflexive,
            )?;
            return Some(AbilityDef::Triggered {
                when,
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::Pay {
                        who: PlayerRef::You,
                        cost: Cost {
                            exile_self: true,
                            ..Cost::default()
                        },
                        paid: Box::new(paid),
                        unpaid: Box::new(Effect::Seq(Vec::new())),
                    },
                }),
            });
        }
        let mut fields = vec![("Origin", "Graveyard")];
        if action.get("Defined").is_some() {
            fields.push(("Defined", "Self"));
        }
        let mill = matches!(when, Trigger::MilledWhileInGraveyard { .. });
        let destination = action.get("Destination")?;
        fields.push(("Destination", destination));
        let moved = match destination {
            "Hand" => Effect::ReturnToHand {
                what: ObjRef::ThisCard,
            },
            "Battlefield" if !mill && self.permanent() => {
                let tapped = action.get("Tapped").is_some();
                if tapped {
                    fields.push(("Tapped", "True"));
                }
                let counters = if action.get("WithCountersType").is_some()
                    && matches!(when, Trigger::DrawWhileInGraveyard { .. })
                    && action.head() == Some(("AB", "ChangeZone"))
                    && !optional
                    && self.oracle_says("with a finality counter on it")
                {
                    fields.push(("WithCountersType", "FINALITY"));
                    vec![(card_model::CounterKind::FINALITY, 1)]
                } else {
                    Vec::new()
                };
                Effect::PutInto {
                    what: ObjRef::ThisCard,
                    to: CardDest::Battlefield { tapped },
                    shuffle: false,
                    controller: None,
                    counters,
                    transformed: false,
                    below: 0,
                    entering: Vec::new(),
                }
            }
            _ => return None,
        };
        let effect = match action.head()? {
            ("DB", "ChangeZone") => {
                fields.push(("DB", "ChangeZone"));
                if optional != self.oracle_says("you may return ")
                    || !self.oracle_says("return ")
                    || (mill
                        && (!optional
                            || !self.oracle_says(" is in your graveyard, you may return ")))
                {
                    return None;
                }
                if optional {
                    Effect::May(Box::new(moved))
                } else {
                    moved
                }
            }
            ("AB", "ChangeZone") if !mill => {
                let cost = action.get("Cost")?;
                // The optional decision is the payment itself.
                if !cost
                    .split(' ')
                    .all(|m| matches!(m, "W" | "U" | "B" | "R" | "G"))
                    || !self.oracle_says("you may pay ")
                    || !self.oracle_says("if you do, return ")
                {
                    return None;
                }
                fields.extend([("AB", "ChangeZone"), ("Cost", cost)]);
                Effect::Pay {
                    who: PlayerRef::You,
                    cost: Cost {
                        mana: Some(mana_cost(cost).ok()??),
                        ..Cost::default()
                    },
                    paid: Box::new(moved),
                    unpaid: Box::new(Effect::Seq(Vec::new())),
                }
            }
            _ => return None,
        };
        require_fields(action, &fields)?;
        Some(AbilityDef::Triggered {
            when,
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect,
            }),
        })
    }

    /// CR 603.3d, 118.12. Target now, then pay the target's mana
    /// value when this permanent's death trigger resolves.
    pub(super) fn paid_graveyard_target(
        &mut self,
        rec: &'a Record,
        exec: &'a str,
    ) -> Option<AbilityDef> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let mut fields = vec![
            ("Mode", "ChangesZone"),
            ("Origin", "Battlefield"),
            ("Destination", "Graveyard"),
            ("ValidCard", "Card.Self"),
            ("Execute", exec),
        ];
        if rec.get("TriggerZones").is_some() {
            fields.push(("TriggerZones", "Battlefield"));
        }
        if rec.get("OptionalDecider").is_some() {
            fields.push(("OptionalDecider", "You"));
        }
        require_fields(rec, &fields)?;
        let move_card = self.sub(exec)?;
        let valid = move_card.get("ValidTgts")?;
        require_fields(
            move_card,
            &[
                ("AB", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("ValidTgts", valid),
                ("TargetsWithDefinedController", "TriggeredCardController"),
                ("Cost", "X"),
            ],
        )?;
        let subtype = card_model::CreatureType::named(
            valid.strip_prefix("Creature.")?.strip_suffix("+Other")?,
        )?;
        if self.svar("X")? != "Targeted$CardManaCost" {
            return None;
        }
        let cards = Selector {
            types: vec![CardType::Creature],
            subtypes: vec![subtype.name().to_string()],
            other: true,
            ..Selector::default()
        };
        Some(AbilityDef::Triggered {
            when: Trigger::Dies(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: vec![TargetFilter::CardInGraveyard {
                    cards,
                    whose: Who::You,
                }],
                groups: Vec::new(),
                effect: Effect::Seq(vec![
                    Effect::SetX(Amount::OfTarget {
                        slot: 0,
                        what: Measure::ManaValue,
                    }),
                    Effect::Pay {
                        who: PlayerRef::You,
                        cost: Cost {
                            mana: Some(ManaCost {
                                symbols: vec![card_model::ManaSymbol::X],
                            }),
                            ..Cost::default()
                        },
                        paid: Box::new(Effect::ReturnToBattlefield {
                            what: ObjRef::Target(0),
                        }),
                        unpaid: Box::new(Effect::Seq(Vec::new())),
                    },
                ]),
            }),
        })
    }
}
