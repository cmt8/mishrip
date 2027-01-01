//! Legal combinations of payment parts, mana abilities and activation restrictions.

use card_model::{Amount, CardType, Cost, Effect, GraveyardExile, ObjRef, TargetRef};

/// D-320. Choosing a color within the ability must leave the
/// mana symbols and control of all permanents intact.
pub(crate) fn devotion_cost(cost: &Cost) -> bool {
    *cost
        == Cost {
            tap: true,
            mana: cost.mana.clone(),
            ..Cost::default()
        }
        && !cost
            .mana
            .as_ref()
            .is_some_and(|m| m.has_x() || m.has_phyrexian())
}

/// D-239. The planner can reserve the group and a separate tap symbol.
/// Each activation produces one chosen mana or a fixed number of one
/// type. Restrictions on what this mana can pay still apply.
pub(crate) fn mana_tap_cost(cost: &Cost, produce: &card_model::ManaProduce) -> bool {
    use card_model::ManaProduce;
    *cost
        == Cost {
            tap: cost.tap,
            tap_others: cost.tap_others.clone(),
            ..Cost::default()
        }
        && match produce {
            ManaProduce::One(_)
            | ManaProduce::AnyColor
            | ManaProduce::OneOf(_)
            | ManaProduce::CommanderIdentity => true,
            ManaProduce::Times { of, .. } => of.len() == 1,
            _ => false,
        }
}

/// D-1246. The two payments are disjoint by construction.
/// The planner reserves the source separately from the chosen set.
pub(super) fn exile_source_and_others(cost: &Cost) -> bool {
    cost.exile_this_permanent
        && cost.exile_permanents.as_ref().is_some_and(|payment| {
            payment.count > 0 && !payment.what.is_empty() && payment.what.iter().all(|s| s.other)
        })
        && *cost
            == Cost {
                mana: cost.mana.clone(),
                exile_this_permanent: true,
                exile_permanents: cost.exile_permanents.clone(),
                ..Cost::default()
            }
}

/// D-524. One linked creature, paid by exile from the battlefield.
pub(crate) fn mana_creature_exile(cost: &Cost, produce: &card_model::ManaProduce) -> bool {
    matches!(produce, card_model::ManaProduce::ExiledCreaturePlusOne)
        && cost.exile_permanents.as_ref().is_some_and(|x| {
            x.count == 1
                && x.what
                    == [card_model::Selector {
                        types: vec![card_model::CardType::Creature],
                        ..Default::default()
                    }]
        })
        && *cost
            == Cost {
                exile_permanents: cost.exile_permanents.clone(),
                ..Cost::default()
            }
}

/// D-523. The player chooses one unrestricted card to discard.
pub(crate) fn mana_discard_cost(cost: &Cost, produce: &card_model::ManaProduce) -> bool {
    use card_model::{ManaProduce, ManaSymbol};
    let Some(d) = &cost.discard else { return false };
    if d.count != 1
        || d.what != [card_model::Selector::default()]
        || *cost
            != (Cost {
                mana: cost.mana.clone(),
                tap: cost.tap,
                discard: Some(d.clone()),
                ..Cost::default()
            })
    {
        return false;
    }
    match (cost.tap, &cost.mana) {
        (false, None) => matches!(
            produce,
            ManaProduce::One(_) | ManaProduce::OneOf(_) | ManaProduce::AnyColor
        ),
        // D-2380. The tap limits this to one activation in a plan.
        // Keep one typed input and a fixed output of a single type.
        (true, Some(mana))
            if matches!(
                mana.symbols.as_slice(),
                [ManaSymbol::Colored(_) | ManaSymbol::Colorless]
            ) =>
        {
            matches!(produce, ManaProduce::One(_))
                || matches!(produce, ManaProduce::Times {of, count: 1..} if of.len()==1)
        }
        _ => false,
    }
}

/// D-522. Pay only life, producing exactly one unit per activation.
pub(crate) fn mana_life_cost(cost: &Cost, produce: &card_model::ManaProduce) -> bool {
    use card_model::ManaProduce;
    cost.only_life()
        && matches!(
            produce,
            ManaProduce::One(_) | ManaProduce::OneOf(_) | ManaProduce::AnyColor
        )
}

/// D-252b. A repeatable payment of mana for exactly one unit.
/// The planner can activate this once per unit of the outer cost.
pub(crate) fn mana_filter(cost: &Cost, produce: &card_model::ManaProduce) -> bool {
    use card_model::ManaProduce;
    (cost.only_mana()
        || cost.colored_mana_and_life()
        || *cost
            == Cost {
                mana: cost.mana.clone(),
                untap: Some(card_model::UntapCost::Symbol),
                ..Cost::default()
            })
        && cost
            .mana
            .as_ref()
            .is_some_and(|m| m.mana_value() > 0 && !m.has_x() && !m.has_phyrexian())
        && matches!(
            produce,
            ManaProduce::One(_) | ManaProduce::AnyColor | ManaProduce::OneOf(_)
        )
}

/// D-993, D-1126. The complete cost is a single placement
/// or removal on the source, with an independent turn limit.
pub(crate) fn mana_counter_limit(cost: &Cost, produce: &card_model::ManaProduce) -> bool {
    use card_model::CounterKind;
    if cost.remove_counters.is_some() {
        return !cost.tap && mana_counter_cost(cost, produce);
    }
    matches!(
        cost.add_counters,
        Some((
            CounterKind::Stat { .. } | CounterKind::PlusOne | CounterKind::MinusOne,
            1..
        ))
    ) && *cost
        == Cost {
            add_counters: cost.add_counters,
            ..Cost::default()
        }
        && matches!(produce, card_model::ManaProduce::One(_))
}

/// CR 118.3, 605.3. One resource with a known amount per activation.
/// No secondary instruction, additional payment or dynamic yield.
pub(crate) fn mana_counter_cost(cost: &Cost, produce: &card_model::ManaProduce) -> bool {
    use card_model::ManaProduce;
    let payment = match (cost.energy, cost.remove_counters) {
        (0, Some((kind, n))) if n > 0 && kind != card_model::CounterKind::LOYALTY => Cost {
            tap: cost.tap,
            remove_counters: Some((kind, n)),
            ..Cost::default()
        },
        (n, None) if n > 0 => Cost {
            tap: cost.tap,
            energy: n,
            ..Cost::default()
        },
        _ => return false,
    };
    if matches!(produce, ManaProduce::StoredType) {
        return payment == *cost && cost.tap && matches!(cost.remove_counters, Some((_, 1)));
    }
    payment == *cost
        && matches!(
            produce,
            ManaProduce::One(_)
                | ManaProduce::AnyColor
                | ManaProduce::OneOf(_)
                | ManaProduce::Times { .. }
                | ManaProduce::Fixed(_)
                | ManaProduce::DifferentPair
                | ManaProduce::Combination { .. }
        )
}

/// CR 605.3b. The planner previews each yield before payment and
/// checks it again as the ability resolves (D-066, D-102).
pub fn mana_countable(a: &Amount, cost: &card_model::Cost) -> bool {
    // D-2702. Unlike a life total, this cumulative amount can
    // only grow during payment. A later tap sees any actual gain.
    // Limit it to the direct amount since a calculation (such as
    // a remainder) could fall when its input increases.
    if matches!(
        a,
        Amount::LifeThisTurn {
            players: card_model::Who::You,
            gained: true
        }
    ) {
        return *cost
            == Cost {
                tap: cost.tap,
                ..Cost::default()
            };
    }
    stable_mana_amount(a, cost)
}

/// Quantities that the ability's own cost leaves unchanged, including
/// when used inside another calculation.
fn stable_mana_amount(a: &Amount, cost: &Cost) -> bool {
    match a {
        Amount::Fixed(_) => true,
        Amount::Count(s) | Amount::TotalPower(s) => s.tapped.is_none(),
        Amount::Among {
            of,
            what: card_model::Aggregate::MostSameCreatureType,
        } => {
            of.tapped.is_none()
                && *cost
                    == Cost {
                        tap: cost.tap,
                        ..Cost::default()
                    }
        }
        Amount::Greatest { of, .. } => of.tapped.is_none(),
        Amount::CountersOnThis(_) | Amount::AllCountersOnThis => cost.remove_counters.is_none(),
        // CR 727. Paying a mana cost doesn't pass the initiative.
        Amount::CompletedDungeons | Amount::MostDrawnThisTurn(_) | Amount::HasInitiative => true,
        Amount::CardsIn { .. }
        | Amount::Devotion(_)
        | Amount::Domain
        | Amount::Party
        | Amount::HandSize
        | Amount::Players(_) => true,
        // The source's own power or toughness (paying doesn't change it).
        Amount::SourcePower | Amount::SourceToughness => true,
        Amount::ControlsLands(_) => true,
        Amount::Calc(base, _) | Amount::IfAtLeast { test: base, .. } => {
            stable_mana_amount(base, cost)
        }
        _ => false,
    }
}

/// CR 605.3. D-1660. One tap and a bounded, unfiltered graveyard
/// payment, optionally with a fixed mana cost. Unlike forage, this
/// has no alternative sacrifice and creates no forage trigger.
pub(crate) fn mana_graveyard_exile(cost: &Cost, produce: &card_model::ManaProduce) -> bool {
    matches!(&cost.exile_from_graveyard, Some(card_model::GraveyardExile::Cards(ch))
        if (1..=7).contains(&ch.count) && ch.what == [card_model::Selector::default()])
        && *cost
            == Cost {
                tap: true,
                mana: cost.mana.clone(),
                exile_from_graveyard: cost.exile_from_graveyard.clone(),
                ..Default::default()
            }
        && matches!(
            produce,
            card_model::ManaProduce::One(_) | card_model::ManaProduce::AnyColor
        )
}

pub(crate) fn mana_forage(cost: &Cost, produce: &card_model::ManaProduce) -> bool {
    *cost
        == Cost {
            tap: true,
            forage: true,
            ..Default::default()
        }
        && matches!(produce,card_model::ManaProduce::Combination{of,count:1..} if !of.is_empty())
}

/// CR 107.3a, 605.3. Announce a nonnegative number of tokens and
/// pay the tap symbol and life cost only once for the entire group.
pub(crate) fn mana_tap_tokens(cost: &Cost, produce: &card_model::ManaProduce) -> bool {
    matches!(cost.choice_x.as_deref(),Some(card_model::ActivationChoice::Tap(v))
        if v.as_slice()==[card_model::Selector{token:Some(true),..Default::default()}])
        && *cost
            == Cost {
                tap: true,
                life: cost.life,
                choice_x: cost.choice_x.clone(),
                ..Default::default()
            }
        && matches!(produce,card_model::ManaProduce::CombinationCounted{of,amount:Amount::X} if !of.is_empty())
}

/// CR 107.3a, 605.3. One tap and an announced number of
/// named counters. The same X fixes the entire mana yield.
pub(crate) fn mana_counter_x(cost: &Cost, produce: &card_model::ManaProduce) -> bool {
    use card_model::{CounterKind, ManaProduce};
    matches!(cost.remove_x_counters, Some(k @ CounterKind::Named(_))
        if k.keyword().is_none() && !matches!(k, CounterKind::LOYALTY | CounterKind::DEFENSE | CounterKind::ENERGY))
        && *cost
            == Cost {
                tap: true,
                remove_x_counters: cost.remove_x_counters,
                ..Cost::default()
            }
        && matches!(produce, ManaProduce::Counted { of, amount: Amount::X }
            | ManaProduce::CombinationCounted { of, amount: Amount::X } if !of.is_empty())
}

/// CR 106.7. No other cost may change what the land could
/// produce between selecting it and paying for this ability.
pub(crate) fn mana_sacrificed_land(cost: &Cost) -> bool {
    cost.sacrifice.as_ref().is_some_and(|ch| {
        ch.count == 1
            && !ch.what.is_empty()
            && ch
                .what
                .iter()
                .all(|s| s.types == [card_model::CardType::Land])
    }) && *cost
        == Cost {
            sacrifice: cost.sacrifice.clone(),
            ..Cost::default()
        }
}

/// D-1455. One candidate, one quantity and one fixed type.
pub(crate) fn mana_sacrifice_value(cost: &Cost, produce: &card_model::ManaProduce) -> bool {
    produce.counts_sacrificed_value()
        && matches!(produce,card_model::ManaProduce::Counted{of,..} if of.len()==1)
        && cost.sacrifice.as_ref().is_some_and(|ch| ch.count == 1)
        && *cost
            == Cost {
                tap: true,
                sacrifice: cost.sacrifice.clone(),
                ..Cost::default()
            }
}

/// D-764. CR 608.2h. A tap and sacrifice cannot change
/// the counters the source had when it left the battlefield.
pub(crate) fn mana_from_sacrificed_counters(
    produce: &card_model::ManaProduce,
    cost: &Cost,
) -> bool {
    matches!(
        produce,
        card_model::ManaProduce::Counted {
            amount: Amount::CountersOnThis(_) | Amount::AllCountersOnThis,
            ..
        }
    ) && *cost
        == Cost {
            tap: true,
            sacrifice_self: true,
            ..Cost::default()
        }
}

pub(crate) fn mana_side_effect(e: &Effect, cost: &Cost) -> bool {
    use card_model::{CounterKind, DamageBy, PlayerRef};
    match e {
        e if cost.sacrifice_after_last_counter(e) => true,
        Effect::Seq(v) => {
            !v.is_empty()
                && v.iter().all(|part| {
                    !matches!(part, Effect::RemoveCounters { .. }) && mana_side_effect(part, cost)
                })
        }
        // D-1138. Registering a one-shot delayed trigger doesn't
        // alter this payment. The grant is validated independently.
        Effect::DelayedTrigger {
            window: card_model::DelayWindow::ThisTurn,
            player: None,
            amount: None,
            objects: None,
            one: false,
            every_time: false,
            ..
        } => {
            *cost
                == Cost {
                    tap: true,
                    ..Cost::default()
                }
        }
        // D-1137. CR 605.3b. One ordinary numbered die, no further instructions.
        Effect::RollDice(roll) => {
            *cost
                == Cost {
                    tap: true,
                    ..Cost::default()
                }
                && roll.count == 1
                && roll.sides > 0
                && roll.modifier == Amount::Fixed(0)
                && !roll.difference
                && roll.instructions().next().is_none()
        }
        // D-1374. A fixed depletion follows production. A missing
        // counter does not make the tap illegal (CR 609.3).
        Effect::RemoveCounters {
            from: card_model::CounterSubject::Object(ObjRef::This),
            kind: Some(kind @ CounterKind::Named(_)),
            count: Some(Amount::Fixed(1..)),
            up_to: false,
        }
        // CR 605.3b. Use an ordinary counter on the tapped source.
        // The cost leaves that permanent in place and unavailable
        // for another tap in this payment.
        | Effect::PutCounters {
            what: ObjRef::This,
            kind: kind @ CounterKind::Named(_),
            count: Amount::Fixed(1..),
        } => {
            *cost
                == Cost {
                    tap: true,
                    life: if matches!(e, Effect::PutCounters {..}) {cost.life} else {0},
                    ..Cost::default()
                }
                && kind.keyword().is_none()
                && !matches!(
                    *kind,
                    CounterKind::LOYALTY
                        | CounterKind::LORE
                        | CounterKind::SHIELD
                        | CounterKind::STUN
                        | CounterKind::FINALITY
                )
        }
        Effect::DealDamage {
            to: TargetRef::Players(PlayerRef::You),
            amount: Amount::Fixed(_),
            by: DamageBy::This,
        }
        | Effect::LoseLife {
            who: PlayerRef::You | PlayerRef::Each,
            amount: Amount::Fixed(_),
        }
        | Effect::GainLife {
            who: PlayerRef::You | PlayerRef::EachOpponent,
            amount: Amount::Fixed(_),
        } => true,
        // CR 605.3b. A single battlefield check after the tap.
        Effect::If {
            test: card_model::Condition::Control{what,at_least:1},
            then,
        } => *cost == Cost {tap:true,..Cost::default()}
            && what.controller==card_model::Who::You
            && (what.simple_branch() || !what.one_of.is_empty()
                && what.one_of.iter().all(|branch| branch.simple_branch() && branch.controller==card_model::Who::Any)
                && *what==card_model::Selector{controller:card_model::Who::You,one_of:what.one_of.clone(),..Default::default()})
            && matches!(**then,Effect::GainLife{who:PlayerRef::You,amount:Amount::Fixed(1..)}),
        // D-1621. An acquired blessing cannot be lost during payment.
        Effect::LoseLife {
            who: PlayerRef::You,
            amount: Amount::IfAtLeast { test, at_least: 1, then: 0, otherwise: 1 },
        } => **test == Amount::CitysBlessing && *cost == Cost { tap: true, ..Cost::default() },
        _ => false,
    }
}

/// CR 602.2b. The ability has one tap cost either way. Its source
/// must stay available through the entire payment.
pub(crate) fn tap_alternative(cost: &Cost, other: &Cost) -> bool {
    let fixed = |price: &Cost| {
        price
            .mana
            .as_ref()
            .is_some_and(|m| !m.has_x() && !m.symbols.is_empty())
            && *price
                == Cost {
                    mana: price.mana.clone(),
                    tap: true,
                    ..Cost::default()
                }
    };
    cost != other && fixed(cost) && fixed(other)
}

pub(crate) fn tap_exert_cost(cost: &Cost) -> bool {
    *cost
        == Cost {
            mana: cost.mana.clone(),
            tap: true,
            exert_self: true,
            ..Cost::default()
        }
        && !cost
            .mana
            .as_ref()
            .is_some_and(|m| m.has_x() || m.has_phyrexian() || m.has_hybrid())
}

pub(crate) fn mana_haste_filter(s: &card_model::Selector) -> bool {
    *s == card_model::Selector {
        types: vec![CardType::Creature],
        subtypes: s.subtypes.clone(),
        ..Default::default()
    } && match s.subtypes.as_slice() {
        [] => true,
        [ty] => card_model::CREATURE_TYPES.contains(&ty.as_str()),
        _ => false,
    }
}

pub(super) fn check_waterbend(cost: &Cost, p: &mut dyn FnMut(String)) {
    if *cost
        != (Cost {
            mana: cost.mana.clone(),
            waterbend: true,
            ..Cost::default()
        })
        || !cost
            .mana
            .as_ref()
            .is_some_and(|m| matches!(m.symbols.as_slice(), [card_model::ManaSymbol::Generic(1..)]))
    {
        p("waterbend requires a standalone fixed generic payment".into());
    }
}

pub(super) fn check_activation_cost(cost: &Cost, battlefield: bool, p: &mut dyn FnMut(String)) {
    if cost.exert_self {
        if !battlefield || !tap_exert_cost(cost) {
            p(
                "exert the source only with a tap and optional fixed mana on the battlefield"
                    .into(),
            );
        }
    } else if cost.pays_energy_x() {
        // D-952. A chosen sacrifice and a source return are distinct
        // payments. Both must survive mana production.
        let fixed = Cost {
            tap: cost.tap,
            mana: cost.mana.clone(),
            sacrifice: cost.sacrifice.clone(),
            sacrifice_self: cost.sacrifice_self,
            ..Default::default()
        };
        if !battlefield
            || *cost
                != (Cost {
                    choice_x: cost.choice_x.clone(),
                    return_this_permanent: cost.return_this_permanent,
                    ..fixed.clone()
                })
            || cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x)
            || (cost.sacrifice_self && (cost.return_this_permanent || cost.sacrifice.is_some()))
            || cost.sacrifice.as_ref().is_some_and(|s| s.count != 1)
        {
            p("variable energy needs fixed mana and at most one sacrifice distinct from a source return".into());
        }
        check_cost(&fixed, battlefield, p);
    } else if cost.tap && cost.waterbend && battlefield {
        // D-2029. All generic mana belongs to the waterbend
        // component. The source is already reserved for the tap.
        check_waterbend(
            &Cost {
                tap: false,
                ..cost.clone()
            },
            p,
        );
    } else if cost.positive_x && cost.waterbend {
        // CR 701.67b. All remaining generic mana belongs to this
        // payment only when the activation has no other cost.
        if !battlefield
            || *cost
                != (Cost {
                    mana: Some(card_model::ManaCost {
                        symbols: vec![card_model::ManaSymbol::X],
                    }),
                    waterbend: true,
                    positive_x: true,
                    ..Cost::default()
                })
        {
            p("waterbend X must be the whole cost of a battlefield activation".into());
        }
    } else if cost.positive_x {
        let expected = Cost {
            tap: cost.tap,
            mana: cost.mana.clone(),
            choice_x: cost.choice_x.clone(),
            remove_x_counters: cost.remove_x_counters,
            positive_x: true,
            ..Default::default()
        };
        if !battlefield
            || expected != *cost
            || cost.discards_mana_value_x()
            || !(cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x)
                || cost.remove_x_counters.is_some()
                || cost.choice_x.is_some())
        {
            p("positive X needs an X payment in a battlefield activation".into());
        }
        check_cost(
            &Cost {
                positive_x: false,
                ..expected
            },
            battlefield,
            p,
        );
    } else if let Some(untap) = cost.untap {
        let expected = Cost {
            tap: cost.tap,
            mana: cost.mana.clone(),
            untap: Some(untap),
            ..Default::default()
        };
        if !battlefield
            || untap.count() == 0
            || cost.tap && untap == card_model::UntapCost::Symbol
            || *cost != expected
            || cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x)
        {
            p("untapping requires a battlefield activation with at most fixed mana and a compatible tap".into());
        }
        check_cost(
            &Cost {
                untap: None,
                ..expected
            },
            battlefield,
            p,
        );
    } else if cost.distinct_sacrifice_names {
        let fixed = Cost {
            mana: cost.mana.clone(),
            tap: cost.tap,
            sacrifice: cost.sacrifice.clone(),
            ..Default::default()
        };
        if !battlefield
            || *cost
                != (Cost {
                    distinct_sacrifice_names: true,
                    ..fixed.clone()
                })
            || cost
                .sacrifice
                .as_ref()
                .is_none_or(|s| !(2..=3).contains(&s.count) || s.what.len() != 1)
            || cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x)
        {
            p("a different-names sacrifice requires a fixed battlefield activation with two or three payments".into());
        }
        check_cost(&fixed, battlefield, p);
    } else if let Some(other) = &cost.paired_sacrifice {
        let expected = Cost {
            tap: cost.tap,
            sacrifice: cost.sacrifice.clone(),
            paired_sacrifice: cost.paired_sacrifice.clone(),
            ..Default::default()
        };
        if *cost != expected
            || other.count != 1
            || cost.sacrifice.as_ref().is_none_or(|s| s.count != 1)
        {
            p(
                "a pair of sacrifices needs two single-permanent filters and only an optional tap"
                    .into(),
            );
        }
        for sacrifice in [cost.sacrifice.clone(), Some((**other).clone())] {
            check_cost(
                &Cost {
                    tap: cost.tap,
                    sacrifice,
                    ..Default::default()
                },
                battlefield,
                p,
            );
        }
    } else {
        check_cost(cost, battlefield, p);
    }
}

pub(super) fn check_cost(cost: &Cost, battlefield_activation: bool, p: &mut dyn FnMut(String)) {
    if cost.reveal_from_hand.is_some() {
        p("revealing a hand card requires a mandatory spell cost".into());
    }
    check_cost_parts(cost, battlefield_activation, p);
}

pub(super) fn check_cost_parts(
    cost: &Cost,
    battlefield_activation: bool,
    p: &mut dyn FnMut(String),
) {
    if cost.choose_permanent.is_some() {
        p("choosing a permanent requires a linked optional reveal cost".into());
    }
    if cost.opponent_gains_life > 0 {
        p("an opponent gaining life requires a spell's alternative cost".into());
    }
    if cost.process_linked_creature
        && (!battlefield_activation
            || *cost
                != (Cost {
                    process_linked_creature: true,
                    mana: cost.mana.clone(),
                    ..Cost::default()
                })
            || cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x))
    {
        p("moving a linked creature card to a graveyard needs a battlefield activation with fixed mana".into());
    }
    if let Some(count) = cost.blight
        && (count == 0
            || *cost
                != (Cost {
                    blight: Some(count),
                    mana: cost.mana.clone(),
                    tap: cost.tap,
                    life: cost.life,
                    ..Cost::default()
                })
            || cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x))
    {
        p("blight requires a fixed amount with at most mana, tapping and life".into());
    }
    if cost.forage
        && (*cost
            != (Cost {
                forage: true,
                mana: cost.mana.clone(),
                ..Cost::default()
            })
            || cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x))
    {
        p("forage requires a standalone or fixed mana payment".into());
    }
    if cost.positive_x {
        p("positive X requires an activation cost or variable kicker".into());
    }
    if cost.bottom_this_permanent
        && (!battlefield_activation
            || *cost
                != (Cost {
                    bottom_this_permanent: true,
                    tap: cost.tap,
                    mana: cost.mana.clone(),
                    ..Cost::default()
                }))
    {
        p("putting the source in a library requires a battlefield activation with only mana and tap costs".into());
    }
    if cost.return_this_permanent
        && (!battlefield_activation
            || *cost
                != (Cost {
                    return_this_permanent: true,
                    tap: cost.tap,
                    mana: cost.mana.clone(),
                    ..Cost::default()
                }))
    {
        p(
            "returning the source needs a battlefield activation with only mana and tap costs"
                .into(),
        );
    }
    if cost.distinct_sacrifice_names {
        p("sacrificing permanents with different names needs a nonmana activation".into());
    }
    if cost.paired_sacrifice.is_some() {
        p("separate sacrifice requirements need a nonmana activation".into());
    }
    if cost.untap.is_some() {
        p("untapping requires a nonmana activation".into());
    }
    if cost.waterbend {
        if !battlefield_activation {
            p("waterbend requires an activation or payment on resolution".into());
        }
        check_waterbend(cost, p);
        return;
    }
    if cost.discards_mana_value_x() {
        let fixed = Cost {
            mana: cost.mana.clone(),
            choice_x: cost.choice_x.clone(),
            ..Default::default()
        };
        if !battlefield_activation
            || *cost != fixed
            || cost
                .mana
                .as_ref()
                .is_some_and(|m| m.symbols != [card_model::ManaSymbol::X])
        {
            p("a mana value discard needs a battlefield activation with at most one X mana payment".into());
        }
        return;
    }
    if cost.choice_x.is_some() {
        let fixed = Cost {
            tap: cost.tap,
            mana: cost.mana.clone(),
            choice_x: cost.choice_x.clone(),
            ..Default::default()
        };
        if !battlefield_activation
            || *cost != fixed
            || cost.mana.as_ref().is_some_and(|m| m.has_x())
        {
            p("choosing X objects requires a battlefield activation with only fixed mana and an optional tap".into());
        }
        let mut one = fixed;
        one.set_choice_count(1);
        one.choice_x = None;
        check_cost(&one, true, p);
        return;
    }
    if cost.mill > 0
        && (!battlefield_activation
            || *cost
                != (Cost {
                    tap: true,
                    mill: cost.mill,
                    ..Default::default()
                }))
    {
        p("milling as a cost needs a plain battlefield tap activation".into());
    }
    if cost.discard_hand
        && (!battlefield_activation
            || cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x)
            || *cost
                != (Cost {
                    tap: true,
                    mana: cost.mana.clone(),
                    discard_hand: true,
                    ..Cost::default()
                }))
    {
        p("a nonmana activation discarding your hand needs a tap and optional fixed mana".into());
    }
    if cost.exert_self {
        p("exerting the source requires a battlefield activation".into());
    }
    if cost.spend_x_color.is_some()
        && (!battlefield_activation
            || !cost
                .mana
                .as_ref()
                .is_some_and(|m| matches!(m.symbols.as_slice(), [card_model::ManaSymbol::X]))
            || *cost
                != (Cost {
                    mana: cost.mana.clone(),
                    tap: cost.tap,
                    spend_x_color: cost.spend_x_color,
                    ..Default::default()
                }))
    {
        p(
            "spending one color on X requires an activation with a single X and optional tap"
                .into(),
        );
    }
    if cost.spend_chosen
        && (!battlefield_activation
            || !cost.mana.as_ref().is_some_and(|m| {
                matches!(m.symbols.as_slice(), [card_model::ManaSymbol::Generic(1..)])
            })
            || *cost
                != (Cost {
                    mana: cost.mana.clone(),
                    tap: cost.tap,
                    spend_chosen: true,
                    ..Default::default()
                }))
    {
        p(
            "chosen-color spending requires an activation with a generic price and optional tap"
                .into(),
        );
    }
    if let Some(pay) = &cost.remove_any {
        let supported = Cost {
            mana: cost.mana.clone(),
            tap: cost.tap,
            sacrifice_self: cost.sacrifice_self,
            remove_any: cost.remove_any.clone(),
            ..Default::default()
        };
        if pay.count == 0
            || *cost != supported
            || pay.permanents.as_ref().is_some_and(|filters| {
                filters.is_empty() || !filters.iter().all(card_model::Selector::exile_cost_filter)
            })
        {
            p(
                "removing counters needs a positive total and an independent permanent filter"
                    .into(),
            );
        }
    }
    if let Some(price) = cost.life_by
        && (!battlefield_activation
            || cost.life != 0
            || cost.life_x
            || cost.mana.as_ref().is_some_and(|m| m.has_x())
            || matches!(price, card_model::LifePrice::PerCounter { each: 0, .. }))
    {
        p(
            "a calculated life cost requires a battlefield activation and one fixed calculation"
                .into(),
        );
    }
    // CR 601.2g–h: a permanent sacrificed for mana is gone; the engine keeps enough for one
    // choice of permanents, not for two (D-072).
    if cost.discard_random
        && (cost
            .discard
            .as_ref()
            .is_none_or(|c| c.what != [card_model::Selector::default()])
            || cost.return_to_hand.is_some())
    {
        p("a random discard requires a whole-hand pool with no simultaneous returns".into());
    }
    if cost.discard.is_some() && cost.exile_from_hand.is_some() {
        p("a cost that both discards and exiles from the hand".into());
    }
    if cost.exiles_or_returns_source()
        && !(battlefield_activation && exile_source_and_others(cost))
        && (cost.sacrifice_self
            || cost.sacrifice.is_some()
            || cost.return_to_hand.is_some()
            || cost.exile_permanents.is_some())
    {
        p("a cost exiling its source and moving another permanent might spend it twice".into());
    }
    if cost.exile_permanents.is_some()
        && (cost.sacrifice.is_some() || cost.return_to_hand.is_some() || cost.tap_others.is_some())
    {
        p("a cost exiling chosen permanents alongside another battlefield choice".into());
    }
    if cost.sacrifice.is_some() && cost.return_to_hand.is_some() {
        p("a cost that both sacrifices and returns permanents".into());
    }
    // The payment planner keeps enough permanents for one chosen kind of use (D-087).
    if cost.tap_others.is_some() && (cost.sacrifice.is_some() || cost.return_to_hand.is_some()) {
        p("a cost that both taps and sacrifices or returns chosen permanents".into());
    }
    if cost.tap_others.as_ref().is_some_and(|t| t.count == 0) {
        p("a cost to tap nothing".into());
    }
    if let Some(n) = cost.saddle
        && (!battlefield_activation
            || n == 0
            || *cost
                != (Cost {
                    saddle: Some(n),
                    ..Cost::default()
                }))
    {
        p("saddle with anything else in the cost or off the battlefield".into());
    }
    // CR 702.122a: crew is a cost of its own (and no mana: the planner doesn't see it).
    if let Some(n) = cost.crew {
        let alone = Cost {
            crew: Some(n),
            ..Cost::default()
        };
        if *cost != alone || n == 0 {
            p("crew with anything else in the cost".into());
        }
    }
    for (kind, n) in [cost.remove_counters, cost.add_counters]
        .into_iter()
        .flatten()
    {
        // (A loyalty ability's "[0]" puts zero loyalty counters on it, CR 606.4.)
        if n == 0 && cost.add_counters != Some((card_model::CounterKind::LOYALTY, 0)) {
            p(format!("a cost of zero {kind:?} counters"));
        }
    }
    let grave_choice = match &cost.exile_from_graveyard {
        Some(GraveyardExile::Historic(n)) => {
            if !battlefield_activation
                || *n == 0
                || cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x)
                || *cost
                    != (Cost {
                        mana: cost.mana.clone(),
                        exile_from_graveyard: Some(GraveyardExile::Historic(*n)),
                        ..Cost::default()
                    })
            {
                p("historic exile requires a positive mana value threshold and at most a fixed mana payment".into());
            }
            None
        }
        Some(GraveyardExile::Evidence(n)) => {
            if *n == 0
                || *cost
                    != (Cost {
                        mana: cost.mana.clone(),
                        ..Cost::collect_evidence(*n)
                    })
            {
                p("collect evidence requires a single positive threshold".into());
            }
            None
        }
        Some(GraveyardExile::Cards(ch)) => Some(ch),
        Some(GraveyardExile::CraftAtLeast(ch)) => {
            if !battlefield_activation
                || !cost.exile_this_permanent
                || card_model::describe::craft_minimum_keyword(ch).is_none()
            {
                p("craft with a minimum requires a supported payment and the source".into());
            }
            None
        }
        Some(GraveyardExile::Craft(ch)) => {
            if !battlefield_activation || !cost.exile_this_permanent {
                p("craft requires exiling the source of a battlefield activation".into());
            }
            Some(ch)
        }
        Some(GraveyardExile::X(what)) => {
            if what.is_empty() || !what.iter().all(card_model::Selector::exile_cost_filter) {
                p("exiling X cards needs a card filter".into());
            }
            None
        }
        Some(GraveyardExile::DyingSource) => {
            let alone = Cost {
                exile_from_graveyard: Some(GraveyardExile::DyingSource),
                ..Cost::default()
            };
            if *cost != alone {
                p("exiling the card that died alongside another payment".into());
            }
            None
        }
        Some(GraveyardExile::All) => {
            if cost.exile_self {
                p("exiling this card and the whole graveyard as one cost".into());
            }
            None
        }
        None => None,
    };
    let fixed_graveyard = matches!(cost.exile_from_graveyard, Some(GraveyardExile::Cards(_)));
    for (choice, allow_supertype) in [
        (cost.exile_from_hand.as_ref(), false),
        (cost.reveal_from_hand.as_deref(), false),
        (grave_choice, fixed_graveyard),
    ] {
        if let Some(e) = choice
            && !e
                .what
                .iter()
                .all(|s| s.exile_cost_filter() || allow_supertype && s.sole_supertype().is_some())
        {
            p("unsupported card filter for a hand or graveyard payment".into());
        }
    }
    for (what, choice) in [
        ("sacrifice", cost.sacrifice.as_ref()),
        ("discard", cost.discard.as_ref()),
        ("exile", cost.exile_from_hand.as_ref()),
        ("reveal", cost.reveal_from_hand.as_deref()),
        ("exile", grave_choice),
        ("exile", cost.exile_permanents.as_ref()),
        ("return", cost.return_to_hand.as_ref()),
    ] {
        if let Some(ch) = choice {
            if ch.count == 0 {
                p(format!("a cost to {what} nothing"));
            }
            if ch.what.is_empty() {
                p(format!("a cost to {what} needs at least one selector"));
            }
        }
    }
    // Cards in a hand are matched by card type and subtype only.
    if let Some(d) = &cost.discard {
        for s in &d.what {
            let asked = card_model::Selector {
                types: s.types.clone(),
                not_types: s.not_types.clone(),
                subtypes: s.subtypes.clone(),
                not_subtypes: s.not_subtypes.clone(),
                ..Default::default()
            };
            if asked != *s {
                p("a discard cost can only ask for card types and subtypes".into());
            }
        }
    }
}
