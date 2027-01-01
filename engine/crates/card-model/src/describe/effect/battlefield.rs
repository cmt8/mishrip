//! Damage, destruction, tapping and sacrifices.

use super::super::{
    amount, amount_of, card_type, each_of, join, num, obj, player, pluralize, selector, target,
    verb, with_article,
};
use crate::{
    Amount, Calc, CardType, DamageBy, KeepByType, KeepSome, Mode, ObjRef, PlayerRef,
    SameNameAction, Selector, TapAction, TargetRef, Who,
};
use alloc::format;
use alloc::string::{String, ToString};

pub(super) fn deal_damage(mode: &Mode, to: &TargetRef, a: &Amount, by: &DamageBy) -> String {
    let who = match by {
        DamageBy::This | DamageBy::ThisWithExcess => "this permanent".to_string(),
        DamageBy::Triggering => "it".to_string(),
        DamageBy::Target(i) | DamageBy::TramplingTarget(i) => target(mode, TargetRef::Target(*i)),
    };
    let to = match (by, to) {
        (DamageBy::This, TargetRef::AttackDestination) if !matches!(a, Amount::X) => {
            "the player or planeswalker that creature is attacking".to_string()
        }
        (DamageBy::Target(i), TargetRef::Target(j)) if i == j => "itself".to_string(),
        (DamageBy::Target(i), TargetRef::Target(j))
            if i.checked_add(1) == Some(*j)
                && mode
                    .group_of(*i as usize)
                    .is_some_and(|g| g.first == *i && g.count == 2 && g.min == 2) =>
        {
            format!("another {}", target(mode, *to))
        }
        _ => target(mode, *to),
    };
    if matches!(by, DamageBy::ThisWithExcess) {
        return format!(
            "{who} deals {} to {to}. Excess damage is dealt to that creature's controller instead",
            amount_of(a, "damage")
        );
    }
    if matches!(by, DamageBy::TramplingTarget(_)) {
        return format!(
            "{who} deals damage equal to its power to {to}. If the first creature has trample, excess damage is dealt to the second creature's controller instead"
        );
    }
    if let Amount::PerCardStillExiled(n) = a {
        return format!(
            "{who} deals {n} damage to {to} for each of those cards that are still exiled"
        );
    }
    if *by == DamageBy::This && *a == Amount::TriggeringPower {
        // D-442. The dealer and the creature supplying the power differ.
        format!("{who} deals damage equal to that creature's power to {to}")
    } else if a.per_player() {
        // D-115: "deals damage to each player equal to … that player controls".
        format!("{who} deals damage to {to} equal to {}", amount(a))
    } else {
        format!("{who} deals {} to {to}", amount_of(a, "damage"))
    }
}

pub(super) fn remove_with_same_name(
    mode: &Mode,
    other_type: &Option<CardType>,
    action: &SameNameAction,
) -> String {
    let (verb, end) = match action {
        crate::SameNameAction::ReanimateTapped => {
            return format!(
                "return {} and all other cards there with the same name to the battlefield tapped",
                obj(mode, ObjRef::Target(0))
            );
        }
        crate::SameNameAction::Recover => {
            return format!(
                "return {} and all other cards there with the same name to your hand",
                obj(mode, ObjRef::Target(0))
            );
        }
        crate::SameNameAction::Destroy => ("destroy", ""),
        crate::SameNameAction::Exile => ("exile", ""),
        crate::SameNameAction::ExileWithControllersTokens => {
            return format!(
                "exile {} and all tokens that player controls with the same name as that permanent",
                obj(mode, ObjRef::Target(0))
            );
        }
        crate::SameNameAction::ReturnToHand => ("return", " to their owners' hands"),
    };
    let group = other_type.map_or("permanent", card_type);
    format!(
        "{verb} {} and all other {} with the same name{end}",
        obj(mode, ObjRef::Target(0)),
        pluralize(group)
    )
}

pub(super) fn destroy_matching(
    mode: &Mode,
    what: &[Selector],
    attached_to_target: &Option<u8>,
) -> String {
    let cards = join(what.iter().map(|s| selector(s, true)).collect(), "and");
    match attached_to_target {
        Some(slot) => format!(
            "destroy all {cards} attached to {}",
            obj(mode, ObjRef::Target(*slot))
        ),
        None => format!("destroy all {cards}"),
    }
}

pub(super) fn damage_player_and_permanents(
    mode: &Mode,
    amount: &u32,
    planeswalkers: &bool,
    only_permanents: &bool,
) -> String {
    let target = player(mode, PlayerRef::Target(0));
    let each = if *planeswalkers {
        "each creature and planeswalker"
    } else {
        "each creature"
    };
    if *only_permanents {
        format!("this permanent deals {amount} damage to {each} {target} controls")
    } else {
        format!("this permanent deals {amount} damage to {target} and {each} they control")
    }
}

pub(super) fn damage_by_each(
    mode: &Mode,
    sources: &Selector,
    recipient: &Option<ObjRef>,
    fixed: &Option<u32>,
) -> String {
    let to = match recipient {
        None => "itself".to_string(),
        Some(ObjRef::Triggering) => "that creature".to_string(),
        Some(r) => obj(mode, *r),
    };
    let damage = fixed.map_or_else(
        || "damage equal to its power".to_string(),
        |n| format!("{n} damage"),
    );
    format!("each {} deals {damage} to {to}", each_of(sources))
}

pub(super) fn tap_or_untap(mode: &Mode, what: &ObjRef) -> String {
    let another = match what {
        ObjRef::Target(i) if mode.group_of(*i as usize).is_some_and(|g| g.first < *i) => "another ",
        _ => "",
    };
    format!("tap or untap {another}{}", obj(mode, *what))
}

pub(super) fn tap_controlled(mode: &Mode, i: &u8, what: &Selector, action: &TapAction) -> String {
    let who = player(mode, PlayerRef::Target(*i));
    let group = selector(what, true);
    match action {
        crate::TapAction::Tap => format!("tap all {group} {who} controls"),
        crate::TapAction::Untap => format!("untap all {group} {who} controls"),
        crate::TapAction::UntapBoth => {
            format!("untap all {group} you control and all {group} {who} controls")
        }
        crate::TapAction::ControllerUntaps => format!("{who} untaps all {group} they control"),
    }
}

pub(super) fn sacrifice(mode: &Mode, who: &PlayerRef, what: &Selector, a: &Amount) -> String {
    let things = match a {
        Amount::Fixed(1) => with_article(&selector(what, false)),
        Amount::Fixed(n) => format!("{} {}", num(*n), selector(what, true)),
        Amount::TriggeringAmount => format!("that many {}", selector(what, true)),
        Amount::Calc(base, how @ (Calc::HalfUp | Calc::HalfDown))
            if what.controller == Who::Any
                && matches!(base.as_ref(), Amount::PerPlayer(inner)
                        if matches!(inner.as_ref(), Amount::Count(sel) if *sel==(Selector{controller:Who::You,..what.clone()}))) =>
        {
            let round = if *how == Calc::HalfUp { "up" } else { "down" };
            format!(
                "half the {} they control, rounded {round}",
                selector(what, true)
            )
        }
        a if a.per_player() => format!(
            "a number of {} equal to {}",
            selector(what, true),
            amount(a)
        ),
        a => format!("{} {}", amount(a), selector(what, true)),
    };
    format!(
        "{} {things}",
        verb(&player(mode, *who), "sacrifice", "sacrifices")
    )
}

pub(super) fn keep_some(spec: &KeepSome) -> String {
    use crate::{RemainingAction, SurvivorPool};
    let (object, objects) = match spec.cards {
        SurvivorPool::CreaturesByPower => {
            return format!(
                "each player chooses any number of creatures they control with total power {} or less, then sacrifices all other creatures they control",
                spec.count
            );
        }
        SurvivorPool::Creatures => ("creature", "creatures"),
        SurvivorPool::CreaturesOrPlaneswalkers => {
            ("creature or planeswalker", "creatures or planeswalkers")
        }
        SurvivorPool::Lands => ("land", "lands"),
        SurvivorPool::NonlandPermanents => ("nonland permanent", "nonland permanents"),
    };
    let n = match (spec.count, spec.up_to) {
        (1, false) => format!("a {object}"),
        (1, true) => format!("up to one {object}"),
        (n, up_to) => format!(
            "{}{} {objects}",
            if up_to { "up to " } else { "" },
            num(u32::from(n))
        ),
    };
    let who = if spec.each {
        format!("each player chooses {n} they control")
    } else {
        format!("choose {n}")
    };
    match spec.rest {
        RemainingAction::Sacrifice => format!("{who}, then sacrifices the rest"),
        RemainingAction::EventPlayerSacrifice => {
            format!("that player chooses {n} they control, then sacrifices the rest")
        }
        RemainingAction::Destroy => format!("{who}. Destroy the rest"),
        RemainingAction::ReturnToHand => {
            format!("{who}. Return all {objects} not chosen this way to their owners' hands")
        }
    }
}

pub(super) fn keep_by_type(spec: &KeepByType) -> String {
    if spec.spare_shared_creatures {
        return "for each player, you choose a creature that player controls. Then each player sacrifices all other creatures they control that don't share a creature type with the chosen creature they control".into();
    }
    if let Some(kind) = spec.sacrifice_only {
        let name = card_type(kind);
        return format!(
            "for each player, choose {} that player controls. Each player sacrifices all other {}s they control",
            with_article(name),
            name
        );
    }
    let group = if spec.opponents_only {
        "each opponent"
    } else {
        "each player"
    };
    if !spec.choose_for_all && !spec.spare_lands && spec.kinds == crate::KeepByType::PERMANENT_TYPES
    {
        return format!(
            "{group} chooses a permanent they control of each permanent type and sacrifices the rest"
        );
    }
    let kinds = join(
        spec.kinds
            .iter()
            .map(|t| with_article(card_type(*t)))
            .collect(),
        "and",
    );
    let scope = if spec.nonland_choices {
        "nonland permanents"
    } else {
        "permanents"
    };
    if spec.choose_for_all {
        let kept = if spec.spare_lands {
            "nonland permanents"
        } else {
            "permanents"
        };
        format!(
            "for each player, you choose from among the {scope} that player controls {kinds}. Then each player sacrifices all other {kept} they control"
        )
    } else {
        format!(
            "{group} chooses {kinds} from among the {scope} they control, then sacrifices the rest"
        )
    }
}

pub(super) fn sacrifice_all(cards: &[Selector]) -> String {
    let all = |who| !cards.is_empty() && cards.iter().all(|s| s.controller == who);
    let things = if cards.is_empty() {
        "permanents".to_string()
    } else {
        join(cards.iter().map(|s| selector(s, true)).collect(), "or")
    };
    if all(Who::You) {
        format!("sacrifice all {things}")
    } else if cards.is_empty() || all(Who::Any) {
        format!("each player sacrifices all {things} they control")
    } else {
        format!("the controllers of all {things} sacrifice them")
    }
}

pub(super) fn sacrifice_choice(
    mode: &Mode,
    who: &PlayerRef,
    cards: &[Selector],
    a: &Option<Amount>,
    up_to: &bool,
    greatest_mana_value: &bool,
) -> String {
    let things = |plural: bool| {
        if cards.is_empty() {
            if plural {
                "permanents".to_string()
            } else {
                "a permanent".to_string()
            }
        } else {
            join(
                cards
                    .iter()
                    .map(|s| {
                        if plural {
                            selector(s, true)
                        } else {
                            with_article(&selector(s, false))
                        }
                    })
                    .collect(),
                "or",
            )
        }
    };
    let subject = player(mode, *who);
    let action = verb(&subject, "sacrifice", "sacrifices");
    if *greatest_mana_value {
        return format!(
            "{action} {} with the greatest mana value among {} they control",
            things(false),
            things(true)
        );
    }
    let Some(a) = a else {
        return format!("{action} any number of {}", things(true));
    };
    match (up_to, a) {
        (true, Amount::Fixed(1)) => format!("{subject} may sacrifice {}", things(false)),
        (false, Amount::Fixed(1)) => format!("{action} {}", things(false)),
        (true, Amount::Fixed(n)) => format!("{action} up to {} {}", num(*n), things(true)),
        (false, Amount::Fixed(n)) => format!("{action} {} {}", num(*n), things(true)),
        (true, _) => format!(
            "{subject} may sacrifice a number of {} up to {}",
            things(true),
            amount(a)
        ),
        (false, _) => format!(
            "{action} a number of {} equal to {}",
            things(true),
            amount(a)
        ),
    }
}

pub(super) fn untap_chosen(what: &Selector, count: &Amount, must: &bool) -> String {
    let n = match count {
        Amount::Fixed(k) => num(*k),
        a => amount(a),
    };
    if *must {
        format!(
            "untap {n} {}",
            selector(what, !matches!(count, Amount::Fixed(1)))
        )
    } else {
        format!("untap up to {n} {}", selector(what, true))
    }
}
