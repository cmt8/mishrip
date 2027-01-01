//! Linked choices, zones and objects in one instruction.

use super::super::super::{
    GRANTED, TOKEN, amount, capitalize, card_list, card_type, condition, counter_to,
    counters_phrase, join, num, obj, quantity, with_article,
};
use super::super::effect;
use crate::{
    Amount, CardDest, CardType, CardZone, ChoiceOf, Cmp, Condition, ContinuousEffect, CounterKind,
    Effect, Keyword, Measure, Mode, ObjRef, OfChosen, PlayerRef, Selector, TargetFilter,
};
use alloc::format;
use alloc::string::{String, ToString};

pub(super) fn linked_objects(mode: &Mode, e: &Effect, v: &[Effect]) -> Option<String> {
    if let [
        Effect::Draw {
            who: PlayerRef::You,
            amount:
                Amount::OfTarget {
                    slot: 0,
                    what: Measure::ManaValue,
                },
        },
        Effect::ChooseOpponent(crate::OpponentAction::GainControlOfTarget),
    ] = v
    {
        return Some(format!(
            "draw cards equal to the mana value of {}. An opponent gains control of that permanent",
            obj(mode, ObjRef::Target(0))
        ));
    }
    if let Some(kinds) = e.opposing_destruction_choices() {
        let choices = join(
            kinds.iter().map(|t| with_article(card_type(*t))).collect(),
            "or",
        );
        return Some(format!(
            "for each opponent, choose {choices} that player controls. Destroy the chosen permanents"
        ));
    }
    // CR 110.2a, 611.2c. Haste applies to the new group.
    if let [
        Effect::Note(first),
        Effect::Apply {
            what: ObjRef::Noted,
            effects,
            until_end_of_turn: true,
        },
    ] = v
        && let Effect::PutInto {
            what: ObjRef::Noted,
            to: CardDest::Battlefield { tapped: false },
            controller: None,
            shuffle: false,
            counters,
            entering,
            transformed: false,
            below: 0,
        } = &**first
        && counters.is_empty()
        && entering.is_empty()
        && matches!(effects.as_slice(), [ContinuousEffect::AddKeywords(keys)] if keys == &[Keyword::Haste])
    {
        return Some("return those cards to the battlefield under their owners' control. Those permanents gain haste until end of turn".into());
    }
    if let [
        Effect::Note(first),
        Effect::PlayNow {
            from: crate::PlaySource::Objects(ObjRef::Noted),
            cast_only: true,
            free: true,
            optional: true,
            count: Some(1),
            spells,
        },
    ] = v
        && spells.is_empty()
        && let Effect::CounterTo {
            what,
            to: CardDest::Exile,
        } = **first
    {
        return Some(format!(
            "{}, then you may cast it without paying its mana cost",
            counter_to(mode, what, CardDest::Exile, "")
        ));
    }
    if mode.damage_before_graveyard_return() {
        let TargetFilter::CardInGraveyard { cards, .. } = &mode.targets[0] else {
            unreachable!()
        };
        let kinds = join(
            cards
                .types
                .iter()
                .map(|kind| match kind {
                    CardType::Creature => "creature".to_string(),
                    _ => "planeswalker".to_string(),
                })
                .collect(),
            "and/or",
        );
        return Some(format!(
            "choose any number of target {kinds} cards in graveyards. This spell deals damage to you equal to the total mana value of those cards. Put them onto the battlefield under your control"
        ));
    }
    if let [
        Effect::Note(search),
        Effect::BecomeCopy {
            recipient: None,
            what: ObjRef::Noted,
            except,
            keep_ability: false,
            until_end_of_turn: true,
        },
        Effect::Shuffle {
            who: PlayerRef::You,
        },
    ] = v
        && except.is_empty()
        && matches!(
            &**search,
            Effect::ChooseCards {
                from: CardZone::Library,
                to: CardDest::Graveyard,
                count: Amount::Fixed(1),
                shuffle: false,
                ..
            }
        )
    {
        return Some(format!(
            "{}. If you do, {} becomes a copy of that card until end of turn. Then shuffle",
            effect(mode, search),
            obj(mode, ObjRef::This)
        ));
    }
    if let [
        Effect::Note(first),
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(cards),
                    cmp: Cmp::Exactly,
                    n: 1,
                },
            then,
        },
    ] = v
        && cards.is_empty()
        && matches!(
            first.as_ref(),
            Effect::Dig {
                who: PlayerRef::You,
                to: CardDest::Hand,
                take: crate::Take::UpTo(1),
                note_revealed: false,
                ..
            }
        )
        && let Effect::Seq(steps) = then.as_ref()
        && let [
            make @ Effect::CreateToken { .. },
            flip @ Effect::Transform { .. },
        ] = steps.as_slice()
    {
        return Some(format!(
            "{}. If you put a card into your hand this way, {} and {}",
            effect(mode, first),
            effect(mode, make),
            effect(mode, flip)
        ));
    }
    if let [
        Effect::Note(_),
        Effect::IfElse {
            test:
                Condition::Compare {
                    amount: Amount::Noted(filters),
                    ..
                },
            ..
        },
    ] = v
        && let [filter] = filters.as_slice()
        && let [name] = filter.subtypes.as_slice()
        && let Some(kind) = crate::CreatureType::named(name)
        && *e == Effect::return_and_draw_for_subtype(kind)
    {
        return Some(format!(
            "exile {}, then return that card to the battlefield under its owner's control. If {} was exiled this way, draw a card",
            obj(mode, ObjRef::Target(0)),
            with_article(name)
        ));
    }
    None
}

pub(super) fn other_targets(mode: &Mode, v: &[Effect]) -> Option<String> {
    if let [
        Effect::DiscardHand {
            who: PlayerRef::TargetedPlayers,
            cards,
            reveal: false,
        },
        Effect::EachTarget(draw),
        Effect::Draw {
            who: PlayerRef::You,
            amount: Amount::Fixed(1),
        },
    ] = v
        && cards.is_empty()
        && mode.targets == [TargetFilter::Opponent]
        && mode.variable_targets() == Some(crate::VariableTargets::AnyNumber)
        && let Effect::Draw {
            who: PlayerRef::Target(0),
            amount,
        } = draw.as_ref()
    {
        return Some(format!(
            "any number of target opponents each discard their hands, then draw {}. Draw a card",
            quantity(amount, "card", "cards")
        ));
    }
    if matches!(
        v,
        [
            Effect::Tap {
                what: ObjRef::Target(0)
            },
            Effect::Untap {
                what: ObjRef::Target(1)
            }
        ]
    ) && matches!(mode.groups.as_slice(),[g] if g.first==0 && g.count==2 && g.min==2 && g.pair.is_none())
        && matches!(mode.targets.as_slice(),[first,second] if first==second)
    {
        return Some(format!(
            "tap {}, then untap another {}",
            obj(mode, ObjRef::Target(0)),
            obj(mode, ObjRef::Target(1))
        ));
    }
    if let [
        Effect::Note(first),
        Effect::SetX(value),
        Effect::PutCounters {
            what: ObjRef::Noted,
            kind,
            count: Amount::X,
        },
    ] = v
        && matches!(
            **first,
            Effect::CreateToken { .. } | Effect::CreateTappedToken { .. }
        )
    {
        return Some(format!(
            "{}. Put {} on each token created this way, where X is {}",
            effect(mode, first),
            counters_phrase(&Amount::X, *kind),
            amount(value)
        ));
    }
    if let [
        Effect::Note(first),
        Effect::MoveAll {
            from: CardZone::Graveyard,
            whose: PlayerRef::Each,
            cards,
            to: CardDest::Hand,
            shuffle: false,
            random_bottom: false,
            controller: None,
            stat: None,
        },
    ] = v
        && matches!(
            **first,
            Effect::Surveil {
                who: PlayerRef::You,
                ..
            }
        )
        && let [filter] = cards.as_slice()
        && filter.noted == Some(true)
    {
        let mut card = filter.clone();
        card.noted = None;
        return Some(format!(
            "{}. Return each {} put into your graveyard this way to your hand",
            effect(mode, first),
            card_list(core::slice::from_ref(&card), false)
        ));
    }
    if let [
        Effect::Note(first),
        Effect::Suspect {
            what: ObjRef::Noted,
            ..
        },
    ] = v
        && matches!(
            **first,
            Effect::CreateToken {
                count: Amount::Fixed(1),
                ..
            }
        )
    {
        return Some(format!("{} and suspect it", effect(mode, first)));
    }
    if let [
        Effect::Choose(ChoiceOf::Color),
        Effect::Note(first),
        Effect::CreateToken {
            token,
            count: Amount::Noted(group),
            who: PlayerRef::You,
        },
    ] = v
        && matches!(
            **first,
            Effect::ExileTop {
                who: PlayerRef::Target(0),
                count: Amount::X
            }
        )
        && group.as_slice()
            == [Selector {
                chosen: Some(OfChosen::Color),
                ..Selector::default()
            }]
    {
        return Some(format!(
            "choose a color, then {}. Create {TOKEN}one|{token}{TOKEN} for each card of the chosen color exiled this way",
            effect(mode, first)
        ));
    }
    if let Some(index) = mode.returning_attacker_grant() {
        return Some(format!(
            "return target creature card from your graveyard to the battlefield tapped and attacking. It gains {GRANTED}{index}{GRANTED}"
        ));
    }
    // D-1825. The last test considers the cards actually
    // put in hand, not all cards milled.
    if let [Effect::Note(mill), Effect::Note(take), after] = v
        && matches!(
            **mill,
            Effect::Mill {
                who: PlayerRef::You,
                ..
            }
        )
        && matches!(
            **take,
            Effect::RecoverMilled { .. } | Effect::RecoverAnyMilled(_)
        )
    {
        let test = match after {
            Effect::If {
                test:
                    Condition::Compare {
                        amount: Amount::Noted(cards),
                        cmp: Cmp::Exactly,
                        n: 0,
                    },
                then,
            } if cards.is_empty() => Some(format!(
                "If you put no cards into your hand this way, {}",
                effect(mode, then)
            )),
            Effect::If {
                test:
                    Condition::Compare {
                        amount: Amount::Noted(cards),
                        cmp: Cmp::AtLeast,
                        n: 1,
                    },
                then,
            } => Some(format!(
                "If you put {} into your hand this way, {}",
                with_article(&card_list(cards, false)),
                effect(mode, then)
            )),
            Effect::IfElse {
                test: test @ Condition::Control { .. },
                then,
                otherwise,
            } if let Effect::If {
                test:
                    Condition::Compare {
                        amount: Amount::Noted(cards),
                        cmp: Cmp::AtLeast,
                        n: 1,
                    },
                then: again,
            } = otherwise.as_ref()
                && then == again =>
            {
                Some(format!(
                    "{} or put {} into your hand this way, {}",
                    capitalize(&condition(test)),
                    with_article(&card_list(cards, false)),
                    effect(mode, then)
                ))
            }
            _ => None,
        };
        if let Some(test) = test {
            return Some(format!(
                "{}. {}. {test}",
                effect(mode, mill),
                capitalize(&effect(mode, take))
            ));
        }
    }
    None
}

pub(super) fn search_or_removal(mode: &Mode, e: &Effect, v: &[Effect]) -> Option<String> {
    if let Some((limit, tapped)) = e.matching_land_search_details() {
        let cards = quantity(&Amount::Fixed(limit), "basic land card", "basic land cards");
        let (verb, pronoun) = if limit == 1 {
            ("has", "it")
        } else {
            ("have", "them")
        };
        let tapped = if tapped { " tapped" } else { "" };
        return Some(format!(
            "choose a land you control. Search your library for up to {cards} that {verb} the same name as the chosen land, put {pronoun} onto the battlefield{tapped}, then shuffle"
        ));
    }
    if let Some(subtype) = e.defender_reanimate_type() {
        return Some(format!(
            "defending player chooses a nonlegendary creature card in your graveyard. Return that card to the battlefield with an additional +1/+1 counter on it. It is {} in addition to its other types",
            with_article(subtype.name())
        ));
    }
    if let Some(filter) = e.defender_return_filter() {
        let cards = core::slice::from_ref(filter);
        let what = quantity(
            &Amount::Fixed(1),
            &card_list(cards, false),
            &card_list(cards, true),
        );
        return Some(format!(
            "defending player chooses {what} in your graveyard. Return that card to your hand. This creature gets +X/+0 until end of turn, where X is that card's mana value"
        ));
    }
    if mode.chosen_graveyard_spell().is_some() && e == &mode.effect {
        return Some(format!(
            "{}, then choose an instant or sorcery card in your graveyard. You may cast that card this turn. If that spell would be put into your graveyard this turn, exile it instead",
            effect(mode, &v[0])
        ));
    }
    if mode.exile_discard_rule().is_some() {
        return Some("you may exile one of those cards from your graveyard. If you do, you may cast it this turn".into());
    }
    if matches!(v, [Effect::Note(_), Effect::ReturnDestroyedTargets]) {
        return Some("destroy up to three target creatures and/or other planeswalkers. Return each card put into a graveyard this way to the battlefield under your control".into());
    }
    if let Some(count) = mode.destroy_each_player_reward() {
        return Some(format!(
            "for each player, destroy up to one target creature that player controls. If a creature you controlled was destroyed this way, put {} on this permanent",
            counters_phrase(&Amount::Fixed(count), CounterKind::PlusOne)
        ));
    }
    if let [
        Effect::May(yes),
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(group),
                    cmp: Cmp::Exactly,
                    n: 0,
                },
            then: no,
        },
    ] = v
        && group.is_empty()
        && let Effect::Seq(parts) = yes.as_ref()
        && let [
            Effect::Note(control),
            Effect::Untap { what: ObjRef::This },
            Effect::Goad { what: ObjRef::This },
            rule @ Effect::Lasting {
                about: Some(ObjRef::This),
                until_end_of_turn: true,
                ..
            },
        ] = parts.as_slice()
        && matches!(control.as_ref(), Effect::LendToTriggeringPlayer)
    {
        return Some(format!(
            "you may {}. If you do, untap it, goad it, and {}. If you don't, {}",
            effect(mode, control),
            effect(mode, rule),
            effect(mode, no)
        ));
    }
    // CR 608.2c. Keep the individual payments in the program,
    // but describe the repeated instruction only once.
    if let [
        first @ Effect::OpponentsDiscardOrLose { cards: 1, life },
        rest @ ..,
    ] = v
        && rest.iter().all(|other| other == first)
    {
        let again = match rest.len() {
            0 => String::new(),
            1 => ". Repeat this process once more".into(),
            n => format!(". Repeat this process {} more times", num(n as u32)),
        };
        return Some(format!(
            "each opponent may discard a card. If they don't, they lose {life} life{again}"
        ));
    }
    None
}
