//! Quantities, bound results and selectors in an instruction.

use super::{Amount, CardType, Effect, EffectCheck, PlayerRef, TargetFilter, Who, selector};

fn check_amount(
    a: &Amount,
    has_x: bool,
    bound: Option<card_model::Outcome>,
    p: &mut dyn FnMut(String),
) {
    match a {
        Amount::PlayersWithMore { kind, margin }
            if *margin == 0
                || matches!(
                    kind,
                    CardType::Sorcery | CardType::Instant | CardType::Kindred
                ) =>
        {
            p("comparing players needs a permanent type and a positive difference".into());
        }
        Amount::Outcome(result)
            if Some(*result) != bound
                && !matches!(
                    (bound, result),
                    (
                        Some(card_model::Outcome::ChosenRoll),
                        card_model::Outcome::OtherRoll
                    ) | (
                        Some(card_model::Outcome::OddDice),
                        card_model::Outcome::EvenDice | card_model::Outcome::MaximumDice
                    )
                ) =>
        {
            p("an outcome is used outside the branch that supplied it".into());
        }
        Amount::X | Amount::IfBargained { times_x: true, .. } if !has_x => {
            p("Amount::X used but nothing defines X (no {X} in the cost, no SetX)".into());
        }
        Amount::Count(s)
        | Amount::TotalPower(s)
        | Amount::Among { of: s, .. }
        | Amount::MostControlled { of: s, .. }
        | Amount::FewestControlled { of: s, .. }
        | Amount::BattlefieldAndGraveyards(s)
        | Amount::Greatest { of: s, .. } => selector(s, p),
        Amount::CreaturesRelativeToTrigger { of, share_type } => {
            if (!*share_type && !of.other)
                || *of
                    != (card_model::Selector {
                        types: vec![card_model::CardType::Creature],
                        controller: of.controller,
                        attacking: of.attacking,
                        other: of.other,
                        ..Default::default()
                    })
            {
                p("unsupported creature comparison with a triggering permanent".into());
            }
        }
        Amount::TriggeringMatches { matches, .. } => matches.iter().for_each(|s| selector(s, p)),
        Amount::CountPair { zones, filters } | Amount::ExtremeCountPair { zones, filters, .. } => {
            if zones.iter().any(|z| {
                !matches!(
                    z,
                    card_model::CardZone::Battlefield | card_model::CardZone::Graveyard
                )
            }) && a.owned_graveyard_exile_filters().is_none()
            {
                p("paired counts require battlefield or graveyard filters, or owned graveyard and exile cards with a type or name".into());
            }
            filters.iter().for_each(|s| selector(s, p));
        }
        Amount::CardsIn { cards, .. } => cards.iter().for_each(|s| selector(s, p)),
        Amount::EnteredThisTurn { what, .. } => what.iter().for_each(|s| {
            if s.entered.is_some() && a != &Amount::graveyard_from_hand_or_library() {
                p("a turn entry count only accepts disjoint hand and library origins".into());
            }
            selector(s, p)
        }),
        Amount::Calc(base, _) | Amount::AtCast(base) | Amount::ForTargetedPlayer(base) => {
            check_amount(base, has_x, bound, p)
        }
        Amount::IfAtLeast { test, .. } | Amount::IfCastFrom { then: test, .. } => {
            check_amount(test, has_x, bound, p)
        }
        Amount::Devotion(colors) if colors.is_empty() => {
            p("devotion to no color".into());
        }
        _ => {}
    }
}

impl EffectCheck<'_> {
    pub(super) fn selectors(&self, p: &mut dyn FnMut(String)) {
        let Self {
            e,
            mode,
            has_x,
            bound,
        } = *self;
        // D-190. Only the filter of the resolving instruction may ask
        // for a computed mana value. A count inside that instruction or
        // a separate card filter on a play permission does not inherit it.
        let wrapper = matches!(
            e,
            Effect::Seq(_)
                | Effect::Together(_)
                | Effect::EachTarget(_)
                | Effect::ReturnOneDealer(_)
                | Effect::PayTargetEnergy(_)
                | Effect::May(_)
                | Effect::PlayerMay { .. }
                | Effect::Note(_)
                | Effect::GrantCreatedTokens { .. }
                | Effect::If { .. }
                | Effect::Clash { .. }
                | Effect::IfElse { .. }
                | Effect::RollDice(_)
                | Effect::FlipCoin { .. }
                | Effect::FlipUntilStop(_)
                | Effect::ChooseCoinCount { .. }
                | Effect::ChooseOne { .. }
                | Effect::IfDone { .. }
                | Effect::SurveilForResult { .. }
                | Effect::RemoveForResult { .. }
                | Effect::RemoveAllButForResult { .. }
                | Effect::RemoveAmongForResult { .. }
                | Effect::RemoveChosenForResult { .. }
                | Effect::Pay { .. }
                | Effect::CantBeRegenerated(_)
        );
        if !wrapper {
            let mut counted = 0;
            let mut copy = e.clone();
            copy.selectors_mut(&mut |s| counted += usize::from(s.resolving_mana_value().is_some()));
            if counted > 0 {
                use card_model::{ManaValueTest, SacrificeMeasure};
                let filters: &[card_model::Selector] = match e {
                    Effect::ChooseCards { cards, .. }
                    | Effect::Dig { cards, .. }
                    | Effect::Discard { cards, .. }
                    | Effect::DiscardHand { cards, .. }
                    | Effect::MoveAll { cards, .. } => cards,
                    Effect::DigUntil { until, .. } => until,
                    Effect::ApplyAll {
                        affected: filter, ..
                    } if filter.mana_value_at_most.as_deref() == Some(&Amount::X) => {
                        core::slice::from_ref(filter)
                    }
                    Effect::DestroyAll(filter) | Effect::DestroyByCombatHistory(filter) => {
                        core::slice::from_ref(filter)
                    }
                    Effect::PlayNow {
                        spells,
                        cast_only: true,
                        free: true,
                        ..
                    } => spells,
                    _ => &[],
                };
                for s in filters {
                    let Some(a) = s.resolving_mana_value() else {
                        continue;
                    };
                    counted = counted.saturating_sub(1);
                    if s.mana_value_test.is_some() && s.mana_value_at_most.is_some()
                        || s.mana_value_min.is_some()
                        || s.mana_value_max.is_some()
                    {
                        p("multiple bounds with a variable mana value".into());
                    }
                    // For a strict upper bound a negative power and zero
                    // both exclude every card. Other comparisons differ.
                    // D-1580, D-2296. These private hand choices
                    // compare the original signed power.
                    let last_power = matches!(
                        e,
                        Effect::ChooseCards {
                            who: PlayerRef::You,
                            from: card_model::CardZone::Hand,
                            count: Amount::Fixed(1),
                            by: card_model::Picker::Owner,
                            to, ..
                        } if matches!((to, s.mana_value_at_most.as_deref()),
                            (card_model::CardDest::Battlefield { .. }, Some(Amount::TriggeringPower))
                            | (card_model::CardDest::BattlefieldAttacking { fixed_defender: false },
                               Some(Amount::SourcePower)))
                    );
                    // CR 608.2h. The bound is evaluated from the sole mixed
                    // target's snapshot before proposing any spell face.
                    let returned_value = matches!(
                        e,
                        Effect::PlayNow {
                            from: card_model::PlaySource::Zone {
                                zone: card_model::CardZone::Hand,
                                ..
                            },
                            cast_only: true,
                            free: true,
                            optional: true,
                            count: Some(1),
                            ..
                        }
                    ) && matches!(
                        a,
                        Amount::OfTarget {
                            slot: 0,
                            what: card_model::Measure::ManaValue
                        }
                    ) && matches!(
                        mode.targets.as_slice(),
                        [TargetFilter::SpellOrPermanent { .. }]
                    ) && mode.groups.is_empty();
                    // D-1862. In a library search the recorded cards have
                    // a mana value before the search starts. CR 608.2h
                    // uses the prior characteristics of a sacrificed card.
                    let recorded_search = matches!(
                        e,
                        Effect::ChooseCards {
                            from: card_model::CardZone::Library,
                            count: Amount::Fixed(1),
                            ..
                        }
                    ) && matches!(s.mana_value_test.as_deref(),
                    Some(ManaValueTest::Exactly(Amount::Calc(value, card_model::Calc::Plus(_))))
                    if matches!(value.as_ref(), Amount::NotedTotal(card_model::Measure::ManaValue)));
                    // D-2183. The enclosing cast trigger supplies the
                    // spell's mana value, including an announced X.
                    let cast_search = matches!(
                        e,
                        Effect::ChooseCards {
                            who: card_model::PlayerRef::You,
                            from: card_model::CardZone::Library,
                            to: card_model::CardDest::Battlefield { .. },
                            count: Amount::Fixed(1),
                            ..
                        }
                    ) && matches!(
                        s.mana_value_test.as_deref(),
                        Some(ManaValueTest::LessThan(Amount::TriggeringSpellManaValue))
                    );
                    let supported = last_power
                        || matches!(a, Amount::CastSnowMana) && e.snow_return_bounds() > 0
                        || crate::validation::links::attacker_power_dig(e)
                        || cast_search
                        || recorded_search
                        || returned_value
                        || matches!(
                            a,
                            Amount::X
                                | Amount::CountersOnThis(_)
                                | Amount::TriggeringAmount
                                | Amount::EnteringManaValue
                                | Amount::PaidSacrifice(SacrificeMeasure::ManaValue)
                        )
                        || matches!(a, Amount::Calc(base, card_model::Calc::Plus(_))
                    if matches!(**base, Amount::PaidSacrifice(SacrificeMeasure::ManaValue)))
                        || matches!(
                            s.mana_value_test.as_deref(),
                            Some(ManaValueTest::LessThan(Amount::SourcePower))
                        )
                        || a.stands_alone();
                    if !supported {
                        p("unsupported quantity in a variable mana value".into());
                    }
                    check_amount(a, has_x, bound, p);
                }
                if counted > 0 {
                    p("a mana value counted outside a resolving filter".into());
                }
            }
        }
    }

    pub(super) fn amount(&self, a: &Amount, p: &mut dyn FnMut(String)) {
        let Self {
            e,
            mode,
            has_x,
            bound,
        } = *self;
        if matches!(a, Amount::TargetManaTotal) && !mode.damage_before_graveyard_return() {
            p("target mana value requires the graveyard group before a controlled return".into());
        }
        if matches!(a, Amount::GreatestPowerExiled)
            && !matches!(&mode.effect,Effect::Seq(steps)
                if matches!(steps.as_slice(), [Effect::Note(first),second] if second==e
                    && matches!(first.as_ref(), Effect::ExileGraveyard{who:PlayerRef::Each|PlayerRef::EachOpponent})
                    && matches!(second,Effect::CreateToken{who:PlayerRef::You,count:Amount::GreatestPowerExiled,..})))
        {
            p(
                "the greatest exiled power needs a preceding graveyard exile and token creation"
                    .into(),
            );
        }
        if matches!(
            a,
            Amount::TargetPlayerDamage
                | Amount::TargetPlayerLifeLost
                | Amount::TargetPlayerDiscards
        ) && (!mode.groups.is_empty()
            || !matches!(
                mode.targets.as_slice(),
                [TargetFilter::Player | TargetFilter::Opponent]
            )
            || !matches!(
                e,
                Effect::LoseLife {
                    who: PlayerRef::Target(0),
                    ..
                } | Effect::Draw {
                    who: PlayerRef::You,
                    amount: Amount::TargetPlayerDamage | Amount::TargetPlayerDiscards
                }
            ))
        {
            p("a turn total requires one player target for a draw or life loss".into());
        }
        if let Amount::ForTargetedPlayer(base) = a
            && !(has_x && matches!(e, Effect::SetX(_)) && mode.tokens_then_shrink_parts().is_some())
        {
            let creatures = || card_model::Selector {
                controller: Who::You,
                types: vec![CardType::Creature],
                ..Default::default()
            };
            let valid = match e {
                Effect::SetX(_) => base.is_target_player_count(),
                Effect::GainLife {
                    who: PlayerRef::Target(0),
                    ..
                } => {
                    matches!(base.as_ref(),Amount::Greatest {of,what:card_model::Measure::Power} if *of==creatures())
                }
                Effect::CreateToken {
                    who: PlayerRef::You,
                    ..
                } => {
                    mode.targets == [TargetFilter::Player]
                        && mode.effect == *e
                        && matches!(base.as_ref(),Amount::Among{of,what:card_model::Aggregate::Counters(None)} if *of==creatures())
                }
                _ => false,
            };
            if !valid
                || !mode.groups.is_empty()
                || !matches!(
                    mode.targets.as_slice(),
                    [TargetFilter::Player | TargetFilter::Opponent]
                )
            {
                p("target count requires a single player and a restricted public zone".into());
            }
        }
        if matches!(a, Amount::TappedByHostController(_))
            && !matches!(
                e,
                Effect::Draw {
                    who: PlayerRef::You,
                    ..
                }
            )
        {
            p("the enchanted creature's controller supplies a count for your draw".into());
        }
        if matches!(a, Amount::ControlledByTargets(_)) {
            let group = mode.variable_targets() == Some(card_model::VariableTargets::AnyNumber);
            let valid = match e {
                Effect::CreateToken {
                    who: PlayerRef::You,
                    ..
                } => {
                    (group && mode.targets == [TargetFilter::Opponent])
                        || (mode.groups.is_empty() && mode.targets == [TargetFilter::Player])
                }
                Effect::Investigate {
                    who: PlayerRef::You,
                    ..
                } => group && mode.targets == [TargetFilter::Player] && mode.effect == *e,
                _ => false,
            };
            if !valid {
                p("the count needs a matching player target or group".into());
            }
        }
        check_amount(a, has_x, bound, p)
    }
}
