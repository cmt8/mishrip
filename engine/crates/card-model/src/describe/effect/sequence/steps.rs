//! Keep references and quantities consistent between consecutive instructions.

use super::super::super::{
    LASTING, acts_on_group, amount_of, attach_it, capitalize, card_type, continuous,
    counters_phrase, delayed_objects, is_reflexive, join, keyword_list, moves_one_card, notes_one,
    player, rule_after_tapping, selector, target_group_text, with_article,
};
use super::super::effect;
use crate::{
    Amount, Calc, CardDest, CardType, CardZone, Cmp, Condition, ContinuousEffect, CopyWhat,
    DelayWindow, Effect, Measure, Mode, ObjRef, PlayerRef, Selector, TargetFilter, Who,
};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub(super) fn separate(mode: &Mode, v: &[Effect]) -> String {
    // A single noted card is referred to as "that card" until the
    // next noted instruction.
    let mut single = false;
    // One object just noted is "it" to an attach after it ("create a 0/0 black
    // Phyrexian Germ creature token, then attach this Equipment to it").
    let mut one_noted = false;
    let mut amassed = false;
    let mut parts = Vec::new();
    for (i, x) in v.iter().enumerate() {
        let text = effect(mode, x);
        let text = prior_action(text, i, v, x);
        let text = shared_targets(text, mode, i, v, x);
        let text = affected_objects(text, mode, i, v, x);
        let text = earlier_choices(text, i, v, x);
        let text = pronouns(text, x, amassed, one_noted, single);
        if matches!(
            x,
            Effect::ChooseMarkedExile(_)
                | Effect::ExileForCast(crate::ExileForCast::OpponentNonland)
        ) {
            single = true;
        }
        if let Effect::Note(inner) = x {
            single = moves_one_card(inner);
            one_noted = notes_one(inner);
            amassed = matches!(**inner, Effect::Amass { .. });
        }
        if !text.is_empty() {
            // A permission about what was just moved is a sentence of its own, as
            // printed ("Exile the top card of your library. You may play that card
            // this turn."), not a next step.
            let own = matches!(
                x,
                Effect::CombatLasting {
                    about: Some(ObjRef::Noted),
                    ..
                } | Effect::Lasting {
                    about: Some(ObjRef::Noted),
                    ..
                }
            ) || matches!(
                x,
                Effect::DelayedTrigger {
                    every_time: true,
                    ..
                }
            ) || is_reflexive(x)
                || (matches!(
                    x,
                    Effect::DelayedTrigger {
                        objects: Some(ObjRef::Noted),
                        one: true,
                        window: DelayWindow::Next,
                        ..
                    }
                ) && i > 0
                    && matches!(&v[i-1],Effect::Note(enter) if matches!(**enter,
                                Effect::ChooseCards{from:CardZone::Graveyard, to:CardDest::Battlefield{..}, from_all:true,..})))
                || matches!(x, Effect::If { then, .. } if is_reflexive(then))
                || matches!(x, Effect::Pay { paid, .. } if is_reflexive(paid));
            parts.push((own, text));
        }
    }
    // (And what follows one is a sentence of its own too: "… you may play those
    // cards. You may play an additional land this turn.")
    let mut out = String::new();
    let mut after_own = false;
    for (i, (own, text)) in parts.into_iter().enumerate() {
        let own_sentence = own || after_own;
        if i > 0 {
            out.push_str(if own_sentence { ". " } else { ". Then " });
        }
        out.push_str(&if own_sentence && i > 0 {
            capitalize(&text)
        } else {
            text
        });
        after_own = own;
    }
    out
}

fn prior_action(mut text: String, i: usize, v: &[Effect], x: &Effect) -> String {
    // D-2354. Both quantities refer to the same discards.
    if let Some(Effect::Note(hand)) = v.first()
        && matches!(hand.as_ref(), Effect::DiscardHand{who:PlayerRef::You,cards,reveal:false} if cards.is_empty())
    {
        match x {
            Effect::AddMana {
                who: PlayerRef::You,
                mana,
                amount: Amount::Noted(n),
            } if n.is_empty() => {
                text = format!("add {} for each card discarded this way", mana.symbol())
            }
            Effect::Draw {
                who: PlayerRef::You,
                amount: Amount::Calc(n, Calc::Plus(1)),
            } if matches!(n.as_ref(), Amount::Noted(cards) if cards.is_empty()) => {
                text = "draw that many cards plus one".into()
            }
            _ => {}
        }
    }
    // D-2000. A counted group uses the successful exiles.
    if i > 0
        && let Effect::AddMana {
            who: PlayerRef::You,
            mana,
            amount: Amount::Noted(group),
        } = x
        && group.is_empty()
        && let Effect::Note(batch) = &v[i - 1]
        && matches!(batch.as_ref(),Effect::EachTarget(inner) if matches!(inner.as_ref(),Effect::Exile{..}))
    {
        text = format!("add {} for each card exiled this way", mana.symbol());
    }
    // D-2131. A rule on the preceding target lasts only
    // while its source stays on the battlefield.
    if i > 0
        && let Effect::Suspect { what, .. } = &v[i - 1]
        && let Effect::Lasting {
            about: Some(target),
            abilities,
            while_source: true,
            ..
        } = x
        && target == what
        && let [rule] = abilities.as_slice()
    {
        text = format!(
            "as long as this permanent remains on the battlefield, {LASTING}{rule}|that creature{LASTING}"
        );
    }
    // D-1370. A group can include noncreatures.
    if let Some(Effect::Note(group)) = v.first()
        && (matches!(group.as_ref(),Effect::ApplyAll{effects,..} if effects.as_slice()==[ContinuousEffect::GainControl])
            || matches!(
                group.as_ref(),
                Effect::GainGoadedOrSuspected | Effect::ApplyControlled { .. }
            ))
    {
        match x {
            Effect::Untap {
                what: ObjRef::Noted,
            } => text = "untap them".into(),
            Effect::Apply {
                what: ObjRef::Noted,
                effects,
                until_end_of_turn: true,
            } if let [ContinuousEffect::AddKeywords(ks)] = effects.as_slice() => {
                text = format!(
                    "they gain {} until end of turn",
                    join(keyword_list(ks), "and")
                )
            }
            _ => {}
        }
    }
    text
}

fn shared_targets(mut text: String, mode: &Mode, i: usize, v: &[Effect], x: &Effect) -> String {
    // D-2457, D-2816. The second instruction binds the
    // same X targets, without a second targeting word.
    if i == 1
        && mode.variable_targets() == Some(crate::VariableTargets::ExactlyX)
        && mode.targets == [TargetFilter::Creature]
        && let Effect::EachTarget(first) = &v[0]
        && let Effect::EachTarget(second) = match x {
            Effect::If { then, .. } => then.as_ref(),
            other => other,
        }
        && matches!(
            (first.as_ref(), second.as_ref()),
            (
                Effect::Tap {
                    what: ObjRef::Target(0)
                },
                Effect::Lasting {
                    about: Some(ObjRef::Target(0)),
                    ..
                }
            ) | (
                Effect::Lasting {
                    about: Some(ObjRef::Target(0)),
                    ..
                },
                Effect::Apply {
                    what: ObjRef::Target(0),
                    ..
                }
            )
        )
    {
        text = text.replacen("each of X target creatures", "each of those creatures", 1);
    }
    if i == 1
        && let [Effect::EachTarget(tap), Effect::EachTarget(place)] = v
        && matches!(
            **tap,
            Effect::Tap {
                what: ObjRef::Target(0)
            }
        )
        && let Some((yours, kind, n)) = place.target_counters_by_control()
    {
        let who = if yours {
            "you control"
        } else {
            "you don't control"
        };
        text = format!(
            "put {} on each of those creatures {who}",
            counters_phrase(&Amount::Fixed(n), kind)
        );
    }
    if i == 1
        && let [Effect::EachTarget(mill), Effect::EachTarget(loss)] = v
        && matches!(**mill, Effect::Mill { .. })
        && let Effect::LoseLife { amount, .. } = loss.as_ref()
    {
        text = format!("each of those players loses {}", amount_of(amount, "life"));
    }
    // D-734. A second instruction refers to the same
    // chosen players, with no second target designation.
    if i == 1
        && let [Effect::EachTarget(loss), Effect::EachTarget(sacrifice), ..] = v
        && matches!(**loss, Effect::LoseLife { .. })
        && matches!(**sacrifice, Effect::Sacrifice { .. })
    {
        let who = player(mode, PlayerRef::Target(0));
        text = effect(mode, sacrifice).replacen(&who, "each of those players", 1);
    }
    // CR 110.2a. The creature and the returning Aura can
    // come under different players' control.
    if i == 0
        && let [
            Effect::Note(moved),
            Effect::DelayedTrigger {
                objects: Some(ObjRef::Noted),
                ..
            },
        ] = v
        && matches!(
            **moved,
            Effect::ReturnToBattlefield {
                what: ObjRef::TriggeringCard
            }
        )
    {
        text.push_str(" under its owner's control");
    }
    // D-1357. Test the token after the copy instruction.
    if i == 1
        && matches!(&v[0],Effect::Note(inner) if matches!(inner.as_ref(), Effect::CopyPermanent{what:CopyWhat::Obj(ObjRef::Target(0)),count:Amount::Fixed(1),..}))
        && let Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(sels),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then,
        } = x
        && sels.as_slice()
            == [Selector {
                subtypes: alloc::vec!["Aura".into()],
                ..Selector::default()
            }]
        && let Effect::Seq(parts) = then.as_ref()
        && let [untap @ Effect::Untap { .. }, scry @ Effect::Scry { .. }] = parts.as_slice()
    {
        text = format!(
            "if the token is an Aura, {}, then {}",
            effect(mode, untap),
            effect(mode, scry)
        );
    }
    // D-879. Count the milled cards once, then apply
    // the conditional instruction once if any qualify.
    if i == 1
        && matches!(&v[0], Effect::Note(inner) if matches!(inner.as_ref(), Effect::Mill{..}))
        && let Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(sels),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then,
        } = x
        && sels.as_slice()
            == [Selector {
                types: alloc::vec![CardType::Land],
                ..Selector::default()
            }]
    {
        text = format!("if a land card was milled this way, {}", effect(mode, then));
    }
    // D-1566. A single card returned from a graveyard
    // is the subject of the following instruction.
    if i > 0
        && matches!(&v[i-1], Effect::Note(e)
                    if matches!(**e,Effect::ReturnToHand{what:ObjRef::Target(j)}
                        if matches!(mode.targets.get(j as usize),Some(TargetFilter::CardInGraveyard{..}))))
    {
        for what in ["power", "toughness", "mana value"] {
            text = text.replace(
                &format!("the total {what} of those cards"),
                &format!("that card's {what}"),
            );
        }
    }
    // D-760. A question about the returned permanent,
    // not the new card in the owner's hand.
    if i == 1
        && matches!(&v[0], Effect::Note(inner) if matches!(inner.as_ref(),
                    Effect::ReturnToHand{..}|Effect::ChooseCards{from:CardZone::Battlefield,to:CardDest::Hand,count:Amount::Fixed(1),..}))
        && let Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(sels),
                    cmp: Cmp::AtLeast | Cmp::Exactly,
                    n: 1,
                },
            then,
        } = x
        && let [s] = sels.as_slice()
    {
        if *s == Selector::default() {
            text = format!(
                "if a permanent was returned this way, {}",
                effect(mode, then)
            );
        } else if *s
            == (Selector {
                controller: Who::You,
                ..Selector::default()
            })
        {
            text = format!("if you controlled that permanent, {}", effect(mode, then));
        } else if let [name] = s.subtypes.as_slice()
            && *s
                == (Selector {
                    subtypes: s.subtypes.clone(),
                    other: s.other,
                    ..Selector::default()
                })
        {
            text = if s.other {
                format!(
                    "if another {name} was returned this way, {}",
                    effect(mode, then)
                )
            } else {
                format!("if it was {}, {}", with_article(name), effect(mode, then))
            };
        }
    }
    text
}

fn affected_objects(mut text: String, mode: &Mode, i: usize, v: &[Effect], x: &Effect) -> String {
    if i > 0
        && matches!(&v[i-1],Effect::Note(inner) if matches!(**inner,Effect::Destroy {..}))
        && let Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Noted(cards),
                    cmp: Cmp::AtLeast,
                    n: 1,
                },
            then,
        } = x
        && let [s] = cards.as_slice()
        && let [ty] = s.types.as_slice()
        && *s
            == (Selector {
                types: s.types.clone(),
                ..Selector::default()
            })
    {
        text = format!(
            "if {} was destroyed this way, {}",
            with_article(card_type(*ty)),
            effect(mode, then)
        );
    }
    if i > 0
        && matches!(&v[i-1],Effect::Note(inner) if matches!(**inner,Effect::Destroy {..}))
        && matches!(
            x,
            Effect::GainLife {
                who: PlayerRef::You,
                amount: Amount::NotedTotal(Measure::Toughness)
            }
        )
    {
        text =
            "if that creature is destroyed this way, you gain life equal to its toughness".into();
    }
    if i > 0
        && matches!(&v[i-1], Effect::Note(batch) if matches!(**batch, Effect::CopyPermanent { what:CopyWhat::EachTarget|CopyWhat::LinkedPerOpponent|CopyWhat::AttackingOtherOpponents|CopyWhat::DestroyedThisWay|CopyWhat::OwnedExileCreaturesWithCounter(_),.. }))
        && matches!(
            x,
            Effect::DelayedTrigger {
                objects: Some(ObjRef::Noted),
                ..
            }
        )
    {
        text = text.replace(&format!("|them{LASTING}"), &format!("|tokens{LASTING}"));
    }
    if i > 0
        && let Effect::Note(batch) = &v[i - 1]
        && let Effect::GrantCreatedTokens { create, .. } = batch.as_ref()
    {
        let subject = if notes_one(create) {
            "that token"
        } else {
            "each of those tokens"
        };
        text = text
            .replace("|each of those permanents", &format!("|{subject}"))
            .replace(&format!("|them{LASTING}"), &format!("|tokens{LASTING}"));
    }
    if i > 0
        && let Effect::Note(batch) = &v[i - 1]
        && matches!(
            **batch,
            Effect::CopyPermanent {
                what: CopyWhat::Obj(_),
                count: Amount::Fixed(1),
                ..
            }
        )
        && matches!(
            x,
            Effect::Apply {
                what: ObjRef::Noted,
                ..
            }
        )
    {
        text = text.replacen("those cards", "that token", 1).replacen(
            "that token has ",
            "that token gains ",
            1,
        );
    }
    if i > 0
        && matches!(&v[i-1], Effect::Note(batch) if matches!(**batch, Effect::PutCountersAll { .. }))
        && let Effect::ApplyUntil {
            what: ObjRef::Noted,
            effects,
            until,
        } = x
    {
        text = format!(
            "those creatures {} {}",
            continuous(effects, true),
            until.text()
        );
    }
    if i > 0
        && matches!(&v[i-1], Effect::Note(batch) if matches!(**batch, Effect::CopyPermanent{..}))
        && matches!(x, Effect::ApplyAll { .. })
    {
        text = text.replace("among those cards", "among those tokens");
    }
    // D-1121. The excluded group consists of the tokens
    // created by the immediately preceding instruction.
    if i > 0
        && matches!(&v[i-1], Effect::Note(batch) if matches!(**batch, Effect::CopyPermanent{..}))
        && let Effect::MoveAll {
            from: CardZone::Battlefield,
            whose: PlayerRef::Each,
            to: CardDest::Exile,
            cards,
            stat: None,
            ..
        } = x
        && let [s] = cards.as_slice()
        && s.token == Some(true)
        && s.noted == Some(false)
        && !s.other
    {
        text = format!(
            "exile all other {}",
            selector(
                &Selector {
                    noted: None,
                    ..s.clone()
                },
                true
            )
        );
    }
    // D-257. The following instruction has no additional
    // targets. Keep the singular verb in “each of those …”.
    if let [g] = mode.groups.as_slice()
        && g.first == 0
        && usize::from(g.count) == mode.targets.len()
        && acts_on_group(x, g)
        && v[..i].iter().any(|e| acts_on_group(e, g))
        && matches!(
            mode.targets.first(),
            Some(TargetFilter::Creature | TargetFilter::Permanent(_))
        )
    {
        text = text.replace(&target_group_text(mode, g), "each of those permanents");
    }
    text
}

fn earlier_choices(mut text: String, i: usize, v: &[Effect], x: &Effect) -> String {
    if i > 0
        && matches!(
            x,
            Effect::Lasting {
                about: Some(ObjRef::Noted),
                ..
            }
        )
        && matches!(v[i - 1], Effect::PutOneExiledLand)
    {
        // D-957. Validation requires exactly one free cast
        // for each nonland type, all until end of turn.
        text = "until end of turn, for each nonland card type, you may cast a spell of that type from among the exiled cards without paying its mana cost".into();
    }
    if i > 0
        && matches!(
            x,
            Effect::Lasting {
                about: Some(ObjRef::Noted),
                ..
            }
        )
        && let Effect::Imprint(inner) = &v[i - 1]
        && matches!(
            **inner,
            Effect::ExileTop {
                who: PlayerRef::Target(0),
                count: Amount::Fixed(1)
            }
        )
    {
        text = text
            .replace(
                &format!("|those cards{LASTING}"),
                &format!("|that card{LASTING}"),
            )
            .replace("they remain there", "it remains in exile");
    }
    if i > 0
        && matches!(
            x,
            Effect::Lasting {
                about: Some(ObjRef::Noted),
                ..
            }
        )
        && matches!(v[i - 1], Effect::ChooseExiledForPlay)
    {
        text = text.replace(
            &format!("|those cards{LASTING}"),
            &format!("|that card{LASTING}"),
        );
    }
    if i > 0
        && matches!(
            x,
            Effect::Lasting {
                about: Some(ObjRef::Noted),
                ..
            }
        )
        && let Effect::Note(group) = &v[i - 1]
        && matches!(**group, Effect::GoadAll(_) | Effect::ApplyAll { .. })
    {
        let which = if matches!(**group, Effect::GoadAll(_)) {
            "those creatures"
        } else {
            "those permanents"
        };
        text = text.replace(
            &format!("|those cards{LASTING}"),
            &format!("|{which}{LASTING}"),
        );
    }
    if i > 0
        && let Effect::Note(choice) = &v[i - 1]
        && matches!(**choice, Effect::ChooseCounterRecipient { .. })
        && let Effect::Apply {
            what: ObjRef::Noted,
            effects,
            until_end_of_turn,
        } = x
        && let [ContinuousEffect::AddKeywords(ks)] = effects.as_slice()
    {
        let duration = if *until_end_of_turn {
            " until end of turn"
        } else {
            ""
        };
        text = format!("it gains {}{duration}", join(keyword_list(ks), "and"));
    }
    if i > 0
        && let Effect::Note(moved) = &v[i - 1]
        && matches!(
            **moved,
            Effect::PutInto {
                what: ObjRef::LinkedCreatures,
                ..
            }
        )
        && let Effect::Apply {
            what: ObjRef::Noted,
            effects,
            until_end_of_turn: false,
        } = x
        && let [ContinuousEffect::AddKeywords(ks)] = effects.as_slice()
    {
        text = format!("those creatures gain {}", join(keyword_list(ks), "and"));
    }
    // D-134: “Tap up to two target creatures. Those creatures …”.
    // The same permanents, without repeating the word “target”.
    if i > 0
        && let Some(a) = rule_after_tapping(&v[i - 1], x)
    {
        text = format!("{LASTING}{a}|those permanents{LASTING}");
    }
    text
}

fn pronouns(mut text: String, x: &Effect, amassed: bool, one_noted: bool, single: bool) -> String {
    if amassed {
        for what in ["power", "toughness", "mana value"] {
            text = text.replace(
                &format!("the total {what} of those cards"),
                &format!("the amassed Army's {what}"),
            );
        }
        text = text.replace("those cards", "the amassed Army");
    }
    if one_noted || single {
        text = attach_it(text);
    }
    if single {
        // "If the number of those cards that are a land card is 1 or more" of
        // one card: "if that card is a land card".
        for tail in [" is exactly 1", " is 1 or more"] {
            let head = "if the number of those cards that are ";
            if let Some(i) = text.find(head)
                && let Some(j) = text[i + head.len()..].find(tail)
            {
                let kind = text[i + head.len()..i + head.len() + j].to_string();
                text.replace_range(
                    i..i + head.len() + j + tail.len(),
                    &format!("if that card is {kind}"),
                );
            }
        }
        // CR 110.2a. State who receives the returning
        // card, even if someone else controlled it before.
        if matches!(
            x,
            Effect::PutInto {
                what: ObjRef::Noted,
                controller: None,
                to: CardDest::Battlefield { .. },
                ..
            }
        ) {
            text = delayed_objects(&text, true).replacen("return it ", "return that card ", 1);
        }
        // (Not "the number of those cards" and the like: those count.)
        text = text
            .replace(
                &format!("|those cards{LASTING}"),
                &format!("|that card{LASTING}"),
            )
            .replace("copy of those cards", "copy of that card")
            .replace("copies of those cards", "copies of that card")
            .replace("put those cards ", "put that card ")
            .replace("return those cards ", "return that card ")
            .replace("counter on those cards", "counter on that card")
            .replace("counters on those cards", "counters on that card")
            .replace("cast one of those cards ", "cast that card ")
            .replace(
                "for as long as they remain there",
                "for as long as it remains there",
            );
        if let Some(rest) = text.strip_prefix("those cards ") {
            text = format!("that card {rest}");
        }
    }
    text
}
