//! Moving, removing, distributing and doubling counters.

use super::super::{
    capitalize, counter, counters_phrase, each_of, join, obj, player, quantity, selector, target,
};
use super::effect;
use crate::{
    Amount, Cmp, Condition, CounterKind, CounterQuantity, CounterRoute, CounterSubject, Effect,
    Mode, MoveCount, ObjRef, PlayerRef, Selector, TargetRef,
};
use alloc::format;
use alloc::string::{String, ToString};

pub(super) fn move_counters(
    mode: &Mode,
    route: &CounterRoute,
    kind: &Option<CounterKind>,
    count: &MoveCount,
) -> String {
    use crate::{CounterRoute, MoveCount};
    let amount = match (count, kind) {
        (MoveCount::One, Some(k)) => counters_phrase(&Amount::Fixed(1), *k),
        (MoveCount::One, None) => "a counter".into(),
        (MoveCount::EachMissing, _) => "a counter of each kind not on this permanent".into(),
        (MoveCount::OneOrMore, _) => "one or more counters".into(),
        (many, kind) => {
            let n = if *many == MoveCount::Any {
                "any number of"
            } else {
                "all"
            };
            let adjective = kind.map_or_else(String::new, |k| format!("{} ", counter(k)));
            format!("{n} {adjective}counters")
        }
    };
    let (from, to) = match route {
        CounterRoute::Between { from, to } => {
            let another = match to {
                ObjRef::Target(i) if mode.group_of(*i as usize).is_some_and(|g| g.first < *i) => {
                    "another "
                }
                _ => "",
            };
            (obj(mode, *from), format!("{another}{}", obj(mode, *to)))
        }
        CounterRoute::Gather { from, to } => {
            let group = if *count == MoveCount::All {
                "all"
            } else {
                "among"
            };
            (format!("{group} {}", selector(from, true)), obj(mode, *to))
        }
        CounterRoute::Distribute { from, to } => (obj(mode, *from), selector(to, true)),
    };
    format!("move {amount} from {from} onto {to}")
}

pub(super) fn remove_chosen_for_result(
    mode: &Mode,
    what: &Selector,
    exile_owner: &Option<PlayerRef>,
    kind: &CounterKind,
    then: &Effect,
) -> String {
    let amount = counters_phrase(&Amount::Fixed(1), *kind);
    if let Some(owner) = exile_owner {
        let reward = if let Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Outcome(crate::Outcome::CountersRemoved),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then: paid,
        } = then
            && let Effect::Seq(parts) = paid.as_ref()
        {
            format!(
                "If you do, {}",
                join(parts.iter().map(|e| effect(mode, e)).collect(), "and")
            )
        } else {
            capitalize(&effect(mode, then))
        };
        format!(
            "you may remove {amount} from a card {} owns in exile. {reward}",
            player(mode, *owner)
        )
    } else {
        format!(
            "you may remove {amount} from each of any number of {}. Then {}",
            selector(what, true),
            effect(mode, then)
        )
    }
}

pub(super) fn remove_counters(
    mode: &Mode,
    from: &CounterSubject,
    kind: &Option<CounterKind>,
    count: &Option<Amount>,
    up_to: &bool,
) -> String {
    use crate::CounterSubject;
    let amount = match (count, kind) {
        (None, None) if *up_to => "any number of counters".into(),
        (None, None) => "all counters".into(),
        (None, Some(k)) => format!("all {} counters", counter(*k)),
        (Some(n), Some(k)) => counters_phrase(n, *k),
        (Some(n), None) => quantity(n, "counter", "counters"),
    };
    let removal = match (*up_to, count) {
        (true, Some(Amount::Fixed(1))) => "you may remove",
        (true, None) => "remove",
        (true, _) => "remove up to",
        _ => "remove",
    };
    let from = match from {
        CounterSubject::Each(s) => format!("each {}", each_of(s)),
        CounterSubject::Object(r) => obj(mode, *r),
        CounterSubject::Target(i) => target(mode, TargetRef::Target(*i)),
        CounterSubject::Players(who) => player(mode, *who),
    };
    format!("{removal} {amount} from {from}")
}

pub(super) fn double_player_counters(
    mode: &Mode,
    who: &PlayerRef,
    kind: &Option<CounterKind>,
) -> String {
    let what = kind.map_or("each kind of counter".to_string(), |k| {
        format!("{} counters", counter(k))
    });
    let who = player(mode, *who);
    if who == "you" {
        format!("double the number of {what} you have")
    } else {
        format!("double the number of {what} {who} has")
    }
}

pub(super) fn put_counters_per_creature(what: &Selector, by: &CounterQuantity) -> String {
    use crate::CounterQuantity::*;
    let quantity = match by {
        PowerAboveBase => "the difference between that creature's power and its base power",
        Power => "that creature's power",
        Toughness => "that creature's toughness",
    };
    format!(
        "put a number of +1/+1 counters on each {} equal to {quantity}",
        each_of(what)
    )
}

pub(super) fn put_counters_all(
    mode: &Mode,
    what: &Selector,
    controller: &Option<u8>,
    by_target: &bool,
    kind: &CounterKind,
    count: &Amount,
) -> String {
    if *by_target && let Some(slot) = controller {
        return format!(
            "{} puts {} on each {} they control",
            target(mode, TargetRef::Target(*slot)),
            counters_phrase(count, *kind),
            each_of(what)
        );
    }
    let mut text = format!(
        "put {} on each {}",
        counters_phrase(count, *kind),
        each_of(what)
    );
    if let Some(slot) = controller {
        text.push_str(&format!(
            " {} controls",
            target(mode, TargetRef::Target(*slot))
        ));
    }
    text
}
