//! Damage sources, recipients, combat damage and its consequences.

use super::super::{Chain, Record, Tx, positive_keyword_number, require_fields};
use card_model::{
    AbilityDef, Amount, Body, CardDest, CardType, CardZone, Cmp, Condition, ContinuousEffect,
    DamageBy, DamagePer, DamageTo, Effect, Mode, ObjFilter, ObjRef, PlayerRef, Selector,
    TargetFilter, TargetRef, Trigger, Who,
};

impl<'a> Tx<'a> {
    // D-1337. The damage source is the subject, even when it
    // dealt damage to a permanent. Count recipients separately.
    pub(super) fn opposing_damage_price(
        &mut self,
        rec: &'a Record,
    ) -> Option<(&'a str, AbilityDef)> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
            || rec.get("Mode") != Some("DamageDone")
            || rec.get("ValidTarget") != Some("You,Permanent.YouCtrl")
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "DamageDone"),
                ("ValidSource", "Card.OppCtrl,Emblem.OppCtrl"),
                ("ValidTarget", "You,Permanent.YouCtrl"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        let loss = self.sub(exec)?;
        let n = loss.get("LifeAmount")?;
        let pay = loss.get("UnlessCost")?;
        require_fields(
            loss,
            &[
                ("DB", "LoseLife"),
                ("Defined", "TriggeredSourceController"),
                ("LifeAmount", n),
                ("UnlessCost", pay),
                ("UnlessPayer", "TriggeredSourceController"),
            ],
        )?;
        let n = n.parse::<u32>().ok().filter(|&n| n > 0)?;
        pay.parse::<u32>().ok().filter(|&v| v > 0)?;
        let cost = self.cost(pay)?;
        let who = PlayerRef::TriggeringController;
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::OpponentSourceDamage,
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::Pay {
                        who,
                        cost,
                        paid: Box::new(Effect::Seq(Vec::new())),
                        unpaid: Box::new(Effect::LoseLife {
                            who,
                            amount: Amount::Fixed(n),
                        }),
                    },
                }),
            },
        ))
    }

    /// CR 120.9, 608.2h. The hand belongs to the dealer's
    /// controller, while the recipient of the card controls the trigger.
    pub(super) fn exile_from_dealer(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
            || rec.get("Mode") != Some("DamageDone")
            || rec.get("ValidTarget") != Some("Card.Self")
            || !self.oracle_says("at random")
            || !self.oracle_says("otherwise, you may cast it without paying its mana cost")
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        let mut fields = vec![
            ("Mode", "DamageDone"),
            ("ValidTarget", "Card.Self"),
            ("Execute", exec),
        ];
        if rec.get("TriggerZones").is_some() {
            fields.push(("TriggerZones", "Battlefield"));
        }
        require_fields(rec, &fields)?;
        let exile = self.sub(exec)?;
        let land = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Hand"),
                ("Destination", "Exile"),
                ("DefinedPlayer", "TriggeredSourceController"),
                ("Mandatory", "True"),
                ("ChangeType", "Card"),
                ("Hidden", "True"),
                ("AtRandom", "True"),
                ("RememberChanged", "True"),
                ("SubAbility", land),
            ],
        )?;
        let land = self.sub(land)?;
        let play = land.get("SubAbility")?;
        require_fields(
            land,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Land.IsRemembered"),
                ("Hidden", "True"),
                ("Optional", "True"),
                ("GainControl", "True"),
                ("SubAbility", play),
            ],
        )?;
        let play = self.sub(play)?;
        let clean = play.get("SubAbility")?;
        require_fields(
            play,
            &[
                ("DB", "Play"),
                ("ValidZone", "Exile"),
                ("Controller", "You"),
                ("Valid", "Card.IsRemembered"),
                ("ValidSA", "Spell"),
                ("WithoutManaCost", "True"),
                ("Optional", "True"),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let pick = Effect::ChooseCards {
            who: PlayerRef::TriggeringController,
            from: CardZone::Hand,
            cards: Vec::new(),
            count: Amount::Fixed(1),
            must: true,
            to: CardDest::Exile,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            by: card_model::Picker::Random,
            shown: card_model::HandShown::No,
            search_also: Vec::new(),
            from_all: false,
            gain_control: false,
        };
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::DamagedBySource,
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::Seq(vec![
                        Effect::Note(Box::new(pick)),
                        Effect::PlayNow {
                            from: card_model::PlaySource::ExiledSpellOrPutLand,
                            cast_only: true,
                            spells: Vec::new(),
                            free: true,
                            optional: true,
                            count: Some(1),
                        },
                    ]),
                }),
            },
        ))
    }

    /// D-603. This damage event refers to the dealer's
    /// controller. There is exactly one dealer per trigger.
    pub(super) fn sacrifice_for_damage(
        &mut self,
        rec: &'a Record,
    ) -> Option<(&'a str, AbilityDef)> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
            || rec.get("Mode") != Some("DamageDone")
            || rec.get("ValidTarget") != Some("Card.Self")
            || !self.oracle_says("whenever a source deals damage to")
            || !self.oracle_says("that source's controller sacrifices that many permanents.")
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "DamageDone"),
                ("ValidTarget", "Card.Self"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        let sub = self.sub(exec)?;
        let amount = sub.get("Amount")?;
        require_fields(
            sub,
            &[
                ("DB", "Sacrifice"),
                ("Amount", amount),
                ("SacValid", "Permanent"),
                ("Defined", "TriggeredSourceController"),
            ],
        )?;
        if self.svar(amount)? != "TriggerCount$DamageAmount" {
            return None;
        }
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::DamagedBySource,
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::Sacrifice {
                        who: PlayerRef::TriggeringController,
                        what: Selector::default(),
                        amount: Amount::TriggeringAmount,
                    },
                }),
            },
        ))
    }

    /// CR 303.4m, 608.2h. Bind a single host as both the source
    /// of damage and the permanent supplying its power.
    pub(super) fn host_damage(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !matches!(self.enchant, Some("Creature" | "Creature.YouCtrl"))
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "ChangesZone"),
                ("ValidCard", "Card.Self"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        let effect = self.sub(exec)?;
        let n = effect.get("NumDmg")?;
        require_fields(
            effect,
            &[
                ("DB", "DealDamage"),
                ("DamageSource", "Enchanted"),
                ("ValidTgts", "Any.!EnchantedBy"),
                ("NumDmg", n),
            ],
        )?;
        if self.svar(n)? != "Enchanted$CardPower" {
            return None;
        }
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::Enters(ObjFilter::This),
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: vec![TargetFilter::AnyExceptHost],
                    groups: Vec::new(),
                    effect: Effect::DealDamage {
                        to: TargetRef::Target(0),
                        amount: Amount::TriggeringPower,
                        by: DamageBy::Triggering,
                    },
                }),
            },
        ))
    }

    /// D-597, D-1193, D-2282. The damage source identifies a
    /// permanent. No target is needed, even if that source has
    /// left before dealing the damage (CR 608.2h).
    pub(super) fn move_dealer(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let source = rec.get("ValidSource")?;
        let kind = source.strip_suffix(".inZoneBattlefield")?;
        if !matches!(kind, "Creature" | "Permanent") {
            return None;
        }
        let target = rec.get("ValidTarget")?;
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "DamageDone"),
                ("ValidSource", source),
                ("ValidTarget", target),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        let link = self.sub(exec)?;
        let what = ObjRef::Triggering;
        let (effect, action) = match link.get("DB")? {
            "Destroy" => {
                require_fields(
                    link,
                    &[("DB", "Destroy"), ("Defined", "TriggeredSourceLKICopy")],
                )?;
                (Effect::Destroy { what }, "destroy it")
            }
            "ChangeZone" => {
                require_fields(
                    link,
                    &[
                        ("DB", "ChangeZone"),
                        ("Defined", "TriggeredSourceLKICopy"),
                        ("Origin", "Battlefield"),
                        ("Destination", "Hand"),
                    ],
                )?;
                (
                    Effect::ReturnToHand { what },
                    "return it to its owner's hand",
                )
            }
            _ => return None,
        };
        let (to, per) = match target {
            "You"
                if self.oracle_says(&format!(
                    "whenever a {} deals damage to you, {action}.",
                    kind.to_ascii_lowercase()
                )) =>
            {
                (DamageTo::Player(Who::You), DamagePer::Each)
            }
            // CR 303.4b. One host, each creature dealing damage
            // supplies its own subject, even if the Aura later leaves.
            _ if kind == "Creature" && matches!(effect, Effect::Destroy { .. }) => {
                let host = target.strip_suffix(".EnchantedBy")?;
                if !matches!(host, "Planeswalker" | "Creature")
                    || self.enchant != Some(host)
                    || !self.oracle_says(&format!(
                        "whenever a creature deals damage to enchanted {}, destroy that creature.",
                        host.to_ascii_lowercase()
                    ))
                {
                    return None;
                }
                let super::super::Alt::Sel(selector) = self.attachment_alt(target)? else {
                    return None;
                };
                (
                    DamageTo::Permanent(ObjFilter::Matching(selector)),
                    DamagePer::Source,
                )
            }
            _ => return None,
        };
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::Damage {
                    by: Some(self.obj_filter(kind)?),
                    to,
                    combat: None,
                    per,
                },
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect,
                }),
                intervening_if: None,
                once_each_turn: false,
            },
        ))
    }

    /// CR 120.8. Keep the recipients of the actual damage
    /// separate from the target selected for the ability.
    pub(super) fn damage_life_ban(&mut self, rec: &Record, exec: &str, r: &Record) -> Option<Body> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        require_fields(
            rec,
            &[
                ("Mode", "DamageDoneOnce"),
                ("Execute", exec),
                ("ValidTarget", "Card.Self"),
                ("TriggerZones", "Battlefield"),
            ],
        )?;
        let n = r.get("NumDmg")?;
        let next = r.get("SubAbility")?;
        require_fields(
            r,
            &[
                ("DB", "DealDamage"),
                ("NumDmg", n),
                (
                    "ValidTgts",
                    "Creature.Other,Player,Planeswalker.Other,Battle.Other",
                ),
                ("RememberDamaged", "True"),
                ("SubAbility", next),
            ],
        )?;
        if self.svar(n)? != "TriggerCount$DamageAmount" {
            return None;
        }
        let effect = self.sub(next)?;
        let rule = effect.get("StaticAbilities")?;
        let end = effect.get("SubAbility")?;
        require_fields(
            effect,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", rule),
                ("Duration", "Permanent"),
                ("RememberObjects", "Player.IsRemembered"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "CantGainLife"),
                ("ValidPlayer", "Player.IsRemembered"),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let rule = self.granted.len() as u16;
        self.granted.push(card_model::life_gain_ban());
        Some(Body::Effect(Mode {
            targets: vec![TargetFilter::AnyExceptSource],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::DealDamage {
                    to: TargetRef::Target(0),
                    amount: Amount::TriggeringAmount,
                    by: DamageBy::This,
                })),
                Effect::ForbidDamagedLifeGain { rule },
            ]),
        }))
    }

    /// D-1114. Keep the full write→read→clear chain local.
    /// EQ1 on a single recipient is the wording's “if a …”.
    pub(super) fn entrant_damage_bonus(
        &mut self,
        rec: &Record,
        exec: &str,
        r: &Record,
    ) -> Option<Body> {
        if self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        require_fields(
            rec,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Creature.Other+YouCtrl"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        let hit = r.get("NumDmg")?;
        let next = r.get("SubAbility")?;
        require_fields(
            r,
            &[
                ("DB", "DealDamage"),
                ("Defined", "TriggeredCardLKICopy"),
                ("NumDmg", hit),
                ("RememberDamaged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let pump = self.sub(next)?;
        let n = pump.get("NumAtt")?;
        let kind = pump.get("ConditionPresent")?;
        let subtype = kind.strip_prefix("Creature.")?;
        let clear = pump.get("SubAbility")?;
        require_fields(
            pump,
            &[
                ("DB", "Pump"),
                ("Defined", "Self"),
                ("NumAtt", n),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", kind),
                ("ConditionCompare", "EQ1"),
                ("ConditionDescription", pump.get("ConditionDescription")?),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        if !card_model::CREATURE_TYPES.contains(&subtype)
            || !["a", "an"].iter().any(|article| {
                self.oracle_says(
                    &format!("if {article} {subtype} is dealt damage this way,").to_lowercase(),
                )
            })
        {
            return None;
        }
        let power = i32::try_from(positive_keyword_number(n.strip_prefix('+')?)?).ok()?;
        let damage = Effect::DealDamage {
            to: TargetRef::Object(ObjRef::Triggering),
            amount: Amount::Fixed(positive_keyword_number(hit)?),
            by: DamageBy::This,
        };
        let bonus = Effect::If {
            test: Condition::Compare {
                amount: Amount::Noted(vec![Selector {
                    subtypes: vec![subtype.into()],
                    ..Selector::default()
                }]),
                cmp: Cmp::AtLeast,
                n: 1,
            },
            then: Box::new(Effect::Apply {
                what: ObjRef::This,
                effects: vec![ContinuousEffect::ModifyPT(power, 0)],
                until_end_of_turn: true,
            }),
        };
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![Effect::Note(Box::new(damage)), bonus]),
        }))
    }

    /// CR 201.5a. The creature that has this granted ability
    /// is the attacker. The second participant is its grantor.
    pub(super) fn granted_fight(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if self.granting != 1
            || self.in_effect
            || self.in_delayed
            || rec.get("Mode") != Some("Attacks")
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "Attacks"),
                ("ValidCard", "Card.Self"),
                ("Execute", exec),
                ("OptionalDecider", "You"),
            ],
        )?;
        let (_, action) = self.records.iter().find(|(name, _)| name == exec)?;
        require_fields(
            action,
            &[
                ("DB", "Fight"),
                ("Defined", "TriggeredAttackerLKICopy & OriginalHost"),
            ],
        )?;
        self.sub(exec)?;
        Some((exec, AbilityDef::attack_fight_grant()))
    }

    pub(super) fn damage_departure_draw(
        &mut self,
        rec: &'a Record,
    ) -> Option<(&'a str, AbilityDef)> {
        if self.granting != 0
            || self.in_effect
            || self.in_delayed
            || !self.permanent()
            || rec.get("Origin") != Some("Battlefield")
            || rec.get("Destination") != Some("Any")
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("ValidCard", "Card.Self"),
                ("Execute", exec),
            ],
        )?;
        let (_, repeat) = self.records.iter().find(|(name, _)| name == exec)?;
        let name = repeat.get("RepeatSubAbility")?;
        require_fields(
            repeat,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Player"),
                ("RepeatSubAbility", name),
            ],
        )?;
        let (_, draw) = self.records.iter().find(|(key, _)| key == name)?;
        let count = draw.get("NumCards")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("Defined", "Remembered"),
                ("NumCards", count),
            ],
        )?;
        if self.face.svars.get(count)?.as_str()
            != "TriggeredCard$TotalDamageThisTurn Card.RememberedPlayerCtrl"
        {
            return None;
        }
        self.sub(exec)?;
        self.sub(name)?;
        self.svar(count)?;
        Some((exec, AbilityDef::draw_for_damage_on_departure()))
    }

    /// CR 120.9, 510.2. Only these effects need the individual
    /// members of a recipient group. Keep the grouping explicit.
    pub(super) fn damage_dealers(&mut self, rec: &'a Record, exec: &'a str) -> Option<AbilityDef> {
        let source = rec.get("ValidSource")?;
        require_fields(
            rec,
            &[
                ("Mode", "DamageDoneOnce"),
                ("ValidSource", source),
                ("ValidTarget", "Player"),
                ("CombatDamage", "True"),
                ("Execute", exec),
                ("TriggerZones", "Battlefield"),
            ],
        )?;
        if !self.permanent() || self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        let filter = self.selector(source)?;
        if filter.controller != Who::You
            || !(filter.types == [CardType::Creature]
                || (filter.types.is_empty()
                    && !filter.subtypes.is_empty()
                    && filter
                        .subtypes
                        .iter()
                        .all(|s| card_model::is_creature_type(s))))
        {
            return None;
        }
        let action = self.sub(exec)?;
        let effect = match action.head()? {
            ("AB", "DigUntil") => {
                require_fields(
                    action,
                    &[
                        ("AB", "DigUntil"),
                        ("Cost", "Sac<1/Card.TriggeredSources>"),
                        ("Valid", "Creature.sharesCreatureTypeWith Sacrificed"),
                        ("FoundDestination", "Battlefield"),
                        ("RevealedDestination", "Library"),
                        ("RevealedLibraryPosition", "-1"),
                        ("RevealRandomOrder", "True"),
                    ],
                )?;
                Effect::SacrificeDealerForKin
            }
            // D-2490. Pay on resolution from this trigger's actual sources.
            // The normal lasting effect binds the rule to its original source.
            ("AB", "Effect") => {
                let rule = action.get("StaticAbilities")?;
                require_fields(
                    action,
                    &[
                        ("AB", "Effect"),
                        ("Cost", "Return<1/Card.TriggeredSources>"),
                        ("StaticAbilities", rule),
                    ],
                )?;
                require_fields(
                    self.sub(rule)?,
                    &[
                        ("Mode", "NumLoyaltyAct"),
                        ("ValidCard", "Card.EffectSource"),
                        ("Twice", "True"),
                    ],
                )?;
                let paid = self.effect(action, &mut Chain::default(), true, "AB", false, false)?;
                Effect::ReturnOneDealer(Box::new(paid))
            }
            ("DB", "PutCounter") => {
                let next = action.get("SubAbility")?;
                let kind = action.get("CounterType")?;
                let number = action.get("CounterNum")?;
                require_fields(
                    action,
                    &[
                        ("DB", "PutCounter"),
                        ("Defined", "TriggeredSources"),
                        ("CounterType", kind),
                        ("CounterNum", number),
                        ("SubAbility", next),
                    ],
                )?;
                require_fields(self.sub(next)?, &[("DB", "Draw")])?;
                Effect::Seq(vec![
                    Effect::PutCounters {
                        what: ObjRef::Noted,
                        kind: self.counter_kind(Some(kind))?,
                        count: Amount::Fixed(number.parse().ok().filter(|k| *k > 0)?),
                    },
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1),
                    },
                ])
            }
            _ => return None,
        };
        Some(AbilityDef::Triggered {
            when: Trigger::Damage {
                by: Some(ObjFilter::Matching(filter)),
                to: DamageTo::Player(Who::Any),
                combat: Some(true),
                per: DamagePer::RecipientWithSources,
            },
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect,
            }),
            intervening_if: None,
            once_each_turn: false,
        })
    }

    /// D-2149. The listener remembers a permanent. The
    /// return instead reads the new object created by the exile.
    pub(super) fn return_damage_source(&mut self, first: &'a Record) -> Option<Body> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let back = self.sub(next)?;
        let end = back.get("SubAbility")?;
        require_fields(
            back,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Exile {
                    what: ObjRef::Triggering,
                })),
                Effect::PutInto {
                    what: ObjRef::Noted,
                    to: CardDest::Battlefield { tapped: false },
                    controller: None,
                    shuffle: false,
                    counters: Vec::new(),
                    entering: Vec::new(),
                    transformed: false,
                    below: 0,
                },
            ]),
        }))
    }
}
