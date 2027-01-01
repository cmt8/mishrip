//! Tokens, keywords that make permanents and other keyword actions.

use super::super::{
    TOKEN, amass_words, amount, card_type, join, keyword_list, num, obj, player, pluralize,
    quantity, verb,
};
use super::effect;
use crate::{
    Amount, AttackAssignment, CopyWhat, CreatureType, Effect, Keyword, ManifestMode, Mode,
    NameStickerReward, ObjRef, PlayerRef,
};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};

pub(super) fn incubate(
    mode: &Mode,
    count: &Amount,
    who: &PlayerRef,
    times: &Option<Box<Amount>>,
) -> String {
    let action = verb(&player(mode, *who), "incubate", "incubates");
    if let Some(times) = times {
        let times = match **times {
            Amount::Fixed(n) => num(n),
            _ => amount(times),
        };
        return format!("{action} {} {times} times", amount(count));
    }
    match count {
        Amount::Fixed(n) => format!("{action} {n}"),
        Amount::X => format!("{action} X"),
        _ => format!("{action} X, where X is {}", amount(count)),
    }
}

pub(super) fn investigate(mode: &Mode, token: &str, count: &Amount, who: &PlayerRef) -> String {
    let action = verb(&player(mode, *who), "investigate", "investigates");
    let text = match count {
        Amount::ControlledByTargets(kind) => format!(
            "choose any number of target players. Investigate X times, where X is the total number of {}s those players control",
            card_type(*kind)
        ),
        Amount::OpponentsWithLargerHands => {
            format!("{action} once for each opponent who has more cards in hand than you")
        }
        Amount::Fixed(1) => action,
        Amount::Fixed(2) => format!("{action} twice"),
        _ => format!("{action} {}", quantity(count, "time", "times")),
    };
    format!("{text}{TOKEN}investigate|{token}{TOKEN}")
}

pub(super) fn connive(mode: &Mode, what: &ObjRef, count: &Amount) -> String {
    let actor = obj(mode, *what);
    match count {
        Amount::Fixed(1) => format!("{actor} connives"),
        Amount::Fixed(n) => format!("{actor} connives {n}"),
        Amount::X => format!("{actor} connives X"),
        // A triggered conniver with the event's amount is
        // the combat damage source (D-162).
        Amount::TriggeringAmount if *what == ObjRef::Triggering => {
            format!("{actor} connives X, where X is the damage it dealt to that player")
        }
        _ => format!("{actor} connives X, where X is {}", amount(count)),
    }
}

pub(super) fn explore(mode: &Mode, what: &ObjRef, count: &Amount) -> String {
    let explorer = match what {
        ObjRef::Noted => "that permanent".to_string(),
        _ => obj(mode, *what),
    };
    match count {
        Amount::Fixed(1) => format!("{explorer} explores"),
        Amount::Fixed(2) => format!("{explorer} explores twice"),
        Amount::Fixed(n) => format!("{explorer} explores {n} times"),
        Amount::X => format!("{explorer} explores X times"),
        _ => format!("{explorer} explores X times, where X is {}", amount(count)),
    }
}

pub(super) fn amass(subtype: &CreatureType, count: &Amount) -> String {
    match count {
        Amount::Fixed(n) => format!("amass {}", amass_words(*subtype, *n)),
        Amount::X => format!("amass {} X", pluralize(subtype.name())),
        _ => format!(
            "amass {} X, where X is {}",
            pluralize(subtype.name()),
            amount(count)
        ),
    }
}

pub(super) fn create_attackers_per_opponent(
    token: &str,
    count: &u32,
    tapped: &bool,
    assignment: &AttackAssignment,
) -> String {
    let n = if *count == 1 {
        "one".into()
    } else {
        format!("n:{}", num(*count))
    };
    let how = if *tapped {
        "tapped+attacking"
    } else {
        "attacking"
    };
    let group = format!("{TOKEN}{n}|{token}|{how}{TOKEN}");
    match assignment {
        crate::AttackAssignment::OpponentsOrWalkers => {
            format!("for each opponent, create {group} that player or a planeswalker they control")
        }
        crate::AttackAssignment::OpponentsOnly => {
            format!("for each opponent, create {group} that player")
        }
        crate::AttackAssignment::AttackedOpponent => {
            format!("the attacking player creates {group} that opponent")
        }
    }
}

pub(super) fn grant_created_tokens(
    mode: &Mode,
    create: &Effect,
    keywords: &[Keyword],
    until_end_of_turn: &bool,
) -> String {
    let one = matches!(
        create,
        Effect::CreateToken {
            count: Amount::Fixed(1),
            ..
        } | Effect::CreateTappedToken {
            count: Amount::Fixed(1),
            ..
        } | Effect::CreateSizedToken {
            count: Amount::Fixed(1),
            ..
        } | Effect::CreateAttackingToken {
            count: Amount::Fixed(1),
            ..
        } | Effect::CopyPermanent {
            what: CopyWhat::Obj(_),
            count: Amount::Fixed(1),
            ..
        }
    );
    format!(
        "{}. {} {}{}",
        effect(mode, create),
        if one {
            "That token gains"
        } else {
            "Those tokens gain"
        },
        join(keyword_list(keywords), "and"),
        if *until_end_of_turn {
            " until end of turn"
        } else {
            ""
        }
    )
}

pub(super) fn create_token(
    mode: &Mode,
    e: &Effect,
    token: &str,
    count: &Amount,
    who: &PlayerRef,
) -> String {
    let attacking = matches!(
        e,
        Effect::CreateAttackingToken { .. }
            | Effect::CreateSizedToken {
                attacking: true,
                ..
            }
    );
    let tapped = match e {
        Effect::CreateTappedToken { .. } => true,
        Effect::CreateAttackingToken { tapped, .. } | Effect::CreateSizedToken { tapped, .. } => {
            *tapped
        }
        _ => false,
    };
    // The token's description is filled in by `expand_tokens`, which has the
    // card catalog.
    let how_many = match count {
        Amount::Fixed(1) => "one".to_string(),
        Amount::Fixed(n) => format!("n:{}", num(*n)),
        Amount::X => "n:X".to_string(),
        Amount::OpponentsWithLandEntries(_) => "one".to_string(),
        Amount::TriggeringAmount => "n:that many".to_string(),
        a => format!("eq:{}", amount(a)),
    };
    let mut explanation = String::new();
    let size = if let Effect::CreateSizedToken { stats, .. } = e {
        let mut stat = |a: &Amount, letter: &str| match a {
            Amount::Fixed(_) | Amount::X => amount(a),
            _ => {
                let separator = if explanation.is_empty() {
                    ", where "
                } else {
                    " and "
                };
                explanation.push_str(&format!("{separator}{letter} is {}", amount(a)));
                letter.to_string()
            }
        };
        let uses_x = *count == Amount::X || stats.1 == Amount::X;
        let p = stat(&stats.0, if uses_x { "N" } else { "X" });
        let t = if stats.0 == stats.1 {
            p.clone()
        } else {
            stat(&stats.1, "Y")
        };
        format!("|size={p}/{t}")
    } else {
        String::new()
    };
    if let Amount::OpponentsWithLandEntries(n) = count {
        explanation.push_str(&format!(" for each opponent who had {} or more lands enter the battlefield under their control this turn",num(*n)));
    }
    format!(
        "{} {TOKEN}{how_many}|{token}{}{size}{TOKEN}{explanation}",
        verb(&player(mode, *who), "create", "creates"),
        match (tapped, attacking) {
            (false, false) => "",
            (true, false) => "|tapped",
            (false, true) => "|attacking",
            (true, true) => "|tapped+attacking",
        },
    )
}

pub(super) fn name_sticker(reward: &NameStickerReward) -> String {
    use crate::NameStickerReward::*;
    let action = match reward {
                Mana(mana)=>format!("add {} for each unique vowel on that sticker",mana.symbol()),
                Life=>"gain 1 life for each unique vowel on that sticker".into(),
                PlusOneCounters=>"put a +1/+1 counter on it for each unique vowel on that sticker".into(),
                LookAndTakeOne=>"look at one card from the top of your library for each unique vowel on that sticker, put one into your hand and the rest on the bottom of your library in any order".into(),
            };
    format!("you may put a name sticker on this permanent. If you do, {action}")
}

pub(super) fn manifest_from_hands(mode: &Mode, n: &Amount) -> String {
    let players = match mode.targets.len() {
        1 => "up to one target player manifests".to_string(),
        n => format!("up to {} target players each manifest", num(n as u32)),
    };
    let cards = match n {
        Amount::Fixed(1) => "a card".to_string(),
        Amount::Fixed(n) => format!("{} cards", num(*n)),
        _ => format!("{} cards", amount(n)),
    };
    let hands = if mode.targets.len() == 1 {
        "hand"
    } else {
        "hands"
    };
    format!("{players} {cards} from their {hands}")
}

pub(super) fn manifest(mode: &Mode, who: &PlayerRef, how: &ManifestMode, n: &Amount) -> String {
    use crate::ManifestMode;
    let subject = player(mode, *who);
    let action = if how.status() == crate::FaceDown::Cloak {
        verb(&subject, "cloak", "cloaks")
    } else {
        verb(&subject, "manifest", "manifests")
    };
    let whose = if *who == PlayerRef::You {
        "your"
    } else {
        "their"
    };
    match how {
        ManifestMode::TriggeringPlayerLibrary => {
            format!("{action} the top card of that player's library")
        }
        ManifestMode::Library { .. } if *n == Amount::Fixed(1) => {
            format!("{action} the top card of {whose} library")
        }
        ManifestMode::Library { .. } => {
            format!("{action} the top {} cards of {whose} library", amount(n))
        }
        ManifestMode::Hand { .. } => format!("{action} a card from {whose} hand"),
        ManifestMode::Dread if *n == Amount::Fixed(2) => format!("{action} dread twice"),
        ManifestMode::Dread => format!("{action} dread"),
    }
}
