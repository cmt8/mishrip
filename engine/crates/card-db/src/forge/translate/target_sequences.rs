//! Compile instructions linked by shared or related targets. Check
//! limits and dependencies across the whole group.

use super::{Chain, Rd, Record, TEXT_ONLY, Tx, card_type, require_fields};
use card_model::{
    Amount, Calc, CardDest, CardType, Condition, Cost, CounterKind, Effect, Measure, Mode, ObjRef,
    PlayerRef, Selector, Take, TargetFilter, TargetGroup, Who,
};
use std::collections::BTreeSet;

impl<'a> Tx<'a> {
    /// D-656. Only the first instruction changes under overload. The
    /// second is about the actual recipients of this placement.
    pub(super) fn counter_recipients(
        &mut self,
        first: &'a Record,
        overloaded: bool,
    ) -> Option<Mode> {
        let valid = first.get("ValidTgts")?;
        let name = first.get("SubAbility")?;
        let counter = first.get("CounterType")?;
        let next = self.sub(name)?;
        let clear = next.get("SubAbility")?;
        let mut fields = vec![
            ("SP", "PutCounter"),
            ("ValidTgts", valid),
            ("CounterType", counter),
            ("RememberPut", "True"),
            ("SubAbility", name),
        ];
        if first.get("CounterNum").is_some() {
            fields.push(("CounterNum", "1"));
        }
        require_fields(first, &fields)?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;
        let kind = self.counter_kind(Some(counter))?;
        let following = match (counter, valid) {
            ("P1P1", "Creature.YouCtrl") => {
                require_fields(
                    next,
                    &[
                        ("DB", "MultiplyCounter"),
                        ("Defined", "Remembered"),
                        ("CounterType", counter),
                        ("SubAbility", clear),
                    ],
                )?;
                Effect::DoubleCounters {
                    what: ObjRef::Noted,
                    kind: Some(kind),
                }
            }
            ("Double Strike", "Creature") => {
                require_fields(
                    next,
                    &[
                        ("DB", "Goad"),
                        ("Defined", "Remembered"),
                        ("SubAbility", clear),
                    ],
                )?;
                Effect::Goad {
                    what: ObjRef::Noted,
                }
            }
            _ => return None,
        };
        let selector = self.selector(valid)?;
        let (targets, each) = if overloaded {
            (Vec::new(), Some(selector))
        } else {
            (vec![TargetFilter::Permanent(vec![selector])], None)
        };
        Some(Mode {
            targets,
            groups: Vec::new(),
            effect: Effect::Seq(vec![
                Effect::MarkCounterRecipients { kind, each },
                following,
            ]),
        })
    }

    /// D-2196. CR 107.3m and 115.3. The self-entry X applies
    /// to the first target and both instruction thresholds. The
    /// separate Count$Valid must count exactly the second set.
    pub(super) fn entry_target_groups(&mut self, first: &'a Record) -> Option<Mode> {
        if self.svar("X") != Some("Count$xPaid") {
            return None;
        }
        let valid = first.get("ValidTgts")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Destroy"),
                ("ValidTgts", valid),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("SubAbility", next),
            ],
        )?;
        let draw = self.sub(next)?;
        let next = draw.get("SubAbility")?;
        let draw_at = draw.get("ConditionSVarCompare")?;
        require_fields(
            draw,
            &[
                ("DB", "Draw"),
                ("ConditionCheckSVar", "X"),
                ("ConditionSVarCompare", draw_at),
                ("SubAbility", next),
            ],
        )?;
        let last = self.sub(next)?;
        let many = last.get("ValidTgts")?;
        let maximum = last.get("TargetMax")?;
        let kind = last.get("CounterType")?;
        let double_at = last.get("ConditionSVarCompare")?;
        require_fields(
            last,
            &[
                ("DB", "MultiplyCounter"),
                ("ConditionCheckSVar", "X"),
                ("ConditionSVarCompare", double_at),
                ("CounterType", kind),
                ("ValidTgts", many),
                ("TargetMin", "0"),
                ("TargetMax", maximum),
            ],
        )?;
        if !matches!(many, "Creature.Other" | "Creature.Other+YouCtrl")
            || self.svar(maximum)?.strip_prefix("Count$Valid ")? != many
        {
            return None;
        }
        let threshold = |comparison: &str, instruction: Effect| {
            Some(Effect::If {
                test: Condition::Compare {
                    amount: Amount::X,
                    cmp: card_model::Cmp::AtLeast,
                    n: comparison.strip_prefix("GE")?.parse().ok()?,
                },
                then: Box::new(instruction),
            })
        };
        let group = |first, variable| TargetGroup {
            first,
            count: 1,
            min: 0,
            one_graveyard: false,
            division: None,
            variable,
            pair: None,
        };
        let double = Effect::DoubleCounters {
            what: ObjRef::Target(1),
            kind: Some(self.counter_kind(Some(kind))?),
        };
        Some(Mode {
            targets: vec![
                Self::permanent_x_ceiling(valid)?,
                TargetFilter::Permanent(vec![self.permanent_selector(many)?]),
            ],
            groups: vec![
                group(0, None),
                group(1, Some(card_model::VariableTargets::AnyNumber)),
            ],
            effect: Effect::Seq(vec![
                Effect::Destroy {
                    what: ObjRef::Target(0),
                },
                threshold(
                    draw_at,
                    Effect::Draw {
                        who: PlayerRef::You,
                        amount: Amount::Fixed(1),
                    },
                )?,
                threshold(double_at, Effect::EachTarget(Box::new(double)))?,
            ]),
        })
    }

    /// D-846. The script's separate bound on the number of
    /// targets must count the same set of permanents.
    pub(super) fn battlefield_mana_limit(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::{TargetManaLimit, VariableTargets};
        let filter = first.get("ValidTgts")?;
        let count = first.get("TargetMax")?;
        let value = first.get("MaxTotalTargetCMC")?;
        let counted = self.svar(count)?.strip_prefix("Count$Valid ")?;
        let parts = |s: &str| {
            let mut v = s.split(',').map(str::to_owned).collect::<Vec<_>>();
            v.sort_unstable();
            v
        };
        if parts(counted) != parts(filter) {
            return None;
        }
        let mut fields = vec![
            ("ValidTgts", filter),
            ("TargetMin", "0"),
            ("TargetMax", count),
            ("MaxTotalTargetCMC", value),
        ];
        let effect = match first.head()? {
            ("DB", "Destroy") => {
                fields.push(("DB", "Destroy"));
                Effect::Destroy {
                    what: ObjRef::Target(0),
                }
            }
            ("DB", "ChangeZone") => {
                fields.extend([
                    ("DB", "ChangeZone"),
                    ("Origin", "Battlefield"),
                    ("Destination", "Hand"),
                ]);
                Effect::ReturnToHand {
                    what: ObjRef::Target(0),
                }
            }
            _ => return None,
        };
        require_fields(first, &fields)?;
        let limit = if let Ok(n) = value.parse::<u32>() {
            TargetManaLimit::Fixed(n)
        } else if self.trig.entered && self.trig.it_is_this && self.expr(value)? == Amount::X {
            TargetManaLimit::EntryX
        } else {
            return None;
        };
        let targets = filter
            .split(',')
            .map(|f| self.permanent_selector(f))
            .collect::<Option<Vec<_>>>()?;
        Some(Mode {
            targets: vec![TargetFilter::Permanent(targets)],
            groups: vec![TargetGroup {
                first: 0,
                min: 0,
                count: 1,
                pair: None,
                one_graveyard: false,
                division: None,
                variable: Some(VariableTargets::TotalManaValue { limit, max: None }),
            }],
            effect: Effect::EachTarget(Box::new(effect)),
        })
    }

    /// D-844. The maximum target count and the maximum sum of
    /// mana values are independent. The latter can be a roll.
    pub(super) fn graveyard_total_limit(&mut self, first: &'a Record, root: &str) -> Option<Mode> {
        use card_model::{TargetManaLimit, VariableTargets};
        let filter = first.get("ValidTgts")?;
        let count = first.get("TargetMax")?;
        let power = first.get("MaxTotalTargetPower").is_some();
        let key = if power {
            "MaxTotalTargetPower"
        } else {
            "MaxTotalTargetCMC"
        };
        let value = first.get(key)?;
        let mut fields = vec![
            (root, "ChangeZone"),
            ("ValidTgts", filter),
            ("Origin", "Graveyard"),
            ("Destination", "Battlefield"),
            ("TargetMin", "0"),
            ("TargetMax", count),
            (key, value),
        ];
        let take = first.get("GainControl") == Some("True");
        if take {
            fields.push(("GainControl", "True"));
        }
        let next = first.get("SubAbility");
        if let Some(name) = next {
            fields.push(("SubAbility", name));
        }
        require_fields(first, &fields)?;
        // CR 603.12. The parent event supplies the graveyard.
        // X is the payment made during that trigger's resolution.
        let paid = filter == "Creature.OwnedBy Spawner>TriggeredTarget"
            && root == "DB"
            && self.in_trigger
            && self.trig.is_player("TriggeredTarget")
            && self.trig.amount == Some("Count$xPaid")
            && !power
            && take
            && next.is_none()
            && self.svar(value) == Some("Count$xPaid");
        let mut cards = self.graveyard_target_selector(if paid { "Creature" } else { filter })?;
        let whose = std::mem::take(&mut cards.controller);
        if cards.types != [CardType::Creature]
            || (!take && whose != Who::You)
            || cards
                != (Selector {
                    types: cards.types.clone(),
                    subtypes: cards.subtypes.clone(),
                    ..Default::default()
                })
        {
            return None;
        }
        let limit = if paid {
            TargetManaLimit::TriggeringAmount
        } else if let Ok(n) = value.parse::<u32>() {
            TargetManaLimit::Fixed(n)
        } else if root == "DB"
            && self.trig.amount == Some("Count$TriggerRememberAmount")
            && self.svar(value)? == "Count$TriggerRememberAmount"
        {
            TargetManaLimit::TriggeringAmount
        } else {
            return None;
        };
        let max = if let Ok(n) = count.parse::<u8>() {
            if n == 0 {
                return None;
            }
            Some(n)
        } else if self.svar(count)? == format!("Count$ValidGraveyard {filter}") {
            None
        } else {
            return None;
        };
        let variable = if power {
            let TargetManaLimit::Fixed(n) = limit else {
                return None;
            };
            if take
                || max.is_some()
                || match root {
                    "DB" => next.is_some(),
                    "SP" => !self.in_spell || self.has_x_cost,
                    _ => true,
                }
            {
                return None;
            }
            VariableTargets::TotalPower(n)
        } else {
            VariableTargets::TotalManaValue { limit, max }
        };
        let effect = if take {
            Effect::PutInto {
                what: ObjRef::Target(0),
                to: CardDest::Battlefield { tapped: false },
                controller: Some(PlayerRef::You),
                shuffle: false,
                counters: Vec::new(),
                transformed: false,
                below: 0,
                entering: Vec::new(),
            }
        } else {
            Effect::ReturnToBattlefield {
                what: ObjRef::Target(0),
            }
        };
        let mut effect = Effect::EachTarget(Box::new(effect));
        if let Some(name) = next
            && power
            && root == "SP"
        {
            // D-1811. Exile this spell only as it resolves. This happens
            // once even if no targets were announced.
            require_fields(
                self.sub(name)?,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", "Stack"),
                    ("Destination", "Exile"),
                ],
            )?;
            effect = Effect::Seq(vec![
                effect,
                Effect::ThisSpellTo {
                    to: CardDest::Exile,
                    shuffle: false,
                },
            ]);
        } else if let Some(name) = next {
            // D-1227. One group, then one return of the source even with zero targets.
            if root != "DB"
                || !self.in_trigger
                || self.in_delayed
                || self.in_effect
                || self.granting != 0
                || !self.permanent()
            {
                return None;
            }
            let exile = self.sub(name)?;
            let next = exile.get("SubAbility")?;
            require_fields(
                exile,
                &[
                    ("DB", "ChangeZone"),
                    ("Origin", "Battlefield"),
                    ("Destination", "Exile"),
                    ("RememberChanged", "True"),
                    ("SubAbility", next),
                ],
            )?;
            let tail = self.mode(exile, true, "DB", false)?;
            let Effect::Seq(steps) = tail.effect else {
                return None;
            };
            if !tail.targets.is_empty()
                || !tail.groups.is_empty()
                || !crate::validation::links::returns_source(&steps)
            {
                return None;
            }
            effect = Effect::Seq(std::iter::once(effect).chain(steps).collect());
        }
        Some(Mode {
            targets: vec![if paid {
                TargetFilter::EventPlayersGraveyard {
                    cards,
                    defender: false,
                }
            } else {
                TargetFilter::CardInGraveyard { cards, whose }
            }],
            groups: vec![TargetGroup {
                first: 0,
                min: 0,
                count: 1,
                pair: None,
                one_graveyard: false,
                division: None,
                variable: Some(variable),
            }],
            effect,
        })
    }

    // D-989. The first target chooses the graveyard for all
    // subsequent card targets of this mode, including a zero pick.
    pub(super) fn target_player_shuffle(&mut self, first: &'a Record, root: &str) -> Option<Mode> {
        let link = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                (root, "Pump"),
                ("ValidTgts", "Player"),
                ("SubAbility", link),
            ],
        )?;
        let change = self.sub(link)?;
        let limit = change.get("TargetMax")?;
        let mut fields = vec![
            ("DB", "ChangeZone"),
            ("Origin", "Graveyard"),
            ("Destination", "Library"),
            ("TargetMin", "0"),
            ("TargetMax", limit),
            ("ValidTgts", "Card"),
            ("Shuffle", "True"),
            ("TargetsWithDefinedController", "ParentTarget"),
        ];
        let mut effect = Effect::ShuffleTargetPlayersCards;
        if let Some(link) = change.get("SubAbility") {
            fields.push(("SubAbility", link));
            let draw = self.sub(link)?;
            let count = if let Some(n) = draw.get("NumCards") {
                require_fields(draw, &[("DB", "Draw"), ("NumCards", n)])?;
                n.parse::<u32>().ok().filter(|n| *n != 0)?
            } else {
                require_fields(draw, &[("DB", "Draw")])?;
                1
            };
            effect = Effect::Seq(vec![
                effect,
                Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(count),
                },
            ]);
        }
        require_fields(change, &fields)?;
        let count = limit.parse::<u8>().ok().filter(|n| (1..=10).contains(n))?;
        let mut chain = Chain::default();
        chain.targets.push(TargetFilter::Player);
        self.append_targets(&mut chain, TargetFilter::TargetPlayersGraveyard, 0, count)?;
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect,
        })
    }

    /// D-1880. Announced X drives the reveal and the later
    /// shared destination, never the number actually revealed.
    pub(super) fn choose_pair_destination(&mut self, first: &'a Record) -> Option<Mode> {
        let kinds = first.get("ChangeValid")?;
        let change = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "DigMultiple"),
                ("DigNum", "SVar$X/Plus.1"),
                ("Reveal", "True"),
                ("ChangeValid", kinds),
                ("ChangeLater", "True"),
                ("RememberChanged", "True"),
                ("ImprintRest", "True"),
                ("SubAbility", change),
            ],
        )?;
        if self.svar("X")? != "Count$xPaid" {
            return None;
        }
        let mut cards = Vec::new();
        for name in kinds.split(',') {
            let kind = card_type(name)?;
            if !card_model::KeepByType::PERMANENT_TYPES.contains(&kind) {
                return None;
            }
            cards.push(Selector {
                types: vec![kind],
                ..Default::default()
            });
        }
        if cards.len() != 2 || cards[0] == cards[1] {
            return None;
        }
        let change = self.sub(change)?;
        let comparison = change.get("DestAltSVarCompare")?;
        let threshold = comparison
            .strip_prefix("GE")?
            .parse::<u32>()
            .ok()
            .filter(|&n| n > 0)?;
        let bottom = change.get("SubAbility")?;
        require_fields(
            change,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Remembered"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("DestinationAlternative", "Battlefield"),
                ("DestAltSVar", "X"),
                ("DestAltSVarCompare", comparison),
                ("SubAbility", bottom),
            ],
        )?;
        let bottom = self.sub(bottom)?;
        let cleanup = bottom.get("SubAbility")?;
        require_fields(
            bottom,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Imprinted"),
                ("Origin", "Library"),
                ("Destination", "Library"),
                ("LibraryPosition", "-1"),
                ("RandomOrder", "True"),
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
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::Dig {
                attach_equipment: false,
                note_revealed: false,
                entry_counters: None,
                who: PlayerRef::You,
                count: Amount::Calc(Box::new(Amount::X), card_model::Calc::Plus(1)),
                reveal: true,
                take: Take::OneOrBothAtX(threshold),
                cards,
                to: CardDest::Hand,
                reveal_taken: false,
                rest: CardDest::LibraryBottom,
                rest_random: true,
            },
        })
    }

    // CR 608.2h. These complementary checks concern one
    // permanent at resolution, not its controller at placement.
    pub(super) fn counter_controller(&mut self, first: &'a Record) -> Option<Mode> {
        let loss = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Draw"),
                ("Defined", "You"),
                ("NumCards", "1"),
                ("ConditionDefined", "TriggeredCardLKICopy"),
                ("ConditionPresent", "Card.YouCtrl"),
                ("SubAbility", loss),
            ],
        )?;
        require_fields(
            self.sub(loss)?,
            &[
                ("DB", "LoseLife"),
                ("LifeAmount", "1"),
                ("Defined", "TriggeredCardController"),
                ("ConditionDefined", "TriggeredCardLKICopy"),
                ("ConditionPresent", "Card.YouDontCtrl"),
            ],
        )?;
        Some(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::IfElse {
                test: Condition::Is {
                    what: ObjRef::Triggering,
                    matches: vec![Selector {
                        controller: Who::You,
                        ..Default::default()
                    }],
                    negated: false,
                },
                then: Box::new(Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(1),
                }),
                otherwise: Box::new(Effect::LoseLife {
                    who: PlayerRef::TriggeringController,
                    amount: Amount::Fixed(1),
                }),
            },
        })
    }

    /// D-2576. The recipient is mandatory and the permanent optional.
    /// All later instructions affect the original target, regardless
    /// of whether the change of control was successful (CR 608.2b–c).
    pub(super) fn give_and_goad(&mut self, first: &'a Record) -> Option<Mode> {
        let gift = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Pump"),
                ("ValidTgts", "Opponent"),
                ("SubAbility", gift),
            ],
        )?;
        let give = self.sub(gift)?;
        let add = give.get("SubAbility")?;
        require_fields(
            give,
            &[
                ("DB", "GainControl"),
                ("ValidTgts", "Creature.YouCtrl"),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("NewController", "ParentTarget"),
                ("SubAbility", add),
            ],
        )?;
        let counters = self.sub(add)?;
        let tap = counters.get("SubAbility")?;
        let n = counters.get("CounterNum")?;
        require_fields(
            counters,
            &[
                ("DB", "PutCounter"),
                ("Defined", "TargetedCard"),
                ("CounterType", "P1P1"),
                ("CounterNum", n),
                ("SubAbility", tap),
            ],
        )?;
        let count = n.parse::<u32>().ok().filter(|&n| n > 0)?;
        let tap = self.sub(tap)?;
        let goad = tap.get("SubAbility")?;
        require_fields(
            tap,
            &[("DB", "Tap"), ("Defined", "Targeted"), ("SubAbility", goad)],
        )?;
        let goad = self.sub(goad)?;
        let grant = goad.get("SubAbility")?;
        require_fields(
            goad,
            &[
                ("DB", "Goad"),
                ("Defined", "Targeted"),
                ("Duration", "Permanent"),
                ("SubAbility", grant),
            ],
        )?;
        let grant = self.sub(grant)?;
        let restriction = grant.get("staticAbilities")?;
        require_fields(
            grant,
            &[
                ("DB", "Animate"),
                ("Defined", "Targeted"),
                ("staticAbilities", restriction),
                ("Duration", "Permanent"),
            ],
        )?;
        require_fields(
            self.sub(restriction)?,
            &[("Mode", "CantSacrifice"), ("ValidCard", "Card.Self")],
        )?;

        let mut chain = Chain::default();
        self.target_slots_of("Opponent", 1, 1, &mut chain, false, false)?;
        self.target_slots_of("Creature.YouCtrl", 0, 1, &mut chain, false, false)?;
        let goad = u16::try_from(self.granted.len()).ok()?;
        let restrict = goad.checked_add(1)?;
        self.granted.push(card_model::AbilityDef::CombatRule {
            affected: card_model::Affected::Remembered,
            rule: card_model::CombatRule::Goad,
        });
        self.granted
            .push(card_model::AbilityDef::CantSacrifice { equipped: false });
        let what = ObjRef::Target(1);
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::GiveTargetPermanent,
                Effect::PutCounters {
                    what,
                    kind: CounterKind::PlusOne,
                    count: Amount::Fixed(count),
                },
                Effect::Tap { what },
                Effect::Lasting {
                    abilities: vec![goad],
                    about: Some(what),
                    until_end_of_turn: false,
                    while_source: false,
                    until_your_next_turn: false,
                    until_your_turn_begins: false,
                    until_your_next_end_step: false,
                },
                Effect::Apply {
                    what,
                    effects: vec![card_model::ContinuousEffect::GrantAbilities(vec![restrict])],
                    until_end_of_turn: false,
                },
            ]),
        })
    }

    /// D-1695. The first link selects the new controller. The
    /// second carries an independent target filter, even when that
    /// target can be a permanent the recipient already controls.
    pub(super) fn give_target_permanent(&mut self, first: &'a Record, root: &str) -> Option<Mode> {
        let next = first.get("SubAbility")?;
        let who = first.get("ValidTgts")?;
        let mut outer = vec![(root, "Pump"), ("ValidTgts", who), ("SubAbility", next)];
        if root == "AB" {
            outer.push(("Cost", first.get("Cost")?));
        }
        require_fields(first, &outer)?;
        let give = self.sub(next)?;
        let permanent = give.get("ValidTgts")?;
        let mut inner = vec![
            ("DB", "GainControl"),
            ("ValidTgts", permanent),
            ("NewController", "ParentTarget"),
        ];
        if give.get("Defined").is_some() {
            inner.push(("Defined", "Targeted"));
        }
        let mut effect = Effect::GiveTargetPermanent;
        if let Some(draw) = give.get("SubAbility") {
            // D-2160. The recipient must be gaining control of a
            // permanent currently controlled by the ability's controller.
            if !matches!(who, "Opponent" | "Player.Opponent")
                || !matches!(
                    permanent,
                    "Permanent.YouCtrl" | "Permanent.YouCtrl+Other" | "Permanent.Other+YouCtrl"
                )
            {
                return None;
            }
            inner.extend([("RememberControlled", "True"), ("SubAbility", draw)]);
            let draw = self.sub(draw)?;
            let cleanup = draw.get("SubAbility")?;
            let mut fields = vec![
                ("DB", "Draw"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("SubAbility", cleanup),
            ];
            let n = if let Some(n) = draw.get("NumCards") {
                fields.push(("NumCards", n));
                n.parse::<u32>().ok().filter(|&n| n > 0)?
            } else {
                1
            };
            require_fields(draw, &fields)?;
            require_fields(
                self.sub(cleanup)?,
                &[("DB", "Cleanup"), ("ClearRemembered", "True")],
            )?;
            effect = Effect::IfDone {
                first: Box::new(effect),
                then: Box::new(Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(n),
                }),
            };
        }
        require_fields(give, &inner)?;
        let mut chain = Chain::default();
        self.target_slots_of(who, 1, 1, &mut chain, false, false)?;
        self.target_slots_of(permanent, 1, 1, &mut chain, false, false)?;
        if !chain.groups.is_empty()
            || !matches!(
                chain.targets.as_slice(),
                [
                    TargetFilter::Player | TargetFilter::Opponent,
                    TargetFilter::Creature | TargetFilter::Permanent(_)
                ]
            )
        {
            return None;
        }
        Some(Mode {
            targets: chain.targets,
            groups: Vec::new(),
            effect,
        })
    }

    pub(super) fn target_only_pump(first: &Record, root: &str) -> bool {
        first.head() == Some((root, "Pump"))
            && first.get("ValidTgts").is_some()
            && first.get("SubAbility").is_some()
            && first.params.iter().all(|(key, _)| {
                key == root
                    || matches!(key.as_str(), "ValidTgts" | "SubAbility")
                    || TEXT_ONLY.contains(&key.as_str())
            })
    }

    /// D-560, D-1278. This target supplies a quantity or pays the cost.
    pub(super) fn measure_target(&mut self, first: &'a Record) -> Option<Mode> {
        let mut chain = Chain::default();
        let pump = Rd::new(first, "Pump");
        self.target_slots(&pump, &mut chain, false)?;
        let rec = self.sub(pump.get("SubAbility")?)?;
        pump.finish(&mut self.blockers);
        let ("DB", api @ ("Draw" | "GainLife")) = rec.head()? else {
            return None;
        };
        let rd = Rd::new(rec, api);
        if !matches!(rd.get("Defined"), None | Some("You")) {
            return None;
        }
        let key = if api == "Draw" {
            "NumCards"
        } else {
            "LifeAmount"
        };
        let amount = self.amount(rd.get(key)?, &mut chain)?;
        if matches!(
            chain.targets.as_slice(),
            [TargetFilter::Player | TargetFilter::Opponent]
        ) {
            if api != "Draw" || !chain.groups.is_empty() {
                return None;
            }
            let effect = if let Some(price) = rd.get("UnlessCost") {
                let cost = self.resolution_cost(price)?;
                let sacrifice = cost.sacrifice.as_ref()?;
                if rd.get("UnlessPayer") != Some("Targeted")
                    || !matches!(amount, Amount::Fixed(1..))
                    || cost
                        != (Cost {
                            sacrifice: Some(sacrifice.clone()),
                            ..Cost::default()
                        })
                {
                    return None;
                }
                Effect::Pay {
                    who: PlayerRef::Target(0),
                    cost,
                    paid: Box::new(Effect::Seq(Vec::new())),
                    unpaid: Box::new(Effect::Draw {
                        who: PlayerRef::You,
                        amount,
                    }),
                }
            } else if amount == Amount::HandOf(PlayerRef::Target(0)) {
                Effect::Draw {
                    who: PlayerRef::You,
                    amount,
                }
            } else {
                return None;
            };
            rd.finish(&mut self.blockers);
            return Some(Mode {
                targets: chain.targets,
                groups: Vec::new(),
                effect,
            });
        }
        rd.finish(&mut self.blockers);
        let Amount::OfTarget { slot: 0, what } = amount else {
            return None;
        };
        let valid = match chain.targets.as_slice() {
            [TargetFilter::Creature] => true,
            [TargetFilter::Permanent(v)] => {
                what == Measure::ManaValue
                    || v.iter().all(|s| {
                        s.types == [CardType::Creature] || s.all_types.contains(&CardType::Creature)
                    })
            }
            _ => false,
        };
        if !valid {
            return None;
        }
        let who = PlayerRef::You;
        let effect = if api == "Draw" {
            Effect::Draw { who, amount }
        } else {
            Effect::GainLife { who, amount }
        };
        Some(Mode {
            targets: chain.targets,
            groups: Vec::new(),
            effect,
        })
    }

    // D-938. The first branch explicitly includes the target,
    // even if it has no name. Only peers check the shared name.
    pub(super) fn remove_same_name(&mut self, first: &'a Record) -> Option<Mode> {
        use card_model::SameNameAction;
        let valid = first.get("ValidTgts")?;
        let next = first.get("SubAbility")?;
        if first.get("TgtZone") == Some("Graveyard") {
            let ty = card_type(valid.strip_suffix(".YouOwn")?)?;
            let mut start = vec![
                ("ValidTgts", valid),
                ("TgtZone", "Graveyard"),
                ("SubAbility", next),
            ];
            let mut group = vec![
                ("DB", "ChangeZoneAll"),
                ("Origin", "Graveyard"),
                ("Defined", "You"),
                (
                    "ChangeType",
                    "TargetedCard.Self,Card.NotDefinedTargeted+sharesNameWith Targeted",
                ),
            ];
            let action = match first.head()? {
                ("SP", "Pump") => {
                    start.push(("SP", "Pump"));
                    group.push(("Destination", "Hand"));
                    SameNameAction::Recover
                }
                ("AB", "Pump") if ty == CardType::Creature => {
                    start.extend([("AB", "Pump"), ("Cost", first.get("Cost")?)]);
                    group.extend([("Destination", "Battlefield"), ("Tapped", "True")]);
                    SameNameAction::ReanimateTapped
                }
                _ => return None,
            };
            require_fields(first, &start)?;
            require_fields(self.sub(next)?, &group)?;
            let mut chain = Chain::default();
            self.target_slots(&Rd::new(first, "Pump"), &mut chain, true)?;
            return Some(Mode {
                targets: chain.targets,
                groups: chain.groups,
                effect: Effect::RemoveWithSameName {
                    other_type: None,
                    action,
                },
            });
        }
        require_fields(
            first,
            &[("SP", "Pump"), ("ValidTgts", valid), ("SubAbility", next)],
        )?;
        if valid == "Permanent.nonLand+OppCtrl" {
            require_fields(
                self.sub(next)?,
                &[
                    ("DB", "ChangeZoneAll"),
                    ("Origin", "Battlefield"),
                    ("Destination", "Exile"),
                    (
                        "ChangeType",
                        "TargetedCard.Self,Card.NotDefinedTargeted+token+sharesNameWith Targeted+ControlledBy TargetedController",
                    ),
                ],
            )?;
            let mut chain = Chain::default();
            self.target_slots(&Rd::new(first, "Pump"), &mut chain, false)?;
            return Some(Mode {
                targets: chain.targets,
                groups: chain.groups,
                effect: Effect::RemoveWithSameName {
                    other_type: None,
                    action: SameNameAction::ExileWithControllersTokens,
                },
            });
        }
        let (group, other_type) = match valid {
            "Permanent.nonLand" => ("Permanent", None),
            "Creature" | "Artifact" | "Enchantment" | "Land" => (valid, Some(card_type(valid)?)),
            _ => return None,
        };
        let second = self.sub(next)?;
        let filter =
            format!("TargetedCard.Self,{group}.NotDefinedTargeted+sharesNameWith Targeted");
        let action = match second.head()? {
            ("DB", "DestroyAll") => {
                require_fields(second, &[("DB", "DestroyAll"), ("ValidCards", &filter)])?;
                SameNameAction::Destroy
            }
            ("DB", "ChangeZoneAll") => {
                let to = second.get("Destination")?;
                require_fields(
                    second,
                    &[
                        ("DB", "ChangeZoneAll"),
                        ("ChangeType", &filter),
                        ("Origin", "Battlefield"),
                        ("Destination", to),
                    ],
                )?;
                match to {
                    "Hand" => SameNameAction::ReturnToHand,
                    "Exile" => SameNameAction::Exile,
                    _ => return None,
                }
            }
            _ => return None,
        };
        let mut chain = Chain::default();
        self.target_slots(&Rd::new(first, "Pump"), &mut chain, false)?;
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::RemoveWithSameName { other_type, action },
        })
    }

    /// D-555. Forge uses target-only Pump records to collect
    /// independent target words for one final instruction.
    pub(super) fn destroy_named_targets(&mut self, first: &'a Record) -> Option<Mode> {
        let mut rec = first;
        let mut chain = Chain::default();
        let mut seen = BTreeSet::new();
        while matches!(rec.head(), Some(("SP" | "DB", "Pump"))) {
            let pump = Rd::new(rec, "Pump");
            let slot = self.target_slots(&pump, &mut chain, false)?;
            let next = pump.get("SubAbility")?;
            if !chain.groups.is_empty()
                || !matches!(
                    chain.targets[slot as usize],
                    TargetFilter::Creature | TargetFilter::Permanent(_)
                )
                || !seen.insert(next)
                || chain.targets.len() > 10
            {
                return None;
            }
            pump.finish(&mut self.blockers);
            rec = self.sub(next)?;
            if !matches!(rec.head(), Some(("DB", _))) {
                return None;
            }
        }
        let destroy = Rd::new(rec, "Destroy");
        if rec.head() != Some(("DB", "Destroy"))
            || destroy.get("Defined") != Some("Targeted")
            || chain.targets.len() < 2
        {
            return None;
        }
        destroy.finish(&mut self.blockers);
        let effects = (0..chain.targets.len() as u8)
            .map(|slot| Effect::Destroy {
                what: ObjRef::Target(slot),
            })
            .collect();
        Some(Mode {
            targets: chain.targets,
            groups: Vec::new(),
            effect: Effect::Together(effects),
        })
    }

    /// D-2197. At resolution the same legal target has one or two
    /// destinations. Life gain follows either branch.
    pub(super) fn optional_graveyard_destination(&mut self, first: &'a Record) -> Option<Mode> {
        let test = first.get("ConditionPresent")?;
        let limit = test.strip_prefix("Card.cmcLE")?.parse().ok()?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "ChangeZone"),
                ("Optional", "True"),
                ("ValidTgts", "Permanent.YouOwn"),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("RememberChanged", "True"),
                ("ConditionDefined", "Targeted"),
                ("ConditionPresent", test),
                ("SubAbility", next),
            ],
        )?;
        let fallback = self.sub(next)?;
        let gain = fallback.get("SubAbility")?;
        require_fields(
            fallback,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Targeted"),
                ("Origin", "Graveyard"),
                ("Destination", "Hand"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ0"),
                ("SubAbility", gain),
            ],
        )?;
        let reward = self.sub(gain)?;
        let amount = reward.get("LifeAmount")?;
        let clear = reward.get("SubAbility")?;
        require_fields(
            reward,
            &[
                ("DB", "GainLife"),
                ("LifeAmount", amount),
                ("SubAbility", clear),
            ],
        )?;
        require_fields(
            self.sub(clear)?,
            &[("DB", "Cleanup"), ("ClearRemembered", "True")],
        )?;

        let mut chain = Chain::default();
        self.target_slots(&Rd::new(first, "ChangeZone"), &mut chain, true)?;
        let what = ObjRef::Target(0);
        let hand = Effect::ReturnToHand { what };
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::IfElse {
                    test: Condition::TargetAtMost {
                        what: Measure::ManaValue,
                        count: Amount::Fixed(limit),
                    },
                    then: Box::new(Effect::ChooseOne {
                        who: PlayerRef::You,
                        options: vec![hand.clone(), Effect::ReturnToBattlefield { what }],
                    }),
                    otherwise: Box::new(hand),
                },
                Effect::GainLife {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(amount.parse().ok()?),
                },
            ]),
        })
    }

    // D-722. The same target and a complementary comparison
    // determine exactly one destination at resolution.
    pub(super) fn graveyard_threshold(&mut self, first: &'a Record) -> Option<Mode> {
        let test = first.get("ConditionPresent")?;
        let name = test.strip_prefix("Card.cmcLE")?;
        let valid = first.get("ValidTgts")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("ValidTgts", valid),
                ("Origin", "Graveyard"),
                ("Destination", "Battlefield"),
                ("ConditionDefined", "Targeted"),
                ("ConditionPresent", test),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(next)?,
            &[
                ("DB", "ChangeZone"),
                ("Defined", "Targeted"),
                ("Origin", "Graveyard"),
                ("Destination", "Hand"),
                ("ConditionDefined", "Targeted"),
                ("ConditionPresent", &format!("Card.cmcGT{name}")),
            ],
        )?;
        if !self.face.svars.contains_key(name) {
            return None;
        }
        let count = self.expr(name)?;
        if !count.stands_alone() {
            return None;
        }
        let rd = Rd::new(first, "ChangeZone");
        let mut chain = Chain::default();
        self.target_slots(&rd, &mut chain, true)?;
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::CardInGraveyard {
                whose: Who::You,
                ..
            }]
        ) || !chain.groups.is_empty()
        {
            return None;
        }
        let what = ObjRef::Target(0);
        Some(Mode {
            targets: chain.targets,
            groups: Vec::new(),
            effect: Effect::IfElse {
                test: Condition::TargetAtMost {
                    what: Measure::ManaValue,
                    count,
                },
                then: Box::new(Effect::ReturnToBattlefield { what }),
                otherwise: Box::new(Effect::ReturnToHand { what }),
            },
        })
    }

    /// D-729. Match only the lower-than test paired with that
    /// exact positive difference for the same targeted player.
    pub(super) fn poison_gap(&mut self, rec: &'a Record, root: &str) -> Option<Mode> {
        let bound = rec.get("ConditionSVarCompare")?;
        let n = bound
            .strip_prefix("LT")?
            .parse::<u32>()
            .ok()
            .filter(|&n| n >= 2)?;
        let current = rec.get("ConditionCheckSVar")?;
        let amount = rec.get("Num")?;
        let mut fields = vec![
            (root, "Poison"),
            ("ValidTgts", "Player"),
            ("ConditionCheckSVar", current),
            ("ConditionSVarCompare", bound),
            ("Num", amount),
        ];
        if root == "AB" {
            fields.push(("Cost", rec.get("Cost")?));
            for key in ["Planeswalker", "Ultimate"] {
                if rec.get(key).is_some() {
                    fields.push((key, "True"));
                }
            }
        }
        require_fields(rec, &fields)?;
        if self.svar(current)? != "TargetedPlayer$Counters.Poison"
            || self.svar(amount)? != format!("Number${n}/Minus.{current}")
        {
            return None;
        }
        let theirs = Amount::PerPlayer(Box::new(Amount::PlayerCounters {
            players: Who::You,
            kind: CounterKind::POISON,
            highest: false,
        }));
        Some(Mode {
            targets: vec![TargetFilter::Player],
            groups: Vec::new(),
            effect: Effect::PlayerCounters {
                who: PlayerRef::Target(0),
                kind: CounterKind::POISON,
                count: Amount::Calc(Box::new(theirs), Calc::From(n)),
            },
        })
    }

    /// CR 601.2c, 602.2b. Target selection fixes the number of
    /// recipients before any payment or responses can change it.
    pub(super) fn artifact_limited_pump(&mut self, first: &'a Record) -> Option<Mode> {
        if self.in_effect || self.in_delayed || self.granting != 0 || !self.permanent() {
            return None;
        }
        let max = first.get("TargetMax")?;
        let count = self.svar(max)?.strip_prefix("Count$Valid ")?;
        let name = count
            .strip_suffix(".YouCtrl")
            .or_else(|| count.strip_prefix("Card.")?.strip_suffix("+YouCtrl"))?;
        let kind = card_model::ArtifactType::named(name)?;
        if first.get("KW") == Some("Indestructible") {
            require_fields(
                first,
                &[
                    ("AB", "Pump"),
                    ("Cost", first.get("Cost")?),
                    ("TargetMin", "0"),
                    ("TargetMax", max),
                    ("ValidTgts", "Creature.YouCtrl"),
                    ("NumAtt", "+1"),
                    ("KW", "Indestructible"),
                    ("SorcerySpeed", "True"),
                ],
            )?;
            return Some(Mode::power_and_indestructible(kind));
        }
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("AB", "Pump"),
                ("Cost", first.get("Cost")?),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("ValidTgts", "Creature.YouCtrl"),
                ("KW", "Haste"),
                ("SubAbility", next),
            ],
        )?;
        let last = self.sub(next)?;
        let rule = last.get("StaticAbilities")?;
        require_fields(
            last,
            &[
                ("DB", "Effect"),
                ("RememberObjects", "Targeted"),
                ("ExileOnMoved", "Battlefield"),
                ("StaticAbilities", rule),
            ],
        )?;
        require_fields(
            self.sub(rule)?,
            &[
                ("Mode", "CantBlockBy"),
                ("ValidAttacker", "Card.IsRemembered"),
                ("ValidBlocker", "Creature.withoutHaste"),
            ],
        )?;
        let index = u16::try_from(self.granted.len()).ok()?;
        self.granted.push(card_model::haste_evasion());
        Some(Mode::haste_and_evasion(kind, index))
    }

    /// D-1053. Each up-to-one choice is a separate target word.
    pub(super) fn tap_targets_by_control(&mut self, first: &'a Record) -> Option<Mode> {
        let mut chain = Chain::default();
        let mut link = first;
        for i in 0..3 {
            let valid = link.get("ValidTgts")?;
            let next = link.get("SubAbility")?;
            let mut fields = vec![
                (if i == 0 { "AB" } else { "DB" }, "Pump"),
                ("ValidTgts", valid),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("SubAbility", next),
            ];
            if i == 0 {
                fields.extend([("Planeswalker", "True"), ("Cost", link.get("Cost")?)]);
            }
            require_fields(link, &fields)?;
            self.target_slots_of(valid, 0, 1, &mut chain, false, false)?;
            link = self.sub(next)?;
            if link.head() != Some(("DB", "Pump")) {
                break;
            }
        }
        let tap = link.get("SubAbility")?;
        require_fields(
            link,
            &[
                ("DB", "Untap"),
                ("Defined", "Targeted.YouCtrl"),
                ("SubAbility", tap),
            ],
        )?;
        let tap = self.sub(tap)?;
        let gain = tap.get("SubAbility")?;
        require_fields(
            tap,
            &[
                ("DB", "Tap"),
                ("Defined", "Targeted.YouDontCtrl"),
                ("SubAbility", gain),
            ],
        )?;
        let gain = self.sub(gain)?;
        let n = gain.get("LifeAmount")?;
        require_fields(
            gain,
            &[("DB", "GainLife"), ("Defined", "You"), ("LifeAmount", n)],
        )?;
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Seq(vec![
                Effect::TapTargetsByControl { untap_yours: true },
                Effect::TapTargetsByControl { untap_yours: false },
                Effect::GainLife {
                    who: PlayerRef::You,
                    amount: Amount::Fixed(n.parse().ok()?),
                },
            ]),
        })
    }

    /// CR 608.2b–d, 701.50c. The second instruction uses the
    /// same group, regardless of which discards produced counters.
    pub(super) fn connive_then_phase(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.in_spell
            || !self.has_x_cost
            || self.in_trigger
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
            || self.svar("X") != Some("Count$xPaid")
        {
            return None;
        }
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("SP", "Connive"),
                ("ValidTgts", "Creature.YouCtrl"),
                ("TargetMin", "X"),
                ("TargetMax", "X"),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(next)?,
            &[
                ("DB", "Phases"),
                ("Defined", "Targeted"),
                ("AnyNumber", "True"),
            ],
        )?;
        Some(Mode::connive_then_phase())
    }

    /// D-2313, CR 107.3m, 608.2b–c. The permanent's own trigger
    /// targets exactly X creatures. The follow-up filters the same
    /// legal targets by control after tapping, including tapped ones.
    pub(super) fn tap_entry_targets(&mut self, first: &'a Record) -> Option<Mode> {
        if !self.trig.entered
            || !self.trig.it_is_this
            || !self.in_trigger
            || !self.has_x_cost
            || self.in_effect
            || self.in_delayed
            || self.granting != 0
            || !self.permanent()
            || self.svar("X") != Some("Count$xPaid")
        {
            return None;
        }
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Tap"),
                ("ValidTgts", "Creature"),
                ("TargetMin", "X"),
                ("TargetMax", "X"),
                ("SubAbility", next),
            ],
        )?;
        let place = self.sub(next)?;
        let defined = place.get("Defined")?;
        let negated = match defined {
            "Targeted.YouCtrl" => false,
            "Targeted.YouDontCtrl" => true,
            _ => return None,
        };
        let kind = place.get("CounterType")?;
        let n = place.get("CounterNum")?;
        require_fields(
            place,
            &[
                ("DB", "PutCounter"),
                ("Defined", defined),
                ("CounterType", kind),
                ("CounterNum", n),
            ],
        )?;
        let count = n.parse::<u32>().ok().filter(|n| *n > 0)?;
        let kind = self.counter_kind(Some(kind))?;
        let what = ObjRef::Target(0);
        Some(Mode {
            targets: vec![TargetFilter::Creature],
            groups: vec![TargetGroup {
                first: 0,
                count: 1,
                min: 0,
                pair: None,
                one_graveyard: false,
                division: None,
                variable: Some(card_model::VariableTargets::ExactlyX),
            }],
            effect: Effect::Seq(vec![
                Effect::EachTarget(Box::new(Effect::Tap { what })),
                Effect::EachTarget(Box::new(Effect::If {
                    test: Condition::Is {
                        what,
                        matches: vec![Selector {
                            controller: Who::You,
                            ..Selector::default()
                        }],
                        negated,
                    },
                    then: Box::new(Effect::PutCounters {
                        what,
                        kind,
                        count: Amount::Fixed(count),
                    }),
                })),
            ]),
        })
    }

    /// D-1050. Bind the selected player group directly. The repeat
    /// iterates the legal targets, never all seats or just target 0.
    pub(super) fn targeted_mill(&mut self, targets: &'a Record, root: &str) -> Option<Mode> {
        let max = targets.get("TargetMax")?;
        let key = targets.get("SubAbility")?;
        let mut fields = vec![
            (root, "Pump"),
            ("ValidTgts", "Player"),
            ("TargetMin", "0"),
            ("TargetMax", max),
            ("SubAbility", key),
        ];
        if root == "AB" {
            fields.push(("Cost", targets.get("Cost")?));
            if targets.get("Exhaust").is_some() {
                fields.push(("Exhaust", "True"));
            }
        }
        require_fields(targets, &fields)?;
        let repeat = self.sub(key)?;
        let each = repeat.get("RepeatSubAbility")?;
        require_fields(
            repeat,
            &[
                ("DB", "RepeatEach"),
                ("RepeatPlayers", "Targeted"),
                ("RepeatSubAbility", each),
            ],
        )?;
        let mill = self.sub(each)?;
        let n = mill.get("NumCards")?;
        require_fields(
            mill,
            &[("DB", "Mill"), ("Defined", "Remembered"), ("NumCards", n)],
        )?;
        if self.svar(max)? != "PlayerCountPlayers$Amount" {
            return None;
        }
        let who = PlayerRef::Target(0);
        let half = |round| Amount::Calc(Box::new(Amount::LibraryOf(who)), round);
        let amount = match self.svar(n)? {
            "Count$ValidLibrary Card.RememberedPlayerOwn/HalfDown" => half(Calc::HalfDown),
            "Count$ValidLibrary Card.RememberedPlayerOwn/HalfUp" => half(Calc::HalfUp),
            "Count$ValidGraveyard Card.RememberedPlayerCtrl" => self.per_player_amount(n)??,
            _ => return None,
        };
        let mut chain = Chain::default();
        self.target_slots_of("Player", 0, 1, &mut chain, false, false)?;
        chain.groups[0].variable = Some(card_model::VariableTargets::AnyNumber);
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::EachTarget(Box::new(Effect::Mill { who, amount })),
        })
    }
}
