//! Instructions shared across targets or performed together.

use super::super::{
    TARGET, acting_player, amount, amount_of, capitalize, card_type, continuous, continuous_parts,
    counter, counters_phrase, each_of, join, num, obj, plain_targets, quantity,
    replace_first_target, selector, target, target_filter, target_filter_plural, target_group_text,
};
use super::effect;
use crate::{
    Amount, CardDest, DamageBy, DelayWindow, EachPlayerAction, Effect, Measure, Mode, ObjRef,
    PlayerRef, Selector, TargetFilter, TargetRef, Who,
};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub(super) fn each_player(a: &EachPlayerAction) -> String {
    match a {
        EachPlayerAction::Discard(n) => format!(
            "each player discards {}",
            quantity(&Amount::Fixed(*n), "card", "cards")
        ),
        EachPlayerAction::SacrificeCreature(n) => {
            format!(
                "each player sacrifices {}",
                quantity(&Amount::Fixed(*n), "creature", "creatures")
            )
        }
        EachPlayerAction::Draw(n) => format!(
            "each player draws {}",
            quantity(&Amount::Fixed(*n), "card", "cards")
        ),
    }
}

pub(super) fn divide(mode: &Mode, first: &u8) -> String {
    use crate::DivisionKind;
    let g = mode
        .group_of(*first as usize)
        .expect("checked divided target group");
    let div = g.division.expect("checked division");
    let filter = &mode.targets[*first as usize];
    if let Some(crate::VariableTargets::UpToControlledType(ty)) = g.variable {
        let targets = target_filter_plural(filter, true, false);
        return format!(
            "this permanent deals X damage divided as you choose among any number of {targets}, where X is the number of {}s you control",
            card_type(ty)
        );
    }
    if g.variable == Some(crate::VariableTargets::UpToGreatestPower) {
        return "this spell deals X damage divided as you choose among any number of target creatures, where X is the greatest power among creatures you control as you cast this spell".into();
    }
    if g.variable == Some(crate::VariableTargets::UpToX) {
        let targets = target_filter_plural(filter, true, false);
        match div.kind {
            DivisionKind::Damage => {
                return format!(
                    "this spell deals X damage divided as you choose among any number of {targets}"
                );
            }
            DivisionKind::Counters(kind) => {
                return format!(
                    "distribute X {} counters among any number of {targets}",
                    counter(kind)
                );
            }
            DivisionKind::Prevention => {}
        }
    }
    if g.variable == Some(crate::VariableTargets::UpToLifeGained)
        && let DivisionKind::Counters(kind) = div.kind
    {
        let targets =
            target_filter_plural(filter, true, false).replacen("target other ", "other target ", 1);
        return format!(
            "distribute up to one {} counter for each life you gained this turn among any number of {targets}",
            counter(kind)
        );
    }
    let n = match (g.min, g.count) {
        (0, n) if div.total == u32::from(n) => "any number of".to_string(),
        (0, n) => format!("up to {}", num(n.into())),
        (m, n) if m == n => num(n.into()),
        (1, 2) => "one or two".to_string(),
        (m, n) => format!("{} to {}", num(m.into()), num(n.into())),
    };
    let targets = format!("{n} {}", target_filter_plural(filter, true, false));
    if let Some(threshold) = div.double_at_x {
        let targets = if let TargetFilter::Permanent(sels) = filter
            && let [sel] = sels.as_slice()
            && sel.types.len() > 1
            && *sel
                == (Selector {
                    types: sel.types.clone(),
                    ..Selector::default()
                }) {
            targets.replace(" or ", " and/or ")
        } else {
            targets
        };
        return format!(
            "this spell deals X damage divided as you choose among {targets}. If X is {threshold} or more, this spell deals twice X damage divided as you choose among them instead"
        );
    }
    let total = div.total;
    match div.kind {
        DivisionKind::Damage => {
            format!("this permanent deals {total} damage divided as you choose among {targets}")
        }
        DivisionKind::Counters(kind) => format!(
            "distribute {} among {targets}",
            counters_phrase(&Amount::Fixed(total), kind)
        ),
        DivisionKind::Prevention => format!(
            "prevent the next {total} damage that would be dealt this turn to {targets}, divided as you choose"
        ),
    }
}

pub(super) fn each_target(mode: &Mode, inner: &Effect) -> String {
    use crate::VariableTargets;
    if mode.variable_targets() == Some(VariableTargets::PerPlayer)
        && matches!(
            inner,
            Effect::Exile {
                what: ObjRef::Target(0)
            }
        )
    {
        return format!(
            "for each player, exile up to one {} that player controls",
            target_filter(&mode.targets[0])
        );
    }
    if mode.variable_targets() == Some(VariableTargets::PerPlayer)
        && matches!(
            inner,
            Effect::ExileUntilSourceLeaves {
                what: ObjRef::Target(0)
            }
        )
    {
        return format!(
            "for each player, exile up to one {} that player controls until this permanent leaves the battlefield",
            target_filter(&mode.targets[0])
        );
    }
    if mode.variable_targets() == Some(VariableTargets::PerPlayer)
        && mode.targets == [TargetFilter::Creature]
        && let Effect::PutCounters { kind, count, .. } = inner
    {
        return format!(
            "for each player, put {} on up to one target creature that player controls",
            counters_phrase(count, *kind)
        );
    }
    if mode.variable_targets() == Some(VariableTargets::PerPlayer)
        && let Some(entering) = inner.controlled_return_entry()
    {
        let mut text="for each player, choose up to one target creature card in that player's graveyard. Put those cards onto the battlefield under your control".to_string();
        if !entering.is_empty() {
            text.push_str(&format!(
                ". They {}",
                continuous_parts(entering, true, true, None)
            ));
        }
        return text;
    }
    if mode.variable_targets() == Some(VariableTargets::PerPlayer)
        && let Effect::ApplyUntil { effects, until, .. } = inner
    {
        let player_target = match &mode.targets[0] {
            TargetFilter::Permanent(sels) if sels.iter().all(|s| s.other) => {
                let words = sels
                    .iter()
                    .map(|s| {
                        selector(
                            &Selector {
                                other: false,
                                ..s.clone()
                            },
                            false,
                        )
                    })
                    .collect();
                format!("other target {}", join(words, "or"))
            }
            f => target_filter(f).replacen("another target ", "other target ", 1),
        };
        return format!(
            "for each player, choose up to one {player_target} that player controls. {}, the chosen permanents {}",
            capitalize(&until.text()),
            continuous(effects, true)
        );
    }
    if let Some(VariableTargets::PerOpponent { required }) = mode.variable_targets() {
        let mut text = effect(mode, inner)
            .replace("an opponent controls", "that player controls")
            .replace("an opponent's graveyard", "that player's graveyard");
        if !required {
            text = text.replacen("target ", "up to one target ", 1);
        }
        return format!("for each opponent, {text}");
    }
    if mode.variable_targets() == Some(VariableTargets::OnePlusKicks)
        && let Effect::DealDamage { amount: a, .. } = inner
    {
        let target = target_filter(&mode.targets[0]);
        let more = target.trim_start_matches("any ");
        return format!(
            "choose {target}, then choose another {more} for each time this spell was kicked. This spell deals {} damage to each of them",
            amount(a)
        );
    }
    let fixed;
    let n = match mode.variable_targets() {
        Some(VariableTargets::UpToFixed(max)) => {
            fixed = format!("up to {}", num(u32::from(max)));
            fixed.as_str()
        }
        Some(VariableTargets::ExactlyX) => "X",
        Some(VariableTargets::UpToX) => "up to X",
        Some(VariableTargets::UpToTwiceX) => "up to twice X",
        Some(VariableTargets::UpToTriggeringAmount) => "up to that many",
        Some(VariableTargets::OneOrMore) => "one or more",
        _ => "any number of",
    };
    let slot = inner.repeated_slot().unwrap_or(0);
    let targets = mode.targets.get(slot).map_or_else(
        || "targets".to_string(),
        |f| target_filter_plural(f, true, false),
    );
    if matches!(
        inner,
        Effect::TurnFaceDown {
            how: crate::FaceDown::Horror,
            ..
        }
    ) {
        return format!("turn {n} {targets} face down. They're 2/2 Horror creatures");
    }
    if let Some((p, t)) = inner.fixed_creature_animation() {
        return format!("{n} {targets} become {p}/{t} creatures in addition to their other types");
    }
    if matches!(*inner, Effect::ReturnToBattlefield { .. })
        && matches!(
            mode.targets.as_slice(),
            [TargetFilter::CardInGraveyard {
                whose: Who::You,
                ..
            }]
        )
    {
        match mode.variable_targets() {
            Some(VariableTargets::TotalPower(max)) => {
                let cards = targets.replacen(
                    " from ",
                    &format!(" with total power {max} or less from "),
                    1,
                );
                return format!("return any number of {cards} to the battlefield");
            }
            Some(VariableTargets::DifferentNamesUpTo(max)) => {
                let names = targets.replacen(" from ", " with different names from ", 1);
                return format!(
                    "return up to {} {names} to the battlefield",
                    num(u32::from(max))
                );
            }
            Some(VariableTargets::UpToTriggeringAmount) => {
                return format!(
                    "return up to X {targets} to the battlefield, where X is the number of times this permanent was kicked"
                );
            }
            Some(VariableTargets::UpToOpponentCount) => {
                return format!(
                    "return up to X {targets} to the battlefield, where X is the number of opponents you have"
                );
            }
            Some(VariableTargets::ExactlyX) => {
                return format!("return X {targets} to the battlefield");
            }
            _ => {}
        }
    }
    if matches!(*inner, Effect::ReturnToHand { .. })
        && matches!(
            mode.targets.as_slice(),
            [TargetFilter::CardInGraveyard {
                whose: Who::You,
                ..
            }]
        )
    {
        return format!("return {n} {targets} to your hand");
    }
    if inner.shuffled_target() {
        return format!("shuffle {n} {targets} into your library");
    }
    if inner.grouped_library_target() {
        return format!("put {n} {targets} on top of your library in any order");
    }
    if let Some(VariableTargets::TotalManaValue { limit, max }) = mode.variable_targets() {
        let count = max.map_or_else(
            || "any number of".to_string(),
            |n| format!("up to {}", num(n.into())),
        );
        let value = match limit {
            crate::TargetManaLimit::Fixed(n) => n.to_string(),
            crate::TargetManaLimit::TriggeringAmount
                if matches!(
                    mode.targets.as_slice(),
                    [TargetFilter::EventPlayersGraveyard { .. }]
                ) =>
            {
                "X".to_string()
            }
            crate::TargetManaLimit::TriggeringAmount => "that much".to_string(),
            crate::TargetManaLimit::EntryX => "X".to_string(),
        };
        if matches!(*inner, Effect::Destroy { .. }) {
            return format!(
                "destroy {count} {} with total mana value {value} or less",
                targets.replace(" or ", " and/or ")
            );
        }
        if matches!(*inner, Effect::ReturnToHand { .. }) {
            return format!(
                "return {count} {targets} with total mana value {value} or less to their owners' hands"
            );
        }
        let restricted = targets.replacen(
            " from ",
            &format!(" with total mana value {value} or less from "),
            1,
        );
        if matches!(*inner, Effect::ReturnToBattlefield { .. }) {
            return format!("return {count} {restricted} to the battlefield");
        }
        return format!("put {count} {restricted} onto the battlefield under your control");
    }
    if mode.variable_targets() == Some(VariableTargets::DistinctControllers) {
        return format!("destroy any number of {targets} with different controllers");
    }
    if mode.variable_targets() == Some(VariableTargets::EqualToughness) {
        return format!("destroy any number of {targets} with equal toughness");
    }
    if mode.variable_targets() == Some(VariableTargets::DifferentManaValuesUpToX) {
        let targets = format!("any number of {targets} with different mana values X or less");
        if matches!(*inner, Effect::ReturnToBattlefield { .. }) {
            return format!("return {targets} to the battlefield");
        }
        return format!(
            "{}, for each of {targets}",
            plain_targets(&effect(mode, inner))
        );
    }
    if matches!(*inner, Effect::Tap { .. })
        && mode.variable_targets() == Some(VariableTargets::ExactlyX)
    {
        return format!("tap {n} {targets}");
    }
    if matches!(*inner, Effect::Goad { .. }) {
        return format!("goad {n} {targets}");
    }
    if matches!(*inner, Effect::Airbend { .. }) {
        return format!("airbend {n} {targets}");
    }
    if matches!(*inner, Effect::Exile { .. })
        && mode.variable_targets() == Some(VariableTargets::AnyNumber)
        && matches!(mode.targets.as_slice(), [TargetFilter::Permanent(_)])
    {
        return format!("exile {n} {}", targets.replace(" or ", " and/or "));
    }
    if matches!(*inner, Effect::Exile { .. })
        && matches!(
            mode.targets.as_slice(),
            [TargetFilter::Spell | TargetFilter::CardInGraveyard { .. }]
        )
    {
        return format!("exile {n} {targets}");
    }
    if let Effect::Draw { amount, .. } = inner {
        return format!(
            "{n} {targets} each draw {}",
            quantity(amount, "card", "cards")
        );
    }
    if let Effect::Discard { amount, .. } = inner {
        return format!(
            "{n} {targets} each discard {}",
            quantity(amount, "card", "cards")
        );
    }
    if let Effect::Mill {
        amount: Amount::Fixed(count),
        ..
    } = inner
    {
        return format!(
            "{n} {targets} each mill {}",
            quantity(&Amount::Fixed(*count), "card", "cards")
        );
    }
    if let Effect::LoseLife { amount, .. } = inner {
        return format!("{n} {targets} each lose {}", amount_of(amount, "life"));
    }
    if matches!(*inner, Effect::ExileGraveyard { .. }) {
        return format!("exile the graveyards of {n} {targets}");
    }
    let text = effect(mode, inner);
    replace_first_target(&text, &format!("each of {n} {targets}"))
        .unwrap_or_else(|| format!("{}, for each of {n} {targets}", plain_targets(&text)))
}

pub(super) fn together(mode: &Mode, v: &[Effect]) -> String {
    if Effect::returns_own_commanders(v) {
        return "put all commanders you own from the command zone and your graveyard into your hand".into();
    }
    if let [
        Effect::DelayedTrigger {
            ability: a,
            window: DelayWindow::UntilYourTurn,
            objects: Some(ObjRef::Target(0)),
            every_time: true,
            ..
        },
        Effect::DelayedTrigger {
            ability: b,
            window: DelayWindow::UntilYourTurn,
            objects: Some(ObjRef::Target(1)),
            every_time: true,
            ..
        },
    ] = v
        && a == b
        && mode.targets == [TargetFilter::Creature, TargetFilter::Creature]
    {
        return "choose up to two target creatures. Until your next turn, whenever either of those creatures deals combat damage, you draw a card".into();
    }
    if let Some((first, second)) = Effect::source_and_target_counters(v) {
        let amount = join(
            core::iter::once(first)
                .chain(second)
                .map(|kind| counters_phrase(&Amount::Fixed(1), kind))
                .collect(),
            "and",
        );
        return format!(
            "put {amount} on this permanent and {amount} on {}",
            obj(mode, ObjRef::Target(0))
        );
    }
    // D-1871. Equal filters do not make the amounts interchangeable.
    if let [g] = mode.groups.as_slice()
        && g.first == 0
        && g.min == g.count
        && (2..=3).contains(&g.count)
        && g.variable.is_none()
        && g.pair.is_none()
        && g.division.is_none()
        && v.len() == usize::from(g.count)
        && mode.targets.len() == v.len()
        && mode
            .targets
            .iter()
            .all(|f| matches!(f, TargetFilter::Creature))
        && let Some(parts) = v
            .iter()
            .enumerate()
            .map(|(i, e)| match e {
                Effect::PutCounters {
                    what: ObjRef::Target(slot),
                    kind,
                    count,
                } if usize::from(*slot) == i => {
                    let target = [
                        "target creature",
                        "another target creature",
                        "a third target creature",
                    ][i];
                    Some(format!("{} on {target}", counters_phrase(count, *kind)))
                }
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
    {
        return format!("put {}", join(parts, "and"));
    }
    // D-2045. Only the dealer must satisfy the first slot's filter.
    if let [g] = mode.groups.as_slice()
        && g.first == 0
        && g.min == 2
        && g.count == 2
        && matches!(mode.targets.as_slice(), [_, TargetFilter::AnyTarget])
        && let [
            Effect::DealDamage {
                to: TargetRef::Target(0),
                by: DamageBy::Target(0),
                amount:
                    Amount::OfTarget {
                        slot: 0,
                        what: Measure::Power,
                    },
            },
            Effect::DealDamage {
                to: TargetRef::Target(1),
                by: DamageBy::Target(0),
                amount:
                    Amount::OfTarget {
                        slot: 0,
                        what: Measure::Power,
                    },
            },
        ] = v
    {
        return format!(
            "{} deals damage equal to its power to itself and to any other target",
            target(mode, TargetRef::Target(0))
        );
    }
    // D-486. Only the first target is mandatory. All others
    // receive their own fixed amount from the same source.
    if let [g] = mode.groups.as_slice()
        && g.first == 0
        && g.min == 1
        && (2..=3).contains(&g.count)
        && v.len() == usize::from(g.count)
        && mode.targets.len() == v.len()
        && mode
            .targets
            .iter()
            .all(|f| matches!(f, TargetFilter::AnyTarget))
        && let [
            Effect::DealDamage {
                to: TargetRef::Target(0),
                by: DamageBy::This,
                amount: Amount::Fixed(first),
            },
            rest @ ..,
        ] = v
        && let Some(Effect::DealDamage {
            amount: Amount::Fixed(other),
            ..
        }) = rest.first()
        && first != other
        && rest.iter().enumerate().all(|(i, e)| {
            matches!(e,Effect::DealDamage{
                    to:TargetRef::Target(slot),by:DamageBy::This,amount:Amount::Fixed(n)
                } if *slot as usize==i+1 && n==other)
        })
    {
        let recipients = if g.count == 3 {
            "each of up to two other targets"
        } else {
            "up to one other target"
        };
        return format!(
            "this permanent deals {first} damage to any target and {other} damage to {recipients}"
        );
    }
    if let [
        Effect::PutCountersAll {
            what: a,
            kind: first,
            count: x,
            controller: None,
            ..
        },
        Effect::PutCountersAll {
            what: b,
            kind: second,
            count: y,
            controller: None,
            ..
        },
    ] = v
        && first != second
    {
        return format!(
            "put {} on each {} and {} on each {}",
            counters_phrase(x, *first),
            each_of(a),
            counters_phrase(y, *second),
            each_of(b)
        );
    }
    if let [
        Effect::PutCounters {
            what: a,
            kind: first,
            count: x,
        },
        Effect::PutCounters {
            what: b,
            kind: second,
            count: y,
        },
    ] = v
        && a == b
        && first != second
    {
        return format!(
            "put {} and {} on {}",
            counters_phrase(x, *first),
            counters_phrase(y, *second),
            obj(mode, *a)
        );
    }
    // Separate instances of “target” in one instruction (D-168).
    // A group uses the quantity and minimum below instead.
    if mode.groups.is_empty()
        && v.len() == mode.targets.len()
        && v.len() > 2
        && let Some(mut names) = v
            .iter()
            .map(|e| match e {
                Effect::Destroy { what } => Some(obj(mode, *what)),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
    {
        let last = names.pop().expect("at least three targets");
        return format!("destroy {}, and {last}", names.join(", "));
    }
    if mode.groups.is_empty() && mode.targets.len() == 2 {
        match v {
            [
                Effect::ReturnToHand { what: a },
                Effect::ReturnToHand { what: b },
            ] => {
                return format!(
                    "return {} and {} to their owners' hands",
                    obj(mode, *a),
                    obj(mode, *b)
                );
            }
            [Effect::Destroy { what: a }, Effect::Destroy { what: b }] => {
                return format!("destroy {} and {}", obj(mode, *a), obj(mode, *b));
            }
            [Effect::Exile { what: a }, Effect::Exile { what: b }] => {
                return format!("exile {} and {}", obj(mode, *a), obj(mode, *b));
            }
            _ => {}
        }
    }
    // One source deals a single amount to permanents and players at once.
    if let [Effect::DamageEach { each, amount: a }, players] = v {
        let who = match players {
            Effect::DamageEachPlayer { amount } if amount == a => Some("player"),
            Effect::DealDamage {
                to: TargetRef::Players(PlayerRef::EachOpponent),
                amount,
                by: DamageBy::This,
            } if amount == a => Some("opponent"),
            _ => None,
        };
        if let Some(who) = who {
            return format!(
                "this permanent deals {} to each {} and each {who}",
                amount_of(a, "damage"),
                each_of(each)
            );
        }
    }
    // D-122: "you and target opponent each …" is a single instruction.
    if let [you, other] = v
        && acting_player(you) == Some(PlayerRef::You)
        && let Some(PlayerRef::Target(i)) = acting_player(other)
    {
        let mut same = other.clone();
        match &mut same {
            Effect::Draw { who, .. }
            | Effect::CreateToken { who, .. }
            | Effect::CreateTappedToken { who, .. }
            | Effect::CreateSizedToken { who, .. }
            | Effect::CreateAttackingToken { who, .. } => *who = PlayerRef::You,
            _ => {}
        }
        if same == *you {
            return format!(
                "you and {} each {}",
                target(mode, TargetRef::Target(i)),
                effect(mode, you)
            );
        }
    }
    if v.len() > 1
        && v.iter().all(|e| {
            matches!(
                e,
                Effect::CreateToken {
                    who: PlayerRef::You,
                    ..
                }
            )
        })
    {
        let kinds = v
            .iter()
            .map(|e| effect(mode, e).trim_start_matches("create ").to_string())
            .collect();
        return format!("create {}", join(kinds, "and"));
    }
    // The same instruction for each target of one "target" word.
    let parts: Vec<String> = v.iter().map(|e| effect(mode, e)).collect();
    // One "target" word with several targets reads the same for each of them.
    // Equal sizes do not identify a group. Read the marked target
    // of this instruction, even if an earlier group has the same size.
    let group = parts
        .first()
        .and_then(|s| s.split(TARGET).nth(1))
        .and_then(|s| s.parse::<usize>().ok())
        .and_then(|i| mode.group_of(i))
        .filter(|g| g.count as usize == v.len());
    let same = parts
        .windows(2)
        .all(|w| plain_targets(&w[0]) == plain_targets(&w[1]));
    match (same, group) {
        (true, Some(g)) => {
            let each = target_group_text(mode, g);
            if let Effect::PutInto {
                to: dest @ (CardDest::LibraryTop | CardDest::LibraryBottom),
                shuffle: false,
                below: 0,
                ..
            } = &v[0]
                && let Some(cards) = each.strip_prefix("each of ")
            {
                let at = if *dest == CardDest::LibraryTop {
                    "on top of"
                } else {
                    "on the bottom of"
                };
                if matches!(
                    mode.targets.get(g.first as usize),
                    Some(TargetFilter::CardInGraveyard {
                        whose: Who::You,
                        ..
                    })
                ) {
                    return format!("put {cards} {at} your library in any order");
                }
                return format!("put {cards} {at} their owners' libraries");
            }
            match replace_first_target(&parts[0], &each) {
                Some(text) => text,
                None => format!("{}, for {each}", plain_targets(&parts[0])),
            }
        }
        _ => join(parts, "and"),
    }
}
