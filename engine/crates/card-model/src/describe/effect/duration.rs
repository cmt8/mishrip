//! Lasting changes, control and delayed abilities.

use super::super::{
    DELAYED, LASTING, amount, continuous, continuous_parts, counters_phrase, join, keyword_list,
    num, obj, player, selector, shared_keyword_names, target, target_group_subject,
};
use super::effect;
use crate::{
    Amount, CardType, ContinuousEffect, DelayWindow, Effect, Measure, Mode, ObjRef, PlayerRef,
    Selector, SharedKeyword, TargetFilter, TargetRef,
};
use alloc::format;
use alloc::string::{String, ToString};

pub(super) fn combat_or_control(
    mode: &Mode,
    e: &Effect,
    abilities: &[u16],
    about: &Option<ObjRef>,
) -> String {
    let name = match about {
        Some(ObjRef::Noted) => "each of those permanents".to_string(),
        Some(o) => obj(mode, *o),
        None => String::new(),
    };
    let rules = abilities
        .iter()
        .map(|i| format!("{LASTING}{i}|{name}{LASTING}"))
        .collect();
    let duration = if matches!(e, Effect::SourceControlLasting { .. }) {
        crate::EffectBoundary::WhileYouControlSource.text()
    } else {
        "this combat".into()
    };
    format!("{} {duration}", join(rules, "and"))
}

#[allow(
    clippy::too_many_arguments,
    reason = "Preserve the field order of the matched instruction."
)]
pub(super) fn lasting(
    mode: &Mode,
    abilities: &[u16],
    about: &Option<ObjRef>,
    until_end_of_turn: &bool,
    until_your_next_turn: &bool,
    until_your_turn_begins: &bool,
    until_your_next_end_step: &bool,
    while_source: &bool,
) -> String {
    let duration = if matches!(about, Some(ObjRef::Target(_)))
        && !*while_source
        && !*until_end_of_turn
        && !*until_your_next_turn
        && !*until_your_turn_begins
        && !*until_your_next_end_step
    {
        "fixed:"
    } else {
        ""
    };
    let noted = *about == Some(ObjRef::Noted);
    let about = about.map(|r| obj(mode, r)).unwrap_or_default();
    let parts = abilities
        .iter()
        .map(|i| format!("{LASTING}{duration}{i}|{about}{LASTING}"))
        .collect();
    if *until_your_next_end_step {
        return format!("until your next end step, {}", join(parts, "and"));
    }
    // (Printed: "Until your next turn, you may cast sorcery spells as though they
    // had flash.")
    if *until_your_turn_begins {
        return format!("until your next turn, {}", join(parts, "and"));
    }
    // (Printed: "Until the end of your next turn, you may play those cards.")
    if *until_your_next_turn {
        return format!("until the end of your next turn, {}", join(parts, "and"));
    }
    // D-898. Put the shared duration before both the play
    // permission and replacement. Keep "this turn" with a
    // specified subject, e.g. a creature attacking as though
    // it didn't have defender (D-273, D-109).
    if *until_end_of_turn && abilities.len() > 1 && about.is_empty() {
        return format!("until end of turn, {}", join(parts, "and"));
    }
    let turn = if *until_end_of_turn {
        " this turn"
    } else if noted {
        // (D-103: each card for as long as it stays where the effect put it.)
        " for as long as they remain there"
    } else {
        ""
    };
    format!("{}{turn}", join(parts, "and"))
}

pub(super) fn exchange_control(mode: &Mode, first: &ObjRef, second: &ObjRef) -> String {
    if let (ObjRef::Target(i), ObjRef::Target(j)) = (*first, *second)
        && let Some(g) = mode.group_of(i as usize)
        && g.first == i
        && g.count == 2
        && i.checked_add(1) == Some(j)
        && mode.targets.get(i as usize).is_some()
    {
        format!("exchange control of {}", target_group_subject(mode, g))
    } else {
        format!(
            "exchange control of {} and {}",
            obj(mode, *first),
            obj(mode, *second)
        )
    }
}

pub(super) fn gain_control(mode: &Mode, what: &ObjRef, until_end_of_turn: &bool) -> String {
    format!(
        "gain control of {}{}",
        obj(mode, *what),
        if *until_end_of_turn {
            " until end of turn"
        } else {
            ""
        }
    )
}

pub(super) fn gain_control_all(affected: &Selector, until_end_of_turn: &bool) -> String {
    format!(
        "gain control of all {}{}",
        selector(affected, true),
        if *until_end_of_turn {
            " until end of turn"
        } else {
            ""
        }
    )
}

pub(super) fn apply(
    mode: &Mode,
    what: &ObjRef,
    effects: &[ContinuousEffect],
    until_end_of_turn: &bool,
) -> String {
    let duration = if *until_end_of_turn {
        " until end of turn"
    } else {
        ""
    };
    let who = obj(mode, *what);
    if let [ContinuousEffect::TriplePT { power, toughness }] = effects {
        let stat = match (power, toughness) {
            (true, false) => "power",
            (false, true) => "toughness",
            _ => "power and toughness",
        };
        return format!("triple the {stat} of {who}{duration}");
    }
    // D-558. Keep "where X is its power" after both
    // grants so it cannot absorb the duration or a keyword.
    if let [ContinuousEffect::ModifyPTBy { power, toughness }, rest @ ..] = effects
        && matches!(rest, [] | [ContinuousEffect::AddKeywords(_)])
        && [&power.amount, &toughness.amount]
            .into_iter()
            .any(|a| matches!(a, Amount::OfTarget { .. } | Amount::EnteringStatDifference))
        && let Some((stats, n)) = continuous_parts(&effects[..1], false, false, Some((mode, *what)))
            .split_once(", where ")
    {
        let grant = match rest {
            [ContinuousEffect::AddKeywords(ks)] => {
                format!("gains {} and ", join(keyword_list(ks), "and"))
            }
            _ => String::new(),
        };
        return format!("{who} {grant}{stats}{duration}, where {n}");
    }
    format!(
        "{who} {}{duration}",
        continuous_parts(effects, false, false, Some((mode, *what)))
    )
}

pub(super) fn apply_all(
    affected: &Selector,
    effects: &[ContinuousEffect],
    until_end_of_turn: &bool,
) -> String {
    format!(
        "{} {}{}",
        selector(affected, true),
        continuous(effects, true),
        if *until_end_of_turn {
            " until end of turn"
        } else {
            ""
        }
    )
}

pub(super) fn share_keywords(
    from_graveyard: &bool,
    self_only: &bool,
    listed: &[SharedKeyword],
) -> String {
    let names = shared_keyword_names(listed);
    let Some((first, rest)) = names.split_first() else {
        return String::new();
    };
    let grant = if *self_only {
        "this permanent gains"
    } else {
        "creatures you control gain"
    };
    let from = if *from_graveyard {
        "a creature card in your graveyard"
    } else {
        "a creature you control"
    };
    let mut line = format!("{grant} {first} until end of turn if {from} has {first}");
    if !rest.is_empty() {
        line.push_str(&format!(
            ". The same is true for {}",
            join(rest.to_vec(), "and")
        ));
    }
    line
}

#[allow(
    clippy::too_many_arguments,
    reason = "Preserve the field order of the matched instruction."
)]
pub(super) fn delayed_trigger(
    mode: &Mode,
    ability: &u16,
    window: &DelayWindow,
    much: &Option<Amount>,
    objects: &Option<ObjRef>,
    one: &bool,
    every_time: &bool,
    player: &Option<PlayerRef>,
) -> String {
    let when = match (window, every_time) {
        (DelayWindow::Reflexive, _)
            if objects.is_none()
                && matches!(much, Some(Amount::Noted(v)) if v.as_slice()==[Selector{not_types:alloc::vec![CardType::Land],..Selector::default()}]) =>
        {
            "reflexive:you discard one or more nonland cards this way"
        }
        (DelayWindow::Reflexive, _)
            if objects.is_none()
                && matches!(much, Some(Amount::NotedTotal(Measure::ManaValue))) =>
        {
            "reflexive:you discard a card this way"
        }
        (DelayWindow::Reflexive, _)
            if *one && matches!(much, Some(Amount::NotedTotal(Measure::ManaValue))) =>
        {
            "reflexive:you exile a card this way"
        }
        (DelayWindow::ReflexiveSearch, _) => "reflexive:you search your library this way",
        (DelayWindow::ReflexiveEquipment, _) => {
            "reflexive:you put one or more Equipment onto the battlefield this way"
        }
        (
            DelayWindow::CollectEvidenceX
            | DelayWindow::PaidModes { .. }
            | DelayWindow::Reflexive
            | DelayWindow::PaidX(_)
            | DelayWindow::ReflexiveCounter(_)
            | DelayWindow::ReflexiveTokens { .. },
            _,
        ) => "reflexive",
        // CR 603.7b: every time, for the stated duration (D-106).
        (DelayWindow::ThroughNextTurn, _) if player.is_some() => "until-defender-turn-end",
        (DelayWindow::ThroughNextTurn, _) => "until-next-turn-end",
        (DelayWindow::UntilYourTurn, _) => "until-your-turn",
        (DelayWindow::ThisTurn, true) => "every-this-turn",
        (DelayWindow::ThisCombat, _) => "every-this-combat",
        (DelayWindow::Next, true) => "every-game",
        (DelayWindow::NextTurn, true) => "every-next-turn",
        (DelayWindow::Next, false) => "next",
        (DelayWindow::ThisTurn, false) => "this-turn",
        (DelayWindow::NextTurn, false) => "next-turn",
    };
    // What "that much" of the delayed ability is.
    let much = match much {
        Some(Amount::NotedTotal(Measure::Toughness))
            if objects.is_none() && *window == DelayWindow::Reflexive =>
        {
            "the sacrificed creature's toughness".to_string()
        }
        Some(Amount::NotedTotal(Measure::ManaValue))
            if (*one || objects.is_none()) && *window == DelayWindow::Reflexive =>
        {
            "that card's mana value".to_string()
        }
        Some(Amount::OfTarget {
            slot,
            what: Measure::ManaValue,
        }) if matches!(
            mode.targets.get(*slot as usize),
            Some(TargetFilter::Spell | TargetFilter::SpellMatching(_))
        ) =>
        {
            "that spell's mana value".to_string()
        }
        Some(a) => amount(a),
        None => String::new(),
    };
    // Whom it is about: "it" (one object), "those cards", or nothing.
    let about = match (objects, one) {
        (None, _) => "",
        (Some(_), true) => "it",
        (Some(_), false) => "them",
    };
    let subject = match (objects, window, every_time) {
        (Some(ObjRef::This), DelayWindow::ThisTurn, false) => "|this permanent".into(),
        (Some(ObjRef::Target(i)), DelayWindow::ThisTurn, false) => {
            format!("|{}", target(mode, TargetRef::Target(*i)))
        }
        _ => String::new(),
    };
    let marker = format!("{LASTING}{ability}|{DELAYED}{when}|{much}|{about}{subject}{LASTING}");
    if let DelayWindow::ReflexiveTokens { token, count } = window {
        let create = Effect::CreateToken {
            token: token.clone(),
            count: Amount::Fixed(*count),
            who: PlayerRef::You,
        };
        return format!("{}. {marker}", effect(mode, &create));
    }
    if let DelayWindow::ReflexiveCounter(kind) = window {
        return format!(
            "put {} on this permanent. {marker}",
            counters_phrase(&Amount::Fixed(1), *kind)
        );
    }
    if let DelayWindow::PaidModes { color, max } = window {
        return format!(
            "you may pay {} up to {} times. {marker}",
            crate::ManaType::from_color(*color).symbol(),
            num(u32::from(*max))
        );
    }
    if *window == DelayWindow::CollectEvidenceX {
        return format!("collect evidence X. {marker}");
    }
    if let DelayWindow::PaidX(color) = window {
        let payment = match color {
            Some(c) => format!("any amount of {}", crate::ManaType::from_color(*c).symbol()),
            None => "{X}".into(),
        };
        return format!("pay {payment}. {marker}");
    }
    // "Choose target creature. Whenever that creature …": the target is named
    // first (D-106: what the ability is about, `ObjFilter::Remembered`).
    if *every_time && let Some(PlayerRef::Target(i)) = player {
        return format!("choose {}. {marker}", target(mode, TargetRef::Target(*i)));
    }
    match objects {
        // D-1024. Name a bare activation's target before
        // the future event. Other instructions may already
        // have named that slot (D-276).
        Some(ObjRef::Target(i))
            if *every_time
                || (*window == DelayWindow::ThisTurn
                    && matches!(mode.effect, Effect::DelayedTrigger { .. })
                    && matches!(
                        mode.targets.as_slice(),
                        [TargetFilter::Creature | TargetFilter::Permanent(_)]
                    )) =>
        {
            format!("choose {}. {marker}", target(mode, TargetRef::Target(*i)))
        }
        _ => marker,
    }
}

pub(super) fn cant_be_regenerated(mode: &Mode, inner: &Effect) -> String {
    format!(
        "{}. {} can't be regenerated",
        effect(mode, inner),
        if matches!(
            *inner,
            Effect::DestroyAll(_)
                | Effect::DestroyByCombatHistory(_)
                | Effect::DestroyMatching { .. }
        ) {
            "They"
        } else {
            "It"
        }
    )
}

pub(super) fn player_lasting(mode: &Mode, who: &PlayerRef, abilities: &[u16]) -> String {
    let first = if *who == PlayerRef::TriggeringPlayer {
        "defending player".to_string()
    } else {
        player(mode, *who)
    };
    if let [i] = abilities {
        return format!("{LASTING}{i}|player:{first}{LASTING} this turn");
    }
    let parts = abilities
        .iter()
        .enumerate()
        .map(|(j, i)| {
            let subject = if j == 0 {
                first.as_str()
            } else {
                "that player"
            };
            format!("{LASTING}{i}|player:{subject}{LASTING}")
        })
        .collect();
    format!("until end of turn, {}", join(parts, "and"))
}
