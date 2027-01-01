//! Traversal of creature-type words in printed abilities. Keep explicit
//! subtype and token fields here as new vocabulary is added. Names,
//! labels, mana symbols, counter kinds and granted indices have no
//! creature-type meaning. A referenced grant is visited on its own
//! definition, once, alongside the printed abilities (CR 612.2–3).

use super::*;

pub(super) trait Visitor {
    fn creature_type(&mut self, subtype: &mut CreatureType);
    fn token(&mut self, key: &mut String);
    fn army(&mut self, token: &mut String, kind: &mut CreatureType) {
        let before = *kind;
        self.creature_type(kind);
        if before != *kind {
            self.token(token);
        }
    }
}

pub(super) trait Words {
    fn words(&mut self, w: &mut dyn Visitor);
}
impl<T: Words> Words for Box<T> {
    fn words(&mut self, w: &mut dyn Visitor) {
        self.as_mut().words(w);
    }
}
impl<T: Words> Words for Vec<T> {
    fn words(&mut self, w: &mut dyn Visitor) {
        self.as_mut_slice().words(w);
    }
}
impl<T: Words> Words for [T] {
    fn words(&mut self, w: &mut dyn Visitor) {
        for value in self {
            value.words(w);
        }
    }
}
impl<T: Words> Words for Option<T> {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Some(value) = self {
            value.words(w);
        }
    }
}
impl Words for (Amount, Amount) {
    fn words(&mut self, w: &mut dyn Visitor) {
        self.0.words(w);
        self.1.words(w);
    }
}
impl Words for (String, GroupReward) {
    fn words(&mut self, w: &mut dyn Visitor) {
        self.1.words(w);
    }
}
impl Words for CreatureType {
    fn words(&mut self, w: &mut dyn Visitor) {
        w.creature_type(self);
    }
}
impl Words for String {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Some(mut kind) = CreatureType::named(self) {
            w.creature_type(&mut kind);
            if self != kind.name() {
                *self = kind.name().into();
            }
        }
    }
}

macro_rules! walk {
    ($visitor:ident; $($value:ident),+) => {{ $($value.words($visitor);)+ }};
}
macro_rules! fields {
    ($ty:ident: $($field:ident),+) => {
        impl Words for $ty {
            fn words(&mut self, w: &mut dyn Visitor) {
                $(self.$field.words(w);)+
            }
        }
    }
}
impl Words for Keyword {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Protection(a) | Self::HexproofFrom(a) = self {
            a.words(w);
        }
    }
}
impl Words for SharedKeyword {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Exact(a) = self {
            a.words(w);
        }
    }
}
impl Words for Quality {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::CreatureType(a) = self {
            a.words(w);
        }
    }
}
impl Words for AbilityDef {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Spell(a) | Self::KickedSpell(a) => a.words(w),
            Self::MorphSacrifice(cost) => cost.words(w),
            Self::Activated {
                cost,
                only_if,
                body,
                reduce,
                ..
            } => walk!(w; cost, only_if, body, reduce),
            Self::CostReduction { spells, .. }
            | Self::ColoredReduction { spells, .. }
            | Self::CommandReduction { spells, .. } => spells.words(w),
            Self::SelfCostReduction(a) => a.words(w),
            Self::Mana {
                cost,
                produce,
                only_if,
                spend,
                riders,
                then,
                ..
            } => walk!(w; cost, produce, only_if, spend, riders, then),
            Self::Triggered {
                when,
                intervening_if,
                body,
                ..
            } => walk!(w; when, intervening_if, body),
            Self::Static {
                affected,
                effects,
                only_if,
            } => walk!(w; affected, effects, only_if),
            Self::Replacement { replaces, with } => walk!(w; replaces, with),
            Self::Enchant(a) => a.words(w),
            Self::AdditionalCost(a) => a.words(w),
            Self::CombatRule { affected, rule } => walk!(w; affected, rule),
            Self::PlayerRule { rule, only_if, .. } => walk!(w; rule, only_if),
            Self::FromZone { ability, .. } => ability.words(w),
            Self::AlternativeCost(a) => a.words(w),
            Self::AdditionalTrigger { sources, cause, .. } => walk!(w; sources, cause),
            Self::CantBeCountered { spells } => spells.words(w),
            Self::CantBeRegenerated(a) => a.words(w),
            Self::ManaTrigger { tapped, .. } => tapped.words(w),
            Self::AdditionalCostChoice(a) => a.words(w),
            Self::ConditionalReduction {
                spells, only_if, ..
            } => walk!(w; spells, only_if),
            Self::OptionalCost { cost, .. } => cost.words(w),
            Self::DoesntUntap { what, only_if } | Self::UntapOtherPlayer { what, only_if } => {
                walk!(w; what, only_if)
            }
            Self::TargetReduction { valid, .. } => valid.words(w),
            Self::AdditionalCreatureTypes(a) => a.words(w),
            Self::ActivationReduction { group, .. } => group.words(w),
            Self::Gift { promised, .. } => promised.words(w),
            Self::IgnoreLegendRule(a) => a.words(w),
            Self::FirstInstantSorceryReduction { for_each, .. } => for_each.words(w),
            Self::CountedReduction { spells, count, .. } => walk!(w; spells, count),
            Self::CantPutCounters { on, .. } => on.words(w),
            Self::TargetTax { targets, .. } => targets.words(w),
            Self::GraveyardCounterCost(a) => a.words(w),
            Self::CreatureOutsideBattlefield { subtype, .. } => subtype.words(w),
            Self::CantMoveFromTrigger { on, .. } => on.words(w),
            Self::Offering(a) => a.words(w),
            _ => {}
        }
    }
}
impl Words for Offering {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::CreatureType(a) = self {
            a.words(w);
        }
    }
}
impl Words for TaxTargets {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Subtype(a) = self {
            a.words(w);
        }
    }
}
impl Words for ActivationCut {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Count(a) = self {
            a.words(w);
        }
    }
}
impl Words for ActivationGroup {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Permanents(a) = self {
            a.words(w);
        }
    }
}
impl Words for UntapSubject {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Matching(a) = self {
            a.words(w);
        }
    }
}
impl Words for TriggerCause {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Enters(a) | Self::Dies(a) | Self::Attacks(a) => a.words(w),
            Self::Leaves { what, .. } | Self::WhileYouControl { what, .. } => what.words(w),
            _ => {}
        }
    }
}
impl Words for PlayerRule {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::PlayFrom { cards, .. } | Self::PlayThose { cards, .. } => cards.words(w),
            Self::Protection(a) | Self::HexproofFrom(a) => a.words(w),
            Self::CantCast { spells, .. } | Self::CastAsThoughFlash { spells } => spells.words(w),
            Self::CantActivate { sources, .. } => sources.words(w),
            Self::ZoneSpell(a) => a.words(w),
            Self::UntapLimit { what, .. } => what.words(w),
            _ => {}
        }
    }
}
impl Words for ZoneSpell {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::GraveyardCreature(a) | Self::GraveyardSubtype(a) => a.words(w),
            Self::GraveyardCreatureFinality { kind, .. } => kind.words(w),
            _ => {}
        }
    }
}
impl Words for CombatRule {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::CantBeBlocked { by } => by.words(w),
            Self::CantBlockAttackers(a) => a.words(w),
            Self::AttackTax { amount, .. } => amount.words(w),
            Self::CantBeBlockedIf { by, test } => walk!(w; by, test),
            Self::CantAttackAt { unless, .. } => unless.words(w),
            Self::Conditional { test, rule } => walk!(w; test, rule),
            Self::CantBeBlockedIfDefenderControls { by, what, .. } => walk!(w; by, what),
            _ => {}
        }
    }
}
impl Words for DefenderTest {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Controls { what, .. } = self {
            what.words(w);
        }
    }
}
impl Words for Selector {
    fn words(&mut self, w: &mut dyn Visitor) {
        // CR 700.12. An outlaw is a collective term. The five individual
        // creature types appear only in the definition of that term.
        if self.subtypes != OUTLAW_TYPES {
            self.subtypes.words(w);
        }
        if self.not_subtypes != OUTLAW_TYPES {
            self.not_subtypes.words(w);
        }
        self.keywords.words(w);
        self.not_keywords.words(w);
        self.mana_value_at_most.words(w);
        self.one_of.words(w);
        self.mana_value_test.words(w);
    }
}
impl Words for ManaValueTest {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Exactly(a) | Self::LessThan(a) | Self::GreaterThan(a) => a.words(w),
            Self::AtMostControlledSubtype(a) => a.words(w),
            _ => {}
        }
    }
}
impl Words for ObjFilter {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Matching(a) | Self::ThisOr(a) | Self::ThisMatching(a) => a.words(w),
            Self::AnyOf(a) => a.words(w),
            Self::ThisMatchingOr { this, other } => walk!(w; this, other),
            _ => {}
        }
    }
}
impl Words for CastTarget {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Permanent(a) = self {
            a.words(w);
        }
    }
}
impl Words for AttackCheck {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::WithOthers { what, .. } => what.words(w),
            Self::While(a) => a.words(w),
            _ => {}
        }
    }
}
impl Words for Trigger {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::DiscardsMatching { subtypes, .. } => subtypes.words(w),
            Self::PlayersAttackedBy(kind) | Self::PlayerLoses(LosingPlayer::AttackedBy(kind)) => {
                kind.words(w)
            }
            Self::Enters(a)
            | Self::Dies(a)
            | Self::Attacks(a)
            | Self::Leaves(a)
            | Self::AttacksAlone(a)
            | Self::Blocks(a)
            | Self::BecomesBlocked(a)
            | Self::Unblocked(a)
            | Self::BecomesTapped(a)
            | Self::FirstTapThisTurn(a)
            | Self::BecomesRenowned(a)
            | Self::TurnedFaceUp(a)
            | Self::BecomesUntapped(a)
            | Self::EntersWhileInGraveyard(a)
            | Self::EntersWhileInExile(a)
            | Self::EntersNotByThisAbility(a)
            | Self::EntersExceptFrom { what: a, .. }
            | Self::UnplayedLandGroup(a)
            | Self::NoManaEntryGroup(a)
            | Self::DiesWhileInGraveyard(a)
            | Self::GraveyardEntryGroup(a)
            | Self::GraveyardGroupWhileCounters { what: a, .. }
            | Self::TappedOutsideDeclaration(a)
            | Self::UnblockedWhileInExile(a)
            | Self::UnblockedAgainstPlayer(a)
            | Self::BlocksOrBecomesBlockedByThis(a)
            | Self::Transformed(a) => a.words(w),
            Self::Cast { spells, .. } | Self::ManaSpent { spells, .. } => spells.words(w),
            Self::Any(a) => a.words(w),
            Self::Damage { by, to, .. } => walk!(w; by, to),
            Self::PlayersDamaged { by, .. } => by.words(w),
            Self::PlayerAttacks { with, .. } => with.words(w),
            Self::PlaysLand { land, .. } => land.words(w),
            Self::Sacrifices { what, .. }
            | Self::ChangesZone { what, .. }
            | Self::TokensCreated { what, .. }
            | Self::CountersPlaced { what, .. }
            | Self::DiesWithCounters { what, .. }
            | Self::LeavesWithoutDying { what, .. }
            | Self::OpponentTargets { what, .. }
            | Self::PermanentTargeted { what, .. } => what.words(w),
            Self::BlockedBy { attacker, blocker } => walk!(w; attacker, blocker),
            Self::CastTargeting {
                spells, targets, ..
            } => walk!(w; spells, targets),
            Self::AttacksWhen { attacker, check } => walk!(w; attacker, check),
            Self::PlayerAttacksWhen { check, .. } => check.words(w),
            Self::DuringTurn { event, .. } | Self::DuringPhase { event, .. } => event.words(w),
            Self::UntilActionTaken(a) => a.words(w),
            Self::FirstCastOfEach { subtype } => subtype.words(w),
            Self::AttackEachPlayer { with, .. } => with.words(w),
            Self::YouPutCounters { on } => on.words(w),
            Self::ActiveOpponentDraws(a)
            | Self::ActiveOpponentGainsLife(a)
            | Self::TappedGroup(a) => a.words(w),
            Self::ControlThreshold { what, .. } | Self::ControlsNone(what) => what.words(w),
            _ => {}
        }
    }
}
impl Words for GroupDealer {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::YourCreatures(a) => a.words(w),
            Self::YourPermanents(a) => a.words(w),
            _ => {}
        }
    }
}
impl Words for DamageTo {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Permanent(a) => a.words(w),
            Self::Either { permanent, .. } => permanent.words(w),
            _ => {}
        }
    }
}
impl Words for Condition {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Control { what, .. }
            | Self::ControlAtMost { what, .. }
            | Self::ControlExceptEntering { what, .. } => what.words(w),
            Self::CardsInGraveyard { cards, .. } => cards.words(w),
            Self::Compare { amount, .. } => amount.words(w),
            Self::Is { matches, .. } => matches.words(w),
            Self::OpponentControlsMore(a)
            | Self::TriggeringPlayerControlsMore(a)
            | Self::ControlExceptTarget(a) => a.words(w),
            Self::SourceMatches { what, or_control } => walk!(w; what, or_control),
            Self::TargetAtMost { count, .. } | Self::ToSolve { count, .. } => count.words(w),
            Self::TriggeringPlayerCount { permanents, .. } => permanents.words(w),
            Self::LibraryAtMost(a) => a.words(w),
            Self::DuringTurn { other, .. } => other.words(w),
            Self::EquippedInCombatWith(a) => a.words(w),
            Self::ControlPair(a) => a.words(w),
            Self::CombatDamageBy(a) | Self::ToSolveWithoutSuspected(a) => a.words(w),
            _ => {}
        }
    }
}
impl Words for Affected {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::All(a) => a.words(w),
            Self::InZones { cards, .. } => cards.words(w),
            Self::Qualified { filter, .. } => filter.words(w),
            _ => {}
        }
    }
}
impl Words for ContinuousEffect {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::AddTypes { subtypes, .. } | Self::SetTypes { subtypes, .. } => subtypes.words(w),
            Self::AddKeywords(a) | Self::LoseKeywords(a) | Self::CantHaveKeywords(a) => a.words(w),
            Self::ModifyPTBy { power, toughness } => walk!(w; power, toughness),
            Self::SetPTBy { power, toughness } | Self::SetBasePT { power, toughness } => {
                walk!(w; power, toughness)
            }
            Self::RemoveSubtypes(a) => a.words(w),
            Self::GainActivated { from, .. } => from.words(w),
            Self::GainLinkedActivated(a) | Self::GainTopActivated(a) => a.words(w),
            Self::AuraProtection(a) => a.words(w),
            _ => {}
        }
    }
}
fields!(StatComparison: count);
impl Words for Replaces {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::OtherEnters(a) | Self::Dies(a) => a.words(w),
            Self::Damage { by, to, .. } => walk!(w; by, to),
            Self::Tokens { token, .. } => token.words(w),
            Self::Counters { on, .. } => on.words(w),
            _ => {}
        }
    }
}
impl Words for AfterPrevention {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Tokens(a) => w.token(a),
            Self::RemoveAndCreate { token, .. } => w.token(token),
            _ => {}
        }
    }
}
impl Words for PreventionAmount {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Count(a) = self {
            a.words(w);
        }
    }
}
impl Words for ReplaceWith {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::ExileAndCreateToken(token) => w.token(token),
            Self::EntersWithCounted { amount, .. } => amount.words(w),
            Self::EntersTappedUnless(a) => a.words(w),
            Self::EntersTappedUnlessYou(a) | Self::EntersOnlyIfYou(a) => a.words(w),
            Self::AddTokens { tokens, .. } => {
                for s in tokens {
                    w.token(s);
                }
            }
            Self::ReplaceTokens(a) | Self::ChooseTokensInstead(a) => {
                for s in a {
                    w.token(s);
                }
            }
            Self::EntersAsCopy { of, except, .. } | Self::CopyUntilTurnedDown { of, except } => {
                walk!(w; of, except)
            }
            Self::EntersWithIf { test, .. } => test.words(w),
            Self::PreventAmount(a) => a.words(w),
            Self::PreventThen { effect, .. } => effect.words(w),
            Self::EntersAsCopyWithEmbalm { of } => of.words(w),
            Self::ChooseTypeWithCounters { count, .. } => count.words(w),
            Self::EntersWithPowerAndSubtype(a) => a.words(w),
            Self::ChooseCreatureType(a) | Self::EntersWithCountersForTypes(a) => a.words(w),
            Self::TurnUpCounters(a) => a.words(w),
            Self::EntersWithCountersAndKeyword { keyword, .. } => keyword.words(w),
            Self::EntersAsCreature(a) => a.words(w),
            _ => {}
        }
    }
}
fields!(EntryCreature: subtype);
impl Words for EntryCondition {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Check(a) = self {
            a.words(w);
        }
    }
}
impl Words for CopyExcept {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::AddKeywords(a) => a.words(w),
            Self::AddTypes { subtypes, .. } => subtypes.words(w),
            Self::SetCreatureTypes(a) => a.words(w),
            Self::CreatureOnly(a) => a.words(w),
            Self::EntryCreature(a) => a.words(w),
            _ => {}
        }
    }
}
impl Words for CopyWhat {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Each(a) | Self::Choose(a) | Self::ChooseDifferentNames(a) => a.words(w),
            Self::EachOfPlayer { what, .. } => what.words(w),
            Self::CombinedCreature(a) => a.words(w),
            _ => {}
        }
    }
}
impl Words for AsEnters {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Reveal(a) | Self::Discard(a) => a.words(w),
            Self::RevealOrControl(a) => a.words(w),
            _ => {}
        }
    }
}
fields!(Signed: amount);
impl Words for Body {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Effect(a) => a.words(w),
            Self::Modal { modes, more, .. } => walk!(w; modes, more),
            Self::Fused(a) | Self::Simultaneous(a) => a.words(w),
            Self::OptionalPlayerPair(a) | Self::RandomMode(a) | Self::DistinctOpponentModes(a) => {
                a.words(w)
            }
        }
    }
}
fields!(MoreModes: only_if);
fields!(Mode: targets, effect);
impl Words for TargetFilter {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Permanent(a)
            | Self::PermanentChosenByDamagedPlayer(a)
            | Self::PlayerOr(a)
            | Self::OpponentOr(a) => a.words(w),
            Self::CardInGraveyard { cards, .. } | Self::EventPlayersGraveyard { cards, .. } => {
                cards.words(w)
            }
            Self::SpellMatching(a) => a.words(w),
            Self::CreatureToughnessAtMostCount(a) => a.words(w),
            Self::OtherGraveyardCreatureAtMostDyingPower { excluded } => excluded.words(w),
            Self::NonlandOfCombatRecipient { kind, .. } => kind.words(w),
            Self::Targeting { base, targets } => walk!(w; base, targets),
            Self::SpellOrPermanent { spell, permanent } => walk!(w; spell, permanent),
            _ => {}
        }
    }
}
fields!(Cost: sacrifice, paired_sacrifice, discard, exile_from_hand, reveal_from_hand, exile_from_graveyard, exile_permanents, return_to_hand, remove_any, behold_exile, choose_permanent, choice_x, tap_others);
impl Words for GraveyardExile {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Cards(a) | Self::Craft(a) | Self::CraftAtLeast(a) => a.words(w),
            Self::X(a) => a.words(w),
            _ => {}
        }
    }
}
fields!(CounterCost: permanents);
fields!(AltCost: kind, cost, only_if);
impl Words for AltKind {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Overload(a) | Self::Cleave(a) => a.words(w),
            Self::WithoutManaCost(a) => a.words(w),
            Self::LimitedPrice(a) => a.words(w),
            Self::Prowl(a) => a.words(w),
            _ => {}
        }
    }
}
impl Words for LimitedPrice {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::HandNoncreatureOr(a) => a.words(w),
            Self::LinkedThisTurn(a, b) => {
                a.words(w);
                b.words(w);
            }
            _ => {}
        }
    }
}
impl Words for FreeCast {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Subtype(a) | Self::CreatureSubtype(a) = self {
            a.words(w);
        }
    }
}
impl Words for ActivationChoice {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Sacrifice(a)
        | Self::Discard(a)
        | Self::Tap(a)
        | Self::RemoveFromOne(a)
        | Self::RemoveAmong(_, a) = self
        {
            a.words(w);
        }
    }
}
fields!(CostChoice: what);
impl Words for ManaProduce {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Counted { amount, .. } | Self::CombinationCounted { amount, .. } => {
                amount.words(w)
            }
            Self::Reflected { from, .. }
            | Self::ColorAmong { from }
            | Self::EachColorAmong { from }
            | Self::GraveyardColor { from } => from.words(w),
            Self::ReflectedCounted { from, amount, .. } => walk!(w; from, amount),
            _ => {}
        }
    }
}
fields!(ManaRiders: uncounterable, haste, counters);
fields!(ManaCounters: spells);
fields!(ManaHaste: spells);
fields!(ManaRestriction: spells, abilities, sources);
impl Words for Effect {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::ChangeTypeWord { to } => to.words(w),
            Self::DamageByEach { sources, .. } => sources.words(w),
            // CR 701.47. The keyword names the added type. Army
            // belongs to the rules definition, not the keyword argument.
            Self::Amass {
                token,
                subtype,
                count,
            } => {
                w.army(token, subtype);
                count.words(w);
            }
            Self::Seq(a) | Self::Together(a) => a.words(w),
            Self::DealDamage { amount, .. }
            | Self::Draw { amount, .. }
            | Self::GainLife { amount, .. }
            | Self::LoseLife { amount, .. }
            | Self::DamageEachPlayer { amount }
            | Self::Mill { amount, .. }
            | Self::Scry { amount, .. }
            | Self::Surveil { amount, .. }
            | Self::AddMana { amount, .. }
            | Self::AddManaOf { amount, .. }
            | Self::DrawUpTo { amount, .. }
            | Self::PreventNextCounted { amount, .. }
            | Self::Manifest { amount, .. }
            | Self::AddManaCombination { amount, .. }
            | Self::SetLife { amount, .. } => amount.words(w),
            Self::ChooseOpponent(a) => a.words(w),
            Self::CreateToken { token, count, .. }
            | Self::CreateTappedToken { token, count, .. }
            | Self::CreateAttackingToken { token, count, .. }
            | Self::OfferTokens { token, count, .. } => {
                w.token(token);
                count.words(w);
            }
            Self::PutCounters { count, .. }
            | Self::PlayerCounters { count, .. }
            | Self::ExileTop { count, .. }
            | Self::Investigate { count, .. }
            | Self::Bolster(count)
            | Self::Explore { count, .. }
            | Self::Connive { count, .. }
            | Self::ExtraTurns { count, .. }
            | Self::ExtraPhases { count, .. }
            | Self::PrivateDig { count, .. }
            | Self::Endure { count, .. } => count.words(w),
            Self::Apply { effects, .. } | Self::ApplyUntil { effects, .. } => effects.words(w),
            Self::DestroyRandomFromOpponents(a)
            | Self::DestroyOnTails(a)
            | Self::DestroyAll(a)
            | Self::OwnersChooseLibraryEnds(a)
            | Self::TapAll(a)
            | Self::TapTriggeringPlayersGroup(a)
            | Self::UntapAll(a)
            | Self::GoadAll(a)
            | Self::PhaseOutAll(a)
            | Self::ExploreAll(a)
            | Self::UntapDeclared(a)
            | Self::UntapIncludingSource(a)
            | Self::RegenerateAll(a)
            | Self::DestroyByCombatHistory(a)
            | Self::ExileThenProtect(a) => a.words(w),
            Self::DamageEach { each, amount } => walk!(w; each, amount),
            Self::ApplyAll {
                affected, effects, ..
            }
            | Self::ApplyAllUntil {
                affected, effects, ..
            }
            | Self::ApplyControlled {
                affected, effects, ..
            } => walk!(w; affected, effects),
            Self::May(a)
            | Self::Note(a)
            | Self::CantBeRegenerated(a)
            | Self::EachTarget(a)
            | Self::Imprint(a)
            | Self::UnlessTapEntrant(a) => a.words(w),
            Self::SetX(a)
            | Self::ProliferateTimes(a)
            | Self::Discover(a)
            | Self::Monstrosity(a) => a.words(w),
            Self::Discard {
                amount,
                cards,
                unless,
                ..
            } => walk!(w; amount, cards, unless),
            Self::DiscardHand { cards, .. }
            | Self::RecoverAnyMilled(cards)
            | Self::RecoverAllMilled(cards)
            | Self::RecoverMilled { cards, .. }
            | Self::PeekTakeOrLeave { cards }
            | Self::PutAnyMilledTapped(cards)
            | Self::PutMilledPermanents { cards, .. } => cards.words(w),
            Self::Sacrifice { what, amount, .. }
            | Self::OpponentsSacrificeOrLose { what, amount } => walk!(w; what, amount),
            Self::ChooseCards {
                cards,
                count,
                selection,
                ..
            } => {
                walk!(w; cards, count);
                if let Some(CardSelectionRule::HandIfControl(kind)) = selection {
                    kind.words(w);
                }
            }
            Self::Dig {
                count, take, cards, ..
            } => walk!(w; count, take, cards),
            Self::PutInto { entering, .. } | Self::ReturnDestroyedCreatures { entering, .. } => {
                entering.words(w)
            }
            Self::MoveAll { cards, stat, .. } => walk!(w; cards, stat),
            Self::PutCountersAll { what, count, .. } | Self::UntapChosen { what, count, .. } => {
                walk!(w; what, count)
            }
            Self::Pay {
                cost, paid, unpaid, ..
            } => walk!(w; cost, paid, unpaid),
            Self::PlayerMay { effect, .. } => effect.words(w),
            Self::IfDone { first, then } => walk!(w; first, then),
            Self::If { test, then } => walk!(w; test, then),
            Self::DelayedTrigger { window, amount, .. } => walk!(w; window, amount),
            Self::CopyPermanent {
                what,
                count,
                except,
                gains,
                ..
            } => walk!(w; what, count, except, gains),
            Self::CopyMatching {
                affected, except, ..
            } => walk!(w; affected, except),
            Self::BecomeCopy { except, .. } | Self::BecomeCopyUntilYourTurn { except } => {
                except.words(w)
            }
            Self::CopySpell { count, except, .. } => walk!(w; count, except),
            Self::DigUntil { until, count, .. } => walk!(w; until, count),
            Self::PlayNow { from, spells, .. } => walk!(w; from, spells),
            Self::DoubleCountersAll { what, .. }
            | Self::ChooseTurnUp { what, .. }
            | Self::TransformMatching { what, .. }
            | Self::TransformAny(what)
            | Self::PutCountersPerCreature { what, .. }
            | Self::ChooseCounterRecipient { what, .. }
            | Self::ChooseCounterRecipients { what, .. }
            | Self::ChooseDamageRedirect { what, .. }
            | Self::ChooseCountersFromExile { what, .. }
            | Self::TapControlled { what, .. }
            | Self::TradeControlForTurn { what, .. } => what.words(w),
            Self::IfElse {
                test,
                then,
                otherwise,
            } => walk!(w; test, then, otherwise),
            Self::FlipUntilStop(options) | Self::ChooseOne { options, .. } => options.words(w),
            Self::PayForEachCounter { cost, unpaid, .. } => walk!(w; cost, unpaid),
            Self::DestroyMatching { what, .. } => what.words(w),
            Self::RemoveCounters { from, count, .. } => walk!(w; from, count),
            Self::SacrificeAll(a)
            | Self::OpponentsSacrificeOrDiscard(a)
            | Self::PutMilledPermanent(a)
            | Self::OpponentsLoseWithout(a) => a.words(w),
            Self::SacrificeChoice { cards, amount, .. } => walk!(w; cards, amount),
            Self::ChooseCoinCount {
                won: won_or_heads,
                lost: lost_or_tails,
                ..
            }
            | Self::FlipCoin {
                won_or_heads,
                lost_or_tails,
                ..
            } => walk!(w; won_or_heads, lost_or_tails),
            Self::RollDice(a) => a.words(w),
            Self::DiscoverForTokens { token, .. }
            | Self::CreateAuraToken { token, .. }
            | Self::CreateAttackersPerOpponent { token, .. }
            | Self::TokensForMoved { token, .. }
            | Self::PayToCopyHost { token, .. }
            | Self::LinkedOwnerTokens { token }
            | Self::ExileForPowerTokens { token }
            | Self::TokenWithDepartedCounters { token }
            | Self::TokenThenMill { token, .. }
            | Self::TokenForExileCost { token, .. }
            | Self::ExileTopForToken { token, .. }
            | Self::TokenFights { token }
            | Self::CreateGoadedTokens { token, .. }
            | Self::CreateBlockingToken { token }
            | Self::DistributeBenefits { token } => w.token(token),
            Self::CreateSizedToken {
                token,
                count,
                stats,
                ..
            } => {
                w.token(token);
                count.words(w);
                stats.words(w);
            }
            Self::Incubate { count, times, .. } => walk!(w; count, times),
            Self::MoveCounters { route, .. } => route.words(w),
            Self::ShareKeywords { listed, .. } => listed.words(w),
            Self::PersistentMana(a) => a.words(w),
            Self::GrantCreatedTokens {
                create, keywords, ..
            } => walk!(w; create, keywords),
            Self::TapForX { what, paid } => walk!(w; what, paid),
            Self::Parley(a) => a.words(w),
            Self::RepeatTokenMill { token, subtype } => {
                w.token(token);
                subtype.words(w);
            }
            Self::UnattachAndGrant(a) => a.words(w),
            Self::ChooseForKeywords { what, keywords } => walk!(w; what, keywords),
            Self::ChooseWeakerAttackerForKeywords(kw) => kw.words(w),
            Self::OpponentsChoose(a) => a.words(w),
            Self::RemoveForResult { then, .. } | Self::RemoveAllButForResult { then, .. } => {
                then.words(w)
            }
            Self::MarkCounterRecipients { each, .. } => each.words(w),
            Self::MeasureExcess { damage, .. } => damage.words(w),
            Self::RemoveChosenForResult { what, then, .. } => walk!(w; what, then),
            Self::UntapAndPhaseUntilSourceLeaves { affected, .. } => affected.words(w),
            Self::Backup { grants, .. } => grants.words(w),
            Self::CopySpellForEach { affected, .. } => affected.words(w),
            Self::ApplyWithSharedType(a) | Self::ApplyWithinTargetPower(a) => a.words(w),
            Self::BeholdUntapFound(kind) => kind.words(w),
            Self::BeholdForToken { kind, token } => {
                kind.words(w);
                w.token(token);
            }
            _ => {}
        }
    }
}
impl Words for OpponentChoices {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Public(a) = self {
            a.words(w);
        }
    }
}
impl Words for GroupReward {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::DrawAndToken(a) | Self::SharedToken(a) = self {
            w.token(a);
        }
    }
}
impl Words for ParleyReward {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Token { token, .. } = self {
            w.token(token);
        }
    }
}
fields!(PersistentMana: add, spend);
impl Words for CounterRoute {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Gather { from, .. } => from.words(w),
            Self::Distribute { to, .. } => to.words(w),
            _ => {}
        }
    }
}
fields!(DiceRoll: tally, modifier, rows, otherwise, then);
fields!(DieRow: effect);
impl Words for CounterSubject {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Each(a) = self {
            a.words(w);
        }
    }
}
impl Words for PlaySource {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Zone { cards, .. } => cards.words(w),
            Self::HandSharedTypeOrToken { token } => w.token(token),
            _ => {}
        }
    }
}
impl Words for DelayWindow {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::ReflexiveTokens { token, .. } = self {
            w.token(token);
        }
    }
}
impl Words for Take {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::Variable { number, .. } = self {
            number.words(w);
        }
    }
}
impl Words for OpponentAction {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::ShareTokens(a) = self {
            a.words(w);
        }
    }
}
impl Words for Amount {
    fn words(&mut self, w: &mut dyn Visitor) {
        match self {
            Self::Count(a) | Self::TotalPower(a) | Self::BattlefieldAndGraveyards(a) => a.words(w),
            Self::CardsIn { cards, .. } | Self::InGraveyards { cards, .. } => cards.words(w),
            Self::Calc(a, _)
            | Self::PerPlayer(a)
            | Self::AtCast(a)
            | Self::ForTargetedPlayer(a) => a.words(w),
            Self::IfAtLeast { test, .. } => test.words(w),
            Self::Greatest { of, .. }
            | Self::Among { of, .. }
            | Self::MostControlled { of, .. }
            | Self::CreaturesRelativeToTrigger { of, .. }
            | Self::FewestControlled { of, .. } => of.words(w),
            Self::Noted(a) => a.words(w),
            Self::EnteredThisTurn { what, .. } => what.words(w),
            Self::CountPair { filters, .. } | Self::ExtremeCountPair { filters, .. } => {
                filters.words(w)
            }
            Self::IfCastFrom { then, .. } => then.words(w),
            Self::CastThisTurn { spells, .. } => spells.words(w),
            Self::PaidSacrifice(a) => a.words(w),
            Self::TriggeringMatches { matches, .. } => matches.words(w),
            Self::PaidDiscard(a) => a.words(w),
            _ => {}
        }
    }
}
impl Words for DiscardTest {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::OfType(a) = self {
            a.words(w);
        }
    }
}
impl Words for SacrificeMeasure {
    fn words(&mut self, w: &mut dyn Visitor) {
        if let Self::OfType(a) = self {
            a.words(w);
        }
    }
}
