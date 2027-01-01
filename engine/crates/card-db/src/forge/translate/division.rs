//! Translate effects divided among chosen targets, including variable
//! amounts and equal division.

use super::{Chain, Rd, Record, Tx, card_type, positive_keyword_number, require_fields};
use card_model::{
    Amount, Body, CardDest, CardType, CardZone, DamageBy, Division, DivisionKind, Effect,
    HandShown, Measure, Mode, ObjRef, Picker, PlayerRef, Selector, TargetFilter, TargetGroup,
    TargetRef,
};

impl<'a> Tx<'a> {
    /// D-1118. One optional whole search. An opponent is chosen
    /// after the reveal, unlike the target of a D-621 search.
    pub(super) fn divide_pair(&mut self, rec: &Record, exec: &str, first: &Record) -> Option<Body> {
        if self.in_effect || self.in_delayed || self.granting != 0 {
            return None;
        }
        require_fields(
            rec,
            &[
                ("Mode", "ChangesZone"),
                ("Origin", "Any"),
                ("Destination", "Battlefield"),
                ("ValidCard", "Card.Self"),
                ("Execute", exec),
                ("OptionalDecider", "You"),
            ],
        )?;
        let filter = first.get("ChangeType")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Library"),
                ("ChangeType", filter),
                ("ChangeNum", "2"),
                ("DifferentNames", "True"),
                ("Exactly", "True"),
                ("RememberChanged", "True"),
                ("Reveal", "True"),
                ("Shuffle", "False"),
                ("SubAbility", next),
            ],
        )?;
        let choose = self.sub(next)?;
        let take = choose.get("SubAbility")?;
        let mut fields = vec![
            ("DB", "ChoosePlayer"),
            ("Defined", "You"),
            ("Choices", "Player.Opponent"),
            ("SubAbility", take),
        ];
        if let Some(title) = choose.get("ChoiceTitle") {
            fields.push(("ChoiceTitle", title));
        }
        require_fields(choose, &fields)?;
        let chosen = self.sub(take)?;
        let rest = chosen.get("SubAbility")?;
        require_fields(
            chosen,
            &[
                ("DB", "ChangeZone"),
                ("Origin", "Library"),
                ("Destination", "Hand"),
                ("ChangeType", "Card.IsRemembered"),
                ("Chooser", "ChosenPlayer"),
                ("ChangeNum", "1"),
                ("Mandatory", "True"),
                ("NoLooking", "True"),
                ("Shuffle", "False"),
                ("SubAbility", rest),
            ],
        )?;
        let other = self.sub(rest)?;
        let end = other.get("SubAbility")?;
        require_fields(
            other,
            &[
                ("DB", "ChangeZoneAll"),
                ("Origin", "Library"),
                ("Destination", "Graveyard"),
                ("ChangeType", "Card.IsRemembered"),
                ("Shuffle", "True"),
                ("SubAbility", end),
            ],
        )?;
        require_fields(
            self.sub(end)?,
            &[
                ("DB", "Cleanup"),
                ("ClearRemembered", "True"),
                ("ClearChosenPlayer", "True"),
            ],
        )?;
        let what = self.selector(filter)?;
        if what.not_name.is_none()
            || what
                != (Selector {
                    not_name: what.not_name.clone(),
                    ..Selector::default()
                })
        {
            return None;
        }
        Some(Body::Effect(Mode {
            targets: Vec::new(),
            groups: Vec::new(),
            effect: Effect::ChooseCards {
                who: PlayerRef::You,
                by: Picker::Owner,
                from: CardZone::Library,
                to: CardDest::Stay,
                cards: vec![what],
                count: Amount::Fixed(2),
                must: false,
                reveal: true,
                shuffle: true,
                optional: true,
                share_land_type: false,
                selection: Some(card_model::CardSelectionRule::DividePair),
                shown: HandShown::No,
                from_all: false,
                gain_control: false,
                search_also: Vec::new(),
            },
        }))
    }

    /// D-1871. One counter placement with a distinct mandatory
    /// target for each amount. Keep each amount in its announced slot.
    pub(super) fn counters_on_distinct_targets(&mut self, first: &'a Record) -> Option<Mode> {
        let name = first.get("CounterType")?;
        let kind = self.counter_kind(Some(name))?;
        let mut rec = first;
        let mut parts = Vec::new();
        loop {
            let index = parts.len();
            if index >= 3 {
                return None;
            }
            let amount = rec.get("CounterNum")?;
            let mut fields = vec![
                (if index == 0 { "SP" } else { "DB" }, "PutCounter"),
                ("ValidTgts", "Creature"),
                ("CounterType", name),
                ("CounterNum", amount),
            ];
            if index != 0 || rec.get("TargetUnique").is_some() {
                fields.push(("TargetUnique", "True"));
            }
            let next = rec.get("SubAbility");
            if let Some(sub) = next {
                fields.push(("SubAbility", sub));
            }
            require_fields(rec, &fields)?;
            parts.push(Effect::PutCounters {
                what: ObjRef::Target(index as u8),
                kind,
                count: Amount::Fixed(positive_keyword_number(amount)?),
            });
            let Some(next) = next else { break };
            rec = self.sub(next)?;
        }
        let count = parts.len() as u8;
        if count < 2 {
            return None;
        }
        Some(Mode {
            targets: vec![TargetFilter::Creature; parts.len()],
            groups: vec![TargetGroup {
                first: 0,
                min: count,
                count,
                one_graveyard: false,
                division: None,
                pair: None,
                variable: None,
            }],
            effect: Effect::Together(parts),
        })
    }

    /// D-2045. The first target supplies both amounts and deals both
    /// parts of the same damage event. Only it must remain legal for
    /// the damage to itself. TargetUnique also excludes it from slot 1.
    pub(super) fn power_damage_pair(&mut self, first: &'a Record) -> Option<Mode> {
        let other = first.get("SubAbility")?;
        let own = first.get("NumDmg")?;
        require_fields(
            first,
            &[
                ("SP", "DealDamage"),
                ("ValidTgts", "Creature.YouCtrl"),
                ("NumDmg", own),
                ("DamageMap", "True"),
                ("SubAbility", other),
                ("DamageSource", "ThisTargetedCard"),
            ],
        )?;
        let next = self.sub(other)?;
        let second = next.get("NumDmg")?;
        let end = next.get("SubAbility")?;
        require_fields(
            next,
            &[
                ("DB", "DealDamage"),
                ("ValidTgts", "Any"),
                ("TargetUnique", "True"),
                ("NumDmg", second),
                ("SubAbility", end),
                ("DamageSource", "ParentTarget"),
            ],
        )?;
        require_fields(self.sub(end)?, &[("DB", "DamageResolve")])?;
        if self.svar(own)? != "Targeted$CardPower"
            || self.svar(second)? != "ParentTargeted$CardPower"
        {
            return None;
        }
        Some(Mode {
            targets: vec![
                TargetFilter::Permanent(vec![self.permanent_selector("Creature.YouCtrl")?]),
                TargetFilter::AnyTarget,
            ],
            groups: vec![TargetGroup {
                first: 0,
                min: 2,
                count: 2,
                one_graveyard: false,
                division: None,
                pair: None,
                variable: None,
            }],
            effect: Effect::Together(
                (0..2)
                    .map(|slot| Effect::DealDamage {
                        to: TargetRef::Target(slot),
                        amount: Amount::OfTarget {
                            slot: 0,
                            what: Measure::Power,
                        },
                        by: DamageBy::Target(0),
                    })
                    .collect(),
            ),
        })
    }

    /// D-1009. The number of targets and total counters share a
    /// limit. The player can leave part of that total undistributed.
    pub(super) fn divided_life_counters(&mut self, rec: &'a Record) -> Option<Mode> {
        let valid = rec.get("ValidTgts")?;
        let counter = rec.get("CounterType")?;
        let limit = rec.get("TargetMax")?;
        require_fields(
            rec,
            &[
                ("DB", "PutCounter"),
                ("ValidTgts", valid),
                ("CounterType", counter),
                ("TargetMin", "0"),
                ("TargetMax", limit),
                ("DividedAsYouChoose", limit),
                ("DividedUpTo", "True"),
            ],
        )?;
        if self.svar(limit)? != "Count$LifeYouGainedThisTurn" {
            return None;
        }
        let kind = self.counter_kind(Some(counter))?;
        let mut chain = Chain::default();
        let first = self.target_slots_of(valid, 0, 1, &mut chain, false, false)?;
        if !matches!(
            chain.targets.as_slice(),
            [TargetFilter::Creature | TargetFilter::Permanent(_)]
        ) {
            return None;
        }
        let group = chain.groups.last_mut()?;
        group.variable = Some(card_model::VariableTargets::UpToLifeGained);
        group.division = Some(Division {
            kind: DivisionKind::Counters(kind),
            total: 1,
            double_at_x: None,
        });
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Divide { first },
        })
    }

    /// CR 601.2d, 608.2b. The target count is independent of X.
    pub(super) fn divide_evenly(&mut self, rec: &'a Record) -> Option<Mode> {
        let max = rec.get("TargetMax")?;
        require_fields(
            rec,
            &[
                ("SP", "DealDamage"),
                ("ValidTgts", "Any"),
                ("NumDmg", "X"),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("DivideEvenly", "RoundedDown"),
            ],
        )?;
        let (players, others) = self
            .svar(max)?
            .strip_prefix("SVar$")?
            .split_once("/Plus.")?;
        if self.svar(players)? != "PlayerCountPlayers$Amount"
            || self.svar(others)? != "Count$Valid Any"
            || self.svar("X")? != "Count$xPaid"
        {
            return None;
        }
        let mut chain = Chain::default();
        self.target_slots_of("Any", 0, 1, &mut chain, false, false)?;
        chain.groups[0].variable = Some(card_model::VariableTargets::AnyNumber);
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::DivideXEvenly,
        })
    }

    /// CR 603.3d. A single count supplies both the maximum number
    /// of targets and the exact damage to assign if any are chosen.
    pub(super) fn divided_controlled_count(&mut self, rec: &'a Record) -> Option<Mode> {
        let count = rec.get("NumDmg")?;
        let valid = rec.get("ValidTgts")?;
        require_fields(
            rec,
            &[
                ("DB", "DealDamage"),
                ("NumDmg", count),
                ("TargetMin", "0"),
                ("TargetMax", count),
                ("DividedAsYouChoose", count),
                ("ValidTgts", valid),
            ],
        )?;
        let ty = card_type(
            self.svar(count)?
                .strip_prefix("Count$Valid ")?
                .strip_suffix(".YouCtrl")?,
        )?;
        let mut chain = Chain::default();
        let first = self.target_slots_of(valid, 0, 1, &mut chain, false, false)?;
        let g = chain.groups.last_mut()?;
        g.variable = Some(card_model::VariableTargets::UpToControlledType(ty));
        g.division = Some(card_model::Division {
            kind: card_model::DivisionKind::Damage,
            total: 1,
            double_at_x: None,
        });
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Divide { first },
        })
    }

    /// CR 601.2c–d. Power determines both the maximum number of
    /// targets and the total damage divided among those targets.
    pub(super) fn divided_power_damage(&mut self, rec: &'a Record) -> Option<Mode> {
        let power = rec.get("NumDmg")?;
        require_fields(
            rec,
            &[
                ("SP", "DealDamage"),
                ("ValidTgts", "Creature"),
                ("NumDmg", power),
                ("TargetMin", "0"),
                ("TargetMax", power),
                ("DividedAsYouChoose", power),
            ],
        )?;
        if self.svar(power)? != "Count$Valid Creature.YouCtrl$GreatestCardPower" {
            return None;
        }
        let mut chain = Chain::default();
        let first = self.target_slots_of("Creature", 0, 1, &mut chain, false, false)?;
        let group = chain.groups.last_mut()?;
        group.variable = Some(card_model::VariableTargets::UpToGreatestPower);
        group.division = Some(card_model::Division {
            kind: card_model::DivisionKind::Damage,
            total: 1,
            double_at_x: None,
        });
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Divide { first },
        })
    }

    /// D-1039. One announced X supplies the whole amount divided
    /// among a variable number of targets. PayLife<X> and the printed
    /// mana cost have already been checked in ability().
    pub(super) fn divided_announced_x(&mut self, rec: &'a Record) -> Option<Mode> {
        let (_, api) = rec.head()?;
        let valid = rec.get("ValidTgts")?;
        let max = rec.get("TargetMax")?;
        let mut fields = vec![
            ("SP", api),
            ("ValidTgts", valid),
            ("TargetMin", "0"),
            ("TargetMax", max),
            ("DividedAsYouChoose", "X"),
        ];
        if let Some(cost) = rec.get("Cost") {
            fields.push(("Cost", cost));
        }
        let kind = match api {
            "DealDamage" => {
                fields.push(("NumDmg", "X"));
                DivisionKind::Damage
            }
            "PutCounter" => {
                let counter = rec.get("CounterType")?;
                fields.extend([("CounterType", counter), ("CounterNum", "X")]);
                DivisionKind::Counters(self.counter_kind(Some(counter))?)
            }
            _ => return None,
        };
        require_fields(rec, &fields)?;
        if self.svar("X")? != "Count$xPaid" {
            return None;
        }
        if max != "X" {
            let count = self.svar(max)?;
            if valid == "Any" {
                let all = count.strip_prefix("PlayerCountPlayers$Amount/Plus.")?;
                if self.svar(all)? != "Count$Valid Any" {
                    return None;
                }
            } else if count.strip_prefix("Count$Valid ") != Some(valid) {
                return None;
            }
        }
        let mut chain = Chain::default();
        let first = self.target_slots_of(valid, 0, 1, &mut chain, false, false)?;
        match chain.targets.as_slice() {
            [TargetFilter::Creature] => {}
            [TargetFilter::AnyTarget] if kind == DivisionKind::Damage => {}
            [TargetFilter::Permanent(v)]
                if !v.is_empty() && v.iter().all(|s| s.types == [CardType::Creature]) => {}
            _ => return None,
        }
        let group = chain.groups.last_mut()?;
        group.variable = Some(card_model::VariableTargets::UpToX);
        group.division = Some(Division {
            kind,
            total: 1,
            double_at_x: None,
        });
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Divide { first },
        })
    }

    /// D-733. The same expression supplies both the damage and
    /// the total divided on announcement. Prove both arms before
    /// lowering it to the usual per-target damage instruction.
    pub(super) fn divided_x_damage(&mut self, rec: &'a Record) -> Option<Mode> {
        let valid = rec.get("ValidTgts")?;
        let amount = rec.get("NumDmg")?;
        let max = rec.get("TargetMax")?;
        require_fields(
            rec,
            &[
                ("SP", "DealDamage"),
                ("NumDmg", amount),
                ("ValidTgts", valid),
                ("TargetMin", "0"),
                ("TargetMax", max),
                ("DividedAsYouChoose", amount),
            ],
        )?;
        let (threshold, doubled) = self
            .svar(amount)?
            .strip_prefix("Count$Compare X LT")?
            .split_once(".X.")?;
        let threshold = threshold.parse::<u32>().ok().filter(|&n| n > 0)?;
        if self.svar("X")? != "Count$xPaid" || self.svar(doubled)? != "Count$xPaid/Twice" {
            return None;
        }
        let mut chain = Chain::default();
        let first = self.target_slots(&Rd::new(rec, "DealDamage"), &mut chain, false)?;
        let group = chain.groups.last_mut()?;
        if group.count < 2 || group.variable.is_some() {
            return None;
        }
        group.division = Some(Division {
            kind: DivisionKind::Damage,
            total: 1,
            double_at_x: Some(threshold),
        });
        Some(Mode {
            targets: chain.targets,
            groups: chain.groups,
            effect: Effect::Divide { first },
        })
    }

    /// CR 115.3, 608.2f. Store the two independent target words
    /// directly. Forge saves the first list as remembered and the
    /// second as imprinted to refer to both in one PutCounterAll.
    pub(super) fn paired_counter_targets(&mut self, first: &'a Record) -> Option<Body> {
        if !self.trig.entered
            || !self.trig.it_is_this
            || self.in_delayed
            || self.in_effect
            || self.granting != 0
        {
            return None;
        }
        let x = first.get("TargetMax")?;
        let next = first.get("SubAbility")?;
        require_fields(
            first,
            &[
                ("DB", "Pump"),
                ("ValidTgts", "Creature"),
                ("TargetMin", "0"),
                ("TargetMax", x),
                ("RememberTargets", "True"),
                ("SubAbility", next),
            ],
        )?;
        let second = self.sub(next)?;
        let y = second.get("TargetMax")?;
        let put = second.get("SubAbility")?;
        require_fields(
            second,
            &[
                ("DB", "Pump"),
                ("ValidTgts", "Artifact"),
                ("TargetMin", "0"),
                ("TargetMax", y),
                ("ImprintCards", "ThisTargetedCard"),
                ("SubAbility", put),
            ],
        )?;
        if self.svar(x)? != "Count$Valid Creature" || self.svar(y)? != "Count$Valid Artifact" {
            return None;
        }
        let action = self.sub(put)?;
        let clear = action.get("SubAbility")?;
        let a = action.get("CounterType")?;
        let b = action.get("CounterType2")?;
        let n = action.get("CounterNum")?;
        require_fields(
            action,
            &[
                ("DB", "PutCounterAll"),
                ("ValidCards", "Creature.IsRemembered"),
                ("CounterType", a),
                ("CounterNum", n),
                ("ValidCards2", "Artifact.IsImprinted"),
                ("CounterType2", b),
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
        let first = self.counter_kind(Some(a))?;
        let second = self.counter_kind(Some(b))?;
        let count = n
            .parse::<u32>()
            .ok()
            .filter(|n| *n > 0 && first != second)?;
        let part = |target, kind| Mode {
            targets: vec![target],
            groups: vec![TargetGroup {
                first: 0,
                count: 1,
                min: 0,
                one_graveyard: false,
                division: None,
                pair: None,
                variable: Some(card_model::VariableTargets::AnyNumber),
            }],
            effect: Effect::EachTarget(Box::new(Effect::PutCounters {
                what: ObjRef::Target(0),
                kind,
                count: Amount::Fixed(count),
            })),
        };
        Some(Body::Simultaneous(Box::new([
            part(TargetFilter::Creature, first),
            part(
                TargetFilter::Permanent(vec![self.permanent_selector("Artifact")?]),
                second,
            ),
        ])))
    }

    // D-1706. One instruction on independent land and creature
    // targets, including a land creature named by both slots.
    pub(super) fn optional_counter_pair(&mut self, first: &'a Record) -> Option<Body> {
        let next = first.get("SubAbility")?;
        let kind = first.get("CounterType")?;
        require_fields(
            first,
            &[
                ("DB", "PutCounter"),
                ("ValidTgts", "Land"),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("CounterType", kind),
                ("CounterNum", "1"),
                ("SubAbility", next),
            ],
        )?;
        require_fields(
            self.sub(next)?,
            &[
                ("DB", "PutCounter"),
                ("ValidTgts", "Creature"),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("CounterType", kind),
                ("CounterNum", "1"),
            ],
        )?;
        let kind = self.counter_kind(Some(kind))?;
        let part = |target| Mode {
            targets: vec![target],
            groups: vec![TargetGroup {
                first: 0,
                count: 1,
                min: 0,
                one_graveyard: false,
                division: None,
                pair: None,
                variable: None,
            }],
            effect: Effect::PutCounters {
                what: ObjRef::Target(0),
                kind,
                count: Amount::Fixed(1),
            },
        };
        Some(Body::Simultaneous(Box::new([
            part(TargetFilter::Permanent(vec![
                self.permanent_selector("Land")?,
            ])),
            part(TargetFilter::Creature),
        ])))
    }
}
