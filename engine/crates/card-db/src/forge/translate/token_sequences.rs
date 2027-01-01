//! Compile sequences that create tokens or copies, including references
//! to the original objects and the group just created.

use super::{
    Chain, Named, Rd, Record, Tx, at_eot, card_type, color, monarch_condition, require_fields,
};
use card_model::{
    AbilityDef, ActivationZone, Affected, Amount, Body, CardDest, CardType, Cmp, Condition,
    ContinuousEffect, CopyExcept, CopyWhat, Cost, DelayWindow, Effect, Keyword, Measure, Mode,
    ObjRef, PlayerRef, ReplaceWith, Replaces, Selector, TargetFilter, Trigger, TriggerStep, Who,
};

impl<'a> Tx<'a> {
    fn exile_copy_finish(&mut self, finish: &str) -> Option<()> {
        let exile = self.sub(finish)?;
        let cleanup = exile.get("SubAbility")?;
        require_fields(
            exile,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Self"),
                ("Origin", "Stack"),
                ("Destination", "Exile"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(())
    }

    /// D-480. This form copies cards after the exile and then exiles
    /// the spell itself. Only the first link changes under overload.
    pub(super) fn graveyard_copies(&mut self, first: &'a Record, all: bool) -> Option<Mode> {
        use card_model::{CardDest, CardZone, PlaySource};
        let next = first.get("SubAbility")?;
        let valid = first.get("ValidTgts")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("ValidTgts", valid),
                ("RememberChanged", "True"),
                ("SubAbility", next),
            ],
        )?;
        let cast = self.sub(next)?;
        // CR 608.2b,c. Two separate targeting clauses describe
        // one exile instruction. Both must feed the same copy pool.
        if !all
            && valid == "Instant.YouCtrl,Sorcery.YouCtrl"
            && cast.head() == Some(("DB", "ChangeZone"))
        {
            let play = cast.get("SubAbility")?;
            require_fields(
                cast,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", "Graveyard"),
                    ("Destination", "Exile"),
                    ("ValidTgts", "Instant.OppOwn,Sorcery.OppOwn"),
                    ("RememberChanged", "True"),
                    ("SubAbility", play),
                ],
            )?;
            let copy = self.sub(play)?;
            let finish = copy.get("SubAbility")?;
            require_fields(
                copy,
                &[
                    ("DB", "Play"),
                    ("Defined", "Remembered"),
                    ("CopyCard", "True"),
                    ("WithoutManaCost", "True"),
                    ("Amount", "All"),
                    ("SubAbility", finish),
                ],
            )?;
            self.exile_copy_finish(finish)?;
            return Some(Mode::copy_targeted_graveyard_spells());
        }
        let finish = cast.get("SubAbility")?;
        let amount = cast.get("Amount")?;
        let mut fields = vec![
            ("DB", "Play"),
            ("Defined", "Remembered"),
            ("Controller", "You"),
            ("CopyCard", "True"),
            ("WithoutManaCost", "True"),
            ("ValidSA", "Spell"),
            ("Optional", "True"),
            ("Amount", amount),
            ("SubAbility", finish),
        ];
        let (whose, from) = match (valid, amount) {
            ("Instant.YouOwn,Sorcery.YouOwn", "All") => {
                fields.push(("ValidZone", "Exile"));
                (Who::You, PlaySource::ExiledCopies)
            }
            // D-1214. Only the just-exiled target may be copied
            // repeatedly. Overload still copies each card once.
            ("Instant,Sorcery", n) if !all => {
                let n = n.parse::<u8>().ok().filter(|n| (2..=10).contains(n))?;
                fields.push(("AllowRepeats", "True"));
                (Who::Any, PlaySource::RepeatedExiledCopy(n))
            }
            _ => return None,
        };
        require_fields(cast, &fields)?;
        self.exile_copy_finish(finish)?;
        let cards = Selector {
            types: vec![CardType::Instant, CardType::Sorcery],
            ..Default::default()
        };
        let (targets, moved) = if all {
            (
                Vec::new(),
                Effect::MoveAll {
                    stat: None,
                    from: CardZone::Graveyard,
                    whose: PlayerRef::You,
                    random_bottom: false,
                    cards: vec![cards],
                    to: CardDest::Exile,
                    shuffle: false,
                    controller: None,
                },
            )
        } else {
            (
                vec![TargetFilter::CardInGraveyard { cards, whose }],
                Effect::Exile {
                    what: ObjRef::Target(0),
                },
            )
        };
        Some(Mode {
            targets,
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(moved)),
                Effect::PlayNow {
                    from,
                    cast_only: true,
                    spells: Vec::new(),
                    optional: true,
                    free: true,
                    count: None,
                },
                Effect::ThisSpellTo {
                    to: CardDest::Exile,
                    shuffle: false,
                },
            ]),
        })
    }

    /// CR 608.2h. The copied object is the permanent that left,
    /// even when its owner and last controller are different players.
    pub(super) fn exile_then_copies(&mut self, first: &'a Record) -> Option<Mode> {
        let valid = first.get("ValidTgts")?;
        let copy = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("ValidTgts", valid),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
                ("RememberLKI", "True"),
                ("SubAbility", copy),
            ],
        )?;
        let rec = self.sub(copy)?;
        let end = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("DB", "CopyPermanent"),
                ("Defined", "Remembered"),
                ("Controller", "NonRememberedController"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let cards = self.permanent_selector(valid)?;
        Some(Mode {
            targets: vec![TargetFilter::Permanent(vec![cards])],
            groups: Vec::new(),
            effect: Effect::ExileThenCopies,
        })
    }

    pub(super) fn copies_exiled_targets(&self, first: &Record) -> bool {
        first.head() == Some(("SP", "ChangeZone"))
            && first.get("Origin") == Some("Graveyard")
            && first.get("Destination") == Some("Exile")
            && first.get("RememberChanged") == Some("True")
            && first.get("SubAbility").is_some_and(|next| {
                self.records.iter().any(|(n, r)| {
                    if n != next {
                        return false;
                    }
                    let copies = |r: &Record| {
                        r.head() == Some(("DB", "Play")) && r.get("CopyCard").is_some()
                    };
                    copies(r)
                        || (r.head() == Some(("DB", "ChangeZone"))
                            && r.get("SubAbility").is_some_and(|play| {
                                self.records
                                    .iter()
                                    .any(|(id, body)| id == play && copies(body))
                            }))
                })
            })
    }

    /// D-776. One token creation and one simultaneous fight
    /// instruction. No other use of the two remembered sets.
    pub(super) fn token_fights(&mut self, first: &'a Record) -> Option<Mode> {
        let create = first.get("RepeatSubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "RepeatEach"),
                ("RepeatCards", "Creature.OppCtrl"),
                ("ChooseOrder", "True"),
                ("UseImprinted", "True"),
                ("RepeatSubAbility", create),
                ("ChangeZoneTable", "True"),
            ],
        )?;
        let next = self.sub(create)?;
        let fight = next.get("SubAbility")?;
        let token = next.get("TokenScript")?;
        require_fields(
            next,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("TokenOwner", "You"),
                ("RememberTokens", "True"),
                ("SubAbility", fight),
            ],
        )?;
        let paired = self.sub(fight)?;
        let end = paired.get("SubAbility")?;
        require_fields(
            paired,
            &[
                ("DB", "Fight"),
                ("Defined", "Imprinted & Remembered"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        self.ordinary_token(token);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::TokenFights {
                token: token.into(),
            },
        })
    }

    /// D-1694. The remembered set must consist of all and only the
    /// tokens from this creation. Card validation checks the nontoken gate.
    pub(super) fn opponents_create_copies(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.trig.entered
            || !self.trig.it_is_this
            || !self.permanent()
            || self.in_effect
            || self.granting != 0
        {
            return None;
        }
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "CopyPermanent"),
                ("Defined", "TriggeredCardLKICopy"),
                ("Controller", "Opponent"),
                ("RememberTokens", "True"),
                ("SubAbility", next),
            ],
        )?;
        let goad = self.permanent_token_goad(next)?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::OpponentsCreateCopies { goad },
        })
    }

    pub(super) fn goaded_tokens(&mut self, first: &'a Record) -> Option<Mode> {
        if self.granting != 0
            || self.in_effect
            || self.in_delayed
            || self.memory
            || !self.permanent()
        {
            return None;
        }
        let token = first.get("TokenScript")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("TokenOwner", "Player"),
                ("TokenTapped", "True"),
                ("RememberTokens", "True"),
                ("SubAbility", next),
            ],
        )?;
        let goad = self.permanent_token_goad(next)?;
        self.ordinary_token(token);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::CreateGoadedTokens {
                token: token.into(),
                goad,
            },
        })
    }

    fn permanent_token_goad(&mut self, next: &str) -> Option<u16> {
        let record = self.sub(next)?;
        let clear = record.get("SubAbility")?;
        require_fields(
            record,
            &[
                ("DB", "Goad"),
                ("Defined", "Remembered"),
                ("Duration", "Permanent"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let goad = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::CombatRule {
            affected: Affected::Remembered,
            rule: card_model::CombatRule::Goad,
        });
        Some(goad)
    }

    /// D-1357. Both tests use the same list of actual copy tokens.
    pub(super) fn unique_copy(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        let target = first.get("ValidTgts")?;
        let kind =
            card_type(target.strip_suffix(".YouCtrl+doesNotShareNameWith OtherYourBattlefield")?)?;
        if !card_model::KeepByType::PERMANENT_TYPES.contains(&kind)
            || self.memory
            || self.in_effect
            || self.granting != 0
        {
            return None;
        }
        require_fields(
            first,
            &[
                ("AB", "CopyPermanent"),
                ("Cost", first.get("Cost")?),
                ("Defined", "Targeted"),
                ("RememberTokens", "True"),
                ("NonLegendary", "True"),
                ("ValidTgts", target),
                ("SorcerySpeed", "True"),
                ("SubAbility", next),
            ],
        )?;
        let untap = self.sub(next)?;
        let scry = untap.get("SubAbility")?;
        require_fields(
            untap,
            &[
                ("DB", "Untap"),
                ("Defined", "Self"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card.Aura"),
                ("SubAbility", scry),
            ],
        )?;
        let scry = self.sub(scry)?;
        let n = scry.get("ScryNum")?;
        let clear = scry.get("SubAbility")?;
        require_fields(
            scry,
            &[
                ("DB", "Scry"),
                ("ScryNum", n),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card.Aura"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let n = n.parse::<u32>().ok().filter(|&n| n > 0)?;
        Some(Mode {
            targets: vec![TargetFilter::UniqueName(kind)],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::CopyPermanent {
                    what: CopyWhat::Obj(ObjRef::Target(0)),
                    count: Amount::Fixed(1),
                    except: vec![CopyExcept::NotLegendary],
                    gains: Vec::new(),
                    tapped: false,
                    attacking: false,
                })),
                Effect::If {
                    test: Condition::Compare {
                        amount: Amount::Noted(vec![Selector {
                            subtypes: vec!["Aura".into()],
                            ..Default::default()
                        }]),
                        cmp: Cmp::AtLeast,
                        n: 1,
                    },
                    then: Box::new(Effect::Seq(vec![
                        Effect::Untap { what: ObjRef::This },
                        Effect::Scry {
                            who: PlayerRef::You,
                            amount: Amount::Fixed(n),
                        },
                    ])),
                },
            ]),
        })
    }

    /// D-840. Animate grants the dies ability after the copies enter.
    /// Both grants and the delayed sacrifice use the same actual tokens.
    pub(super) fn copies_with_death_draw(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        let target = first.get("ValidTgts")?;
        require_fields(
            first,
            &[
                ("AB", "CopyPermanent"),
                ("Cost", first.get("Cost")?),
                ("ValidTgts", target),
                ("PumpKeywords", "Haste"),
                ("AtEOT", "Sacrifice"),
                ("SorcerySpeed", "True"),
                ("RememberTokens", "True"),
                ("SubAbility", next),
            ],
        )?;
        if self.memory
            || self.in_effect
            || self.granting != 0
            || target.split('.').next() != Some("Creature")
        {
            return None;
        }
        let target = self.permanent_selector(target)?;
        let grant = self.sub(next)?;
        let dies = grant.get("Triggers")?;
        let cleanup = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Animate"),
                ("Defined", "Remembered"),
                ("Triggers", dies),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let trigger = self.sub(dies)?;
        let draw = trigger.get("Execute")?;
        require_fields(
            trigger,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Graveyard"),
                ("ValidCard", "Card.Self"),
                ("Execute", draw),
            ],
        )?;
        require_fields(self.sub(draw)?, &[("DB", "Draw")])?;
        let index = self.granted.len() as u16;
        self.granted.push(card_model::draw_on_death());
        Some(Mode {
            targets: vec![TargetFilter::Permanent(vec![target])],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::CopyPermanent {
                    what: CopyWhat::Obj(ObjRef::Target(0)),
                    count: Amount::Fixed(1),
                    except: Vec::new(),
                    gains: Vec::new(),
                    tapped: false,
                    attacking: false,
                })),
                Effect::Apply {
                    what: ObjRef::Noted,
                    effects: vec![
                        ContinuousEffect::AddKeywords(vec![Keyword::Haste]),
                        ContinuousEffect::GrantAbilities(vec![index]),
                    ],
                    until_end_of_turn: false,
                },
                self.delayed_ending(
                    "Sacrifice",
                    TriggerStep::EndStep,
                    Who::Any,
                    ObjRef::Noted,
                    true,
                ),
            ]),
        })
    }

    pub(super) fn linked_token_choice(rec: &Record) -> bool {
        rec.head() == Some(("AB", "ChangeZone"))
            && rec.get("Origin") == Some("Exile")
            && rec.get("Destination") == Some("Graveyard")
            && rec.get("ChangeType") == Some("Card.ExiledWithSource")
    }

    /// D-961. The activation chooses its own single card as it
    /// resolves. Both token instructions refer to that same choice.
    pub(super) fn linked_tokens(&mut self, first: &'a Record) -> Option<Mode> {
        let mut name = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "ChangeZone"),
                ("Cost", first.get("Cost")?),
                ("Mandatory", "True"),
                ("Hidden", "True"),
                ("Origin", "Exile"),
                ("Destination", "Graveyard"),
                ("ChangeType", "Card.ExiledWithSource"),
                ("ChangeNum", "1"),
                ("Imprint", "True"),
                ("SubAbility", name),
            ],
        )?;
        let mut parts = vec![
            Effect::ChooseLinkedCard,
            Effect::PutInto {
                what: ObjRef::Noted,
                to: CardDest::Graveyard,
                shuffle: false,
                controller: None,
                counters: Vec::new(),
                transformed: false,
                below: 0,
                entering: Vec::new(),
            },
        ];
        for filter in ["Land", "Card.nonLand"] {
            let token = self.sub(name)?;
            let key = token.get("TokenScript")?;
            name = token.get("SubAbility")?;
            require_fields(
                token,
                &[
                    ("DB", "Token"),
                    ("TokenScript", key),
                    ("ConditionDefined", "Imprinted"),
                    ("ConditionPresent", filter),
                    ("SubAbility", name),
                ],
            )?;
            self.ordinary_token(key);
            parts.push(Effect::If {
                test: Condition::Compare {
                    amount: Amount::Noted(vec![self.card_selector(filter)?]),
                    cmp: Cmp::Exactly,
                    n: 1,
                },
                then: Box::new(Effect::CreateToken {
                    token: key.into(),
                    count: Amount::Fixed(1),
                    who: PlayerRef::You,
                }),
            });
        }
        require_fields(
            self.sub(name)?,
            &[("DB", "Cleanup"), ("ClearImprinted", "True")],
        )?;
        Some(Mode {
            targets: vec![],
            groups: vec![],
            effect: Effect::Seq(parts),
        })
    }

    /// D-1274. The copied permanent spell receives a continuous
    /// grant. Neither the original nor a copy of its result gets it.
    pub(super) fn grant_permanent_copy(&mut self, first: &'a Record) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "CopySpellAbility"),
                ("Defined", "TriggeredSpellAbility"),
                ("MayChooseTarget", "True"),
                ("RememberNewCard", "True"),
                ("SubAbility", next),
            ],
        )?;
        let give = self.sub(next)?;
        let end = give.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "Animate"),
            ("ConditionDefined", "Remembered"),
            ("ConditionPresent", "Permanent"),
            ("Defined", "Remembered"),
            ("Keywords", "Haste"),
            ("Duration", "Permanent"),
            ("SubAbility", end),
        ];
        let listener = give.get("Triggers");
        if let Some(name) = listener {
            fields.push(("Triggers", name));
        }
        require_fields(give, &fields)?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let Some(listener) = listener else {
            return Some(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::CopySpellWithHaste,
            });
        };
        let trigger = self.sub(listener)?;
        let sac = trigger.get("Execute")?;
        require_fields(
            trigger,
            &[
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("Execute", sac),
            ],
        )?;
        require_fields(self.sub(sac)?, &[("DB", "Sacrifice")])?;
        let ability = self.give(vec![card_model::sacrifice_self_each_end_step()])[0];
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::CopySpell {
                haste_and_sacrifice: Some(ability),
                uncopyable: false,
                copier: None,
                what: ObjRef::Triggering,
                count: Amount::Fixed(1),
                new_targets: true,
                except: Vec::new(),
            },
        })
    }

    /// CR 603.7c,d, 611.2c. Freeze the power bonus now. Damage
    /// can come from another creature acquired later this turn.
    pub(super) fn combat_exile_copies(&mut self, first: &'a Record) -> Option<Mode> {
        let valid = first.get("ValidTgts")?;
        if !matches!(
            valid,
            "Instant.YouCtrl,Sorcery.YouCtrl" | "Instant.YouOwn,Sorcery.YouOwn"
        ) {
            return None;
        }
        let pump = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Origin", "Graveyard"),
                ("Destination", "Exile"),
                ("ValidTgts", valid),
                ("RememberChanged", "True"),
                ("SubAbility", pump),
            ],
        )?;
        let pump = self.sub(pump)?;
        let power = pump.get("NumAtt")?;
        let next = pump.get("SubAbility")?;
        require_fields(
            pump,
            &[
                ("DB", "PumpAll"),
                ("ValidCards", "Creature.YouCtrl"),
                ("NumAtt", power),
                ("SubAbility", next),
            ],
        )?;
        if self.svar(power.strip_prefix('+')?)? != "Remembered$CardManaCost" {
            return None;
        }
        let grant = self.sub(next)?;
        let damage = grant.get("Triggers")?;
        let clear = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Remembered"),
                ("Triggers", damage),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let damage = self.sub(damage)?;
        let action = damage.get("Execute")?;
        require_fields(
            damage,
            &[
                ("Mode", "DamageDone"),
                ("ValidSource", "Creature.YouCtrl"),
                ("ValidTarget", "Player"),
                ("CombatDamage", "True"),
                ("Execute", action),
            ],
        )?;
        require_fields(
            self.sub(action)?,
            &[
                ("DB", "Play"),
                ("Defined", "Remembered"),
                ("Amount", "All"),
                ("CopyCard", "True"),
                ("WithoutManaCost", "True"),
                ("ValidSA", "Spell"),
                ("Optional", "True"),
            ],
        )?;
        let affected = Selector {
            types: vec![CardType::Creature],
            controller: Who::You,
            ..Selector::default()
        };
        let ability = self.granted.len() as u16;
        self.granted.push(AbilityDef::Triggered {
            when: Trigger::Damage {
                by: Some(card_model::ObjFilter::Matching(affected.clone())),
                to: card_model::DamageTo::Player(Who::Any),
                combat: Some(true),
                per: card_model::DamagePer::Each,
            },
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::PlayNow {
                    from: card_model::PlaySource::DelayedExiledCopy,
                    cast_only: true,
                    free: true,
                    optional: true,
                    count: Some(1),
                    spells: Vec::new(),
                },
            }),
        });
        let signed = |amount| {
            Box::new(card_model::Signed {
                negative: false,
                amount,
            })
        };
        Some(Mode {
            targets: vec![TargetFilter::CardInGraveyard {
                whose: Who::You,
                cards: Selector {
                    types: vec![CardType::Instant, CardType::Sorcery],
                    ..Selector::default()
                },
            }],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::Exile {
                    what: ObjRef::Target(0),
                })),
                Effect::ApplyAll {
                    affected,
                    effects: vec![ContinuousEffect::ModifyPTBy {
                        power: signed(Amount::NotedTotal(Measure::ManaValue)),
                        toughness: signed(Amount::Fixed(0)),
                    }],
                    until_end_of_turn: true,
                },
                Effect::DelayedTrigger {
                    ability,
                    window: DelayWindow::ThisTurn,
                    player: None,
                    amount: None,
                    objects: Some(ObjRef::Noted),
                    one: true,
                    every_time: true,
                },
            ]),
        })
    }

    // D-1323. The imprint and static cleanup implement a single
    // simultaneous entry, not a triggered ability on the stack.
    pub(super) fn next_entry_copy(&mut self, first: &'a Record) -> Option<Mode> {
        let valid = first.get("ValidTgts")?;
        let replace = first.get("ReplacementEffects")?;
        let stop = first.get("Triggers")?;
        require_fields(
            first,
            &[
                ("SP", "Effect"),
                ("ValidTgts", "Creature.nonLegendary"),
                ("RememberObjects", "Targeted"),
                ("ReplacementEffects", replace),
                ("Triggers", stop),
            ],
        )?;
        let entry = self.sub(replace)?;
        let copy = entry.get("ReplaceWith")?;
        require_fields(
            entry,
            &[
                ("Event", "Moved"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Creature,Planeswalker"),
                ("ReplaceWith", copy),
                ("Layer", "Copy"),
                ("ReplacementResult", "Updated"),
            ],
        )?;
        let action = self.sub(copy)?;
        let imprint = action.get("SubAbility")?;
        require_fields(
            action,
            &[
                ("DB", "Clone"),
                ("Defined", "Remembered"),
                ("CloneTarget", "ReplacedCard"),
                ("SubAbility", imprint),
            ],
        )?;
        require_fields(
            self.sub(imprint)?,
            &[("DB", "Pump"), ("ImprintCards", "ReplacedCard")],
        )?;
        let cleanup = self.sub(stop)?;
        let amount = cleanup.get("CheckSVar")?;
        let remove = cleanup.get("Execute")?;
        require_fields(
            cleanup,
            &[
                ("Mode", "ChangesZoneAll"),
                ("CheckSVar", amount),
                ("Execute", remove),
                ("Static", "True"),
            ],
        )?;
        if self.svar(amount)? != "Imprinted$Amount" {
            return None;
        }
        require_fields(
            self.sub(remove)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
                ("Defined", "Self"),
            ],
        )?;
        let mut chain = Chain::default();
        let slot = self.target_slots_of(valid, 1, 1, &mut chain, false, false)?;
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(AbilityDef::Replacement {
            replaces: Replaces::OtherEnters(Selector {
                types: vec![CardType::Creature, CardType::Planeswalker],
                ..Selector::default()
            }),
            with: ReplaceWith::EntersAsRememberedCopy,
        });
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Lasting {
                abilities: vec![index],
                about: Some(ObjRef::Target(slot)),
                until_end_of_turn: true,
                while_source: false,
                until_your_next_turn: false,
                until_your_turn_begins: false,
                until_your_next_end_step: false,
            },
        })
    }

    /// D-1429. Each choice belongs to only the following creation.
    /// Do not reuse the first choice, even when both links have X.
    pub(super) fn shared_tokens(&mut self, mut choice: &'a Record) -> Option<Mode> {
        let mut effects = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        loop {
            let key = choice.get("SubAbility")?;
            if !seen.insert(key) {
                return None;
            }
            require_fields(
                choice,
                &[
                    (if effects.is_empty() { "SP" } else { "DB" }, "ChoosePlayer"),
                    ("Defined", "You"),
                    ("Choices", "Player.Opponent"),
                    ("SubAbility", key),
                ],
            )?;
            let make = self.sub(key)?;
            if make.head() == Some(("DB", "GainLife")) && !effects.is_empty() {
                let yours = make.get("LifeAmount")?;
                let other = make.get("SubAbility")?;
                require_fields(
                    make,
                    &[
                        ("DB", "GainLife"),
                        ("Defined", "You"),
                        ("LifeAmount", yours),
                        ("SubAbility", other),
                    ],
                )?;
                let second = self.sub(other)?;
                let theirs = second.get("LifeAmount")?;
                require_fields(
                    second,
                    &[
                        ("DB", "GainLife"),
                        ("Defined", "ChosenPlayer"),
                        ("LifeAmount", theirs),
                    ],
                )?;
                let scale = self
                    .svar(yours)?
                    .strip_prefix("Count$Valid Creature.YouCtrl")?;
                if self
                    .svar(theirs)?
                    .strip_prefix("Count$Valid Creature.ChosenCtrl")?
                    != scale
                {
                    return None;
                }
                let n = match scale {
                    "" => 1,
                    "/Twice" => 2,
                    _ => return None,
                };
                effects.push(Effect::ChooseOpponent(
                    card_model::OpponentAction::ShareCreatureLife(n),
                ));
                break;
            }
            let token = make.get("TokenScript")?;
            let mut fields = vec![
                ("DB", "Token"),
                ("TokenScript", token),
                ("TokenOwner", ".Chosen,You"),
            ];
            let next = make.get("SubAbility");
            if let Some(after) = next {
                fields.push(("SubAbility", after));
            }
            let sized =
                self.known.sized_tokens.contains(token) && !self.known.aura_tokens.contains(token);
            let mut number = |n: &str| match n {
                "X" if self.has_x_cost && self.svar(n) == Some("Count$xPaid") => Some(Amount::X),
                _ => Some(Amount::Fixed(n.parse().ok()?)),
            };
            let count = if let Some(n) = make.get("TokenAmount") {
                fields.push(("TokenAmount", n));
                number(n)?
            } else {
                Amount::Fixed(1)
            };
            let who = PlayerRef::Each;
            let create = if sized {
                let (p, t) = (make.get("TokenPower")?, make.get("TokenToughness")?);
                fields.extend([("TokenPower", p), ("TokenToughness", t)]);
                let stats = Box::new((number(p)?, number(t)?));
                self.token_script(token);
                Effect::CreateSizedToken {
                    token: token.into(),
                    count,
                    stats,
                    who,
                    tapped: false,
                    attacking: false,
                }
            } else {
                self.ordinary_token(token);
                Effect::CreateToken {
                    token: token.into(),
                    count,
                    who,
                }
            };
            require_fields(make, &fields)?;
            effects.push(Effect::ChooseOpponent(
                card_model::OpponentAction::ShareTokens(Box::new(create)),
            ));
            let Some(after) = next else {
                break;
            };
            choice = self.sub(after)?;
        }
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: if effects.len() == 1 {
                effects.pop()?
            } else {
                Effect::Seq(effects)
            },
        })
    }

    pub(super) fn tokens_for_graveyards(&mut self, first: &'a Record, root: &str) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        let filter = first.get("ChangeType")?;
        let who = match filter {
            "Card" => PlayerRef::Each,
            "Card.OppCtrl" => PlayerRef::EachOpponent,
            _ => return None,
        };
        let mut fields = vec![
            (root, "ChangeZoneAll"),
            ("Origin", "Graveyard"),
            ("Destination", "Exile"),
            ("ChangeType", filter),
            ("RememberChanged", "True"),
            ("SubAbility", next),
        ];
        if root == "AB" {
            fields.push(("Cost", first.get("Cost")?));
            if first.get("Planeswalker").is_some() {
                fields.push(("Planeswalker", "True"));
                if first.get("Ultimate").is_some() {
                    fields.push(("Ultimate", "True"));
                }
            }
        }
        require_fields(first, &fields)?;
        let make = self.sub(next)?;
        let count = make.get("TokenAmount")?;
        let token = make.get("TokenScript")?;
        let mut fields = vec![
            ("DB", "Token"),
            ("TokenAmount", count),
            ("TokenScript", token),
        ];
        if let Some(clear) = make.get("SubAbility") {
            fields.push(("SubAbility", clear));
            let clear = self.sub(clear)?;
            let mut cleanup = vec![("DB", "Cleanup"), ("ClearRemembered", "True")];
            if clear.get("ClearChosenCard").is_some() {
                cleanup.push(("ClearChosenCard", "True"));
            }
            require_fields(clear, &cleanup)?;
        }
        require_fields(make, &fields)?;
        let count = match self.svar(count)? {
            "Remembered$Amount" if who == PlayerRef::Each => Amount::Noted(Vec::new()),
            "Count$ValidExile Creature.IsRemembered$GreatestCardPower" => {
                Amount::GreatestPowerExiled
            }
            _ => return None,
        };
        if token.is_empty() || token.contains(',') || token == "Chosen" {
            return None;
        }
        self.ordinary_token(token);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::ExileGraveyard { who })),
                Effect::CreateToken {
                    token: token.to_string(),
                    count,
                    who: PlayerRef::You,
                },
            ]),
        })
    }

    /// D-1801. Keep the same group of tokens for a filtered counter
    /// instruction and the subsequent unfiltered delayed ability.
    pub(super) fn copy_then_lore(&mut self, first: &'a Record) -> Option<Mode> {
        let add = first.get("SubAbility")?;
        let valid = first.get("ValidTgts")?;
        let end = first.get("AtEOT")?;
        let (action, step, whose) = at_eot(end)?;
        if !matches!(action, "Sacrifice" | "Exile" | "Destroy") {
            return None;
        }
        require_fields(
            first,
            &[
                ("DB", "CopyPermanent"),
                ("ValidTgts", valid),
                ("PumpKeywords", "Haste"),
                ("AtEOT", end),
                ("RememberTokens", "True"),
                ("SubAbility", add),
            ],
        )?;
        let put = self.sub(add)?;
        let max = put.get("CounterNum")?;
        let clean = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Remembered.Saga"),
                ("CounterType", "LORE"),
                ("CounterNum", max),
                ("UpTo", "True"),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let max = max.parse::<u32>().ok().filter(|n| *n > 0)?;
        let target = self.permanent_selector(valid)?;
        let copy = Effect::CopyPermanent {
            what: CopyWhat::Obj(ObjRef::Target(0)),
            count: Amount::Fixed(1),
            except: Vec::new(),
            gains: vec![Keyword::Haste],
            tapped: false,
            attacking: false,
        };
        let delayed = self.delayed_ending(action, step, whose, ObjRef::Noted, true);
        Some(Mode {
            targets: vec![TargetFilter::Permanent(vec![target])],
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(copy)),
                Effect::AddLoreToCopies { max },
                delayed,
            ]),
        })
    }

    /// D-470, D-2813. The same simultaneous creation can follow
    /// either a destination check or an unconditional destruction count.
    fn tokens_for_remembered_controllers(
        &mut self,
        repeat: &'a Record,
        token_name: &str,
        body: &'a Record,
        key: &str,
    ) -> Option<()> {
        let cleanup = repeat.get("SubAbility")?;
        require_fields(
            repeat,
            &[
                ("DB", "RepeatEach"),
                ("DefinedCards", "DirectRemembered"),
                ("ChangeZoneTable", "True"),
                ("RepeatSubAbility", token_name),
                ("UseImprinted", "True"),
                ("SubAbility", cleanup),
            ],
        )?;
        let clear = self.sub(cleanup)?;
        let flag = clear.get("ClearRemembered")?;
        if !flag.eq_ignore_ascii_case("True") {
            return None;
        }
        require_fields(clear, &[("DB", "Cleanup"), ("ClearRemembered", flag)])?;
        require_fields(
            body,
            &[
                ("DB", "Token"),
                ("TokenScript", key),
                ("TokenOwner", "ImprintedController"),
            ],
        )?;
        Some(())
    }

    /// CR 608.2h–i. Reward the last controller for each permanent
    /// actually destroyed, even if its destination was changed.
    pub(super) fn destroyed_permanent_tokens(&mut self, first: &'a Record) -> Option<Mode> {
        let valid = first.get("ValidCards")?;
        let repeat_name = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "DestroyAll"),
                ("ValidCards", valid),
                ("RememberDestroyed", "True"),
                ("SubAbility", repeat_name),
            ],
        )?;
        let what = self.resolving_filter(|tx| tx.selector(valid))?;
        let repeat = self.sub(repeat_name)?;
        let token_name = repeat.get("RepeatSubAbility")?;
        let body = self.sub(token_name)?;
        let key = body.get("TokenScript")?;
        self.tokens_for_remembered_controllers(repeat, token_name, body, key)?;
        self.ordinary_token(key);
        let count = Amount::Noted(vec![Selector {
            controller: Who::You,
            ..Selector::default()
        }]);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(Effect::DestroyAll(what))),
                Effect::CreateToken {
                    token: key.into(),
                    who: PlayerRef::NotedControllers,
                    count: Amount::PerPlayer(Box::new(count)),
                },
            ]),
        })
    }

    /// D-470. Keep one simultaneous move followed by one
    /// simultaneous batch for the original controllers.
    pub(super) fn moved_target_tokens(&mut self, first: &'a Record) -> Option<Mode> {
        let repeat_name = first.get("SubAbility")?;
        let repeat = self.sub(repeat_name)?;
        let token_name = repeat.get("RepeatSubAbility")?;
        let body = self.sub(token_name)?;
        let key = body.get("TokenScript")?;
        let mut chain = Chain::default();
        let (_, api) = first.head()?;
        let rd = Rd::new(first, api);
        self.target_slots(&rd, &mut chain, false)?;
        let exiled = api == "ChangeZone";
        let moves = if exiled {
            require_fields(
                first,
                &[
                    ("SP", "ChangeZone"),
                    ("Origin", "Battlefield"),
                    ("Destination", "Exile"),
                    ("ValidTgts", "Creature"),
                    ("TargetMin", "X"),
                    ("TargetMax", "X"),
                    ("RememberLKI", "True"),
                    ("SubAbility", repeat_name),
                ],
            )?;
            if chain.groups.first()?.variable != Some(card_model::VariableTargets::ExactlyX) {
                return None;
            }
            self.tokens_for_remembered_controllers(repeat, token_name, body, key)?;
            Effect::EachTarget(Box::new(Effect::Exile {
                what: ObjRef::Target(0),
            }))
        } else {
            let max = first.get("TargetMax")?;
            require_fields(
                first,
                &[
                    ("DB", "Destroy"),
                    ("ValidTgts", first.get("ValidTgts")?),
                    ("TargetMin", "0"),
                    ("TargetMax", max),
                    ("SubAbility", repeat_name),
                ],
            )?;
            if chain.groups.len() != 1
                || chain.groups[0].variable.is_some()
                || chain.targets.len() < 2
                || !chain
                    .targets
                    .iter()
                    .all(|f| matches!(f, TargetFilter::Creature | TargetFilter::Permanent(_)))
            {
                return None;
            }
            require_fields(
                repeat,
                &[
                    ("DB", "RepeatEach"),
                    ("DefinedCards", "Targeted"),
                    ("ChangeZoneTable", "True"),
                    ("RepeatSubAbility", token_name),
                ],
            )?;
            require_fields(
                body,
                &[
                    ("DB", "Token"),
                    ("TokenScript", key),
                    ("TokenOwner", "RememberedController"),
                    ("ConditionDefined", "Remembered"),
                    ("ConditionPresent", "Card.inRealZoneGraveyard"),
                ],
            )?;
            Effect::Together(
                (0..chain.targets.len() as u8)
                    .map(|slot| Effect::Destroy {
                        what: ObjRef::Target(slot),
                    })
                    .collect(),
            )
        };
        self.ordinary_token(key);
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::Note(Box::new(moves)),
                Effect::TokensForMoved {
                    token: key.into(),
                    exiled,
                },
            ]),
        })
    }

    /// D-651. Gather all opponents' answers before handling the shared
    /// event. The temporary counter must start and finish at zero.
    pub(super) fn token_offer(&mut self, first: &'a Record, triggered: bool) -> Option<Mode> {
        let draw = first.head() == Some(("SP", "Draw"));
        let mut sequence = Vec::new();
        let start = if draw {
            let step = first.get("SubAbility")?;
            require_fields(first, &[("SP", "Draw"), ("SubAbility", step)])?;
            sequence.push(Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::Fixed(1),
            });
            self.sub(step)?
        } else {
            first
        };
        let repeat = if triggered {
            start
        } else {
            let name = start.get("SubAbility")?;
            let key = start.get("TokenScript")?;
            let mut fields = vec![
                (if draw { "DB" } else { "SP" }, "Token"),
                ("TokenScript", key),
                ("TokenOwner", "You"),
                ("SubAbility", name),
            ];
            if !draw {
                fields.push(("TokenAmount", "X"));
            }
            require_fields(start, &fields)?;
            self.sub(name)?
        };
        let action = repeat.get("RepeatSubAbility")?;
        let final_name = repeat.get("SubAbility")?;
        let opponents = if triggered {
            "Opponent"
        } else {
            "Player.Opponent"
        };
        let mut fields = vec![
            ("DB", "RepeatEach"),
            ("RepeatSubAbility", action),
            ("SubAbility", final_name),
            ("RepeatPlayers", opponents),
            ("ChangeZoneTable", "True"),
            ("RepeatOptionalForEachPlayer", "True"),
        ];
        if let Some(prompt) = repeat.get("RepeatOptionalMessage") {
            fields.push(("RepeatOptionalMessage", prompt));
        }
        require_fields(repeat, &fields)?;
        let mut share = self.sub(action)?;
        let mut reward = self.sub(final_name)?;
        if draw {
            let create = share.get("SubAbility")?;
            require_fields(
                share,
                &[
                    ("DB", "Draw"),
                    ("Defined", "Player.IsRemembered"),
                    ("SubAbility", create),
                ],
            )?;
            share = self.sub(create)?;
            let create = reward.get("SubAbility")?;
            require_fields(
                reward,
                &[("DB", "Draw"), ("NumCards", "X"), ("SubAbility", create)],
            )?;
            reward = self.sub(create)?;
        }
        let key = share.get("TokenScript")?;
        let clear = reward.get("SubAbility")?;
        let count = if triggered {
            require_fields(
                share,
                &[
                    ("DB", "Token"),
                    ("TokenOwner", "Player.IsRemembered"),
                    ("TokenScript", key),
                    ("RememberTokens", "True"),
                ],
            )?;
            require_fields(
                reward,
                &[
                    ("DB", "Token"),
                    ("TokenAmount", "X"),
                    ("TokenScript", key),
                    ("SubAbility", clear),
                ],
            )?;
            if self.svar("X")? != "PlayerCountRememberedOwner$Amount" {
                return None;
            }
            require_fields(
                self.sub(clear)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            Amount::Fixed(1)
        } else {
            if start.get("TokenScript")? != key {
                return None;
            }
            let inc = share.get("SubAbility")?;
            let mut fields = vec![
                ("DB", "Token"),
                ("TokenOwner", "Player.IsRemembered"),
                ("TokenScript", key),
                ("SubAbility", inc),
            ];
            if !draw {
                fields.push(("TokenAmount", "X"));
            }
            require_fields(share, &fields)?;
            let (counter, product) = if draw { ("X", "X") } else { ("Y", "Z") };
            require_fields(
                reward,
                &[
                    ("DB", "Token"),
                    ("TokenAmount", product),
                    ("TokenScript", key),
                    ("TokenOwner", "You"),
                    ("SubAbility", clear),
                ],
            )?;
            if self.svar(counter)? != "Number$0" {
                return None;
            }
            require_fields(
                self.sub(inc)?,
                &[
                    ("DB", "StoreSVar"),
                    ("SVar", counter),
                    ("Type", "CountSVar"),
                    ("Expression", &format!("{counter}/Plus.1")),
                ],
            )?;
            require_fields(
                self.sub(clear)?,
                &[
                    ("DB", "StoreSVar"),
                    ("SVar", counter),
                    ("Type", "Number"),
                    ("Expression", "0"),
                ],
            )?;
            let count = if draw {
                Amount::Fixed(1)
            } else {
                if !self.has_x_cost
                    || self.svar("X")? != "Count$xPaid"
                    || self.svar("Z")? != "SVar$X/Times.Y"
                {
                    return None;
                }
                Amount::X
            };
            sequence.push(Effect::CreateToken {
                token: key.into(),
                count: count.clone(),
                who: PlayerRef::You,
            });
            count
        };
        self.ordinary_token(key);
        let offer = Effect::OfferTokens {
            token: key.into(),
            count,
            draw,
        };
        let effect = if triggered {
            offer
        } else {
            sequence.push(offer);
            Effect::Seq(sequence)
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect,
        })
    }

    /// D-2508. Only the tokens created here receive the old counters.
    pub(super) fn departed_counters_on_tokens(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.in_trigger
            || !self.trig.left
            || !matches!(self.trig.named("TriggeredCard"), Some(Named::It))
            || self.in_delayed
            || self.in_effect
        {
            return None;
        }
        let token = first.get("TokenScript")?;
        let put = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("TokenOwner", "You"),
                ("RememberTokens", "True"),
                ("SubAbility", put),
            ],
        )?;
        let put = self.sub(put)?;
        let done = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Remembered"),
                ("CounterType", "EachFromSource"),
                ("EachFromSource", "TriggeredCardLKICopy"),
                ("SubAbility", done),
            ],
        )?;
        require_fields(
            self.sub(done)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        self.ordinary_token(token);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::TokenWithDepartedCounters {
                token: token.into(),
            },
        })
    }

    /// CR 608.2h. One total for all remaining legal targets.
    pub(super) fn investigate_for_players(&mut self, rec: &'a Record) -> Option<Mode> {
        let max = rec.get("TargetMax")?;
        let next = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("SP", "Pump"),
                ("ValidTgts", "Player"),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("SubAbility", next),
            ],
        )?;
        let action = self.sub(next)?;
        let n = action.get("Num")?;
        require_fields(action, &[("DB", "Investigate"), ("Num", n)])?;
        if self.svar(max)? != "PlayerCountPlayers$Amount"
            || self.svar(n)? != "Count$Valid Creature.TargetedPlayerCtrl"
        {
            return None;
        }
        let mut chain = Chain::default();
        self.target_slots_of("Player", 0, 1, &mut chain, false, false)?;
        chain.groups[0].variable = Some(card_model::VariableTargets::AnyNumber);
        let token = "c_a_clue_draw".to_string();
        self.ordinary_token(&token);
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Investigate {
                token,
                count: Amount::ControlledByTargets(CardType::Creature),
                who: PlayerRef::You,
            },
        })
    }

    /// CR 608.2b,c,h. The first target creates tokens before
    /// counting that player's permanents for the second target.
    pub(super) fn tokens_then_shrink(&mut self, rec: &'a Record) -> Option<Mode> {
        let token = rec.get("TokenScript")?;
        let count = rec.get("TokenAmount")?;
        let link = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("SP", "Token"),
                ("ValidTgts", "Player"),
                ("TokenOwner", "TargetedPlayer"),
                ("TokenAmount", count),
                ("TokenScript", token),
                ("SubAbility", link),
            ],
        )?;
        if token.is_empty() || token.contains(',') || self.svar(count)? != "Count$xPaid" {
            return None;
        }
        let pump = self.sub(link)?;
        let delta = pump.get("NumAtt")?;
        require_fields(
            pump,
            &[
                ("DB", "Pump"),
                ("NumAtt", delta),
                ("NumDef", delta),
                ("ValidTgts", "Creature"),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
            ],
        )?;
        let kind = card_model::CreatureType::named(
            self.svar(delta.strip_prefix('-')?)?
                .strip_prefix("Count$Valid ")?
                .strip_suffix(".TargetedPlayerCtrl")?,
        )?;
        self.ordinary_token(token);
        Some(Mode::tokens_then_shrink(token, kind))
    }

    /// D-664. A target-only Pump introduces the player used by the
    /// following token count, but the spell's controller creates them.
    pub(super) fn tokens_for_one_player(&mut self, pump: &'a Record) -> Option<Mode> {
        let next = pump.get("SubAbility")?;
        require_fields(
            pump,
            &[
                ("DB", "Pump"),
                ("ValidTgts", "Player"),
                ("SubAbility", next),
            ],
        )?;
        let create = self.sub(next)?;
        let number = create.get("TokenAmount")?;
        let token = create.get("TokenScript")?;
        require_fields(
            create,
            &[
                ("DB", "Token"),
                ("TokenOwner", "You"),
                ("TokenAmount", number),
                ("TokenScript", token),
            ],
        )?;
        if self.svar(number)? != "Count$Valid Creature.TargetedPlayerCtrl"
            || token.is_empty()
            || token.contains(',')
        {
            return None;
        }
        self.ordinary_token(token);
        Some(Mode {
            targets: vec![TargetFilter::Player],
            groups: Vec::new(),
            effect: Effect::CreateToken {
                who: PlayerRef::You,
                token: token.to_string(),
                count: Amount::ControlledByTargets(CardType::Creature),
            },
        })
    }

    /// D-738. The spell controller creates the tokens once.
    /// The selected players determine only the quantity.
    pub(super) fn tokens_for_opponents(&mut self, rec: &'a Record) -> Option<Mode> {
        let max = rec.get("TargetMax")?;
        let token = rec.get("TokenScript")?;
        let number = rec.get("TokenAmount")?;
        let valid = rec.get("ValidTgts")?;
        require_fields(
            rec,
            &[
                ("SP", "Token"),
                ("ValidTgts", valid),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("TokenAmount", number),
                ("TokenOwner", "You"),
                ("TokenScript", token),
            ],
        )?;
        if !matches!(valid, "Opponent" | "Player.Opponent")
            || self.svar(max)? != "PlayerCountOpponents$Amount"
            || token.is_empty()
            || token.contains(',')
        {
            return None;
        }
        let kind = card_type(
            self.svar(number)?
                .strip_prefix("Count$Valid ")?
                .strip_suffix(".TargetedPlayerCtrl")?,
        )?;
        if !matches!(
            kind,
            CardType::Creature
                | CardType::Artifact
                | CardType::Land
                | CardType::Enchantment
                | CardType::Planeswalker
        ) {
            return None;
        }
        self.ordinary_token(token);
        let mut chain = Chain::default();
        self.target_slots_of(valid, 0, 1, &mut chain, false, false)?;
        chain.groups[0].variable = Some(card_model::VariableTargets::AnyNumber);
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::CreateToken {
                who: PlayerRef::You,
                token: token.to_string(),
                count: Amount::ControlledByTargets(kind),
            },
        })
    }

    pub(super) fn life_token(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.trig.spell
            || self.optional_trigger
            || self.has_x_cost
            || self.svar("X")? != "TriggeredCard$CardManaCost"
        {
            return None;
        }
        let token = first.get("TokenScript")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "Token"),
                ("Cost", "PayLife<X>"),
                ("TokenScript", token),
                ("TokenOwner", "You"),
                ("RememberTokens", "True"),
                ("SubAbility", next),
            ],
        )?;
        let put = self.sub(next)?;
        let kind = put.get("CounterType")?;
        let end = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Remembered"),
                ("CounterType", kind),
                ("CounterNum", "X"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        self.ordinary_token(token);
        let create = Effect::CreateToken {
            token: token.into(),
            who: PlayerRef::You,
            count: Amount::Fixed(1),
        };
        let put = Effect::PutCounters {
            what: ObjRef::Noted,
            kind: self.counter_kind(Some(kind))?,
            count: Amount::X,
        };
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::SetX(Amount::TriggeringSpellManaValue),
                Effect::Pay {
                    who: PlayerRef::You,
                    cost: Cost {
                        life_x: true,
                        ..Default::default()
                    },
                    paid: Box::new(Effect::Seq(vec![Effect::Note(Box::new(create)), put])),
                    unpaid: Box::new(Effect::Seq(Vec::new())),
                },
            ]),
        })
    }

    /// D-629. Use one bound for discover, its condition and the reward.
    pub(super) fn discover_for_tokens(&mut self, first: &'a Record) -> Option<Mode> {
        let num = first.get("Num")?;
        let limit: u32 = num.parse().ok()?;
        if limit == 0 || num != limit.to_string() {
            return None;
        }
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Discover"),
                ("Num", num),
                ("RememberDiscovered", "True"),
                ("SubAbility", next),
            ],
        )?;
        let make = self.sub(next)?;
        let token = make.get("TokenScript")?;
        let clear = make.get("SubAbility")?;
        require_fields(
            make,
            &[
                ("DB", "Token"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", &format!("Card.cmcLT{limit}")),
                ("TokenScript", token),
                (
                    "TokenAmount",
                    &format!("Remembered$CardManaCost/NMinus.{limit}"),
                ),
                ("TokenTapped", "True"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        self.ordinary_token(token);
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::DiscoverForTokens {
                limit,
                token: token.into(),
            },
        })
    }

    /// CR 603.7b. One instruction watches the token group
    /// actually produced, independently of the cards to return.
    fn token_departure_action(&mut self, trigger: &str) -> Option<&'a Record> {
        let when = self.sub(trigger)?;
        let action = when.get("Execute")?;
        require_fields(
            when,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Battlefield"),
                ("Destination", "Any"),
                ("ValidCard", "Card.IsImprinted"),
                ("Execute", action),
                ("TriggerZones", "Command"),
            ],
        )?;
        self.sub(action)
    }

    /// D-1246. The returned cards are the chosen exile payment,
    /// excluding the source. Cost validation requires disjoint sets.
    pub(super) fn exile_cost_for_token(&mut self, rec: &'a Record) -> Option<Body> {
        if self.in_effect
            || self.granting != 0
            || self.from_zone != ActivationZone::Battlefield
            || !self.permanent()
            || !self.oracle_says("when that token leaves the battlefield")
        {
            return None;
        }
        let token = rec.get("TokenScript")?;
        let monitor = rec.get("SubAbility")?;
        require_fields(
            rec,
            &[
                ("AB", "Token"),
                ("Cost", rec.get("Cost")?),
                ("TokenScript", token),
                ("RememberTokens", "True"),
                ("SubAbility", monitor),
            ],
        )?;
        let link = self.sub(monitor)?;
        let trigger = link.get("Triggers")?;
        let end = link.get("SubAbility")?;
        require_fields(
            link,
            &[
                ("DB", "Effect"),
                ("Triggers", trigger),
                ("RememberObjects", "ExiledCards.Other"),
                ("ForgetOnMoved", "Exile"),
                ("ImprintCards", "Remembered"),
                ("Duration", "Permanent"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        require_fields(
            self.token_departure_action(trigger)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("Tapped", "True"),
            ],
        )?;
        self.ordinary_token(token);
        let departure = self.granted.len() as u16;
        self.granted.push(card_model::token_departure_battlefield());
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::TokenForExileCost {
                token: token.into(),
                departure,
            },
        }))
    }

    /// CR 701.17c. Forge keeps the created tokens imprinted
    /// separately from the cards milled in the next instruction.
    pub(super) fn token_then_mill(&mut self, rec: &'a Record) -> Option<Body> {
        if self.in_effect
            || self.granting != 0
            || self.from_zone != ActivationZone::Battlefield
            || !self.permanent()
        {
            return None;
        }
        let token = rec.get("TokenScript")?;
        let mill = rec.get("SubAbility")?;
        let mut fields = vec![
            ("AB", "Token"),
            ("Cost", rec.get("Cost")?),
            ("TokenScript", token),
            ("TokenOwner", "You"),
            ("ImprintTokens", "True"),
            ("SubAbility", mill),
        ];
        if rec.get("Planeswalker").is_some() {
            fields.push(("Planeswalker", "True"));
        }
        require_fields(rec, &fields)?;
        let mill = self.sub(mill)?;
        let count = mill.get("NumCards")?;
        let put = mill.get("SubAbility")?;
        require_fields(
            mill,
            &[
                ("DB", "Mill"),
                ("Defined", "You"),
                ("NumCards", count),
                ("RememberMilled", "True"),
                ("SubAbility", put),
            ],
        )?;
        let count = count.parse::<u32>().ok().filter(|n| *n > 0)?;
        let put = self.sub(put)?;
        let kind = put.get("CounterType")?;
        let test = put.get("ConditionPresent")?;
        let cleanup = put.get("SubAbility")?;
        require_fields(
            put,
            &[
                ("DB", "PutCounter"),
                ("Defined", "Imprinted"),
                ("CounterType", kind),
                ("CounterNum", "1"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", test),
                ("ConditionCompare", "GE1"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearImprinted", "True"),
            ],
        )?;
        let color = color(test.strip_prefix("Card.")?)?;
        let kind = self.counter_kind(Some(kind))?;
        self.ordinary_token(token);
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::TokenThenMill {
                token: token.into(),
                count,
                color,
                kind,
            },
        }))
    }

    /// D-700. Forge uses a command-zone effect to connect two
    /// sets of objects. The return happens once, on first departure.
    pub(super) fn exile_top_for_token(&mut self, rec: &Record) -> Option<Body> {
        if self.in_effect
            || self.granting != 0
            || self.from_zone != ActivationZone::Battlefield
            || !self.permanent()
            || !self.oracle_says("look at it")
            || !self.oracle_says("when that token leaves the battlefield")
        {
            return None;
        }
        let name = rec.get("SubAbility")?;
        let mut fields = vec![
            ("AB", "Dig"),
            ("Cost", rec.get("Cost")?),
            ("DigNum", "1"),
            ("ChangeNum", "1"),
            ("DestinationZone", "Exile"),
            ("RememberChanged", "True"),
            ("ExileFaceDown", "True"),
            ("SubAbility", name),
        ];
        if rec.get("Planeswalker").is_some() {
            fields.push(("Planeswalker", "True"));
        }
        require_fields(rec, &fields)?;
        let make = self.sub(name)?;
        let token = make.get("TokenScript")?;
        let monitor = make.get("SubAbility")?;
        require_fields(
            make,
            &[
                ("DB", "Token"),
                ("TokenScript", token),
                ("ImprintTokens", "True"),
                ("SubAbility", monitor),
            ],
        )?;
        let link = self.sub(monitor)?;
        let trigger = link.get("Triggers")?;
        let look = link.get("StaticAbilities")?;
        let cleanup = link.get("SubAbility")?;
        require_fields(
            link,
            &[
                ("DB", "Effect"),
                ("Triggers", trigger),
                ("StaticAbilities", look),
                ("RememberObjects", "RememberedLKI"),
                ("ForgetOnMoved", "Exile"),
                ("ImprintCards", "Imprinted"),
                ("Duration", "Permanent"),
                ("SubAbility", cleanup),
            ],
        )?;
        require_fields(
            self.sub(cleanup)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearImprinted", "True"),
            ],
        )?;
        require_fields(
            self.sub(look)?,
            &[
                ("Mode", "Continuous"),
                ("MayLookAt", "You"),
                ("Affected", "Card.IsRemembered"),
                ("AffectedZone", "Exile"),
            ],
        )?;
        let return_card = self.token_departure_action(trigger)?;
        let end = return_card.get("SubAbility")?;
        require_fields(
            return_card,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "RememberedLKI"),
                ("Origin", "Exile"),
                ("Destination", "Hand"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Self"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
            ],
        )?;
        self.ordinary_token(token);
        let departure = self.granted.len() as u16;
        self.granted.push(card_model::token_departure_return());
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ExileTopForToken {
                token: token.into(),
                departure,
            },
        }))
    }

    /// CR 608.2h, 707.9a. One optional target, two complementary
    /// instructions. Only the copy on the source retains this trigger.
    pub(super) fn conditional_copy(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.in_trigger
            || !self.permanent()
            || self.in_delayed
            || self.optional_trigger
            || self.in_spell
        {
            return None;
        }
        let retain = first.get("AddSVars")?;
        let test = first.get("ConditionCheckSVar")?;
        let valid = first.get("ValidTgts")?;
        let next = first.get("SubAbility")?;
        if self.sub(retain)? != first || self.svar(test)? != "Count$Monarch.1.0" {
            return None;
        }
        require_fields(
            first,
            &[
                ("DB", "Clone"),
                ("Optional", "True"),
                ("GainThisAbility", "True"),
                ("AddSVars", retain),
                ("ValidTgts", valid),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("ConditionCheckSVar", test),
                ("ConditionSVarCompare", "LT1"),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(next)?,
            &[
                ("DB", "CopyPermanent"),
                ("Optional", "True"),
                ("Defined", "Targeted"),
                ("ConditionCheckSVar", test),
                ("ConditionSVarCompare", "GE1"),
            ],
        )?;
        let mut chain = Chain::default();
        self.target(&Rd::new(first, "Clone"), &mut chain, false)?;
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::Permanent(_) | TargetFilter::Creature]
        ) {
            return None;
        }
        let what = ObjRef::Target(0);
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::IfElse {
                test: monarch_condition(Who::You),
                then: Box::new(Effect::May(Box::new(Effect::CopyPermanent {
                    what: card_model::CopyWhat::Obj(what),
                    count: Amount::Fixed(1),
                    except: vec![],
                    gains: vec![],
                    tapped: false,
                    attacking: false,
                }))),
                otherwise: Box::new(Effect::May(Box::new(Effect::BecomeCopy {
                    recipient: None,
                    what,
                    except: vec![],
                    keep_ability: true,
                    until_end_of_turn: false,
                }))),
            },
        })
    }
}
