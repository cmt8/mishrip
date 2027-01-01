//! Drawing, discarding and moving cards to the library.

use super::super::{
    amount, card_list, discard_text, num, obj, player, quantity, verb, with_article,
};
use super::effect;
use crate::{
    Amount, Effect, HandShown, Measure, Mode, ObjRef, ParleyReward, Picker, PlayerRef, Selector,
    TargetFilter,
};
use alloc::format;
use alloc::string::{String, ToString};

pub(super) fn target_measure(mode: &Mode, e: &Effect, slot: &u8, what: &Measure) -> String {
    let action = if matches!(e, Effect::Draw { .. }) {
        "draw cards"
    } else {
        "you gain life"
    };
    let quantity = match what {
        Measure::Power => "power",
        Measure::Toughness => "toughness",
        Measure::ManaValue => "mana value",
        Measure::ColorCount => "number of colors",
    };
    format!(
        "{action} equal to the {quantity} of {}",
        obj(mode, ObjRef::Target(*slot))
    )
}

pub(super) fn draw(mode: &Mode, who: &PlayerRef, a: &Amount) -> String {
    let action = match who {
        PlayerRef::NotedControllers if mode.targets.len() == 1 && mode.groups.is_empty() => {
            "its controller draws".to_string()
        }
        PlayerRef::YouAndAttackedPlayers
        | PlayerRef::YouAndTriggeringPlayer
        | PlayerRef::NotedControllers => verb(&player(mode, *who), "draw", "draw"),
        _ => verb(&player(mode, *who), "draw", "draws"),
    };
    format!("{action} {}", quantity(a, "card", "cards"))
}

pub(super) fn exile_top(mode: &Mode, who: &PlayerRef, count: &Amount) -> String {
    let opponent = *who == PlayerRef::Target(0)
        && ((mode.targets == [TargetFilter::Opponent]
            && matches!(&mode.effect, Effect::ExileTop { .. }))
            || matches!(&mode.effect, Effect::Seq(steps) if steps.get(1)==Some(&Effect::ChooseExiledForPlay)));
    let whose = if opponent {
        "target opponent's"
    } else if *who == PlayerRef::You {
        "your"
    } else {
        "their"
    };
    let top = match count {
        Amount::Fixed(1) => format!("the top card of {whose} library"),
        Amount::Fixed(n) => format!("the top {} cards of {whose} library", num(*n)),
        Amount::X => format!("the top X cards of {whose} library"),
        Amount::TriggeringAmount => {
            format!("that many cards from the top of {whose} library")
        }
        a => format!(
            "cards from the top of {whose} library equal to {}",
            amount(a)
        ),
    };
    if opponent {
        format!("exile {top}")
    } else {
        format!("{} {top}", verb(&player(mode, *who), "exile", "exiles"))
    }
}

pub(super) fn discard(
    mode: &Mode,
    who: &PlayerRef,
    a: &Amount,
    cards: &[Selector],
    by: &Picker,
    shown: &HandShown,
    unless: &[Selector],
) -> String {
    let t = discard_text(mode, *who, a, cards, *by, *shown);
    if unless.is_empty() {
        t
    } else {
        // "Discard two cards unless you discard an artifact card."
        let they = if player(mode, *who) == "you" {
            "you"
        } else {
            "they"
        };
        format!(
            "{t} unless {they} discard {}",
            with_article(&card_list(unless, false))
        )
    }
}

pub(super) fn discard_hand(
    mode: &Mode,
    who: &PlayerRef,
    cards: &[Selector],
    reveal: &bool,
) -> String {
    let who = player(mode, *who);
    let their = if who == "you" { "your" } else { "their" };
    let discards = if cards.is_empty() {
        format!("{} {their} hand", verb(&who, "discard", "discards"))
    } else {
        format!(
            "{} all {}",
            verb(&who, "discard", "discards"),
            card_list(cards, true)
        )
    };
    if *reveal {
        // "Target player reveals their hand and discards all nonland cards."
        let rest = discards
            .strip_prefix(&format!("{who} "))
            .unwrap_or(&discards);
        format!(
            "{} {their} hand and {rest}",
            verb(&who, "reveal", "reveals")
        )
    } else {
        discards
    }
}

pub(super) fn parley(mode: &Mode, reward: &ParleyReward) -> String {
    let result = match reward {
        crate::ParleyReward::ManaAndLife(mana) => {
            format!("add {} and you gain 1 life", mana.symbol())
        }
        crate::ParleyReward::Investigate { .. } => "you investigate".into(),
        crate::ParleyReward::Token { .. } => format!("you {}", effect(mode, &reward.for_count(1))),
        crate::ParleyReward::Counter(_) => effect(mode, &reward.for_count(1)),
    };
    format!(
        "each player reveals the top card of their library. For each nonland card revealed this way, {result}. Then each player draws a card"
    )
}

pub(super) fn shuffle(mode: &Mode, who: &PlayerRef) -> String {
    format!(
        "{} {} library",
        verb(&player(mode, *who), "shuffle", "shuffles"),
        if player(mode, *who) == "you" {
            "your"
        } else {
            "their"
        }
    )
}

pub(super) fn draw_up_to(mode: &Mode, who: &PlayerRef, a: &Amount) -> String {
    format!(
        "{} draw up to {}",
        match player(mode, *who).as_str() {
            "you" => "you may".to_string(),
            other => format!("{other} may"),
        },
        match a {
            Amount::Fixed(1) => "one card".to_string(),
            Amount::Fixed(n) => format!("{} cards", num(*n)),
            a => format!("{} cards", amount(a)),
        }
    )
}

pub(super) fn shuffle_from_hand(cards: &[Selector], count: &Amount, must: &bool) -> String {
    let what = quantity(count, &card_list(cards, false), &card_list(cards, true));
    let n = if *must {
        String::new()
    } else {
        "up to ".to_string()
    };
    format!("shuffle {n}{what} from your hand into your library")
}
