//! Describe results in terms of the earlier action.

use super::super::super::{
    TOKEN, capitalize, card_words, condition, counter, counters_phrase, join, player, selector,
    target_filter, with_article,
};
use super::super::effect;
use crate::{
    Amount, CardDest, CardType, CardZone, Cmp, Condition, ContinuousEffect, EachPlayerAction,
    Effect, Mode, ObjRef, PlayerRef, Selector, Who,
};
use alloc::format;
use alloc::string::{String, ToString};

pub(super) fn marked_objects(mode: &Mode, v: &[Effect]) -> Option<String> {
    if let [
        Effect::Note(first),
        Effect::CreateToken {
            token,
            count: Amount::Noted(group),
            who: PlayerRef::You,
        },
    ] = v
        && group.is_empty()
        && matches!(
            first.as_ref(),
            Effect::ExileGraveyard {
                who: PlayerRef::Each
            }
        )
    {
        return Some(format!(
            "exile all cards from all graveyards. Then create {TOKEN}one|{token}{TOKEN} for each card exiled this way"
        ));
    }
    if let [
        Effect::Note(first),
        Effect::CreateToken {
            token,
            count: Amount::Noted(group),
            who: PlayerRef::You,
        },
    ] = v
        && group.is_empty()
        && matches!(
            first.as_ref(),
            Effect::ChooseCards {
                selection: Some(crate::CardSelectionRule::ExileUntilSourceLeaves),
                ..
            }
        )
    {
        return Some(format!(
            "exile any number of other nonland permanents you control until this permanent leaves the battlefield. Create {TOKEN}one|{token}{TOKEN} for each permanent exiled this way"
        ));
    }
    if let [
        Effect::Note(first),
        Effect::PutInto {
            what: ObjRef::Noted,
            to: CardDest::Battlefield { tapped: false },
            controller: None,
            ..
        },
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Count(s),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then,
        },
    ] = v
        && matches!(
            first.as_ref(),
            Effect::Exile {
                what: ObjRef::Target(0)
            }
        )
        && s.noted == Some(true)
        && !s.subtypes.is_empty()
        && matches!(
            then.as_ref(),
            Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::Fixed(1)
            }
        )
    {
        let kinds = join(
            s.subtypes
                .iter()
                .map(|subtype| with_article(subtype))
                .collect(),
            "or",
        );
        return Some(format!(
            "exile target creature you control, then return it to the battlefield under its owner's control. If that creature is {kinds}, draw a card"
        ));
    }
    if let [
        Effect::Note(first),
        Effect::Draw {
            who: PlayerRef::You,
            amount: Amount::Noted(drawn),
        },
        rule @ Effect::Lasting {
            until_end_of_turn: true,
            ..
        },
    ] = v
        && drawn.is_empty()
        && matches!(first.as_ref(), Effect::Sacrifice{who:PlayerRef::You,what,amount:Amount::X} if *what==Selector{types:alloc::vec![CardType::Land],..Selector::default()})
    {
        return Some(format!(
            "sacrifice X lands. For each land sacrificed this way, draw a card. {}",
            capitalize(&effect(mode, rule))
        ));
    }
    if let [
        Effect::Note(first),
        Effect::Draw {
            who: PlayerRef::You,
            amount: Amount::Noted(cards),
        },
    ] = v
        && matches!(
            **first,
            Effect::Manifest {
                who: PlayerRef::TargetedPlayers,
                how: crate::ManifestMode::Hand { cloak: false },
                ..
            }
        )
        && cards
            == &[Selector {
                token: Some(false),
                ..Selector::default()
            }]
    {
        return Some(format!(
            "{}. Draw a card for each card manifested this way",
            effect(mode, first)
        ));
    }
    if let [
        Effect::ChooseLinkedCard,
        Effect::PutInto {
            what: ObjRef::Noted,
            to: CardDest::Graveyard,
            ..
        },
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(land),
                    cmp: Cmp::Exactly,
                    n: 1,
                },
            then: a,
        },
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(nonland),
                    cmp: Cmp::Exactly,
                    n: 1,
                },
            then: b,
        },
    ] = v
        && matches!(land.as_slice(),[s] if s.types==[CardType::Land])
        && matches!(nonland.as_slice(),[s] if s.not_types==[CardType::Land])
    {
        return Some(format!(
            "put a card exiled with this permanent into its owner's graveyard. If it's a land card, {}. If it's a nonland card, {}",
            effect(mode, a),
            effect(mode, b)
        ));
    }
    if let [
        first @ Effect::EachMayChoose(crate::PermanentChoice::PutCounters { .. }),
        Effect::Goad {
            what: ObjRef::Noted,
        },
    ] = v
    {
        return Some(format!(
            "{}. Goad each creature that had counters put on it this way",
            effect(mode, first)
        ));
    }
    if let [first @ Effect::MarkCounterRecipients { kind, .. }, next] = v {
        let action = match next {
            Effect::DoubleCounters {
                what: ObjRef::Noted,
                kind: Some(c),
            } if c == kind => Some(format!("double the number of {} counters on", counter(*c))),
            Effect::Goad {
                what: ObjRef::Noted,
            } => Some("goad".to_string()),
            _ => None,
        };
        if let Some(verb) = action {
            return Some(format!(
                "{}, then {verb} each creature that had {} put on it this way",
                effect(mode, first),
                counters_phrase(&Amount::Fixed(1), *kind)
            ));
        }
    }
    None
}

pub(super) fn damage_and_payments(mode: &Mode, v: &[Effect]) -> Option<String> {
    if let [Effect::MeasureExcess { damage, only }, next, rest @ ..] = v {
        let hit = effect(mode, damage);
        let what = if only.is_some() {
            "excess damage dealt to that creature this way"
        } else {
            "excess damage dealt this way"
        };
        match next {
            Effect::CreateToken { .. } | Effect::CreateTappedToken { .. } => {
                let create =
                    effect(mode, next).replace("n:X|", &format!("eq:the amount of {what}|"));
                return Some(format!("{hit}. {}", capitalize(&create)));
            }
            Effect::ApplyAll { effects, .. }
                if rest.is_empty()
                    && matches!(effects.first(),Some(ContinuousEffect::ModifyPTBy{power,..}) if power.amount==Amount::X) =>
            {
                return Some(format!(
                    "{hit}. {}, where X is the amount of {what}",
                    capitalize(&effect(mode, next))
                ));
            }
            Effect::GainLife { .. } => {
                return Some(format!("{hit}. You gain life equal to the {what}"));
            }
            Effect::If { then, .. } if matches!(then.as_ref(), Effect::Discover(Amount::X)) => {
                return Some(format!(
                    "{hit}. If excess damage was dealt this way, discover X, where X is the amount of {what}"
                ));
            }
            Effect::If { then, .. } => {
                return Some(format!(
                    "{hit}. If excess damage was dealt this way, {}",
                    effect(mode, then)
                ));
            }
            Effect::AddMana { mana, .. } if matches!(rest, [Effect::Lasting { .. }]) => {
                return Some(format!(
                    "{hit}. If the creature the opponent controls is dealt excess damage this way, add that much {}. Until end of turn, you don't lose unspent red mana as steps and phases end",
                    mana.symbol()
                ));
            }
            _ => {}
        }
    }
    // D-1322. Two draw instructions, the second for a commander.
    if let [
        Effect::Note(sac),
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(all),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then: first,
        },
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(bonus),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then: extra,
        },
    ] = v
        && all.is_empty()
        && bonus.as_slice()
            == [Selector {
                commander: Some(true),
                ..Selector::default()
            }]
        && let Effect::SacrificeChoice {
            who: PlayerRef::You,
            cards,
            amount: Some(Amount::Fixed(1)),
            up_to: true,
            greatest_mana_value: false,
        } = sac.as_ref()
        && cards.as_slice()
            == [Selector {
                types: alloc::vec![CardType::Creature, CardType::Planeswalker],
                other: true,
                ..Selector::default()
            }]
        && matches!(
            first.as_ref(),
            Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::Fixed(2)
            }
        )
        && matches!(
            extra.as_ref(),
            Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::Fixed(1)
            }
        )
    {
        return Some("you may sacrifice another creature or planeswalker. If you do, draw two cards, then draw another card if the sacrificed permanent was a commander".into());
    }
    if let [
        Effect::Note(batch),
        Effect::LoseLife {
            who,
            amount:
                Amount::IfAtLeast {
                    test,
                    at_least: 1,
                    then: 0,
                    otherwise,
                },
        },
    ] = v
        && matches!(
            batch.as_ref(),
            Effect::Discard { .. } | Effect::EachPlayer(EachPlayerAction::Discard(_))
        )
        && let Amount::PerPlayer(inner) = test.as_ref()
        && let Amount::Noted(cards) = inner.as_ref()
        && let [card] = cards.as_slice()
        && card.owner == Who::You
    {
        let mut card = card.clone();
        card.owner = Who::Any;
        let kind = with_article(&card_words(&card, false));
        return Some(format!(
            "{}, then {} who didn't discard {kind} this way loses {otherwise} life",
            effect(mode, batch),
            player(mode, *who)
        ));
    }
    if let [
        Effect::Note(batch),
        Effect::Draw {
            who: PlayerRef::You,
            amount: Amount::Noted(cards),
        },
    ] = v
        && cards.is_empty()
        && let Effect::SacrificeChoice {
            who: PlayerRef::You,
            cards,
            amount: None,
            up_to: true,
            greatest_mana_value: false,
        } = batch.as_ref()
    {
        if cards.as_slice()
            == [Selector {
                types: alloc::vec![CardType::Creature],
                other: true,
                ..Default::default()
            }]
        {
            return Some(
                "you may sacrifice any number of other creatures. If you do, draw that many cards"
                    .into(),
            );
        }
        return Some(format!(
            "{}, then draw that many cards",
            effect(mode, batch)
        ));
    }
    if let [
        Effect::Note(moved),
        Effect::LoseLife {
            who: PlayerRef::You,
            amount: Amount::Noted(cards),
        },
    ] = v
        && matches!(**moved, Effect::LinkedGroupToHands)
        && cards.is_empty()
    {
        return Some(format!(
            "{} and you lose that much life",
            effect(mode, moved)
        ));
    }
    if let [
        Effect::Note(moved),
        Effect::Draw {
            who,
            amount: Amount::Noted(cards),
        },
    ] = v
        && cards.is_empty()
        && matches!(moved.as_ref(),Effect::MoveAll{from:CardZone::Hand,to:CardDest::LibraryBottom,
                    shuffle:false,random_bottom:false,controller:None,stat:None,whose,cards} if whose==who && cards.is_empty())
    {
        return Some(if *who == PlayerRef::You {
            "put the cards in your hand on the bottom of your library in any order, then draw that many cards".into()
        } else {
            format!(
                "{} puts the cards in their hand on the bottom of their library in any order, then draws that many cards",
                player(mode, *who)
            )
        });
    }
    // D-785. The two target slots remain distinct and
    // only the second action is optional.
    if let [
        Effect::Exile {
            what: ObjRef::Target(0),
        },
        Effect::If {
            test:
                test @ Condition::SpellWasCast {
                    main_phase: true, ..
                },
            then,
        },
    ] = v
        && matches!(then.as_ref(),Effect::May(inner) if matches!(inner.as_ref(),Effect::Exile{what:ObjRef::Target(1)}))
        && matches!(mode.groups.as_slice(),[g] if g.first==0 && g.min==1 && g.count==2)
        && let [a, b] = mode.targets.as_slice()
        && a == b
    {
        return Some(format!(
            "exile {}. {}, you may exile up to one other {}",
            target_filter(a),
            capitalize(&condition(test)),
            target_filter(b)
        ));
    }
    None
}

pub(super) fn destruction_and_rewards(mode: &Mode, v: &[Effect]) -> Option<String> {
    if let [Effect::Note(batch), create] = v
        && matches!(batch.as_ref(), Effect::DestroyAll(_))
        && let Some(token) = create.token_per_noted_permanent()
    {
        return Some(format!(
            "{}. For each permanent destroyed this way, its controller creates {TOKEN}one|{token}{TOKEN}",
            effect(mode, batch)
        ));
    }
    if let [
        Effect::Note(batch),
        Effect::GainLife {
            who: PlayerRef::You,
            amount: Amount::Noted(cards),
        },
    ] = v
        && cards.as_slice()
            == [Selector {
                controller: Who::You,
                ..Selector::default()
            }]
        && let Effect::DestroyAll(filter) = batch.as_ref()
    {
        let kind = if filter.types == [CardType::Creature] {
            "creatures"
        } else {
            "permanents"
        };
        return Some(format!(
            "{}. You gain life equal to the number of {kind} you controlled that were destroyed this way",
            effect(mode, batch)
        ));
    }
    // D-723. Only permanents actually destroyed count.
    if let [
        Effect::Note(batch),
        Effect::Draw {
            who: PlayerRef::You,
            amount: Amount::Noted(cards),
        },
    ] = v
        && cards.is_empty()
        && let Effect::CantBeRegenerated(inner) = batch.as_ref()
        && let Effect::DestroyAll(filter) = inner.as_ref()
    {
        let kind = if filter.types == [CardType::Creature] {
            "creature"
        } else {
            "permanent"
        };
        return Some(format!(
            "{}. Draw a card for each {kind} destroyed this way",
            effect(mode, batch)
        ));
    }
    // D-1854. Destroy the original set, without selecting again.
    if let [Effect::Note(group), Effect::DestroyAll(filter)] = v
        && *filter
            == (Selector {
                noted: Some(true),
                ..Selector::default()
            })
        && let Effect::ApplyAll {
            affected,
            effects,
            until_end_of_turn: true,
        } = group.as_ref()
        && affected.types == [CardType::Creature]
        && effects.as_slice() == [ContinuousEffect::LoseAllAbilities]
    {
        return Some(format!(
            "each {} loses all abilities until end of turn. Destroy those creatures",
            selector(affected, false)
        ));
    }
    // D-2802. A mandatory control payment, not a reflexive trigger.
    if let [
        Effect::Note(first),
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(cards),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then,
        },
    ] = v
        && cards.is_empty()
        && matches!(first.as_ref(), Effect::GiveControlToTriggeringPlayer)
    {
        return Some(format!(
            "{}. If they do, {}",
            effect(mode, first),
            effect(mode, then)
        ));
    }
    // D-1114. The check reads the final damage recipients.
    if let [
        Effect::Note(first),
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(cards),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then,
        },
    ] = v
        && matches!(first.as_ref(), Effect::DealDamage { .. })
        && let [s] = cards.as_slice()
        && let [kind] = s.subtypes.as_slice()
        && *s
            == (Selector {
                subtypes: s.subtypes.clone(),
                ..Selector::default()
            })
    {
        return Some(format!(
            "{}. If {} is dealt damage this way, {}",
            effect(mode, first),
            with_article(kind),
            effect(mode, then)
        ));
    }
    // D-2804. Test the mandatory sacrifice as a payment.
    if let [
        Effect::Note(first),
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(cards),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then,
        },
    ] = v
        && cards.is_empty()
        && matches!(
            first.as_ref(),
            Effect::Sacrifice {
                who: PlayerRef::You,
                amount: Amount::Fixed(1),
                ..
            }
        )
        && matches!(
            then.as_ref(),
            Effect::CreateToken { .. } | Effect::CreateTappedToken { .. }
        )
    {
        return Some(format!(
            "{}. If you do, {}",
            effect(mode, first),
            effect(mode, then)
        ));
    }
    // D-745. "You" is the player who sacrificed it, even
    // if an opponent owns the card in their graveyard.
    if let [
        Effect::Note(first),
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(cards),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then,
        },
    ] = v
        && cards.as_slice()
            == [Selector {
                controller: Who::You,
                ..Selector::default()
            }]
        && matches!(
            first.as_ref(),
            Effect::EachPlayer(EachPlayerAction::SacrificeCreature(_))
                | Effect::Sacrifice { .. }
                | Effect::SacrificeChoice { .. }
        )
    {
        return Some(format!(
            "{}. If you sacrificed a permanent this way, {}",
            effect(mode, first),
            effect(mode, then)
        ));
    }
    None
}
