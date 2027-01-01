//! Printed and granted abilities that must refer to one another or to the same objects.

use card_model::{
    AbilityDef, ActivationZone, Amount, Body, CardDef, CardType, Condition, Cost, Effect, Mode,
    ObjRef, PlayerRef, ReplaceWith, Replaces, TargetFilter, Trigger, Who,
};

/// CR 202.3e, 611.2d, 614.12. The cast must identify a single
/// creature spell and cover the complete threshold for its bonus.
pub(super) fn spell_value_entry(a: &AbilityDef, index: usize, subtract: u32) -> bool {
    let AbilityDef::Triggered {
        when:
            Trigger::Cast {
                by: Who::You,
                types,
                spells,
                nth: None,
                copies: false,
            },
        intervening_if: None,
        once_each_turn: false,
        body:
            Body::Effect(Mode {
                targets,
                groups,
                effect:
                    Effect::Lasting {
                        abilities,
                        about: Some(ObjRef::Triggering),
                        until_end_of_turn: false,
                        while_source: false,
                        until_your_next_turn: false,
                        until_your_turn_begins: false,
                        until_your_next_end_step: false,
                    },
            }),
    } = a
    else {
        return false;
    };
    let Some(minimum) = subtract.checked_add(1) else {
        return false;
    };
    let qualifying = card_model::Selector {
        types: vec![CardType::Creature],
        mana_value_min: Some(minimum),
        ..Default::default()
    };
    types.is_empty()
        && targets.is_empty()
        && groups.is_empty()
        && matches!(abilities.as_slice(), [i] if usize::from(*i)==index)
        && spells == &[qualifying]
}

/// D-2468. One printed entry and one printed modal activation
/// share these cards. There must be no second private link.
pub(super) fn private_linked_price(c: &CardDef) -> Option<usize> {
    let [one, two] = c.abilities.as_slice() else {
        return None;
    };
    let trigger = |a: &AbilityDef| {
        matches!(
            a,
            AbilityDef::Triggered {
                when: Trigger::Enters(card_model::ObjFilter::This),
                body: Body::Effect(Mode {
                    effect: Effect::ExileOpponentsTopPrivately,
                    ..
                }),
                intervening_if: None,
                once_each_turn: false
            }
        )
    };
    let activation = if trigger(one) {
        two
    } else if trigger(two) {
        one
    } else {
        return None;
    };
    let AbilityDef::Activated {
        from: ActivationZone::Battlefield,
        body:
            Body::Modal {
                min: 1,
                max: 1,
                repeat: false,
                modes,
                ..
            },
        ..
    } = activation
    else {
        return None;
    };
    let [first, _] = modes.as_slice() else {
        return None;
    };
    let Effect::Lasting {
        abilities,
        about: None,
        until_end_of_turn: true,
        while_source: false,
        until_your_next_turn: false,
        until_your_turn_begins: false,
        until_your_next_end_step: false,
    } = &first.effect
    else {
        return None;
    };
    let [index] = abilities.as_slice() else {
        return None;
    };
    let index = usize::from(*index);
    (first.targets.is_empty()
        && first.groups.is_empty()
        && matches!(
            c.granted.get(index)?,
            AbilityDef::AlternativeCost(card_model::AltCost {
                kind: card_model::AltKind::ExileChoice(card_model::ExileChoice::LinkedCard),
                ..
            })
        ))
    .then_some(index)
}

/// CR 607.1. Check both sides of the link before the catalog can
/// supply private draw information to a reveal trigger.
pub(super) fn first_draw_reveal(c: &CardDef) -> bool {
    use card_model::{DamageBy, PlayerRule, RevealedDraw, TargetRef};
    let mut rules = 0;
    let mut branches = Vec::new();
    for a in &c.abilities {
        match a {
            AbilityDef::PlayerRule {
                who: Who::You,
                rule: PlayerRule::RevealFirstDraw { .. },
                only_if: None,
            } => rules += 1,
            AbilityDef::Triggered {
                when: Trigger::RevealsFirstDraw(kind),
                intervening_if: None,
                once_each_turn: false,
                body: Body::Effect(mode),
            } if mode.groups.is_empty() => {
                let valid = match kind {
                    RevealedDraw::Nonland => {
                        mode.targets == [TargetFilter::AnyTarget]
                            && matches!(
                                mode.effect,
                                Effect::DealDamage {
                                    by: DamageBy::This,
                                    to: TargetRef::Target(0),
                                    amount: Amount::Fixed(1..)
                                }
                            )
                    }
                    _ => {
                        mode.targets.is_empty()
                            && matches!(
                                mode.effect,
                                Effect::Draw {
                                    who: PlayerRef::You,
                                    amount: Amount::Fixed(1)
                                }
                            )
                    }
                };
                if !valid {
                    return false;
                }
                branches.push(*kind);
            }
            AbilityDef::PlayerRule {
                rule: PlayerRule::RevealFirstDraw { .. },
                ..
            }
            | AbilityDef::Triggered {
                when: Trigger::RevealsFirstDraw(_),
                ..
            } => return false,
            _ => {}
        }
    }
    rules == 1
        && matches!(
            branches.as_slice(),
            [RevealedDraw::BasicLand | RevealedDraw::Creature]
                | [RevealedDraw::Land, RevealedDraw::Nonland]
        )
}

/// CR 608.2h, 702.165. The same attacking subject supplies both
/// the private look size and the mana value ceiling on the selection.
pub(super) fn attacker_power_dig(e: &Effect) -> bool {
    use card_model::{CardDest, Selector, Take};
    let Effect::Dig {
        who: PlayerRef::You,
        count: Amount::TriggeringPower,
        reveal: false,
        take: Take::UpTo(1),
        cards,
        to: CardDest::Battlefield { tapped: false },
        rest: CardDest::LibraryBottom,
        rest_random: true,
        note_revealed: false,
        attach_equipment: false,
        entry_counters: None,
        reveal_taken: false,
    } = e
    else {
        return false;
    };
    cards.as_slice()
        == [Selector {
            not_types: vec![CardType::Instant, CardType::Sorcery],
            mana_value_at_most: Some(Box::new(Amount::TriggeringPower)),
            ..Default::default()
        }]
}

/// D-2269. Only the actual hits from one untargeted instruction
/// supply this replacement. Never infer damage from a selector.
pub(super) fn group_damage_exile(c: &CardDef, a: &AbilityDef) -> bool {
    let AbilityDef::Spell(Body::Effect(Mode {
        targets,
        groups,
        effect: Effect::Seq(steps),
    })) = a
    else {
        return false;
    };
    let [
        Effect::Note(hit),
        Effect::Lasting {
            abilities,
            about: Some(ObjRef::Noted),
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        },
    ] = steps.as_slice()
    else {
        return false;
    };
    targets.is_empty()
        && groups.is_empty()
        && matches!(
            hit.as_ref(),
            Effect::DamageEach {
                amount: Amount::Fixed(1..),
                ..
            }
        )
        && matches!(abilities.as_slice(), [slot] if matches!(c.granted.get(usize::from(*slot)),
            Some(AbilityDef::Replacement { replaces: Replaces::RememberedDamagedDies { .. }, with: ReplaceWith::Exile })))
}

/// D-2256. Only a single permanent group can be captured as a
/// unit. Its delayed ability may not target those objects again.
pub(super) fn delayed_group_phase(c: &CardDef, a: &AbilityDef) -> bool {
    let AbilityDef::Activated {
        from: ActivationZone::Battlefield,
        body: Body::Effect(mode),
        ..
    } = a
    else {
        return false;
    };
    let Effect::DelayedTrigger {
        ability,
        window: card_model::DelayWindow::Next,
        player: None,
        amount: None,
        objects: Some(ObjRef::TargetedPermanents),
        one: false,
        every_time: false,
    } = mode.effect
    else {
        return false;
    };
    let [group] = mode.groups.as_slice() else {
        return false;
    };
    group.first == 0
        && !group.one_graveyard
        && group.variable.is_none()
        && group.division.is_none()
        && group.pair.is_none()
        && usize::from(group.count) == mode.targets.len()
        && mode
            .targets
            .iter()
            .all(|t| matches!(t, TargetFilter::Permanent(_)))
        && c.granted.get(usize::from(ability)) == Some(&AbilityDef::phase_group_at_end())
}

/// CR 406.3, 603.7c. The hidden card can only be remembered for
/// the controller's next end step. The delayed trigger names that
/// same object in exile and supplies no alternate choices.
pub(super) fn hidden_delayed_return(c: &CardDef, a: &AbilityDef) -> bool {
    let AbilityDef::Activated {
        from: ActivationZone::Battlefield,
        body: Body::Effect(m),
        ..
    } = a
    else {
        return false;
    };
    let Effect::Seq(parts) = &m.effect else {
        return false;
    };
    let [
        Effect::Note(moved),
        Effect::DelayedTrigger {
            ability,
            window: card_model::DelayWindow::Next,
            player: None,
            amount: None,
            objects: Some(ObjRef::Noted),
            one: true,
            every_time: false,
        },
    ] = parts.as_slice()
    else {
        return false;
    };
    m.targets.is_empty()
        && m.groups.is_empty()
        && **moved == Effect::ExileTopFaceDown
        && matches!(c.granted.get(usize::from(*ability)),Some(AbilityDef::Triggered{
            when:Trigger::BeginningOf{step:card_model::TriggerStep::EndStep,whose:Who::You},
            intervening_if:None, once_each_turn:false,
            body:Body::Effect(Mode{targets,groups,effect:Effect::ReturnToHand{what:ObjRef::Noted}}),
        }) if targets.is_empty() && groups.is_empty())
}

/// CR 406.3, 603.7c. Hidden cards can only be handed to the
/// matching group return. No intervening choices or permissions.
pub(super) fn hidden_hand_return(c: &CardDef, a: &AbilityDef) -> bool {
    let AbilityDef::Activated {
        from: ActivationZone::Battlefield,
        body: Body::Effect(m),
        ..
    } = a
    else {
        return false;
    };
    let Effect::Seq(parts) = &m.effect else {
        return false;
    };
    let [
        Effect::Note(moved),
        Effect::EachPlayer(card_model::EachPlayerAction::Draw(1..)),
        Effect::DelayedTrigger {
            ability,
            window: card_model::DelayWindow::Next,
            player: None,
            amount: None,
            objects: Some(ObjRef::Noted),
            one: false,
            every_time: false,
        },
    ] = parts.as_slice()
    else {
        return false;
    };
    m.targets.is_empty()
        && m.groups.is_empty()
        && **moved == Effect::ExileHandsFaceDown
        && c.granted
            .get(usize::from(*ability))
            .is_some_and(AbilityDef::discards_then_returns_hands)
}

/// CR 400.7f, 603.7e. Only the death trigger of the Aura itself may
/// pass the graveyard link to this specific end-step ability.
pub(super) fn delayed_aura_return(c: &CardDef, index: usize, delayed: &AbilityDef) -> bool {
    matches!(delayed,AbilityDef::Triggered{
        when:Trigger::BeginningOf{step:card_model::TriggerStep::EndStep,whose:Who::Any},
        intervening_if:None, once_each_turn:false,
        body:Body::Effect(Mode{targets,groups,effect:Effect::ReturnDepartedAura}),
    } if targets.is_empty() && groups.is_empty())
        && c.abilities
            .iter()
            .any(|a| matches!(a, AbilityDef::Enchant(_)))
        && c.abilities.iter().any(|a| {
            let AbilityDef::Triggered {
                when: Trigger::Dies(card_model::ObjFilter::Host),
                body: Body::Effect(m),
                ..
            } = a
            else {
                return false;
            };
            let Effect::Seq(parts) = &m.effect else {
                return false;
            };
            m.targets.is_empty()
                && m.groups.is_empty()
                && matches!(parts.as_slice(),[Effect::Note(moved),Effect::DelayedTrigger{
            ability,window:card_model::DelayWindow::Next, player:None,amount:None,
            objects:Some(ObjRef::Noted),one:true,every_time:false,
        }] if usize::from(*ability)==index &&
        matches!(**moved,Effect::ReturnToBattlefield{what:ObjRef::TriggeringCard}))
        })
}

/// CR 303.4f, 400.7f. This Aura's return does not name a host.
/// Keep the graveyard link only for a single end-step return.
pub(crate) fn delayed_aura_choice(c: &CardDef, index: usize, delayed: &AbilityDef) -> bool {
    matches!(delayed, AbilityDef::Triggered {
        when: Trigger::BeginningOf { step: card_model::TriggerStep::EndStep, whose: Who::Any },
        intervening_if: None, once_each_turn: false,
        body: Body::Effect(Mode { targets, groups, effect: Effect::PutInto {
            what: ObjRef::DepartedAura { owned: false },
            to: card_model::CardDest::Battlefield { tapped: false },
            shuffle: false, controller: Some(PlayerRef::You),
            counters, transformed: false, below: 0, entering,
        }})
    } if targets.is_empty() && groups.is_empty() && counters.is_empty() && entering.is_empty())
        && c.abilities.iter().any(|a| {
            matches!(a, AbilityDef::Triggered {
                when: Trigger::Dies(card_model::ObjFilter::Host),
                intervening_if: None, once_each_turn: false,
                body: Body::Effect(Mode { targets, groups, effect: Effect::DelayedTrigger {
                    ability, window: card_model::DelayWindow::Next, player: None, amount: None,
                    objects: None, one: false, every_time: false,
                }})
            } if targets.is_empty() && groups.is_empty() && usize::from(*ability) == index)
        })
}

/// CR 205.2, 701.9. Bind the count to a single mandatory
/// discard. An earlier draw may also use the announced X.
pub(super) fn discarded_card_types(a: &AbilityDef) -> bool {
    let body = match a {
        AbilityDef::Spell(b)
        | AbilityDef::Triggered { body: b, .. }
        | AbilityDef::Activated { body: b, .. } => b,
        _ => return false,
    };
    let Body::Effect(Mode {
        targets,
        groups,
        effect: Effect::Seq(steps),
    }) = body
    else {
        return false;
    };
    if !targets.is_empty() || !groups.is_empty() {
        return false;
    }
    let [before @ .., Effect::Note(discard), reward] = steps.as_slice() else {
        return false;
    };
    let amount = match discard.as_ref() {
        Effect::EachPlayer(card_model::EachPlayerAction::Discard(n)) if *n > 0 => Amount::Fixed(*n),
        Effect::Discard {
            who: PlayerRef::You | PlayerRef::EachOpponent,
            amount: amount @ (Amount::X | Amount::Fixed(1..)),
            by: card_model::Picker::Owner,
            shown: card_model::HandShown::No,
            cards,
            unless,
        } if cards.is_empty() && unless.is_empty() => amount.clone(),
        _ => return false,
    };
    (before.is_empty()
        || matches!(before,[Effect::Draw{who:PlayerRef::You,amount:n}] if *n==amount))
        && matches!(
            reward,
            Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::DistinctTypesDiscarded
            } | Effect::CreateToken {
                who: PlayerRef::You,
                count: Amount::DistinctTypesDiscarded,
                ..
            }
        )
}

/// CR 701.9. The record contains one card from each opponent
/// who could discard. No earlier or later group may contribute.
pub(super) fn discard_shortfall(a: &AbilityDef) -> bool {
    let (AbilityDef::Triggered { body, .. } | AbilityDef::Activated { body, .. }) = a else {
        return false;
    };
    let Body::Effect(Mode {
        targets,
        groups,
        effect: Effect::Seq(parts),
    }) = body
    else {
        return false;
    };
    let [Effect::Note(discard), reward] = parts.as_slice() else {
        return false;
    };
    if !targets.is_empty() || !groups.is_empty() {
        return false;
    }
    let opponents = matches!(discard.as_ref(),Effect::Discard {
        who: PlayerRef::EachOpponent, amount: Amount::Fixed(1),
        by: card_model::Picker::Owner, shown: card_model::HandShown::No,
        cards, unless,
    } if cards.is_empty() && unless.is_empty());
    if matches!(
        reward,
        Effect::LoseLife {
            who: PlayerRef::OpponentsWithoutDiscard,
            amount: Amount::Fixed(1..)
        }
    ) {
        return opponents
            || matches!(
                discard.as_ref(),
                Effect::EachPlayer(card_model::EachPlayerAction::Discard(1))
            );
    }
    let amount = match reward {
        Effect::Draw {
            who: PlayerRef::You,
            amount,
        }
        | Effect::GainLife {
            who: PlayerRef::You,
            amount,
        }
        | Effect::PutCounters {
            what: ObjRef::This,
            count: amount,
            ..
        } => amount,
        _ => return false,
    };
    opponents
        && matches!(a, AbilityDef::Triggered { .. })
        && (*amount == Amount::OpponentsUnableToDiscard
            || matches!(amount,Amount::Calc(base,card_model::Calc::Times(1..)) if **base==Amount::OpponentsUnableToDiscard))
}

/// CR 603.3d, 608.2a–b. One optional payment on resolution,
/// returning either this card or a card targeted in its owner's graveyard.
fn paid_graveyard_return(mode: &Mode, step: card_model::TriggerStep) -> bool {
    let Effect::Pay {
        who: PlayerRef::You,
        cost,
        paid,
        unpaid,
    } = &mode.effect
    else {
        return false;
    };
    if !mode.groups.is_empty() || !matches!(&**unpaid,Effect::Seq(v) if v.is_empty()) {
        return false;
    }
    let fixed_mana = cost.only_mana() && cost.mana.as_ref().is_some_and(|m| !m.has_x());
    let discard = |count| {
        *cost
            == Cost {
                discard: Some(card_model::CostChoice {
                    count,
                    what: vec![card_model::Selector::default()],
                }),
                ..Cost::default()
            }
    };
    let Effect::ReturnToHand { what } = &**paid else {
        return false;
    };
    use card_model::TriggerStep::{PrecombatMain, Upkeep};
    match (step, what, mode.targets.as_slice()) {
        (Upkeep, ObjRef::ThisCard, []) => fixed_mana || cost.only_life() || discard(1),
        (PrecombatMain, ObjRef::ThisCard, []) => discard(2),
        (
            Upkeep,
            ObjRef::Target(0),
            [
                TargetFilter::CardInGraveyard {
                    whose: Who::You, ..
                },
            ],
        ) => fixed_mana,
        _ => false,
    }
}

/// D-444, D-609, D-1231. Check the graveyard watch separately from battlefield abilities.
pub(super) fn graveyard_return(c: &CardDef, a: &AbilityDef) -> bool {
    let AbilityDef::Triggered {
        when,
        intervening_if,
        once_each_turn: false,
        body: Body::Effect(mode),
    } = a
    else {
        return false;
    };
    if let Trigger::StepWhileInGraveyard {
        step,
        whose: Who::You,
    } = when
        && matches!(
            (step, intervening_if),
            (
                card_model::TriggerStep::Upkeep,
                Some(Condition::SourceInYourGraveyard)
            ) | (card_model::TriggerStep::PrecombatMain, None)
        )
    {
        return paid_graveyard_return(mode, *step);
    }
    if !mode.targets.is_empty() || !mode.groups.is_empty() {
        return false;
    }
    if let Trigger::EntersWhileInGraveyard(card_model::ObjFilter::Matching(filter)) = when
        && filter.controller == Who::You
        && filter.chosen.is_none()
        && (filter.types == [CardType::Creature]
            || (filter.types.is_empty()
                && matches!(filter.subtypes.as_slice(), [name] if card_model::CreatureType::named(name).is_some())))
        && intervening_if.is_none()
        && let Effect::May(choice) = &mode.effect
    {
        if choice.returns_equipment_to_entrant() {
            return c.has_type(CardType::Artifact)
                && c.creature_types.iter().any(|s| s == "Equipment");
        }
        if matches!(**choice, Effect::ReturnAuraOnEntrant) {
            return c.has_type(CardType::Enchantment)
                && c.creature_types.iter().any(|s| s == "Aura");
        }
    }
    if matches!(when, Trigger::TurnedFaceUpWhileInGraveyard) {
        return intervening_if.is_none()
            && c.has_type(CardType::Creature)
            && matches!(&mode.effect, Effect::May(choice) if choice.return_face_choice());
    }
    if let Trigger::CombatDamageWhileInGraveyard { by, per } = when {
        // D-2437. A single printed return, without any target or
        // follow-up instruction. Grouped damage can carry a mana cost.
        if by.controller != Who::You
            || by.chosen.is_some()
            || !matches!(
                per,
                card_model::DamagePer::Each | card_model::DamagePer::Recipient
            )
            || !matches!(
                intervening_if,
                None | Some(Condition::SourceInYourGraveyard)
            )
        {
            return false;
        }
        let yes = match &mode.effect {
            Effect::May(yes) => yes,
            Effect::Pay {
                who: PlayerRef::You,
                cost,
                paid,
                unpaid,
            } if cost.only_mana()
                && cost.mana.as_ref().is_some_and(|m| !m.has_x())
                && matches!(&**unpaid,Effect::Seq(v) if v.is_empty()) =>
            {
                paid
            }
            _ => return false,
        };
        return matches!(
            &**yes,
            Effect::ReturnToHand {
                what: ObjRef::ThisCard
            }
        );
    }
    let step_return = matches!(when, Trigger::StepWhileInGraveyard { .. });
    // D-1784. Threshold is checked on declaration and again on resolution.
    let declaration = matches!(when, Trigger::PlayerAttacksWhileInGraveyard(_));
    let threshold = declaration
        && matches!(intervening_if,Some(card_model::Condition::CardsInGraveyard{cards,at_least:7}) if *cards==card_model::Selector::default());
    if intervening_if.is_some()
        && !threshold
        && !(step_return
            && matches!(
                intervening_if,
                Some(card_model::Condition::Compare {
                    amount: Amount::CastThisTurn { .. }
                        | Amount::EnteredThisTurn { .. }
                        | Amount::MaxOpponentDamageThisTurn,
                    ..
                })
            ))
    {
        return false;
    }
    match when {
        Trigger::StepWhileInGraveyard {
            step:
                card_model::TriggerStep::Upkeep
                | card_model::TriggerStep::BeginCombat
                | card_model::TriggerStep::EndStep,
            ..
        } => {}
        Trigger::EntersWhileInGraveyard(card_model::ObjFilter::Matching(filter))
        | Trigger::AttacksWhileInGraveyard(card_model::ObjFilter::Matching(filter))
            if filter.chosen.is_none() => {}
        Trigger::PlayerAttacksWhileInGraveyard(s)
            if s.controller == Who::You && s.chosen.is_none() => {}
        Trigger::AttackCountWhileInGraveyard(1..) => {}
        Trigger::Any(_) if when.graveyard_entry_or_attack() => {}
        Trigger::CastWhileInGraveyard(_)
            if matches!(&mode.effect,
            Effect::Pay { cost, .. } if cost.exile_self) =>
        {
            return true;
        }
        Trigger::CastWhileInGraveyard(_)
        | Trigger::DrawWhileInGraveyard {
            who: Who::You | Who::Opponent,
            nth: 1..,
        } => {}
        Trigger::RingTemptedWhileInGraveyard | Trigger::ProliferatesWhileInGraveyard => {
            return matches!(
                mode.effect,
                Effect::ReturnToHand {
                    what: ObjRef::ThisCard
                }
            );
        }
        Trigger::MilledWhileInGraveyard { .. } => {
            return matches!(&mode.effect,Effect::May(yes) if matches!(**yes,Effect::ReturnToHand{what:ObjRef::ThisCard}));
        }
        Trigger::CrimeWhileInGraveyard | Trigger::DayNightSwitchWhileInGraveyard => {}
        Trigger::DiesWhileInGraveyard(card_model::ObjFilter::Matching(filter))
            if *filter
                == (card_model::Selector {
                    types: vec![CardType::Creature],
                    owner: Who::You,
                    other: true,
                    ..Default::default()
                }) => {}
        _ => return false,
    }
    let moved: &Effect = match &mode.effect {
        e @ (Effect::PutInto { .. } | Effect::ReturnToHand { .. })
            if matches!(
                when,
                Trigger::CastWhileInGraveyard(_) | Trigger::DrawWhileInGraveyard { .. }
            ) =>
        {
            e
        }
        e @ Effect::PutInto { .. } if step_return => e,
        Effect::May(yes) => yes,
        Effect::Pay {
            who: PlayerRef::You,
            cost,
            paid,
            unpaid,
        } if cost.mana.is_some()
            && *cost
                == (Cost {
                    mana: cost.mana.clone(),
                    ..Cost::default()
                })
            && matches!(&**unpaid, Effect::Seq(v) if v.is_empty()) =>
        {
            paid
        }
        _ => return false,
    };
    match moved {
        Effect::ReturnToHand {
            what: ObjRef::ThisCard,
        } => true,
        Effect::PutInto {
            what: ObjRef::ThisCard,
            to:
                card_model::CardDest::BattlefieldAttacking {
                    fixed_defender: false,
                },
            ..
        } => {
            (declaration || matches!(when, Trigger::AttackCountWhileInGraveyard(_)))
                && c.has_type(CardType::Creature)
        }
        Effect::PutInto {
            what: ObjRef::ThisCard,
            to: card_model::CardDest::Battlefield { .. },
            shuffle: false,
            controller: None,
            transformed: false,
            ..
        } => {
            !c.has_type(CardType::Instant)
                && !c.has_type(CardType::Sorcery)
                && !c.creature_types.iter().any(|t| t == "Aura")
        }
        _ => false,
    }
}

/// CR 607.2a. Only the target's actual arrival in exile
/// establishes the link and only for this source.
// D-2013. The trigger may choose no card, but if chosen the
// single graveyard card must still be a legal target.
pub(crate) fn optional_graveyard_exile(mode: &Mode, e: &Effect) -> bool {
    matches!(mode.groups.as_slice(),[g] if g.first == 0 && g.count == 1 && g.min == 0
        && !g.one_graveyard && g.variable.is_none() && g.division.is_none() && g.pair.is_none())
        && matches!(
            mode.targets.as_slice(),
            [TargetFilter::CardInGraveyard { .. }]
        )
        && matches!(
            e,
            Effect::Exile {
                what: ObjRef::Target(0)
            }
        )
}

pub(crate) fn exiled_graveyard_target(mode: &Mode, e: &Effect) -> bool {
    mode.groups.is_empty()
        && matches!(
            (mode.targets.as_slice(), e),
            (
                [TargetFilter::CardInGraveyard { .. }],
                Effect::Exile {
                    what: ObjRef::Target(0)
                }
            ) | (
                [TargetFilter::Player],
                Effect::ExileGraveyard {
                    who: PlayerRef::Target(0)
                }
            )
        )
}

/// CR 101.4, 607.2a. The opponents choose their own creatures.
pub(crate) fn opponents_exile_creatures(mode: &Mode, exile: &Effect) -> bool {
    mode.targets.is_empty()
        && mode.groups.is_empty()
        && matches!(exile,
        Effect::ChooseCards {
            who: PlayerRef::EachOpponent,
            from: card_model::CardZone::Battlefield,
            to: card_model::CardDest::Exile,
            by: card_model::Picker::Owner,
            shown: card_model::HandShown::No,
            count: Amount::Fixed(1),
            must:true, reveal:false, shuffle:false, optional:false, share_land_type:false,
            selection:None, from_all:false, gain_control:false, cards, search_also,
        } if cards.as_slice()==[card_model::Selector { types:vec![CardType::Creature], ..Default::default() }]
            && search_also.is_empty())
}

// D-1500. Pair only an activated exile of a creature you
// control with a separate activation returning the group.
pub(crate) fn exile_controlled_creature(mode: &Mode, effect: &Effect) -> bool {
    mode.groups.is_empty()
        && matches!(
            effect,
            Effect::Exile {
                what: ObjRef::Target(0)
            }
        )
        && mode.targets.as_slice()
            == [TargetFilter::Permanent(vec![card_model::Selector {
                types: vec![CardType::Creature],
                controller: Who::You,
                ..Default::default()
            }])]
}

pub(crate) fn return_linked_to_owners(a: &AbilityDef) -> bool {
    matches!(a,AbilityDef::Activated{
        from:ActivationZone::Battlefield,
        body:Body::Effect(Mode{targets,groups,effect:Effect::PutInto{
            what:ObjRef::LinkedCreatures,to:card_model::CardDest::Battlefield{tapped:false},
            controller:None,counters,entering,transformed:false,shuffle:false,below:0,
        }}),..
    } if targets.is_empty() && groups.is_empty() && counters.is_empty() && entering.is_empty())
}

/// D-2013. CR 607.2a. An untargeted choice on resolution. Only
/// the permanent that actually entered gets the later instructions.
pub(super) fn counter_linked_entry(a: &AbilityDef) -> bool {
    let AbilityDef::Triggered {
        when:
            Trigger::CountersPlaced {
                what: card_model::ObjFilter::This,
                kind: Some(_),
                by_you: false,
                how: card_model::CounterTrigger::OneOrMore,
            },
        body:
            Body::Effect(Mode {
                targets,
                groups,
                effect: Effect::Seq(seq),
            }),
        intervening_if: None,
        once_each_turn: false,
    } = a
    else {
        return false;
    };
    targets.is_empty()
        && groups.is_empty()
        && matches!(seq.as_slice(),[
        Effect::Note(entry),
        Effect::Apply { what: ObjRef::Noted, effects, until_end_of_turn:false },
        Effect::DelayedTrigger { window:card_model::DelayWindow::Next, objects:Some(ObjRef::Noted),
            player:None,amount:None,one:true,every_time:false,..}
    ] if matches!(entry.as_ref(),Effect::PutLinkedCreatureWithCounters{number:1..,..})
        && matches!(effects.as_slice(),[card_model::ContinuousEffect::AddKeywords(ks)] if ks.as_slice()==[card_model::Keyword::Haste]))
}

/// CR 607.2a–b. Only a single printed return may use the link.
pub(crate) fn returns_linked_creatures(a: &AbilityDef) -> bool {
    if return_linked_to_owners(a) || counter_linked_entry(a) {
        return true;
    }
    let mode = match a {
        AbilityDef::Triggered {
            when:
                Trigger::BeginningOf {
                    step: card_model::TriggerStep::EndStep,
                    whose: Who::You,
                },
            intervening_if:
                Some(Condition::Compare {
                    amount:
                        Amount::FewestControlled {
                            players: Who::Any,
                            of,
                        },
                    cmp: card_model::Cmp::Exactly,
                    n: 0,
                }),
            once_each_turn: false,
            body:
                Body::Effect(Mode {
                    targets,
                    groups,
                    effect: Effect::Seq(seq),
                }),
        } => {
            return targets.is_empty()
                && groups.is_empty()
                && *of
                    == card_model::Selector {
                        types: vec![CardType::Creature],
                        ..Default::default()
                    }
                && matches!(
                    seq.as_slice(),
                    [
                        Effect::SacrificeThis,
                        Effect::PutLinkedCreatureWithCounters { number: 1.., .. }
                    ]
                );
        }
        AbilityDef::Triggered {
            when:
                Trigger::Damage {
                    to: card_model::DamageTo::Player(_),
                    combat: Some(true),
                    ..
                },
            body: Body::Effect(m),
            intervening_if: None,
            once_each_turn: false,
        } => {
            return m.targets.is_empty()
                && m.groups.is_empty()
                && matches!(&m.effect, Effect::May(inner) if matches!(inner.as_ref(),Effect::PutLinkedCreature));
        }
        AbilityDef::Triggered {
            when:
                Trigger::BeginningOf {
                    step: card_model::TriggerStep::Upkeep,
                    whose: Who::You,
                },
            body: Body::Effect(mode),
            intervening_if: None,
            once_each_turn: false,
        }
        | AbilityDef::Activated {
            body: Body::Effect(mode),
            from: ActivationZone::Battlefield,
            ..
        } => mode,
        _ => return false,
    };
    if !mode.targets.is_empty() || !mode.groups.is_empty() {
        return false;
    }
    let effect = match &mode.effect {
        Effect::Seq(es) => match es.as_slice() {
            [
                Effect::Note(moved),
                Effect::Apply {
                    what: ObjRef::Noted,
                    effects,
                    until_end_of_turn: false,
                },
            ] if matches!(
                effects.as_slice(),
                [card_model::ContinuousEffect::AddKeywords(_)]
            ) =>
            {
                moved.as_ref()
            }
            _ => return false,
        },
        e => e,
    };
    matches!(
        effect,
        Effect::PutInto {
            what: ObjRef::LinkedCreatures,
            to: card_model::CardDest::Battlefield { tapped: false },
            controller: Some(PlayerRef::You),
            transformed: false,
            shuffle: false,
            below: 0,
            ..
        }
    )
}

// D-1501. The triggering spell itself supplies X, including
// when this is the first such cast in the turn.
pub(crate) fn observes_spell_x(when: &Trigger) -> bool {
    matches!(when,Trigger::Cast{by:Who::You,types,spells,copies:false,..}
        if types.is_empty() && matches!(spells.as_slice(),[s] if s.mana_test==Some(card_model::ManaTest::CostContainsX)))
}

pub(crate) fn entry_emblem(a: &AbilityDef) -> bool {
    matches!(
        a,
        AbilityDef::Replacement {
            replaces: Replaces::ThisEnters,
            with: ReplaceWith::EntersEmblem { .. }
        }
    )
}

/// D-2236. The supported public exiles use their planeswalker's
/// source ID even if its controller changed or it has already left.
pub(super) fn emblem_exile(mode: &Mode, effect: &Effect) -> bool {
    if !mode.groups.is_empty() {
        return false;
    }
    match effect {
        Effect::Exile {
            what: ObjRef::Target(0),
        } => matches!(
            mode.targets.as_slice(),
            [TargetFilter::Permanent(_) | TargetFilter::Creature]
        ),
        Effect::ExileTop {
            who: PlayerRef::Each,
            count: Amount::Fixed(1..),
        } => mode.targets.is_empty(),
        Effect::MoveAll {
            from: card_model::CardZone::Graveyard,
            whose: PlayerRef::Each,
            to: card_model::CardDest::Exile,
            cards,
            shuffle: false,
            random_bottom: false,
            controller: None,
            stat: None,
        } => cards.is_empty() && mode.targets.is_empty(),
        _ => false,
    }
}

/// All the printed exile instructions may share this one emblem.
/// Mixing a second link or sharing the grant with another source
/// would give the wrong player permission.
pub(super) fn entry_emblem_links(c: &CardDef) -> Option<usize> {
    if !c.card_types.contains(&CardType::Planeswalker)
        || !matches!(
            c.granted.as_slice(),
            [AbilityDef::PlayerRule {
                who: Who::You,
                rule: card_model::PlayerRule::PlayEmblemExile,
                only_if: None
            }]
        )
    {
        return None;
    }
    let mut entries = 0;
    let mut links = 0;
    for a in &c.abilities {
        match a {
            AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with: ReplaceWith::EntersEmblem { abilities },
            } if abilities == &[0] => entries += 1,
            AbilityDef::Replacement {
                replaces: Replaces::ThisEnters,
                with:
                    ReplaceWith::EntersWithCounters {
                        kind: card_model::CounterKind::LOYALTY,
                        ..
                    },
            } => {}
            AbilityDef::Activated {
                from: ActivationZone::Battlefield,
                timing: card_model::Timing::Loyalty,
                body: Body::Effect(mode),
                ..
            } => {
                let exile = match &mode.effect {
                    Effect::Imprint(exile) => exile,
                    Effect::Seq(steps) => match steps.as_slice() {
                        [
                            Effect::Imprint(exile),
                            Effect::AddMana {
                                who: PlayerRef::You,
                                amount: Amount::Fixed(1..),
                                ..
                            },
                        ] => exile,
                        _ => return None,
                    },
                    _ => return None,
                };
                if !emblem_exile(mode, exile) {
                    return None;
                }
                links += 1;
            }
            _ => return None,
        }
    }
    (entries == 1 && links > 0).then_some(links)
}

// CR 607.2a. A single target word or one simultaneous battlefield
// exile. The land-name link has its own validation below.
pub(super) fn exiled_permanents(mode: &Mode, effect: &Effect) -> bool {
    if matches!(
        effect,
        Effect::MoveAll {
            from: card_model::CardZone::Battlefield,
            whose: PlayerRef::Each,
            to: card_model::CardDest::Exile,
            controller: None,
            shuffle: false,
            random_bottom: false,
            stat: None,
            ..
        }
    ) {
        return mode.targets.is_empty() && mode.groups.is_empty();
    }
    if !mode
        .targets
        .iter()
        .all(|t| matches!(t, TargetFilter::Creature | TargetFilter::Permanent(_)))
    {
        return false;
    }
    match effect {
        Effect::Exile {
            what: ObjRef::Target(0),
        } => mode.targets.len() == 1 && mode.groups.is_empty() && !exiled_land_target(mode, effect),
        Effect::Together(parts) => {
            matches!(mode.groups.as_slice(),[group] if group.first==0&&group.min==group.count
            && group.count>1 && group.variable.is_none() && group.division.is_none()
            && usize::from(group.count)==mode.targets.len())
                && parts.len() == mode.targets.len()
                && parts.iter().enumerate().all(
                    |(i, e)| matches!(e,Effect::Exile{what:ObjRef::Target(j)}if usize::from(*j)==i),
                )
        }
        _ => false,
    }
}

/// D-1235. The same instruction supplies the duration and the link.
pub(crate) fn temporary_player_exile(mode: &Mode, exile: &Effect) -> bool {
    mode.variable_targets() == Some(card_model::VariableTargets::PerOpponent { required: false })
        && matches!(mode.targets.as_slice(),[f @ TargetFilter::Permanent(_)] if f.for_opponent())
        && matches!(exile,Effect::EachTarget(inner)
            if matches!(inner.as_ref(), Effect::ExileUntilSourceLeaves{what:ObjRef::Target(0)}))
}

pub(super) fn linked_exile_at_x(ability: &AbilityDef) -> bool {
    let AbilityDef::Activated {
        cost,
        from: ActivationZone::Battlefield,
        body:
            Body::Effect(Mode {
                targets,
                groups,
                effect: Effect::Seq(effects),
            }),
        ..
    } = ability
    else {
        return false;
    };
    cost.mana.as_ref().is_some_and(card_model::ManaCost::has_x)
        && targets == &[TargetFilter::LinkedExiledAtX]
        && groups.is_empty()
        && matches!(effects.as_slice(), [
            Effect::PutInto {what:ObjRef::Target(0), to:card_model::CardDest::Graveyard,
                shuffle:false,controller:None,transformed:false,below:0,counters,entering},
            Effect::GainLife {who:PlayerRef::You,amount:Amount::X}
        ] if counters.is_empty() && entering.is_empty())
}

pub(super) fn temporary_attack_exile(mode: &Mode, exile: &Effect) -> bool {
    matches!(
        mode.targets.as_slice(),
        [card_model::TargetFilter::Permanent(_) | card_model::TargetFilter::Creature]
    ) && matches!(mode.groups.as_slice(),[g] if g.first==0 && g.count==1 && g.min==0 && g.variable.is_none() && g.division.is_none())
        && matches!(
            exile,
            Effect::ExileUntilSourceLeaves {
                what: card_model::ObjRef::Target(0)
            }
        )
}

pub(crate) fn attacking_copy(copy: &Effect) -> bool {
    matches!(copy, Effect::CopyPermanent {
        what:card_model::CopyWhat::Obj(card_model::ObjRef::Target(0)),
        count:Amount::Fixed(1), tapped:true, attacking:true, gains, except,
    } if gains.is_empty() && except.is_empty())
}

pub(crate) fn energy_after_copy(pair: &[Effect]) -> bool {
    matches!(pair, [Effect::Note(copy), Effect::PlayerCounters {
        who: PlayerRef::You, kind: card_model::CounterKind::ENERGY, count: Amount::Fixed(1..),
    }] if attacking_copy(copy))
}

/// D-2326. One attack trigger, one creation, one payment for the
/// resulting group. Energy is independent of choosing the optional target.
pub(super) fn attack_with_token_payment(parent: &AbilityDef, index: usize) -> bool {
    let AbilityDef::Triggered {
        when: Trigger::Attacks(card_model::ObjFilter::This),
        body:
            Body::Effect(Mode {
                targets,
                groups,
                effect: Effect::Seq(steps),
            }),
        intervening_if: None,
        once_each_turn: false,
    } = parent
    else {
        return false;
    };
    let Some((last, pair)) = steps.split_last() else {
        return false;
    };
    energy_after_copy(pair)
        && matches!(last,Effect::DelayedTrigger { ability, window:card_model::DelayWindow::Next,
              objects:Some(card_model::ObjRef::Noted),one:true,player:None,amount:None,every_time:false
        } if usize::from(*ability)==index)
        && matches!(targets.as_slice(), [TargetFilter::Permanent(selectors)]
            if matches!(selectors.as_slice(), [s] if s.types==[card_model::CardType::Creature]
                && s.controller==card_model::Who::You && s.other && s.token==Some(false)))
        && matches!(groups.as_slice(),[g] if g.first==0 && g.min==0 && g.count==1
            && g.variable.is_none() && g.division.is_none() && g.pair.is_none())
}

/// CR 607.2a, 603.7c. A repeated creation is tracked as one
/// batch by the delayed sacrifice trigger.
pub(super) fn attacking_linked_copies(c: &CardDef, a: &AbilityDef) -> bool {
    use card_model::{Amount, CopyWhat, DelayWindow, ObjFilter, ObjRef, TriggerStep, Who};
    let AbilityDef::Triggered {
        when: Trigger::Attacks(ObjFilter::This),
        body:
            Body::Effect(Mode {
                targets,
                groups,
                effect: Effect::Seq(steps),
            }),
        intervening_if: None,
        once_each_turn: false,
    } = a
    else {
        return false;
    };
    let [
        Effect::Note(create),
        Effect::DelayedTrigger {
            ability,
            window: DelayWindow::Next,
            player: None,
            amount: None,
            objects: Some(ObjRef::Noted),
            one: false,
            every_time: false,
        },
    ] = steps.as_slice()
    else {
        return false;
    };
    targets.is_empty()
        && groups.is_empty()
        && matches!(create.as_ref(),Effect::CopyPermanent{
        what:CopyWhat::LinkedPerOpponent,count:Amount::Fixed(1),tapped:true,attacking:true,except,gains
    } if except.is_empty() && gains.is_empty())
        && matches!(c.granted.get(usize::from(*ability)),Some(AbilityDef::Triggered{
        when:Trigger::BeginningOf{step:TriggerStep::EndStep,whose:Who::You},intervening_if:None,once_each_turn:false,
        body:Body::Effect(Mode{targets,groups,effect:Effect::SacrificeIt{what:ObjRef::Noted}})
    }) if targets.is_empty() && groups.is_empty())
}

/// D-2042. CR 603.12. The reflexive ability inherits its one
/// damage recipient from this parent and X from the payment.
pub(super) fn pays_x_after_damage(parent: &AbilityDef, index: usize) -> bool {
    let AbilityDef::Triggered {
        when:
            Trigger::Damage {
                to: card_model::DamageTo::Player(_),
                per: card_model::DamagePer::Each | card_model::DamagePer::Recipient,
                ..
            },
        body:
            Body::Effect(Mode {
                targets,
                effect: Effect::May(pay),
                ..
            }),
        ..
    } = parent
    else {
        return false;
    };
    targets.is_empty()
        && matches!(pay.as_ref(),Effect::DelayedTrigger {
            ability, window:card_model::DelayWindow::PaidX(_) | card_model::DelayWindow::CollectEvidenceX, ..
        } if usize::from(*ability) == index)
}

/// CR 603.12. The reflexive ability inherits the player from a
/// combat damage event after a single conditional mana payment.
pub(super) fn paid_after_life_check(parent: &AbilityDef, index: usize) -> bool {
    let AbilityDef::Triggered {
        when:
            Trigger::Damage {
                to: card_model::DamageTo::Player(_),
                combat: Some(true),
                per: card_model::DamagePer::Each | card_model::DamagePer::Recipient,
                ..
            },
        body:
            Body::Effect(Mode {
                targets,
                groups,
                effect:
                    Effect::If {
                        test: Condition::TriggeringPlayerLifeAtMost(_),
                        then,
                    },
            }),
        ..
    } = parent
    else {
        return false;
    };
    let Effect::Pay {
        who: PlayerRef::You,
        cost,
        paid,
        unpaid,
    } = then.as_ref()
    else {
        return false;
    };
    targets.is_empty()
        && groups.is_empty()
        && cost.only_mana()
        && matches!(unpaid.as_ref(), Effect::Seq(steps) if steps.is_empty())
        && matches!(paid.as_ref(),Effect::DelayedTrigger{
            ability, window:card_model::DelayWindow::Reflexive, player:None,
            objects:None,amount:None, one:false,every_time:false
        } if usize::from(*ability)==index)
}

/// D-2334. Only a bounded sequence of identical payments can
/// supply the choice count of this one reflexive trigger.
pub(super) fn paired_mode_payment(card: &CardDef, index: usize) -> bool {
    let AbilityDef::Triggered {
        when: Trigger::PaidModes,
        body:
            Body::Modal {
                min: 0,
                max,
                more: None,
                restriction: None,
                repeat: false,
                ..
            },
        intervening_if: None,
        once_each_turn: false,
    } = &card.granted[index]
    else {
        return false;
    };
    card.abilities.iter().any(|a| {
        matches!(a, AbilityDef::Triggered {
        body: Body::Effect(Mode {targets, groups, effect:Effect::DelayedTrigger{
            ability, window:card_model::DelayWindow::PaidModes {max:limit, ..},
            player:None,amount:None,objects:None,one:false,every_time:false
        }}), ..
    } if usize::from(*ability)==index && limit == max && targets.is_empty() && groups.is_empty())
    })
}

/// D-2329. A price for the controller's whole hand is carried
/// only until cleanup, with no link to a particular object.
pub(super) fn coin_hand_price(a: &AbilityDef, index: usize) -> bool {
    let AbilityDef::Triggered {
        body:
            Body::Effect(Mode {
                targets,
                groups,
                effect: Effect::ChooseCoinCount { max, won, .. },
            }),
        ..
    } = a
    else {
        return false;
    };
    let Effect::Seq(steps) = won.as_ref() else {
        return false;
    };
    let [
        Effect::Draw {
            who: card_model::PlayerRef::You,
            amount: card_model::Amount::Outcome(card_model::Outcome::Wins),
        },
        Effect::If {
            test:
                card_model::Condition::Compare {
                    amount: card_model::Amount::Outcome(card_model::Outcome::Wins),
                    cmp: card_model::Cmp::Exactly,
                    n,
                },
            then,
        },
    ] = steps.as_slice()
    else {
        return false;
    };
    targets.is_empty()
        && groups.is_empty()
        && *n == u32::from(*max)
        && matches!(then.as_ref(),Effect::Lasting{abilities,about:None,until_end_of_turn:true,
        while_source:false,until_your_next_turn:false,until_your_turn_begins:false,until_your_next_end_step:false}
        if matches!(abilities.as_slice(),[id] if usize::from(*id)==index))
}

/// D-2346. The upkeep player chooses a skip applying to them alone.
/// Only these three replacements can be attached to this choice.
pub(super) fn chosen_turn_part(a: &AbilityDef, granted: &[AbilityDef], index: usize) -> bool {
    use card_model::{ReplaceWith, Replaces, TurnPart};
    let AbilityDef::Triggered {
        when:
            Trigger::BeginningOf {
                step: card_model::TriggerStep::Upkeep,
                whose: card_model::Who::Opponent,
            },
        intervening_if: None,
        once_each_turn: false,
        body:
            Body::Effect(Mode {
                targets,
                groups,
                effect:
                    Effect::ChooseOne {
                        who: card_model::PlayerRef::TriggeringPlayer,
                        options,
                    },
            }),
    } = a
    else {
        return false;
    };
    if !targets.is_empty() || !groups.is_empty() || options.len() != 3 {
        return false;
    }
    let mut found = false;
    for (opt, part) in options
        .iter()
        .zip([TurnPart::Draw, TurnPart::Main, TurnPart::Combat])
    {
        let Effect::Lasting {
            abilities,
            about: None,
            until_end_of_turn: true,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        } = opt
        else {
            return false;
        };
        let [id] = abilities.as_slice() else {
            return false;
        };
        let i = usize::from(*id);
        if granted.get(i)
            != Some(&AbilityDef::Replacement {
                replaces: Replaces::TurnPart(part),
                with: ReplaceWith::Skip,
            })
        {
            return false;
        }
        found |= i == index;
    }
    found
}

/// D-1877. The player who declined to pay is the active
/// opponent. Restrict them for the rest of this turn only.
pub(super) fn combat_payment_restriction(a: &AbilityDef, index: usize) -> bool {
    let AbilityDef::Triggered {
        when:
            Trigger::BeginningOf {
                step: card_model::TriggerStep::BeginCombat,
                whose: card_model::Who::Opponent,
            },
        intervening_if: None,
        once_each_turn: false,
        body:
            Body::Effect(Mode {
                targets,
                groups,
                effect:
                    Effect::Pay {
                        who: card_model::PlayerRef::TriggeringPlayer,
                        cost,
                        paid,
                        unpaid,
                    },
            }),
    } = a
    else {
        return false;
    };
    targets.is_empty()
        && groups.is_empty()
        && cost.mana.is_some()
        && matches!(paid.as_ref(),Effect::Seq(steps) if steps.is_empty())
        && matches!(unpaid.as_ref(),Effect::Lasting{
            abilities,about:None,until_end_of_turn:true,while_source:false,until_your_next_turn:false,
            until_your_turn_begins:false,until_your_next_end_step:false
        } if matches!(abilities.as_slice(),[r] if usize::from(*r)==index))
}

/// D-2024. One restriction per tapped group. The sole player
/// target names the untap step even after a change of control.
pub(super) fn target_step_restriction(a: &AbilityDef, index: usize) -> bool {
    let body = match a {
        AbilityDef::Spell(b)
        | AbilityDef::Triggered { body: b, .. }
        | AbilityDef::Activated { body: b, .. } => b,
        _ => return false,
    };
    let Body::Effect(Mode {
        targets,
        groups,
        effect: Effect::Seq(steps),
    }) = body
    else {
        return false;
    };
    matches!(
        targets.as_slice(),
        [TargetFilter::Player | TargetFilter::Opponent]
    ) && groups.is_empty()
        && matches!(steps.as_slice(), [Effect::Note(tap),Effect::Lasting {
            abilities,about:Some(card_model::ObjRef::Noted),
            until_end_of_turn:false,while_source:false,until_your_next_turn:false,until_your_turn_begins:false,until_your_next_end_step:false
        }] if matches!(abilities.as_slice(),[r] if usize::from(*r)==index)
           && matches!(tap.as_ref(),Effect::TapControlled{player:0,action:card_model::TapAction::Tap,..}))
}

/// D-2623. Only a direct one-opponent trigger may bind a
/// type-only restriction to that opponent's next untap step.
pub(super) fn opponent_untap_rule(
    a: &AbilityDef,
    index: usize,
    what: &card_model::Selector,
) -> bool {
    let AbilityDef::Triggered {
        body:
            Body::Effect(Mode {
                targets,
                groups,
                effect:
                    Effect::Lasting {
                        abilities,
                        about: None,
                        until_end_of_turn: false,
                        while_source: false,
                        until_your_next_turn: false,
                        until_your_turn_begins: false,
                        until_your_next_end_step: false,
                    },
            }),
        ..
    } = a
    else {
        return false;
    };
    matches!(targets.as_slice(), [TargetFilter::Opponent])
        && groups.is_empty()
        && matches!(abilities.as_slice(), [r] if usize::from(*r)==index)
        && !what.types.is_empty()
        && what.types.iter().all(|kind| {
            !matches!(
                kind,
                CardType::Instant | CardType::Sorcery | CardType::Kindred
            )
        })
        && *what
            == card_model::Selector {
                types: what.types.clone(),
                controller: Who::You,
                ..Default::default()
            }
}

/// CR 607.1c. A single activation grants its own permission
/// about the card it actually exiled.
pub(super) fn gives_top_exile(a: &AbilityDef, index: usize, through_next_turn: bool) -> bool {
    let AbilityDef::Activated {
        from: card_model::ActivationZone::Battlefield,
        body:
            Body::Effect(Mode {
                targets,
                groups,
                effect: Effect::Seq(steps),
            }),
        ..
    } = a
    else {
        return false;
    };
    targets.is_empty()
        && groups.is_empty()
        && top_exile_permission(steps, index, through_next_turn, through_next_turn)
}

pub(super) fn grants_affinity_to_exile(a: &AbilityDef, index: usize) -> bool {
    matches!(a,AbilityDef::Triggered{body:Body::Effect(Mode{targets,groups,effect:Effect::Seq(steps)}),..}
        if targets.is_empty() && groups.is_empty() && top_exile_permission(steps,index,true,false))
}

fn top_exile_permission(
    steps: &[Effect],
    index: usize,
    to_end: bool,
    through_next_turn: bool,
) -> bool {
    let [
        Effect::Note(first),
        Effect::Lasting {
            abilities,
            about: Some(card_model::ObjRef::Noted),
            until_end_of_turn,
            while_source: false,
            until_your_next_turn,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        },
    ] = steps
    else {
        return false;
    };
    *until_end_of_turn == to_end
        && *until_your_next_turn == through_next_turn
        && matches!(abilities.as_slice(),[rule] if usize::from(*rule)==index)
        && matches!(
            first.as_ref(),
            Effect::ExileTop {
                who: card_model::PlayerRef::You,
                count: card_model::Amount::Fixed(n)
            } if *n==1 || to_end && *n>0
        )
}

/// D-1201. A single ability links to its own exiled cards. Its
/// normal play permission concerns only the new object.
pub(super) fn linked_spell_price(c: &CardDef, a: &AbilityDef) -> Option<usize> {
    use card_model::{
        AltCost, AltKind, Amount, Cmp, Condition, ExileChoice, ObjRef, PlayZone, PlayerRule, Who,
    };
    let AbilityDef::Triggered {
        body: Body::Effect(mode),
        intervening_if: None,
        once_each_turn: false,
        ..
    } = a
    else {
        return None;
    };
    let Effect::Seq(steps) = &mode.effect else {
        return None;
    };
    let [
        Effect::Imprint(exile),
        Effect::Lasting {
            abilities: paid,
            about: Some(ObjRef::Noted),
            until_end_of_turn: false,
            while_source: false,
            until_your_next_turn: false,
            until_your_turn_begins: false,
            until_your_next_end_step: false,
        },
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Monarch(Who::You),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then,
        },
    ] = steps.as_slice()
    else {
        return None;
    };
    if !exiled_opponent_top(mode, exile) {
        return None;
    }
    let [rule] = paid.as_slice() else { return None };
    if !matches!(c.granted.get(usize::from(*rule))?, AbilityDef::PlayerRule{
        who:Who::You,rule:PlayerRule::PlayThose{
            zone:PlayZone::Exile,or_exile:false,cards,any_type:true,any_color:false,colorless_as_color:false
        },only_if:None
    } if cards.is_empty())
    {
        return None;
    }
    let Effect::Lasting {
        abilities: free,
        about: None,
        until_end_of_turn: true,
        while_source: false,
        until_your_next_turn: false,
        until_your_turn_begins: false,
        until_your_next_end_step: false,
    } = then.as_ref()
    else {
        return None;
    };
    let [price] = free.as_slice() else {
        return None;
    };
    let index = usize::from(*price);
    matches!(
        c.granted.get(index)?,
        AbilityDef::AlternativeCost(AltCost {
            kind: AltKind::ExileChoice(ExileChoice::LinkedSpell),
            ..
        })
    )
    .then_some(index)
}

pub(super) fn exiled_opponent_top(mode: &Mode, effect: &Effect) -> bool {
    mode.groups.is_empty()
        && mode.targets == [card_model::TargetFilter::Opponent]
        && matches!(
            effect,
            Effect::ExileTop {
                who: card_model::PlayerRef::Target(0),
                count: card_model::Amount::Fixed(1)
            }
        )
}

// D-2224. A public land search linked to a later random entry.
pub(super) fn exiled_distinct_lands(mode: &Mode, effect: &Effect) -> bool {
    mode.targets.is_empty()
        && mode.groups.is_empty()
        && matches!(effect,Effect::ChooseCards{
            who:PlayerRef::You,
            from:card_model::CardZone::Library,
            to:card_model::CardDest::Exile,
            cards,count:Amount::Fixed(1..),
            must:false,
            reveal:false,
            shuffle:true,
            optional:false,
            share_land_type:false,
            selection:Some(card_model::CardSelectionRule::DifferentNames),
            by:card_model::Picker::Owner,
            shown:card_model::HandShown::No,
            search_also,
            from_all:false,gain_control:false,
        } if search_also.is_empty() && cards.as_slice()==[card_model::Selector{
            types:vec![CardType::Land],..Default::default()
        }])
}

/// CR 607.2a. The only exile instruction targets one opposing spell.
pub(super) fn exiled_opposing_spell(mode: &Mode, effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Exile {
            what: ObjRef::Target(0)
        }
    ) && mode.groups.is_empty()
        && mode.targets
            == [TargetFilter::SpellMatching(card_model::Selector {
                controller: Who::Opponent,
                ..Default::default()
            })]
}

// CR 607.2a. A public exile of the linked trigger's sole target.
pub(super) fn exiled_land_target(mode: &Mode, effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Exile {
            what: ObjRef::Target(0)
        }
    ) && mode.groups.is_empty()
        && mode.targets
            == [TargetFilter::Permanent(vec![card_model::Selector {
                types: vec![CardType::Land],
                controller: Who::You,
                ..Default::default()
            }])]
}

/// CR 603.4, 118.12. This is a mandatory sacrifice by the
/// trigger's controller after rechecking the linked card count.
pub(super) fn linked_sacrifice_return(a: &AbilityDef) -> bool {
    let AbilityDef::Triggered {
        when:
            Trigger::BeginningOf {
                step: card_model::TriggerStep::EndStep,
                whose: Who::Any,
            },
        intervening_if:
            Some(Condition::Compare {
                amount: Amount::LinkedCardCount,
                cmp: card_model::Cmp::AtLeast,
                n: 1..,
            }),
        once_each_turn: false,
        body: Body::Effect(mode),
    } = a
    else {
        return false;
    };
    mode.targets.is_empty()
        && mode.groups.is_empty()
        && matches!(&mode.effect, Effect::IfDone{ first, then }
            if **first == Effect::SacrificeThis && **then == Effect::LinkedToBattlefield { tapped:false })
}

// CR 604.3, 607.2a. One printed CDA about its own card.
pub(crate) fn linked_card_stats(a: &AbilityDef) -> bool {
    matches!(a,AbilityDef::Static{affected:card_model::Affected::This,only_if:None,effects}
        if matches!(effects.as_slice(),[card_model::ContinuousEffect::SetPTBy{power,toughness}]
            if power.as_deref()==Some(&Amount::LinkedCardCount)&&toughness.as_deref()==Some(&Amount::LinkedCardCount)))
}

// CR 607.2a. Require precisely the slots the zone change
// consumes, all on one target word.
pub(super) fn mixed_entry(mode: &Mode) -> bool {
    let e = match &mode.effect {
        Effect::May(inner) => inner.as_ref(),
        other => other,
    };
    matches!(e,Effect::Imprint(exile) if mixed_exiles(mode,exile))
}

pub(super) fn mixed_exiles(mode: &Mode, effect: &Effect) -> bool {
    matches!(mode.groups.as_slice(),[g] if !g.one_graveyard && g.pair.is_none())
        && exiled_target_group(mode, effect)
        && mode
            .targets
            .iter()
            .all(|t| *t == TargetFilter::OtherCreatureOrGraveyardCreature)
}

pub(crate) fn exiled_graveyard_group(mode: &Mode, effect: &Effect) -> bool {
    exiled_target_group(mode, effect)
        && mode
            .targets
            .iter()
            .all(|t| matches!(t, TargetFilter::CardInGraveyard { .. }))
}

fn exiled_target_group(mode: &Mode, effect: &Effect) -> bool {
    let [g] = mode.groups.as_slice() else {
        return false;
    };
    let Effect::Together(parts) = effect else {
        return false;
    };
    g.first == 0
        && g.min == 0
        && g.variable.is_none()
        && g.division.is_none()
        && !parts.is_empty()
        && parts.len() == g.count as usize
        && mode.targets.len() == parts.len()
        && parts
            .iter()
            .enumerate()
            .all(|(i, e)| matches!(e,Effect::Exile{what:ObjRef::Target(n)}if usize::from(*n)==i))
}

/// D-1702. An unqualified damage event with the counter check on this permanent.
pub(crate) fn counter_shield(
    replaces: &card_model::Replaces,
    kind: card_model::CounterKind,
) -> bool {
    matches!(replaces, card_model::Replaces::Damage {
        by: None,
        to: card_model::DamageTo::Permanent(card_model::ObjFilter::ThisMatching(s)),
        combat: None, by_zone: None, unblocked: false, untapped: false, delirium:false, your_turn:None
    } if s.only_counter_test() && s.counters[0] == card_model::CounterTest { kind, min:1, max:None })
}

pub(crate) fn chapter_spell_cards() -> Vec<card_model::Selector> {
    [CardType::Instant, CardType::Sorcery]
        .into_iter()
        .map(|t| card_model::Selector {
            types: vec![t],
            ..Default::default()
        })
        .collect()
}

pub(crate) fn shared_exile_event(when: &Trigger) -> bool {
    use card_model::ObjFilter::This;
    matches!(when, Trigger::Enters(This) | Trigger::Attacks(This))
        || matches!(when, Trigger::Any(events)
            if matches!(events.as_slice(), [Trigger::Enters(This), Trigger::Attacks(This)]
                | [Trigger::Attacks(This), Trigger::Enters(This)]))
}

pub(crate) fn linked_graveyard_choice(mode: &Mode, e: &Effect) -> bool {
    mode.targets.is_empty()
        && mode.groups.is_empty()
        && matches!(e, Effect::ChooseCards {
            who: PlayerRef::You, by: card_model::Picker::Owner,
            from: card_model::CardZone::Graveyard, to: card_model::CardDest::Exile,
            cards, count: Amount::Fixed(1), must: true, shown: card_model::HandShown::No,
            reveal: false, shuffle: false, optional: false, share_land_type: false,
            selection: None, from_all: true, gain_control: false, ..
        } if cards.is_empty())
}

pub(crate) fn chapter_exile(mode: &Mode, e: &Effect) -> bool {
    mode.targets.is_empty()
        && mode.groups.is_empty()
        && matches!(e, Effect::ChooseCards {
        who: PlayerRef::Each, by: card_model::Picker::Player(PlayerRef::You),
        from: card_model::CardZone::Graveyard, to: card_model::CardDest::Exile,
        cards, count: Amount::Fixed(1), must: true, shown: card_model::HandShown::No,
        reveal: false, shuffle: false, optional: false, share_land_type: false,
        selection: None, from_all: false, gain_control: false, ..
    } if *cards==chapter_spell_cards())
}

pub(super) fn grants_while_equipped(c: &CardDef, i: usize) -> bool {
    c.creature_types.iter().any(|t|t=="Equipment")
        && c.abilities.iter().any(|source|matches!(source,
            AbilityDef::Static{affected:card_model::Affected::Enchanted,effects,only_if:None}
            if matches!(effects.as_slice(),[card_model::ContinuousEffect::GrantAbilities(ids)] if ids==&[i as u16])
        ))
}

pub(crate) fn permanent_from_own_graveyard(e: &Effect) -> bool {
    matches!(e, Effect::ChooseCards {
        who:PlayerRef::You, by:card_model::Picker::Owner,
        from:card_model::CardZone::Graveyard,to:card_model::CardDest::Exile,
        cards,count:Amount::Fixed(1),must:true,shown:card_model::HandShown::No,
        reveal:false,shuffle:false,optional:false,share_land_type:false,selection:None,
        from_all:false,gain_control:false,search_also,
    } if search_also.is_empty() && *cards==[card_model::Selector{
        not_types:vec![CardType::Instant,CardType::Sorcery],controller:Who::You,..Default::default()
    }])
}

/// D-2452. The target slot names one creature card, and the first
/// instruction puts that card onto the battlefield (CR 400.7j).
pub(crate) fn returned_creature_target(targets: &[TargetFilter], first: &Effect) -> bool {
    matches!(targets,[TargetFilter::CardInGraveyard{cards,..}] if cards.types==[CardType::Creature])
        && matches!(
            first,
            Effect::ReturnToBattlefield {
                what: ObjRef::Target(0)
            } | Effect::PutInto {
                what: ObjRef::Target(0),
                to: card_model::CardDest::Battlefield { .. },
                transformed: false,
                ..
            }
        )
}

pub(crate) fn value_chapter(a: &AbilityDef) -> bool {
    matches!(a,AbilityDef::Triggered{when:Trigger::Chapter(2),intervening_if:None,once_each_turn:false,
        body:Body::Effect(Mode{targets,groups,effect:Effect::PutCounters{
            what:ObjRef::Target(0),kind:card_model::CounterKind::PlusOne,count:Amount::LinkedCardsManaValue
        }})
    } if groups.is_empty() && *targets==[TargetFilter::Permanent(vec![card_model::Selector{
        types:vec![CardType::Creature],controller:Who::You,..Default::default()
    }])])
}

pub(crate) fn linked_chapter_cast(a: &AbilityDef) -> bool {
    matches!(a, AbilityDef::Triggered {
        when: Trigger::Chapter(2..), intervening_if: None, once_each_turn:false,
        body: Body::Effect(Mode{targets,groups,effect:Effect::Seq(v)})
    } if targets.is_empty() && groups.is_empty()
        && matches!(v.as_slice(), [..,Effect::AddMana { who: PlayerRef::You, .. },
            Effect::PlayNow{from:card_model::PlaySource::LinkedChapterSpells,..}]))
}

// D-989, D-1755. The entire group must belong to the player's shuffle.
// An additional draw for the controller has no target of its own.
pub(super) fn player_graveyard_shuffle(effect: &Effect) -> bool {
    *effect == Effect::ShuffleTargetPlayersCards
        || matches!(effect, Effect::Seq(steps) if matches!(steps.as_slice(), [
            Effect::ShuffleTargetPlayersCards, Effect::Draw { who: PlayerRef::You, amount: card_model::Amount::Fixed(1..) },
        ]))
}

pub(crate) fn random_graveyard_exile(effect: &Effect, players: PlayerRef) -> bool {
    matches!(
        effect,
        Effect::ChooseCards {
            who,
            from: card_model::CardZone::Graveyard,
            to: card_model::CardDest::Exile,
            count: card_model::Amount::Fixed(1),
            must: true,
            by: card_model::Picker::Random,
            shown: card_model::HandShown::No,
            reveal: false,
            shuffle: false,
            optional: false,
            share_land_type: false,
            selection: None,
            from_all: false,
            gain_control: false,
            ..
        } if *who==players
    )
}

/// D-1227. The exiled source is tracked only for its immediate
/// return under its owner's control, front face up.
pub(crate) fn returns_source(seq: &[Effect]) -> bool {
    use card_model::{CardDest, ObjRef};
    matches!(seq, [Effect::Note(exile), Effect::PutInto {
        what: ObjRef::Noted,
        to: CardDest::Battlefield { tapped: false },
        controller: None,
        shuffle: false,
        transformed: false,
        counters,
        entering,
        below: 0,
    }] if matches!(**exile, Effect::Exile { what: ObjRef::This })
        && counters.is_empty() && entering.is_empty())
}

// D-2196. The first target is optional and has its own X ceiling.
// Exactly one trailing group can expand. Only its own final
// instruction can read that slot, even when conditioned on X.
pub(super) fn entry_target_groups(mode: &Mode) -> bool {
    use card_model::{Cmp, Condition, ObjRef, TargetGroup, VariableTargets};
    let [first, last] = mode.groups.as_slice() else {
        return false;
    };
    let single = |g: &TargetGroup| {
        g.min == 0 && g.count == 1 && g.pair.is_none() && !g.one_graveyard && g.division.is_none()
    };
    if !single(first)
        || !single(last)
        || first.first != 0
        || first.variable.is_some()
        || last.first != 1
        || last.variable != Some(VariableTargets::AnyNumber)
        || !matches!(mode.targets.as_slice(),
            [f @ TargetFilter::Permanent(_), TargetFilter::Permanent(_)] if f.mana_ceiling_x())
    {
        return false;
    }
    let Effect::Seq(steps) = &mode.effect else {
        return false;
    };
    matches!(steps.as_slice(), [
        Effect::Destroy { what: ObjRef::Target(0) },
        Effect::If { test:Condition::Compare {amount:Amount::X,cmp:Cmp::AtLeast,..},then:draw },
        Effect::If { test:Condition::Compare {amount:Amount::X,cmp:Cmp::AtLeast,..},then:group }
    ] if matches!(draw.as_ref(), Effect::Draw {who: PlayerRef::You, amount: Amount::Fixed(1)})
        && matches!(group.as_ref(),Effect::EachTarget(inner) if inner.repeated_slot()==Some(1)))
}

/// CR 607.2a, 728. Only this printed trio shares the restart link.
pub(super) fn restart_group(c: &CardDef) -> bool {
    let (mut hand, mut permanent, mut restart) = (0, 0, 0);
    for a in &c.abilities {
        let AbilityDef::Activated {
            timing: card_model::Timing::Loyalty,
            body: Body::Effect(m),
            from: ActivationZone::Battlefield,
            ..
        } = a
        else {
            continue;
        };
        if !m.groups.is_empty() {
            return false;
        }
        match (m.targets.as_slice(), &m.effect) {
            (
                [TargetFilter::Player],
                Effect::ChooseCards {
                    who: PlayerRef::Target(0),
                    from: card_model::CardZone::Hand,
                    to: card_model::CardDest::Exile,
                    count: Amount::Fixed(1),
                    cards,
                    must: true,
                    by: card_model::Picker::Owner,
                    shown: card_model::HandShown::No,
                    selection: None,
                    optional: false,
                    reveal: false,
                    shuffle: false,
                    share_land_type: false,
                    search_also,
                    from_all: false,
                    gain_control: false,
                },
            ) if cards.is_empty() && search_also.is_empty() => hand += 1,
            (
                [TargetFilter::Permanent(filters)],
                Effect::Exile {
                    what: ObjRef::Target(0),
                },
            ) if filters == &[card_model::Selector::default()] => permanent += 1,
            ([], Effect::RestartWithLinkedPermanents) => restart += 1,
            _ => return false,
        }
    }
    (hand, permanent, restart) == (1, 1, 1)
}
