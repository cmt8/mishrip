//! Moving cards and permanents between zones.

use super::super::{
    card_list, continuous_parts, counters_phrase, dest, graveyard_return, join, obj, ordinal,
    player, possessive, selector, stat_comparison,
};
use crate::{
    Amount, CardDest, CardZone, ContinuousEffect, CounterKind, Mode, ObjRef, PlayerRef, Selector,
    StatComparison, TargetFilter, Who,
};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub(super) fn reanimate_aura(targeted: &bool, tapped: &bool) -> String {
    let change = if *targeted {
        "it becomes an Aura with"
    } else {
        "it loses “enchant creature card in a graveyard” and gains"
    };
    let card = if *targeted {
        "target creature card from a graveyard"
    } else {
        "enchanted creature card"
    };
    let tapped = if *tapped { " tapped" } else { "" };
    format!(
        "{change} “enchant creature put onto the battlefield with this Aura.” Put {card} onto the battlefield{tapped} under your control and attach this Aura to it. When this Aura leaves the battlefield, that creature's controller sacrifices it"
    )
}

pub(super) fn return_animated(mode: &Mode, at_x: &u32, power: &i32, toughness: &i32) -> String {
    let what = if let [TargetFilter::CardInGraveyard { cards, .. }] = mode.targets.as_slice() {
        let mut cards = cards.clone();
        cards.mana_value_at_most = None;
        card_list(&[cards], true).replace(" or ", " and/or ")
    } else {
        "cards".to_string()
    };
    format!(
        "return up to X target {what} each with mana value X or less from your graveyard to the battlefield. If X is {at_x} or more, those permanents are {power}/{toughness} creatures in addition to their other types"
    )
}

pub(super) fn return_all_with_changes(
    all_graveyards: &bool,
    entering: &[ContinuousEffect],
    counters: &Option<(CounterKind, u32)>,
) -> String {
    let mut text = if *all_graveyards {
        "put all creature cards from all graveyards onto the battlefield under your control"
    } else {
        "return all creature cards from your graveyard to the battlefield"
    }
    .to_string();
    if let Some((kind, n)) = counters {
        text.push_str(&format!(
            " with {} on each",
            counters_phrase(&Amount::Fixed(*n), *kind)
        ));
    }
    text.push_str(&format!(
        ". They {}",
        continuous_parts(entering, true, true, None)
    ));
    text
}

#[allow(
    clippy::too_many_arguments,
    reason = "Preserve the field order of the matched instruction."
)]
pub(super) fn put_into(
    mode: &Mode,
    what: &ObjRef,
    to: &CardDest,
    shuffle: &bool,
    controller: &Option<PlayerRef>,
    counters: &[(CounterKind, u32)],
    transformed: &bool,
    below: &u32,
    entering: &[ContinuousEffect],
) -> String {
    if mode.returns_attacking_damaged_player() {
        return format!(
            "put {} onto the battlefield under your control, tapped and attacking that player",
            obj(mode, *what)
        );
    }
    if *shuffle && *what == ObjRef::DiscardedCard {
        "shuffle this card from your graveyard into your library".into()
    } else if *shuffle {
        format!("shuffle {} into its owner's library", obj(mode, *what))
    } else {
        let under = match controller {
            None if *what == ObjRef::LinkedCreatures
                && matches!(to, CardDest::Battlefield { .. }) =>
            {
                " under their owners' control".to_string()
            }
            None if *what == ObjRef::TriggeringCard
                && matches!(to, CardDest::Battlefield { .. }) =>
            {
                " under its owner's control".to_string()
            }
            None => String::new(),
            Some(PlayerRef::You) => " under your control".to_string(),
            Some(PlayerRef::TriggeringController)
                if matches!(what, ObjRef::DepartedAura { .. }) =>
            {
                " under the control of the enchanted permanent's last controller".to_string()
            }
            Some(p) => format!(" under the control of {}", player(mode, *p)),
        };
        // CR 122.6: "with a +1/+1 counter on it".
        let single = matches!(
            what,
            ObjRef::Target(_)
                | ObjRef::Triggering
                | ObjRef::TriggeringCard
                | ObjRef::EventGraveyardCard
                | ObjRef::DiscardedCard
                | ObjRef::This
                | ObjRef::ThisCard
                | ObjRef::DepartedAura { .. }
        );
        let with = if counters.is_empty() {
            String::new()
        } else {
            let list: Vec<String> = counters
                .iter()
                .map(|(k, n)| counters_phrase(&Amount::Fixed(*n), *k))
                .collect();
            if *to == CardDest::Exile && matches!(what, ObjRef::Target(_)) {
                return format!(
                    "exile {} and put {} on it",
                    obj(mode, *what),
                    join(list, "and")
                );
            }
            format!(
                " with {} on {}",
                join(list, "and"),
                if single {
                    "it"
                } else if *what == ObjRef::LinkedCreatures {
                    "each of them"
                } else {
                    "those cards"
                }
            )
        };
        if *to == CardDest::Exile && *what == ObjRef::EventGraveyardCard {
            return format!("exile that card{with}");
        }
        if *to == CardDest::Exile && *what == ObjRef::DiscardedCard {
            return format!("exile it from its owner's graveyard{with}");
        }
        let transformed = if *transformed { " transformed" } else { "" };
        // CR 401.7: "second from the top".
        let place = match below {
            0 => dest(*to, "its owner's"),
            n => format!("into its owner's library {} from the top", ordinal(n + 1)),
        };
        let mut text = format!("put {} {place}{transformed}{under}{with}", obj(mode, *what));
        if !entering.is_empty() {
            let changes = continuous_parts(entering, false, true, None);
            text.push_str(&format!(
                ". Each permanent put onto the battlefield this way {changes}"
            ));
        }
        text
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "Preserve the field order of the matched instruction."
)]
pub(super) fn move_all(
    mode: &Mode,
    from: &CardZone,
    whose: &PlayerRef,
    cards: &[Selector],
    to: &CardDest,
    shuffle: &bool,
    random_bottom: &bool,
    controller: &Option<PlayerRef>,
    stat: &Option<Box<StatComparison>>,
) -> String {
    if *from == CardZone::Command
        && *to == (CardDest::Battlefield { tapped: false })
        && *whose == PlayerRef::Each
        && cards
            == [Selector {
                commander: Some(true),
                ..Selector::default()
            }]
        && *controller == Some(PlayerRef::You)
        && !*shuffle
        && !*random_bottom
        && stat.is_none()
    {
        return "put all commanders from the command zone onto the battlefield under your control"
            .into();
    }
    if *from == CardZone::Battlefield
        && *to == CardDest::Exile
        && *whose == PlayerRef::Each
        && let [s] = cards
        && let [first, group] = s.one_of.as_slice()
        && first.only_source
    {
        return format!("exile this permanent and all {}", selector(group, true));
    }
    if *random_bottom {
        return format!(
            "{} puts all the cards from their graveyard on the bottom of their library in a random order",
            player(mode, *whose)
        );
    }
    if *shuffle
        && *from == CardZone::Graveyard
        && *whose == PlayerRef::You
        && (cards.is_empty()
            || cards
                == [Selector {
                    controller: Who::You,
                    ..Selector::default()
                }])
        && *to == CardDest::LibraryTop
    {
        return "shuffle your graveyard into your library".into();
    }
    if *from == CardZone::Graveyard
        && !*shuffle
        && !*random_bottom
        && let Some(text) = graveyard_return(cards, *whose, *to, *controller)
    {
        return text;
    }
    let whose_text = match whose {
        PlayerRef::Each => String::new(),
        PlayerRef::You => "your".to_string(),
        other => format!("{}'s", player(mode, *other)),
    };
    let what = match from {
        CardZone::Battlefield => {
            let parts: Vec<String> = cards.iter().map(|s| selector(s, true)).collect();
            let list = if parts.is_empty() {
                "permanents".to_string()
            } else {
                join(parts, "and")
            };
            let mut group = match whose {
                PlayerRef::Each => format!("all {list}"),
                PlayerRef::You => format!("all {list} you control"),
                other => format!("all {list} {} controls", player(mode, *other)),
            };
            if let Some(test) = stat {
                group.push_str(&format!(" with {}", stat_comparison(test)));
            }
            group
        }
        zone => {
            let zone = match zone {
                CardZone::Library => "library",
                CardZone::Hand => "hand",
                _ => "graveyard",
            };
            // "All land cards from your graveyard": whose they are is the zone's.
            let list = if whose_text.is_empty() {
                card_list(cards, true)
            } else {
                card_list(cards, true)
                    .replace(" you own", "")
                    .replace(" an opponent owns", "")
            };
            if whose_text.is_empty() {
                format!("all {list} from all {zone}s")
            } else {
                format!("all {list} from {whose_text} {zone}")
            }
        }
    };
    let mut out = match to {
        CardDest::Hand => format!("return {what} to their owners' hands"),
        CardDest::Exile => format!("exile {what}"),
        CardDest::Battlefield { tapped: false } => {
            format!("put {what} onto the battlefield")
        }
        CardDest::Battlefield { tapped: true } => {
            format!("put {what} onto the battlefield tapped")
        }
        CardDest::BattlefieldWithCounters { .. }
        | CardDest::BattlefieldAttacking { .. }
        | CardDest::AttackDefenderOrWalker => format!("put {what} {}", dest(*to, "their")),
        CardDest::Graveyard => format!("put {what} into their owners' graveyards"),
        CardDest::LibraryTop if *shuffle => {
            format!("shuffle {what} into their owners' libraries")
        }
        CardDest::LibraryTop => format!("put {what} on top of their owners' libraries"),
        CardDest::LibraryBottom => {
            format!("put {what} on the bottom of their owners' libraries")
        }
        CardDest::Stay => format!("leave {what} where they are"),
    };
    if let Some(p) = controller {
        out.push_str(&format!(" under {} control", possessive(&player(mode, *p))));
    }
    if *shuffle && *to != CardDest::LibraryTop {
        out.push_str(", then those players shuffle");
    }
    out
}
