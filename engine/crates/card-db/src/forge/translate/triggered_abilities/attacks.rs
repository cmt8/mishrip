//! Declared attackers, defenders and creatures put onto the battlefield attacking.

use super::super::{Chain, Rd, Record, Tx, card_type, positive_keyword_number, require_fields};
use card_model::{
    AbilityDef, Affected, Amount, AttackCheck, Attacked, Body, CardType, CombatRule, Condition,
    ContinuousEffect, Cost, Effect, HandShown, Keyword, Mode, ObjFilter, ObjRef, Picker, PlayerRef,
    Selector, TargetFilter, Trigger, TriggerStep, Who,
};

impl<'a> Tx<'a> {
    /// CR 608.2h. Distinguish players still being attacked from the
    /// players originally chosen at declaration.
    pub(super) fn attack_exile_discount(&mut self, rec: &Record, exec: &str) -> Option<AbilityDef> {
        require_fields(
            rec,
            &[
                ("Mode", "AttackersDeclared"),
                ("AttackingPlayer", "You"),
                ("Execute", exec),
                ("TriggerZones", "Battlefield"),
            ],
        )?;
        if !self.permanent()
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.oracle_says("number of players being attacked")
        {
            return None;
        }
        let dig = self.sub(exec)?;
        let n = dig.get("DigNum")?;
        let grant = dig.get("SubAbility")?;
        require_fields(
            dig,
            &[
                ("DB", "Dig"),
                ("DigNum", n),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("RememberChanged", "True"),
                ("SubAbility", grant),
            ],
        )?;
        if self.svar(n)? != "TriggeredPlayersAttackedTarget$Amount" {
            return None;
        }
        let give = self.sub(grant)?;
        let abilities = give.get("StaticAbilities")?;
        let (reduce, cast) = abilities.split_once(',')?;
        let clear = give.get("SubAbility")?;
        require_fields(
            give,
            &[
                ("DB", "Effect"),
                ("StaticAbilities", abilities),
                ("RememberObjects", "Remembered"),
                ("SetChosenNumber", n),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(reduce.trim())?,
            &[
                ("Mode", "ReduceCost"),
                ("ValidCard", "Card.wasCastFromExile"),
                ("Type", "Spell"),
                ("Activator", "You"),
                ("Amount", "Count$ChosenNumber"),
            ],
        )?;
        require_fields(
            self.sub(cast.trim())?,
            &[
                ("Mode", "Continuous"),
                ("Affected", "Card.IsRemembered+nonLand"),
                ("AffectedZone", "Exile"),
                ("MayPlay", "True"),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let reduction = u16::try_from(self.granted.len()).ok()?;
        let permission = reduction.checked_add(1)?;
        self.granted
            .push(AbilityDef::OriginReductionX(card_model::CastOrigin::Exile));
        self.granted.push(AbilityDef::cast_exiled_spells());
        Some(AbilityDef::exile_for_attacked_players(
            reduction, permission,
        ))
    }

    /// D-1845. Each condition is checked in sequence after the optional
    /// reveal and mandatory creature entry. No secondary card choice.
    pub(super) fn scry_attack(&mut self, rec: &Record, exec: &str, r: &'a Record) -> Option<Body> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        require_fields(
            rec,
            &[
                ("Mode", "AttackersDeclared"),
                ("AttackingPlayer", "You"),
                ("Execute", exec),
                ("TriggerZones", "Battlefield"),
            ],
        )?;
        let scry = r.get("ScryNum")?;
        let dig = r.get("SubAbility")?;
        require_fields(r, &[("DB", "Scry"), ("ScryNum", scry), ("SubAbility", dig)])?;
        let n = positive_keyword_number(scry)?;
        let dig = self.sub(dig)?;
        let mut next = dig.get("SubAbility")?;
        require_fields(
            dig,
            &[
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("RevealOptional", "True"),
                ("RememberRevealed", "True"),
                ("ChangeValid", "Creature.IsRemembered"),
                ("DestinationZone", "Battlefield"),
                ("Tapped", "True"),
                ("Attacking", "True"),
                ("SubAbility", next),
            ],
        )?;
        let mut grants = Vec::new();
        loop {
            let step = self.sub(next)?;
            if step.head() == Some(("DB", "Cleanup")) {
                require_fields(step, &[("DB", "Cleanup"), ("ClearRemembered", "True")])?;
                break;
            }
            let test = step.get("ConditionPresent")?;
            let kw = step.get("KW")?;
            next = step.get("SubAbility")?;
            require_fields(
                step,
                &[
                    ("DB", "Pump"),
                    ("Defined", "Remembered"),
                    ("KW", kw),
                    ("Duration", "UntilYourNextTurn"),
                    ("ConditionPresent", test),
                    ("SubAbility", next),
                ],
            )?;
            let kind = card_model::CreatureType::named(test.strip_suffix(".YouCtrl")?)?;
            let word = match kw {
                "Trample" => Keyword::Trample,
                "Hexproof" => Keyword::Hexproof,
                "Flying" => Keyword::Flying,
                "Vigilance" => Keyword::Vigilance,
                _ => return None,
            };
            if grants.contains(&(kind, word)) {
                return None;
            }
            grants.push((kind, word));
        }
        if grants.is_empty() {
            return None;
        }
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::scry_attack(n, &grants),
        }))
    }

    /// D-702. The declaration triggers the first reward. The
    /// follow-up uses the current attackers at resolution.
    pub(super) fn attacked_player_rewards(&mut self, r: &Record) -> Option<Body> {
        let sub = r.get("SubAbility")?;
        let next = self.sub(sub)?;
        let opponents = "Player.Opponent+controlsCreature.attacking Player.EnchantedBy";
        let effects = match r.head()? {
            ("DB", "Token") => {
                let token = r.get("TokenScript")?;
                require_fields(
                    r,
                    &[("DB", "Token"), ("TokenScript", token), ("SubAbility", sub)],
                )?;
                require_fields(
                    next,
                    &[
                        ("DB", "Token"),
                        ("TokenScript", token),
                        ("TokenOwner", opponents),
                    ],
                )?;
                self.ordinary_token(token);
                [PlayerRef::You, PlayerRef::AttackingEnchantedPlayer].map(|who| {
                    Effect::CreateToken {
                        token: token.into(),
                        count: Amount::Fixed(1),
                        who,
                    }
                })
            }
            ("DB", "Draw") => {
                require_fields(
                    r,
                    &[("DB", "Draw"), ("Defined", "You"), ("SubAbility", sub)],
                )?;
                require_fields(next, &[("DB", "Draw"), ("Defined", opponents)])?;
                [PlayerRef::You, PlayerRef::AttackingEnchantedPlayer].map(|who| Effect::Draw {
                    amount: Amount::Fixed(1),
                    who,
                })
            }
            _ => return None,
        };
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Seq(effects.into()),
        }))
    }

    pub(super) fn declared_attacker_bonus(
        &mut self,
        mode: &'a Record,
        what: ObjRef,
    ) -> Option<Effect> {
        let pump = Rd::new(mode, "Pump");
        pump.get("Defined");
        let (effects, rules) = self.pump_effects(&pump, &mut Chain::default())?;
        pump.finish(&mut self.blockers);
        if !rules.is_empty()
            || effects.is_empty()
            || !effects.iter().all(|e| {
                matches!(
                    e,
                    ContinuousEffect::ModifyPT(..) | ContinuousEffect::AddKeywords(_)
                )
            })
        {
            self.block("Pump:expected fixed bonuses for declared attackers");
            return None;
        }
        Some(Effect::Apply {
            what,
            effects,
            until_end_of_turn: true,
        })
    }

    /// CR 508.3a, 603.4. An exact declaration count together
    /// with an exclusion of that attacker at resolution. Represent
    /// the event as an individual attack to preserve both identities.
    pub(super) fn lone_attack_modes(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "AttackersDeclaredOneTarget"),
                ("ValidAttackers", "Creature.YouCtrl"),
                ("AttackedTarget", "Player"),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
                ("ValidAttackersAmount", "EQ1"),
            ],
        )?;
        let charm = self.sub(exec)?;
        let count = charm.get("ConditionCheckSVar")?;
        let choices = charm.get("Choices")?;
        require_fields(
            charm,
            &[
                ("DB", "Charm"),
                ("ConditionCheckSVar", count),
                ("ConditionSVarCompare", "EQ0"),
                ("Choices", choices),
            ],
        )?;
        if self.svar(count)?
            != "Count$Valid Creature.NotDefinedTriggeredAttackers+attacking TriggeredAttackedTarget"
        {
            return None;
        }
        let mut modes = Vec::new();
        for key in choices.split(',') {
            let mode = self.sub(key)?;
            let effect = match mode.head()? {
                ("DB", "Pump") if mode.get("Defined") == Some("TriggeredAttackers") => {
                    self.declared_attacker_bonus(mode, ObjRef::Triggering)?
                }
                ("DB", "Effect") => {
                    let rule = mode.get("StaticAbilities")?;
                    require_fields(
                        mode,
                        &[
                            ("DB", "Effect"),
                            ("RememberObjects", "TriggeredAttackers"),
                            ("ExileOnMoved", "Battlefield"),
                            ("StaticAbilities", rule),
                        ],
                    )?;
                    require_fields(
                        self.sub(rule)?,
                        &[
                            ("Mode", "CantBlockBy"),
                            ("ValidAttacker", "Card.IsRemembered"),
                        ],
                    )?;
                    let index = u16::try_from(self.granted.len()).ok()?;
                    self.granted.push(AbilityDef::CombatRule {
                        affected: Affected::Remembered,
                        rule: CombatRule::CantBeBlocked { by: None },
                    });
                    Effect::Lasting {
                        abilities: vec![index],
                        about: Some(ObjRef::Triggering),
                        until_end_of_turn: true,
                        while_source: false,
                        until_your_next_turn: false,
                        until_your_turn_begins: false,
                        until_your_next_end_step: false,
                    }
                }
                _ => return None,
            };
            modes.push(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect,
            });
        }
        if modes.len() < 2 {
            return None;
        }
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::AttacksWhen {
                    attacker: ObjFilter::Matching(Selector {
                        types: vec![CardType::Creature],
                        controller: Who::You,
                        ..Selector::default()
                    }),
                    check: Box::new(AttackCheck::Against(Attacked::Player(Who::Any))),
                },
                intervening_if: Some(Condition::NoOtherAttackerAtPlayer),
                once_each_turn: false,
                body: Body::Modal {
                    min: 1,
                    max: 1,
                    modes,
                    repeat: false,
                    pawprints: Vec::new(),
                    more: None,
                    restriction: None,
                    mode_costs: Vec::new(),
                    escalate: None,
                    escalate_action: None,
                },
            },
        ))
    }

    /// D-1285. Phase restricts when the event occurs. The target is
    /// announced normally and the optional choice is made on resolution.
    pub(super) fn reselect_attack(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "ChangesZone"),
                ("Phase", "Declare Attackers"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("Execute", exec),
                ("OptionalDecider", "You"),
            ],
        )?;
        require_fields(
            self.sub(exec)?,
            &[
                ("DB", "ChangeCombatants"),
                ("ValidTgts", "Creature.attacking"),
                ("Attacking", "True"),
            ],
        )?;
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::EntersDuringDeclareAttackers,
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: vec![TargetFilter::Permanent(vec![
                        self.selector("Creature.attacking")?,
                    ])],
                    groups: Vec::new(),
                    effect: Effect::May(Box::new(Effect::ReselectAttack)),
                }),
            },
        ))
    }

    /// D-1240. The source must be exiled both when blockers are
    /// declared and at resolution. The attacker is not a target.
    pub(super) fn exiled_attacker(&mut self, rec: &'a Record) -> Option<(&'a str, AbilityDef)> {
        if self.granting != 0
            || self.in_delayed
            || self.in_effect
            || !self.face.types.iter().any(|t| t == "Creature")
            || !self.oracle_says("is exiled, put")
            || !self.oracle_says("onto the battlefield attacking")
        {
            return None;
        }
        let valid = rec.get("ValidCard")?;
        let exec = rec.get("Execute")?;
        require_fields(
            rec,
            &[
                ("Mode", "AttackerUnblocked"),
                ("ValidCard", valid),
                ("Execute", exec),
                ("TriggerZones", "Exile"),
            ],
        )?;
        require_fields(
            self.sub(exec)?,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("Defined", "Self"),
                ("Attacking", "True"),
            ],
        )?;
        Some((
            exec,
            AbilityDef::Triggered {
                when: Trigger::UnblockedWhileInExile(self.combatant_filter(valid)?),
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(Mode {
                    targets: Vec::new(),
                    groups: Vec::new(),
                    effect: Effect::ThisExiledCardAttacks,
                }),
            },
        ))
    }

    /// CR 608.2d,h. Two complementary tests on the same chosen
    /// card describe one optional placement, not two choices.
    pub(super) fn conditional_hand_attacker(
        &mut self,
        rec: &'a Record,
        exec: &'a str,
    ) -> Option<AbilityDef> {
        if self.in_effect || self.in_delayed || !self.permanent() {
            return None;
        }
        require_fields(
            rec,
            &[
                ("Mode", "Attacks"),
                ("ValidCard", "Card.Self"),
                ("TriggerZones", "Battlefield"),
                ("OptionalDecider", "You"),
                ("Execute", exec),
            ],
        )?;
        let choose = self.sub(exec)?;
        let yes = choose.get("SubAbility")?;
        require_fields(
            choose,
            &[
                ("DB", "ChooseCard"),
                ("Mandatory", "True"),
                ("ChoiceZone", "Hand"),
                ("Choices", "Creature.YouOwn"),
                ("ChoiceTitle", choose.get("ChoiceTitle")?),
                ("SubAbility", yes),
            ],
        )?;
        let yes = self.sub(yes)?;
        let filter = yes.get("ConditionPresent")?;
        let word = filter.strip_prefix("Card.")?;
        let kind = card_type(word)?;
        if matches!(kind, CardType::Instant | CardType::Sorcery) {
            return None;
        }
        let no = yes.get("SubAbility")?;
        let common = [
            ("DB", "ChangeZone"),
            ("Origin", "Hand"),
            ("Destination", "Battlefield"),
            ("Defined", "ChosenCard"),
            ("ConditionDefined", "ChosenCard"),
        ];
        let mut fields = common.to_vec();
        fields.extend([
            ("ConditionPresent", filter),
            ("Tapped", "True"),
            ("Attacking", "True"),
            ("SubAbility", no),
        ]);
        require_fields(yes, &fields)?;
        let no = self.sub(no)?;
        let clear = no.get("SubAbility")?;
        let other = no.get("ConditionPresent")?;
        if other.strip_prefix("Card.non") != Some(word) {
            return None;
        }
        let mut fields = common.to_vec();
        fields.extend([("ConditionPresent", other), ("SubAbility", clear)]);
        require_fields(no, &fields)?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearChosenCard", "True")],
        )?;
        Some(AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::conditional_hand_attacker(kind),
            }),
        })
    }

    /// D-2298. CR 118.12. The optional token payment and the
    /// optional private hand selection are separate decisions.
    pub(super) fn pay_for_hand_attacker(
        &mut self,
        rec: &'a Record,
        exec: &'a str,
    ) -> Option<AbilityDef> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        require_fields(
            rec,
            &[
                ("Mode", "Attacks"),
                ("ValidCard", "Card.Self"),
                ("OptionalDecider", "You"),
                ("Execute", exec),
            ],
        )?;
        let choose = self.sub(exec)?;
        let raw_cost = choose.get("Cost")?;
        let kind = choose.get("ChangeType")?;
        let grant = choose.get("SubAbility")?;
        require_fields(
            choose,
            &[
                ("AB", "ChangeZone"),
                ("Cost", raw_cost),
                ("Origin", "Hand"),
                ("Destination", "Battlefield"),
                ("ChangeType", kind),
                ("Tapped", "True"),
                ("Attacking", "True"),
                ("RememberChanged", "True"),
                ("SubAbility", grant),
            ],
        )?;
        let cost = self.resolution_cost(raw_cost)?;
        let sacrifice = cost.sacrifice.as_ref()?;
        let [filter] = sacrifice.what.as_slice() else {
            return None;
        };
        let [token] = filter.subtypes.as_slice() else {
            return None;
        };
        let token = card_model::ArtifactType::named(token)?;
        let subtype = card_model::CreatureType::named(kind)?;
        if cost
            != (Cost {
                sacrifice: Some(card_model::CostChoice {
                    count: 2,
                    what: vec![Selector {
                        token: Some(true),
                        subtypes: vec![token.name().to_string()],
                        ..Default::default()
                    }],
                }),
                ..Default::default()
            })
            || !self.oracle_says(&format!(
                "you may sacrifice two {} tokens. if you do, you may put a {} card from your hand",
                token.name().to_lowercase(),
                kind.to_lowercase()
            ))
            || !self.oracle_says("tapped and attacking. it gains indestructible until end of turn.")
        {
            return None;
        }
        let grant = self.sub(grant)?;
        let clear = grant.get("SubAbility")?;
        require_fields(
            grant,
            &[
                ("DB", "Pump"),
                ("Defined", "Remembered"),
                ("KW", "Indestructible"),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        Some(AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Pay {
                    who: PlayerRef::You,
                    cost,
                    paid: Box::new(Effect::Seq(vec![
                        Effect::Note(Box::new(Effect::attacking_subtype_from_hand(subtype))),
                        Effect::Apply {
                            what: ObjRef::Noted,
                            effects: vec![ContinuousEffect::AddKeywords(vec![
                                Keyword::Indestructible,
                            ])],
                            until_end_of_turn: true,
                        },
                    ])),
                    unpaid: Box::new(Effect::Seq(Vec::new())),
                },
            }),
        })
    }

    /// D-1644. The look is mandatory, the creature selection
    /// optional. Only an actual entrant is linked to the return.
    pub(super) fn borrow_attacker(&mut self, rec: &'a Record, exec: &'a str) -> Option<AbilityDef> {
        if self.in_effect || self.in_delayed || self.granting!=0 || !self.permanent()
            || !self.oracle_says("look at defending player's hand. you may put a creature card from it onto the battlefield under your control tapped and attacking that player or a planeswalker they control.") {
            return None;
        }
        let mut fields = vec![
            ("Mode", "Attacks"),
            ("ValidCard", "Card.Self"),
            ("Execute", exec),
        ];
        if rec.get("TriggerZones").is_some() {
            fields.push(("TriggerZones", "Battlefield"));
        }
        require_fields(rec, &fields)?;
        let choose = self.sub(exec)?;
        let later = choose.get("SubAbility")?;
        require_fields(
            choose,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Hand"),
                ("Destination", "Battlefield"),
                ("ChangeNum", "1"),
                ("ChangeType", "Creature"),
                ("Chooser", "You"),
                ("DefinedPlayer", "TriggeredDefendingPlayer"),
                ("GainControl", "True"),
                ("Tapped", "True"),
                (
                    "Attacking",
                    "DefendingPlayer & Valid Planeswalker.ControlledBy DefendingPlayer",
                ),
                ("RememberChanged", "True"),
                ("SubAbility", later),
            ],
        )?;
        let later = self.sub(later)?;
        let give_back = later.get("Execute")?;
        let clean = later.get("SubAbility")?;
        require_fields(
            later,
            &[
                ("DB", "DelayedTrigger"),
                ("Mode", "Phase"),
                ("Phase", "End of Turn"),
                ("ValidPlayer", "Player"),
                ("RememberObjects", "RememberedLKI"),
                ("Execute", give_back),
                ("SubAbility", clean),
            ],
        )?;
        require_fields(
            self.sub(give_back)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "DelayTriggerRememberedLKI"),
                ("Origin", "Battlefield"),
                ("Destination", "Hand"),
            ],
        )?;
        require_fields(
            self.sub(clean)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let delayed =
            self.delayed_ending("Hand", TriggerStep::EndStep, Who::Any, ObjRef::Noted, true);
        Some(AbilityDef::Triggered {
            when: Trigger::Attacks(ObjFilter::This),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Seq(vec![
                    Effect::Note(Box::new(Effect::borrow_attacker())),
                    delayed,
                ]),
            }),
        })
    }

    /// CR 508.3e. One declaration, with a set of players that must
    /// remain the same for the draw and the random discard.
    pub(super) fn draw_with_attacked_players(
        &mut self,
        rec: &'a Record,
        exec: &'a str,
    ) -> Option<AbilityDef> {
        let valid = rec.get("ValidAttackers")?;
        let kind = card_model::CreatureType::named(valid.strip_suffix(".YouCtrl")?)?;
        require_fields(
            rec,
            &[
                ("Mode", "AttackersDeclared"),
                ("AttackedTarget", "Player"),
                ("ValidAttackers", valid),
                ("TriggerZones", "Battlefield"),
                ("Execute", exec),
            ],
        )?;
        if !self.permanent()
            || self.in_delayed
            || self.in_effect
            || self.granting != 0
            || !self.oracle_says("at random")
        {
            return None;
        }
        let group = "TriggeredAttackedTarget & You";
        let draw = self.sub(exec)?;
        let sub = draw.get("SubAbility")?;
        let n = draw.get("NumCards")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("Defined", group),
                ("NumCards", n),
                ("SubAbility", sub),
            ],
        )?;
        let discard = self.sub(sub)?;
        let m = discard.get("NumCards")?;
        require_fields(
            discard,
            &[
                ("DB", "Discard"),
                ("Defined", group),
                ("NumCards", m),
                ("Mode", "Random"),
            ],
        )?;
        let positive = |s: &str| s.parse::<u32>().ok().filter(|&n| n > 0).map(Amount::Fixed);
        let who = PlayerRef::YouAndAttackedPlayers;
        Some(AbilityDef::Triggered {
            when: Trigger::PlayersAttackedBy(kind),
            intervening_if: None,
            once_each_turn: false,
            body: Body::Effect(Mode {
                targets: Vec::new(),
                groups: Vec::new(),
                effect: Effect::Seq(vec![
                    Effect::Draw {
                        who,
                        amount: positive(n)?,
                    },
                    Effect::Discard {
                        who,
                        amount: positive(m)?,
                        cards: Vec::new(),
                        by: Picker::Random,
                        shown: HandShown::No,
                        unless: Vec::new(),
                    },
                ]),
            }),
        })
    }
}
