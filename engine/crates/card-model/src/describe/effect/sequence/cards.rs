//! Cards put into a new zone and played or returned from there.

use super::super::super::{
    amount, capitalize, card_list, card_type, condition, counters_phrase, delayed_objects, num,
    obj, selector, with_article,
};
use super::super::effect;
use crate::{
    Amount, CardDest, CardType, CardZone, Cmp, Condition, ContinuousEffect, Effect, Measure, Mode,
    ObjRef, PlaySource, PlayerRef, Selector,
};
use alloc::format;
use alloc::string::String;

pub(super) fn moving_cards(mode: &Mode, v: &[Effect]) -> Option<String> {
    // D-1211. One search followed by an assignment among its results.
    if let [
        Effect::Note(search),
        Effect::AssignFoundLand,
        Effect::Shuffle {
            who: PlayerRef::You,
        },
    ] = v
        && let Effect::ChooseCards { cards, count, .. } = search.as_ref()
    {
        let nouns = card_list(cards, true);
        let (limit, extra) = match count {
            Amount::IfAtLeast {
                test,
                at_least,
                then,
                otherwise,
            } => (
                num(*otherwise),
                format!(
                    ". If {} is {at_least} or more, search for up to {} instead",
                    amount(test),
                    num(*then)
                ),
            ),
            Amount::Fixed(n) => (num(*n), String::new()),
            other => (amount(other), String::new()),
        };
        return Some(format!(
            "search your library for up to {limit} {nouns}, reveal those cards, and put one onto the battlefield tapped and the rest into your hand. Then shuffle{extra}"
        ));
    }
    // D-1834. Only the exiled cards from this ability.
    if let [
        Effect::Note(first),
        Effect::ChooseCards {
            who: PlayerRef::You,
            from: CardZone::Exile,
            cards,
            count: Amount::Noted(n),
            must: false,
            to: CardDest::Battlefield { tapped: false },
            ..
        },
    ] = v
        && n.is_empty()
        && cards.iter().all(|s| s.noted == Some(true))
        && let Effect::ExileTop {
            who: PlayerRef::You,
            count: Amount::Fixed(limit),
        } = first.as_ref()
    {
        let mut filters = cards.clone();
        for card in &mut filters {
            card.noted = None;
        }
        let top = if *limit == 1 {
            "card".into()
        } else {
            format!("{} cards", num(*limit))
        };
        return Some(format!(
            "exile the top {top} of your library. You may put any number of {} from among them onto the battlefield",
            card_list(&filters, true)
        ));
    }
    // D-1210. The trigger controller chooses from the
    // damaged player's newly exiled cards.
    if let [
        Effect::Note(first),
        Effect::ChooseCards {
            who: PlayerRef::TriggeringPlayer,
            from: CardZone::Exile,
            cards,
            gain_control: true,
            ..
        },
    ] = v
        && let Effect::ExileTop {
            who: PlayerRef::TriggeringPlayer,
            count: Amount::Fixed(n),
        } = first.as_ref()
        && let [card] = cards.as_slice()
    {
        let mut kind = card.clone();
        kind.noted = None;
        let top = if *n == 1 {
            "card".into()
        } else {
            format!("{} cards", num(*n))
        };
        return Some(format!(
            "exile the top {top} of that player's library, then put {} from among them onto the battlefield under your control",
            with_article(&card_list(&[kind], false))
        ));
    }
    // D-1245. The second move replaces the remembered
    // object. Its result determines the following condition.
    if let [
        Effect::Note(exile),
        Effect::Note(arrival),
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
        && matches!(**exile, Effect::Exile { what: ObjRef::This })
        && matches!(
            **arrival,
            Effect::PutInto {
                what: ObjRef::Noted,
                transformed: true,
                to: CardDest::Battlefield { tapped: false },
                ..
            }
        )
    {
        let back = delayed_objects(&effect(mode, arrival), true);
        return Some(format!(
            "{}, then {back}. If it returns this way, {}",
            effect(mode, exile),
            effect(mode, then)
        ));
    }
    // D-1208. One target supplies both zones.
    if let [
        exile @ Effect::MoveAll {
            from: CardZone::Library,
            whose: PlayerRef::Target(a),
            to: CardDest::Exile,
            ..
        },
        Effect::MoveAll {
            from: CardZone::Hand,
            whose: PlayerRef::Target(b),
            cards,
            to: CardDest::LibraryTop,
            shuffle: true,
            ..
        },
    ] = v
        && a == b
        && cards.is_empty()
    {
        return Some(format!(
            "{}, then that player shuffles their hand into their library",
            effect(mode, exile)
        ));
    }
    // D-1037. A single search result remains available for
    // the hand instruction until it actually changes zones.
    if let [
        Effect::Note(search),
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(cards),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then,
        },
        Effect::MoveAll {
            from: CardZone::Library,
            whose: PlayerRef::You,
            cards: found,
            to: CardDest::Hand,
            shuffle: false,
            ..
        },
        Effect::Shuffle {
            who: PlayerRef::You,
        },
    ] = v
        && matches!(
            found.as_slice(),
            [Selector {
                noted: Some(true),
                ..
            }]
        )
        && cards.is_empty()
        && matches!(
            **search,
            Effect::ChooseCards {
                from: CardZone::Library,
                to: CardDest::Stay,
                ..
            }
        )
        && let Effect::If { test, then } = then.as_ref()
        && let Effect::May(put) = then.as_ref()
        && let Effect::PutInto {
            what: ObjRef::Noted,
            to: CardDest::Battlefield { tapped },
            ..
        } = put.as_ref()
    {
        let tapped = if *tapped { " tapped" } else { "" };
        return Some(format!(
            "{}. {}, you may put that card onto the battlefield{tapped}. If you don't, put it into your hand. Then shuffle",
            effect(mode, search),
            capitalize(&condition(test))
        ));
    }
    // D-941. Search criteria apply to the card. The cast is
    // mandatory if a found card can be cast.
    // D-1652. One target supplies a fixed mana value before
    // a separate delayed ability uses that same exiled card.
    if let [
        Effect::Note(moved),
        Effect::ApplyAll {
            affected,
            effects,
            until_end_of_turn: true,
        },
        later @ Effect::DelayedTrigger {
            objects: Some(ObjRef::Noted),
            one: true,
            ..
        },
    ] = v
        && matches!(
            moved.as_ref(),
            Effect::Exile {
                what: ObjRef::Target(_)
            }
        )
        && let [ContinuousEffect::ModifyPTBy { power, toughness }] = effects.as_slice()
        && !power.negative
        && power.amount == Amount::NotedTotal(Measure::ManaValue)
        && toughness.amount == Amount::Fixed(0)
    {
        return Some(format!(
            "{}. {} get +X/+0 until end of turn, where X is that card's mana value. {}",
            effect(mode, moved),
            capitalize(&selector(affected, true)),
            effect(mode, later)
        ));
    }
    None
}

pub(super) fn playing_cards(mode: &Mode, e: &Effect, v: &[Effect]) -> Option<String> {
    if let [
        Effect::Note(exile),
        Effect::PlayNow {
            from: PlaySource::Objects(ObjRef::Noted),
            cast_only: true,
            spells,
            free: true,
            optional: true,
            count: None,
        },
        Effect::PutInto {
            what: ObjRef::Noted,
            to: CardDest::Graveyard,
            ..
        },
    ] = v
        && matches!(
            **exile,
            Effect::ExileTop {
                who: PlayerRef::You,
                count: Amount::X
            }
        )
        && matches!(spells.as_slice(),[s] if *s==Selector {
            types:alloc::vec![CardType::Instant, CardType::Sorcery],
            mana_value_at_most: Some(alloc::boxed::Box::new(Amount::X)), ..Selector::default()
        })
    {
        return Some("exile the top X cards of your library. You may cast any number of instant and sorcery spells with mana value X or less from among them without paying their mana costs. Put the remaining cards into your graveyard".into());
    }
    if let [
        Effect::Note(exile),
        Effect::PlayNow {
            from: PlaySource::Objects(ObjRef::Noted),
            cast_only: true,
            spells,
            free: true,
            optional: true,
            count: None,
        },
    ] = v
        && matches!(
            **exile,
            Effect::ExileTop {
                who: PlayerRef::TriggeringPlayer,
                count: Amount::TriggeringAmount
            }
        )
        && matches!(spells.as_slice(),[s] if *s==Selector {
            mana_value_at_most: Some(alloc::boxed::Box::new(Amount::TriggeringAmount)), ..Selector::default()
        })
    {
        return Some("exile the top X cards of that player's library, where X is the damage dealt. You may cast any number of spells with mana value X or less from among those cards without paying their mana costs".into());
    }
    if let [
        Effect::Imprint(exile),
        Effect::PlayNow {
            from: PlaySource::ImprintedCopies,
            ..
        },
    ] = v
    {
        return Some(format!(
            "{}. Then copy each card exiled with this permanent. You may cast any number of the copies without paying their mana costs",
            effect(mode, exile)
        ));
    }
    if let [
        Effect::Note(search),
        Effect::PlayNow {
            from: PlaySource::Objects(ObjRef::Noted),
            cast_only: true,
            spells,
            free: true,
            optional: false,
            count: Some(1),
        },
        Effect::Shuffle {
            who: PlayerRef::You,
        },
    ] = v
        && spells.is_empty()
        && matches!(
            **search,
            Effect::ChooseCards {
                from: CardZone::Library,
                to: CardDest::Stay,
                ..
            }
        )
    {
        return Some(format!(
            "{} and cast that card without paying its mana cost. Then shuffle",
            effect(mode, search)
        ));
    }
    // D-590. Both selected objects move in the same event.
    if let [
        Effect::Note(exile),
        Effect::Note(search),
        Effect::PutInto {
            what: ObjRef::Noted,
            to: CardDest::Battlefield { tapped: false },
            controller: Some(PlayerRef::You),
            ..
        },
        Effect::Shuffle {
            who: PlayerRef::You,
        },
    ] = v
        && matches!(
            **exile,
            Effect::Exile {
                what: ObjRef::Target(_)
            }
        )
        && matches!(
            **search,
            Effect::ChooseCards {
                from: CardZone::Library,
                to: CardDest::Stay,
                ..
            }
        )
    {
        return Some(format!(
            "{}, then {}. Put both cards onto the battlefield under your control, then shuffle",
            effect(mode, exile),
            effect(mode, search)
        ));
    }
    // CR 608.2b. These instructions share one target.
    match v {
        [
            Effect::RemoveFromCombat { what: ObjRef::Host },
            Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::TappedByHostController(kind),
            },
        ] => {
            return Some(format!(
                "remove enchanted creature from combat. Then draw a card for each tapped {} its controller controls",
                card_type(*kind)
            ));
        }
        [
            Effect::RemoveFromCombat { what },
            Effect::Untap { what: next },
        ] if what == next => {
            return Some(format!(
                "remove {} from combat and untap it",
                obj(mode, *what)
            ));
        }
        [
            Effect::Untap { what },
            Effect::RemoveFromCombat { what: next },
        ] if what == next => {
            return Some(format!(
                "untap {} and remove it from combat",
                obj(mode, *what)
            ));
        }
        _ => {}
    }
    if let Some((create, kind)) = e.life_token() {
        return Some(format!(
            "you may pay X life, where X is that spell's mana value. If you do, {} and put {} on it",
            effect(mode, create),
            counters_phrase(&Amount::X, kind)
        ));
    }
    None
}
