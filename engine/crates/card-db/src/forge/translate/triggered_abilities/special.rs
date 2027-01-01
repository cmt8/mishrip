//! Independent triggers, phase actions, command-zone effects and Cases.

use super::super::{Record, TrigCtx, Tx, require_fields};
use card_model::{
    AbilityDef, Affected, Amount, BasicLandType, Body, CardType, Color, Condition,
    ContinuousEffect, Effect, ManaType, Mode, ObjFilter, ObjRef, PlayerRef, Selector, TargetFilter,
    TargetGroup, Trigger, TriggerStep, Who,
};

impl<'a> Tx<'a> {
    /// A referenced DB record with the context of an independent
    /// triggered ability. The granting ability owns the link.
    pub(in super::super) fn linked_trigger(
        &mut self,
        exec: &str,
        when: Trigger,
        ctx: TrigCtx,
    ) -> Option<u16> {
        let saved = (
            self.in_trigger,
            self.optional_trigger,
            std::mem::replace(&mut self.trig, ctx),
            self.memory,
        );
        self.in_trigger = true;
        self.optional_trigger = false;
        self.memory = false;
        let body = match self.sub(exec) {
            Some(r) => self.body(r, true, "DB"),
            None => None,
        };
        (
            self.in_trigger,
            self.optional_trigger,
            self.trig,
            self.memory,
        ) = saved;
        let index = self.granted.len() as u16;
        self.granted.push(AbilityDef::Triggered {
            when,
            intervening_if: None,
            body: body?,
            once_each_turn: false,
        });
        Some(index)
    }

    pub(super) fn noted_life_upkeep(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if rec.get("Phase") != Some("Upkeep") {
            return None;
        }
        let exec = rec.get("Execute")?;
        let (_, draw) = self.records.iter().find(|(name, _)| name == exec)?;
        let note = draw.get("SubAbility")?;
        if draw.head() != Some(("DB", "Draw"))
            || !self
                .face
                .keywords
                .iter()
                .any(|k| k.strip_prefix("ETBReplacement:Other:") == Some(note))
        {
            return None;
        }
        require_fields(
            rec,
            &[
                ("Mode", "Phase"),
                ("Phase", "Upkeep"),
                ("ValidPlayer", "You"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        let (count, value) = self.life_note_fields(note)?;
        require_fields(
            self.sub(exec)?,
            &[
                ("DB", "Draw"),
                ("ConditionCheckSVar", count),
                ("ConditionSVarCompare", &format!("GE{value}")),
                ("NumCards", "1"),
                ("SubAbility", note),
            ],
        )?;
        Some((exec, AbilityDef::noted_life_upkeep()))
    }

    /// One trigger line: a triggered ability added to `out` (with its line and the name
    /// of what it executes), or a second event for an ability already there.
    /// D-608. The empty Pump selects the opposing player.
    /// ResolvedLimit refers to actual mana production here.
    pub(super) fn main_phase_mana(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
            || rec.get("Phase") != Some("Main1,Main2")
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "Phase"),
                ("Phase", "Main1,Main2"),
                ("ValidPlayer", "You"),
                ("OptionalDecider", "You"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
                ("ResolvedLimit", "1"),
            ],
        )?;
        let pump = self.sub(exec)?;
        let sub = pump.get("SubAbility")?;
        require_fields(
            pump,
            &[
                ("DB", "Pump"),
                ("ValidTgts", "Opponent"),
                ("SubAbility", sub),
            ],
        )?;
        let mana = self.sub(sub)?;
        let amount = mana.get("Amount")?;
        require_fields(
            mana,
            &[("DB", "Mana"), ("Amount", amount), ("Produced", "Any")],
        )?;
        let kind = BasicLandType::named(
            self.svar(amount)?
                .strip_prefix("Count$Valid ")?
                .strip_suffix(".TargetedPlayerCtrl")?,
        )?;
        let suffix = if kind == BasicLandType::Plains {
            ""
        } else {
            "s"
        };
        if !self.oracle_says(&format!("at the beginning of each of your main phases, if you haven't added mana with this ability this turn, you may add x mana of any one color, where x is the number of {}{suffix} target opponent controls.", kind.name()).to_lowercase()) {
            return None;
        }
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::MainBeforeMana,
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: vec![TargetFilter::Opponent],
                    groups: Vec::new(),
                    effect: Effect::May(Box::new(Effect::AddManaOf {
                        who: PlayerRef::You,
                        of: Color::ALL.into_iter().map(ManaType::from_color).collect(),
                        amount: Amount::TargetLands(kind),
                    })),
                }),
            },
        ))
    }

    pub(in super::super) fn printed_case(&self) -> bool {
        self.granting == 0
            && !self.in_effect
            && !self.in_delayed
            && self.face.types.iter().any(|t| t == "Case")
            && self.face.types.iter().any(|t| t == "Enchantment")
    }

    /// D-626. Check the solve requirement twice. Enable the solved
    /// spell trigger at cast time, with no check when it resolves.
    pub(super) fn case_ability(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if !self.printed_case() {
            return None;
        }
        let exec = rec.get("Execute")?;
        let action = self.sub(exec)?;
        let body = |effect| {
            Body::Effect(Mode {
                effect,
                targets: Vec::new(),
                groups: Vec::new(),
            })
        };
        match rec.get("IsPresent")? {
            present if rec.get("IsPresent2") == Some("Card.Self+!IsSolved") => {
                let kind =
                    card_model::CreatureType::named(present.strip_suffix(".YouCtrl+IsSuspected")?)?;
                require_fields(
                    rec,
                    &[
                        ("Mode", "Phase"),
                        ("Phase", "End of Turn"),
                        ("ValidPlayer", "You"),
                        ("TriggerZones", "Battlefield"),
                        ("IsPresent", present),
                        ("PresentCompare", "EQ0"),
                        ("IsPresent2", "Card.Self+!IsSolved"),
                        ("Execute", exec),
                    ],
                )?;
                require_fields(
                    action,
                    &[
                        ("DB", "AlterAttribute"),
                        ("Defined", "Self"),
                        ("Attributes", "Solved"),
                    ],
                )?;
                Some((
                    exec,
                    AbilityDef::Triggered {
                        when: Trigger::BeginningOf {
                            step: TriggerStep::EndStep,
                            whose: Who::You,
                        },
                        body: body(Effect::SolveCase),
                        intervening_if: Some(Condition::ToSolveWithoutSuspected(kind)),
                        once_each_turn: false,
                    },
                ))
            }
            "Card.Self+!IsSolved" => {
                let check = rec.get("CheckSVar")?;
                let cmp = rec.get("SVarCompare")?;
                let threshold = cmp
                    .strip_prefix("GE")?
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n > 0)?;
                require_fields(
                    rec,
                    &[
                        ("Mode", "Phase"),
                        ("Phase", "End of Turn"),
                        ("ValidPlayer", "You"),
                        ("TriggerZones", "Battlefield"),
                        ("CheckSVar", check),
                        ("SVarCompare", cmp),
                        ("IsPresent", "Card.Self+!IsSolved"),
                        ("Execute", exec),
                    ],
                )?;
                require_fields(
                    action,
                    &[
                        ("DB", "AlterAttribute"),
                        ("Defined", "Self"),
                        ("Attributes", "Solved"),
                    ],
                )?;
                let expression = if check.starts_with("Count$") {
                    check
                } else {
                    self.svar(check)?
                };
                let count = match expression {
                    "Count$Valid Land.YouCtrl" => Amount::Count(self.selector("Land.YouCtrl")?),
                    "Count$LifeYouGainedThisTurn" => Amount::LifeThisTurn {
                        players: Who::You,
                        gained: true,
                    },
                    "Count$ThisTurnCast_Instant.YouCtrl,Sorcery.YouCtrl" => {
                        self.cast_this_turn("Instant.YouCtrl,Sorcery.YouCtrl")?
                    }
                    _ => return None,
                };
                Some((
                    exec,
                    AbilityDef::Triggered {
                        when: Trigger::BeginningOf {
                            step: TriggerStep::EndStep,
                            whose: Who::You,
                        },
                        body: body(Effect::SolveCase),
                        intervening_if: Some(Condition::ToSolve { count, threshold }),
                        once_each_turn: false,
                    },
                ))
            }
            "Card.Self+IsSolved" => {
                require_fields(
                    rec,
                    &[
                        ("Mode", "SpellCast"),
                        ("IsPresent", "Card.Self+IsSolved"),
                        ("ValidCard", "Instant,Sorcery"),
                        ("ValidActivatingPlayer", "You"),
                        ("TriggerZones", "Battlefield"),
                        ("Execute", exec),
                    ],
                )?;
                require_fields(action, &[("DB", "Draw")])?;
                let index = self.granted.len() as u16;
                self.granted.push(AbilityDef::Triggered {
                    when: Trigger::Cast {
                        by: Who::You,
                        types: vec![CardType::Instant, CardType::Sorcery],
                        spells: Vec::new(),
                        nth: None,
                        copies: false,
                    },
                    body: body(Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1),
                    }),
                    intervening_if: None,
                    once_each_turn: false,
                });
                Some((
                    exec,
                    AbilityDef::Static {
                        affected: Affected::This,
                        only_if: Some(Condition::Solved),
                        effects: vec![ContinuousEffect::GrantAbilities(vec![index])],
                    },
                ))
            }
            _ => None,
        }
    }

    /// D-2018. The granted self-reference means the permanent
    /// with the ability (CR 700.7), even if its characteristics change.
    pub(super) fn destroy_namesake(
        &mut self,
        trigger: &'a Record,
        exec: &'a str,
    ) -> Option<AbilityDef> {
        if self.granting != 1 || self.in_effect || self.in_delayed || !self.permanent() {
            return None;
        }
        require_fields(
            trigger,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Creature.Self"),
                ("Execute", exec),
            ],
        )?;
        require_fields(
            self.sub(exec)?,
            &[
                ("DB", "Destroy"),
                ("ValidTgts", "Creature.Other+sameName"),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
            ],
        )?;
        Some(AbilityDef::Triggered {
            when: Trigger::Enters(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: vec![TargetFilter::OtherCreatureSharingName],
                groups: vec![TargetGroup {
                    first: 0,
                    count: 1,
                    min: 0,
                    one_graveyard: false,
                    division: None,
                    variable: None,
                    pair: None,
                }],
                effect: Effect::Destroy {
                    what: ObjRef::Target(0),
                },
            }),
        })
    }

    /// D-2311. Preserve a command-only self check, or merge a complete
    /// pair of zone-specific rows into one eminence trigger. The two
    /// rows must have identical event filters and a shared instruction.
    pub(super) fn command_self_trigger(&self, rec: &Record) -> Option<Condition> {
        if !matches!(
            rec.get("IsPresent"),
            Some("Card.StrictlySelf" | "Card.Self")
        ) || self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
        {
            return None;
        }
        let exec = rec.get("Execute")?;
        if rec.get("IsPresent") == Some("Card.Self")
            && self.oracle_says("is in the command zone,")
            && require_fields(
                rec,
                &[
                    ("Mode", "Phase"),
                    ("Phase", "Upkeep"),
                    ("ValidPlayer", "You"),
                    ("TriggerZones", "Command"),
                    ("PresentZone", "Command"),
                    ("IsPresent", "Card.Self"),
                    ("Execute", exec),
                ],
            )
            .is_some()
        {
            return Some(Condition::SourceInCommand);
        }
        if rec.get("IsPresent") != Some("Card.StrictlySelf")
            || !self.oracle_says("is in the command zone or on the battlefield")
        {
            return None;
        }
        let event = match rec.get("Mode")? {
            "Phase" => vec![
                ("Mode", "Phase"),
                ("Phase", "BeginCombat"),
                ("ValidPlayer", "You"),
            ],
            "AttackersDeclared" => {
                let valid = rec.get("ValidAttackers")?;
                card_model::CreatureType::named(
                    valid.strip_prefix("Card.")?.strip_suffix("+YouCtrl")?,
                )?;
                vec![("Mode", "AttackersDeclared"), ("ValidAttackers", valid)]
            }
            "ChangesZone" => {
                let valid = rec.get("ValidCard")?;
                card_model::CreatureType::named(valid.strip_suffix(".YouCtrl+!token+Other")?)?;
                vec![
                    ("Mode", "ChangesZone"),
                    ("Origin", "Any"),
                    ("Destination", "Battlefield"),
                    ("ValidCard", valid),
                ]
            }
            _ => return None,
        };
        let paired: Vec<_> = self
            .face
            .triggers
            .iter()
            .filter(|t| t.get("Execute") == Some(exec))
            .collect();
        let [first, second] = paired.as_slice() else {
            return None;
        };
        let zones = match first.get("TriggerZones")? {
            "Command" => ["Command", "Battlefield"],
            "Battlefield" => ["Battlefield", "Command"],
            _ => return None,
        };
        for (row, zone, secondary) in [(first, zones[0], false), (second, zones[1], true)] {
            let mut fields = event.clone();
            fields.extend([
                ("TriggerZones", zone),
                ("PresentZone", zone),
                ("IsPresent", "Card.StrictlySelf"),
                ("Execute", exec),
            ]);
            if secondary {
                fields.push(("Secondary", "True"));
            }
            require_fields(row, &fields)?;
        }
        Some(Condition::SourceInCommandOrBattlefield)
    }

    /// D-2718. Match the stack grant and the single-use expiration
    /// together. The latter is a Forge implementation detail, not
    /// a separate trigger to put on the stack.
    pub(super) fn next_cascade_and_planeswalk(&mut self, r: &'a Record) -> Option<Body> {
        let grant = r.get("StaticAbilities")?;
        let expires = r.get("Triggers")?;
        let next = r.get("SubAbility")?;
        require_fields(
            r,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", grant),
                ("Triggers", expires),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(grant)?,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.YouCtrl"),
                ("AffectedZone", "Stack"),
                ("AddKeyword", "Cascade"),
            ],
        )?;
        let expires = self.sub(expires)?;
        let remove = expires.get("Execute")?;
        require_fields(
            expires,
            &[
                ("Mode", "SpellCast"),
                ("EffectZone", "Command"),
                ("ValidCard", "Card.YouCtrl"),
                ("Execute", remove),
                ("Static", "True"),
            ],
        )?;
        require_fields(
            self.sub(remove)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Command"),
                ("Destination", "Exile"),
                ("Defined", "Self"),
            ],
        )?;
        require_fields(
            self.sub(next)?,
            &[("DB", "Planeswalk"), ("Optional", "True")],
        )?;
        let trigger = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(card_model::cascade());
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::NextCascadeAndMayPlaneswalk { trigger },
        }))
    }

    /// CR 603.5, 608.2b–d. Announce any legal creature. Offer
    /// destruction only if its status matches on resolution.
    pub(super) fn may_destroy_by_status(r: &Record) -> Option<Body> {
        let property = r.get("ConditionPresent")?;
        let tapped = match property {
            "Creature.tapped" => true,
            "Creature.untapped" => false,
            _ => return None,
        };
        require_fields(
            r,
            &[
                ("DB", "Destroy"),
                ("ValidTgts", "Creature"),
                ("ConditionDefined", "Targeted"),
                ("ConditionPresent", property),
            ],
        )?;
        let what = ObjRef::Target(0);
        Some(Body::Effect(Mode {
            targets: vec![TargetFilter::Creature],
            groups: Vec::new(),
            effect: Effect::If {
                test: Condition::Is {
                    what,
                    matches: vec![Selector {
                        tapped: Some(tapped),
                        ..Default::default()
                    }],
                    negated: false,
                },
                then: Box::new(Effect::May(Box::new(Effect::Destroy { what }))),
            },
        }))
    }
}
