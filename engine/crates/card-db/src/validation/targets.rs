//! Where a selector, object reference, per-player amount or target index can be read.

use crate::rules::Rules;
use card_model::{
    Amount, CardType, Condition, Effect, Mode, ObjRef, PlayerRef, TargetFilter, TargetRef, Who,
};

/// D-115: is an [`Amount::PerPlayer`] anywhere but in the amount of an instruction done to or
/// by players (and, there, only once and not nested)?
pub(crate) fn per_player_misplaced(e: &Effect) -> bool {
    fn well_placed(a: &Amount) -> bool {
        match a {
            Amount::PerPlayer(inner) => !Rules::of(inner).uses_per_player(),
            Amount::Calc(base, _) => well_placed(base),
            Amount::IfAtLeast { test, .. } => well_placed(test),
            other => !Rules::of(other).uses_per_player(),
        }
    }
    let nested = |a: &Amount| !well_placed(a);
    match e {
        Effect::Seq(v) | Effect::Together(v) => v.iter().any(per_player_misplaced),
        Effect::GrantCreatedTokens { create: e, .. }
        | Effect::Note(e)
        | Effect::ReturnOneDealer(e)
        | Effect::PayTargetEnergy(e)
        | Effect::May(e)
        | Effect::EachTarget(e)
        | Effect::CantBeRegenerated(e) => per_player_misplaced(e),
        Effect::If { test, then } => {
            Rules::of(test).uses_per_player() || per_player_misplaced(then)
        }
        Effect::Clash { won, otherwise, .. } => {
            per_player_misplaced(won) || per_player_misplaced(otherwise)
        }
        Effect::IfElse {
            test,
            then,
            otherwise,
        } => {
            Rules::of(test).uses_per_player()
                || per_player_misplaced(then)
                || per_player_misplaced(otherwise)
        }
        Effect::DealDamage {
            to: TargetRef::Players(_),
            amount,
            ..
        }
        | Effect::Draw { amount, .. }
        | Effect::GainLife { amount, .. }
        | Effect::LoseLife { amount, .. }
        | Effect::SetLife { amount, .. }
        | Effect::Sacrifice { amount, .. }
        | Effect::Mill { amount, .. }
        | Effect::ExileTop { count: amount, .. }
        | Effect::Investigate { count: amount, .. }
        | Effect::OfferTokens { count: amount, .. }
        | Effect::CreateToken { count: amount, .. }
        | Effect::CreateTappedToken { count: amount, .. }
        | Effect::CreateSizedToken { count: amount, .. }
        | Effect::CreateAttackingToken { count: amount, .. }
        | Effect::PlayerCounters { count: amount, .. } => nested(amount),
        other => Rules::of(other).uses_per_player(),
    }
}

/// Does this instruction define X for what follows ("…where X is", `SetX`)?
pub(super) fn first_sets_x(e: &Effect) -> bool {
    match e {
        Effect::SetX(_) | Effect::ChooseCommanderManaValue | Effect::JoinForces => true,
        Effect::Seq(v) => v.iter().any(first_sets_x),
        _ => false,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum TargetRead {
    Object,
    ManaValue,
    CastPayment,
}

/// The target slots whose characteristics, counters or cast payments an effect reads.
pub(super) fn amounts_of_targets(
    e: &Effect,
    out: &mut Vec<(u8, TargetRead)>,
    hands: &mut Vec<PlayerRef>,
) {
    // Walk the serialized form: amounts sit in many places of many effects.
    fn walk(v: &serde_json::Value, out: &mut Vec<(u8, TargetRead)>, hands: &mut Vec<PlayerRef>) {
        match v {
            serde_json::Value::Object(m) => {
                if let Some(serde_json::Value::Object(t)) = m
                    .get("OfTarget")
                    .or_else(|| m.get("CountersOnTarget"))
                    .or_else(|| m.get("TargetPowerExcess"))
                    && let Some(slot) = t.get("slot").and_then(serde_json::Value::as_u64)
                {
                    let mana_value =
                        t.get("what").and_then(serde_json::Value::as_str) == Some("ManaValue");
                    out.push((
                        slot as u8,
                        if mana_value {
                            TargetRead::ManaValue
                        } else {
                            TargetRead::Object
                        },
                    ));
                }
                if let Some(slot) = m
                    .get("ManaSpentOnTarget")
                    .and_then(serde_json::Value::as_u64)
                {
                    out.push((slot as u8, TargetRead::CastPayment));
                }
                if let Some(who) = m
                    .get("HandOf")
                    .or_else(|| m.get("DrawnBy"))
                    .or_else(|| m.get("LibraryOf"))
                    .or_else(|| m.get("LifeOf"))
                    && let Ok(who) = serde_json::from_value::<PlayerRef>(who.clone())
                {
                    hands.push(who);
                }
                m.values().for_each(|x| walk(x, out, hands));
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, out, hands)),
            _ => {}
        }
    }
    if let Ok(v) = serde_json::to_value(e) {
        walk(&v, out, hands);
    }
    out.sort_unstable();
    out.dedup();
}

/// Only admit tests the recorded spell can answer after leaving the stack.
pub(crate) fn cast_history_filter(s: &card_model::Selector, by: Who) -> bool {
    use card_model::Selector;
    *s == Selector {
        controller: by,
        types: s.types.clone(),
        not_types: s.not_types.clone(),
        all_types: s.all_types.clone(),
        historic: s.historic,
        // D-2412. A cast records its own mana cost, even for X = 0.
        // Ability checks would require facts beyond this snapshot.
        mana_test: s
            .mana_test
            .filter(|test| *test == card_model::ManaTest::CostContainsX),
        colors: s.colors.clone(),
        not_colors: s.not_colors.clone(),
        color_count: s.color_count,
        ..Selector::default()
    }
}

/// A selector used where "another" has no meaning must not say it.
pub(super) fn selector(s: &card_model::Selector, p: &mut dyn FnMut(String)) {
    if s.greatest_power
        && (s.types != [CardType::Creature]
            || !matches!(s.controller, Who::Any | Who::You)
            || !s.one_of.is_empty())
    {
        p("greatest power needs a creature and a supported comparison group".into());
    }
    if s.equal_pt && (s.types != [CardType::Creature] || s.toughness_above_power) {
        p("equal power and toughness requires a creature without a conflicting comparison".into());
    }
    if s.checks_total_pt()
        && (s.types != [CardType::Creature]
            || matches!((s.total_pt_min,s.total_pt_max),(Some(lo),Some(hi)) if lo>hi))
    {
        p("a total power and toughness test requires creatures and consistent bounds".into());
    }
    if s.only_source
        || (s.one_of.iter().any(|b| b.only_source)
            && !(s.controller == Who::Any
                && matches!(s.one_of.as_slice(),[first,other] if !other.only_source &&
            *first==(card_model::Selector{only_source:true,..Default::default()}))))
    {
        p("a source branch requires one separate group of permanents".into());
    }
    if !s.one_of.is_empty()
        && (s
            .one_of
            .iter()
            .any(|b| !b.simple_branch() || (s.controller != Who::Any && b.controller != Who::Any))
            || *s
                != (card_model::Selector {
                    one_of: s.one_of.clone(),
                    controller: s.controller,
                    ..Default::default()
                }))
    {
        p("a permanent union supports simple alternatives and a shared controller".into());
    }
    if s.require_all_subtypes
        && (s.subtypes.len() < 2 || !s.subtypes.iter().all(|t| card_model::is_creature_type(t)))
    {
        p("a conjunctive creature type filter needs at least two creature types".into());
    }
    // "Of the chosen type" is the only subtype asked for; "of the chosen color" the only color.
    match s.chosen {
        Some(card_model::OfChosen::Type) if !s.subtypes.is_empty() => {
            p("a selector of the chosen type that names subtypes too".into())
        }
        Some(card_model::OfChosen::Color) if !s.colors.is_empty() => {
            p("a selector of the chosen color that names colors too".into())
        }
        _ => {}
    }
}

/// Count selectors with a binding provided by this instruction.
/// D-069 uses the noted cards. D-202 uses the combat context.
pub(super) fn resolving_selectors(e: &Effect, combat: bool) -> usize {
    let n = |s: &card_model::Selector| {
        usize::from(if combat {
            s.combat_relation.is_some()
        } else {
            s.noted.is_some()
        })
    };
    let nested = |e: &Effect| resolving_selectors(e, combat);
    match e {
        Effect::Seq(v) | Effect::Together(v) => v.iter().map(nested).sum(),
        Effect::If {
            test:
                Condition::Compare {
                    amount: Amount::Count(sel),
                    ..
                },
            then,
        } if !combat => n(sel) + nested(then),
        Effect::ReturnOneDealer(x)
        | Effect::PayTargetEnergy(x)
        | Effect::May(x)
        | Effect::SurveilForResult { then: x, .. }
        | Effect::RemoveForResult { then: x, .. }
        | Effect::RemoveAllButForResult { then: x, .. }
        | Effect::RemoveAmongForResult { then: x, .. }
        | Effect::RemoveChosenForResult { then: x, .. }
        | Effect::UnlessTapEntrant(x)
        | Effect::Note(x)
        | Effect::GrantCreatedTokens { create: x, .. }
        | Effect::If { then: x, .. }
        | Effect::EachTarget(x)
        | Effect::CantBeRegenerated(x)
        | Effect::PlayerMay { effect: x, .. } => nested(x),
        Effect::ChooseCoinCount {
            won: then,
            lost: otherwise,
            ..
        }
        | Effect::FlipCoin {
            won_or_heads: then,
            lost_or_tails: otherwise,
            ..
        }
        | Effect::Clash {
            won: then,
            otherwise,
            ..
        }
        | Effect::IfElse {
            then, otherwise, ..
        } => nested(then) + nested(otherwise),
        Effect::RollDice(roll) => roll.instructions().map(nested).sum(),
        Effect::FlipUntilStop(options) | Effect::ChooseOne { options, .. } => {
            options.iter().map(nested).sum()
        }
        // D-2153. The resolving copy choice carries the source's
        // battlefield identity, even if the source left combat.
        Effect::CopyPermanent {
            what: card_model::CopyWhat::Choose(s),
            ..
        } if combat && s.combat_relation == Some(card_model::CombatRelation::SaddledSource) => n(s),
        // D-1594. A resolution payment retains the original source ID
        // even after the mount or its ability is gone.
        Effect::Pay {
            cost, paid, unpaid, ..
        } if combat => {
            let riders = cost.sacrifice.as_ref().map_or(0, |ch| {
                ch.what
                    .iter()
                    .filter(|s| {
                        s.combat_relation == Some(card_model::CombatRelation::SaddledSource)
                    })
                    .count()
            });
            riders + nested(paid) + nested(unpaid)
        }
        Effect::Pay { paid, unpaid, .. }
        | Effect::IfDone {
            first: paid,
            then: unpaid,
        } => nested(paid) + nested(unpaid),
        Effect::LoseLife {
            amount: Amount::PerPlayer(inner),
            ..
        } if combat => match inner.as_ref() {
            Amount::Count(s)
                if s.combat_relation == Some(card_model::CombatRelation::AttackingYou) =>
            {
                n(s)
            }
            _ => 0,
        },
        Effect::SetX(a) if combat => {
            let base = match a {
                Amount::Calc(base, _) => base.as_ref(),
                _ => a,
            };
            match base {
                Amount::Count(s) => n(s),
                _ => 0,
            }
        }
        Effect::TapAll(s)
        | Effect::OwnersChooseLibraryEnds(s)
        | Effect::UntapAll(s)
        | Effect::DamageByEach { sources: s, .. }
        | Effect::DamageEach { each: s, .. }
        | Effect::ApplyAllUntil { affected: s, .. }
        | Effect::ApplyAll { affected: s, .. }
            if combat =>
        {
            n(s)
        }
        Effect::MoveCounters {
            route:
                card_model::CounterRoute::Gather { from: s, .. }
                | card_model::CounterRoute::Distribute { to: s, .. },
            ..
        } => n(s),
        Effect::RemoveCounters {
            from: card_model::CounterSubject::Each(s),
            ..
        } => n(s),
        // CR 702.122b. The payment pairs keep the exact source
        // object, including when it has left before resolution.
        Effect::MoveAll {
            from: card_model::CardZone::Battlefield,
            cards,
            ..
        } if combat => cards
            .iter()
            .filter(|s| s.combat_relation == Some(card_model::CombatRelation::CrewedSource))
            .count(),
        _ if combat => 0,
        Effect::DestroyRandomFromOpponents(s)
        | Effect::DestroyOnTails(s)
        | Effect::DestroyAll(s)
        | Effect::DestroyByCombatHistory(s)
        | Effect::TapAll(s)
        | Effect::OwnersChooseLibraryEnds(s)
        | Effect::UntapAll(s)
        | Effect::UntapDeclared(s)
        | Effect::UntapIncludingSource(s)
        | Effect::RegenerateAll(s)
        | Effect::GoadAll(s)
        | Effect::PhaseOutAll(s) => n(s),
        Effect::UntapAndPhaseUntilSourceLeaves { affected, .. } => n(affected),
        Effect::DamageByEach { sources: s, .. }
        | Effect::DamageEach { each: s, .. }
        | Effect::ApplyAllUntil { affected: s, .. }
        | Effect::ApplyAll { affected: s, .. }
        | Effect::PutCountersAll { what: s, .. }
        | Effect::PutCountersPerCreature { what: s, .. }
        | Effect::DoubleCountersAll { what: s, .. }
        | Effect::ExileThenProtect(s)
        | Effect::OpponentsSacrificeOrLose { what: s, .. }
        | Effect::Sacrifice { what: s, .. } => n(s),
        Effect::ChooseCards { cards, .. }
        | Effect::Dig { cards, .. }
        | Effect::SacrificeChoice { cards, .. }
        | Effect::SacrificeAll(cards)
        | Effect::OpponentsLoseWithout(cards)
        | Effect::OpponentsSacrificeOrDiscard(cards)
        | Effect::MoveAll { cards, .. } => cards.iter().map(n).sum(),
        _ => 0,
    }
}

/// D-119: a condition about one object names an object of this mode (a target slot it has,
/// the source, the triggering object), and asks only what last known information keeps.
pub(super) fn object_condition(
    test: &card_model::Condition,
    effect: &Effect,
    mode: &Mode,
    p: &mut dyn FnMut(String),
) {
    if matches!(
        test,
        card_model::Condition::DeclaredAttackingYouOrWalker { .. }
    ) {
        p("a live declaration count is an intervening condition".into());
    }
    if matches!(test, card_model::Condition::AttackingHighestLifePlayer) {
        p("checking the defending player's life total needs an attack trigger".into());
    }
    if matches!(
        test,
        card_model::Condition::DefendingThisAttack
            | card_model::Condition::DefenderControlsMore(_)
            | card_model::Condition::AttackedOpponentMoreLife
            | card_model::Condition::NoOtherAttackerAtPlayer
            | card_model::Condition::AttackedOpponentHighestLife
    ) {
        p("a defending player check must be an intervening condition".into());
    }
    if matches!(
        test,
        card_model::Condition::Increment
            | card_model::Condition::CastPaymentExceedsPower
            | card_model::Condition::CastCreatureMana(_)
            | card_model::Condition::CastWithManaFromThis
            | card_model::Condition::CastTreasureMana
    ) {
        p("payment comparison must be an intervening condition".into());
    }
    if matches!(test, card_model::Condition::SourceInYourGraveyard) {
        p("a graveyard source check must be an intervening condition".into());
    }
    if matches!(test, card_model::Condition::SourceInCommand) {
        p("a command-only check must be an intervening condition".into());
    }
    if matches!(test, card_model::Condition::Evolve) {
        p("evolve is an intervening condition".into());
    }
    if matches!(test, card_model::Condition::TriggeringPlayerNotActive) {
        p("the triggering player's turn must be an intervening condition".into());
    }
    if matches!(test, card_model::Condition::ControlExceptEntering { .. }) {
        p("counting other entrants is an intervening condition".into());
    }
    if matches!(test, card_model::Condition::TriggeringPlayerControlsMore(_)) {
        p("a triggering player comparison is an intervening condition".into());
    }
    if matches!(test, card_model::Condition::CreatureDiedOtherThanTarget)
        && (mode.targets != [TargetFilter::Creature] || !mode.groups.is_empty())
    {
        p("checking for another death requires a single creature target".into());
    }
    if let card_model::Condition::ControlExceptTarget(sel) = test
        && (mode.targets != [TargetFilter::Creature]
            || !mode.groups.is_empty()
            || sel.colors.len() != 1
            || *sel
                != (card_model::Selector {
                    other: true,
                    controller: card_model::Who::You,
                    colors: sel.colors.clone(),
                    ..Default::default()
                }))
    {
        p("excluding a target requires one creature and another permanent of one color".into());
    }
    if let card_model::Condition::TargetAtMost { count, .. } = test
        && (!count.stands_alone()
            || !mode.groups.is_empty()
            || !matches!(
                mode.targets.as_slice(),
                [TargetFilter::Creature
                    | TargetFilter::Permanent(_)
                    | TargetFilter::Spell
                    | TargetFilter::SpellMatching(_)
                    | TargetFilter::CardInGraveyard { .. }
                    | TargetFilter::OnStack {
                        abilities: false,
                        ..
                    }]
            ))
    {
        p("a variable threshold requires one object target and an independent count".into());
    }
    let card_model::Condition::Is { what, matches, .. } = test else {
        return;
    };
    match what {
        ObjRef::Target(i) if (*i as usize) < mode.targets.len() => {}
        ObjRef::Noted if mode.returned_condition() == Some(test) => {}
        ObjRef::Host
            if matches!(&mode.effect, Effect::If { test: cond, then }
            if cond == test && matches!(then.as_ref(), Effect::PutCounters { what: ObjRef::Host, .. })) =>
            {}
        ObjRef::This | ObjRef::Triggering => {}
        other => p(format!(
            "a condition about one object can't be about {other:?}"
        )),
    }
    // D-2574, D-2624. The creature is still present at the first
    // instruction. Later checks cannot rely on status or attachments
    // omitted from the departure snapshot.
    let live_target_test = |s: &card_model::Selector| {
        if *what != ObjRef::Target(0)
            || mode.targets != [TargetFilter::Creature]
            || !mode.groups.is_empty()
        {
            return false;
        }
        // D-2822. A plain stat change cannot move the target.
        // No status is inferred from a departure snapshot.
        if s.attacking.is_some() {
            return matches.len() == 1
                && *s
                    == card_model::Selector {
                        attacking: Some(true),
                        ..Default::default()
                    }
                && matches!(&mode.effect, Effect::Seq(parts) if matches!(parts.as_slice(),
                    [Effect::Apply{what:ObjRef::Target(0),effects,until_end_of_turn:true},check]
                        if matches!(effects.as_slice(),[card_model::ContinuousEffect::ModifyPT(..)])
                            && check==effect))
                && matches!(effect, Effect::If {test:Condition::Is{negated:false,..},then}
                    if matches!(then.as_ref(),Effect::AttachAny{target:0,auras:false,equipment:true}));
        }
        if effect != &mode.effect {
            return false;
        }
        if s.tapped.is_some() {
            return matches.len() == 1
                && *s
                    == card_model::Selector {
                        tapped: s.tapped,
                        ..Default::default()
                    }
                && matches!(effect, Effect::If {then, ..} if matches!(then.as_ref(),
                    Effect::May(destroy) if matches!(destroy.as_ref(),Effect::Destroy {what:ObjRef::Target(0)})));
        }
        matches!(
            s.attachment,
            Some(card_model::AttachmentFilter::Equipped(_))
        ) && *s
            == card_model::Selector {
                attachment: s.attachment,
                ..Default::default()
            }
    };
    if matches
        .iter()
        .any(|s| !s.asks_only_characteristics() && !live_target_test(s))
    {
        p("a condition about one object asks what only a live object tells".into());
    }
}

pub(crate) fn flashback_cards(cards: &card_model::Selector, controller: card_model::Who) -> bool {
    cards.types.len() == 2
        && cards.types.contains(&CardType::Instant)
        && cards.types.contains(&CardType::Sorcery)
        && *cards
            == card_model::Selector {
                types: cards.types.clone(),
                controller,
                ..Default::default()
            }
}

pub(super) fn entry_parts(entering: &[card_model::ContinuousEffect], p: &mut dyn FnMut(String)) {
    use card_model::ContinuousEffect as C;
    for part in entering {
        if !matches!(
            part,
            C::AddTypes { .. }
                | C::LoseCreatureTypes
                | C::SetTypes { .. }
                | C::SetPT(..)
                | C::SetColors(_)
                | C::AddColors(_)
                | C::AddKeywords(_)
                | C::LoseAllAbilities
                | C::GrantAbilities(_)
        ) {
            p(format!("{part:?} unsupported as a permanent enters"));
        }
    }
}
