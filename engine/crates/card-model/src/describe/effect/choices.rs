//! Dividing, voting, flipping coins and choosing modes.

use super::super::{
    TOKEN, counter, join, lower_first, num, obj, ordinal, player, quantity, target, verb, verb_you,
};
use super::effect;
use crate::{
    Amount, CardDest, CardType, ContinuousEffect, DamageBy, Effect, FriendOrFoe, Keyword, Measure,
    Mode, ObjRef, OpponentChoices, PileSeparator, PlayerRef, Selector, TargetFilter, TargetRef,
    ThreeDestinations, VillainousChoice, VoteRule,
};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub(super) fn flip_until_stop(mode: &Mode, rewards: &[Effect]) -> String {
    let mut text = String::from(
        "flip a coin. After each win you may stop or flip again. If you lose, you get none of the following effects",
    );
    for (i, reward) in rewards.iter().enumerate() {
        let wins = i + 1;
        let flips = if wins == 1 { "flip" } else { "flips" };
        text.push_str(&format!(
            ". If you stop after winning at least {wins} {flips}, {}",
            effect(mode, reward)
        ));
    }
    text
}

pub(super) fn flip_coin(
    mode: &Mode,
    who: &PlayerRef,
    count: &Option<u32>,
    no_call: &bool,
    won_or_heads: &Effect,
    lost_or_tails: &Effect,
) -> String {
    let actor = player(mode, *who);
    if let Effect::GainAndRetargetSpell { what } = won_or_heads
        && matches!(lost_or_tails, Effect::Counter { what: lost } if lost == what)
        && *who == PlayerRef::You
        && *count == Some(1)
        && !no_call
    {
        return format!(
            "choose {}, then flip a coin. If you win the flip, gain control of that spell and you may choose new targets for it. If you lose the flip, counter that spell",
            target(mode, *what)
        );
    }
    let mut out = verb(&actor, "flip", "flips");
    match count {
        None => out.push_str(&format!(
            " a coin until {} a flip",
            verb_you(&actor, "lose", "loses")
        )),
        Some(1) => out.push_str(" a coin"),
        Some(n) => out.push_str(&format!(" {n} coins")),
    }
    for (yes, e) in [(true, won_or_heads), (false, lost_or_tails)] {
        if matches!(e, Effect::Seq(v) if v.is_empty()) {
            continue;
        }
        let condition = if *no_call {
            let which = if *count == Some(1) {
                "it"
            } else {
                "at least one"
            };
            let face = if yes { "heads" } else { "tails" };
            format!("{which} comes up {face}")
        } else {
            let act = if yes {
                verb_you(&actor, "win", "wins")
            } else {
                verb_you(&actor, "lose", "loses")
            };
            let which = if *count == Some(1) {
                "the"
            } else {
                "at least one"
            };
            format!("{act} {which} flip")
        };
        out.push_str(&format!(". If {condition}, {}", effect(mode, e)));
    }
    out
}

pub(super) fn friend_or_foe(rule: &FriendOrFoe) -> String {
    let actions = match rule {
        crate::FriendOrFoe::SearchOrSacrifice => {
            "Each friend searches their library for a land card, puts it onto the battlefield tapped, then shuffles. Each foe sacrifices an artifact or enchantment they control"
        }
        crate::FriendOrFoe::RedrawOrDamage => {
            "Each friend discards their hand, then draws that many cards plus one. This spell deals damage to each foe equal to the number of cards in that player's hand"
        }
        crate::FriendOrFoe::GrowOrTap => {
            "Each friend puts a +1/+1 counter on each creature they control. Each foe chooses an untapped creature they control, then taps the others"
        }
        crate::FriendOrFoe::CopyOrReturn => {
            "Each friend creates a token that's a copy of a creature they control. Each foe returns a creature they control to its owner's hand"
        }
        crate::FriendOrFoe::RecoverOrSacrifice => {
            "Each friend returns a creature card from their graveyard to their hand. Each foe sacrifices a creature they control"
        }
    };
    format!("for each player, choose friend or foe. {actions}")
}

pub(super) fn villainous_choice(choice: &VillainousChoice) -> String {
    match choice {
        crate::VillainousChoice::DrawOrDiscardAfterLoss { at_least } => format!(
            "each opponent who lost {at_least} or more life this turn faces a villainous choice — you draw a card, or that player discards a card"
        ),
        crate::VillainousChoice::DiscardOrCast { count } => format!(
            "target opponent faces a villainous choice — they discard {}, or you may cast a spell from your hand without paying its mana cost",
            quantity(&Amount::Fixed(*count), "card", "cards")
        ),
    }
}

pub(super) fn private_piles(mode: &Mode, count: &u32, separator: &PileSeparator) -> String {
    use crate::PileSeparator;
    let top = if *count == 1 {
        "the top card".into()
    } else {
        format!("the top {} cards", num(*count))
    };
    let pronoun = if *count == 1 { "it" } else { "them" };
    let piles = format!("{pronoun} into a face-down pile and a face-up pile");
    let put = "into your hand and the other into your graveyard";
    match separator {
        PileSeparator::Opponent => format!(
            "choose an opponent. They look at {top} of your library and separate {piles}. Put one pile {put}"
        ),
        PileSeparator::TargetOpponent => format!(
            "{} looks at {top} of your library and separates {piles}. Put one pile {put}",
            target(mode, TargetRef::Target(0))
        ),
        PileSeparator::You => format!(
            "look at {top} of your library and separate {piles}. An opponent chooses one of those piles. Put that pile {put}"
        ),
    }
}

pub(super) fn divide_three(places: &ThreeDestinations) -> String {
    use crate::ThreeDestinations::*;
    let last_two = match places {
        HandTopBottom => "one on top of your library, and one on the bottom of your library",
        HandGraveyardBottom => "one into your graveyard, and one on the bottom of your library",
        HandBottomExile => "one on the bottom of your library, and exile one",
    };
    format!("look at the top three cards of your library. Put one into your hand, {last_two}")
}

pub(super) fn opponents_choose(choices: &OpponentChoices) -> String {
    use crate::{GroupReward, OpponentChoices};
    let words: Vec<_> = choices.words().into_iter().map(lower_first).collect();
    match choices {
        OpponentChoices::Public(options) => {
            let mut text = format!("each opponent chooses {}", join(words.clone(), "or"));
            for (word, (_, result)) in words.iter().zip(options) {
                let action=match result {
                            GroupReward::BorrowCreatures=>"gain control of a creature that player controls until end of turn. Untap those creatures and they gain haste until end of turn".into(),
                            GroupReward::DrawAndToken(token)=>format!("you draw a card and create {TOKEN}one|{token}{TOKEN}"),
                            GroupReward::SharedToken(token)=>format!("you and that player each create {TOKEN}one|{token}{TOKEN}"),
                            GroupReward::SharedDraw=>"you and that player each draw a card".into(),
                        };
                text.push_str(&format!(". For each player who chose {word}, {action}"));
            }
            text
        }
        OpponentChoices::SecretDamage {
            unanimous, split, ..
        } => format!(
            "each opponent secretly chooses {} or {}, then the choices are revealed. If each opponent chose {}, this spell deals {} damage to each of them. If each opponent chose {}, this spell deals {} damage to each of them. Otherwise, this spell deals {split} damage to each opponent who chose {}",
            words[0], words[1], words[0], unanimous[0], words[1], unanimous[1], words[0]
        ),
    }
}

pub(super) fn vote(rule: &VoteRule) -> String {
    use crate::VoteRule;
    let ballot = match rule {
                VoteRule::SecretDamageAndDraw {per_vote} => return format!("each player secretly votes for another player, then those votes are revealed. For each vote an opponent received, this spell deals {per_vote} damage to that player and each creature that player controls. For each vote you received, draw a card"),
                VoteRule::DenyOrDuplicate => return "choose target instant or sorcery spell. Starting with you, each player votes for denial or duplication. If denial gets more votes, counter that spell. Otherwise, copy it. You may choose new targets for the copy".into(),
                VoteRule::PlaneswalkOrChaos=>"for planeswalk or chaos. If planeswalk gets more votes, planeswalk. Otherwise, chaos ensues".into(),
                VoteRule::Counted(rule)=>{
                    use crate::CountedVote::*;
                    match rule{
                        EvidenceOrBribery=>"for evidence or bribery. For each evidence vote, investigate. For each bribery vote, create a Treasure token",
                        StrengthOrNumbers=>"for strength or numbers. Put a +1/+1 counter on this creature for each strength vote and create a 1/1 white Soldier creature token for each numbers vote",
                        ProfitOrSecurity=>"for profit or security. Create two Treasure tokens for each profit vote. Put a +1/+1 counter on each creature you control for each security vote",
                        SproutOrHarvest=>"for sprout or harvest. Put two +1/+1 counters on this creature for each sprout vote. You gain 3 life for each harvest vote",
                        WildOrFree=>"for wild or free. Reveal cards from the top of your library until you reveal a creature card for each wild vote. Put those creatures onto the battlefield, then shuffle the rest into your library. You may put up to one permanent card from your hand onto the battlefield for each free vote",
                        DeathOrTaxes=>"for death or taxes. Each opponent sacrifices a creature for each death vote and discards a card for each taxes vote",
                    }.into()
                }
                VoteRule::TimeOrMoney=>"for time or money. For each time vote, take an extra turn after this one. For each money vote, choose a permanent owned by the voter and gain control of it".into(),
                VoteRule::ExileNonland=>"for a nonland permanent you don't control. Exile each permanent with the most votes or tied for most votes".into(),
                VoteRule::TimeOrKnowledge(n)=>format!("for time or knowledge. If time gets more votes, take an extra turn after this one. If knowledge gets more votes or the vote is tied, draw {}",quantity(&Amount::Fixed(*n),"card","cards")),
            };
    format!("starting with you, each player votes {ballot}")
}

pub(super) fn choose_one(mode: &Mode, who: &PlayerRef, options: &[Effect]) -> String {
    if *who == PlayerRef::Target(0)
        && mode.targets == [TargetFilter::Opponent]
        && let [
            Effect::DealDamage {
                to: TargetRef::Target(0),
                by: DamageBy::This,
                amount: Amount::Fixed(n),
            },
            Effect::ReturnToHand {
                what: ObjRef::TriggeringCard,
            },
        ] = options
    {
        return format!(
            "return that card to your hand unless target opponent has this permanent deal {n} damage to them"
        );
    }
    // D-2215. The target's controller may decline even if
    // the permanent is indestructible.
    if *who == PlayerRef::ControllerOf(0)
        && matches!(
            options,
            [
                Effect::DealDamage {
                    to: TargetRef::Players(PlayerRef::ControllerOf(0)),
                    by: DamageBy::This,
                    amount: Amount::SourcePower
                },
                Effect::Destroy {
                    what: ObjRef::Target(0)
                },
            ]
        )
    {
        return format!(
            "destroy {} unless its controller has this permanent deal damage equal to its power to them",
            obj(mode, ObjRef::Target(0))
        );
    }
    if let [
        put @ Effect::PutCounters {
            what: ObjRef::ThisCard,
            ..
        },
        back @ Effect::ReturnFromExileAndDraw(_),
    ] = options
    {
        return format!(
            "you may {}. If you don't, {}",
            effect(mode, put),
            effect(mode, back)
        );
    }
    if *who == PlayerRef::You
        && let [
            Effect::AddMana {
                who: PlayerRef::You,
                mana,
                amount,
            },
            Effect::SacrificeThis,
        ] = options
    {
        let count = match amount {
            Amount::CountersOnThis(kind) => Some((1, *kind)),
            Amount::Calc(base, crate::Calc::Times(n @ 1..=255)) => match **base {
                Amount::CountersOnThis(kind) => Some((*n, kind)),
                _ => None,
            },
            _ => None,
        };
        if let Some((n, kind)) = count {
            return format!(
                "you may add {} for each {} counter on this permanent. If you don't, sacrifice it",
                mana.symbol().repeat(n as usize),
                counter(kind)
            );
        }
    }
    // CR 608.2d. These are two instructions selected during
    // resolution. Both remain legal with an empty battlefield.
    if *who == PlayerRef::You
        && let [Effect::DestroyAll(a), Effect::DestroyAll(b)] = options
        && *a
            == (Selector {
                types: alloc::vec![CardType::Artifact],
                ..Selector::default()
            })
        && *b
            == (Selector {
                types: alloc::vec![CardType::Enchantment],
                ..Selector::default()
            })
    {
        return "choose artifact or enchantment. Destroy all permanents of the chosen type".into();
    }
    // D-824. Life loss is distinct from damage.
    if let PlayerRef::Target(i) = who
        && let [
            Effect::Draw {
                who: PlayerRef::You,
                amount: a,
            },
            Effect::Seq(otherwise),
        ] = options
        && let [
            Effect::Note(mill),
            Effect::LoseLife {
                who: PlayerRef::Target(j),
                amount: Amount::NotedTotal(Measure::ManaValue),
            },
        ] = otherwise.as_slice()
        && i == j
        && matches!(
            **mill,
            Effect::Mill {
                who: PlayerRef::You,
                ..
            }
        )
    {
        return format!(
            "{} may have you draw {}. If they don't, {}, then that player loses life equal to the total mana value of those cards",
            player(mode, *who),
            quantity(a, "card", "cards"),
            effect(mode, mill)
        );
    }
    // D-592. A single opponent chooses whether you draw. Only
    // declining leads to the mill and the ensuing damage.
    if let PlayerRef::Target(i) = who
        && let [
            Effect::Draw {
                who: PlayerRef::You,
                amount: a,
            },
            Effect::Seq(otherwise),
        ] = options
        && let [
            Effect::Note(mill),
            Effect::DealDamage {
                to: TargetRef::Players(PlayerRef::Target(j)),
                amount: Amount::NotedTotal(Measure::ManaValue),
                by: DamageBy::This,
            },
        ] = otherwise.as_slice()
        && i == j
        && matches!(
            **mill,
            Effect::Mill {
                who: PlayerRef::You,
                ..
            }
        )
    {
        return format!(
            "{} may have you draw {}. If they don't, {}, then this permanent deals damage to that player equal to the total mana value of those cards",
            player(mode, *who),
            quantity(a, "card", "cards"),
            effect(mode, mill)
        );
    }
    // D-354. Give the common target once in the card text.
    // Each option still names its individual quality on resolution.
    if *who == PlayerRef::You
        && let Some(Effect::Apply { what, .. }) = options.first()
    {
        for (choices, label) in [
            (
                &crate::Quality::COLOR_OR_COLORLESS[..],
                "colorless or from the color of your choice",
            ),
            (
                &crate::Quality::COLOR_OR_ARTIFACT[..],
                "artifacts or from the color of your choice",
            ),
            (
                &crate::Quality::CARD_TYPE_CHOICES[..],
                "the card type of your choice",
            ),
        ] {
            if options.len() == choices.len() && options.iter().zip(choices).all(|(option, q)| {
                        matches!(option, Effect::Apply {what: target, effects, until_end_of_turn: true}
                            if target == what && matches!(effects.as_slice(), [ContinuousEffect::AddKeywords(k)]
                                if k.as_slice()==[Keyword::Protection(*q)]))
                    }) {
                        return format!("{} gains protection from {label} until end of turn",obj(mode,*what));
                    }
        }
    }
    // D-256. Spell out the shared target once. The individual
    // instructions still stand alone in the owner's decision.
    if let PlayerRef::OwnerOf(i) = who
        && let [
            Effect::PutInto {
                what: ObjRef::Target(a),
                to: CardDest::LibraryTop,
                shuffle: false,
                below,
                ..
            },
            Effect::PutInto {
                what: ObjRef::Target(b),
                to: CardDest::LibraryBottom,
                shuffle: false,
                ..
            },
        ] = options
        && a == i
        && b == i
    {
        let position = if *below == 0 {
            "on the top".into()
        } else {
            format!("{} from the top", ordinal(below.saturating_add(1)))
        };
        return format!(
            "the owner of {} puts it {position} or on the bottom of their library",
            obj(mode, ObjRef::Target(*i))
        );
    }
    let who = player(mode, *who);
    let list: Vec<String> = options.iter().map(|o| effect(mode, o)).collect();
    format!(
        "{}: {}",
        verb_you(&who, "choose", "chooses"),
        list.join(", or ")
    )
}

pub(super) fn clash(
    mode: &Mode,
    with: &Option<PlayerRef>,
    won: &Effect,
    otherwise: &Effect,
) -> String {
    let mut text = String::from(if with.is_some() {
        "clash with defending player"
    } else {
        "clash with an opponent"
    });
    if !matches!(won, Effect::Seq(v) if v.is_empty()) {
        text.push_str(&format!(". If you win, {}", effect(mode, won)));
    }
    if !matches!(otherwise, Effect::Seq(v) if v.is_empty()) {
        text.push_str(&format!(". Otherwise, {}", effect(mode, otherwise)));
    }
    text
}
