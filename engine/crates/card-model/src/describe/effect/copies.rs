//! Copies on the stack and battlefield, including exceptions.

use super::super::{
    GRANTED, amount, copy_except, counter, join, keyword_list, obj, player, quantity, selector,
    target_filter, target_filter_plural, target_group_text, with_article,
};
use crate::{
    Amount, CopyExcept, CopyWhat, CounterGroup, Keyword, Mode, ObjRef, PlayerRef, Selector,
    TargetFilter,
};
use alloc::format;
use alloc::string::{String, ToString};

pub(super) fn copy_permanent(
    mode: &Mode,
    what: &CopyWhat,
    count: &Amount,
    except: &[CopyExcept],
    gains: &[Keyword],
    tapped: &bool,
    attacking: &bool,
) -> String {
    let n = amount(count);
    let one = n == "1";
    let tokens = match (one, *tapped) {
        (true, false) => "a token that's".to_string(),
        (true, true) => "a tapped token that's".to_string(),
        (false, false) => format!("{n} tokens that are"),
        (false, true) => format!("{n} tapped tokens that are"),
    };
    let copies = if one { "a copy" } else { "copies" };
    let except = copy_except(except);
    let except = if one {
        except
    } else {
        except.replacen(", except it has ", ", except each token has ", 1)
    };
    let mut out = match what {
                CopyWhat::AttachedNontokens => return "for each nontoken permanent attached to that creature, create a token copy of that permanent attached to that creature".into(),
                CopyWhat::ChooseDifferentNames(s) => format!("choose any number of {} with different names. Create a token copy of each of them",selector(s,true)),
                CopyWhat::Choose(s) => format!("create {tokens} {copies} of {}",with_article(&selector(s,false))),
                CopyWhat::CombinedCreature(kind) => return format!("for each opponent, choose a creature that player controls. Create a token that's a copy of one of those creatures, except it's a colorless {} creature with base power equal to their total power and base toughness equal to their total toughness", kind.name()),
                CopyWhat::AttackingSamePlayer=>return format!("create {tokens} {copies} of {}{except}. The token enters attacking that player",obj(mode,ObjRef::Target(0))),
                CopyWhat::AttackingOtherOpponents=>return format!("for each other opponent, create {tokens} {copies} of this permanent attacking that opponent{except}"),
                CopyWhat::LinkedPerOpponent=>return format!("for each opponent, create {tokens} {copies} of the exiled card attacking that opponent"),
                CopyWhat::LinkedCard=>format!("create {tokens} {copies} of a card exiled with this permanent"),
                CopyWhat::Populate => "populate".to_string(),
                CopyWhat::DeadWithHalfStats => format!(
                    "if that creature dies this way, its controller creates {tokens} {copies} of it, except each token's base power and toughness are half that creature's power and toughness, respectively, rounded up"
                ),
                CopyWhat::Obj(ObjRef::Target(0)) if mode.targets==[TargetFilter::CreatureExiledThisWay] =>
                    format!("choose {}. Create {tokens} {copies} of that card{except}",obj(mode,ObjRef::Target(0))),
                CopyWhat::TargetWithEntryCounters{target,kind,number} => {
                    let what=counter(*kind);
                    let n=quantity(&Amount::Fixed(*number), &format!("additional {what} counter"),&format!("additional {what} counters"));
                    let link=if except.is_empty(){", except"}else{" and"};
                    format!("you create {tokens} {copies} of {}{except}{link} it enters with {n} on it",obj(mode, ObjRef::Target(*target)))
                }
                CopyWhat::Obj(r) => {
                    format!("you create {tokens} {copies} of {}{except}", obj(mode, *r))
                }
                CopyWhat::EachTarget if crate::TargetGroup::optional_permanents(&mode.targets, &mode.groups) =>
                    format!("for {}, create {tokens} {copies} of that permanent{except}", target_group_text(mode, &mode.groups[0])),
                CopyWhat::EachTarget if mode.variable_targets()==Some(crate::VariableTargets::PerOpponent{required:false})=>{
                    let target=target_filter(&mode.targets[0]).replace("an opponent controls","that player controls");
                    format!("for each opponent, create {tokens} {copies} of up to one {target}{except}")
                }
                CopyWhat::EachTarget if mode.variable_targets()==Some(crate::VariableTargets::ExactlyX)=>format!("for each of X {}, create {tokens} {copies} of that permanent{except}",target_filter_plural(&mode.targets[0],true,false)),
                CopyWhat::EachTarget=>format!("choose any number of {}. For each of them, you create {tokens} {copies} of that permanent{except}",target_filter_plural(&mode.targets[0],true,false)),
                CopyWhat::SacrificedPermanent => format!("you create {tokens} {copies} of the sacrificed permanent"),
                CopyWhat::DiscardedCreature => format!("you create {tokens} {copies} of that card{except}"),
                CopyWhat::DeadForLinkedReturn => format!("if you do, create {tokens} {copies} of that creature{except}"),
                CopyWhat::ReplacePriorTokens => format!("create {tokens} {copies} of that creature{except}. Then exile all other tokens created with this permanent"),
                CopyWhat::CastSpellToken => format!("you create {tokens} {copies} of this spell{except}"),
                CopyWhat::DelayedDeparture { half_counters: Some(kind) } => format!(
                    "you create {tokens} {copies} of that permanent. It enters with half as many {} counters as that permanent had, rounded down", counter(*kind)
                ),
                CopyWhat::DelayedDeparture { half_counters: None } |
                CopyWhat::OriginalCastTarget => format!("you create {tokens} {copies} of that permanent{except}"),
                CopyWhat::DestroyedThisWay => format!("for each artifact destroyed this way, create {tokens} {copies} of it"),
                CopyWhat::OwnedExileCreaturesWithCounter(kind) => format!("for each creature card you own in exile with {} counter on it, create {tokens} {copies} of it{except}",with_article(&counter(*kind))),
                CopyWhat::YourGraveyardCreatures => format!("for each creature card in your graveyard, create {tokens} {copies} of it{except}"),
                CopyWhat::OneEntrant => format!(
                    "you create {tokens} {copies} of one of those creatures{except}"
                ),
                CopyWhat::EnteringTokens => format!(
                    "for each of those tokens, you create {tokens} {copies} of it{except}"
                ),
                CopyWhat::TriggeringController => format!(
                    "that permanent's controller creates {tokens} {copies} of it{except}"
                ),
                CopyWhat::SourceForPlayer(i) => format!(
                    "{} creates {tokens} {copies} of it{except}", player(mode, PlayerRef::Target(*i))
                ),
                CopyWhat::TargetForPlayer {player:i,model}=> format!(
                    "{} creates {tokens} {copies} of {}{except}",
                    player(mode,PlayerRef::Target(*i)),obj(mode,ObjRef::Target(*model))
                ),
                CopyWhat::EachOfPlayer{what,target} => format!(
                    "for each {} {} controls, you create {tokens} {copies} of that permanent{except}",
                    selector(what,false),player(mode,PlayerRef::Target(*target))
                ),
                CopyWhat::Each(s) => format!(
                    "for each {}, you create {tokens} {copies} of that permanent{except}",
                    selector(s, false)
                ),
            };
    let several = !one
        || matches!(
            what,
            CopyWhat::OwnedExileCreaturesWithCounter(_)
                | CopyWhat::YourGraveyardCreatures
                | CopyWhat::Each(_)
                | CopyWhat::EachOfPlayer { .. }
                | CopyWhat::EnteringTokens
                | CopyWhat::EachTarget
                | CopyWhat::DestroyedThisWay
        );
    if matches!(what, CopyWhat::Populate) && *tapped {
        out.push_str(if *attacking {
            ". The token enters tapped and attacking"
        } else {
            ". The token enters tapped"
        });
    } else if *attacking {
        // "…, except it's attacking": the copies are put onto the battlefield attacking.
        out.push_str(if several {
            ". They enter attacking"
        } else {
            ". It enters attacking"
        });
    }
    if !gains.is_empty() {
        out.push_str(&format!(
            ". {} {}",
            if several {
                "Those tokens gain"
            } else {
                "That token gains"
            },
            join(keyword_list(gains), "and")
        ));
    }
    out
}

pub(super) fn counter_stack(group: &CounterGroup, count: &bool) -> String {
    use crate::CounterGroup::*;
    let (objects, noun) = match group {
        OtherSpells => ("all other spells", "spells"),
        OtherAbilities => ("all other abilities", "abilities"),
        OpposingAbilities => ("all abilities your opponents control", "abilities"),
        OpposingSpells => ("all spells your opponents control", "spells"),
        OpposingSpellsAndAbilities => (
            "all spells and abilities your opponents control",
            "spells and abilities",
        ),
    };
    if *count {
        format!("counter {objects}. X is the number of {noun} countered this way")
    } else {
        format!("counter {objects}")
    }
}

pub(super) fn copy_spell(
    mode: &Mode,
    haste_and_sacrifice: &Option<u16>,
    copier: &Option<PlayerRef>,
    what: &ObjRef,
    count: &Amount,
    new_targets: &bool,
    except: &[CopyExcept],
) -> String {
    let it = match what {
        // Storm: "When you cast this spell, copy it …".
        ObjRef::This if *count == Amount::TriggeringAmount => "it".to_string(),
        ObjRef::This => "this spell".to_string(),
        ObjRef::Triggering => "that spell".to_string(),
        other => obj(mode, *other),
    };
    let (times, several) = match count {
        Amount::Fixed(1) => (String::new(), false),
        Amount::Fixed(2) => (" twice".to_string(), true),
        // Storm (CR 702.40a); "copy it for each other instant and sorcery spell
        // you've cast before it this turn".
        Amount::CommanderCasts => (
            " for each time you've cast your commander from the command zone this game".to_string(),
            true,
        ),
        Amount::TriggeringAmount if *what == ObjRef::This => (
            " for each other spell that was cast before it this turn".to_string(),
            true,
        ),
        Amount::TriggeringAmount => (
            " for each other such spell you've cast before it this turn".to_string(),
            true,
        ),
        n => (format!(" {} times", amount(n)), true),
    };
    if let Some(who) = copier {
        let subject = player(mode, *who);
        let targets = match (*new_targets, several) {
            (false, _) => "",
            (true, false) => ". That player may choose new targets for the copy",
            (true, true) => ". That player may choose new targets for the copies",
        };
        if let (PlayerRef::ControllerOf(a), ObjRef::Target(b)) = (who, what)
            && a == b
        {
            return format!(
                "the controller of {it} copies it{times}{}{targets}",
                copy_except(except)
            );
        }
        return format!(
            "{subject} copies {it}{times}{}{targets}",
            copy_except(except)
        );
    }
    let storm = *what == ObjRef::This && *count == Amount::TriggeringAmount;
    format!(
        "copy {it}{times}{}{}{}",
        copy_except(except),
        match (*new_targets, several) {
            (false, _) => "",
            // CR 702.40a.
            (true, _) if storm => {
                ". If the spell has any targets, you may choose new targets for any of the copies"
            }
            (true, false) => ". You may choose new targets for the copy",
            (true, true) => ". You may choose new targets for the copies",
        },
        haste_and_sacrifice.map_or_else(String::new, |index| {
            format!(
                ". If it's a permanent spell, the copy gains haste and {GRANTED}{index}{GRANTED}"
            )
        })
    )
}

pub(super) fn copy_matching(
    mode: &Mode,
    affected: &Selector,
    target: &Option<u8>,
    exclude_target: &bool,
    except: &[CopyExcept],
    optional: &bool,
    until_end_of_turn: &bool,
) -> String {
    let duration = if *until_end_of_turn {
        " until end of turn"
    } else {
        ""
    };
    let one = selector(affected, false);
    match target {
        Some(slot) => format!(
            "each {}{one} becomes a copy of {}{duration}{}",
            if *exclude_target { "other " } else { "" },
            obj(mode, ObjRef::Target(*slot)),
            copy_except(except)
        ),
        None => {
            let (choose, then) = if *optional {
                ("you may choose", "If you do, each")
            } else {
                ("choose", "Each")
            };
            format!(
                "{choose} {}. {then} other {one} becomes a copy of that permanent{duration}",
                with_article(&one)
            )
        }
    }
}

pub(super) fn become_copy(
    mode: &Mode,
    recipient: &Option<u8>,
    what: &ObjRef,
    except: &[CopyExcept],
    keep_ability: &bool,
    until_end_of_turn: &bool,
) -> String {
    let mut extra = copy_except(except);
    if *keep_ability {
        extra.push_str(if except.is_empty() {
            ", except it has this ability"
        } else {
            " and it has this ability"
        });
    }
    let subject = obj(mode, recipient.map_or(ObjRef::This, ObjRef::Target));
    let other = if recipient.is_some() { "another " } else { "" };
    format!(
        "{subject} becomes a copy of {other}{}{}{}",
        obj(mode, *what),
        if *until_end_of_turn {
            " until end of turn"
        } else {
            ""
        },
        extra
    )
}
