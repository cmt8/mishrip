//! Searching and looking at a portion of the library.

use super::super::{
    amount, card_list, counter, dest, join, lead, mana_value, num, ordinal, player, possessive,
    quantity, selector, with_article,
};
use crate::{
    Amount, CardDest, CardSelectionRule, CardZone, EntryCounterBonus, ExilePlay, Mode, Picker,
    PlayerRef, Selector, Take, Who,
};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[allow(
    clippy::too_many_arguments,
    reason = "Preserve the field order of the matched instruction."
)]
pub(super) fn dig_until(
    mode: &Mode,
    who: &PlayerRef,
    until: &[Selector],
    share_target_type: &bool,
    share_dying_creature_type: &bool,
    gain_control: &bool,
    count: &Amount,
    on_decline: &Option<CardDest>,
    found_to: &CardDest,
    rest_to: &CardDest,
    rest_random: &bool,
    shuffle: &bool,
) -> String {
    let p = player(mode, *who);
    let you = p == "you";
    let (reveals, their) = if you {
        ("reveal", "your")
    } else {
        ("reveals", "their")
    };
    let they = if you { "you" } else { "they" };
    let n = amount(count);
    let one = n == "1";
    let what = if *share_dying_creature_type {
        "a creature card that shares a creature type with it".into()
    } else if *share_target_type {
        "a permanent card that shares a card type with that permanent".into()
    } else if one {
        with_article(&card_list(until, false))
    } else {
        format!("{n} {}", card_list(until, true))
    };
    // "Reveal cards …" (you), "each opponent reveals cards …".
    let subject = if you { String::new() } else { format!("{p} ") };
    if *gain_control && *who == PlayerRef::TriggeringPlayer {
        return format!(
            "{p} reveals cards from the top of their library until they reveal {what}. Put that card onto the battlefield under your control. That player puts the rest of the revealed cards into their graveyard"
        );
    }
    if matches!(who, PlayerRef::Target(_)) && *rest_to == CardDest::Graveyard {
        let then = if *gain_control {
            "Put that card onto the battlefield tapped under your control and the rest into their graveyard"
        } else {
            "That player puts all cards revealed this way into their graveyard"
        };
        return format!(
            "{p} reveals cards from the top of their library until they reveal {what}. {then}"
        );
    }
    if let Some(other) = on_decline {
        let offer = if one {
            "You may put that card"
        } else {
            "Put any number of those cards"
        };
        let mut text = format!(
            "reveal cards from the top of your library until you reveal {what}. {offer} {}",
            dest(*found_to, their)
        );
        if *other == CardDest::Hand {
            text.push_str(". If you don't, put it into your hand");
        }
        if *shuffle {
            text.push_str(". Then shuffle");
        } else {
            text.push_str(". Put the rest on the bottom of your library in a random order");
        }
        return text;
    }
    let mut t = format!(
        "{subject}{reveals} cards from the top of {their} library until {they} reveal {what}. {} {} {}",
        if *share_target_type {
            "They put"
        } else {
            "Put"
        },
        if one { "that card" } else { "those cards" },
        dest(*found_to, their)
    );
    if found_to == rest_to {
        t = format!(
            "{subject}{reveals} cards from the top of {their} library until {they} reveal {what}. Put all cards revealed this way {}",
            dest(*found_to, their)
        );
    } else {
        t.push_str(&format!(" and the rest {}", dest(*rest_to, their)));
        if *rest_random {
            t.push_str(" in a random order");
        } else if matches!(rest_to, CardDest::LibraryTop | CardDest::LibraryBottom) {
            t.push_str(" in any order");
        }
    }
    if *shuffle {
        t.push_str(", then shuffle");
    }
    t
}

#[allow(
    clippy::too_many_arguments,
    reason = "Preserve the field order of the matched instruction."
)]
pub(super) fn private_dig(
    mode: &Mode,
    library: &PlayerRef,
    count: &Amount,
    choose_one: &bool,
    choose_multiple: &Option<u32>,
    permission: &ExilePlay,
    source_controller: &bool,
    rest_to_graveyard: &bool,
    ordered_bottom: &bool,
) -> String {
    if let Some(kind) = permission.requires_control
        && let Amount::Fixed(n) = count
    {
        let (look, pronoun) = if *n == 1 {
            (
                "look at the top card of your library and exile it face down".into(),
                "it",
            )
        } else {
            (
                format!(
                    "look at the top {} cards of your library and exile them face down",
                    num(*n)
                ),
                "them",
            )
        };
        return format!(
            "{look}. While exiled, you may look at {pronoun} and may play {pronoun} if you control {}",
            with_article(kind.name())
        );
    }
    if *ordered_bottom
        && permission.creature_only
        && let Amount::Fixed(n) = count
    {
        let look=match n {
                    1=>"look at the top card of your library and exile it face down".into(),
                    2=>"look at the top two cards of your library, exile one face down and put the other on the bottom".into(),
                    _=>format!("look at the top {} cards of your library, exile one face down and put the rest on the bottom in any order",num(*n)),
                };
        return format!(
            "{look}. For as long as that card remains exiled, you may look at it and you may cast it if it's a creature spell"
        );
    }
    let owner = player(mode, *library);
    let what = if *choose_one || *count == Amount::Fixed(1) {
        "that card for as long as it remains exiled"
    } else {
        "those cards for as long as they remain exiled"
    };
    let verb = if permission.cast_only { "cast" } else { "play" };
    let payment = match permission.spend {
        crate::ExileSpend::AnyColor => {
            " You may spend mana as though it were mana of any color to cast a spell this way."
        }
        crate::ExileSpend::AnyType => {
            " You may spend mana as though it were mana of any type to cast a spell this way."
        }
        crate::ExileSpend::Normal => "",
    };
    let take = choose_multiple.or(choose_one.then_some(1));
    let action = match (take, count) {
        (Some(1), Amount::Fixed(1)) => {
            format!("look at the top card of {owner}'s library and exile it face down")
        }
        (Some(n), Amount::Fixed(total)) => {
            let rest = if *rest_to_graveyard {
                "the rest into their graveyard"
            } else if total.saturating_sub(n) == 1 {
                "the other on the bottom of that library"
            } else {
                "the rest on the bottom of that library in a random order"
            };
            format!(
                "look at the top {} cards of {owner}'s library, exile {} of them face down, then put {rest}",
                num(*total),
                num(n)
            )
        }
        (_, Amount::Fixed(1)) => format!("the top card of {owner}'s library is exiled face down"),
        (_, Amount::Fixed(n)) => format!(
            "the top {} cards of {owner}'s library are exiled face down",
            num(*n)
        ),
        _ => format!(
            "{owner} exiles the top {} cards of their library face down",
            amount(count)
        ),
    };
    if *source_controller {
        let payment = payment.replace("You may", "They may");
        format!(
            "that creature's controller looks at the top card of {owner}'s library and exiles it face down. They may look at and {verb} {what}.{payment}"
        )
    } else {
        format!("{action}. You may look at and {verb} {what}.{payment}")
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Preserve the field order of the matched instruction."
)]
pub(super) fn choose_across_players(
    mode: &Mode,
    who: &PlayerRef,
    from: &CardZone,
    cards: &[Selector],
    count: &Amount,
    must: &bool,
    to: &CardDest,
    by: &Picker,
    from_all: &bool,
    gain_control: &bool,
) -> String {
    let owner = player(mode, *who);
    let chooser = match by {
        Picker::DefendingPlayer => "defending player".into(),
        Picker::Player(r) => player(mode, *r),
        _ => owner.clone(),
    };
    let one = *count == Amount::Fixed(1);
    let noun = |plural: bool| {
        if *from == CardZone::Graveyard {
            card_list(cards, plural)
        } else if cards.is_empty() {
            if plural {
                "permanents".into()
            } else {
                "permanent".into()
            }
        } else {
            join(cards.iter().map(|s| selector(s, plural)).collect(), "or")
        }
    };
    let mut what = quantity(count, &noun(false), &noun(true));
    if !must && !one {
        what = format!("up to {what}");
    }
    if *from == CardZone::Graveyard
        && *from_all
        && *gain_control
        && (*must || !one)
        && *to == (CardDest::Battlefield { tapped: false })
        && matches!(cards,[s] if *s==(Selector{types:alloc::vec![crate::CardType::Creature],noted:Some(true),..Default::default()}))
    {
        let zone = if one { "a graveyard" } else { "graveyards" };
        let count = quantity(count, "creature card", "creature cards");
        let limit = if *must { "" } else { "up to " };
        return format!(
            "return {limit}{count} put into {zone} this way to the battlefield under your control"
        );
    }
    if *from == CardZone::Graveyard {
        let zone = if *from_all {
            if one {
                "a graveyard".to_string()
            } else {
                "graveyards".to_string()
            }
        } else if *by == Picker::Owner && *who != PlayerRef::You {
            "their graveyard".to_string()
        } else {
            format!("{} graveyard", possessive(&owner))
        };
        what.push_str(&format!(" from {zone}"));
    } else if !*from_all && cards.iter().all(|s| s.controller == Who::Any) {
        if *by == Picker::Owner {
            what.push_str(if *who == PlayerRef::You {
                " you control"
            } else {
                " they control"
            });
        } else {
            what.push_str(&format!(" {owner} controls"));
        }
    }
    let optional = !*must && one;
    let (verb, place) = match to {
        CardDest::Exile => ("exile", String::new()),
        to => (
            "put",
            format!(
                " {}",
                dest(*to, if one { "its owner's" } else { "their owners'" })
            ),
        ),
    };
    let action = if optional {
        format!("{chooser} may {verb}")
    } else if chooser == "you" {
        verb.to_string()
    } else {
        format!("{chooser} {verb}s")
    };
    let control = if *gain_control {
        " under your control"
    } else {
        ""
    };
    format!("{action} {what}{place}{control}")
}

#[allow(
    clippy::too_many_arguments,
    reason = "Preserve the field order of the matched instruction."
)]
pub(super) fn choose_cards(
    mode: &Mode,
    who: &PlayerRef,
    from: &CardZone,
    cards: &[Selector],
    count: &Amount,
    must: &bool,
    to: &CardDest,
    reveal: &bool,
    shuffle: &bool,
    optional: &bool,
    share_land_type: &bool,
    selection: &Option<CardSelectionRule>,
    search_also: &[CardZone],
) -> String {
    let who = player(mode, *who);
    let you = who == "you";
    let their = if you { "your" } else { "their" };
    let n = match count {
        Amount::Fixed(k) => num(*k),
        Amount::Noted(set) if set.is_empty() && *from == CardZone::Library => "that many".into(),
        a => amount(a),
    };
    let one = *count == Amount::Fixed(1);
    let noun = if *selection == Some(crate::CardSelectionRule::DistinctAuraWithinEnteringManaValue)
    {
        "Aura card with mana value less than or equal to that permanent's mana value and a different name from each Aura you control".into()
    } else if *selection == Some(crate::CardSelectionRule::SharesCreatureTypeWithSacrifice)
        && let [s] = cards
    {
        format!(
            "creature card{} that shares a creature type with the sacrificed creature",
            mana_value(s)
        )
    } else if *selection == Some(crate::CardSelectionRule::SharesColorWithPermanent)
        && let [s] = cards
    {
        format!(
            "card that shares a color with {}",
            with_article(&selector(s, false))
        )
    } else if *from == CardZone::Battlefield {
        let parts: Vec<String> = cards.iter().map(|s| selector(s, !one)).collect();
        if parts.is_empty() {
            if one { "permanent" } else { "permanents" }.to_string()
        } else {
            join(parts, "or")
        }
    } else if you
        && one
        && *from == CardZone::Graveyard
        && let [s] = cards
        && s.noted == Some(false)
        && s.controller == Who::You
        && !s.other
    {
        let kind = Selector {
            noted: None,
            controller: Who::Any,
            ..s.clone()
        };
        format!("another {}", card_list(&[kind], false))
    } else if you && *from == CardZone::Hand {
        // CR 400.3. "From your hand" establishes ownership.
        card_list(cards, !one).replace(" you own", "")
    } else {
        card_list(cards, !one)
    };
    if let Some(
        crate::CardSelectionRule::DivideDistinct(choose)
        | crate::CardSelectionRule::DivideDistinctLands(choose),
    ) = selection
    {
        let rest = if matches!(
            selection,
            Some(crate::CardSelectionRule::DivideDistinctLands(_))
        ) {
            "onto the battlefield tapped"
        } else {
            "into your hand"
        };
        let how_many = num(*choose);
        let chosen = if *choose == 1 { "card" } else { "cards" };
        return format!(
            "search your library for up to {n} {noun} with different names and reveal them. An opponent chooses {how_many} of those cards. Put the chosen {chosen} into your graveyard and the rest {rest}. Then shuffle"
        );
    }
    if *selection == Some(crate::CardSelectionRule::GiveOneLand) {
        return format!(
            "each opponent may search their library for up to {n} {noun}. They put one of the cards they found onto the battlefield tapped under your control and the rest onto the battlefield tapped under their control. Then each player who searched this way shuffles"
        );
    }
    if *selection == Some(crate::CardSelectionRule::DividePair) {
        return format!(
            "you may search your library for exactly two {noun} with different names. If you do, reveal them. An opponent chooses one of them. Put the chosen card into your hand and the other into your graveyard, then shuffle"
        );
    }
    // An amount that is itself a phrase ("the number of those cards") is not a
    // number to put before a noun: "a number of cards equal to the number of …".
    let what = match (one, *must) {
        (true, _) => with_article(&noun),
        (false, false)
            if you
                && *from == CardZone::Graveyard
                && matches!(selection, Some(crate::CardSelectionRule::TotalManaValue(_)))
                && matches!(count,Amount::CardsIn{zone:CardZone::Graveyard,cards:filter} if filter==cards) =>
        {
            format!("any number of {noun}")
        }
        (false, false)
            if you
                && *from == CardZone::Graveyard
                && *selection == Some(crate::CardSelectionRule::DifferentNames)
                && matches!(count,Amount::InGraveyards{cards:filter,what:crate::GraveyardProperty::Names} if filter==cards) =>
        {
            format!("any number of {noun}")
        }
        (false, false)
            if you
                && *from == CardZone::Library
                && search_also.is_empty()
                && *count == Amount::LibraryOf(PlayerRef::You) =>
        {
            format!("any number of {noun}")
        }
        (false, true) if n.starts_with("the ") => {
            format!("a number of {noun} equal to {n}")
        }
        (false, false) if n.starts_with("the ") => {
            format!("up to a number of {noun} equal to {n}")
        }
        (false, true) => format!("{n} {noun}"),
        (false, false) => format!("up to {n} {noun}"),
    };
    let what = if let Some(crate::CardSelectionRule::TotalManaValue(limit)) = selection {
        format!("{what} with total mana value {limit} or less")
    } else if *selection == Some(crate::CardSelectionRule::DifferentNames) {
        format!("{what} with different names")
    } else if *share_land_type {
        format!("{what} that share a land type")
    } else {
        what
    };
    let what = if *selection == Some(crate::CardSelectionRule::OnePerFilter) {
        let conjunction = if *from == CardZone::Hand {
            "and/or"
        } else {
            "and"
        };
        join(
            cards
                .iter()
                .map(|s| with_article(&card_list(core::slice::from_ref(s), false)))
                .collect(),
            conjunction,
        )
    } else {
        what
    };
    let it = if one { "it" } else { "them" };
    let s = |base: &str| {
        if you {
            base.to_string()
        } else if base.ends_with("ch") || base.ends_with("sh") {
            format!("{base}es")
        } else {
            format!("{base}s")
        }
    };
    if let Some(crate::CardSelectionRule::LibraryBelow(n)) = selection {
        return format!(
            "search your library for a card, then shuffle and put that card {} from the top",
            ordinal(n.saturating_add(1))
        );
    }
    if let Some(crate::CardSelectionRule::HandIfControl(kind)) = selection {
        return format!(
            "search your library for an artifact card, reveal it, then shuffle. Put that card into your hand if you control {}. Otherwise, put that card on top of your library",
            with_article(kind.name())
        );
    }
    if *selection == Some(crate::CardSelectionRule::HandOrArtifact) {
        return "search your library for a card. If it's an artifact card, you may put it onto the battlefield. Otherwise, put that card into your hand. Then shuffle".into();
    }
    // CR 701.24b: "search, shuffle, then put the card on top" shuffles before the
    // found cards are placed (the engine does so for a search that puts cards
    // into the same library).
    let shuffle_first = *shuffle
        && *from == CardZone::Library
        && matches!(to, CardDest::LibraryTop | CardDest::LibraryBottom);
    let that = if one { "that card" } else { "those cards" };
    let mut out = match from {
        CardZone::Library if !search_also.is_empty() => {
            let zones = match search_also {
                [CardZone::Hand] => "hand and/or library",
                [CardZone::Graveyard] => "library and/or graveyard",
                _ => "library, hand, and/or graveyard",
            };
            let show = if *reveal { ", reveal it," } else { "" };
            return format!(
                "search your {zones} for {what}{show} and put it {}. If you search your library this way, shuffle",
                dest(*to, "your")
            );
        }
        CardZone::Library if *optional => {
            let mut t = format!("{who} may search {their} library for {what}");
            if *reveal {
                t.push_str(&format!(", reveal {it}"));
            }
            if shuffle_first {
                t.push_str(&format!(
                    ", then shuffle and put {that} {}",
                    dest(*to, their)
                ));
            } else if *to != CardDest::Stay {
                t.push_str(&format!(", put {it} {}", dest(*to, their)));
            }
            t
        }
        // Choosing among cards found before: no new search.
        CardZone::Library if !cards.is_empty() && cards.iter().all(|c| c.noted == Some(true)) => {
            if shuffle_first {
                lead(
                    &who,
                    &format!(
                        "{}, then {} {what} {}",
                        s("shuffle"),
                        s("put"),
                        dest(*to, their)
                    ),
                )
            } else {
                lead(&who, &format!("{} {what} {}", s("put"), dest(*to, their)))
            }
        }
        CardZone::Library => {
            let mut t = lead(&who, &format!("{} {their} library for {what}", s("search")));
            if *reveal {
                t.push_str(&format!(", {} {it}", s("reveal")));
            }
            if shuffle_first {
                t.push_str(&format!(
                    ", then {} and {} {that} {}",
                    s("shuffle"),
                    s("put"),
                    dest(*to, their)
                ));
            } else if *to != CardDest::Stay {
                t.push_str(&format!(", {} {it} {}", s("put"), dest(*to, their)));
                if *selection == Some(crate::CardSelectionRule::HandOrGraveyard) {
                    t.push_str(" or graveyard");
                } else if *selection
                    == Some(crate::CardSelectionRule::DistinctAuraWithinEnteringManaValue)
                {
                    t.push_str(" attached to this permanent");
                } else if *selection == Some(crate::CardSelectionRule::AttachEquipmentAfterEntry) {
                    t.push_str(", attach it to a creature you control");
                }
            }
            t
        }
        CardZone::Exile => {
            if you
                && one
                && *must
                && *to == CardDest::Hand
                && let [s] = cards
                && s.only_counter_test()
                && s.counters[0].min == 1
                && s.counters[0].max.is_none()
            {
                let marker = with_article(&format!("{} counter", counter(s.counters[0].kind)));
                return format!("put a card you own with {marker} on it from exile into your hand");
            }
            let ownership = if you { "you own" } else { "they own" };
            let rest = format!(
                "{what} {ownership} from among face-up cards in exile {}",
                dest(*to, their)
            );
            if you && one && !must && *to == CardDest::Hand {
                format!(
                    "you may choose a face-up {noun} you own in exile. Put that card into your hand"
                )
            } else if *must {
                lead(&who, &format!("{} {rest}", s("put")))
            } else {
                format!("{who} may put {rest}")
            }
        }
        CardZone::Command => {
            let rest = format!("{what} from the command zone {}", dest(*to, their));
            if *must {
                lead(&who, &format!("{} {rest}", s("put")))
            } else {
                format!("{who} may put {rest}")
            }
        }
        CardZone::Hand | CardZone::Graveyard => {
            let zone = if *from == CardZone::Hand && !search_also.is_empty() {
                if one {
                    "hand or graveyard"
                } else {
                    "hand and/or graveyard"
                }
            } else if *from == CardZone::Hand {
                "hand"
            } else {
                "graveyard"
            };
            let attached = if *selection == Some(crate::CardSelectionRule::AttachToSource) {
                " attached to this permanent"
            } else {
                ""
            };
            let rest = format!("{what} from {their} {zone} {}{attached}", dest(*to, their));
            let mut t = if *must {
                lead(&who, &format!("{} {rest}", s("put")))
            } else {
                format!("{who} may put {rest}")
            };
            if *reveal {
                t.push_str(" (revealed)");
            }
            t
        }
        CardZone::Battlefield
            if *selection == Some(crate::CardSelectionRule::ExileUntilSourceLeaves) =>
        {
            format!(
                "you may exile any number of {noun} until this permanent leaves the battlefield"
            )
        }
        CardZone::Battlefield => {
            let rest = format!("{what} {}", dest(*to, "its owner's"));
            if *must {
                lead(&who, &format!("{} {rest}", s("put")))
            } else {
                format!("{who} may put {rest}")
            }
        }
    };
    if *shuffle && !shuffle_first {
        let verb = if *optional {
            "shuffle".to_string()
        } else {
            s("shuffle")
        };
        out.push_str(&format!(", then {verb}"));
    }
    out
}

#[allow(
    clippy::too_many_arguments,
    reason = "Preserve the field order of the matched instruction."
)]
pub(super) fn dig(
    mode: &Mode,
    attach_equipment: &bool,
    entry_counters: &Option<EntryCounterBonus>,
    who: &PlayerRef,
    count: &Amount,
    reveal: &bool,
    take: &Take,
    cards: &[Selector],
    to: &CardDest,
    reveal_taken: &bool,
    rest: &CardDest,
    rest_random: &bool,
) -> String {
    if *rest == CardDest::Hand
        && *take == Take::UpTo(1)
        && *count == Amount::Fixed(1)
        && *who == PlayerRef::You
        && !*reveal
        && !cards.is_empty()
        && matches!(to, CardDest::Battlefield { .. })
    {
        return format!(
            "look at the top card of your library. If it's {}, you may put it {}. Otherwise, put it into your hand",
            with_article(&card_list(cards, false)),
            dest(*to, "your")
        );
    }
    if *rest == CardDest::Stay
        && *take == Take::UpTo(1)
        && *count == Amount::Fixed(1)
        && !cards.is_empty()
    {
        let show = if *reveal_taken { "reveal it and " } else { "" };
        return format!(
            "look at the top card of your library. If it's {}, you may {show}put it {}",
            with_article(&card_list(cards, false)),
            dest(*to, "your")
        );
    }
    // The effect's controller looks and chooses, whoever's library it is. ("Each
    // player reveals …" has nothing to choose.)
    let each = matches!(who, PlayerRef::Each | PlayerRef::EachOpponent);
    let owner = player(mode, *who);
    // Nothing for the effect's controller to decide: every card that qualifies goes
    // one way, the rest the other (and is not put back in an order of their
    // choosing). Then the library's player is the one who reveals and puts them —
    // and controls what they put onto the battlefield (CR 110.2a).
    let rest_unordered = *rest_random
        || *count == Amount::Fixed(1)
        || !matches!(rest, CardDest::LibraryTop | CardDest::LibraryBottom);
    let theirs = *take == Take::All && rest_unordered && !(*reveal_taken && !*reveal);
    let (who, their) = match (owner.as_str(), each || theirs) {
        ("you", _) => ("you".to_string(), "your".to_string()),
        (_, true) => (owner.clone(), "their".to_string()),
        (_, false) => ("you".to_string(), format!("{owner}'s")),
    };
    let you = who == "you";
    let their = their.as_str();
    let n = match count {
        Amount::Fixed(k) => num(*k),
        a => amount(a),
    };
    let look = match (*reveal, you) {
        (true, true) => "reveal",
        (true, false) => "reveals",
        (false, true) => "look at",
        (false, false) => "looks at",
    };
    let top = match count {
        Amount::Fixed(1) => format!("the top card of {their} library"),
        Amount::Fixed(_) | Amount::X => format!("the top {n} cards of {their} library"),
        Amount::TriggeringAmount => {
            format!("that many cards from the top of {their} library")
        }
        _ => format!("a number of cards from the top of {their} library equal to {n}"),
    };
    let noun = |plural: bool| card_list(cards, plural);
    let shown = if *reveal_taken && !*reveal {
        "reveal "
    } else {
        ""
    };
    if *take == Take::Exactly(0) && *rest == CardDest::LibraryTop && !*rest_random && !*reveal {
        let looked = lead(&who, &format!("{look} {top}"));
        return if *count == Amount::Fixed(1) {
            looked
        } else {
            format!("{looked}, then put them back in any order")
        };
    }
    if *count == Amount::Fixed(1)
        && matches!(take, Take::Any | Take::UpTo(1))
        && *to == CardDest::LibraryBottom
        && *rest == CardDest::LibraryTop
        && !*reveal
        && !*reveal_taken
        && cards.is_empty()
        && you
    {
        return format!("look at {top}. You may put that card on the bottom of {their} library");
    }
    // What is taken, whether that is a choice, and what "it" is afterwards.
    let (may, things, pronoun) = match take {
        Take::OneThenLands => {
            return format!(
                "look at {top}. You may put one of them into your hand. Then put any number of land cards from among them onto the battlefield tapped and the rest into your graveyard"
            );
        }
        Take::OpponentPicksOne(kind) => {
            let marker = with_article(&format!("{} counter", counter(*kind)));
            return format!(
                "reveal {top}. An opponent chooses one of them. Put that card into your hand and exile the other with {marker} on it"
            );
        }
        Take::OneUnderYourControl => {
            return format!(
                "{owner} reveals the top X cards of their library. You may put a nonland permanent card with mana value X or less from among them onto the battlefield under your control. That player puts the rest on the bottom of their library in a random order"
            );
        }
        Take::MatchOrOptionalRest => {
            return format!(
                "reveal the top card of your library. If it's {}, put it into your hand. Otherwise, you may put it into your graveyard",
                with_article(&noun(false))
            );
        }
        Take::MatchOrBottom => {
            let where_to = if *to == CardDest::Hand {
                "into your hand"
            } else {
                "onto the battlefield"
            };
            return format!(
                "reveal the top card of your library. If it's {}, put it {where_to}. Otherwise, you may put that card on the bottom of your library",
                with_article(&noun(false))
            );
        }
        Take::AllIfCastOutsideHand { ordinary } => {
            let take = if *ordinary == 1 {
                "one card".to_string()
            } else {
                format!("{} cards", num(*ordinary))
            };
            return format!(
                "look at {top}. Put {take} into your hand and the rest on the bottom of your library in any order. If this spell was cast from anywhere other than your hand, put all those cards into your hand instead"
            );
        }
        Take::Variable { number, optional } => {
            let n = if **number == Amount::X {
                "X".into()
            } else {
                format!("({})", amount(number).trim_matches(['(', ')']))
            };
            let limit = if *optional { "up to " } else { "" };
            (*optional, format!("{limit}{n} {}", noun(true)), "them")
        }
        Take::Exactly(1) => (false, with_article(&noun(false)), "it"),
        Take::Exactly(k) => (false, format!("{} {}", num(*k), noun(true)), "them"),
        Take::UpTo(1) => (true, with_article(&noun(false)), "it"),
        Take::OneWithoutSharedCreatureType => (
            true,
            "a creature card that doesn't share a creature type with a creature you control".into(),
            "it",
        ),
        Take::UpTo(k) => (true, format!("up to {} {}", num(*k), noun(true)), "them"),
        Take::All => (false, format!("all {}", noun(true)), "them"),
        Take::Any | Take::AnyThenRest => (true, format!("any number of {}", noun(true)), "them"),
        Take::TotalManaValue(limit) => (
            false,
            format!(
                "any number of {} with total mana value {limit} or less",
                noun(true)
            ),
            "them",
        ),
        Take::OneOrBothAtX(threshold) => {
            let kinds = join(
                cards
                    .iter()
                    .map(|s| with_article(&card_list(core::slice::from_ref(s), false)))
                    .collect(),
                "and/or",
            );
            let first = lead(&who, &format!("{look} {top}"));
            return format!(
                "{first}. Choose {kinds} from among them. Put the chosen cards into your hand or, if X is {threshold} or more, you may put them all onto the battlefield instead. Put the rest on the bottom of your library in a random order"
            );
        }
        Take::OnePerKind => {
            let kinds = join(
                cards
                    .iter()
                    .map(|s| with_article(&card_list(core::slice::from_ref(s), false)))
                    .collect(),
                "and/or",
            );
            let first = lead(&who, &format!("{look} {top}"));
            let put = dest(*to, their);
            let choose = if *reveal {
                format!("put {kinds} from among them {put}")
            } else {
                format!("reveal {kinds} from among them and put those cards {put}")
            };
            let order = if *rest_random {
                " in a random order"
            } else if *rest == CardDest::LibraryBottom {
                " in any order"
            } else {
                ""
            };
            let rest = dest(*rest, their);
            return if each {
                format!(
                    "{first}. Each player may {choose}. Each player puts the rest {rest}{order}"
                )
            } else {
                format!("{first}. You may {choose}. Put the rest {rest}{order}")
            };
        }
    };
    let where_to = dest(*to, their);
    let taken = match (shown.is_empty(), may) {
        (true, true) if *to == CardDest::Exile => format!("you may exile {things} from among them"),
        (true, true) => format!("you may put {things} from among them {where_to}"),
        (true, false) if you => format!("put {things} from among them {where_to}"),
        (true, false) => format!("{who} puts {things} from among them {where_to}"),
        (false, true) => {
            format!("you may reveal {things} from among them and put {pronoun} {where_to}")
        }
        (false, false) => {
            format!("reveal {things} from among them and put {pronoun} {where_to}")
        }
    };
    if *attach_equipment {
        return format!(
            "{look} {top}. Then {taken}. If an Equipment enters this way, you may attach it to a creature you control. Put the rest {} in a random order",
            dest(*rest, their)
        );
    }
    if let Some(bonus) = entry_counters {
        let n = quantity(
            &Amount::Fixed(bonus.number),
            "additional +1/+1 counter",
            "additional +1/+1 counters",
        );
        return format!(
            "{look} {top}. Then {taken}. If that card has mana value {} or less, it enters with {n} on it. Put the rest {} in a random order",
            bonus.max_mana_value,
            dest(*rest, their)
        );
    }
    if *rest == CardDest::Stay {
        return format!("{}. Then {taken}", lead(&who, &format!("{look} {top}")));
    }
    format!(
        "{}. Then {taken}{} the rest {}{}",
        lead(&who, &format!("{look} {top}")),
        if may { ". Put" } else { " and" },
        dest(*rest, their),
        // The cards that go to a library are put there in an order their player
        // chooses (CR 401.4: the engine asks) unless the card says random.
        if *rest_random {
            " in a random order"
        } else if !rest_unordered {
            " in any order"
        } else {
            ""
        }
    )
}
