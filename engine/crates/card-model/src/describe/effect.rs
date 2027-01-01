//! Describe the whole mode first, then dispatch on the instruction.
//! Recursive descriptions return through this exhaustive match.

mod battlefield;
mod cards;
mod choices;
mod copies;
mod costs;
mod counters;
mod creation;
mod duration;
mod groups;
mod library;
mod mana;
mod moves;
mod play;
mod sequence;
mod turns;

use super::{
    LASTING, TOKEN, amount, amount_of, capitalize, card_list, card_type, choice_of, color,
    condition, continuous, continuous_parts, copy_except, cost, counter, counter_to,
    counters_phrase, dest, each_of, emblem_text, fight, is_reflexive, join, keyword, keyword_list,
    num, number_word, obj, obj_filter, ordinal, others_cards_text, player, player_counters_phrase,
    pluralize, possessive, public_piles, quantity, roll_description, selector, stat_comparison,
    supertype, target, target_filter, target_filter_plural, target_group_subject,
    target_group_text, transform_any_text, triggering_test, types, verb, verb_you, with_article,
};
use crate::{
    Amount, Calc, CardDest, CardType, CardZone, Cmp, Condition, ContinuousEffect, CopyWhat,
    CounterKind, DamageBy, DayNightChange, Effect, HandShown, LifeExchange, Measure, Mode,
    ObjFilter, ObjRef, Picker, PlayerRef, Selector, TargetFilter, TargetRef, Who,
};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub(super) fn effect(mode: &Mode, e: &Effect) -> String {
    if let Some((limit, types, p, t)) = mode.untap_land_animation() {
        let targets = target_filter_plural(&mode.targets[0], true, false);
        let mut kinds = types.join(" ");
        if !kinds.is_empty() {
            kinds.push(' ');
        }
        if let Effect::Seq(steps) = &mode.effect
            && let [_, Effect::EachTarget(animation)] = steps.as_slice()
            && let Effect::Apply {
                effects,
                until_end_of_turn: true,
                ..
            } = animation.as_ref()
            && let [_, ContinuousEffect::AddKeywords(keys), _] = effects.as_slice()
        {
            return format!(
                "untap up to {} {targets}. They become {p}/{t} {kinds}creatures with {} until end of turn. They're still lands",
                num(u32::from(limit)),
                join(keyword_list(keys), "and")
            );
        }
        return format!(
            "untap up to {} {targets}. They become {p}/{t} {kinds}creatures in addition to their other types",
            num(u32::from(limit))
        );
    }
    if let Some((kind, n)) = mode.marked_exile_loss()
        && *e == mode.effect
    {
        let name = counter(kind);
        return format!(
            "exile target creature that player controls and put a {name} counter on that card. That player loses the game if they own {} or more exiled cards with {name} counters on them. This permanent's owner shuffles it into their library",
            num(n)
        );
    }
    if let Some(kind) = mode.damage_exile_counter()
        && *e == mode.effect
    {
        return format!(
            "exile up to that many target cards from that player's graveyard. Put a {} counter on this permanent for each creature card exiled this way. You gain 1 life for each noncreature card exiled this way",
            counter(kind)
        );
    }
    if let Some(kind) = mode.power_and_indestructible_type() {
        return format!(
            "up to X target creatures you control get +1/+0 and gain indestructible until end of turn, where X is the number of {}s you control as you activate this ability",
            kind.name()
        );
    }
    if let Some((kind, _)) = mode.haste_and_evasion_rule() {
        return format!(
            "up to X target creatures you control each gain haste until end of turn and can't be blocked this turn except by creatures with haste, where X is the number of {}s you control as you activate this ability",
            kind.name()
        );
    }
    if let Some((n, grants)) = e.scry_attack_grants() {
        let bonuses = grants
            .iter()
            .map(|(kind, word)| {
                format!(
                    "{} if you control {}",
                    keyword(*word).to_lowercase(),
                    with_article(kind.name())
                )
            })
            .collect();
        return format!(
            "scry {n}, then you may reveal the top card of your library. If it's a creature card, put it onto the battlefield tapped and attacking. Until your next turn, it gains {}",
            join(bonuses, "and")
        );
    }
    if let Some((n, cards, grant)) = e.attacking_look() {
        let top = if n == 1 {
            "card".into()
        } else {
            format!("{} cards", num(n))
        };
        let bonus = if grant.is_empty() {
            String::new()
        } else {
            format!(
                " It gains {} until end of turn.",
                join(keyword_list(grant), "and")
            )
        };
        let defender = if matches!(
            e,
            Effect::Dig {
                to: CardDest::BattlefieldAttacking {
                    fixed_defender: true
                },
                ..
            }
        ) {
            " that player"
        } else {
            ""
        };
        return format!(
            "look at the top {top} of your library. You may put {} from among them onto the battlefield tapped and attacking{defender}.{bonus} Put the rest on the bottom of your library in a random order",
            with_article(&card_list(cards, false))
        );
    }
    match e {
        Effect::CopyPermanent {
            what,
            count,
            except,
            gains,
            tapped,
            attacking,
        } => copies::copy_permanent(mode,what,count,except,gains,tapped,attacking),
        Effect::SacrificeIt { what } => format!("you sacrifice {}", obj(mode, *what)),
        Effect::DigUntil {
            who,
            until,
            share_target_type,
            share_dying_creature_type,
            gain_control,
            count,
            on_decline,
            found_to,
            rest_to,
            rest_random,
            shuffle,
        } => library::dig_until(mode,who,until,share_target_type,share_dying_creature_type,gain_control,count,on_decline,found_to,rest_to,rest_random,shuffle),
        Effect::OfferSpellCopies => "choose target instant or sorcery spell. Each opponent may copy that spell and may choose new targets for their copy. You copy that spell once plus an additional time for each opponent who copied it this way. You may choose new targets for your copies".into(),
        Effect::ExileOtherSpells => "exile all other spells".into(),
        Effect::CounterUnlessEachPaid(price) => format!("counter each spell and ability your opponents control unless its controller pays {{{price}}} for it"),
        Effect::CounterStack { group, count } => copies::counter_stack(group,count),
        Effect::CopyTargetedSpells => "copy any number of target instant and/or sorcery spells. You may choose new targets for the copies".into(),
        Effect::CopyControlledStack { abilities } => {
            let group = if *abilities { "other activated and triggered abilities" } else { "spells" };
            format!("copy all {group} you control. You may choose new targets for the copies")
        }
        Effect::CopySpellWithHaste => "copy that spell. You may choose new targets for the copy. If it's a permanent spell, the copy gains haste".into(),
        Effect::CopySpellTargetingSource => "copy that spell. The copy targets this permanent".into(),
        Effect::CopySpellForEach { affected, by_caster } => {
            let mut group=selector(affected,false);
            let who=if *by_caster {
                group=group.replace("you control","they control");
                "that player copies"
            }else{"copy"};
            format!("{who} that spell for each other {group} that spell could target. Each copy targets a different one of those permanents")
        }
        Effect::RevealCreatureForLife => "reveal the top card of your library. If it's a creature card, gain life equal to its toughness, lose life equal to its power, then put it into your hand".into(),
        Effect::RevealTopForDraw(kind) => format!("reveal the top card of your library. If it's {} card, draw a card",with_article(card_type(*kind))),
        Effect::RevealAndCounterMatch => "reveal the top card of your library. If you do, counter that spell if it has the same mana value as the revealed card".into(),
        Effect::CounterIt { what } => match what {
            ObjRef::Triggering => "counter that spell or ability".to_string(),
            other => format!("counter {}", obj(mode, *other)),
        },
        Effect::CopySpell {
            haste_and_sacrifice,
            uncopyable: _,
            copier,
            what,
            count,
            new_targets,
            except,
        } => copies::copy_spell(mode,haste_and_sacrifice,copier,what,count,new_targets,except),
        Effect::CopyMatching{affected,target,exclude_target,except,optional,until_end_of_turn}=>copies::copy_matching(mode,affected,target,exclude_target,except,optional,until_end_of_turn),
        Effect::BecomeCastSpell=>format!("{} becomes a copy of that spell until end of turn",obj(mode,ObjRef::Target(0))),
        Effect::BecomeCopyUntilYourTurn { except } => format!("until your next turn, this creature becomes a copy of {}{}",obj(mode, ObjRef::Target(0)), copy_except(except)),
        Effect::BecomeCopy { recipient,what, except, keep_ability, until_end_of_turn } => copies::become_copy(mode,recipient,what,except,keep_ability,until_end_of_turn),
        Effect::CombatLasting { abilities, about } | Effect::SourceControlLasting {abilities, about} => duration::combat_or_control(mode,e,abilities,about),
        Effect::ApplyUntil { what, effects, until: until @ crate::EffectBoundary::WhileCounter(_) }
            if let [ContinuousEffect::AddTypes{ card_types, subtypes, land_types }] = effects.as_slice()
            && card_types.is_empty() && subtypes.is_empty() && land_types.len()==1 => format!(
                "{} is {} in addition to its other types {}", obj(mode,*what), with_article(land_types[0].name()), until.text()
            ),
        Effect::ApplyUntil { what, effects, until: until @ crate::EffectBoundary::WhileCounter(_) }
            if let [ContinuousEffect::SetLandTypes(empty), ContinuousEffect::LoseAllAbilities, grant @ ContinuousEffect::GrantAbilities(_)] = effects.as_slice()
            && empty.is_empty() => format!(
                "{}, {} loses all land types and abilities and {}",until.text(),obj(mode,*what),continuous(core::slice::from_ref(grant),false)
            ),
        Effect::ApplyUntil { what, effects, until: until @ crate::EffectBoundary::WhileCounter(_) }
            if let [ContinuousEffect::AddTypes{ card_types, subtypes, land_types }] = effects.as_slice()
            && card_types.is_empty() && land_types.is_empty() && subtypes.len()==1 => format!(
                "{} is {} in addition to its other types {}", obj(mode,*what), with_article(&subtypes[0]), until.text()
            ),
        Effect::ApplyUntil { what, effects, until }
            if effects.as_slice()==[ContinuousEffect::GainControl] => format!(
                "gain control of {} {}",obj(mode,*what),until.text()
            ),
        Effect::ApplyUntil { what, effects, until } => format!(
            "{} {} {}",
            obj(mode, *what),
            continuous(effects, false),
            until.text()
        ),
        Effect::ApplyAllUntil { affected, effects, until } => format!(
            "{} {} {}",
            selector(affected, true),
            continuous(effects, true),
            until.text()
        ),
        // The abilities' texts are filled in by `quote_granted`, which has the card.
        Effect::Lasting {
            abilities,
            about,
            until_end_of_turn,
            until_your_next_turn,
            until_your_turn_begins,
            until_your_next_end_step,
            while_source,
        } => duration::lasting(mode,abilities,about,until_end_of_turn,until_your_next_turn,until_your_turn_begins,until_your_next_end_step,while_source),
        Effect::ChooseColorEvasion{toxic,..}=>{
            let extra=toxic.map(|n|format!("toxic {n} and ")).unwrap_or_default();
            format!("choose a color. {} gains {extra}hexproof from that color until end of turn. It can't be blocked by creatures of that color this turn",capitalize(&mode.targets.first().map(target_filter).unwrap_or_default()))
        }
        Effect::ReturnChosenTypes => "each player chooses a creature type. Each player returns all creature cards of a type chosen this way from their graveyard to the battlefield".into(),
        Effect::Choose(what) => format!("choose {}", choice_of(*what)),
        // CR 114.2: "You get an emblem with "…"" (the texts are filled in by
        // `quote_granted`).
        Effect::Emblem { abilities } => emblem_text(abilities,"you get"),
        Effect::EachOpponentEmblem {abilities} => emblem_text(abilities,"each opponent gets"),
        Effect::TargetOpponentEmblem {abilities} => emblem_text(abilities,"target opponent gets"),
        Effect::Seq(_) if e.returns_equipment_to_entrant() => "return this Equipment from your graveyard to the battlefield, then attach it to that creature".into(),
        Effect::Seq(v) => sequence::sequence(mode,e,v),
        Effect::MeasureExcess{damage,..}=>effect(mode,damage),
        Effect::Fight { first, second } => fight(mode, *first, *second, false),
        Effect::ExchangeControl{first:ObjRef::Triggering,second:ObjRef::Target(0)}
            if mode.targets==[TargetFilter::EntrantsSharedTypeExchange]=>{
                format!("its controller chooses {}. Exchange control of those permanents",target_filter(&mode.targets[0]))
            }
        Effect::ExchangeControl { first, second } => duration::exchange_control(mode,first,second),
        Effect::DealDamage { to, amount: Amount::TriggeringPower, by: DamageBy::Triggering }
            if mode.targets == [TargetFilter::AnyExceptHost] =>
        {
            format!("enchanted creature deals damage equal to its power to {}", target(mode, *to))
        }
        Effect::DealDamage {to, amount:Amount::ChosenOrRevealedPower{otherwise}, by:DamageBy::This} => {
            format!("this spell deals {otherwise} damage to {}. If you revealed a card or chose a permanent as you cast it, it deals damage equal to that object's power instead",target(mode,*to))
        }
        Effect::DealDamage { to, amount: a, by } => battlefield::deal_damage(mode,to,a,by),
        Effect::DivideXEvenly=>"this spell deals X damage divided evenly, rounded down, among any number of targets".into(),
        Effect::DamageEachPlayer { amount: a } => {
            format!(
                "this permanent deals {} to each player",
                amount_of(a, "damage")
            )
        }
        Effect::Draw {who:PlayerRef::You, amount:Amount::TargetPlayerDiscards} =>
            format!("draw cards equal to the number of cards {} discarded this turn",target(mode,TargetRef::Target(0))),
        Effect::Draw {who:PlayerRef::You, amount:Amount::TargetPlayerDamage} =>
            format!("draw cards equal to the damage dealt to {} this turn",target(mode,TargetRef::Target(0))),
        // D-560. Supply the actual target word when the target
        // appears solely as the source of the quantity.
        Effect::Draw {who:PlayerRef::You, amount:Amount::OfTarget{slot,what}}
        | Effect::GainLife {who:PlayerRef::You, amount:Amount::OfTarget{slot,what}}
            if matches!(mode.effect,Effect::Draw{..}|Effect::GainLife{..}|Effect::May(_)) =>
        cards::target_measure(mode,e,slot,what),
        Effect::Draw { who, amount: Amount::Calc(base, how @ (Calc::HalfUp | Calc::HalfDown)) }
            if **base == Amount::LibraryOf(*who) => {
                let verb = verb(&player(mode,*who), "draw","draws");
                let whose = if *who == PlayerRef::You { "your" } else { "their" };
                let round = if *how == Calc::HalfUp { "up" } else { "down" };
                format!("{verb} cards equal to half the number of cards in {whose} library, rounded {round}")
            }
        Effect::Draw { who:PlayerRef::You, amount: Amount::Calc(base, Calc::From(n)) }
            if **base == Amount::HandOf(PlayerRef::You) =>
            format!("draw cards equal to {n} minus the number of cards in your hand"),
        Effect::Draw { who:PlayerRef::You, amount:Amount::Outcome(crate::Outcome::HandDiscards) } =>
            "draw that many cards".into(),
        Effect::RevealDrawRemoveCounters(kind) => format!("draw a card and reveal it. Remove a number of {} counters equal to that card's mana value from this permanent", counter(*kind)),
        Effect::RevealDrawForAttacker => "draw a card and reveal it. The creature gets +X/+X until end of turn and you lose X life, where X is that card's mana value".into(),
        Effect::DrawWithDamageControllers(n) => format!("you and the controller of those creatures each draw {}", quantity(&Amount::Fixed(*n), "card", "cards")),
        Effect::Draw { who:PlayerRef::Each, amount: Amount::PerPlayer(inner) }
            if **inner == Amount::SourceDamageByYouThisTurn =>
            "each player draws cards equal to the damage dealt to this permanent this turn by sources they controlled".into(),
        Effect::Draw { who, amount: a } => cards::draw(mode,who,a),
        Effect::AddMana {
            who,
            mana,
            amount: a,
        } => mana::add_mana(mode,who,mana,a),
        Effect::PersistentMana(m) if m.empties_normally => mana::restricted_mana(mode,m),
        Effect::PersistentMana(m)=>mana::retained_mana(mode,m),
        Effect::AddManaCombination { who, of, amount: a } => mana::add_mana_combination(mode,who,of,a),
        Effect::ChooseManaFor { who, amount: a } => {
            let add = verb(&player(mode, *who), "add", "adds");
            format!("choose a color, then {add} {} mana of the chosen color", amount(a))
        }
        Effect::AddManaOf { who, of, amount: a } => mana::add_mana_of(mode,who,of,a),
        Effect::GainLife {
            who,
            amount: Amount::LifeLostThisWay,
        } => format!(
            "{} life equal to the life lost this way",
            verb_you(&player(mode, *who), "gain", "gains"),
        ),
        Effect::DiscoverForTokens { limit,token } => format!("discover {limit}. If the discovered card's mana value is less than {limit}, create {TOKEN}n:X|{token}|tapped{TOKEN}, where X is the difference"),
        Effect::TargetOwnerDiscovers => "its owner discovers X, where X is that permanent's mana value".into(),
        Effect::Discover(a) => match a {
            Amount::Fixed(n) => format!("discover {n}"),
            Amount::X => "discover X".into(),
            Amount::TriggeringAmount => "discover that much".into(),
            _ => format!("discover X, where X is {}", amount(a)),
        },
        Effect::Suspend { last:false } => "remove a time counter from it".into(),
        Effect::Suspend { last:true } => "you may play this card without paying its mana cost. If you cast a creature spell this way, it gains haste until you lose control of it".into(),
        Effect::Prepare {what,prepared}=>format!("{} becomes {}",obj(mode,*what),if *prepared {"prepared"}else{"unprepared"}),
        Effect::Madness => "its owner may cast it for its madness cost. If they don't, put it into their graveyard".into(),
        Effect::Miracle => "you may cast it for its miracle cost".into(),
        Effect::WarpExile { .. } => "exile the permanent this spell became. Its owner may cast the card after this turn for as long as it remains exiled".into(),
        Effect::Cascade => "exile cards from the top of your library until you exile a nonland card with lower mana value than this spell. You may cast it without paying its mana cost if the spell you cast also has lower mana value. Put the uncast cards on the bottom of your library in random order".into(),
        Effect::BecomeMonarch { who } => format!(
            "{} the monarch",
            verb_you(&player(mode, *who), "become", "becomes")
        ),
        Effect::GainLife{who:PlayerRef::You,amount:Amount::CastSnowMana}=>"gain 1 life for each {S} spent to cast this spell".into(),
        Effect::GainLife { who, amount: a } => {
            format!(
                "{} {}",
                verb_you(&player(mode, *who), "gain", if *who==PlayerRef::YouAndTriggeringPlayer {"gain"}else{"gains"}),
                amount_of(a, "life")
            )
        }
        Effect::ExchangeLifeTotals(rule) => match rule {
            LifeExchange::Players => "two target players exchange life totals".into(),
            LifeExchange::Opponent => "exchange life totals with target opponent".into(),
            LifeExchange::DrawForLoss => "exchange life totals with target opponent. If you lost life this way, draw that many cards".into(),
            LifeExchange::TokenForDifference {token} => format!("two target players exchange life totals. You create {TOKEN}one|{token}|size=X/X{TOKEN}, where X is the difference between those players' life totals"),
        },
        Effect::ExchangeLifeWithStat{who,stat}=>format!("exchange {} life total with this permanent's {}", possessive(&player(mode,*who)),stat.name()),
        Effect::SetLife {who, amount:a} => {
            let whose=possessive(&player(mode,*who));
            match a {
                Amount::Calc(base,Calc::Times(2)) if **base==Amount::LifeOf(*who) =>
                    format!("double {whose} life total"),
                _=>format!("{whose} life total becomes {}",amount(a)),
            }
        }
        Effect::LoseLife {
            who: PlayerRef::You,
            amount: Amount::IfAtLeast { test, at_least: 1, then: 0, otherwise: 1 },
        } if **test == Amount::CitysBlessing => "if you don't have the city's blessing, you lose 1 life".into(),
        Effect::LoseLife { who, amount: Amount::Calc(base, Calc::ThirdUp) }
            if matches!(base.as_ref(),Amount::PerPlayer(inner) if **inner==Amount::LifeOf(PlayerRef::You)) => {
                let verb = verb_you(&player(mode,*who), "lose","loses");
                format!("{verb} a third of their life, rounded up")
            }
        Effect::LoseLife { who, amount: Amount::Calc(base, how @ (Calc::HalfUp | Calc::HalfDown)) }
            if **base == Amount::LifeOf(*who) => {
                let verb = verb_you(&player(mode,*who), "lose","loses");
                let whose = if *who == PlayerRef::You { "your" } else { "their" };
                let round = if *how == Calc::HalfUp { "up" } else { "down" };
                format!("{verb} half {whose} life, rounded {round}")
            }
        Effect::NamedCombatLifeLoss { name, amount } =>
            format!("each opponent dealt combat damage this game by a creature named {name} loses {}", amount_of(amount,"life")),
        Effect::LoseLife { who, amount: a } => {
            format!(
                "{} {}",
                verb_you(&player(mode, *who), "lose", if *who==PlayerRef::YouAndTriggeringPlayer {"lose"}else{"loses"}),
                amount_of(a, "life")
            )
        }
        Effect::CounterToBattlefieldIf(types) => {
            let kinds = join(types.iter().map(|&t| card_type(t).to_string()).collect(), "or");
            format!("counter target spell. If {} spell is countered this way, put that card onto the battlefield under your control instead of into its owner's graveyard", with_article(&kinds))
        }
        Effect::CounterAndPreventActivations { .. } => "counter target activated or triggered ability. If a permanent's ability is countered this way, activated abilities of that permanent can't be activated this turn".into(),
        Effect::CounterAndSuppress => "counter up to one target activated or triggered ability. If an ability of an artifact, creature, or planeswalker is countered this way, that permanent loses all abilities for as long as this permanent remains on the battlefield".into(),
        Effect::ExileSpellForLinkedCast => "that player exiles it. If they do, they may cast a spell from among other cards exiled with this permanent without paying its mana cost".into(),
        Effect::ExileSpellForSharedType => "that player exiles that spell, then exiles cards from the top of their library until they exile a card that shares a card type with it. They may cast that card without paying its mana cost. Then they put all cards still exiled this way on the bottom of their library in a random order".into(),
        Effect::CounterWithCommanderBonus {scry,draw} => {
            let cards=if *draw==1{"a card".to_string()}else{format!("{} cards",num(*draw))};
            format!("counter target spell. If that spell targets a commander you control, instead counter that spell, scry {scry}, then draw {cards}")
        }
        Effect::CounterDifferent => "counter target spell. Its controller mills 1, 2, or 3 cards, chosen at random, then exiles cards from the top of their library until they exile a nonland card with a different name than that spell. That player may cast that nonland card without paying its mana cost, then puts the remaining cards exiled this way on the bottom of their library in a random order".into(),
        Effect::ExileWithSuspend{what,time,counter} => play::exile_with_suspend(mode,what,time,counter),
        Effect::CounterAndDestroySource { what } => format!("counter {}. If a permanent's ability is countered this way, destroy that permanent",target(mode,*what)),
        Effect::ProtectSpell {what}=>format!("{} can't be countered",target(mode,*what)),
        Effect::Counter { what } => format!("counter {}", target(mode, *what)),
        Effect::CounterTo { what, to } => counter_to(mode, *what, *to, ""),
        Effect::EachPlayer(a) => groups::each_player(a),
        Effect::Destroy { what } => format!("destroy {}", obj(mode, *what)),
        Effect::ReturnToHand { what } => {
            format!("return {} to its owner's hand", obj(mode, *what))
        }
        Effect::PayOrLose(mana) => format!("pay {}. If you don't, you lose the game", mana.to_text()),
        Effect::LoseGame { who, at_life } => {
            let mut actor = player(mode, *who);
            if let Some(n) = at_life {
                actor.push_str(&format!(" with exactly {n} life"));
            }
            format!("{} the game", verb_you(&actor, "lose", "loses"))
        }
        Effect::WinGame { who } => format!("{} the game", verb_you(&player(mode, *who), "win", "wins")),
        Effect::RestartWithLinkedPermanents => "restart the game, keeping the non-Aura permanent cards exiled with this source in exile, then put those cards onto the battlefield under your control".into(),
        Effect::EndCombatPhase => "end the combat phase".into(),
        Effect::EndTurn { active_may: false } => "end the turn".into(),
        Effect::EndTurn { active_may: true } => "the player whose turn it is may end the turn".into(),
        Effect::ExtraPhases { phase, after, count, followed_by_main,untap_trigger } => turns::extra_phases(phase,after,count,followed_by_main,untap_trigger),
        Effect::ControlNextCombat {who}=>format!("you control {} during that player's next combat phase",player(mode,*who)),
        Effect::ControlNextTurn {who,extra}=>{
            let after=if *extra {". After that turn, that player takes an extra turn"} else {""};
            format!("you control {} during that player's next turn{after}",player(mode,*who))
        }
        Effect::ExtraTurns { who, count, special } => turns::extra_turns(mode,who,count,special),
        Effect::RollPlanarDie => "roll the planar die".into(),
        Effect::RollDice(roll) => roll_description(mode, roll),
        Effect::PutBelowByRoll(what)=>format!("put {} into its owner's library beneath the top X cards, where X is the result of the roll",obj(mode,*what)),
        Effect::ChooseCoinCount { min,max,won,lost } => {
            format!("choose a number from {min} to {max}, then flip that many coins. If you win at least one flip, {}. If you lose at least one flip, {}",effect(mode,won),effect(mode,lost))
        }
        Effect::FlipUntilStop(rewards) => choices::flip_until_stop(mode,rewards),
        Effect::FlipCoin { who, count, no_call, won_or_heads, lost_or_tails } => choices::flip_coin(mode,who,count,no_call,won_or_heads,lost_or_tails),
        Effect::Incubate { count, who, times, .. } => creation::incubate(mode,count,who,times),
        Effect::Investigate { token, count, who } => creation::investigate(mode,token,count,who),
        Effect::Endure { what, count } => {
            let actor = obj(mode, *what);
            match count {
                Amount::Fixed(n) => format!("{actor} endures {n}"),
                Amount::X => format!("{actor} endures X"),
                _ => format!("{actor} endures X, where X is {}", amount(count)),
            }
        }
        Effect::ExileExceptConvokerTypes { also } => {
            let mut groups=alloc::vec!["all creatures that don't share a creature type with any creature that convoked this spell".into()];
            groups.extend(also.iter().map(|kind| format!("all {}",pluralize(card_type(*kind)))));
            format!("exile {}",join(groups,"and"))
        }
        Effect::ConniveConvokers => "each creature that convoked this spell connives".into(),
        Effect::ConniveThenPhase => "each of X target creatures you control connives. You may have any number of them phase out".into(),
        Effect::Recruit => "recruit".into(),
        Effect::Connive { what, count } => creation::connive(mode,what,count),
        Effect::Explore { what, count } => creation::explore(mode,what,count),
        Effect::ExploreAll(s) => format!("each {} explores", each_of(s)),
        Effect::EmpowerJace {count,..}=>match count{
            Amount::Fixed(n)=>format!("empower Jace {n}"),
            Amount::X=>"empower Jace X".into(),
            _=>format!("empower Jace X, where X is {}",amount(count)),
        },
        Effect::Amass { subtype, count, .. } => creation::amass(subtype,count),
        Effect::CreateAttackersPerOpponent { token, count, tapped, assignment } => creation::create_attackers_per_opponent(token,count,tapped,assignment),
        Effect::GrantCreatedTokens { create, keywords, until_end_of_turn } => creation::grant_created_tokens(mode,create,keywords,until_end_of_turn),
        Effect::CreateAuraToken { token, host } => {
            let host = if *host == ObjRef::Noted { "it".to_string() } else { obj(mode, *host) };
            format!("create {TOKEN}one|{token}{TOKEN} attached to {host}")
        }
        Effect::PayToCopyHost{mana,token}=>format!("you may pay {} if this permanent is attached to a creature you control. If you do, create a token that's a copy of that creature. If you didn't create a token this way, create {TOKEN}one|{token}{TOKEN}",mana.to_text()),
        Effect::DistributeBenefits{token}=>format!("choose a player. They put two +1/+1 counters on a creature they control. Choose a second player to draw a card. Then choose a third player to create {TOKEN}n:two|{token}{TOKEN}"),
        Effect::CreateBlockingToken { token } => format!(
            "create {TOKEN}one|{token}{TOKEN} that's blocking that creature"
        ),
        Effect::TokenFights{token}=>format!("for each creature your opponents control, create {TOKEN}one|{token}{TOKEN}. Each of those tokens fights a different one of those creatures"),
        Effect::DamageOpponentsAndGain(n)=>format!("this permanent deals {n} damage to each opponent. You gain life equal to the damage dealt this way"),
        Effect::EachMayDrawExceptCaster => "each of that player's opponents may draw a card".into(),
        Effect::AttackRolls{sides,..}=>format!("each player rolls a d{sides}. If one or more opponents had the highest result, this creature can't attack those players or planeswalkers they control this combat"),
        Effect::EachMayDrawWithRestriction{..}=>"each player may draw a card. Each opponent who does can't attack you or permanents you control during their next turn".into(),
        Effect::EachMayDrawAndGain{life}=>format!("each player may draw a card, then each player who drew a card this way gains {life} life"),
        Effect::EachMayDiscardToDraw { kind, on_match, on_other } => {
            let ty = card_type(*kind);
            let article = with_article(&format!("{ty} card"));
            format!("each player may discard a card. Each player who discarded a card this way draws a card. If {article} was discarded this way, {}. Then if a non{ty} card was discarded this way, {}",
                effect(mode, on_match), effect(mode, on_other))
        }
        Effect::EachMayRedrawByCommanderValue =>
            "each player may discard their hand and draw cards equal to the greatest mana value of a commander they own on the battlefield or in the command zone".into(),
        Effect::EachMayRedraw{draws}=>format!("each player may discard their hand and draw {}",quantity(&Amount::Fixed(*draws),"card","cards")),
        Effect::EachMayRedrawAndDamage{draws,damage}=>format!("each player may discard their hand and draw {}. Then this spell deals {damage} damage to each opponent who discarded their hand this way",quantity(&Amount::Fixed(*draws),"card","cards")),
        Effect::MayReturnSharingPermanentType=>"you may return another permanent you control that shares a permanent type with it to its owner's hand".into(),
        Effect::FriendOrFoe(rule) => choices::friend_or_foe(rule),
        Effect::ChooseSweepNumber {min,max,action}=>{
            let next=match action {
                crate::NumberedSweep::DestroyByPower => "Destroy all creatures with power greater than or equal to the chosen number.",
                crate::NumberedSweep::Sacrifice => "Each player sacrifices that many creatures.",
            };
            format!("choose a number between {min} and {max}. {next}")
        }
        Effect::SecretNumbers{draws}=>format!("each player secretly chooses a number 0 or greater, then all players reveal those numbers simultaneously. This spell deals damage equal to the highest number to each player who chose it. Each player who didn't choose the lowest number discards their hand, then draws {}",quantity(&Amount::Fixed(*draws),"card","cards")),
        Effect::IncreaseSpeed=>"your speed increases by 1".into(),
        Effect::SearchForExiledCreatures => "for each creature exiled this way, its controller searches their library for a basic land card. Those players put those cards onto the battlefield tapped, then shuffle".into(),
        Effect::CloakForExiled => "each player who controlled a permanent exiled this way cloaks the top card of their library".into(),
        Effect::RevealCreaturePerExile =>
            "for each creature exiled this way, its controller reveals cards from their library's top through the first creature card, puts it onto the battlefield, then shuffles the other revealed cards into their library".into(),
        Effect::TokensForMoved { token, exiled } => {
            let objects = if *exiled { "creature exiled" } else { "permanent put into a graveyard" };
            format!("for each {objects} this way, its controller creates {TOKEN}one|{token}{TOKEN}")
        }
        Effect::CreateToken { token, count:a @ Amount::ForTargetedPlayer(_), who:PlayerRef::You } =>
            format!("create {TOKEN}n:X|{token}{TOKEN}, where X is {}",amount(a).replacen("that player","target player",1)),
        Effect::CreateToken{token,count:Amount::ControlledByTargets(kind),who:PlayerRef::You} if mode.targets.as_slice()==[TargetFilter::Player]=>format!("create {TOKEN}n:X|{token}{TOKEN}, where X is the number of {}s target player controls",card_type(*kind)),
        Effect::CreateToken{token,count:a @ Amount::ControlledByTargets(_),who:PlayerRef::You}=>format!("choose any number of target opponents. Create {TOKEN}n:X|{token}{TOKEN}, where X is {}",amount(a)),
        Effect::CreateToken { token, count, who }
        | Effect::CreateTappedToken { token, count, who }
        | Effect::CreateSizedToken { token, count, who, .. }
        | Effect::CreateAttackingToken {
            token, count, who, ..
        } => creation::create_token(mode,e,token,count,who),
        Effect::ReanimateAura { targeted, tapped, .. } => moves::reanimate_aura(targeted,tapped),
        Effect::MoveCounters { route, kind, count } => counters::move_counters(mode,route,kind,count),
        Effect::RemoveAmongForResult { what, kind, then } => {
            let which=kind.map_or_else(String::new,|k| format!("{} ",counter(k)));
            format!("remove any number of {which}counters from among {}. Then {}",selector(what,true),effect(mode,then))
        }
        Effect::RemoveChosenForResult { what, exile_owner, kind, then } => counters::remove_chosen_for_result(mode,what,exile_owner,kind,then),
        Effect::RemoveCountersForPower => "remove up to X counters from target permanent. For each counter removed this way, this creature gets +1/+0 until end of turn".into(),
        Effect::RemoveAllButForResult { kind, keep, then } => {
            let kept=format!("{} {} counter{}",num(*keep),counter(*kind),if *keep == 1 { "" } else {"s"});
            format!("remove all but {kept} from this permanent. Then {}",effect(mode,then))
        }
        Effect::RemoveForResult { from, kind, count, then } => {
            let amount = count.map_or_else(|| format!("all {} counters",counter(*kind)),
                |n| counters_phrase(&Amount::Fixed(n),*kind));
            let action=effect(mode,then);
            let connect=if action.starts_with("if "){capitalize(&action)}else{format!("Then {action}")};
            format!("remove {amount} from {}. {connect}",obj(mode,*from))
        }
        Effect::RemoveCounters {
            from,
            kind,
            count,
            up_to,
        } => counters::remove_counters(mode,from,kind,count,up_to),
        // CR 701.10e.
        Effect::DoubleCounters { what, kind } => format!(
            "double the number of {} on {}",
            kind.map_or("each kind of counter".to_string(), |k| format!(
                "{} counters",
                counter(k)
            )),
            obj(mode, *what)
        ),
        Effect::DoubleCountersAll { what, kind } => format!(
            "double the number of {} on each {}",
            kind.map_or("each kind of counter".to_string(), |k| format!(
                "{} counters",
                counter(k)
            )),
            each_of(what)
        ),
        Effect::DoublePlayerCounters { who, kind } => counters::double_player_counters(mode,who,kind),
        Effect::MarkCounterRecipients{kind,each}=>{
            let recipient=each.as_ref().map_or_else(||obj(mode,ObjRef::Target(0)),|sel|format!("each {}",each_of(sel)));
            format!("put {} on {recipient}",counters_phrase(&Amount::Fixed(1),*kind))
        }
        Effect::PutCountersPerCreature { what, by } => counters::put_counters_per_creature(what,by),
        Effect::PutCountersAll { what, controller, by_target, kind, count } => counters::put_counters_all(mode,what,controller,by_target,kind,count),
        Effect::ReturnWithAttachments=> {
            let max=mode.groups[0].count;
            let cards=if max==1{"target Aura or Equipment card"}else{"target Aura and/or Equipment cards"};
            format!("return target creature card from your graveyard to the battlefield, then return up to {} {cards} from your graveyard to the battlefield attached to that creature",num(max.into()))
        }
        Effect::ReturnAuraOnTarget=>"return this Aura from your graveyard to the battlefield attached to target creature".into(),
        Effect::ReturnAuraOnEntrant=>"return this Aura from your graveyard to the battlefield attached to that creature".into(),
        Effect::ReturnDepartedAura=>"return this Aura to the battlefield attached to that creature".into(),
        Effect::ReturnAttachedToHost=>format!("return any number of {} to the battlefield attached to enchanted creature",target_filter_plural(&mode.targets[0],true,false)),
        Effect::ChooseCountersFromExile{what,kind,measure,optional}=>{
            let prefix=if *optional{"you may "}else{""};
            let quantity=match measure{
                Measure::Power=>"power",Measure::Toughness=>"toughness",Measure::ManaValue=>"mana value", Measure::ColorCount=>"number of colors",
            };
            format!("{prefix}put X {} counters on {}, where X is the {quantity} of the creature exiled this way",counter(*kind),with_article(&selector(what,false)))
        }
        Effect::ChooseForCombat{what,rule}=>format!(
            "choose any number of {}. Until end of turn, {LASTING}{rule}|each chosen creature{LASTING}",
            selector(what,true)
        ),
        Effect::ChooseDamageRedirect{what,rule}=>format!(
            "choose {}. Until end of turn, {LASTING}{rule}|{LASTING}",
            with_article(&selector(what,false))
        ),
        Effect::ChooseWeakerAttackerForKeywords(keywords)=>format!(
            "choose another attacking creature with lesser power. That creature gains {} until end of turn",
            join(keyword_list(keywords),"and")
        ),
        Effect::ChooseForKeywords{what,keywords}=>format!(
            "choose {}. It gains {} until end of turn",
            with_article(&selector(what,false)),join(keyword_list(keywords),"and")
        ),
        Effect::ChooseCounterRecipients{what,kind,count,limit}=>
            format!("put {} on each of up to {} {}",counters_phrase(&Amount::Fixed(*count),*kind),num(u32::from(*limit)),selector(what,true)),
        Effect::ChooseCounterRecipient{what,kind,count,optional}=>{
            let prefix=if *optional{"you may "}else{""};
            format!("{prefix}put {} on {}",counters_phrase(&Amount::Fixed(*count),*kind),with_article(&selector(what,false)))
        }
        Effect::ReturnWithTypeCounters =>
            "return each of those cards to the battlefield under its owner's control. Each enters with an additional +1/+1 counter if it's a creature and an additional loyalty counter if it's a planeswalker".into(),
        Effect::ReturnAurasOnCreatures =>
            "return all Aura cards from your graveyard to the battlefield enchanting creatures of your choice. Leave any that can't enchant a creature in your graveyard".into(),
        Effect::ReturnAnimated { at_x, power, toughness } => moves::return_animated(mode,at_x,power,toughness),
        Effect::ReturnTargetWithCounterIf { as_type, kind } => format!(
            "return {} to the battlefield. If {} enters this way, it enters with an additional {} counter on it",
            obj(mode,ObjRef::Target(0)),with_article(card_type(*as_type)),counter(*kind)),
        Effect::ReturnWithCounterIf { as_type, kind } => format!(
            "return that card to the battlefield under its owner's control. If it enters as {}, it enters with an additional {} counter on it",
            with_article(card_type(*as_type)), counter(*kind)),
        Effect::ReturnWithFewerCounters(kind) => format!("return it to the battlefield with one fewer {} counter on it",counter(*kind)),
        Effect::PutSourceCounters { what } => format!("put this permanent's counters on {}", obj(mode, *what)),
        Effect::DistributeCounters {kind,count} => format!("distribute {} among creatures you control",counters_phrase(count,*kind)),
        Effect::DistributeDepartedCounters(kind) => format!("distribute a number of {0} counters equal to the number of {0} counters on this permanent among any number of creatures you control",counter(*kind)),
        Effect::PutDepartedCounters { what } => format!("put its counters on {}", obj(mode, *what)),
        Effect::RandomMissingCounter(kinds) => format!(
            "choose a kind of counter at random that this permanent doesn't have on it from among {}. Put a counter of that kind on this permanent",
            join(kinds.iter().copied().map(counter).collect(), "and")
        ),
        Effect::PutChosenCounter{what,fixed,kinds}=>format!(
            "put {}{} on {}",
            fixed.map_or_else(String::new, |k| format!("{} and your choice of ", counters_phrase(&Amount::Fixed(1), k))),
            join(kinds.iter().map(|k|counters_phrase(&Amount::Fixed(1),*k)).collect(),"or"),
            if *what==ObjRef::Noted {"it".into()} else {obj(mode,*what)}
        ),
        // D-996. "Its power" unambiguously names the recipient
        // only when the source puts counters on itself.
        Effect::NoteActivationMana => "note the type of mana spent to pay this activation cost".into(),
        Effect::PutCounters { what, kind, count: Amount::OtherEntrantsThisTurn(subtype) } => format!(
            "put {} on {} for each other {} that entered under your control this turn",
            counters_phrase(&Amount::Fixed(1), *kind), obj(mode,*what),subtype.name()
        ),
        Effect::PutCounters { what, kind, count: Amount::SourcePower } if *what != ObjRef::This => format!(
            "put a number of {} counters equal to this permanent's power on {}",
            counter(*kind), obj(mode,*what)
        ),
        Effect::EvolveCounter => "put a +1/+1 counter on this creature".into(),
        Effect::PutCounters { what, kind, count } => format!(
            "put {} on {}",
            counters_phrase(count, *kind),
            obj(mode, *what)
        ),
        // CR 608.2g: "you may cast those cards without paying their mana costs".
        Effect::PlayNow {
            from,
            cast_only,
            spells,
            free,
            optional,
            count,
        } => play::play_now(mode,from,cast_only,spells,free,optional,count),
        // CR 122.1, 107.14: "you get {E}{E}", "each opponent gets a poison counter".
        Effect::PlayerCounters{who:PlayerRef::Target(0),kind:CounterKind::POISON,count:Amount::Calc(base,Calc::From(n))}
            if matches!(base.as_ref(),Amount::PerPlayer(theirs) if matches!(theirs.as_ref(),Amount::PlayerCounters{players:Who::You,kind:CounterKind::POISON,highest:false})) =>
                format!("if target player has fewer than {} poison counters, they get a number of poison counters equal to the difference",num(*n)),
        Effect::PlayerCounters { who, kind, count } => format!(
            "{} {}",
            verb_you(&player(mode, *who), "get", "gets"),
            player_counters_phrase(count, *kind)
        ),
        Effect::Apply { what, effects, until_end_of_turn } if effects.as_slice()==[ContinuousEffect::SwitchPT]=>format!(
            "switch the power and toughness of {}{}",
            obj(mode,*what),
            if *until_end_of_turn {" until end of turn"}else{""}
        ),
        // CR 613.1b: "gain control of target creature [until end of turn]".
        Effect::Apply {
            what,
            effects,
            until_end_of_turn,
        } if effects.as_slice() == [ContinuousEffect::GainControl] => duration::gain_control(mode,what,until_end_of_turn),
        Effect::ApplyAll { affected, effects, until_end_of_turn: true }
            if matches!(effects.as_slice(),[ContinuousEffect::ModifyByControllerCounters{..}]) =>
            format!("each {} {} until end of turn", selector(affected,false), continuous(effects,false)),
        Effect::ApplyAll { affected, effects, until_end_of_turn: false }
            if effects.as_slice() == [ContinuousEffect::OwnerControl] =>
            format!("each player gains control of all {} they own", selector(affected,true)),
        Effect::ApplyAll {
            affected,
            effects,
            until_end_of_turn,
        } if effects.as_slice() == [ContinuousEffect::GainControl] => duration::gain_control_all(affected,until_end_of_turn),
        Effect::Apply { what, effects, until_end_of_turn } => duration::apply(mode,what,effects,until_end_of_turn),
        Effect::PrivateDig { library,count,choose_one,choose_multiple,permission,source_controller,rest_to_graveyard,ordered_bottom } => library::private_dig(mode,library,count,choose_one,choose_multiple,permission,source_controller,rest_to_graveyard,ordered_bottom),
        Effect::SearchExilePlay { library } => {
            let search = if *library == PlayerRef::You {
                "search your library for a card, exile it face down, then shuffle".into()
            } else {
                format!("search {}'s library for a card and exile it face down. Then that player shuffles", player(mode, *library))
            };
            format!("{search}. You may look at and play that card for as long as it remains exiled")
        }
        Effect::BargainSearch{max_mana_value}=>format!("search your library for a card, exile it face down, then shuffle. If this spell was bargained, you may cast the exiled card without paying its mana cost if that spell's mana value is {max_mana_value} or less. Put the exiled card into your hand if it wasn't cast this way"),
        Effect::NextCascade{..}=>"the next spell that player casts this turn has cascade".into(),
        Effect::NextCascadeAndMayPlaneswalk{..}=>"the next spell you cast this turn has cascade and you may planeswalk".into(),
        Effect::NextTapPayment{convoke}=>format!("the next spell you cast this turn has {}",if *convoke{"convoke"}else{"improvise"}),
        Effect::NextFlash {spell_type} => {
            let spells = match spell_type {
                Some(kind) => format!("{} spell", card_type(*kind)),
                None => "spell of the chosen type".into(),
            };
            format!("the next {spells} you cast this turn can be cast as though it had flash")
        }
        Effect::ProtectNextSpell { types: kinds } => {
            let kind = if kinds.is_empty() {
                String::new()
            } else {
                format!("{} ", types(kinds, "or"))
            };
            format!("the next {kind}spell you cast this turn can't be countered")
        }
        Effect::PreventNext { to, amount: n } => format!(
            "prevent the next {n} damage that would be dealt to {} this turn",
            target(mode, *to)
        ),
        Effect::PreventNextCounted { to, amount: n } => format!(
            "prevent the next {} that would be dealt to {} this turn",
            amount_of(n, "damage"),
            target(mode, *to)
        ),
        Effect::DestroyWeaker=>"choose target creature you control. Destroy all creatures with power less than that creature's power".into(),
        Effect::DestroyStronger{than}=>format!("destroy all creatures with power greater than {}'s power",obj(mode,ObjRef::Target(*than))),
        Effect::DestroyRandomFromOpponents(s) => format!("for each opponent, choose {} they control. Destroy one of the chosen permanents at random", with_article(&selector(s, false))),
        Effect::DestroyOnTails(s) => format!("flip a coin for each {}. Destroy all of them whose coins show tails", selector(s, false)),
        Effect::DestroyCreaturesByStat(test) => format!("destroy all creatures with {}", stat_comparison(test)),
        Effect::DestroyAll(s) => format!("destroy all {}", selector(s, true)),
        Effect::RemoveWithSameName{other_type,action}=>battlefield::remove_with_same_name(mode,other_type,action),
        Effect::DestroyByCombatHistory(s)=>format!("destroy each {} whose controller was dealt combat damage by this permanent this turn",selector(s,false)),
        Effect::DestroyMatching {
            what,
            attached_to_target,
        } => battlefield::destroy_matching(mode,what,attached_to_target),
        Effect::ChooseLinkedCreatureForX=>"choose a creature card exiled with this permanent with mana value X".into(),
        Effect::ChooseLinkedCard=>"choose a card exiled with this permanent".into(),
        Effect::ChooseMarkedExile(kind) => format!("choose an exiled card an opponent owns with a {} counter on it", counter(*kind)),
        Effect::TriggeringPlayerPutsCounters{kind,count}=>format!("that player puts {} on this permanent",counters_phrase(&Amount::Fixed(*count),*kind)),
        Effect::UnattachAndGrant(k) => format!("you may unattach an Equipment from a creature you control. If you do, tap that creature and it gains {} until end of turn",keyword(*k).to_lowercase()),
        Effect::LendEquippedCreature=>"have that player gain control of equipped creature until end of turn. If you do, untap it".into(),
        Effect::DragonCountersByColor => "for each color, put a +1/+1 counter on a Dragon you control of that color. If you put +1/+1 counters on five Dragons this way, you win the game".into(),
        Effect::TakeFromNeighbor => "choose left or right. Each player gains control of all nonland permanents other than this permanent controlled by the next player in the chosen direction".into(),
        Effect::GiveControlToNeighbor { right } => format!("the player to your {} gains control of this permanent", if *right { "right" } else { "left" }),
        Effect::GiveControlToTriggeringPlayer => "that player gains control of this permanent".into(),
        Effect::LendToTriggeringPlayer => "have that player gain control of this permanent until end of turn".into(),
        Effect::DamageChosenCreatureOrPlayer(kind) => format!(
            "this permanent deals {} to a creature or player",
            amount_of(&Amount::CountersOnThis(*kind), "damage")
        ),
        Effect::ExtraLoyaltyUses(n) => format!("you may activate this loyalty ability {} this turn",
            if *n == 1 { "one more time".into() } else {format!("{} more times", num(*n))}),
        Effect::DamageRandomOpponentOrWalker(n) => format!(
            "choose an opponent at random. This permanent deals {} to that player or a planeswalker that player controls",
            amount_of(n, "damage")
        ),
        Effect::ChooseOpponent(crate::OpponentAction::ShareDraw(n)) =>
            format!("choose an opponent. You and that player each draw {}",quantity(&Amount::Fixed(*n),"card","cards")),
        Effect::ChooseOpponent(crate::OpponentAction::ShareUntapNonlands) =>
            "choose an opponent. Untap all nonland permanents you or that player control".into(),
        Effect::ChooseOpponent(crate::OpponentAction::ShareCreatureLife(n)) =>
            format!("choose an opponent. You gain {n} life for each creature you control and that player gains {n} life for each creature they control"),
        Effect::ChooseOpponent(crate::OpponentAction::ShareTokens(make)) => {
            let create=effect(mode,make).replacen("each player creates", "You and that player each create", 1);
            format!("choose an opponent. {create}")
        }
        Effect::ChooseOpponent(crate::OpponentAction::CopyThisSpell) =>
            "choose an opponent. That player copies this spell and may choose new targets for the copy".into(),
        Effect::ChooseOpponent(crate::OpponentAction::SacrificeCreature) =>
            "choose an opponent. That player sacrifices a creature".into(),
        Effect::ChooseOpponent(crate::OpponentAction::DrawHandDifference) =>
            "choose an opponent. If that player has more cards in hand than you, draw cards equal to the difference".into(),
        Effect::ChooseOpponent(crate::OpponentAction::Draw(n)) =>
            format!("an opponent draws {}", quantity(&Amount::Fixed(*n), "card", "cards")),
        Effect::BorrowOpponentCreatures { .. } => format!("gain control of all creatures {} controls until end of turn. Untap those creatures. They gain haste until end of turn. You can't attack that player this turn. You can't sacrifice those creatures this turn",player(mode,PlayerRef::Target(0))),
        Effect::GainTargetPlayersCreatures(target) => format!("gain control of all creatures {} controls", player(mode,PlayerRef::Target(*target))),
        Effect::GiveTargetPermanent => format!(
            "{} gains control of {}", player(mode, PlayerRef::Target(0)), obj(mode, ObjRef::Target(1))
        ),
        Effect::GiveControlToTarget(target) => format!(
            "{} gains control of this permanent", player(mode, PlayerRef::Target(*target))
        ),
        Effect::ChooseOpponent(crate::OpponentAction::GainControlOfTarget) => format!(
            "choose another player. That player gains control of {}",obj(mode,ObjRef::Target(0))
        ),
        Effect::ChooseOpponent(crate::OpponentAction::GainControl) =>
            "an opponent gains control of this permanent".into(),
        Effect::ChooseOpponent(crate::OpponentAction::ShuffleNotedExile) =>
            "an opponent chooses one of the exiled cards. Shuffle it into your library".into(),
        Effect::ChooseOpponent(crate::OpponentAction::ReturnCard) =>
            "choose an opponent. That player returns a card from their graveyard to their hand".into(),
        Effect::PutAnyMilledTapped(cards) => format!("put any number of {} from among the milled cards onto the battlefield tapped",card_list(cards,true)),
        Effect::PutMilledPermanents {cards,up_to} => format!("put up to {} {} from among the milled cards onto the battlefield",num(u32::from(*up_to)),card_list(cards,true)),
        Effect::ReturnDestroyedTargets => "return each card put into a graveyard this way to the battlefield under your control".into(),
        Effect::ReturnAllWithChanges {all_graveyards, entering, counters} => moves::return_all_with_changes(all_graveyards,entering,counters),
        Effect::ReturnDestroyedCreatures {choose_one,entering} => {
            let which=if *choose_one{"a creature card"}else{"each creature card"};
            let mut text=format!("return {which} put into a graveyard this way to the battlefield under your control");
            if !entering.is_empty(){
                text.push_str(&format!(". It {}",continuous_parts(entering,false,true,None)));
            }
            text
        }
        Effect::PutMilledPermanent(cards) => {
            let collective = matches!(&mode.effect,Effect::Seq(v) if matches!(v.first(),
                Some(Effect::Note(first)) if matches!(first.as_ref(),Effect::Mill{who:PlayerRef::Each,..})));
            format!("put {} from among the milled cards onto the battlefield{}",with_article(&card_list(cards,false)),
                if collective { " under your control" } else { "" })
        }
        Effect::RecoverAllMilled(cards) => format!(
            "put all {} from among the milled cards into {}", card_list(cards,true),
            if mode.targets.is_empty() { "your hand" } else { "that player's hand" }),
        Effect::RecoverAnyMilled(cards) => format!("you may put any number of {} from among the milled cards into your hand", card_list(cards,true)),
        Effect::RecoverMilled { cards, must, up_to } => {
            let action = if *must { "put" } else { "you may put" };
            let card = if let Some(n)=up_to {
                format!("up to {} {}", num(u32::from(*n)), card_list(cards,true))
            } else { with_article(&card_list(cards, false)) };
            format!("{action} {card} from among the milled cards into your hand")
        }
        Effect::MatchDefenderHandOrPutCreature => "draw a card for each card in defending player's hand in excess of the number in your hand. If you drew no cards this way, you may put a creature card from your hand onto the battlefield".into(),
        Effect::DefendingPlayerSacrificesWeakest => "defending player sacrifices a creature with the least power among creatures they control".into(),
        Effect::TargetedSacrificeStrongest if mode.groups.is_empty() => "target opponent sacrifices a creature with the greatest power among creatures they control".into(),
        Effect::TargetedSacrificeStrongest => "any number of target opponents each sacrifice a creature with the greatest power among creatures that player controls".into(),
        Effect::OpponentsWhoLostLifeSacrificeStrongest=>"each opponent who lost life this turn sacrifices a creature with the greatest power among creatures they control".into(),
        Effect::ReturnOpponentsGreatestManaCreatures => "each opponent chooses a creature with the greatest mana value among creatures they control. Return those creatures to their owners' hands".into(),
        Effect::OpponentsExileStrongest => "each opponent exiles a creature with the greatest power among creatures that player controls".into(),
        Effect::DamageByExiledPower => "this spell deals damage to each opponent equal to the power of the creature they exiled".into(),
        Effect::ChooseCreatureAndModifyOthers {power,toughness} => format!(
            "choose a creature an opponent controls. Until end of turn, creatures other than this creature and the chosen creature {}",
            continuous(&[ContinuousEffect::ModifyPT(*power,*toughness)],true)
        ),
        Effect::OpponentsSacrificeStrongest => "each opponent sacrifices a creature with the greatest power among creatures that player controls".into(),
        Effect::DrawForCardsDrawn => "each opponent draws a card. You draw a card for each card drawn this way".into(),
        Effect::DrawForEachDrawingOpponent => "each opponent draws a card, then you draw a card for each opponent who drew a card this way".into(),
        Effect::RingTempts=>"the Ring tempts you".into(),
        Effect::CastDefeated => "you may cast it transformed without paying its mana cost".into(),
        Effect::CastOtherExiled(max) => {
            let spells = if *max==1 {
                "a spell from among the other cards exiled this way without paying its mana cost".to_string()
            } else {
                format!("up to {} spells from among the other cards exiled this way without paying their mana costs", num(*max))
            };
            format!("each player exiles cards from the top of their library until they exile a nonland card. An opponent chooses a nonland card exiled this way. You may cast {spells}")
        }
        Effect::AttackRandomNewOpponent => "choose at random one of the opponents this creature didn't attack in your last combat. This creature attacks that player this combat if able. If no opponent can be chosen, tap this creature".into(),
        Effect::VillainousChoice(choice) => choices::villainous_choice(choice),
        Effect::VillainousExile{count}=>format!("each opponent faces a villainous choice — they exile cards from the top of their library until they exile a nonland card and you may cast it without paying its mana cost, or they exile the top {count} cards of their library and this spell deals damage to them equal to those cards' total mana value"),
        Effect::CastExiledNonlands|Effect::CastOpponentsExiledNonlands=>{
            let who=if matches!(e,Effect::CastExiledNonlands){"each player"}else{"each opponent"};
            format!("{who} exiles cards from the top of their library until they exile a nonland card. You may cast any number of spells from among the nonland cards exiled this way without paying their mana costs")
        },
        Effect::SearchWhileBehind(kind) => format!("you may search your library for {} card, put it onto the battlefield tapped. Then if an opponent controls more lands than you, repeat this process once. If you search your library this way, shuffle", with_article(kind.name())),
        Effect::OfferTokens{ token,count,draw }=>{
            let unit = Effect::CreateToken { token:token.clone(),count:count.clone(),who:PlayerRef::You };
            let create = effect(mode,&unit);
            let also = if *draw {"draw a card and "}else{""};
            format!("each opponent may {also}{create}. For each opponent who does, {also}{create}")
        }
        Effect::OfferLandSearch=>"search your library for a land card and put it onto the battlefield. Each opponent may search their library for a land card and put it onto the battlefield. For each opponent who searches a library this way, search your library for a land card and put it onto the battlefield. Then each player who searched a library this way shuffles".into(),
        Effect::SearchGraveyardName=>"choose target card in a graveyard other than a basic card. Search its owner's graveyard, hand, and library for any number of cards with the same name as that card and exile them. Then that player shuffles".into(),
        Effect::SearchNamedCards(n)|Effect::SearchNamedAndDraw(n)=>{
            let draw = if matches!(e, Effect::SearchNamedAndDraw(_)) { ", then draws a card for each card exiled from their hand this way" } else { "" };
            let cards = if *n == 1 { "one card".into() } else { format!("{} cards", num(*n)) };
            format!("choose a card name. Search target opponent's graveyard, hand, and library for up to {cards} with that name and exile them. Then that player shuffles{draw}")
        }
        Effect::ExileThenRevealNamed(n)=>{
            let top=if *n==1{"card".into()}else{format!("{} cards",num(*n))};
            format!("choose a card name. Exile the top {top} of your library, then reveal cards from the top of your library until you reveal a card with the chosen name. Put that card into your hand and exile all other cards revealed this way")
        }
        Effect::ScaleDamageToRecipient { rule } => format!("until your next turn, {LASTING}{rule}|{LASTING}"),
        Effect::ForbidDamagedLifeGain{..}=>"if a player is dealt damage this way, they can't gain life for the rest of the game".into(),
        Effect::RestrictDamagedPlayer{..}=>format!("until your next turn, {} can't cast noncreature spells",target_filter(&TargetFilter::PlayerHitBySource)),
        Effect::RestrictHighestLifeBlocks{..}=>"choose a player with the most life or tied for the most life. Target creature can't be blocked by creatures that player controls this turn".into(),
        Effect::ExileThroughType(kind) => format!("{} exiles cards from the top of their library until they exile {}",player(mode,PlayerRef::Target(0)),with_article(&format!("{} card",card_type(*kind)))),
        Effect::OpponentsExileToManaValue(minimum) => format!("each opponent exiles cards from the top of their library until that player has exiled cards with total mana value {minimum} or more"),
        Effect::ExileToPermanents => "exile cards from the top of your library until X permanent cards have been exiled. Put those permanents onto the battlefield".into(),
        Effect::ExileToManaValue(minimum) => format!("exile cards from the top of your library until you exile cards with total mana value {minimum} or greater"),
        Effect::ExileToHandDamage {repeat_at} => format!("exile cards from the top of your library until you exile a nonland card, then put that card into your hand. If its mana value is {repeat_at} or greater, repeat this process. This creature deals 1 damage to you for each card put into your hand this way"),
        Effect::ExileUntilDuplicate => "exile the top card of your library. You may put that card into your hand unless it shares a name with another card exiled this way. Repeat until you put a card into your hand or two cards exiled this way share a name".into(),
        Effect::AddLoreToCopies { max } => {
            if *max==1 {"if it's a Saga, you may put a lore counter on it".into()}
            else {format!("if it's a Saga, put up to {} lore counters on it",num(*max))}
        }
        Effect::TapThenPayEnergyToStun=>"tap all creatures target player controls. You may pay any amount of {E}. Put a stun counter on each of up to that many creatures tapped this way".into(),
        Effect::SpendEnergy(action) => mana::spend_energy(mode,action),
        Effect::LifeRoundsForTokens { token } => format!(
            "starting with you, each player may pay any amount of life. Repeat until no one pays life in a round. Each player creates {TOKEN}one|{token}{TOKEN} for each 1 life they paid this way"
        ),
        Effect::PayEnergyForToken { token } => format!(
            "you may pay one or more {{E}}. If you do, create {TOKEN}one|{token}|size=X/X{TOKEN}, where X is the amount of {{E}} paid this way"
        ),
        Effect::PayToLook => "pay any amount of mana. Look at that many cards from the top of your library, then put one of them into your hand and the rest on the bottom of your library in a random order".into(),
        Effect::PayForLifeGainDraw => "pay {X}, where X is less than or equal to the amount of life you gained. If you do, draw X cards".into(),
        Effect::PayManaForDraw(mana) => format!("pay {}. If you do, draw X cards", mana.to_text()),
        Effect::OfferTopForDamage => "reveal the top card of your library. Each opponent in turn order may have you put it into your graveyard. The first who does takes damage from this permanent equal to that card's mana value. If no one does, put it into your hand".into(),
        Effect::OpponentsPayLifeToExileTop => "for each opponent in turn order, reveal the top card of your library. That player may pay life equal to its mana value. If they do, exile it. Otherwise, put it into your hand".into(),
        Effect::PayLifeForDraw => "pay any amount of life. If you do, draw that many cards".into(),
        Effect::PayForDrawn { count, life } => format!(
            "choose {} in your hand drawn this turn. For each of those cards, pay {life} life or put the card on top of your library",
            if *count == 1 { "a card".to_string() } else { format!("{} cards",num(u32::from(*count))) }
        ),
        Effect::ReturnToCommand { .. }=>"return it to the command zone".into(),
        Effect::DamagePlayerAndPermanents {amount,planeswalkers,only_permanents} => battlefield::damage_player_and_permanents(mode,amount,planeswalkers,only_permanents),
        Effect::DamageByEach{sources,recipient,fixed}=>battlefield::damage_by_each(mode,sources,recipient,fixed),
        Effect::CopyOtherSpellTarget => "create a token that's a copy of one of those permanents".into(),
        Effect::ExileLibrariesFaceDown { opponents_only, keep } => {
            let player = if *opponents_only { "opponent" } else { "player" };
            let bottom = if *keep == 1 { "card".into() } else { format!("{} cards", num(*keep)) };
            format!("each {player} exiles all but the bottom {bottom} of their library face down")
        }
        Effect::EachCreatureDamagesController(n) => {
            format!("each creature deals {n} damage to its controller")
        }
        Effect::AirbendOtherCreatures{except}=>format!("choose {}, then airbend all other creatures",obj(mode,ObjRef::Target(*except))),
        Effect::CreatureDamagesOthers { source, opponents } => format!(
            "{} deals damage equal to its power to each other creature{}",
            if matches!(mode.targets.get(*source as usize),Some(TargetFilter::CardInGraveyard{..})) {
                "it".to_string()
            } else {obj(mode, ObjRef::Target(*source))},
            if *opponents { " and each opponent" } else { "" }
        ),
        Effect::AmassedPowerDamage(each) => format!(
            "the amassed Army deals damage equal to its power to each {}", each_of(each)
        ),
        Effect::DamageEach { each, amount: a } => format!(
            "this permanent deals {} to each {}",
            amount_of(a, "damage"),
            each_of(each)
        ),
        Effect::ThisExiledCardAttacks => "put it onto the battlefield attacking".to_string(),
        Effect::ReselectAttack => format!(
            "reselect which player or permanent {} is attacking", obj(mode, ObjRef::Target(0))
        ),
        Effect::ExileThenCopies=>format!("exile {}. Each player other than its controller creates a token that's a copy of it",obj(mode,ObjRef::Target(0))),
        Effect::MayExileCombatPartner => "you may exile one of those creatures".into(),
        Effect::ExileForOwnerToken=>format!("exile {}",obj(mode,ObjRef::Target(0))),
        Effect::PutLinkedCreature=>"put a creature card exiled with this permanent onto the battlefield under your control".into(),
        Effect::PutLinkedCreatureWithCounters {kind,number} => {
            let what = counter(*kind);
            let amount=quantity(&Amount::Fixed(*number), &format!("additional {what} counter"), &format!("additional {what} counters"));
            format!("put a creature card exiled with this permanent onto the battlefield under your control with {amount} on it")
        }
        Effect::RandomLinkedEntry=>"choose one of the exiled cards at random and put it onto the battlefield tapped".into(),
        Effect::LinkedToBattlefield{tapped}=>format!("return each exiled card to the battlefield{} under its owner's control",if *tapped{" tapped"}else{""}),
        Effect::ReturnWithLinkedCards=>"return this permanent and the exiled card to their owners' hands".into(),
        Effect::LinkedGroupToHands=>"return all cards exiled with this permanent to their owners' hands".into(),
        Effect::LinkedToHands=>"return the exiled card to its owner's hand".into(),
        Effect::LinkedOthersToGraveyards=>"put each other card exiled with this permanent into its owner's graveyard".into(),
        Effect::LinkedToGraveyards=>"put all cards exiled with this permanent into their owners' graveyards".into(),
        Effect::TokenUnlessSacrifice{token}=>format!("for each opponent, you create {TOKEN}one|{token}{TOKEN} unless that player sacrifices a creature"),
        Effect::ExileForPowerTokens{token}=>format!("exile all creatures. Each player creates {TOKEN}one|{token}{TOKEN} and puts a number of +1/+1 counters on it equal to the total power of creatures they controlled that were exiled this way"),
        Effect::LinkedOwnersManifestDread=>"the exiled card's owner manifests dread".into(),
        Effect::LinkedOwnerTokens{token}=>format!("the exiled card's owner creates {TOKEN}one|{token}|size=X/X{TOKEN}, where X is the mana value of the exiled card"),
        Effect::Airbend{what}=>format!("airbend {}",obj(mode,*what)),
        Effect::ExileByReveal(crate::RevealComparison::TargetPowerAtMost) =>
            "exile target creature if its power is less than or equal to the revealed card's power".into(),
        Effect::ExileByReveal(crate::RevealComparison::CreatureOrPlaneswalkerManaValueLess) =>
            "exile each creature and planeswalker with mana value less than the revealed card's mana value".into(),
        Effect::ExileThenProtect(affected) => format!("exile {}. {} gain protection from each of that creature's colors until end of turn", obj(mode, ObjRef::Target(0)), capitalize(&selector(affected,true))),
        Effect::Exile { what } => format!("exile {}", obj(mode, *what)),
        Effect::ExileUntilTargetLeaves => format!(
            "exile {} until {} leaves the battlefield",
            obj(mode, ObjRef::Target(0)),
            obj(mode, ObjRef::Target(1))
        ),
        Effect::ExileUntilOpponentMonarch => format!(
            "exile {} until an opponent becomes the monarch",
            obj(mode, ObjRef::Target(0))
        ),
        Effect::ExileUntilSourceLeaves { what } => format!(
            "exile {} until this permanent leaves the battlefield",
            obj(mode, *what)
        ),
        Effect::ExileTopForTargetDamage => "choose any number of players, creatures or planeswalkers as targets. For each target, exile your library's top card and deal its mana value in damage to that target".into(),
        Effect::ExileTopAndRandom => "target opponent exiles the top card of their library, a card at random from their graveyard, and a card at random from their hand".into(),
        Effect::ExileCreatureAndGraveyard { who } => format!("{} exiles a creature they control and their graveyard",player(mode,*who)),
        Effect::ExileGraveyard { who } => match who {
            PlayerRef::You => "exile your graveyard".to_string(),
            PlayerRef::EachOpponent=>"exile all cards from all opponents' graveyards".into(),
            PlayerRef::Each=>"exile all cards from all graveyards".into(),
            other => format!("exile {}'s graveyard", player(mode, *other)),
        },
        Effect::AssignFoundLand=>"put one of those lands onto the battlefield tapped and the rest into your hand".into(),
        Effect::DivideSearch { limit, different_names, choose, to_hand } => {
            let found=quantity(&Amount::Fixed(*limit),"card","cards");
            let what=if *different_names {format!("up to {found} with different names")} else {found};
            let number=quantity(&Amount::Fixed(*choose),"card","cards");
            let (first,rest)=if *to_hand {("hand","graveyard")}else{("graveyard","hand")};
            format!("search your library for {what} and reveal them. Target opponent chooses {number} from among them. Put the chosen cards into your {first} and the rest into your {rest}. Then shuffle")
        }
        Effect::OpponentsDivideCreatures => "each opponent separates the creatures they control into two piles. For each opponent, you choose one of their piles. Each opponent sacrifices the creatures in their chosen pile".into(),
        Effect::SacrificePile => "separate all permanents target player controls into two piles. That player sacrifices all permanents in the pile of their choice".into(),
        Effect::ExilePiles {first,second} => format!("exile the top {} of your library face down, then the next {} face down in a separate pile. Look at both piles and turn one face up. An opponent chooses a pile for your hand. Put the rest into your graveyard", quantity(&Amount::Fixed(*first),"card","cards"),quantity(&Amount::Fixed(*second),"card","cards")),
        Effect::PrivatePiles{count,separator}=>choices::private_piles(mode,count,separator),
        Effect::DivideRevealed { count, rest_to_bottom } => public_piles(count, *rest_to_bottom),
        Effect::RevealPiles(n) => public_piles(&Amount::Fixed(*n), false),
        Effect::DivideThree(places) => choices::divide_three(places),
        // "Exile the top two cards of your library", "target opponent exiles the top
        // card of their library".
        Effect::PutOneExiledLand=>"you may put a land card from among those cards onto the battlefield".into(),
        Effect::ChooseExiledForPlay => "choose one of those cards".to_string(),
        Effect::RevealHandOrTop => "reveal a card from your hand or the top card of your library. If you reveal a creature card this way, put it onto the battlefield".into(),
        Effect::PutExiledPermanents(kind) => format!("put all {} cards from among them onto the battlefield",card_type(*kind)),
        Effect::PutExiledLands{..} => "you may put any number of land cards that player owns from exile onto the battlefield under your control".into(),
        Effect::ExileTop {who:who@PlayerRef::Target(_), count:Amount::Calc(base,Calc::Minus(n @ 1..))}
            if **base==Amount::LibraryOf(*who)=>{
                let cards=if *n==1 {"card".into()}else{format!("{} cards",num(*n))};
                format!("exile all but the bottom {cards} of {}'s library",player(mode,*who))
            }
        Effect::ExileTop { who, count } => cards::exile_top(mode,who,count),
        Effect::Mill { who, amount: Amount::Calc(base, how @ (Calc::HalfUp | Calc::HalfDown)) }
            if **base == Amount::LibraryOf(*who)
                || matches!(base.as_ref(), Amount::PerPlayer(size)
                    if **size == Amount::LibraryOf(PlayerRef::You)) => {
                let verb = verb(&player(mode,*who), "mill","mills");
                let whose = if *who == PlayerRef::You { "your" } else { "their" };
                let round = if *how == Calc::HalfUp { "up" } else { "down" };
                format!("{verb} half {whose} library, rounded {round}")
            }
        Effect::MillEach(n)=>format!("each player mills {}",quantity(&Amount::Fixed(*n),"card","cards")),
        Effect::Mill { who, amount: a } => {
            format!(
                "{} {}",
                verb(&player(mode, *who), "mill", "mills"),
                quantity(a, "card", "cards")
            )
        }
        Effect::ApplyControlled {
            target,
            affected,
            effects,
            until_end_of_turn,
        } => format!(
            "{} {} controls {}{}",
            selector(affected, true),
            player(mode, PlayerRef::Target(*target)),
            continuous(effects, true),
            if *until_end_of_turn { " until end of turn" } else { "" }
        ),
        Effect::ApplyWithinTargetPower(effects) => format!(
            "each creature you control with power less than or equal to that {}'s power {} until end of turn",
            if mode.targets[0].requires_creature() {"creature"} else {"land"},
            continuous(effects,false).replace("has ", "gains ")
        ),
        Effect::ApplyWithSharedType(effects) => format!(
            "it and other creatures you control that share a creature type with it each {} until end of turn",
            continuous(effects, true).replace("have ", "gain ")
        ),
        Effect::ApplyAll {
            affected,
            effects,
            until_end_of_turn,
        } => duration::apply_all(affected,effects,until_end_of_turn),
        // "X is this creature's power": "its" could be read as another object's.
        Effect::DrawThenCountOnSource(kind)=>format!("any number of target opponents each draw a card. Put {0} counter on this permanent, then put {0} counter on it for each card drawn this way",with_article(&counter(*kind))),
        Effect::JoinForces => "starting with you, each player may pay any amount of mana. X is the total amount of mana paid this way".into(),
        Effect::ChooseCommanderManaValue => "X is the mana value of a commander you own on the battlefield or in the command zone".into(),
        Effect::SetX(Amount::SourcePower) => "X is this permanent's power".to_string(),
        Effect::SetX(Amount::SourceToughness) => "X is this permanent's toughness".to_string(),
        Effect::SetX(a) => format!("X is {}", amount(a)),
        Effect::TapTargetsByControl{untap_yours:true}=>{
            let chosen=join((0..mode.targets.len()).map(|i|obj(mode,ObjRef::Target(i as u8))).collect(),"and");
            format!("choose {chosen}. Untap the chosen permanents you control")
        }
        Effect::TapTargetsByControl{untap_yours:false}=>"tap the chosen permanents you don't control".into(),
        Effect::Tap { what } => format!("tap {}", obj(mode, *what)),
        Effect::CreateGoadedTokens { token, .. } => format!("each player creates {TOKEN}one|{token}|tapped{TOKEN}. Those tokens are goaded for the rest of the game"),
        Effect::OpponentsCreateCopies { .. } => "each opponent creates a token that's a copy of this permanent. Those tokens are goaded for the rest of the game".into(),
        Effect::UnattachedDamageAndReturn(n) => format!("this Equipment deals {n} damage to any target. Return this Equipment to its owner's hand"),
        Effect::ChangeTypeWord { to } => format!("change the text of that creature by replacing all instances of one creature type with {}",to.name()),
        Effect::Unattach { what } => format!("unattach {}", obj(mode, *what)),
        Effect::Transform { what } => format!("transform {}", obj(mode, *what)),
        Effect::TransformAny(what) => transform_any_text(what),
        Effect::TransformMatching { what, choose_one } => {
            if *choose_one {
                format!("transform {}", with_article(&selector(what, false)))
            } else {
                format!("transform all {}", selector(what, true))
            }
        }
        Effect::TurnFaceDown { what, how } => {
            let face = match how {
               crate::FaceDown::Horror => "a 2/2 Horror creature",
               crate::FaceDown::Cyberman => "a 2/2 Cyberman artifact creature",
               _=>"a 2/2 creature",
            };
            format!("turn {} face down. It becomes {face}",obj(mode,*what))
        }
        Effect::FaceDownLibraryEntry { count, .. } => {
            let (cards,face) = if *count==1 {("card".into(),"It's a 2/2 Cyberman artifact creature")} else {(format!("{} cards",num(*count)),"They're 2/2 Cyberman artifact creatures")};
            format!("put the top {cards} of that player's library onto the battlefield face down under your control. {face}")
        }
        Effect::TurnFaceUp { what, reveal_creature } => {
            let which = obj(mode, *what);
            if *reveal_creature {
                format!("reveal {which}. If it's a creature card, you may turn it face up")
            } else {
                format!("turn {which} face up")
            }
        }
        Effect::ChooseTurnUp { what, optional } => {
            let may = if *optional { "you may " } else { "" };
            format!("{may}turn {} face up", obj_filter(&ObjFilter::Matching(what.clone())))
        }
        Effect::Untap { what } => format!("untap {}", obj(mode, *what)),
        Effect::TapOrUntap { what } => battlefield::tap_or_untap(mode,what),
        Effect::OwnersChooseLibraryEnds(s)=>format!("for each {}, its owner puts it on the top or bottom of their library",selector(s,false)),
        Effect::TradeControlForTurn{player:i,what,haste} => {
            let group=selector(what,true);
            let who=player(mode,PlayerRef::Target(*i));
            let extra=if *haste { format!(". Those {group} gain haste until end of turn") } else {String::new()};
            format!("you and {who} each gain control of all {group} the other controls until end of turn{extra}")
        }
        Effect::TapControlled{player:i,what,action} => battlefield::tap_controlled(mode,i,what,action),
        Effect::TapTriggeringPlayersGroup(s)=>format!("tap all {} that player controls",selector(s,true)),
        Effect::TapAll(s) => format!("tap all {}", selector(s, true)),
        Effect::UntapAll(s) => format!("untap all {}", selector(s, true)),
        Effect::UntapDeclared(s) => format!("untap all {} that attacked this turn", selector(s, true)),
        Effect::UntapIncludingSource(s) => format!("untap this permanent and all {}", selector(s, true)),
        Effect::Discard {
            who,
            amount: Amount::Calc(base,how @ (Calc::HalfUp | Calc::HalfDown)),
            cards, by: Picker::Owner, shown: HandShown::No, unless,
        } if cards.is_empty() && unless.is_empty() && **base==Amount::HandOf(*who) => {
            let discard=verb_you(&player(mode,*who),"discard","discards");
            let whose=if *who==PlayerRef::You{"your"}else{"their"};
            let round=if *how==Calc::HalfUp {"up"}else{"down"};
            format!("{discard} half the cards in {whose} hand, rounded {round}")
        }
        Effect::Discard {
            who,
            amount: a,
            cards,
            by,
            shown,
            unless,
        } => cards::discard(mode,who,a,cards,by,shown,unless),
        Effect::DiscardUpTo{limit}=>match limit{
            None=>"discard any number of cards".into(),
            Some(1)=>"you may discard a card".into(),
            Some(n)=>format!("discard up to {}",quantity(&Amount::Fixed(*n),"card","cards")),
        },
        Effect::DiscardHand { who, cards, reveal } => cards::discard_hand(mode,who,cards,reveal),
        Effect::Sacrifice {
            who,
            what,
            amount: a,
        } => battlefield::sacrifice(mode,who,what,a),
        Effect::GoadWhileCounter {kind,..}=>format!("for as long as that permanent has a {} counter on it, it is goaded, can't attack you or a permanent you control, and can't block creatures you control",counter(*kind)),
        Effect::KeepCreatureWithVow{..}=>"each player puts a vow counter on a creature they control and sacrifices the rest. Each of those creatures can't attack you or planeswalkers you control for as long as it has a vow counter on it".into(),
        Effect::LookThenSacrifice{count}=>{
            let group=if *count==1{"card".into()}else{format!("{} cards",num(*count))};
            format!("look at the top {group} of your library. Then you may sacrifice a creature. If you do, you may put a creature card with mana value X or less from among those cards onto the battlefield, where X is 1 plus the sacrificed creature's mana value. Put the rest on the bottom of your library in a random order")
        }
        Effect::Parley(reward)=>cards::parley(mode,reward),
        Effect::RevealByType{count}=>{
            let group=if *count==1{"card".into()}else{format!("{} cards",num(*count))};
            format!("reveal the top {group} of your library. For each card type, you may put a card of that type from among the revealed cards into your hand. Put the rest on the bottom of your library in a random order")
        }
        Effect::RevealPair=>"you and target opponent each reveal the top card of your library. You each lose life equal to the mana value of the card revealed by the other player. You each put the card you revealed into your hand".into(),
        Effect::ExileForCast(rule)=>play::exile_for_cast(mode,rule),
        Effect::LibraryCast(kind)=>play::library_cast(kind),
        Effect::RevealForMana{symbols,count}=>format!("look at the top card of your library. You may reveal that card if it has {} or more colored mana symbols in its mana cost. If you do, add {} mana in any combination of its colors. Put that card into your hand",num(*symbols),num(*count)),
        Effect::PeekLandOrHand{count:1}=>"look at the top card of your library. If it's a land card, you may put it onto the battlefield tapped. If you don't put the card onto the battlefield, put it into your hand".into(),
        Effect::PeekLandOrHand{count}=>format!("look at the top {} cards of your library. You may put a land card from among them onto the battlefield tapped. If you don't, put a card from among them into your hand. Put the rest on the bottom of your library in a random order",num(*count)),
        Effect::PeekTakeOrLeave{cards}=>format!("look at the top card of your library. If it's {}, you may reveal it and put it into your hand. If you don't put the card into your hand, you may put it into your graveyard",with_article(&card_list(cards,false))),
        Effect::EachMayChoose(crate::PermanentChoice::ExileOpposing{min_mana_value})=>format!(
            "starting with you, each player chooses up to one permanent with mana value {min_mana_value} or greater from among permanents your opponents control. Exile those permanents"
        ),
        Effect::EachMayChoose(crate::PermanentChoice::MustDestroyOthers(types))=>{
            let choices = join(types.iter().map(|t| with_article(card_type(*t))).collect(), "or");
            format!("starting with the next opponent in turn order, each player chooses {choices} you don't control. Destroy each permanent chosen this way")
        }
        Effect::EachMayChoose(crate::PermanentChoice::DestroyOthers(types))=>{
            let choices = join(types.iter().map(|t| with_article(card_type(*t))).collect(), "or");
            format!("starting with you, each player may choose {choices} you don't control. Destroy each permanent chosen this way")
        }
        Effect::EachMayChoose(crate::PermanentChoice::CountersWithAttackRestriction{kind,count,..})=>format!(
            "each player may put {} on a creature they control. If a player does, creatures that player controls can't attack you or planeswalkers you control until your next turn",counters_phrase(&Amount::Fixed(*count),*kind)
        ),
        Effect::EachMayChoose(crate::PermanentChoice::CountersWithProtection{kind,count,..})=>format!(
            "each player may put {} on a creature they control. For each opponent who does, you gain protection from that player until your next turn",counters_phrase(&Amount::Fixed(*count),*kind)
        ),
        Effect::EachMayChoose(crate::PermanentChoice::PutCounters{kind,count})=>format!(
            "each player may put {} on a creature they control",counters_phrase(&Amount::Fixed(*count),*kind)
        ),
        Effect::PayXLifeToKeep(kind)=>format!(
            "for each {}, its controller sacrifices it unless they pay X life",card_type(*kind)
        ),
        Effect::KeepSome(spec)=>battlefield::keep_some(spec),
        Effect::KeepByType(spec)=>battlefield::keep_by_type(spec),
        Effect::SacrificeAll(cards) => battlefield::sacrifice_all(cards),
        Effect::ControllerSacrifices { what: ObjRef::Noted } => "that permanent's controller sacrifices it".into(),
        Effect::ShareKeywords { from_graveyard, self_only, listed } => duration::share_keywords(from_graveyard,self_only,listed),
        Effect::OpponentsChoose(choices) => choices::opponents_choose(choices),
        Effect::AdjustTargetCounter(kind) => {
            let to=target(mode, TargetRef::Target(0));
            let one=with_article(&format!("{} counter",counter(*kind)));
            format!("put {one} on {to} or remove one from it")
        }
        Effect::AdjustCounters { each } => {
            let to = target(mode, TargetRef::Target(0));
            if *each {
                format!("for each kind of counter on {to}, put another counter of that kind on it or remove one from it")
            } else {
                format!("choose a counter on {to}. Remove it or put another counter of that kind on the same object")
            }
        }
        Effect::AddExistingCounter { each } => {
            let to = target(mode, TargetRef::Target(0));
            if *each {
                format!("for each kind of counter on {to}, give it another counter of that kind")
            } else {
                format!("choose a counter on {to}. Give it another counter of that kind")
            }
        }
        Effect::TakeInitiative{who:PlayerRef::You}=>"you take the initiative".into(),
        Effect::TakeInitiative{..}=>"that player takes the initiative".into(),
        Effect::ExileExceptChosenColors=>"each player chooses a color. Exile each permanent unless it is colorless or only the color its controller chose".into(),
        Effect::ReturnThisCardFaceDown => "return this card to the battlefield face down".into(),
        Effect::ReturnFaceDownForest{..}=>"return that card to the battlefield face down under its owner's control as a Forest land".into(),
        Effect::ChangeDayNight(change)=>match change {
            DayNightChange::Day=>"it becomes day",
            DayNightChange::Night=>"it becomes night",
            DayNightChange::Switch=>"if it's night, it becomes day. Otherwise, it becomes night",
        }.into(),
        Effect::Venture=>"venture into the dungeon".into(),
        Effect::DungeonAction(action)=>action.text().into(),
        Effect::VentureUndercity=>"that player ventures into Undercity".into(),
        Effect::ReturnThenShuffleNonlands=>"target opponent chooses a permanent they control and returns it to its owner's hand. Then they shuffle each nonland permanent they control into its owner's library".into(),
        Effect::ShuffleTargetPlayersCards => {
            let n = mode.groups[0].count;
            let cards = if n == 1 { "card" } else { "cards" };
            format!("target player shuffles up to {} target {cards} from their graveyard into their library", num(n.into()))
        }
        Effect::SacrificeAndReturn => {
            let pair = target_group_text(mode, &mode.groups[0]);
            format!("choose {pair}. If both targets are still legal as this ability resolves, that player simultaneously sacrifices the permanent and returns the card to the battlefield")
        }
        Effect::TriggeringPlayerSacrifices => "that player sacrifices that permanent".into(),
        Effect::ControllerSacrifices { what: target @ ObjRef::Target(_) } => {
            format!("the controller of {} sacrifices it", obj(mode, *target))
        }
        Effect::ControllerSacrifices { what } => {
            format!("{}'s controller sacrifices it", obj(mode, *what))
        }
        Effect::RepeatLook { count, life } => format!("look at the top {} cards of your library. You may pay {life} life to put those cards on the bottom in any order and repeat this process. Then shuffle the rest of your library and put the last cards you looked at this way on top in any order",num(*count)),
        Effect::MeldAttacking(pair) => format!(
            "if this creature and a creature named {} are attacking and you own and control both, exile them, then meld them into {}. It enters tapped and attacking",
            pair.partner, pair.result
        ),
        Effect::Meld { result, .. } => format!("exile them, then meld them into {result}"),
        Effect::RepeatMillForColor { nonland } => {
            let who=player(mode,PlayerRef::Target(0));
            let kind=if *nonland {"nonland "}else{""};
            format!("{who} mills two cards. If two {kind}cards that share a color were milled this way, repeat this process")
        }
        Effect::RepeatTokenMill { token, subtype } => {
            let create = effect(mode,&Effect::CreateToken{token:token.clone(),count:Amount::Fixed(1),who:PlayerRef::You});
            format!("{create}, then mill a card. If {} card was milled this way, put a loyalty counter on this planeswalker and repeat this process", with_article(subtype.name()))
        }
        Effect::ExchangeArtifact=>"sacrifice an artifact. If you do, search your library for an artifact card. If its mana value is no greater than the sacrificed artifact's, put it onto the battlefield. Otherwise, you may pay {X}, where X is the difference. If you do, put it onto the battlefield. If you don't, put it into its owner's graveyard. Then shuffle".into(),
        Effect::RepeatDoublePower=>"until end of turn, double target creature's power X times".into(),
        Effect::RepeatExileReturn=>"exile any number of creatures you control, then return them to the battlefield under their owners' control. Then repeat this process X more times".into(),
        Effect::RepeatLandDraw { tapped, draws } => {
            let tapped = if *tapped { " tapped" } else { "" };
            let cards = if *draws == 1 { "a card".into() } else { format!("{} cards", number_word(u32::from(*draws))) };
            format!("you may put a land card from your hand onto the battlefield{tapped}. If you do, draw {cards} and repeat this process")
        }
        Effect::RepeatExileCast {limit} => format!("shuffle your library. As many times as you choose, you may exile the top card of your library. If the total mana value of the cards exiled this way is {limit} or less, you may cast any number of spells from among those cards without paying their mana costs"),
        Effect::RepeatRevealLoss=>"reveal the top card of your library and put it into your hand. You lose life equal to its mana value. You may repeat this process any number of times".into(),
        Effect::PaymentsPerCounter{kind,life}=>format!("for each {} counter on it, each opponent loses {life} life unless that player sacrifices a nonland permanent or discards a card",counter(*kind)),
        Effect::RepeatedPayments { life } => format!("repeat the following process X times. Each opponent loses {life} life unless that player sacrifices a nonland permanent of their choice or discards a card"),
        Effect::DoubleSpellX=>"double the value of X".into(),
        Effect::Vote(rule) => choices::vote(rule),
        Effect::SacrificeToTap { what, gain, draw } => format!(
            "any opponent may sacrifice {}. If one or more do, tap this permanent, you gain {gain} life and you draw {}",
            with_article(card_type(*what)), quantity(&Amount::Fixed(*draw), "card", "cards")
        ),
        Effect::OpponentsSacrificeOrDiscard(filters) => {
            let things = join(filters.iter().map(|s| with_article(&selector(s, false))).collect(), "or");
            format!("each opponent sacrifices {things}. Each opponent who can't discards a card")
        }
        Effect::OpponentsSacrificeOrLose { what, amount:life } => format!(
            "each opponent may sacrifice {} of their choice. Each opponent who doesn't loses life equal to {}",
            with_article(&selector(what,false)), amount(life)
        ),
        Effect::OpponentsDiscardOrLose { cards, life } => format!(
            "each opponent loses {life} life unless they discard {}",
            quantity(&Amount::Fixed(*cards),"card","cards")
        ),
        Effect::DiscardOrSacrificeToDraw{what,count}=>format!(
            "you may discard a card or sacrifice {}. If you do, draw {}",
            with_article(card_type(*what)),quantity(&Amount::Fixed(*count),"card","cards")),
        Effect::DrawUnlessPayment { who, life } => format!(
            "draw a card unless {} sacrifices a creature or pays {life} life",
            player(mode, *who)
        ),
        Effect::LossUnlessPayment { who, life } => format!(
            "{} {life} life unless they sacrifice a nonland permanent or discard a card",
            verb_you(&player(mode, *who), "lose", "loses")
        ),
        Effect::MatchingSacrifices { types, life_loss, draw } => {
            let choices = join(types.iter().map(|t| with_article(card_type(*t))).collect(), "or");
            let drawn = quantity(&Amount::Fixed(*draw), "card", "cards");
            format!("you may sacrifice {choices}. If you do, each opponent may sacrifice a permanent that shares a card type with it. For each opponent who doesn't, that player loses {life_loss} life and you draw {drawn}")
        }
        Effect::SacrificeChoice {
            who,
            cards,
            amount: a,
            up_to,
            greatest_mana_value,
        } => battlefield::sacrifice_choice(mode,who,cards,a,up_to,greatest_mana_value),
        Effect::ReturnForEnergy{grant}=>format!(
            "choose up to one target artifact or creature card in your graveyard. You get {}. Then you may pay an amount of {{E}} equal to that card's mana value. If you do, return it to the battlefield",
            player_counters_phrase(&Amount::Fixed(*grant),CounterKind::ENERGY)
        ),
        Effect::GainTargetActivations => "this permanent gains all activated abilities of target creature until end of turn".into(),
        Effect::GainCastActivations => "this permanent gains all activated abilities of that card until end of turn".into(),
        Effect::SacrificeUnlessEnergy => "sacrifice that token unless you pay an amount of {E} equal to its mana value".into(),
        Effect::ExchangeForEnergy{grant} => format!(
            "exchange control of this permanent and {}. If you do, you get {}, then sacrifice that creature unless you pay an amount of {{E}} equal to its mana value",
            obj(mode,ObjRef::Target(0)),
            player_counters_phrase(&Amount::Fixed(*grant),CounterKind::ENERGY)
        ),
        Effect::SacrificeTargetOrDamage {amount} => format!(
            "choose {}. Its controller may sacrifice it. If they don't, this permanent deals {amount} damage to that player",
            obj(mode,ObjRef::Target(0))
        ),
        Effect::ExchangeOrSacrifice => format!(
            "exchange control of this permanent and {}. If you don't or can't make an exchange, sacrifice this permanent. This ability still resolves if its target becomes illegal",
            obj(mode,ObjRef::Target(0))
        ),
        Effect::SacrificeThis => "sacrifice this permanent".to_string(),
        Effect::ControllerSacrificesThis => "its controller sacrifices it".to_string(),
        Effect::DelayedTrigger { objects: Some(ObjRef::TargetedPermanents), .. }
            if let [group] = mode.groups.as_slice() =>
        {
            format!("{} phase out at the beginning of the next end step", target_group_subject(mode, group))
        }
        // (card-db's `oracle_words_missing` strips "attach this <type> to target creature you
        // control" as Equip's reminder text: keep this wording.)
        // The delayed ability's own text, filled in by `quote_granted` ("at the beginning
        // of the next upkeep, …").
        Effect::DelayedTrigger {
            ability,
            window,
            amount: much,
            objects,
            one,
            every_time,
            player,
        } => duration::delayed_trigger(mode,ability,window,much,objects,one,every_time,player),
        Effect::Reconfigure {target: Some(i)} => format!("attach this permanent to {}", obj(mode, ObjRef::Target(*i))),
        Effect::Reconfigure {target: None} => "unattach this permanent".into(),
        Effect::DiscardOrSacrificeWithDefender => "you and the defending player each discard one card or sacrifice one permanent".into(),
        Effect::OpponentsExileHandOrPermanent => "each opponent exiles a card from their hand or a permanent they control".into(),
        Effect::OpponentsLoseWithout(what) => {
            let alternatives=what.iter().map(|s|with_article(&selector(s,false))).collect::<Vec<_>>().join(" or ");
            format!("each opponent who doesn't control {alternatives} loses the game")
        }
        Effect::AttachEquipmentToChosen(host) => format!("choose {}. Attach any number of Equipment you control to it",with_article(&selector(host,false))),
        Effect::AttachAllControlledEquipment=>"attach all Equipment you control to this creature".into(),
        Effect::ReassignAttachments => "for each Aura and Equipment you control, you may attach it to a creature you control".into(),
        Effect::AttachAny { target: slot, auras, equipment } => {
            let kinds = match (*auras, *equipment) {
                (true, true) => "Auras and Equipment",
                (true, false) => "Auras",
                _ => "Equipment",
            };
            format!("you may attach any number of {kinds} you control to {}", target(mode, TargetRef::Target(*slot)))
        }
        Effect::AttachToControlledCreature => "attach this permanent to a creature you control".into(),
        Effect::AttachToAnotherOpponent => "attach this Aura to another one of your opponents chosen at random".into(),
        Effect::AttachNotedEquipment(kind) => format!("you may attach one of them to {} you control", with_article(kind)),
        Effect::AttachOneEquipment { to, from_source, optional } => {
            let may = if *optional { "you may " } else { "" };
            let eligible = if *from_source { "that was attached to this permanent" } else { "you control" };
            format!("{may}attach an Equipment {eligible} to {}", obj(mode, *to))
        }
        Effect::SacrificeDealerForKin => "you may sacrifice one of them. If you do, reveal cards from the top of your library until you reveal a creature card that shares a creature type with the sacrificed creature. Put that card onto the battlefield and the rest on the bottom of your library in a random order".into(),
        Effect::EquipPlaneswalker => "attach this permanent to target planeswalker you control as though it were a creature".into(),
        Effect::AttachThis { to } => format!("attach this permanent to {}", obj(mode, *to)),
        Effect::Attach { what, to } => {
            format!("attach {} to {}", obj(mode, *what), obj(mode, *to))
        }
        Effect::May(inner) if inner.return_face_choice() =>
            "you may return this card to the battlefield face up or face down".into(),
        // "You may have that player shuffle."
        Effect::May(inner) if matches!(**inner, Effect::Shuffle { who } if who != PlayerRef::You) =>
        {
            let Effect::Shuffle { who } = **inner else {
                unreachable!()
            };
            format!("you may have {} shuffle their library", player(mode, who))
        }
        Effect::TapForX{what,paid}=>{
            let what=what.iter().map(|s|{let mut s=s.clone();s.controller=Who::You;selector(&s,true)}).collect();
            format!("tap X untapped {}. If you do, {}",join(what,"or"),effect(mode,paid))
        }
        Effect::May(inner) => costs::may(mode,inner),
        // CR 603.12: "[do X]. When you do, …".
        Effect::IfDone { first, then } if is_reflexive(then) => {
            let mut reward=effect(mode,then);
            if matches!(first.as_ref(),Effect::GiveControlToTarget(_)){
                reward=reward.replacen("reflexive|", "reflexive-they|", 1);
            }
            format!("{}. {reward}", effect(mode, first))
        }
        Effect::IfDone { first, then } => costs::if_done(mode,first,then),
        Effect::Ninjutsu => "put this card onto the battlefield tapped and attacking the same defender".to_string(),
        Effect::Embalm | Effect::EmbalmAtManaCost => "create a token copy of this card, except it's white, has no mana cost, and is a Zombie in addition to its other types".into(),
        Effect::Eternalize => "create a token copy of this card, except it's black, is 4/4, has no mana cost, and is a Zombie in addition to its other types".into(),
        Effect::Encore => "for each opponent, create a token copy of this card that attacks that opponent this turn if able. The tokens gain haste".to_string(),
        Effect::Myriad => "for each opponent other than the defending player, you may create a tapped token copy of this creature attacking that opponent or a planeswalker they control".to_string(),
        Effect::Harness => "harness this permanent".into(),
        Effect::Blight { who, count } => format!("{} {count}",
            verb(&player(mode, *who), "blight", "blights")),
        Effect::DrawIfMaintainedLife => "if your life total is at least the last total noted for this permanent, draw a card. Then note your life total".into(),
        Effect::TimeTravel => "time travel".into(),
        Effect::ShuffleOwnedPermanents => "each player shuffles the permanents they own into their library and reveals that many cards. Put all artifacts, creatures and lands revealed this way onto the battlefield, then all remaining enchantments. Each player puts the rest on the bottom of their library in any order".into(),
        Effect::NameSticker(reward) => creation::name_sticker(reward),
        Effect::Proliferate => "proliferate".to_string(),
        Effect::ProliferateTimes(Amount::Calc(base, Calc::From(n)))
            if matches!(base.as_ref(), Amount::Noted(cards) if cards.is_empty()) =>
                format!("if you put fewer than {n} cards onto the battlefield this way, proliferate a number of times equal to the difference"),
        Effect::ProliferateTimes(Amount::X) => "proliferate X times".into(),
        Effect::ProliferateTimes(a) => format!("proliferate X times, where X is {}",amount(a)),
        Effect::ProliferateThenPhase => "proliferate. Then choose any number of permanents you control that had a counter put on them this way. Those permanents phase out".into(),
        Effect::ReflectNext => "the next time a source of your choice would deal damage to you this turn, prevent that damage. If damage is prevented this way, this spell deals that much damage to that source's controller".into(),
        Effect::RedirectToSource { what, all } => {
            let single = matches!(what, TargetRef::Target(i) if matches!(
                mode.targets.get(*i as usize), Some(TargetFilter::SingleTargetInstantOrSorcery)
            ));
            let article = if *all || single { "the" } else { "a" };
            format!("change {article} target of {} to this permanent", target(mode, *what))
        }
        Effect::GainCopyAndReselectSpell => format!(
            "gain control of {}. Copy it, then reselect the targets of both spells at random. The new targets can't be you or permanents you control", target(mode, TargetRef::Target(0))
        ),
        Effect::ExchangeSpellAndCreature => "exchange control of target noncreature spell and target creature. Then the spell's controller may choose new targets for it".into(),
        Effect::ExchangeAndRetargetSpell => "exchange control of this permanent and that spell. If you do, you may choose new targets for the spell".into(),
        Effect::GainAndRetargetSpell { what } => format!(
            "gain control of {}. You may choose new targets for it", target(mode, *what)
        ),
        Effect::ChangeTargets { what, single } => {
            if *single {
                format!("change the target of {}", target(mode, *what))
            } else {
                format!("you may choose new targets for {}", target(mode, *what))
            }
        }
        Effect::RedirectCombat => "remove all attacking creatures from combat and untap them. After this phase, there is an additional combat phase. Each of those creatures attacks that combat if able. They can't attack you or planeswalkers you control that combat".into(),
        Effect::RemoveFromCombat { what } => format!("remove {} from combat", obj(mode, *what)),
        Effect::ChangeDoor { room, allow_lock } => match room {
            Some(what) => format!("{} a door of {}", if *allow_lock {"lock or unlock"} else {"unlock"}, obj(mode, *what)),
            None => "unlock a locked door of a Room you control".into(),
        },
        Effect::Regenerate { what } => format!("regenerate {}", obj(mode, *what)),
        Effect::RequireBlock { blocker, attacker, this_combat } => {
            let duration = if *this_combat { "this combat" } else { "this turn" };
            format!("{} blocks {} {duration} if able",obj(mode,*blocker),obj(mode,*attacker))
        }
        Effect::Suspect { what, .. } => format!("suspect {}", obj(mode, *what)),
        Effect::ExileOpponentsTopPrivately => "look at the top card of each opponent's library and exile those cards face down".into(),
        Effect::ExileLinkedPrivateTop => "exile the top card of that player's library face down. You may look at it for as long as it remains exiled".into(),
        Effect::OfferTargetExileForLands => format!(
            "for each opponent, choose up to one {} that player controls. Each chosen permanent's controller may exile it. If any chosen permanents remain on the battlefield, search your library for up to that many land cards, put them onto the battlefield tapped, then shuffle",
            target_filter(&mode.targets[0]).replace(" an opponent controls","")),
        Effect::EachMayPutLand => "each player may put a land card from their hand onto the battlefield, then each opponent who didn't draws a card".into(),
        Effect::GoadSuspected => "goad all suspected creatures".into(),
        Effect::GainGoadedOrSuspected => "gain control of all goaded and/or suspected creatures until end of turn".into(),
        Effect::FlipForLife => "flip a coin. If you win, you gain 1 life and target opponent loses 1 life. If you lose, you lose 1 life and that opponent gains 1 life. The winner decides whether to flip again. Double the life stakes with each flip".into(),
        Effect::GoadForPower => "for each opponent, goad up to one target creature that opponent controls. Put X +1/+1 counters on this creature, where X is the total power of creatures goaded this way".into(),
        Effect::Goad { what } => format!("goad {}", obj(mode, *what)),
        Effect::RegenerateAll(s) => format!("regenerate each {}", selector(s, false)),
        Effect::GoadCreatures(p) => format!("goad each creature {} controls", player(mode, *p)),
        Effect::GoadAll(s) => format!("goad all {}", selector(s, true)),
        // CR 702.26b.
        Effect::PhaseOut {what:ObjRef::Noted} => "those permanents phase out".into(),
        Effect::PhaseOut { what } => format!("{} phases out", obj(mode, *what)),
        Effect::PhaseUntilSourceLeaves { what, tap_on_return } => {
            let tap = if *tap_on_return { ". Tap it as it phases in this way" } else { "" };
            format!("{} phases out until this permanent leaves the battlefield{tap}",obj(mode,*what))
        }
        Effect::UntapAndPhaseUntilSourceLeaves { affected, counter } => format!(
            "untap all {}, then phase them out until this permanent leaves the battlefield. Put {} on this permanent for each {} phased out this way",
            selector(affected,true), counters_phrase(&Amount::Fixed(1),*counter),selector(affected,false)),
        Effect::PhaseOutCreatures(p)=> format!("each creature {} controls phases out",player(mode,*p)),
        Effect::PhaseOutAll(s) => format!("all {} phase out", selector(s, true)),
        Effect::CantBeRegenerated(inner) => duration::cant_be_regenerated(mode,inner),
        Effect::ShuffleSourceAndGraveyard=>"shuffle this permanent and your graveyard into their owners' libraries".into(),
        Effect::ShuffleHandAndGraveyard { who } => {
            let subject = player(mode, *who);
            let owner = if subject == "you" { "your" } else { "their" };
            format!(
                "{} {owner} hand and graveyard into {owner} library",
                verb(&subject, "shuffle", "shuffles")
            )
        }
        Effect::Shuffle { who } => cards::shuffle(mode,who),
        Effect::DrawUpTo { who, amount: a } => cards::draw_up_to(mode,who,a),
        Effect::UntapChosen { what, count, must } => battlefield::untap_chosen(what,count,must),
        Effect::ReturnOneDealer(paid) => format!(
            "you may return one of them to its owner's hand. If you do, {}",effect(mode, paid)
        ),
        Effect::PayTargetEnergy(paid) if paid.takes_target_control() => format!(
            "you may pay an amount of {{E}} equal to {}'s mana value. If you do, gain control of it",obj(mode,ObjRef::Target(0))
        ),
        Effect::PayTargetEnergy(paid) => format!(
            "you may pay an amount of {{E}} equal to {}'s mana value. {}",obj(mode,ObjRef::Target(0)),effect(mode,paid)
        ),
        Effect::UnlessTapEntrant(unpaid) => {
            let text = effect(mode, unpaid);
            let rest = text.strip_prefix("you ").unwrap_or(&text);
            format!("they may tap that permanent. If they don't, you {rest}")
        }
        // "Its controller may draw a card": the instruction in the decider's own words.
        Effect::PlayerMay { who, effect: inner } => costs::player_may(mode,e,who,inner),
        Effect::RecoverRandomGraveyard => "choose a card at random in your graveyard. If it's a creature card, put it onto the battlefield. Otherwise, put it into your hand".into(),
        Effect::RandomHandCard{who,private}=>{
            let p=player(mode,*who);
            if *private{format!("look at a card at random in {} hand",possessive(&p))}
            else{format!("{} a card at random from {} hand",verb(&p,"reveal","reveals"),if p=="you"{"your"}else{"their"})}
        }
        Effect::LookAt { who, top } => {
            let whose = possessive(&player(mode, *who));
            if *top {
                format!("look at the top card of {whose} library")
            } else {
                format!("look at {whose} hand")
            }
        }
        Effect::Bolster(n) => format!("bolster {} (choose a creature you control with the least toughness and put {} on it)",amount(n),counters_phrase(n,CounterKind::PlusOne)),
        Effect::Adapt(n)=>format!("if this permanent has no +1/+1 counters on it, put {} on it",counters_phrase(&Amount::Fixed(*n),CounterKind::PlusOne)),
        Effect::AllowNextAdapt=>"the next time target creature adapts this turn, it adapts as though it had no +1/+1 counters on it".into(),
        Effect::Backup{count,grants} => format!(
            "put {} on target creature. If that's another creature, it {} until end of turn",
            counters_phrase(&Amount::Fixed(*count), CounterKind::PlusOne),continuous(grants,false)),
        Effect::Saddle => "this permanent becomes saddled until end of turn".into(),
        Effect::GainControlOfCastTargets => "gain control of each permanent that spell targeted when cast".into(),
        Effect::Renown(n) => format!("Put {} on this creature and it becomes renowned.", counters_phrase(&Amount::Fixed(*n), CounterKind::PlusOne)),
        Effect::Monstrosity(n) => match n {
            Amount::Fixed(_) | Amount::X => format!("monstrosity {}",amount(n)),
            _ => format!("monstrosity X, where X is {}",amount(n)),
        },
        Effect::SolveCase => "solve this Case".into(),
        Effect::Soulbond=>"you may pair this creature with the other unpaired creature".into(),
        Effect::Fabricate(n) => {
            let counters = counters_phrase(&Amount::Fixed(*n),CounterKind::PlusOne);
            let servos = if *n==1 {"a 1/1 colorless Servo artifact creature token".into()} else {format!("{} 1/1 colorless Servo artifact creature tokens",num(*n))};
            format!("you may put {counters} on this permanent. If you don't, create {servos}")
        }
        Effect::Exploit => "you may sacrifice a creature".to_string(),
        Effect::Extort => "you may pay {W/B}. If you do, each opponent loses 1 life and you gain life equal to the total lost this way".to_string(),
        Effect::SetClassLevel(level) => format!("this permanent becomes level {level}"),
        Effect::Station { .. } => {
            "put a number of charge counters on this permanent equal to the tapped creature's power"
                .to_string()
        }
        Effect::Divide { first } => groups::divide(mode,first),
        Effect::EachTarget(inner) => groups::each_target(mode,inner),
        Effect::Together(v) => groups::together(mode,v),
        Effect::ReturnToBattlefield { what } => {
            format!("return {} to the battlefield", obj(mode, *what))
        }
        Effect::ChooseCards{selection:Some(crate::CardSelectionRule::RandomPlayer),..} =>
            "choose a player at random. That player exiles an instant or sorcery card from their graveyard".into(),
        Effect::ChooseCards {who:PlayerRef::EachOpponent,from:CardZone::Hand,selection:Some(crate::CardSelectionRule::ExileUntilSourceLeaves),shown:crate::HandShown::No,..} =>
            "each opponent exiles a card from their hand until this permanent leaves the battlefield".into(),
        Effect::ChooseCards {who:PlayerRef::EachOpponent,from:CardZone::Hand,selection:Some(crate::CardSelectionRule::ExileUntilSourceLeaves),..} =>
            "each opponent reveals their hand. From each hand, exile a creature card until this permanent leaves the battlefield".into(),
        Effect::ChooseCards {who:PlayerRef::TargetedPlayers,from:CardZone::Library,to:CardDest::LibraryTop,..} =>
            "choose two target players. Each of them searches their library for a card, then shuffles and puts that card on top".into(),
        Effect::ChooseCards {who:PlayerRef::TargetedPlayers,from:CardZone::Library,to:CardDest::Battlefield{..},..} =>
            "any number of target players may each search their library for a basic land card, put it onto the battlefield under their control, then shuffle".into(),
        Effect::ChooseCards {
            from: CardZone::Command,
            cards,
            to: CardDest::Battlefield{tapped:false},
            count:Amount::Fixed(1),who:PlayerRef::You,must:true,by:Picker::Owner,..
        } if matches!(cards.as_slice(), [s] if s.commander == Some(true) && s.controller == Who::You) =>
            "put a commander you own from the command zone onto the battlefield".into(),
        Effect::ChooseCards {
            from: CardZone::Command,
            cards,
            to: CardDest::Hand,
            count: Amount::Fixed(1),
            who: PlayerRef::You,
            must: true,
            by: Picker::Owner,
            ..
        } if matches!(cards.as_slice(), [s] if s.commander == Some(true) && s.controller == Who::You) =>
            "put your commander into your hand from the command zone".into(),
        Effect::ChooseCards {
            from: CardZone::Hand,
            to: CardDest::LibraryTop,
            who: PlayerRef::You,
            by: Picker::Owner,
            shuffle: true,
            cards,
            count,
            must,
            ..
        } => cards::shuffle_from_hand(cards,count,must),
        Effect::ChooseCards{selection:Some(crate::CardSelectionRule::AttackIfType(kind)),..}=>
            format!("you may put a creature card from your hand onto the battlefield. If the card is {}, it enters tapped and attacking", with_article(card_type(*kind))),
        Effect::ChooseCards{to:CardDest::AttackDefenderOrWalker,..}=>
            format!("look at defending player's hand. You may put a creature card from it {}",dest(CardDest::AttackDefenderOrWalker,"their")),
        Effect::ChooseCards{
            who:PlayerRef::Each, by:Picker::Player(PlayerRef::You), from:CardZone::Graveyard, from_all:false,
            to:CardDest::Battlefield{tapped:false}, must:true, gain_control:true, cards,
            count:Amount::Fixed(1), optional:false, ..
        } if matches!(cards.as_slice(),[s] if *s==Selector{types:alloc::vec![CardType::Creature,CardType::Planeswalker],..Selector::default()}) =>
            "for each player, choose a creature or planeswalker card in that player's graveyard. Put those cards onto the battlefield under your control".into(),
        // CR 400.7. Only creature cards moved by this instruction
        // remain candidates, even in the same graveyard.
        Effect::ChooseCards{
            who:PlayerRef::You, by:Picker::Owner, from:CardZone::Graveyard, from_all:false,
            to:CardDest::Battlefield{tapped:false}, must:true, gain_control:true, cards,
            count:Amount::Fixed(1),..
        } if matches!(cards.as_slice(),[s] if *s==Selector{types:alloc::vec![CardType::Creature],noted:Some(true),controller:Who::You,token:Some(false),..Selector::default()}) =>
            "return a creature card put into your graveyard this way to the battlefield under your control".into(),
        Effect::ChooseCards {
            who,
            from,
            cards,
            count,
            must,
            to,
            by,
            from_all,
            gain_control,
            ..
        } if *from_all
            || *gain_control && *from==CardZone::Graveyard
            || matches!(from, CardZone::Battlefield | CardZone::Graveyard)
                && (*who != PlayerRef::You || !by.is_owner())
                && *by != Picker::Random =>
        library::choose_across_players(mode,who,from,cards,count,must,to,by,from_all,gain_control),
        Effect::ChooseCards {
            who,
            from,
            cards,
            count,
            must,
            to,
            reveal,
            shuffle,
            optional,
            share_land_type,
            by,
            shown,
            gain_control,
            ..
        } if !by.is_owner() || !shown.is_no() => {
            let _ = (optional, share_land_type);
            others_cards_text(
                mode, *who, *from, cards, count, *must, *to, *shuffle, *by, *shown, *reveal, *gain_control,
            )
        }
        Effect::ChooseCards {
            who,
            from,
            cards,
            count,
            must,
            to,
            reveal,
            shuffle,
            optional,
            share_land_type,
            selection,
            search_also,
            ..
        } => library::choose_cards(mode,who,from,cards,count,must,to,reveal,shuffle,optional,share_land_type,selection,search_also),
        Effect::Scry {who:PlayerRef::You,amount:a @ (Amount::TriggeringCommanderCasts|Amount::CastSnowMana)} =>
            format!("scry X, where X is {}",amount(a)),
        Effect::Scry { who, amount: a } => {
            format!(
                "{} {}",
                verb(&player(mode, *who), "scry", "scries"),
                amount(a)
            )
        }
        Effect::Manifest { who:PlayerRef::TargetedPlayers, how:crate::ManifestMode::Hand{cloak:false}, amount: n } => creation::manifest_from_hands(mode,n),
        Effect::Manifest { who, how, amount: n } => creation::manifest(mode,who,how,n),
        Effect::SurveilForResult { count, then } => {
            format!("surveil {count}, then {}", effect(mode, then))
        }
        Effect::Surveil { who, amount: a } => {
            format!(
                "{} {}",
                verb(&player(mode, *who), "surveil", "surveils"),
                amount(a)
            )
        }
        Effect::Dig {
            note_revealed: _,
            attach_equipment,
            entry_counters,
            who,
            count,
            reveal,
            take,
            cards,
            to,
            reveal_taken,
            rest,
            rest_random,
        } => library::dig(mode,attach_equipment,entry_counters,who,count,reveal,take,cards,to,reveal_taken,rest,rest_random),
        Effect::Pay {
            who,
            cost: c,
            paid,
            unpaid,
        } => costs::pay(mode,who,c,paid,unpaid),
        Effect::ExileResolvingSpell => "exile this spell".to_string(),
        Effect::ThisSpellToLibrary {below}=>format!("put this spell into its owner's library {} from the top",ordinal(below.saturating_add(1))),
        Effect::ThisSpellToTransformed { counter: kind } => format!("exile this spell, then put it onto the battlefield transformed under its owner's control with {} on it", counters_phrase(&Amount::Fixed(1), *kind)),
        Effect::ThisSpellToExileWithTime(n) => format!("exile this spell with {} on it", counters_phrase(&Amount::Fixed(*n), crate::CounterKind::TIME)),
        Effect::ThisSpellTo { to, shuffle } => play::this_spell_to(to,shuffle),
        Effect::PutInto {
            what,
            to,
            shuffle,
            controller,
            counters,
            transformed,
            below,
            entering,
        } => moves::put_into(mode,what,to,shuffle,controller,counters,transformed,below,entering),
        // What the instruction does is what it says; the instructions after it say
        // "those cards".
        Effect::Imprint(inner) if matches!(inner.as_ref(),Effect::ExileTop {who:PlayerRef::Target(0),count:Amount::Fixed(1)}) =>
            format!("exile the top card of {}'s library", player(mode,PlayerRef::Target(0))),
        Effect::Imprint(inner) if matches!(inner.as_ref(),Effect::Seq(_)) && mode==&Mode::opponent_exiles_in_sequence() =>
            "target opponent exiles a nontoken creature they control, then exiles a nonland card from their graveyard".into(),
        Effect::Note(inner) | Effect::Imprint(inner) => effect(mode, inner),
        Effect::UntilCastLandMana{..}=>"target land gains \"{T}: Add {C}{C}\" until this card is cast from exile. You may cast this card for as long as it remains exiled".into(),
        Effect::GrantGraveyardPlays{kind,..}=>format!("{} cards in your graveyard gain \"You may play this card from your graveyard.\" until end of turn",supertype(*kind)),
        Effect::GrantCreatureGraveyardCasts(_)=>"creature cards in your graveyard gain \"You may cast this card from your graveyard.\" until end of turn".into(),
        Effect::GrantFlashback{target:slot,..}=>{
            let recipient=match slot {
                Some(i)=>obj(mode,ObjRef::Target(*i)),
                None=>"each instant and sorcery card in your graveyard".to_string(),
            };
            format!("{recipient} gains flashback until end of turn. The flashback cost is equal to its mana cost")
        }
        Effect::TokenWithDepartedCounters { token } => format!("create {TOKEN}one|{token}{TOKEN}. Put the counters that were on the permanent that left the battlefield onto that token"),
        Effect::TokenThenMill { token, count, color: test, kind } => {
            let mill = quantity(&Amount::Fixed(*count),"card","cards");
            let bonus=with_article(&format!("{} counter",counter(*kind)));
            format!("create {TOKEN}one|{token}{TOKEN}, then mill {mill}. Put {bonus} on the token if a {} card was milled this way",color(*test))
        }
        Effect::BeholdUntapFound(kind) => format!("you may behold {}. If you do, untap that land",with_article(kind.name())),
        Effect::BeholdForToken { kind, token } => format!("you may behold {}. If you do, create {TOKEN}one|{token}{TOKEN}",with_article(kind.name())),
        Effect::TokenForExileCost { token, .. } => format!(
            "create {TOKEN}one|{token}{TOKEN}. When that token leaves the battlefield, return all other cards exiled to pay this cost to the battlefield tapped under their owners' control"
        ),
        Effect::ExileTopForToken { token, .. } => format!(
            "exile the top card of your library face down and look at it. Create {TOKEN}one|{token}{TOKEN}. When that token leaves the battlefield, put the exiled card into your hand"
        ),
        Effect::ExchangeHandTop=>"exile any number of cards from your hand face down. Put that many cards from the top of your library into your hand. Then look at the exiled cards and put them on top of your library in any order".into(),
        Effect::ExileDamagedTop => "exile the top card of each of those opponents' libraries".into(),
        Effect::SearchExileRest {count}=>format!(
            "search your library and graveyard for {} and exile the rest. Put the chosen {} on top of your library{}",
            quantity(&Amount::Fixed(*count), "card", "cards"),
            if *count==1 {"card"} else {"cards"},
            if *count==1 {""} else {" in any order"}
        ),
        Effect::ExileCorruptedTops=>"each opponent with three or more poison counters exiles the top card of their library face down. You may look at and play those cards for as long as they remain exiled, and you may spend mana as though it were mana of any color to cast those spells".into(),
        Effect::ExileBottom{permission:None,..}=>"exile the bottom card of target opponent's library".into(),
        Effect::ExileBottom{permission:Some(permission),..}=>{
            let spending=match permission.spend {
                crate::ExileSpend::Normal=>"",
                crate::ExileSpend::AnyColor=>" and spend mana as though it were mana of any color to cast those spells",
                crate::ExileSpend::AnyType=>" and spend mana as though it were mana of any type to cast those spells",
            };
            format!("exile the bottom card of each opponent's library face down. For as long as those cards remain exiled, you may look at them and cast permanent spells from among them{spending}")
        }
        Effect::ExileHandsFaceDown => "each player exiles their hand face down".into(),
        Effect::ExileTopFaceDown => "exile the top card of your library face down".into(),
        Effect::OwnerCastNoted { .. } => "for as long as that card remains exiled, its owner may cast it".into(),
        Effect::RestrictReturnedName { .. } => "that creature's owner can't cast spells with the same name as that creature until your next turn".into(),
        Effect::ReplaceNextDraw { .. } => "the next time they would draw a card this turn, instead they exile the top card of their library. They may play it this turn".into(),
        Effect::PlayerLasting { who: PlayerRef::TriggeringController, .. } =>
            "until end of turn, that creature's controller may play that card and spend mana as though it were mana of any color to cast it".into(),
        Effect::PlayerLasting { who, abilities } => duration::player_lasting(mode,who,abilities),
        Effect::PlotNoted => "the card exiled this way becomes plotted. Its owner may cast it as a sorcery on a later turn without paying its mana cost".into(),
        Effect::Hideaway(n)=>format!("look at the top {} cards of your library, exile one face down, then put the rest on the bottom of your library in a random order", num(*n)),
        // CR 603.12: a reflexive ability reached only if something was done: "when you do",
        // "when [that] is [so]".
        Effect::If { .. } if e.exile_tokens_unless_bearer() =>
            "exile that token unless this permanent is your Ring-bearer".into(),
        Effect::If { test, then } if is_reflexive(then) => costs::reflexive(mode,e,test,then),
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::AttackersDeclared,
                    cmp: Cmp::AtMost | Cmp::Exactly,
                    n: 0,
                },
            then,
        } if matches!(
            then.as_ref(),
            Effect::Discard { .. } | Effect::LoseLife { .. }
        ) =>
        {
            format!("{} unless you attacked this turn", effect(mode, then))
        }
        // D-1063. The discard applies at N or fewer. Show the
        // equivalent threshold as an exception to that instruction.
        Effect::If {
            test:Condition::Compare{amount:Amount::CardsIn{zone:CardZone::Graveyard,cards},cmp:Cmp::AtMost,n},
            then,
        } if matches!(then.as_ref(),Effect::Discard{who:PlayerRef::You,..})
                && *n>0 && *n<u32::MAX
                && matches!(cards.as_slice(),[s] if *s==(Selector{controller:Who::You,..Selector::default()})) =>
            format!("{} unless there are {} or more cards in your graveyard",effect(mode,then),num(n+1)),
        Effect::If {
            test:Condition::TriggeringPlayerCount{permanents:Some(s),cmp,n},
            then,
        } if matches!(then.as_ref(),Effect::DealDamage{..})
            && (*cmp==Cmp::AtMost && *n<u32::MAX || *cmp==Cmp::Exactly && *n==0)=>{
               let things=if *n==0 {with_article(&selector(s,false))}else{
                   format!("{} or more {}",num(n+1),selector(s,true))
               };
               format!("{} unless that player controls {things}",effect(mode,then))
            }
        Effect::If{test:Condition::ManaSpent{colors,paid:false},then} if matches!(then.as_ref(),Effect::SacrificeThis)=>{
            let symbols=colors.iter().map(|c|crate::ManaType::from_color(*c).symbol()).collect::<String>();
            format!("sacrifice this permanent unless {symbols} was spent to cast it")
        }
        // CR 603.4. Keep the condition following the instruction
        // distinct from a trigger's intervening condition.
        Effect::If { test: test @ (Condition::PlayerComparison(crate::PlayerComparison::LostLifeThisTurn { .. }) | Condition::EnteringPowerGreater | Condition::ControlGreatestPower | Condition::ControlGreatestToughness | Condition::NoneAttackedYou | Condition::TriggeringPlayerMost(_) | Condition::Is { what: ObjRef::Host, .. }), then } =>
            format!("{} {}", effect(mode, then), condition(test)),
        Effect::If { test, then } => costs::conditional(mode,test,then),
        // CR 702.24a: "you may pay {1} for each age counter on it. If you don't, sacrifice it."
        Effect::PayForEachCounter { kind, cost, unpaid } => costs::pay_for_each_counter(mode,kind,cost,unpaid),
        // D-113: a choice made as it resolves — "you choose: create a Food token, or create a
        // Treasure token" (not "choose one —", which is modes chosen as it is cast).
        Effect::ReturnFromExileAndDraw(kind) => format!("return this card to the battlefield with X +1/+1 counters on it and draw X cards, where X is the number of {} counters on it", counter(*kind)),
        Effect::ChooseOne { who, options } => choices::choose_one(mode,who,options),
        // D-2611. Name the target before testing its counters. This
        // condition selects a branch at resolution (CR 608.2h).
        Effect::IfElse {
            test: test @ Condition::Is {what:target @ ObjRef::Target(_),matches,..},
            then, otherwise,
        } if matches!(matches.as_slice(),[s] if !s.counters.is_empty() || matches!(s.attachment, Some(crate::AttachmentFilter::Equipped(_)))) =>
            format!("choose {}. {}, {}. Otherwise, {}",obj(mode,*target),capitalize(&condition(test)),effect(mode,then),effect(mode,otherwise)),
        // D-1353. Both optional instructions have the same model.
        Effect::IfElse{test,then,otherwise}
            if let (Effect::May(token),Effect::May(copy))=(&**then,&**otherwise)
            && matches!(&**token,Effect::CopyPermanent{what:CopyWhat::Obj(ObjRef::Target(0)),count:Amount::Fixed(1),except,gains,tapped:false,attacking:false} if except.is_empty() && gains.is_empty())
            && matches!(&**copy,Effect::BecomeCopy{recipient:None,what:ObjRef::Target(0),except,keep_ability:true,until_end_of_turn:false} if except.is_empty()) =>
            format!("choose {}. {}, you may create a token that's a copy of it. Otherwise, you may have this permanent become a copy of it, except it has this ability",obj(mode,ObjRef::Target(0)),capitalize(&condition(test))),
        // D-1735. One target and one payment at the applicable price.
        Effect::IfElse{test,then,otherwise}
            if let Effect::Pay{who:PlayerRef::ControllerOf(0),cost:c,paid,unpaid}=then.as_ref()
            && matches!(paid.as_ref(),Effect::Seq(v) if v.is_empty())
            && matches!(unpaid.as_ref(),Effect::Counter{what:TargetRef::Target(0)})
            && matches!(otherwise.as_ref(),Effect::Pay{who:PlayerRef::ControllerOf(0),paid:p,unpaid:u,..} if p==paid && u==unpaid) =>
            format!("{}. {}, counter that spell unless its controller pays {} instead",effect(mode,otherwise),capitalize(&condition(test)),cost(c)),
        // D-795. Only the first mention of the spell targets it.
        Effect::IfElse{test,then,otherwise}
            if matches!(**then,Effect::Counter{what:TargetRef::Target(0)})
            && matches!(&**otherwise,Effect::Pay{who:PlayerRef::ControllerOf(0),paid,unpaid,..}
                if matches!(&**paid,Effect::Seq(v) if v.is_empty()) && unpaid==then) =>
            format!("{}. {}, counter that spell instead",effect(mode,otherwise),capitalize(&condition(test))),
        // D-661, D-2197. Both destinations refer to one graveyard target.
        Effect::IfElse{test,then,otherwise}
            if matches!(&**then,Effect::ChooseOne{who:PlayerRef::You,options}
                        if matches!(options.as_slice(),[hand @ Effect::ReturnToHand{what:ObjRef::Target(0)},
                            Effect::ReturnToBattlefield{what:ObjRef::Target(0)}] if hand==otherwise.as_ref()))
        => {
            let check = match test {
                Condition::Compare{amount:Amount::TriggeringMatches{matches,departed:false},cmp:Cmp::AtLeast,n:1} =>
                    capitalize(&triggering_test(matches,false)).replace("If it's ", "If that land is "),
                _ => capitalize(&condition(test)),
            };
            format!("{}. {check}, you may return that card to the battlefield instead",effect(mode,otherwise))
        }
        // D-2312. Both branches modify this object. Only the branch
        // starting at a different power can create the reflexive trigger.
        Effect::IfElse {
            test: test @ Condition::Compare {amount:Amount::SourcePower,cmp:Cmp::Exactly,n},
            then, otherwise,
        } if matches!(then.as_ref(),Effect::Apply {what:ObjRef::This,..})
            && let Effect::Seq(v)=otherwise.as_ref()
            && let [same,Effect::If {test:after,then:delayed}]=v.as_slice()
            && same==then.as_ref() && test==after && is_reflexive(delayed) =>
        {
            let trigger=effect(mode,delayed).replacen("reflexive|",&format!("reflexive:its power becomes {n} this way|"),1);
            format!("{}. {trigger}", effect(mode,then))
        }
        // D-141: a single graveyard target and a choice of destination.
        Effect::IfElse {
            test,
            then,
            otherwise,
        } if matches!((&**then, &**otherwise),
                (Effect::ReturnToBattlefield { what: ObjRef::Target(i) },
                 Effect::ReturnToHand { what: ObjRef::Target(j) }) if i == j) =>
        {
            format!(
                "{}. {}, return that card to the battlefield instead",
                effect(mode, otherwise),
                capitalize(&condition(test))
            )
        }
        // D-307, D-1427. The trigger doesn't have an intervening if.
        // Its instruction chooses between two outcomes at resolution.
        Effect::IfElse {
            test: test @ Condition::Compare { amount: Amount::TriggeringMatches { .. } | Amount::TriggeringPlayerCounters(_), .. },
            then, otherwise,
        } => {
            if matches!(then.as_ref(), Effect::CreateAttackingToken { .. }) {
                format!("{}. {}, {} instead", effect(mode, otherwise), capitalize(&condition(test)), effect(mode, then))
            } else {
                format!("{} {}. Otherwise, {}", effect(mode,then), condition(test), effect(mode,otherwise))
            }
        }
        // D-1677. The attack history determines the instruction on
        // resolution and never prevents the end-step trigger itself.
        Effect::IfElse {test: Condition::ActivePlayerAttackedYou, then, otherwise} =>
            format!("{} if that player attacked you this turn. Otherwise, {}",effect(mode,then),effect(mode,otherwise)),
        // Forge `Branch`: the condition is counted once; one of the two happens.
        Effect::IfElse {
            test: Condition::CastFor(crate::AltKindName::Escape),
            then,
            otherwise,
        } if matches!(then.as_ref(), Effect::Seq(v) if v.is_empty())
            && matches!(otherwise.as_ref(), Effect::SacrificeThis) =>
            "sacrifice this permanent unless it escaped".into(),
        Effect::Clash { with, won, otherwise } => choices::clash(mode,with,won,otherwise),
        Effect::IfElse {
            test,
            then,
            otherwise,
        } => format!(
            "{}, {}. Otherwise, {}",
            condition(test),
            effect(mode, then),
            effect(mode, otherwise)
        ),
        Effect::MoveAll {
            from,
            whose,
            cards,
            to,
            shuffle, random_bottom,
            controller,
            stat,
        } => moves::move_all(mode,from,whose,cards,to,shuffle,random_bottom,controller,stat),
    }
}
