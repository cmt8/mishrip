//! Optional actions, costs and conditional follow-ups.

use super::super::{
    GRANTED, LASTING, acting_player, amount, attach_it, base_verb, card_list, condition,
    continuous, cost, cost_words, counter, counter_to, counters_phrase, delayed_objects, fight,
    infinitive, is_reflexive, join, lower_first, moves_one_card, notes_one, num, obj, player,
    possessive, quantity,
};
use super::effect;
use crate::{
    Amount, Calc, CardDest, CardType, CardZone, Cmp, Condition, ContinuousEffect, Cost,
    CounterKind, DamageBy, DelayWindow, Effect, LifeExchange, Measure, Mode, ObjRef, PlayerRef,
    Selector, TargetFilter, TargetRef,
};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub(super) fn may(mode: &Mode, inner: &Effect) -> String {
    if matches!(*inner, Effect::ExchangeLifeTotals(LifeExchange::Players)) {
        return format!("you may have {}", effect(mode, inner));
    }
    if let Effect::Seq(parts) = inner
        && let [
            Effect::MoveAll {
                from: CardZone::Hand,
                whose: PlayerRef::You,
                cards,
                to: CardDest::Exile,
                controller: None,
                shuffle: false,
                random_bottom: false,
                stat: None,
            },
            draw @ Effect::Draw {
                who: PlayerRef::You,
                ..
            },
        ] = parts.as_slice()
        && cards.is_empty()
    {
        return format!("you may exile your hand. If you do, {}", effect(mode, draw));
    }
    if let Effect::Connive {
        what,
        count: Amount::Fixed(1),
    } = *inner
    {
        return format!("you may have {} connive", obj(mode, what));
    }
    if let Effect::Seq(parts) = inner
        && let [
            Effect::Mill {
                who: PlayerRef::You,
                amount,
            },
            Effect::ChooseCards {
                who: PlayerRef::You,
                from: CardZone::Graveyard,
                to: CardDest::Hand,
                cards,
                count: Amount::Fixed(n),
                must: false,
                optional: false,
                from_all: false,
                selection: None,
                ..
            },
        ] = parts.as_slice()
    {
        return format!(
            "you may mill {}. If you do, return up to {} {} from your graveyard to your hand",
            quantity(amount, "card", "cards"),
            num(*n),
            card_list(cards, *n != 1)
        );
    }
    if let Effect::Seq(parts) = inner
        && let [
            first @ Effect::DiscardHand {
                who: PlayerRef::You,
                cards,
                reveal: false,
            },
            draw @ Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::TargetPlayerDamage,
            },
        ] = parts.as_slice()
        && cards.is_empty()
    {
        return format!("you may {} and {}", effect(mode, first), effect(mode, draw));
    }
    if let Effect::RequireBlock {
        blocker,
        attacker,
        this_combat,
    } = *inner
    {
        let duration = if this_combat {
            "this combat"
        } else {
            "this turn"
        };
        return format!(
            "you may have {} block {} {duration} if able",
            obj(mode, blocker),
            obj(mode, attacker)
        );
    }
    if let Effect::Fight { first, second } = *inner {
        return fight(mode, first, second, true);
    }
    if let Effect::Seq(parts) = inner
        && let [
            first @ (Effect::DealDamage {
                by: DamageBy::This, ..
            }
            | Effect::Destroy { .. }),
            then @ Effect::Lasting { .. },
        ] = parts.as_slice()
    {
        let first = effect(mode, first);
        let action = first
            .strip_prefix("this permanent deals ")
            .map(|rest| format!("have this permanent deal {rest}"))
            .unwrap_or(first);
        return format!("you may {action}. If you do, {}", effect(mode, then));
    }
    // CR 400.7j. The return follows only this exiled card.
    if let Effect::Seq(parts) = inner
        && let [
            Effect::Note(exile),
            Effect::PutInto {
                what: ObjRef::Noted,
                to: CardDest::Battlefield { tapped: false },
                controller: None,
                shuffle: false,
                counters,
                transformed: false,
                below: 0,
                entering,
            },
        ] = parts.as_slice()
        && matches!(**exile, Effect::Exile { what: ObjRef::This })
        && counters.is_empty()
        && entering.is_empty()
    {
        return format!(
            "you may {}. If you do, return it to the battlefield under its owner's control",
            effect(mode, exile)
        );
    }
    // D-1415. The ability controller, not the targeted player, chooses.
    if let Effect::Seq(parts) = inner
        && let [
            Effect::Draw {
                who: PlayerRef::Target(0),
                amount: first,
            },
            Effect::Draw {
                who: PlayerRef::You,
                amount: second,
            },
        ] = parts.as_slice()
    {
        return format!(
            "you may have {} draw {}. If you do, draw {}",
            player(mode, PlayerRef::Target(0)),
            quantity(first, "card", "cards"),
            quantity(second, "card", "cards")
        );
    }
    // CR 118.12. The second instruction follows only on acceptance.
    if let Effect::Seq(parts) = inner
        && let [
            draw @ Effect::Draw {
                who: PlayerRef::You,
                ..
            },
            then,
        ] = parts.as_slice()
    {
        let first = effect(mode, draw);
        let after = effect(mode, then);
        return format!(
            "you may {}. If you do, {}",
            first.strip_prefix("you ").unwrap_or(&first),
            after.strip_prefix("you ").unwrap_or(&after)
        );
    }
    let text = effect(mode, inner);
    // "You may draw a card", not "you may you draw a card"; and an instruction
    // that is a choice already says "you may".
    if let Effect::SetLife { who, amount: a } = inner
        && !matches!(a, Amount::Calc(_, Calc::Times(2)))
    {
        format!(
            "you may have {} life total become {}",
            possessive(&player(mode, *who)),
            amount(a)
        )
    } else if text.starts_with("you may ") {
        text
    } else if text.starts_with("X is ")
        && let Some((x, rest)) = text.split_once(". Then you ")
    {
        // "X is …. Then you may gain X life", not "you may X is …".
        format!("{x}. Then you may {rest}")
    } else if let Some(rest) = text.strip_prefix("this permanent becomes a copy of ") {
        format!("you may have this permanent become a copy of {rest}")
    } else if let Some(rest) = text.strip_prefix("this permanent deals ") {
        format!("you may have this permanent deal {rest}")
    } else if let Some(rest) = text.strip_prefix("it deals ") {
        format!("you may have it deal {rest}")
    } else if let Some(who) = acting_player(inner).filter(|p| *p != PlayerRef::You) {
        // "You may have target opponent lose 1 life", not "you may target opponent
        // loses 1 life".
        let who = player(mode, who);
        match text.strip_prefix(&format!("{who} ")) {
            Some(rest) => format!("you may have {who} {}", infinitive(rest)),
            None => format!("you may {text}"),
        }
    } else if matches!(*inner, Effect::ApplyAll { .. })
        && let Some((who, pair)) = text.split_once(" have base power and toughness equal to ")
    {
        format!("you may have the base power and toughness of {who} become equal to {pair}")
    } else if let Effect::ApplyAll { effects, .. } = inner
        && matches!(effects.as_slice(), [ContinuousEffect::AddKeywords(_)])
        && let Some((who, gains)) = text.split_once(" have ")
    {
        format!("you may have {who} gain {gains}")
    } else if matches!(*inner, Effect::ApplyAll { .. }) && text.contains(" get ") {
        format!("you may have {text}")
    } else if matches!(inner,Effect::Apply{effects,..} if effects.as_slice()==[ContinuousEffect::SwitchPT])
    {
        format!("you may {text}")
    } else if let Effect::Apply {
        what,
        effects,
        until_end_of_turn,
    } = inner
    {
        // "You may have this Vehicle become an artifact creature": one object, the
        // verbs in their base form.
        let mut verbs = continuous(effects, false);
        if let Some((first, rest)) = verbs.split_once(' ') {
            let base = match first {
                "has" => "have".to_string(),
                "is" => "be".to_string(),
                v => base_verb(v),
            };
            verbs = format!("{base} {rest}");
        }
        for (third, base) in [
            ("gets ", "get "),
            ("has ", "have "),
            ("loses ", "lose "),
            ("is ", "be "),
            ("becomes ", "become "),
        ] {
            for joint in [" and ", ", "] {
                verbs = verbs.replace(&format!("{joint}{third}"), &format!("{joint}{base}"));
            }
        }
        verbs = verbs.replace("be also ", "also be ");
        format!(
            "you may have {} {}{}",
            obj(mode, *what),
            verbs,
            if *until_end_of_turn {
                " until end of turn"
            } else {
                ""
            }
        )
    } else {
        format!("you may {}", text.strip_prefix("you ").unwrap_or(&text))
    }
}

pub(super) fn if_done(mode: &Mode, first: &Effect, then: &Effect) -> String {
    if let Effect::IfDone {
        first: next,
        then: rest,
    } = then
        && matches!(next.as_ref(), Effect::AttachToControlledCreature)
    {
        return format!(
            "{} and {}. If you do, {}",
            effect(mode, first),
            effect(mode, next),
            effect(mode, rest)
        );
    }
    if matches!(first,Effect::Note(inner) if matches!(**inner,Effect::Exile{what:ObjRef::This}))
        && let Effect::Apply {
            what: ObjRef::Noted,
            effects,
            until_end_of_turn: false,
        } = then
        && let [ContinuousEffect::GrantAbilities(indices)] = effects.as_slice()
        && let [i] = indices.as_slice()
    {
        return format!("exile this permanent. If you do, it gains {GRANTED}{i}{GRANTED}");
    }
    // D-1029. Successfully becoming a copy means this permanent
    // is still here. Fixed bonuses and lasting rules cannot move it.
    if matches!(first, Effect::Seq(parts) if matches!(parts.as_slice(),[Effect::BecomeCopy{..}]))
        && let Effect::Seq(steps) = then
        && !steps.is_empty()
        && let Some(parts) = steps
            .iter()
            .map(|step| match step {
                Effect::If {
                    test: Condition::SourceOnBattlefield,
                    then,
                } if matches!(then.as_ref(), Effect::Seq(xs) if xs.iter().all(|x|
                            matches!(x,Effect::Apply{..}|Effect::Lasting{..}))) =>
                {
                    Some(effect(mode, then))
                }
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
    {
        return format!(
            "{}. If you do, {}",
            effect(mode, first),
            parts.join(". Then ")
        );
    }
    if matches!(first, Effect::GiveTargetPermanent) {
        return format!(
            "{}. If they do, {}",
            effect(mode, first),
            effect(mode, then)
        );
    }
    let mut then_text = effect(mode, then);
    if matches!(first,Effect::Note(inner) if matches!(**inner,Effect::Exile{what:ObjRef::This}))
        && matches!(
            then,
            Effect::PutInto {
                what: ObjRef::Noted,
                transformed: true,
                ..
            }
        )
    {
        then_text = delayed_objects(&then_text, true);
    }
    // "Return target Equipment card …. If you do, you may attach it to this creature."
    let last = match first {
        Effect::Seq(v) => v.last(),
        e => Some(e),
    };
    if let Some(Effect::Note(inner)) = last
        && matches!(**inner, Effect::Destroy { .. })
        && matches!(
            *then,
            Effect::GainLife {
                who: PlayerRef::You,
                amount: Amount::NotedTotal(Measure::Toughness)
            }
        )
    {
        return format!(
            "{}. If that creature is destroyed this way, you gain life equal to its toughness",
            effect(mode, first)
        );
    }
    if let Some(Effect::Note(inner)) = last
        && (moves_one_card(inner) || notes_one(inner))
    {
        then_text = attach_it(then_text);
        if moves_one_card(inner) {
            then_text = then_text.replace(
                &format!("|those cards{LASTING}"),
                &format!("|that card{LASTING}"),
            );
        }
    }
    format!("{}. If you do, {then_text}", effect(mode, first))
}

pub(super) fn player_may(mode: &Mode, e: &Effect, who: &PlayerRef, inner: &Effect) -> String {
    if let Some(n) = e.defender_draw_offer() {
        return format!(
            "defending player may have you draw {}. If they do, untap this creature and remove it from combat",
            quantity(&Amount::Fixed(n), "card", "cards")
        );
    }
    if let PlayerRef::ControllerOf(slot) = who
        && let Effect::DealDamage {
            to: TargetRef::Target(i),
            by: DamageBy::This,
            amount: Amount::Fixed(n),
        } = inner
        && i == slot
        && mode.targets.get(*i as usize) == Some(&TargetFilter::Creature)
    {
        return format!("its controller may have this permanent deal {n} damage to it");
    }
    let who = player(mode, *who);
    if let Effect::TriggeringPlayerPutsCounters { kind, count } = inner {
        return format!(
            "{who} may put {} on it",
            counters_phrase(&Amount::Fixed(*count), *kind)
        );
    }
    let text = effect(mode, inner);
    let rest = match text.strip_prefix(&format!("{who} ")) {
        // "its controller draws a card" -> "draw a card".
        // Already a choice of theirs ("its controller may search …").
        Some(rest) if rest.starts_with("may ") => return text,
        Some(rest) => infinitive(rest),
        None => text,
    };
    format!("{who} may {rest}")
}

pub(super) fn pay(
    mode: &Mode,
    who: &PlayerRef,
    c: &Cost,
    paid: &Effect,
    unpaid: &Effect,
) -> String {
    let nothing = |e: &Effect| matches!(e, Effect::Seq(v) if v.is_empty());
    let same_player_copy = matches!(paid,
                Effect::PlayerMay{who:decider @ PlayerRef::TargetOrController(_),effect}
                    if decider==who && matches!(effect.as_ref(),Effect::CopySpell{what:ObjRef::This,copier:Some(r),..} if r==who));
    if *who == PlayerRef::Each && matches!(*paid, Effect::CounterIt { .. }) {
        let pay = lower_first(&cost(c)).replace("your ", "their ");
        return format!("any player may {pay}. If a player does, counter this spell");
    }
    let who = player(mode, *who);
    let you = who == "you";
    // "pay {2}", "sacrifice a creature", "pay 2 life": as an action of the player.
    let action = |third: bool| {
        let mut parts: Vec<String> = Vec::new();
        for part in cost(c).split(", ") {
            let text = if part == "{X}{X}" && matches!(*unpaid, Effect::Counter { .. }) {
                "pay twice {X}".into()
            } else if part.starts_with('{') {
                format!("pay {part}")
            } else {
                // "Return two Forests …" → "return two Forests …".
                let mut chars = part.chars();
                chars
                    .next()
                    .into_iter()
                    .flat_map(|c| c.to_lowercase())
                    .chain(chars)
                    .collect()
            };
            parts.push(match (third, text.split_once(' ')) {
                (true, Some((v, rest))) => format!("{v}s {rest}"),
                _ => text,
            });
        }
        if !you {
            for part in &mut parts {
                *part = part.replace("your ", "their ");
            }
        }
        join(parts, "and")
    };
    // D-1780. A follow-up belonging to the same payment
    // stays inside the “if” clause, even across two actions.
    let branch = |e: &Effect| {
        if let Effect::Seq(steps) = e {
            match steps.as_slice() {
                [first, Effect::SetX(n), last] => {
                    return format!(
                        "{}, then {}, where X is {}",
                        effect(mode, first),
                        effect(mode, last),
                        amount(n)
                    );
                }
                [first, last]
                    if matches!(
                        (first, last),
                        (Effect::Scry { .. }, Effect::Draw { .. })
                            | (Effect::Draw { .. }, Effect::Mill { .. })
                            | (Effect::Tap { .. }, Effect::DealDamage { .. })
                            | (Effect::DealDamage { .. }, Effect::Tap { .. })
                            | (Effect::UntapAll(_), Effect::ExtraPhases { .. })
                    ) =>
                {
                    return format!("{}, then {}", effect(mode, first), effect(mode, last));
                }
                _ => {}
            }
        }
        let text = effect(mode, e);
        if same_player_copy && e == paid {
            text.replacen(&who, "they", 1)
        } else {
            text
        }
    };
    // For multi-sentence instructions, the payment avoids
    // the entire instruction, including the optional copy.
    if nothing(paid)
        && (matches!(*unpaid, Effect::CantBeRegenerated(_))
            || matches!(unpaid,Effect::Seq(v) if !v.is_empty())
            || c.sacrifice.is_some() && matches!(*unpaid, Effect::Draw { .. })
            || matches!(unpaid,Effect::May(e) if matches!(**e,Effect::CopySpell{new_targets:true,..})))
    {
        let dont = if you { "you don't" } else { "they don't" };
        format!("{who} may {}. If {dont}, {}", action(false), branch(unpaid))
    } else if !nothing(paid) && matches!(*unpaid, Effect::Counter { .. }) {
        let does = if you { "you do" } else { "they do" };
        format!(
            "{} unless {who} {}. If {does}, {}",
            effect(mode, unpaid),
            action(!you),
            branch(paid)
        )
    } else if c.forage && nothing(paid) && nothing(unpaid) {
        format!("{who} may forage")
    } else if nothing(paid) {
        let unless = format!(" unless {who} {}", action(!you));
        match *unpaid {
            Effect::CounterTo { what, to } => counter_to(mode, what, to, &unless),
            _ => format!("{}{unless}", effect(mode, unpaid)),
        }
    } else if is_reflexive(paid) {
        // CR 603.12: "You may pay {3}. When you do, …".
        let mut text = effect(mode, paid);
        if !you {
            text = text.replacen("reflexive|", "reflexive-they|", 1);
        }
        let mut out = format!("{who} may {}. {text}", action(false));
        if !nothing(unpaid) {
            out.push_str(&format!(". Otherwise, {}", effect(mode, unpaid)));
        }
        out
    } else {
        let does = if you { "you do" } else { "they do" };
        let mut out = format!("{who} may {}. If {does}, {}", action(false), branch(paid));
        if !nothing(unpaid) {
            out.push_str(&format!(". Otherwise, {}", effect(mode, unpaid)));
        }
        out
    }
}

pub(super) fn reflexive(mode: &Mode, e: &Effect, test: &Condition, then: &Effect) -> String {
    let c = condition(test);
    let text = effect(mode, then);
    if text.contains("reflexive:you discard a card this way|")
        && matches!(test,Condition::Compare{amount:Amount::Noted(sels),cmp:Cmp::Exactly,n:1}
                if sels.as_slice()==[Selector{not_types:alloc::vec![CardType::Land],..Selector::default()}])
    {
        return text.replacen(
            "reflexive:you discard a card this way|",
            "reflexive:you discard a nonland card this way|",
            1,
        );
    }
    if let Condition::Compare {
        amount: Amount::Noted(cards),
        cmp: Cmp::Exactly,
        n: 1,
    } = test
        && cards.as_slice()
            == [Selector {
                types: alloc::vec![CardType::Creature],
                ..Selector::default()
            }]
        && let Effect::Seq(steps) = &mode.effect
        && let [.., Effect::Note(discard), last] = steps.as_slice()
        && last == e
        && matches!(discard.as_ref(),Effect::Discard{
                    who:PlayerRef::You,amount:Amount::Fixed(1),unless,..} if unless.is_empty())
        && matches!(
            then,
            Effect::DelayedTrigger {
                window: DelayWindow::Reflexive,
                amount: None,
                ..
            }
        )
    {
        return text.replacen(
            "reflexive|",
            "reflexive:you discard a creature card this way|",
            1,
        );
    }
    match c.strip_prefix("if ") {
        _ if c == "if the number of those cards is 1 or more" => text,
        Some(cond) if !cond.contains('|') => {
            text.replacen("reflexive|", &format!("reflexive:{cond}|"), 1)
        }
        _ => format!("{c}, {text}"),
    }
}

pub(super) fn conditional(mode: &Mode, test: &Condition, then: &Effect) -> String {
    // CR 603.4, 603.12. The life check qualifies the payment.
    // It belongs to neither trigger's triggering condition.
    if matches!(test, Condition::TriggeringPlayerLifeAtMost(_))
        && let Effect::Pay {
            who: PlayerRef::You,
            cost: c,
            paid,
            unpaid,
        } = then
        && c.only_mana()
        && is_reflexive(paid)
        && matches!(unpaid.as_ref(), Effect::Seq(steps) if steps.is_empty())
    {
        return format!(
            "you may pay {} {}. {}",
            cost(c),
            condition(test),
            effect(mode, paid)
        );
    }
    if matches!(
        test,
        Condition::Compare {
            amount: Amount::OfTarget {
                slot: 0,
                what: Measure::ManaValue
            },
            ..
        }
    ) && matches!(
        mode.targets.as_slice(),
        [TargetFilter::Spell | TargetFilter::SpellMatching(_)]
    ) && matches!(&mode.effect,Effect::Seq(steps) if matches!(steps.first(), Some(Effect::Counter{..}|Effect::CounterTo{..})))
    {
        return format!(
            "{}, {}",
            condition(test).replace("its mana value is", "that spell's mana value was"),
            effect(mode, then)
        );
    }
    if let Condition::Is {
        what: target @ ObjRef::Target(_),
        matches,
        negated: false,
    } = test
        && matches!(matches.as_slice(),[s] if s.greatest_power)
        && matches!(then, Effect::Destroy{what} if what==target)
    {
        return format!(
            "{} if no other creature has greater power",
            effect(mode, then)
        );
    }
    if let Condition::Is {
        what: ObjRef::Target(0),
        matches,
        negated: false,
    } = test
        && matches.as_slice()
            == [Selector {
                attacking: Some(true),
                ..Default::default()
            }]
        && matches!(
            then,
            Effect::AttachAny {
                target: 0,
                auras: false,
                equipment: true
            }
        )
    {
        return "if that creature is attacking, you may attach any number of Equipment you control to it".into();
    }
    // CR 608.2b. The status is checked only at resolution.
    if let Condition::Is {
        what: ObjRef::Target(0),
        matches,
        negated: false,
    } = test
        && let [s] = matches.as_slice()
        && let Some(tapped) = s.tapped
        && let Effect::May(destroy) = then
        && matches!(
            destroy.as_ref(),
            Effect::Destroy {
                what: ObjRef::Target(0)
            }
        )
    {
        let status = if tapped { "tapped" } else { "untapped" };
        return format!("{} if it's {status}", effect(mode, then));
    }
    // D-1120. Both instructions put counters on the same
    // optional target. The quantity already says “up to”.
    if let Condition::Is {
        what: target @ ObjRef::Target(_),
        matches,
        negated: false,
    } = test
        && matches.as_slice() == [Selector::default()]
        && let Effect::ChooseOne {
            who: PlayerRef::You,
            options,
        } = then
        && let [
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
        ] = options.as_slice()
        && a == target
        && b == target
    {
        return format!(
            "put your choice of {} or {} on {}",
            counters_phrase(x, *first),
            counters_phrase(y, *second),
            obj(mode, *target)
        );
    }
    // D-1000. The same card is the subject of both options.
    if let Condition::Compare {
        amount: Amount::Noted(sels),
        cmp: Cmp::AtLeast,
        n: 1,
    } = test
        && matches!(sels.as_slice(), [sel] if *sel == (Selector {token:Some(false),..Selector::default()}))
        && let Effect::ChooseOne {
            who: PlayerRef::You,
            options,
        } = then
        && let [
            now @ Effect::PutInto {
                what: ObjRef::Noted,
                to: CardDest::Battlefield { .. },
                ..
            },
            later @ Effect::DelayedTrigger {
                objects: Some(ObjRef::Noted),
                one: true,
                ..
            },
        ] = options.as_slice()
    {
        return format!(
            "you may {} under its owner's control. If you don't, {}",
            effect(mode, now).replace("those cards", "that card"),
            effect(mode, later)
        );
    }
    format!("{}, {}", condition(test), effect(mode, then))
}

pub(super) fn pay_for_each_counter(
    mode: &Mode,
    kind: &CounterKind,
    cost: &Cost,
    unpaid: &Effect,
) -> String {
    if cost.sacrifice.is_some() {
        return format!(
            "you may {} for each {} counter on this permanent. If you don't, {}",
            cost_words(cost),
            counter(*kind),
            effect(mode, unpaid)
        );
    }
    // Mana and life payments, for example "{B} and 1 life".
    let mut parts = Vec::new();
    if let Some(m) = &cost.mana {
        parts.push(m.to_text());
    }
    if cost.life > 0 {
        parts.push(format!("{} life", cost.life));
    }
    format!(
        "you may pay {} for each {} counter on this permanent. If you don't, {}",
        join(parts, "and"),
        counter(*kind),
        effect(mode, unpaid)
    )
}
