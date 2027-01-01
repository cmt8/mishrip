//! Modes, target groups, costs determined by modes, and the origin of each instruction.

use super::effects::check_effect;
use super::links::{entry_target_groups, mixed_entry, player_graveyard_shuffle, returns_source};
use card_model::{
    AbilityDef, Amount, Body, CardDef, CardType, Effect, Mode, TargetFilter, Trigger, Who,
};

/// CR 608.2b. A pair's relationship must have the same
/// meaning for both filters and the instruction that uses it.
fn valid_target_pair(mode: &Mode, relation: card_model::TargetRelation, spell: bool) -> bool {
    use card_model::{ObjRef::Target, TargetRelation};
    let [first, second] = mode.targets.as_slice() else {
        return false;
    };
    match (first, relation) {
        (
            TargetFilter::Creature | TargetFilter::Permanent(_),
            TargetRelation::ControllersGraveyard,
        ) => {
            matches!(
                second,
                TargetFilter::CardInGraveyard {
                    whose: Who::Any,
                    ..
                }
            ) && mode.effect == Effect::SacrificeAndReturn
        }
        (TargetFilter::Creature | TargetFilter::Permanent(_), _) => first == second,
        (
            TargetFilter::CardInGraveyard {
                cards,
                whose: Who::You,
            },
            TargetRelation::SharedCreatureType,
        ) => {
            spell
                && first == second
                && cards
                    == &card_model::Selector {
                        types: vec![CardType::Creature],
                        ..Default::default()
                    }
                && matches!(&mode.effect, Effect::Together(moves)
                    if matches!(moves.as_slice(), [Effect::ReturnToHand { what: Target(0) }, Effect::ReturnToHand { what: Target(1) }]))
        }
        _ => false,
    }
}

pub(super) enum BodySource {
    GraveyardCast,
    Spell,
    Entry,
    Trigger,
    Other,
}

/// CR 400.7h, 603.7e. Both grants must be created by the same
/// activation, remember the same target and last for this turn.
pub(super) fn valid_graveyard_cast_links(
    c: &CardDef,
    a: &AbilityDef,
    index: usize,
    granted: bool,
    delayed: &[usize],
) -> bool {
    use card_model::{PlayerRule, ZoneSpell};
    let permission = match a {
        AbilityDef::PlayerRule {
            rule: PlayerRule::ZoneSpell(ZoneSpell::RememberedGraveyardCard),
            ..
        } => true,
        AbilityDef::Triggered { when, .. }
            if when.events().contains(&&Trigger::CastRememberedCard) =>
        {
            false
        }
        _ => return true,
    };
    granted
        && c.abilities.iter().any(|parent| {
            let AbilityDef::Activated {
                body: Body::Effect(mode),
                ..
            } = parent
            else {
                return false;
            };
            let Effect::Seq(parts) = &mode.effect else {
                return false;
            };
            let [
                Effect::Lasting { abilities, .. },
                Effect::DelayedTrigger { ability: watch, .. },
            ] = parts.as_slice()
            else {
                return false;
            };
            let [play] = abilities.as_slice() else {
                return false;
            };
            index == usize::from(if permission { *play } else { *watch })
                && *mode == Mode::graveyard_cast_with_activations(*play, *watch)
                && matches!(
                    c.granted.get(usize::from(*play)),
                    Some(AbilityDef::PlayerRule {
                        rule: PlayerRule::ZoneSpell(ZoneSpell::RememberedGraveyardCard),
                        who: Who::You,
                        only_if: None,
                    })
                )
                && c.granted.get(usize::from(*watch)) == Some(&AbilityDef::graveyard_cast_watch())
                && delayed
                    .iter()
                    .filter(|&&id| id == usize::from(*watch))
                    .count()
                    == 1
        })
}

/// CR 611.2c. Resolved activation IDs are instance data and are
/// never valid as part of an authored static or one-shot ability.
pub(super) fn authored_parts(
    parts: &[card_model::ContinuousEffect],
    affected: Option<&card_model::Affected>,
    p: &mut dyn FnMut(String),
) {
    // D-2527. The recipient must be the permanent actually crafted.
    if parts.iter().any(|part| {
        matches!(
            part,
            card_model::ContinuousEffect::GainCraftActivated
                | card_model::ContinuousEffect::SetCraftPower
                | card_model::ContinuousEffect::GainCraftKeywords(_)
        )
    }) && !matches!(affected, Some(card_model::Affected::This))
    {
        p("gaining craft abilities requires a static of the crafted permanent itself".into());
    }
    if parts
        .iter()
        .any(|part| matches!(part, card_model::ContinuousEffect::FixedActivations(_)))
    {
        p("a snapshot of activated abilities can only be created during resolution".into());
    }
}

/// D-2199. These limits are facts of one particular triggering event.
/// The same amounts on a resolving instruction have separate checks.
pub(super) fn graveyard_event_limits(ability: &AbilityDef) -> bool {
    let body = match ability {
        AbilityDef::Spell(body)
        | AbilityDef::KickedSpell(body)
        | AbilityDef::Gift { promised: body, .. }
        | AbilityDef::Activated { body, .. }
        | AbilityDef::Triggered { body, .. } => body,
        _ => return true,
    };
    for mode in body.modes() {
        for target in &mode.targets {
            let TargetFilter::CardInGraveyard { cards, whose } = target else {
                continue;
            };
            let supplied = match cards.mana_value_at_most.as_deref() {
                Some(Amount::TriggeringAmount) => matches!(
                    ability,
                    AbilityDef::Triggered {
                        when: Trigger::Damage {
                            by: Some(card_model::ObjFilter::This),
                            to: card_model::DamageTo::Player(_),
                            combat: Some(true),
                            per: card_model::DamagePer::Each,
                        },
                        ..
                    }
                ),
                Some(Amount::CastTotalManaSpent) => matches!(
                    ability,
                    AbilityDef::Triggered {
                        when: Trigger::Enters(card_model::ObjFilter::This),
                        ..
                    }
                ),
                _ => continue,
            };
            if !supplied
                || *whose != Who::You
                || mode.targets.len() != 1
                || !mode.groups.is_empty()
                || cards.mana_value_test.is_some()
                || cards.mana_value_min.is_some()
                || cards.mana_value_max.is_some()
                || !cards.one_of.is_empty()
            {
                return false;
            }
        }
    }
    true
}

pub(super) fn check_body(body: &Body, has_x: bool, source: BodySource, p: &mut dyn FnMut(String)) {
    let spell = matches!(source, BodySource::Spell);
    if let Body::RandomMode(modes) = body
        && (!matches!(source, BodySource::Trigger | BodySource::Entry)
            || !(2..=usize::from(u8::MAX)).contains(&modes.len()))
    {
        p("random modes require a trigger with at least two choices".into());
    }
    if let Body::DistinctOpponentModes(modes) = body
        && (!matches!(source, BodySource::Trigger | BodySource::Entry)
            || !(2..=usize::from(u8::MAX)).contains(&modes.len())
            || modes
                .iter()
                .any(|m| m.targets != [TargetFilter::Opponent] || !m.groups.is_empty()))
    {
        p("distinct opponents require triggered modes with one opponent target each".into());
    }
    if let Body::OptionalPlayerPair(modes) = body
        && (!matches!(source, BodySource::Trigger | BodySource::Entry)
            || !(2..=usize::from(u8::MAX)).contains(&modes.len())
            || modes
                .iter()
                .any(|m| m.targets != [TargetFilter::Player] || !m.groups.is_empty()))
    {
        p(
            "choosing two different players requires triggered modes with one player target each"
                .into(),
        );
    }
    if let Body::Simultaneous(pair) = body
        && (!matches!(source, BodySource::Trigger | BodySource::Entry)
            || pair.iter().any(|m| {
                let placement = |e: &Effect| {
                    matches!(
                        e,
                        Effect::PutCounters {
                            what: card_model::ObjRef::Target(0),
                            count: Amount::Fixed(1..),
                            ..
                        }
                    )
                };
                let any = m.variable_targets() == Some(card_model::VariableTargets::AnyNumber)
                    && matches!(&m.effect,Effect::EachTarget(e) if placement(e));
                let one = matches!(
                    m.groups.as_slice(),
                    [card_model::TargetGroup {
                        first: 0,
                        count: 1,
                        min: 0,
                        one_graveyard: false,
                        division: None,
                        pair: None,
                        variable: None,
                    }]
                ) && placement(&m.effect);
                !matches!(
                    m.targets.as_slice(),
                    [TargetFilter::Creature | TargetFilter::Permanent(_)]
                ) || !(any || one)
            }))
    {
        p("simultaneous target groups require two triggered placements of fixed counters".into());
    }
    if !spell && matches!(body, Body::Fused(_)) {
        p("fuse is specific to spell abilities".into());
    }
    if let Body::Modal {
        repeat,
        pawprints,
        min,
        max,
        modes,
        more,
        mode_costs,
        escalate,
        escalate_action,
        restriction,
    } = body
    {
        if restriction.is_some() && (*min != 1 || *max != 1 || more.is_some()) {
            p("a mode history requires a choice of one mode".into());
        }
        // CR 700.2d,i. At most 126 fixed combinations or 252
        // combinations of zero through five choices with a budget.
        let fixed = pawprints.is_empty();
        if !fixed
            && (!repeat
                || *min != 0
                || !(1..=5).contains(max)
                || pawprints.len() != modes.len()
                || pawprints.iter().any(|&n| n == 0 || n > *max))
        {
            p(
                "pawprint modes need one positive weight per mode and a budget of one to five"
                    .into(),
            );
        }
        if *repeat
            && (!spell
                || (fixed && (min != max || !(2..=5).contains(min)))
                || modes.len() > 5
                || body.priced_modes()
                || more.is_some()
                || restriction.is_some())
        {
            p(
                "repeatable modes require a fixed selection count or pawprint budget on a plain modal spell"
                    .into(),
            );
        }
        let escalating = escalate.is_some() || escalate_action.is_some();
        if body.priced_modes()
            && (!spell
                || (escalate.is_some() && escalate_action.is_some())
                || *min != 1
                || (*max as usize != modes.len() && (*max != 1 || escalating))
                || modes.len() > 5
                || mode_costs.len() != if escalating { 0 } else { modes.len() }
                || more.is_some()
                || restriction.is_some()
                || mode_costs.iter().chain(escalate).any(|c| {
                    c.symbols.is_empty() || c.has_x() || c.has_hybrid() || c.has_phyrexian()
                }))
        {
            p(
                "priced modes require two to five modes on a spell with a supported additional cost"
                    .into(),
            );
        }
        if more
            .as_ref()
            .is_some_and(|m| m.max <= *max || m.max as usize > modes.len())
        {
            p(format!("bad mode count {more:?} instead of {max}"));
        }
        if modes.len() < 2 {
            p("a modal body needs at least two modes (CR 700.2)".into());
        }
        // D-278. “Up to” permits no modes. At least one mode
        // must remain selectable in principle.
        if *max == 0 || min > max || (!repeat && *max as usize > modes.len()) {
            p(format!(
                "bad mode count {min}..={max} for {} modes",
                modes.len()
            ));
        }
    }
    for (mi, mode) in body.modes().iter().enumerate() {
        if mode.type_word_destination().is_some() && (!spell || !matches!(body, Body::Effect(_))) {
            p("changing a creature type word needs a nonmodal spell".into());
        }
        if matches!(mode.effect, Effect::GainCastActivations)
            && !matches!(source, BodySource::GraveyardCast)
        {
            p("an activation snapshot requires a delayed cast trigger".into());
        }
        check_effect(&mode.effect, mode, has_x, None, &mut |m| {
            p(format!("mode {mi}: {m}"))
        });
        if mode
            .targets
            .iter()
            .any(|f| matches!(f, TargetFilter::CreaturePowerAtMostX { .. }))
            && (spell
                || !has_x
                || mode.targets.len() != 1
                || !mode.groups.is_empty()
                || !matches!(body, Body::Effect(_)))
        {
            p(format!(
                "mode {mi}: a power ceiling requires one mandatory activation target and X"
            ));
        }
        if matches!(&mode.effect, Effect::Pay{cost,..} if cost.exile_self)
            && !matches!(source, BodySource::Trigger)
        {
            p("exiling the source from its graveyard needs a trigger".into());
        }
        if mode
            .targets
            .iter()
            .any(|f| f.mana_value_x_offset().is_some())
            && (!has_x
                || matches!(source, BodySource::Entry | BodySource::Trigger)
                || mode.targets.len() != 1
                || !mode.groups.is_empty()
                || !matches!(body, Body::Effect(_)))
        {
            p(format!(
                "mode {mi}: exact mana value X needs one mandatory target and an announced X"
            ));
        }
        // D-1549. Two independent optional filters share the
        // announced X, with no other variable part of either target.
        let pair = spell
            && has_x
            && matches!(body, Body::Effect(_))
            && matches!(mode.effect, Effect::PlayNow {from:card_model::PlaySource::GraveyardPair{exile},..}
                if *mode==card_model::Mode::graveyard_pair(exile));
        let entry_groups = matches!(source, BodySource::Entry)
            && has_x
            && matches!(body, Body::Effect(_))
            && entry_target_groups(mode);
        if mode.targets.iter().any(TargetFilter::mana_ceiling_x)
            && !entry_groups
            && !pair
            && (matches!(source, BodySource::Other | BodySource::Trigger)
                || !has_x
                || mode.targets.len() != 1
                || !(mode.groups.is_empty()
                    || spell
                        && matches!(body, Body::Effect(_))
                        && matches!(mode.effect, Effect::ReturnAnimated { .. }))
                || body.priced_modes()
                || matches!(body, Body::Modal { repeat: true, .. }))
        {
            p(format!(
                "mode {mi}: a mana value ceiling needs one target filter and an announced X"
            ));
        }
        if mode
            .targets
            .contains(&TargetFilter::OtherCreatureOrGraveyardCreature)
            && !mixed_entry(mode)
        {
            p(format!(
                "mode {mi}: mixed creature targets require one linked entry exile"
            ));
        }
        if mode.targets.contains(&TargetFilter::PermanentOrSuspended)
            && !matches!(mode.effect, Effect::AdjustCounters { .. })
        {
            p(format!(
                "mode {mi}: a permanent or suspended card needs a counter adjustment"
            ));
        }
        if mode.targets.contains(&TargetFilter::TargetPlayersGraveyard)
            && !player_graveyard_shuffle(&mode.effect)
        {
            p(format!(
                "mode {mi}: a player's graveyard must match the player's shuffle instruction"
            ));
        }
        for f in &mode.targets {
            if let TargetFilter::NonlandOfCombatRecipient { at_least, .. } = f
                && (*at_least == 0 || !matches!(source, BodySource::Trigger | BodySource::Entry))
            {
                p(format!(
                    "mode {mi}: a combat source count needs a trigger and a positive threshold"
                ));
            }
            if matches!(
                f,
                TargetFilter::StackAlternatives {
                    activated: false,
                    triggered: false,
                    ..
                }
            ) {
                p(format!(
                    "mode {mi}: a mixed stack target needs at least one kind of ability"
                ));
            }
            if let TargetFilter::SpellOrPermanent { spell, permanent } = f
                && (!matches!(
                    **spell,
                    TargetFilter::Spell | TargetFilter::SpellMatching(_)
                ) || !matches!(
                    **permanent,
                    TargetFilter::Creature | TargetFilter::Permanent(_)
                ))
            {
                p(format!(
                    "mode {mi}: invalid spell or permanent alternatives"
                ));
            }
            if let TargetFilter::Targeting { base, targets } = f
                && (!matches!(**base, TargetFilter::Spell | TargetFilter::SpellMatching(_)
                    | TargetFilter::OnStack { abilities: true, single_target: false })
                    || targets.is_empty()
                    || targets.iter().any(|target| matches!(target,card_model::CastTarget::Permanent(s) if !s.simple_branch() || s.other)))
            {
                p(format!("mode {mi}: invalid stack targeting condition"));
            }
        }
        // CR 115.3: the slots of a target group.
        let n = mode.targets.len();
        for g in &mode.groups {
            let (first, end) = (g.first as usize, g.first as usize + g.count as usize);
            if let Some(bound) = g.variable
                && !entry_groups
            {
                use card_model::VariableTargets;
                // D-1227. The source's own exile and return consume no
                // targets. Only the first instruction uses the shared limit.
                let limited = match &mode.effect {
                    Effect::Seq(steps)
                        if matches!(bound, VariableTargets::UpToFixed(_))
                            && matches!(
                                steps.as_slice(),
                                [Effect::SetX(Amount::HandSize), Effect::EachTarget(_)]
                            ) =>
                    {
                        &steps[1]
                    }
                    Effect::Seq(steps)
                        if spell
                            && matches!(bound, VariableTargets::TotalPower(_))
                            && matches!(
                                steps.as_slice(),
                                [
                                    _,
                                    Effect::ThisSpellTo {
                                        to: card_model::CardDest::Exile,
                                        shuffle: false
                                    }
                                ]
                            ) =>
                    {
                        &steps[0]
                    }
                    Effect::Seq(steps)
                        if matches!(source, BodySource::Trigger | BodySource::Entry)
                            && matches!(
                                mode.targets.as_slice(),
                                [TargetFilter::CardInGraveyard { .. }]
                            )
                            && matches!(steps.as_slice(), [_, rest @ ..] if returns_source(rest)) =>
                    {
                        &steps[0]
                    }
                    effect => effect,
                };
                let division_ok = if bound == VariableTargets::UpToX && g.division.is_some() {
                    spell
                        && has_x
                        && matches!(body, Body::Effect(_))
                        && mode.effect == Effect::Divide { first: 0 }
                        && matches!(
                            g.division,
                            Some(card_model::Division {
                                kind: card_model::DivisionKind::Damage
                                    | card_model::DivisionKind::Counters(_),
                                total: 1,
                                double_at_x: None
                            })
                        )
                } else if let VariableTargets::UpToControlledType(ty) = bound {
                    matches!(source, BodySource::Trigger | BodySource::Entry)
                        && !matches!(
                            ty,
                            CardType::Instant | CardType::Sorcery | CardType::Kindred
                        )
                        && matches!(body, Body::Effect(_))
                        && match mode.targets.as_slice() {
                            [
                                TargetFilter::AnyTarget
                                | TargetFilter::Creature
                                | TargetFilter::Player
                                | TargetFilter::Opponent,
                            ] => true,
                            [TargetFilter::Permanent(v)] => {
                                !v.is_empty()
                                    && v.iter().all(|s| {
                                        matches!(
                                            s.types.as_slice(),
                                            [CardType::Creature
                                                | CardType::Planeswalker
                                                | CardType::Battle]
                                        )
                                    })
                            }
                            _ => false,
                        }
                        && mode.effect == Effect::Divide { first: 0 }
                        && g.division
                            == Some(card_model::Division {
                                kind: card_model::DivisionKind::Damage,
                                total: 1,
                                double_at_x: None,
                            })
                } else if bound == VariableTargets::UpToGreatestPower {
                    spell
                        && !has_x
                        && matches!(body, Body::Effect(_))
                        && mode.targets == [TargetFilter::Creature]
                        && mode.effect == Effect::Divide { first: 0 }
                        && g.division
                            == Some(card_model::Division {
                                kind: card_model::DivisionKind::Damage,
                                total: 1,
                                double_at_x: None,
                            })
                } else if bound == VariableTargets::UpToLifeGained {
                    !spell
                        && matches!(body, Body::Effect(_))
                        && mode.effect == Effect::Divide { first: 0 }
                        && matches!(
                            g.division,
                            Some(card_model::Division {
                                kind: card_model::DivisionKind::Counters(_),
                                total: 1,
                                double_at_x: None,
                            })
                        )
                } else {
                    g.division.is_none()
                };
                if mode.groups.len() != 1
                    || n != 1
                    || first != 0
                    || g.count != 1
                    || g.min
                        != u8::from(matches!(
                            bound,
                            VariableTargets::OneOrMore | VariableTargets::OnePlusKicks
                        ))
                    || (matches!(bound, VariableTargets::UpToFixed(_))
                        && mode.untap_land_animation().is_none()
                        && (!matches!(bound, VariableTargets::UpToFixed(11..))
                            || !matches!(source, BodySource::Trigger)
                            || mode.targets != [TargetFilter::Creature]
                            || !matches!(limited,Effect::EachTarget(inner)
                            if matches!(inner.as_ref(),Effect::Apply{what:card_model::ObjRef::Target(0),effects,until_end_of_turn:true}
                                if matches!(effects.as_slice(),[e] if e.shared_stat_change())))))
                    || (bound == VariableTargets::OnePlusKicks
                        && (!spell
                            || !matches!(body, Body::Effect(_))
                            || !matches!(&mode.effect,Effect::EachTarget(e) if matches!(e.as_ref(), Effect::DealDamage{to:card_model::TargetRef::Target(0),by:card_model::DamageBy::This,amount:Amount::X|Amount::Fixed(_)}))))
                    || (matches!(bound, VariableTargets::TotalPower(_))
                        && (!matches!(source, BodySource::Trigger | BodySource::Spell)
                            || !matches!(mode.targets.as_slice(),[TargetFilter::CardInGraveyard { cards, whose:card_model::Who::You }]
                                if cards.types == [CardType::Creature])
                            || !matches!(limited, Effect::EachTarget(x) if matches!(x.as_ref(),
                                Effect::ReturnToBattlefield{what:card_model::ObjRef::Target(0)}))))
                    || (matches!(bound, VariableTargets::TotalManaValue { .. })
                        && (matches!(bound, VariableTargets::TotalManaValue { max: Some(0), .. })
                            || !matches!(limited, Effect::EachTarget(x) if matches!((&mode.targets[0],x.as_ref()),
                                (TargetFilter::CardInGraveyard { .. }, Effect::ReturnToBattlefield{..}|Effect::PutInto{to:card_model::CardDest::Battlefield{..},..}) |
                                (TargetFilter::EventPlayersGraveyard { defender:false,.. },Effect::PutInto{to:card_model::CardDest::Battlefield{..},..}) |
                                (TargetFilter::Permanent(_),Effect::Destroy{..}|Effect::ReturnToHand{..})))))
                    || (bound == VariableTargets::DistinctControllers
                        && (!spell
                            || !matches!(body, Body::Modal {min:1,max:1,mode_costs,..} if !mode_costs.is_empty())
                            || mode.targets
                                != [TargetFilter::Permanent(vec![card_model::Selector {
                                    types: vec![card_model::CardType::Creature],
                                    tapped: Some(true),
                                    ..Default::default()
                                }])]
                            || !matches!(&mode.effect, Effect::EachTarget(inner)
                                if matches!(inner.as_ref(), Effect::Destroy { what: card_model::ObjRef::Target(0) }))))
                    || (bound == VariableTargets::EqualToughness
                        && (!spell
                            || !matches!(body, Body::Effect(_))
                            || mode.targets != [TargetFilter::Creature]
                            || !matches!(&mode.effect, Effect::EachTarget(inner)
                                if matches!(inner.as_ref(), Effect::Destroy { what: card_model::ObjRef::Target(0) }))))
                    || (matches!(bound, VariableTargets::DifferentNamesUpTo(_))
                        && (!matches!(bound, VariableTargets::DifferentNamesUpTo(2..=10))
                            || !spell
                            || !matches!(body, Body::Effect(_))
                            || mode.targets
                                != [TargetFilter::CardInGraveyard {
                                    cards: card_model::Selector {
                                        types: vec![card_model::CardType::Creature],
                                        ..Default::default()
                                    },
                                    whose: card_model::Who::You,
                                }]
                            || !matches!(&mode.effect,Effect::EachTarget(inner) if matches!(inner.as_ref(), Effect::ReturnToBattlefield{what:card_model::ObjRef::Target(0)}))))
                    || (bound == VariableTargets::UpToTwiceX
                        && (!has_x
                            || !spell
                            || !matches!(
                                mode.targets.as_slice(),
                                [TargetFilter::CardInGraveyard {
                                    whose: Who::Any,
                                    ..
                                }]
                            )
                            || !matches!(&mode.effect,Effect::EachTarget(e)
                                if matches!(e.as_ref(),Effect::Exile{what:card_model::ObjRef::Target(0)}))))
                    || (bound == VariableTargets::DifferentManaValuesUpToX
                        && (!has_x
                            || !matches!(
                                mode.targets[0],
                                card_model::TargetFilter::CardInGraveyard {
                                    whose: card_model::Who::You,
                                    ..
                                }
                            )))
                    || (matches!(bound, VariableTargets::PerOpponent { .. })
                        && !mode.targets[0].for_opponent())
                    || (bound == VariableTargets::EachPlayer
                        && (!spell
                            || !matches!(body, Body::Effect(_))
                            || mode.effect
                                != Effect::ExileForCast(
                                    card_model::ExileForCast::ShuffleEachThenNonland,
                                )
                            || !matches!(&mode.targets[0],TargetFilter::Permanent(v) if !v.is_empty() && v.iter().all(|s|s.controller==card_model::Who::Any))))
                    || (bound == VariableTargets::PerPlayer
                        && !(matches!(source, BodySource::Trigger)
                            && mode.destroy_each_player_reward().is_some())
                        && !matches!(&mode.targets[0],card_model::TargetFilter::Permanent(v) if !v.is_empty()&&v.iter().all(|s|s.controller==card_model::Who::Any))
                        && !(mode.targets[0] == TargetFilter::Creature
                            && matches!(&mode.effect, Effect::EachTarget(e)
                                if matches!(e.as_ref(),Effect::PutCounters{what:card_model::ObjRef::Target(0), count:Amount::Fixed(1),..})))
                        && !(mode.targets[0] == TargetFilter::graveyard_creature()
                            && matches!(&mode.effect, Effect::EachTarget(e) if e.controlled_return_entry().is_some())))
                    || !division_ok
                    || g.one_graveyard
                    || (!has_x
                        && matches!(bound, VariableTargets::ExactlyX | VariableTargets::UpToX))
                {
                    p(format!("mode {mi}: invalid variable target group {g:?}"));
                }
            }
            if g.count == 0
                || g.min > g.count
                || end > n
                || (g.variable.is_none() && g.count == 1 && g.min == 1)
            {
                p(format!("mode {mi}: bad target group {g:?}"));
                continue;
            }
            if let Some(d) = g.division
                && g.variable.is_none()
                && (g.count < 2
                    || match d.double_at_x {
                        Some(n) => {
                            n == 0
                                || !has_x
                                || g.min != 0
                                || d.total != 1
                                || d.kind != card_model::DivisionKind::Damage
                        }
                        None => d.total < u32::from(g.count),
                    })
            {
                p(format!(
                    "mode {mi}: divided target group must allow a positive share for each target"
                ));
            }
            if let Some(pair) = g.pair
                && (n != 2
                    || first != 0
                    || g.count != 2
                    || g.min != 2
                    || g.variable.is_some()
                    || g.one_graveyard
                    || g.division.is_some()
                    || !valid_target_pair(mode, pair, spell))
            {
                p(format!("mode {mi}: invalid target pair {g:?}"));
            }
            if g.one_graveyard
                && (g.count < 2
                    || !matches!(mode.targets[first], TargetFilter::CardInGraveyard { .. }))
            {
                p(format!(
                    "mode {mi}: one graveyard requires a group of graveyard cards"
                ));
            }
            if mode.targets[first..end]
                .iter()
                .any(|f| *f != mode.targets[first])
                && mode.distinct_partner(first).is_none()
            {
                p(format!(
                    "mode {mi}: a target group's slots must have one filter"
                ));
            }
            if mode
                .groups
                .iter()
                .filter(|o| (o.first..o.first + o.count).contains(&g.first))
                .count()
                != 1
            {
                p(format!("mode {mi}: overlapping target groups"));
            }
        }
    }
}
