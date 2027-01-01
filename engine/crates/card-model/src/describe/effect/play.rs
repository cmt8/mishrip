//! Casting or playing cards from a specified zone.

use super::super::{
    TOKEN, as_spells, card_list, card_type, counters_phrase, dest, num, number_word, obj,
    pluralize, target_filter, with_article,
};
use crate::{
    Amount, CardDest, CardZone, CounterKind, Effect, ExileForCast, LibraryCast, Mode, ObjRef,
    PlaySource, PlayerRef, Selector, TargetFilter, Who,
};
use alloc::format;
use alloc::string::{String, ToString};

pub(super) fn exile_with_suspend(mode: &Mode, what: &ObjRef, time: &u32, counter: &bool) -> String {
    let count = counters_phrase(&Amount::Fixed(*time), CounterKind::TIME);
    if *what == ObjRef::Noted {
        return format!(
            "put {count} on the exiled card. If it doesn't have suspend, it gains suspend"
        );
    }
    if *what == ObjRef::Triggering {
        return format!(
            "exile that spell with {count} on it. If it doesn't have suspend, it gains suspend"
        );
    }
    let what = obj(mode, *what);
    let move_card = if *counter {
        format!(
            "counter {what}. If that spell is countered this way, exile it with {count} on it instead of putting it into its owner's graveyard"
        )
    } else {
        format!("exile {what} and put {count} on it")
    };
    format!("{move_card}. If it doesn't have suspend, it gains suspend")
}

pub(super) fn play_now(
    mode: &Mode,
    from: &PlaySource,
    cast_only: &bool,
    spells: &[Selector],
    free: &bool,
    optional: &bool,
    count: &Option<u32>,
) -> String {
    let verb = if *cast_only { "cast" } else { "play" };
    let one = *count == Some(1) || matches!(from, PlaySource::Hideaway);
    let what = match from {
                PlaySource::LinkedChapterSpells => return "you may cast an instant or sorcery card exiled with this Saga. You may spend mana of any type to cast that spell".into(),
                PlaySource::GraveyardAnyMana=>return format!("you may cast {}. You may spend mana of any type to cast that spell",target_filter(&TargetFilter::DamagedPlayersCard)),
                PlaySource::HandOrGraveyardSpells{total,..} => return format!(
                    "you may cast up to {} instant and/or sorcery spells with total mana value {total} or less from your graveyard and/or hand without paying their mana costs. If those spells would be put into your graveyard, exile them instead",
                    num(count.unwrap_or_default())),
                PlaySource::TargetGraveyardSpell {..} => return "you may cast an instant or sorcery spell from that player's graveyard without paying its mana cost. If that spell would be put into a graveyard, exile it instead".into(),
                PlaySource::GraveyardSpell { .. } => {
                    let what = with_article(&as_spells(&card_list(spells, false)));
                    if !free {
                        return format!("you may cast {what} from your graveyard. If an instant or sorcery spell cast this way would be put into your graveyard, exile it instead");
                    }
                    return format!("you may cast {what} from your graveyard without paying its mana cost. If that spell would be put into your graveyard, exile it instead");
                }
                PlaySource::GraveyardPair{..} => return "you may cast up to one target instant card and/or up to one target sorcery card from your graveyard each with mana value X or less without paying their mana costs. If a spell cast this way would be put into your graveyard this turn, exile it instead. If X is 10 or more, copy each of those spells twice. You may choose new targets for the copies".into(),
                PlaySource::GraveyardTargets { .. } => {
                    let target = mode.targets.first().map(target_filter).unwrap_or_else(|| "target card".into());
                    if one {
                        let price = if *free { " without paying its mana cost" } else { "" };
                        let grave=match mode.targets.as_slice(){
                            [TargetFilter::CardInGraveyard{whose:Who::Opponent,..}]=>"its owner's graveyard",
                            [TargetFilter::CardInGraveyard{whose:Who::Any,..}] | [TargetFilter::EventPlayersGraveyard{defender:false,..}]=>"a graveyard",
                            _=>"your graveyard",
                        };
                        let count=if crate::TargetGroup::optional_graveyard_spell(&mode.targets,&mode.groups){"up to one "}else{""};
                        let duration = if mode.paid_loyalty_recast().is_some() {" this turn"} else {""};
                        return format!("you may cast {count}{target}{price}. If that spell would be put into {grave}{duration}, exile it instead");
                    }
                    let target = target.replace("an opponent's graveyard", "that player's graveyard");
                    return format!("for each opponent, you may cast up to one {target} without paying its mana cost. If a spell cast this way would be put into a graveyard, exile it instead");
                }
                PlaySource::EncodedCopy=>return "copy the encoded card and you may cast the copy without paying its mana cost".into(),
                PlaySource::ParadigmCopy=>return "create a copy of that spell in exile. You may cast the copy without paying its mana cost".into(),
                PlaySource::DelayedExiledCopy => return "copy the exiled card. You may cast the copy without paying its mana cost".into(),
                PlaySource::HandOrGraveyardLife { .. } => {
                    let what = spells.first().and_then(|s| s.types.first()).map_or("a spell".into(), |t| with_article(&format!("{} spell",card_type(*t))));
                    return format!("you may cast {what} from your hand or graveyard by paying life equal to its mana value instead of its mana cost");
                }
                PlaySource::HandSharedTypeOrToken { token } => return format!("you may cast a spell from your hand without paying its mana cost if it has lesser mana value and shares a card type with that spell. If you don't, create {TOKEN}one|{token}{TOKEN}. It gains haste until end of turn"),
                PlaySource::ExiledOrToken{token}=>return format!("you may cast it. If you don't, create {TOKEN}one|{token}{TOKEN}"),
                PlaySource::OpponentsExile=>{
                    let n=count.unwrap_or(1);
                    return if n==1 {
                        "you may cast a face-up card an opponent owns from exile without paying its mana cost".into()
                    } else {
                        format!("you may cast up to {} face-up cards your opponents own from exile without paying their mana costs",num(n))
                    };
                }
                PlaySource::LinkedSpellCards => return "you may cast each card exiled with this permanent without paying its mana cost".into(),
                PlaySource::RandomLinkedSpell=>return "choose a card exiled with this permanent at random. You may cast it without paying its mana cost".into(),
                PlaySource::ExiledCopyThenLoss(n)=>return format!("copy it. You may cast the copy. If you do, you lose {n} life"),
                PlaySource::ExiledCopyForPrice { generic, .. } => return format!("copy it. You may cast the copy by paying {{{generic}}} rather than paying its mana cost"),
                PlaySource::ExiledCopy => return if *free {
                    "copy it. You may cast the copy without paying its mana cost"
                } else { "copy it. You may cast the copy" }.into(),
                PlaySource::ExiledCopies if !optional => return "copy those cards. Cast the copies if able without paying their mana costs".into(),
                PlaySource::ExiledCopies => return "for each card exiled this way, copy it. You may cast the copies without paying their mana costs".into(),
                PlaySource::RepeatedExiledCopy(n)=>return format!("copy that card {} times. You may cast the copies without paying their mana costs",number_word(u32::from(*n))),
                PlaySource::ImprintedCopies => return "copy the exiled card. If you do, you may cast the copy without paying its mana cost".into(),
                PlaySource::LookAtHand(_) => {
                    let then = if matches!(&mode.effect, Effect::May(_)) { "If you do, you" } else { "You" };
                    return format!("look at that player's hand. {then} may cast a spell from among those cards without paying its mana cost");
                }
                PlaySource::ExiledSpellOrPutLand => return "if that card is a land, you may put it onto the battlefield under your control. Otherwise, you may cast it without paying its mana cost".into(),
                PlaySource::ExiledOwnerLoss => return "you may cast any number of spells from those cards without paying their mana costs. Then each such spell's owner loses life equal to its mana value".into(),
                PlaySource::MarkedExile(kind)=>format!("a spell from among cards in exile with {} on them",counters_phrase(&Amount::Fixed(1),*kind)),
                PlaySource::Discarded => "the discarded card".into(),
                PlaySource::OwnedSpellZones => return "you may cast a legendary spell from your hand, from your graveyard, or from among cards you own in exile without paying its mana cost".into(),
                PlaySource::HandPermanentOrLand => return "you may cast a permanent spell with equal or lesser mana value from your hand without paying its mana cost. If you don't, you may put a land card from your hand onto the battlefield".into(),
                PlaySource::ExiledOrDamage(n) => return format!("you may cast that card. If you don't, this permanent deals {n} damage to each opponent"),
                PlaySource::Hideaway if *count==Some(1) => "one of those cards".into(),
                PlaySource::Hideaway => "the exiled card".into(),
                PlaySource::Objects(r) if one => match r {
                    ObjRef::Noted if matches!(&mode.effect,Effect::Seq(parts) if parts.iter().any(|part|
                        matches!(part,Effect::Note(dig) if matches!(dig.as_ref(),Effect::DigUntil{
                            who:PlayerRef::You,count:Amount::Fixed(1),found_to:CardDest::Exile,..
                        })))) => "the exiled card".to_string(),
                    ObjRef::Noted => "one of those cards".to_string(),
                    r => obj(mode, *r),
                },
                PlaySource::Objects(ObjRef::Noted) => match count {
                    None => "any number of those cards".to_string(),
                    Some(n) => format!(
                        "{}{} of those cards",
                        if *optional { "up to " } else { "" },
                        num(*n)
                    ),
                },
                PlaySource::Objects(r) => obj(mode, *r),
                PlaySource::Zone { zone:CardZone::Command, .. } => "your commander from the command zone".into(),
                PlaySource::Zone { zone, cards } => {
                    let kinds = if spells.is_empty() && count.is_none() {
                        if *cast_only { "any number of spells" } else { "any number of cards" }.to_string()
                    } else if spells.is_empty() {
                        if *cast_only { "a spell" } else { "a card" }.to_string()
                    } else {
                        with_article(&as_spells(&card_list(spells, false)))
                    };
                    let place = match zone {
                        CardZone::Hand => "your hand",
                        CardZone::Graveyard => "your graveyard",
                        CardZone::Library => "your library",
                        CardZone::Battlefield => "the battlefield",
                        CardZone::Command => "the command zone",
                        CardZone::Exile => "exile",
                    };
                    let _ = cards;
                    format!("{kinds} from {place}")
                }
            };
    let what = match (from, spells.is_empty()) {
        (PlaySource::Objects(_), false) => {
            format!(
                "{what} that is {}",
                with_article(&as_spells(&card_list(spells, false)))
            )
        }
        _ => what,
    };
    let free = if *free {
        if one {
            " without paying its mana cost"
        } else {
            " without paying their mana costs"
        }
    } else {
        ""
    };
    format!(
        "{}{verb} {what}{free}",
        if *optional { "you may " } else { "" }
    )
}

pub(super) fn exile_for_cast(mode: &Mode, rule: &ExileForCast) -> String {
    use crate::ExileForCast;
    match rule {
                ExileForCast::LowerLegendary=>"exile cards from the top of your library until you exile a legendary nonland card with lesser mana value. You may cast that card without paying its mana cost. Put the remaining exiled cards on the bottom of your library in a random order".into(),
                ExileForCast::EachOpponent(limit)=>format!("X is {}",num(*limit)),
                ExileForCast::ShuffleEachThenNonland=>format!("for each player, choose {} that player controls. Those permanents' owners shuffle them into their libraries. Each player who controlled one of those permanents exiles cards from the top of their library until they exile a nonland card, then puts the rest on the bottom of their library in a random order. Each player may cast the nonland card they exiled without paying its mana cost",target_filter(&mode.targets[0])),
                ExileForCast::OpponentNonland=>"target opponent exiles cards from the top of their library until they exile a nonland card".into(),
                ExileForCast::SuspendNonland(time) => {
                    let count = counters_phrase(&Amount::Fixed(*time), CounterKind::TIME);
                    format!("exile cards from the top of your library until you exile a nonland card. Put {count} on it. If it doesn't have suspend, it gains suspend")
                }
                ExileForCast::DamagedPlayerNonlandForLife { .. } => "that player exiles cards from the top of their library until they exile a nonland card. You may cast that card by paying life equal to the spell's mana value rather than paying its mana cost".into(),
                ExileForCast::FreeFirstNonland => "exile cards from the top of your library until you exile a nonland card. You may cast that card without paying its mana cost".into(),
                ExileForCast::DiscardForNonland=>"exile cards from the top of your library until you exile a nonland card. You may cast that card by discarding a card rather than paying its mana cost".into(),
                ExileForCast::FirstNonland(limit)=>{
                    let bound = match limit {
                        crate::ExiledSpellLimit::Fixed(n)=>format!("{n} or less"),
                        crate::ExiledSpellLimit::BelowControlledLands(kind)=>format!("less than the number of {} you control", pluralize(kind.name())),
                        crate::ExiledSpellLimit::LifeGainedThisTurn=>"no greater than the amount of life you gained this turn".into(),
                    };
                    format!("exile cards from the top of your library until you exile a nonland card. You may cast it without paying its mana cost if the spell's mana value is {bound}. If you don't, put that card into your hand")
                }
                ExileForCast::TargetOpponent | ExileForCast::DamagedPlayer=>{
                    let who=if *rule==ExileForCast::TargetOpponent{"target opponent"}else{"that player"};
                    format!("{who} exiles cards from the top of their library until they exile an instant or sorcery card. You may cast that card without paying its mana cost. Put the remaining exiled cards on the bottom of that library in a random order")
                }
            }
}

pub(super) fn library_cast(kind: &LibraryCast) -> String {
    use crate::LibraryCast;
    match kind{
                LibraryCast::OddOrDraw=>"reveal the top card of your library. If it has an odd mana value, you may cast it without paying its mana cost. If you don't cast it, draw a card".into(),
                LibraryCast::LookTop=>"look at the top card of your library. You may cast that card without paying its mana cost".into(),
                LibraryCast::CountedLook{subtype,max}=>format!("look at the top X cards of your library, where X is the number of {} you control. You may cast a spell with mana value {max} or less from among them without paying its mana cost. Put the rest on the bottom of your library in a random order",pluralize(subtype.name())),
                LibraryCast::Look{count,..} | LibraryCast::InstantOrSorceryByPower{count}=>{
                    let group=if *count==1{"card".into()}else{format!("{} cards",num(*count))};
                    let what = match kind {
                        LibraryCast::InstantOrSorceryByPower{..}=>"an instant or sorcery spell from among them with mana value less than or equal to this creature's power",
                        LibraryCast::Look{by_attackers:true,..}=>"a spell from among them with mana value less than or equal to the greatest power among attacking creatures you control",
                        _=>"a spell from among them",
                    };
                    format!("look at the top {group} of your library. You may cast {what} without paying its mana cost. Put the rest on the bottom of your library in a random order")
                }
                LibraryCast::Ripple(n)=>{
                    let top=if *n==1{"card".to_string()}else{format!("{} cards",num(*n))};
                    format!("reveal the top {top} of your library. You may cast any of those cards with the same name as this spell without paying their mana costs. Put the rest on the bottom of your library in any order")
                }
                LibraryCast::UpToTrigger=>"reveal the top X cards of your library, where X is that spell's mana value. You may cast a spell with mana value X or less from among cards revealed this way without paying its mana cost. Put the rest on the bottom of your library in a random order".into(),
                LibraryCast::EqualTrigger=>"reveal the top card of your library. If you do, you may cast that card without paying its mana cost if the two spells have the same mana value".into(),
                LibraryCast::BelowTrigger=>"reveal the top card of your library. You may cast it without paying its mana cost if it's a spell with lesser mana value. If you don't cast it, put it into your hand".into(),
                LibraryCast::SharedType=>"reveal the top card of your library. If it's a creature card that shares a creature type with a creature you control, you may cast it without paying its mana cost. If you don't cast it, put it on the bottom of your library".into(),
            }
}

pub(super) fn this_spell_to(to: &CardDest, shuffle: &bool) -> String {
    if *shuffle {
        "shuffle this spell into its owner's library".to_string()
    } else if *to == CardDest::Exile {
        "exile this spell".to_string()
    } else {
        format!("put this spell {}", dest(*to, "its owner's"))
    }
}
