//! Instructions, checked in their enclosing mode with the values bound by earlier instructions.

mod amounts;
mod casting;
mod copies;
mod counters;
mod damage;
mod library;
mod moves;
mod permanents;
mod players;
mod prices;
mod references;
mod sequences;
mod stack;

use super::body::authored_parts;
use super::costs::{check_cost, check_waterbend};
use super::links::{
    chapter_exile, chapter_spell_cards, emblem_exile, exiled_distinct_lands,
    exiled_graveyard_group, exiled_graveyard_target, exiled_land_target, exiled_opponent_top,
    exiled_permanents, linked_graveyard_choice, mixed_exiles, opponents_exile_creatures,
    optional_graveyard_exile, player_graveyard_shuffle, random_graveyard_exile,
    temporary_attack_exile, temporary_player_exile,
};
use super::targets::{
    TargetRead, amounts_of_targets, entry_parts, first_sets_x, flashback_cards, object_condition,
    selector,
};
use card_model::{
    Amount, CardType, Cost, Effect, Mode, ObjRef, PlayerRef, TargetFilter, TargetRef, Who,
};

/// References and bindings for one instruction. Siblings share a
/// mode, but X and the result of an action have lexical scope.
#[derive(Clone, Copy)]
struct EffectCheck<'a> {
    e: &'a Effect,
    mode: &'a Mode,
    has_x: bool,
    bound: Option<card_model::Outcome>,
}

pub(super) fn check_effect(
    e: &Effect,
    mode: &Mode,
    has_x: bool,
    bound: Option<card_model::Outcome>,
    p: &mut dyn FnMut(String),
) {
    EffectCheck {
        e,
        mode,
        has_x,
        bound,
    }
    .check(p);
}

impl EffectCheck<'_> {
    fn check(&self, p: &mut dyn FnMut(String)) {
        let Self {
            e,
            mode,
            has_x,
            bound,
        } = *self;
        match e {
            Effect::Apply { effects, .. }
            | Effect::ApplyAll { effects, .. }
            | Effect::ApplyUntil { effects, .. }
            | Effect::ApplyAllUntil { effects, .. }
            | Effect::ApplyControlled { effects, .. }
            | Effect::Backup {
                grants: effects, ..
            }
            | Effect::PutInto {
                entering: effects, ..
            }
            | Effect::ReturnDestroyedCreatures {
                entering: effects, ..
            }
            | Effect::ReturnAllWithChanges {
                entering: effects, ..
            }
            | Effect::ApplyWithinTargetPower(effects)
            | Effect::ApplyWithSharedType(effects) => authored_parts(effects, None, p),
            Effect::GainTargetActivations
                if mode.effect != *e
                    || !mode.groups.is_empty()
                    || mode.targets != [TargetFilter::Creature] =>
            {
                p("gaining activated abilities requires a single creature target".into());
            }
            Effect::GainCastActivations if mode.effect != *e => {
                p("an activation snapshot must be a standalone instruction".into());
            }
            _ => {}
        }
        self.selectors(p);
        self.target_reads(p);

        // Keep one exhaustive match. An added instruction needs an
        // explicit decision about the checks on its operands.
        match e {
            Effect::Seq(v) => {
                // "…where X is …": a SetX defines X for the instructions after it.
                let mut has_x = has_x;
                for x in v {
                    check_effect(x, mode, has_x, bound, p);
                    has_x |= matches!(
                        x,
                        Effect::SetX(_)
                            | Effect::ChooseCommanderManaValue
                            | Effect::JoinForces
                            | Effect::MeasureExcess { .. }
                            | Effect::CounterStack { count: true, .. }
                    );
                }
            }
            Effect::MeasureExcess { damage, only } => self.measure_excess(damage, only, p),
            Effect::JoinForces => self.join_forces(p),
            Effect::ChooseCommanderManaValue => self.choose_commander_mana_value(p),
            Effect::SetX(a) | Effect::Discover(a) => self.amount(a, p),
            // D-1758. The grant and both choices were checked together.
            Effect::ReturnFromExileAndDraw(_) => {}
            Effect::TargetOwnerDiscovers => self.target_owner_discovers(p),
            Effect::ProliferateTimes(a) => self.proliferate_times(a, p),
            Effect::DiscoverForTokens { limit, .. } => {
                if *limit == 0
                    || !mode.targets.is_empty()
                    || !matches!(mode.effect, Effect::DiscoverForTokens { .. })
                {
                    p("a discover reward needs a positive bound and a standalone untargeted instruction".into());
                }
            }
            Effect::ChooseColorEvasion { toxic, .. } => {
                if !mode.groups.is_empty()
                    || !matches!(mode.targets.as_slice(), [TargetFilter::Permanent(s)] if matches!(s.as_slice(),[sel] if sel.types==[CardType::Creature]))
                    || *toxic == Some(0)
                {
                    p(
                    "color evasion needs one target creature and a positive toxic value if given"
                        .into(),
                );
                }
            }
            Effect::ReturnChosenTypes => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(mode.effect, Effect::ReturnChosenTypes)
                {
                    p(
                        "returning cards of the chosen types requires one untargeted instruction"
                            .into(),
                    );
                }
            }
            Effect::Choose(_) => {}
            Effect::May(inner) => check_effect(inner, mode, has_x, bound, p),
            Effect::TapForX { what, paid } => {
                if what.is_empty() || !mode.targets.is_empty() {
                    p("variable taps need a filter and no targets".into());
                }
                for s in what {
                    selector(s, p);
                }
                check_effect(paid, mode, true, bound, p);
            }
            Effect::SurveilForResult { count, then } => {
                if *count == 0 || bound.is_some() || !mode.targets.is_empty() {
                    p("a retained surveil result needs a positive count and its own untargeted continuation".into());
                }
                check_effect(then, mode, has_x, Some(card_model::Outcome::KeptOnTop), p);
            }
            Effect::RemoveAmongForResult { what, then, .. } => {
                self.remove_chosen_for_result(what, &None, then, p)
            }
            Effect::RemoveChosenForResult {
                what,
                exile_owner,
                then,
                ..
            } => self.remove_chosen_for_result(what, exile_owner, then, p),
            Effect::RemoveForResult {
                from, count, then, ..
            } => self.remove_for_result(from, *count, then, p),
            Effect::RemoveAllButForResult { keep, then, .. } => {
                self.remove_for_result(&card_model::ObjRef::This, Some(*keep), then, p)
            }
            Effect::IfDone { first, then } => {
                check_effect(first, mode, has_x, bound, p);
                check_effect(then, mode, has_x || first_sets_x(first), bound, p);
            }
            Effect::ReturnOneDealer(paid) => {
                if *e != mode.effect || !mode.targets.is_empty() || !mode.groups.is_empty() {
                    p(
                        "returning a combat damage source requires its own untargeted instruction"
                            .into(),
                    );
                }
                check_effect(paid, mode, has_x, bound, p);
            }
            Effect::PayTargetEnergy(paid) => {
                let reflexive = *e == mode.effect
                    && matches!(
                        paid.as_ref(),
                        Effect::DelayedTrigger {
                            objects: Some(ObjRef::Target(0)),
                            window: card_model::DelayWindow::Reflexive,
                            amount: None,
                            player: None,
                            one: true,
                            every_time: false,
                            ..
                        }
                    );
                let direct = matches!(&mode.effect, Effect::Seq(steps)
                    if matches!(steps.as_slice(), [gain, offer]
                        if offer == e && paid.control_after_energy(gain)));
                if !mode.groups.is_empty()
                    || !matches!(
                        mode.targets.as_slice(),
                        [TargetFilter::Permanent(_) | TargetFilter::Creature]
                    )
                    || !(reflexive || direct)
                {
                    p("a target-based energy offer requires one permanent and a linked trigger or control change".into());
                }
                check_effect(paid, mode, has_x, bound, p);
            }
            Effect::UnlessTapEntrant(unpaid) => self.unless_tap_entrant(unpaid, p),
            Effect::PlayerMay { who, effect } => self.player_may(who, effect, p),
            Effect::UntilCastLandMana { .. }
            | Effect::GrantCreatureGraveyardCasts(_)
            | Effect::GrantGraveyardPlays { .. } => {}
            Effect::GrantFlashback { target, .. } => {
                if let Some(i) = target
                    && !matches!(mode.targets.get(*i as usize),
                Some(TargetFilter::CardInGraveyard{cards,whose:card_model::Who::You}) if flashback_cards(cards,card_model::Who::Any))
                {
                    p("flashback needs a target instant or sorcery card in your graveyard".into());
                }
            }
            Effect::ChooseLinkedCreatureForX
            | Effect::ChooseLinkedCard
            | Effect::Hideaway(_)
            | Effect::ChooseMarkedExile(_)
            | Effect::ExileHandsFaceDown
            | Effect::ExileTopFaceDown
            | Effect::ExileTopForTargetDamage
            | Effect::ExileDamagedTop => {}
            Effect::PlotNoted => self.plot_noted(p),
            Effect::Imprint(inner) => self.imprint(inner, p),
            Effect::Note(inner) => self.note(inner, p),
            Effect::If { test, then } => {
                if let card_model::Condition::Compare { amount: a, .. }
                | card_model::Condition::LibraryAtMost(a)
                | card_model::Condition::TargetAtMost { count: a, .. } = test
                {
                    self.amount(a, p);
                }
                object_condition(test, e, mode, p);
                check_effect(then, mode, has_x, bound, p)
            }
            Effect::Clash {
                with,
                won,
                otherwise,
            } => {
                if !matches!(with, None | Some(PlayerRef::DefendingPlayer)) {
                    p("clash needs a chosen opponent or the defending player".into());
                }
                check_effect(won, mode, has_x, bound, p);
                check_effect(otherwise, mode, has_x, bound, p)
            }
            Effect::IfElse {
                test,
                then,
                otherwise,
            } => {
                if let card_model::Condition::Compare { amount: a, .. }
                | card_model::Condition::LibraryAtMost(a)
                | card_model::Condition::TargetAtMost { count: a, .. } = test
                {
                    self.amount(a, p);
                }
                object_condition(test, e, mode, p);
                check_effect(then, mode, has_x, bound, p);
                check_effect(otherwise, mode, has_x, bound, p)
            }
            // D-113, D-1859. A single repeatable price multiplied at resolution.
            Effect::PayForEachCounter { cost, unpaid, .. } => {
                if !cost.repeatable_per_counter() {
                    p(
                        "a per-counter cost requires mana, life or one creature or land sacrifice"
                            .into(),
                    );
                }
                check_effect(unpaid, mode, has_x, bound, p)
            }
            Effect::RollPlanarDie => {
                if !mode.targets.is_empty() {
                    p("rolling the planar die has no targets".into());
                }
            }
            Effect::RollDice(roll) => self.roll_dice(roll, p),
            Effect::ChooseCoinCount {
                min,
                max,
                won,
                lost,
            } => {
                if *min == 0 || min > max {
                    p("choose a positive number of coins from a nonempty range".into());
                }
                check_effect(won, mode, has_x, Some(card_model::Outcome::Wins), p);
                check_effect(lost, mode, has_x, Some(card_model::Outcome::Losses), p);
            }
            Effect::FlipUntilStop(rewards) => {
                if rewards.is_empty() {
                    p("stopping after a flip requires a reward".into());
                }
                for reward in rewards {
                    check_effect(reward, mode, has_x, bound, p);
                }
            }
            Effect::FlipCoin {
                who,
                count,
                no_call,
                won_or_heads,
                lost_or_tails,
            } => self.flip_coin(who, count, no_call, won_or_heads, lost_or_tails, p),
            Effect::ChangeDoor { room, allow_lock } => self.change_door(room, allow_lock, p),
            // D-113: one chooser; options of their own with no target (the compiler sees to it).
            Effect::ChooseOne { who, options } => self.choose_one(who, options, p),
            Effect::Pay {
                who,
                cost,
                paid,
                unpaid,
            } => self.pay(who, cost, paid, unpaid, p),
            Effect::Ninjutsu => {
                if !mode.targets.is_empty() || !matches!(mode.effect, Effect::Ninjutsu) {
                    p("ninjutsu is an untargeted activated ability".into());
                }
            }
            Effect::Embalm | Effect::EmbalmAtManaCost | Effect::Eternalize => {
                if !mode.targets.is_empty()
                    || !matches!(
                        mode.effect,
                        Effect::Embalm | Effect::EmbalmAtManaCost | Effect::Eternalize
                    )
                {
                    p("embalm and eternalize are untargeted graveyard abilities".into());
                }
            }
            Effect::Encore => {
                if !mode.targets.is_empty()
                    || !matches!(&mode.effect, Effect::Seq(steps)
                    if matches!(steps.as_slice(), [Effect::Note(inner), Effect::DelayedTrigger { objects:Some(ObjRef::Noted), .. }]
                        if matches!(inner.as_ref(),Effect::Encore)))
                {
                    p("encore needs untargeted copies and delayed sacrifice".into());
                }
            }
            Effect::Myriad => {
                if !mode.targets.is_empty()
                    || !matches!(&mode.effect, Effect::Seq(steps)
                    if matches!(steps.as_slice(), [Effect::Note(inner), Effect::DelayedTrigger { objects:Some(ObjRef::Noted), .. }]
                        if matches!(inner.as_ref(),Effect::Myriad)))
                {
                    p("myriad needs an untargeted attack trigger and delayed exile".into());
                }
            }
            Effect::RandomHandCard { who, private } => {
                if !matches!(who, PlayerRef::Target(_))
                    && (*private || !matches!(who, PlayerRef::You | PlayerRef::TriggeringPlayer))
                {
                    p("a random hand sample needs one player".into());
                }
                self.player(who, p);
            }
            Effect::LookAt { who, .. } => {
                if !matches!(who, PlayerRef::Target(_)) {
                    p("a private look needs one target player".into());
                }
                self.player(who, p);
            }
            Effect::SolveCase => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(mode.effect, Effect::SolveCase)
                {
                    p("solving a Case requires an untargeted end step trigger".into());
                }
            }
            Effect::Soulbond => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(mode.effect, Effect::Soulbond)
                {
                    p("soulbond is an untargeted entry trigger".into());
                }
            }
            Effect::Fabricate(n) => {
                if *n == 0
                    || !mode.targets.is_empty()
                    || !matches!(mode.effect, Effect::Fabricate(_))
                {
                    p("fabricate needs a positive amount and no targets".into());
                }
            }
            Effect::Exploit => {
                if !mode.targets.is_empty() || !matches!(mode.effect, Effect::Exploit) {
                    p("exploit is an untargeted entry trigger".into());
                }
            }
            Effect::Extort => {
                if !mode.targets.is_empty() || !matches!(mode.effect, Effect::Extort) {
                    p("extort is an untargeted trigger".into());
                }
            }
            Effect::SetClassLevel(n) => {
                if !mode.targets.is_empty()
                    || !matches!(mode.effect, Effect::SetClassLevel(_))
                    || !matches!(n, 2 | 3)
                {
                    p("a Class level is one untargeted instruction for level two or three".into());
                }
            }
            Effect::Adapt(0) => p("adapt requires a positive number".into()),
            Effect::Adapt(_) => {}
            Effect::AllowNextAdapt => {
                if mode.targets.as_slice() != [TargetFilter::Creature]
                    || !mode.groups.is_empty()
                    || mode.effect != Effect::AllowNextAdapt
                {
                    p("next adapt requires one target creature".into());
                }
            }
            Effect::Backup { count, grants } => self.backup(count, grants, p),
            Effect::Saddle => {
                if !mode.targets.is_empty() || mode.effect != Effect::Saddle {
                    p("saddle is one untargeted instruction".into());
                }
            }
            Effect::Station { .. } => {
                if !mode.targets.is_empty() || !matches!(mode.effect, Effect::Station { .. }) {
                    p("station is one untargeted instruction".into());
                }
            }
            Effect::DivideXEvenly => self.divide_x_evenly(p),
            Effect::Divide { first } => self.divide(first, p),
            Effect::ExileOpponentsTopPrivately | Effect::ExileLinkedPrivateTop => {
                if &mode.effect != e || !mode.targets.is_empty() || !mode.groups.is_empty() {
                    p("private linked exile must be the sole targetless instruction".into());
                }
            }
            Effect::OfferTargetExileForLands => {
                if mode.variable_targets()
                    != Some(card_model::VariableTargets::PerOpponent { required: false })
                    || !matches!(mode.targets.as_slice(),[f @ TargetFilter::Permanent(_)] if f.for_opponent())
                {
                    p("optional exile needs one optional opposing permanent per opponent".into());
                }
            }
            Effect::EachTarget(x) => self.each_target(x, p),
            Effect::Together(v) => self.together(v, p),
            Effect::OpponentsChoose(choices) => self.opponents_choose(choices, p),
            Effect::ReturnForEnergy { grant } => {
                if *grant == 0 || *mode != card_model::Mode::return_for_energy(*grant) {
                    p(
                    "return for energy requires one optional graveyard target and a positive grant"
                        .into(),
                );
                }
            }
            Effect::ExchangeForEnergy { grant } => self.exchange_for_energy(grant, p),
            Effect::ExchangeOrSacrifice | Effect::SacrificeTargetOrDamage { .. } => {
                self.exchange_or_sacrifice(p)
            }
            Effect::RandomMissingCounter(kinds) => self.random_missing_counter(kinds, p),
            Effect::PutChosenCounter { what, fixed, kinds } => {
                self.put_chosen_counter(what, fixed, kinds, p)
            }
            // The exact cast trigger and its target-free body are checked at the face level.
            Effect::GainControlOfCastTargets => {}
            Effect::Renown(n) => {
                if *n == 0 || !mode.targets.is_empty() || !matches!(mode.effect, Effect::Renown(_))
                {
                    p("renown requires a positive number and no targets".into());
                }
            }
            Effect::Monstrosity(n) => self.amount(n, p),
            Effect::AdjustTargetCounter(_) => {
                if !mode.groups.is_empty()
                    || !matches!(
                        mode.targets.as_slice(),
                        [TargetFilter::Permanent(_) | TargetFilter::Creature]
                    )
                {
                    p("adjusting a named counter requires one permanent".into());
                }
            }
            Effect::AdjustCounters { .. } => {
                if !mode.groups.is_empty()
                    || !matches!(
                        mode.targets.as_slice(),
                        [TargetFilter::Permanent(_) | TargetFilter::PermanentOrSuspended]
                    )
                {
                    p("adjusting a counter requires one permanent or suspended card".into());
                }
            }
            Effect::AddExistingCounter { .. } => self.add_existing_counter(p),
            Effect::ReturnThenShuffleNonlands => {
                if mode.effect != Effect::ReturnThenShuffleNonlands
                    || mode.targets != [TargetFilter::Opponent]
                    || !mode.groups.is_empty()
                {
                    p("the return and shuffle must target exactly one opponent".into());
                }
            }
            Effect::ShuffleTargetPlayersCards => self.shuffle_target_players_cards(p),
            Effect::SacrificeAndReturn => {
                if !matches!(
                    mode.groups.as_slice(),
                    [card_model::TargetGroup {
                        pair: Some(card_model::TargetRelation::ControllersGraveyard),
                        ..
                    }]
                ) {
                    p("simultaneous sacrifice and return needs a permanent and a card in its controller's graveyard".into());
                }
            }
            Effect::ReturnToBattlefield { what } => match what {
                // CR 400.7e-f (2026-11-06). The ability context above
                // validates these nontargeted references. Resolution checks
                // that the card is still in the graveyard.
                ObjRef::ThisCard | ObjRef::TriggeringCard | ObjRef::DepartedAura { .. } => {}
                ObjRef::Target(i)
                    if matches!(
                        mode.targets.get(*i as usize),
                        Some(
                            TargetFilter::CardInGraveyard { .. }
                                | TargetFilter::OtherGraveyardCreatureAtMostDyingPower { .. }
                                | TargetFilter::CreaturePowerAtMostX {
                                    your_graveyard: true
                                }
                                | TargetFilter::EventPlayersGraveyard { .. }
                        )
                    ) => {}
                other => p(format!(
                    "ReturnToBattlefield needs a card in a graveyard, got {other:?}"
                )),
            },
            Effect::DestroyRandomFromOpponents(s)
            | Effect::DestroyOnTails(s)
            | Effect::DestroyAll(s)
            | Effect::DestroyByCombatHistory(s)
            | Effect::RegenerateAll(s)
            | Effect::GoadAll(s)
            | Effect::PhaseOutAll(s) => selector(s, p),
            Effect::UntapAndPhaseUntilSourceLeaves { affected, .. } => selector(affected, p),
            Effect::DestroyMatching {
                what,
                attached_to_target,
            } => self.destroy_matching(what, attached_to_target, p),
            Effect::AssignFoundLand => self.assign_found_land(p),
            Effect::DivideSearch { limit, choose, .. } => {
                if *choose == 0
                    || *limit <= *choose
                    || mode.targets != [TargetFilter::Opponent]
                    || !mode.groups.is_empty()
                {
                    p("a divided search needs two destinations and one target opponent".into());
                }
            }
            Effect::OpponentsDivideCreatures => {
                if !mode.targets.is_empty() || !mode.groups.is_empty() || &mode.effect != e {
                    p("dividing opponents' creatures requires an untargeted instruction".into());
                }
            }
            Effect::SacrificePile => {
                if mode.targets != [TargetFilter::Player]
                    || !mode.groups.is_empty()
                    || &mode.effect != e
                {
                    p("dividing permanents to sacrifice requires one target player".into());
                }
            }
            Effect::ExilePiles { first, second } => {
                if *first == 0
                    || *second == 0
                    || !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                {
                    p("two face-down exile piles need positive sizes and no targets".into());
                }
            }
            Effect::PrivatePiles { count, separator } => self.private_piles(count, separator, p),
            Effect::DivideRevealed { count, .. } => {
                if !matches!(
                    count,
                    card_model::Amount::Fixed(1..) | card_model::Amount::Domain
                ) {
                    p("public piles need a positive fixed reveal count or domain".into());
                }
            }
            Effect::RevealPiles(n) => {
                if *n == 0 {
                    p("pile split requires a positive number of cards".into());
                }
            }
            Effect::DivideThree(_)
            | Effect::GoadSuspected
            | Effect::GainGoadedOrSuspected
            | Effect::EachMayPutLand => {}
            Effect::RequireBlock {
                blocker, attacker, ..
            } => self.require_block(blocker, attacker, p),
            Effect::RemoveFromCombat { what }
            | Effect::Regenerate { what }
            | Effect::Goad { what }
            | Effect::Suspect { what, .. }
            | Effect::PhaseUntilSourceLeaves { what, .. }
            | Effect::PhaseOut { what } => self.obj(what, p),
            // CR 701.19c: about the destruction of one instruction.
            Effect::CantBeRegenerated(inner) => self.cant_be_regenerated(inner, p),
            Effect::TriggeringPlayerPutsCounters { count, .. } => {
                if *count == 0 {
                    p("a counter placement needs a positive count".into());
                }
            }
            Effect::NextFlash { spell_type } => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || matches!(spell_type, Some(CardType::Land))
                {
                    p("a next-spell timing permission needs an untargeted spell type".into());
                }
            }
            Effect::GiveTargetPermanent => self.give_target_permanent(p),
            Effect::GainTargetPlayersCreatures(target) | Effect::GiveControlToTarget(target) => {
                self.player(&PlayerRef::Target(*target), p)
            }
            Effect::DragonCountersByColor => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(mode.effect, Effect::DragonCountersByColor)
                {
                    p(
                    "putting counters on Dragons by color needs a single untargeted instruction"
                        .into(),
                );
                }
            }
            Effect::TakeFromNeighbor => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(mode.effect, Effect::TakeFromNeighbor)
                {
                    p("choosing a direction needs a single untargeted instruction".into());
                }
            }
            Effect::ChooseOpponent(card_model::OpponentAction::GainControlOfTarget) => {
                if !mode.groups.is_empty()
                    || !matches!(mode.targets.as_slice(),[TargetFilter::Permanent(filters)]
                        if !filters.is_empty() && filters.iter().all(|f|f.controller==Who::You))
                {
                    p(
                        "a chosen player can receive only one targeted permanent you control"
                            .into(),
                    );
                }
            }
            Effect::ChooseOpponent(card_model::OpponentAction::ShuffleNotedExile) => {
                if *mode != Mode::search_distinct_then_cast() {
                    p("an opponent may shuffle back only one card from a distinct exile search before casting the others".into());
                }
            }
            Effect::ChooseOpponent(card_model::OpponentAction::ShareDraw(0)) => {
                p("a shared draw requires a positive card count".into());
            }
            Effect::ChooseOpponent(card_model::OpponentAction::ShareCreatureLife(0)) => {
                p("shared life gain requires a positive amount per creature".into());
            }
            Effect::ChooseOpponent(card_model::OpponentAction::ShareTokens(make)) => {
                self.share_tokens(make, p)
            }
            Effect::ExtraLoyaltyUses(n) => {
                if *n == 0 || bound != Some(card_model::Outcome::Roll) || !mode.targets.is_empty() {
                    p("extra uses require a positive grant in an untargeted die result".into());
                }
            }
            Effect::PutBelowByRoll(what) => {
                if bound != Some(card_model::Outcome::Roll)
                    || *what != ObjRef::Target(0)
                    || !matches!(mode.targets.as_slice(), [TargetFilter::Permanent(_)])
                    || !mode.groups.is_empty()
                    || !matches!(&mode.effect,Effect::RollDice(roll) if roll.then.as_deref()==Some(e))
                {
                    p(
                    "rolled library depth requires one permanent target followed by a die result"
                        .into(),
                );
                }
            }
            Effect::DamageChosenCreatureOrPlayer(_) => {
                if bound != Some(card_model::Outcome::Roll) || !mode.targets.is_empty() {
                    p(
                        "a creature or player damage choice requires an untargeted die result"
                            .into(),
                    );
                }
            }
            Effect::DamageRandomOpponentOrWalker(amount) => {
                if !matches!(
                    amount,
                    card_model::Amount::Fixed(_) | card_model::Amount::TriggeringSpellManaValue
                ) {
                    p("a random opponent's damage requires a fixed amount or the triggering spell's mana value".into());
                }
            }
            Effect::ChooseOpponent(_)
            | Effect::GiveControlToTriggeringPlayer
            | Effect::LendToTriggeringPlayer
            | Effect::GiveControlToNeighbor { .. }
            | Effect::LendEquippedCreature => {}
            Effect::Unattach { what } => {
                if !matches!(what, ObjRef::This | ObjRef::Host) {
                    p("unattach needs this permanent or its host".into());
                }
                self.obj(what, p);
            }
            Effect::UnattachAndGrant(_) => {
                if !mode.targets.is_empty() || !mode.groups.is_empty() {
                    p("unattaching a chosen Equipment does not target".into());
                }
            }
            Effect::ReturnDestroyedTargets => self.return_destroyed_targets(p),
            Effect::ReturnAllWithChanges {
                entering, counters, ..
            } => {
                if entering.is_empty() || matches!(counters, Some((_, 0))) {
                    p("returning creatures with changes needs entry characteristics and positive counter counts".into());
                }
                entry_parts(entering, p);
            }
            Effect::ReturnDestroyedCreatures {
                choose_one,
                entering,
            } => self.return_destroyed_creatures(choose_one, entering, p),
            Effect::PutMilledPermanent(cards)
            | Effect::PutMilledPermanents { cards, .. }
            | Effect::PutAnyMilledTapped(cards) => self.put_milled_permanent(cards, p),
            Effect::RecoverAnyMilled(cards) => self.recover_any_milled(cards, p),
            Effect::RecoverAllMilled(cards) => self.recover_all_milled(cards, p),
            Effect::RecoverMilled { cards, must, up_to } => {
                if up_to.is_some_and(|n| n < 2 || *must) {
                    p("a group from a mill requires an optional upper bound".into());
                }
                for s in cards {
                    selector(s, p);
                }
            }
            // D-1690. ResolveFrame::targeted_players also handles a
            // single opponent alongside separate non-player targets.
            Effect::TargetedSacrificeStrongest if mode.groups.is_empty() => {
                if !matches!(mode.targets.split_first(),Some((TargetFilter::Opponent,others)) if !others.iter().any(TargetFilter::allows_players))
                {
                    p("sacrificing a strongest creature needs one targeted opponent".into());
                }
            }
            Effect::TargetedSacrificeStrongest | Effect::DrawThenCountOnSource(_) => {
                if mode.targets != [TargetFilter::Opponent]
                    || mode.variable_targets() != Some(card_model::VariableTargets::AnyNumber)
                {
                    p("the instruction requires one group of any number of opponents".into());
                }
            }
            // D-1664. Exactly one permanent per player gives the second
            // instruction an unambiguous value, even for a merged permanent.
            Effect::DamageByExiledPower => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(&mode.effect,Effect::Seq(steps) if matches!(steps.as_slice(),
                    [Effect::Note(moved),Effect::If { then,.. }]
                    if matches!(moved.as_ref(),Effect::OpponentsExileStrongest) && matches!(then.as_ref(),Effect::DamageByExiledPower)))
                {
                    p(
                        "exiled power needs one preceding strongest-creature exile per opponent"
                            .into(),
                    );
                }
            }
            Effect::ReturnOpponentsGreatestManaCreatures
            | Effect::OpponentsExileStrongest
            | Effect::ChooseCreatureAndModifyOthers { .. }
            | Effect::OpponentsSacrificeStrongest
            | Effect::MatchDefenderHandOrPutCreature
            | Effect::DefendingPlayerSacrificesWeakest
            | Effect::OpponentsWhoLostLifeSacrificeStrongest
            | Effect::DrawForEachDrawingOpponent
            | Effect::DrawWithDamageControllers(_)
            | Effect::RevealDrawForAttacker
            | Effect::RevealDrawRemoveCounters(_)
            | Effect::DistributeDepartedCounters(_)
            | Effect::DrawForCardsDrawn
            | Effect::RecoverRandomGraveyard
            | Effect::OpponentsExileHandOrPermanent
            | Effect::DiscardOrSacrificeWithDefender
            | Effect::AttachAllControlledEquipment
            | Effect::ReassignAttachments
            | Effect::AttachToControlledCreature
            | Effect::AttachToAnotherOpponent
            | Effect::RevealHandOrTop
            | Effect::Recruit
            | Effect::ExileExceptConvokerTypes { .. }
            | Effect::ConniveConvokers => {}
            Effect::TakeInitiative {
                who: PlayerRef::You,
            } => {}
            Effect::ReturnThisCardFaceDown => {
                if !matches!(&mode.effect, Effect::May(choice) if choice.return_face_choice()) {
                    p("returning this card face down needs both face choices".into());
                }
            }
            Effect::ReturnFaceDownForest { what } => {
                if *what != ObjRef::TriggeringCard
                    || !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                {
                    p(
                        "returning a face-down Forest requires the departing creature's own card"
                            .into(),
                    );
                }
            }
            Effect::GainTargetActivations
            | Effect::GainCastActivations
            | Effect::SacrificeUnlessEnergy
            | Effect::Venture
            | Effect::ChangeDayNight(_) => {}
            Effect::DungeonAction(_) => p("only a dungeon can supply a room instruction".into()),
            Effect::VentureUndercity | Effect::TakeInitiative { .. } => {
                p("expected the controller to take the initiative".into())
            }
            Effect::RingTempts => {}
            Effect::CastExiledNonlands | Effect::CastOpponentsExiledNonlands
                if !mode.targets.is_empty()
                    || !matches!(
                        mode.effect,
                        Effect::CastExiledNonlands | Effect::CastOpponentsExiledNonlands
                    ) =>
            {
                p("the nonland cast pool needs a standalone untargeted instruction".into());
            }
            Effect::CastDefeated => {
                if !matches!(&mode.effect, Effect::Seq(v)
                if matches!(v.as_slice(), [Effect::Note(e), Effect::CastDefeated]
                    if matches!(**e, Effect::Exile { what: ObjRef::This })))
                    || !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                {
                    p("a transformed cast follows exiling this Siege".into());
                }
            }
            // D-2348. Checked against the enclosing trigger by validate_face.
            Effect::AttackRandomNewOpponent => {}
            Effect::VillainousChoice(choice) => match choice {
                card_model::VillainousChoice::DrawOrDiscardAfterLoss { at_least } => {
                    if *at_least == 0 || !mode.targets.is_empty() || !mode.groups.is_empty() {
                        p("draw or discard requires a positive life loss and no targets".into());
                    }
                }
                card_model::VillainousChoice::DiscardOrCast { count } => {
                    if *count == 0
                        || mode.targets != [TargetFilter::Opponent]
                        || !mode.groups.is_empty()
                    {
                        p("discard or cast requires one opponent and a positive count".into());
                    }
                }
            },
            Effect::VillainousExile { count } => {
                if *count == 0
                    || !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(mode.effect, Effect::VillainousExile { .. })
                {
                    p(
                        "expected a standalone untargeted villainous choice with positive count"
                            .into(),
                    );
                }
            }
            Effect::CastExiledNonlands | Effect::CastOpponentsExiledNonlands => {}
            Effect::CastOtherExiled(count) => self.cast_other_exiled(count, p),
            Effect::MillEach(0) => p("the mill quantity must be positive".into()),
            Effect::MillEach(_) => {}
            Effect::OfferLandSearch
                if !mode.targets.is_empty() || !matches!(mode.effect, Effect::OfferLandSearch) =>
            {
                p("a search offer needs a standalone untargeted instruction".into());
            }
            Effect::OfferLandSearch => {}
            Effect::OfferTokens { count, draw, .. } => {
                if !mode.targets.is_empty()
                    || !(matches!(count, Amount::Fixed(1)) || !*draw && matches!(count, Amount::X))
                {
                    p("token offers require an untargeted single reward or X tokens".into());
                }
            }
            Effect::SearchWhileBehind(_) => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(mode.effect, Effect::SearchWhileBehind(_))
                {
                    p("repeated subtype search must be one untargeted instruction".into());
                }
            }
            Effect::ExileThenRevealNamed(n)
                if *n == 0
                    || !mode.targets.is_empty()
                    || !matches!(mode.effect, Effect::ExileThenRevealNamed(_)) =>
            {
                p("a named reveal requires a positive initial exile count and no targets".into());
            }
            Effect::ExileThenRevealNamed(_) => {}
            Effect::SearchGraveyardName => self.search_graveyard_name(p),
            Effect::SearchNamedCards(n) | Effect::SearchNamedAndDraw(n) => self.named_search(n, p),
            Effect::PlayerLasting { who, .. } => {
                self.player(who, p);
                if !matches!(
                    who,
                    PlayerRef::Target(_)
                        | PlayerRef::ControllerOf(_)
                        | PlayerRef::TriggeringPlayer
                        | PlayerRef::TriggeringController
                ) {
                    p("a personal restriction needs one player".into());
                }
            }
            Effect::ExileThroughType(_) => {
                if mode.targets != [TargetFilter::Opponent]
                    || !mode.groups.is_empty()
                    || !matches!(&mode.effect,Effect::Note(first) if first.as_ref() == e)
                {
                    p("exiling through a card type needs a single noted instruction targeting an opponent".into());
                }
            }
            Effect::OpponentsExileToManaValue(minimum) => {
                self.opponents_exile_to_mana_value(minimum, p)
            }
            Effect::ExileToPermanents => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(&mode.effect, Effect::Seq(steps)
                if matches!(steps.as_slice(),[Effect::SetX(Amount::TimesMutated),Effect::ExileToPermanents]))
                {
                    p("a permanent exile count requires an untargeted mutation count".into());
                }
            }
            Effect::ExileToManaValue(minimum) => self.exile_to_mana_value(minimum, p),
            Effect::ExileToHandDamage { repeat_at } => {
                if *repeat_at == 0
                    || !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || &mode.effect != e
                {
                    p(
                        "repeated exile needs a positive threshold and a separate untargeted mode"
                            .into(),
                    );
                }
            }
            Effect::ExileUntilDuplicate
            | Effect::ForbidDamagedLifeGain { .. }
            | Effect::RestrictDamagedPlayer { .. }
            | Effect::ScaleDamageToRecipient { .. }
            | Effect::OwnerCastNoted { .. }
            | Effect::RestrictReturnedName { .. } => {}
            Effect::IncreaseSpeed => p("a speed trigger belongs to a player".into()),
            Effect::RepeatLook { count, life } => self.repeat_look(count, life, p),
            Effect::MeldAttacking(pair) => {
                if pair.primary.trim().is_empty()
                    || pair.partner.trim().is_empty()
                    || pair.result.trim().is_empty()
                    || pair.primary == pair.partner
                    || pair.primary == pair.result
                    || pair.partner == pair.result
                {
                    p("invalid attacking meld names".into());
                }
            }
            Effect::Meld {
                primary,
                partner,
                result,
                kind,
            } => self.meld(primary, partner, result, kind, p),
            Effect::RepeatMillForColor { .. } => {
                if !matches!(
                    mode.targets.as_slice(),
                    [TargetFilter::Player | TargetFilter::Opponent]
                ) || !mode.groups.is_empty()
                    || !matches!(mode.effect, Effect::RepeatMillForColor { .. })
                {
                    p("a repeating color mill needs a single player target and a standalone instruction".into());
                }
            }
            Effect::RepeatTokenMill { token, .. } => {
                if token.is_empty()
                    || !mode.targets.is_empty()
                    || !matches!(mode.effect, Effect::RepeatTokenMill { .. })
                {
                    p("repeated token creation and mill requires a token and a standalone untargeted instruction".into());
                }
            }
            Effect::RepeatLandDraw { draws, .. } => {
                if *draws == 0
                    || !mode.targets.is_empty()
                    || !matches!(mode.effect, Effect::RepeatLandDraw { .. })
                {
                    p(
                    "repeated land placement needs one untargeted instruction and a positive draw"
                        .into(),
                );
                }
            }
            Effect::ExileExceptChosenColors => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(mode.effect, Effect::ExileExceptChosenColors)
                {
                    p("a color-based exile requires one untargeted instruction".into());
                }
            }
            Effect::ExchangeArtifact => self.exchange_artifact(p),
            Effect::RepeatDoublePower => {
                if !has_x
                    || mode.targets != [TargetFilter::Creature]
                    || !mode.groups.is_empty()
                    || mode.effect != Effect::RepeatDoublePower
                {
                    p("repeated doubling needs an X cost and one creature target".into());
                }
            }
            Effect::RepeatExileReturn => {
                if !has_x || !mode.targets.is_empty() || mode.effect != Effect::RepeatExileReturn {
                    p(
                        "a repeated exile and return needs a standalone untargeted X instruction"
                            .into(),
                    );
                }
            }
            Effect::RepeatExileCast { .. } => {
                if !mode.targets.is_empty()
                    || !matches!(mode.effect, Effect::RepeatExileCast { .. })
                {
                    p(
                        "repeated exile and casting needs a standalone untargeted instruction"
                            .into(),
                    );
                }
            }
            Effect::RepeatRevealLoss => {
                if !mode.targets.is_empty() || !matches!(mode.effect, Effect::RepeatRevealLoss) {
                    p(
                    "repeated reveal and life loss requires a standalone untargeted instruction"
                        .into(),
                );
                }
            }
            Effect::AddLoreToCopies { max } => self.add_lore_to_copies(max, p),
            Effect::TapThenPayEnergyToStun => {
                if e != &mode.effect
                    || !mode.groups.is_empty()
                    || !matches!(mode.targets.as_slice(), [TargetFilter::Player])
                {
                    p(
                        "tapping then paying energy for stun counters requires one player target"
                            .into(),
                    );
                }
            }
            Effect::SpendEnergy(action) => {
                if mode.targets.as_slice() != action.target().as_slice() || !mode.groups.is_empty()
                {
                    p("the energy payment needs its matching targets".into());
                }
            }
            Effect::OfferTopForDamage | Effect::OpponentsPayLifeToExileTop => {
                if !mode.targets.is_empty() || !mode.groups.is_empty() || e != &mode.effect {
                    p("offers for a revealed top card need a separate untargeted mode".into());
                }
            }
            Effect::LifeRoundsForTokens { token } => {
                if token.is_empty()
                    || !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || e != &mode.effect
                {
                    p("life payments in turn order need an untargeted token instruction".into());
                }
            }
            Effect::PayEnergyForToken { .. }
            | Effect::PayToLook
            | Effect::PayForLifeGainDraw
            | Effect::PayLifeForDraw => {}
            Effect::PayManaForDraw(mana) => {
                use card_model::ManaSymbol;
                if !matches!(mana.symbols.as_slice(), [ManaSymbol::X, rest @ ..]
                    if !rest.is_empty() && rest.iter().all(|s| matches!(s,
                    ManaSymbol::Colored(_) | ManaSymbol::Colorless)))
                {
                    p("draw payment needs one X and fixed colored or colorless symbols".into());
                }
            }
            Effect::PayForDrawn { count, life } => {
                if *count == 0 || *life == 0 || *life > i32::MAX as u32 {
                    p("expected positive card count and payable life amount".into());
                }
            }
            Effect::DamagePlayerAndPermanents { amount, .. } => {
                if *amount == 0
                    || !matches!(
                        mode.targets.as_slice(),
                        [TargetFilter::Player | TargetFilter::Opponent]
                    )
                    || !mode.groups.is_empty()
                {
                    p("damage to a player and their permanents needs positive damage and one player target".into());
                }
            }
            Effect::DamageByEach {
                sources,
                recipient,
                fixed,
            } => self.damage_by_each(sources, recipient, fixed, p),
            Effect::EachCreatureDamagesController(n) => {
                if *n == 0 {
                    p("expected positive damage from each creature".into());
                }
            }
            Effect::DestroyCreaturesByStat(test) => {
                if test.count != Amount::X {
                    p("a creature destruction comparison needs announced X".into());
                }
                self.amount(&test.count, p);
            }
            Effect::DestroyWeaker => self.destroy_weaker(p),
            Effect::DestroyStronger { than } => {
                if !matches!(
                    mode.targets.get(usize::from(*than)),
                    Some(TargetFilter::Creature)
                ) || !mode.groups.is_empty()
                {
                    p("a comparison for destruction needs one creature target".into());
                }
            }
            Effect::AirbendOtherCreatures { except } => {
                if !matches!(
                    mode.targets.get(usize::from(*except)),
                    Some(TargetFilter::Creature)
                ) {
                    p("an exception to airbending all creatures must target a creature".into());
                }
            }
            Effect::AmassedPowerDamage(each) => {
                selector(each, p);
                if each.types != [card_model::CardType::Creature]
                    || !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(&mode.effect,Effect::Seq(steps) if matches!(steps.as_slice(),[Effect::Note(first),last]
                        if last==e && matches!(first.as_ref(),Effect::Amass{..})))
                {
                    p("an amassed damage source requires the preceding amass and a group of creatures".into());
                }
            }
            Effect::CreatureDamagesOthers { source, .. } => {
                let returned = *source == 0
                    && mode.groups.is_empty()
                    && matches!(&mode.effect, Effect::Seq(steps) if matches!(steps.as_slice(), [Effect::Note(first),second]
                        if second==e && super::links::returned_creature_target(&mode.targets,first)));
                if !returned
                    && !mode
                        .targets
                        .get(*source as usize)
                        .is_some_and(TargetFilter::requires_creature)
                {
                    p("damage source must be a creature target".into());
                }
            }
            Effect::DamageEach { each, amount: a } => {
                selector(each, p);
                self.amount(a, p);
            }
            // CR 701.11. Directly exiling a spell does not counter it.
            Effect::ExileByReveal(comparison) => self.exile_by_reveal(comparison, p),
            Effect::ExileUntilTargetLeaves => self.exile_until_target_leaves(p),
            Effect::ExileUntilOpponentMonarch => self.exile_until_opponent_monarch(p),
            Effect::ExileThenCopies => {
                if !mode.groups.is_empty()
                    || !matches!(
                        mode.targets.as_slice(),
                        [TargetFilter::Permanent(_) | TargetFilter::Creature]
                    )
                {
                    p("copies following exile need one permanent target".into());
                }
            }
            Effect::Airbend { what } | Effect::Exile { what } if self.moves_spell(what) => {}
            Effect::Airbend { what }
            | Effect::Exile { what }
            | Effect::ExileUntilSourceLeaves { what } => self.obj(what, p),
            Effect::GoadCreatures(who)
            | Effect::PhaseOutCreatures(who)
            | Effect::ExileGraveyard { who } => self.player(who, p),
            Effect::ExileTopAndRandom => {
                if mode.targets != [TargetFilter::Opponent] || !mode.groups.is_empty() {
                    p("exiling from three zones needs a single opponent target".into());
                }
            }
            Effect::ExileCreatureAndGraveyard { who } => self.exile_creature_and_graveyard(who, p),
            Effect::PutOneExiledLand => self.put_one_exiled_land(p),
            Effect::ChooseExiledForPlay => self.choose_exiled_for_play(p),
            Effect::ReturnAurasOnCreatures => {
                if !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(mode.effect, Effect::ReturnAurasOnCreatures)
                {
                    p(
                        "returning Auras onto creatures needs a standalone untargeted instruction"
                            .into(),
                    );
                }
            }
            Effect::ReturnTargetWithCounterIf { as_type, .. } => {
                let types = card_model::KeepByType::PERMANENT_TYPES;
                let valid = matches!(mode.targets.as_slice(),[TargetFilter::CardInGraveyard{cards,whose:Who::You}]
                    if !cards.types.is_empty() && cards.types.iter().all(|t|types.contains(t))
                    && *cards==(card_model::Selector{types:cards.types.clone(),mana_value_max:cards.mana_value_max,..Default::default()}));
                if !valid
                    || !types.contains(as_type)
                    || !mode.groups.is_empty()
                    || !matches!(mode.effect, Effect::ReturnTargetWithCounterIf { .. })
                {
                    p(
                        "an entry type check needs one permanent card target in your graveyard"
                            .into(),
                    );
                }
            }
            Effect::ReturnAnimated { at_x, .. } => {
                if !has_x
                    || *at_x == 0
                    || !matches!(mode.effect, Effect::ReturnAnimated { .. })
                    || mode.variable_targets() != Some(card_model::VariableTargets::UpToX)
                    || !matches!(mode.targets.as_slice(),
                    [f @ TargetFilter::CardInGraveyard { whose: Who::You, .. }] if f.mana_ceiling_x())
                {
                    p("animated return needs up to X cards of mana value X or less from your graveyard".into());
                }
            }
            Effect::PutExiledPermanents(kind) => self.put_exiled_permanents(kind, p),
            Effect::PutExiledLands { owner } => self.put_exiled_lands(owner, p),
            Effect::Mill { who, amount: a } | Effect::ExileTop { who, count: a } => {
                self.player(who, p);
                self.amount(a, p);
            }
            Effect::ApplyControlled {
                target,
                affected,
                effects,
                ..
            } => self.apply_controlled(target, affected, effects, p),
            Effect::ApplyWithinTargetPower(effects) => self.apply_within_target_power(effects, p),
            Effect::ApplyWithSharedType(effects) => {
                use card_model::ContinuousEffect::*;
                if effects.is_empty()
                    || !effects
                        .iter()
                        .all(|e| matches!(e, ModifyPT(..) | AddKeywords(_) | GrantAbilities(_)))
                {
                    p(
                        "expected a temporary change to the source and creatures sharing a type"
                            .into(),
                    );
                }
            }
            Effect::ApplyAllUntil {
                affected, effects, ..
            }
            | Effect::ApplyAll {
                affected, effects, ..
            } => {
                selector(affected, p);
                if effects.is_empty() {
                    p("ApplyAll needs at least one effect".into());
                }
            }
            Effect::Fight { first, second } | Effect::ExchangeControl { first, second } => {
                self.fight_or_exchange(first, second, p)
            }
            Effect::DealDamage { to, amount: a, by } => self.deal_damage(to, a, by, p),
            Effect::TapTargetsByControl { .. } => self.tap_targets_by_control(p),
            Effect::TurnFaceDown { what, how } => self.turn_face_down(what, how, p),
            Effect::FaceDownLibraryEntry { count, how } => {
                if *how != card_model::FaceDown::Cyberman || *count == 0 {
                    p("face-down library entry requires a positive count and a supported creature face".into());
                }
            }
            Effect::Tap { what }
            | Effect::Prepare { what, .. }
            | Effect::Untap { what }
            | Effect::TapOrUntap { what }
            | Effect::TurnFaceUp { what, .. }
            | Effect::Transform { what } => self.obj(what, p),
            Effect::ChooseCountersFromExile { what, .. } => {
                self.choose_counters_from_exile(what, p)
            }
            Effect::ChooseForCombat { what, .. } => {
                selector(what, p);
                if *what
                    != (card_model::Selector {
                        types: vec![CardType::Creature],
                        controller: what.controller,
                        ..Default::default()
                    })
                {
                    p("a choice for a combat requirement needs a group of creatures".into());
                }
            }
            Effect::ChooseDamageRedirect { what, .. } => self.choose_damage_redirect(what, p),
            Effect::ChooseWeakerAttackerForKeywords(keywords) => {
                self.single_attacker(p);
                if keywords.is_empty() {
                    p("the chosen attacker must gain a keyword".into());
                }
            }
            Effect::ChooseForKeywords { what, keywords } => {
                selector(what, p);
                if keywords.is_empty() {
                    p("the chosen permanent must gain a keyword".into());
                }
            }
            Effect::ChooseCounterRecipients {
                what, count, limit, ..
            } => {
                selector(what, p);
                if *limit < 2 || *count == 0 {
                    p("multiple counter recipients require a positive amount and a maximum of at least two".into());
                }
            }
            Effect::ChooseCounterRecipient { what, count, .. } => {
                selector(what, p);
                if *count == 0 {
                    p("choosing a counter recipient requires a positive count".into());
                }
            }
            Effect::TradeControlForTurn {
                player: i, what, ..
            } => {
                selector(what, p);
                if mode.targets.get(*i as usize) != Some(&TargetFilter::Opponent)
                    || what.controller != Who::Any
                {
                    p("trading control requires an opponent and an independent filter".into());
                }
            }
            Effect::TapControlled {
                player: i, what, ..
            } => self.tap_controlled(i, what, p),
            Effect::TapTriggeringPlayersGroup(s) => {
                selector(s, p);
                if s.controller != Who::Any || !s.simple_branch() {
                    p("a group tapped by event requires an independent permanent filter".into());
                }
            }
            Effect::TapAll(s)
            | Effect::OwnersChooseLibraryEnds(s)
            | Effect::UntapAll(s)
            | Effect::ChooseTurnUp { what: s, .. }
            | Effect::UntapDeclared(s)
            | Effect::UntapIncludingSource(s)
            | Effect::TransformMatching { what: s, .. }
            | Effect::TransformAny(s)
            | Effect::ExploreAll(s) => selector(s, p),
            Effect::Proliferate
            | Effect::CreateGoadedTokens { .. }
            | Effect::DrawIfMaintainedLife
            | Effect::TimeTravel
            | Effect::ShuffleOwnedPermanents
            | Effect::NameSticker(_)
            | Effect::ProliferateThenPhase
            | Effect::Harness
            | Effect::BargainSearch { .. }
            | Effect::NextCascade { .. }
            | Effect::NextCascadeAndMayPlaneswalk { .. }
            | Effect::NextTapPayment { .. }
            | Effect::ProtectNextSpell { .. } => {}
            Effect::NamedCombatLifeLoss { amount: a, .. } => self.amount(a, p),
            Effect::SearchExileRest { count } => {
                if *count == 0
                    || !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(&mode.effect,Effect::Seq(parts) if matches!(parts.as_slice(),
                    [search,Effect::LoseLife{who:PlayerRef::You,amount:Amount::Calc(base,card_model::Calc::HalfUp)}]
                    if search==e && **base==Amount::LifeOf(PlayerRef::You)))
                {
                    p("the combined search must keep a positive number of cards and precede the life loss".into());
                }
            }
            Effect::ExileCorruptedTops => {
                if &mode.effect != e || !mode.groups.is_empty() || !mode.targets.is_empty() {
                    p("exiling from opponents with three poison counters is an independent untargeted effect".into());
                }
            }
            Effect::ExileBottom { who, permission } => self.exile_bottom(who, permission, p),
            Effect::PrivateDig {
                library,
                count,
                choose_one,
                choose_multiple,
                source_controller,
                rest_to_graveyard,
                ordered_bottom,
                permission,
            } => self.private_dig(
                library::PrivateDig {
                    library,
                    count,
                    choose_one,
                    choose_multiple,
                    source_controller,
                    rest_to_graveyard,
                    ordered_bottom,
                    permission,
                },
                p,
            ),
            Effect::SearchExilePlay { library } => {
                if &mode.effect != e
                    || !matches!(
                        (library, mode.targets.as_slice()),
                        (PlayerRef::You, []) | (PlayerRef::Target(0), [TargetFilter::Opponent])
                    )
                {
                    p("private play requires one complete search of your or target opponent's library".into());
                }
            }
            Effect::RemoveWithSameName {
                other_type,
                action:
                    action @ (card_model::SameNameAction::Recover
                    | card_model::SameNameAction::ReanimateTapped),
            } => {
                let valid = matches!(mode.targets.as_slice(), [TargetFilter::CardInGraveyard { cards, whose: Who::You }]
                    if cards.types.len() == 1
                    && (*action == card_model::SameNameAction::Recover || cards.types == [card_model::CardType::Creature])
                    && cards == &card_model::Selector {types:cards.types.clone(), ..Default::default()});
                if other_type.is_some() || !mode.groups.is_empty() || &mode.effect != e || !valid {
                    p(
                        "same-name recovery requires one typed card target in your graveyard"
                            .into(),
                    );
                }
            }
            Effect::RemoveWithSameName {
                other_type,
                action: card_model::SameNameAction::ExileWithControllersTokens,
            } => self.exile_same_name(other_type, p),
            Effect::RemoveWithSameName { other_type, .. } => {
                self.remove_with_same_name(other_type, p)
            }
            Effect::ShuffleSourceAndGraveyard => {} // checked as a complete activation above
            Effect::Blight { who, count } => self.blight(who, count, p),
            Effect::Shuffle { who } | Effect::ShuffleHandAndGraveyard { who } => {
                self.player(who, p)
            }
            Effect::UntapChosen { what, count, .. } => {
                selector(what, p);
                self.amount(count, p);
            }
            Effect::PlayNow {
                from,
                spells,
                count,
                ..
            } => self.play_now(from, spells, count, p),
            Effect::Discard {
                who,
                amount: a,
                cards,
                by,
                shown,
                unless,
            } => {
                self.player(who, p);
                self.amount(a, p);
                cards.iter().for_each(|s| selector(s, p));
                self.picker(by, shown, card_model::CardZone::Hand, p);
                unless.iter().for_each(|s| selector(s, p));
                if !unless.is_empty() && (!cards.is_empty() || !by.is_owner() || !shown.is_no()) {
                    p(
                        "\"unless they discard\" on a discard that isn't of the player's choice"
                            .into(),
                    );
                }
            }
            Effect::DiscardUpTo { limit } => {
                if *limit == Some(0) {
                    p("a discard limit must be positive".into());
                }
            }
            Effect::DiscardHand { who, cards, .. } => {
                self.player(who, p);
                cards.iter().for_each(|s| selector(s, p));
            }
            Effect::Sacrifice {
                who,
                what,
                amount: a,
            } => {
                self.player(who, p);
                selector(what, p);
                self.amount(a, p);
            }
            Effect::PaymentsPerCounter { life, kind } => {
                self.amount(&Amount::CountersOnThis(*kind), p);
                if *life == 0 || !mode.targets.is_empty() {
                    p("counter payments need a positive loss and no targets".into());
                }
            }
            Effect::RepeatedPayments { life } => {
                self.amount(&Amount::X, p);
                if *life == 0 {
                    p("repeated payments require a positive life loss".into());
                }
            }
            Effect::Vote(card_model::VoteRule::TimeOrKnowledge(0)) => {
                p("a vote to draw needs a positive card count".into())
            }
            Effect::Vote(card_model::VoteRule::SecretDamageAndDraw { per_vote }) => {
                if *per_vote == 0 || !mode.targets.is_empty() {
                    p("secret player votes need positive damage and no targets".into());
                }
            }
            Effect::Vote(card_model::VoteRule::DenyOrDuplicate) => {
                if *mode != card_model::Mode::target_instant_or_sorcery(e.clone()) {
                    p(
                        "a denial or duplication vote needs one target instant or sorcery spell"
                            .into(),
                    );
                }
            }
            Effect::DoubleSpellX | Effect::Vote(_) => {}
            Effect::OpponentsSacrificeOrDiscard(cards) => {
                for what in cards {
                    selector(what, p);
                }
                if cards.is_empty() || !mode.targets.is_empty() || !mode.groups.is_empty() {
                    p("a mandatory sacrifice followed by discards needs permanent types and no targets".into());
                }
            }
            Effect::TokenUnlessSacrifice { .. } => {
                if !mode.targets.is_empty() {
                    p("opponents' creature payments must be untargeted".into());
                }
            }
            Effect::OpponentsSacrificeOrLose { what, amount: life } => {
                selector(what, p);
                self.amount(life, p);
                if !mode.targets.is_empty() || life.per_player() {
                    p("optional sacrifices require an untargeted common loss".into());
                }
            }
            Effect::OpponentsDiscardOrLose { cards, life } => {
                if *cards == 0 || *life == 0 {
                    p("discard payments require positive card counts and life loss".into());
                }
            }
            Effect::SacrificeToTap { what, gain, draw } => {
                self.sacrifice_to_tap(what, gain, draw, p)
            }
            Effect::DiscardOrSacrificeToDraw { what, count } => {
                if !mode.targets.is_empty()
                    || *count == 0
                    || !card_model::KeepByType::PERMANENT_TYPES.contains(what)
                {
                    p("an optional draw requires a permanent type and positive count".into());
                }
            }
            Effect::DrawUnlessPayment { who, life } => {
                self.player(who, p);
                if !matches!(who, PlayerRef::Target(i) if mode.targets.get(*i as usize) == Some(&TargetFilter::Opponent))
                    || *life == 0
                {
                    p(
                        "drawing unless paid requires an opponent target and positive life cost"
                            .into(),
                    );
                }
            }
            Effect::LossUnlessPayment { who, life } => {
                self.player(who, p);
                let valid = matches!(who, PlayerRef::Target(_))
                    || (*who == PlayerRef::EachOpponent
                        && mode.targets.is_empty()
                        && mode.groups.is_empty());
                if !valid || *life == 0 {
                    p("alternative payments require a player target or each opponent and positive life loss".into());
                }
            }
            Effect::MatchingSacrifices {
                types,
                life_loss,
                draw,
            } => self.matching_sacrifices(types, life_loss, draw, p),
            Effect::SacrificeAll(cards) => cards.iter().for_each(|s| selector(s, p)),
            Effect::SacrificeChoice {
                who,
                cards,
                amount: a,
                up_to,
                greatest_mana_value,
            } => self.sacrifice_choice(who, cards, a, up_to, greatest_mana_value, p),
            Effect::ControllerSacrifices { what } => self.controller_sacrifices(what, p),
            Effect::TriggeringPlayerSacrifices => {}
            Effect::ShareKeywords { listed, .. } => {
                if listed.is_empty() {
                    p("sharing abilities requires at least one keyword".into());
                }
            }
            Effect::ReturnWithAttachments => {
                if mode
                    .groups
                    .first()
                    .and_then(|g| Mode::return_with_attachments(g.count))
                    .as_ref()
                    != Some(mode)
                {
                    p("returning attachments requires a creature target followed by one group of Aura and Equipment cards".into());
                }
            }
            Effect::ReturnAuraOnEntrant => {} // validated with its complete graveyard trigger
            Effect::ReturnAuraOnTarget => {}  // validated with its graveyard activation
            Effect::ReturnDepartedAura => {}
            Effect::ReanimateAura { .. } | Effect::ReturnAttachedToHost => {} // checked as a complete trigger above
            Effect::SacrificeThis | Effect::ControllerSacrificesThis => {}
            Effect::CopyMatching {
                affected,
                target,
                optional,
                exclude_target,
                except,
                ..
            } => self.copy_matching(affected, target, optional, exclude_target, except, p),
            Effect::BecomeCastSpell => self.obj(&ObjRef::Target(0), p),
            Effect::BecomeCopyUntilYourTurn { .. } => self.obj(&ObjRef::Target(0), p),
            Effect::BecomeCopy {
                recipient: Some(slot),
                what,
                keep_ability,
                ..
            } => self.become_copy_of_target(slot, what, keep_ability, p),
            Effect::BecomeCopy { what, .. } | Effect::SacrificeIt { what } => self.obj(what, p),
            Effect::CopyPermanent {
                what,
                count,
                except,
                ..
            } => self.copy_permanent(what, count, except, p),
            // (Several objects to attach to: the attachment's controller chooses, CR 301.5c.)
            Effect::Reconfigure { target } => {
                if let Some(i) = target {
                    self.obj(&ObjRef::Target(*i), p);
                }
            }
            Effect::AttachAny {
                target,
                auras,
                equipment,
            } => self.attach_any(target, auras, equipment, p),
            Effect::AttachEquipmentToChosen(host) => {
                if !mode.targets.is_empty()
                    || !matches!(host.subtypes.as_slice(), [kind] if card_model::is_creature_type(kind))
                    || *host
                        != (card_model::Selector {
                            controller: Who::You,
                            subtypes: host.subtypes.clone(),
                            ..Default::default()
                        })
                {
                    p(
                        "an untargeted Equipment host requires a single controlled creature type"
                            .into(),
                    );
                }
            }
            Effect::AttachNotedEquipment(kind) => {
                if !card_model::is_creature_type(kind) || !mode.targets.is_empty() {
                    p(
                        "attaching an entering Equipment requires an untargeted creature type"
                            .into(),
                    );
                }
            }
            Effect::SacrificeDealerForKin | Effect::ReplaceNextDraw { .. } => {}
            Effect::EquipPlaneswalker => {
                if !mode.equips_planeswalker() {
                    p("equip planeswalker requires one target planeswalker you control".into());
                }
            }
            Effect::AttachThis { to } | Effect::AttachOneEquipment { to, .. } => self.obj(to, p),
            Effect::Attach { what, to } => {
                if what == to {
                    p("attach something to itself".into());
                }
                self.obj(what, p);
                self.obj(to, p)
            }
            Effect::ChooseCards {
                who,
                from,
                cards,
                count,
                to,
                by,
                shown,
                from_all,
                gain_control,
                search_also,
                must,
                shuffle,
                share_land_type,
                selection,
                optional,
                reveal,
            } => self.choose_cards(
                library::ChooseCards {
                    who,
                    from,
                    cards,
                    count,
                    to,
                    by,
                    shown,
                    from_all,
                    gain_control,
                    search_also,
                    must,
                    shuffle,
                    share_land_type,
                    selection,
                    optional,
                    reveal,
                },
                p,
            ),
            Effect::Manifest {
                who,
                how,
                amount: a,
            } => self.manifest(who, how, a, p),
            Effect::Scry { who, amount: a } | Effect::Surveil { who, amount: a } => {
                self.player(who, p);
                self.amount(a, p);
            }
            Effect::Dig {
                note_revealed,
                attach_equipment,
                entry_counters,
                who,
                count,
                cards,
                to,
                rest,
                reveal,
                reveal_taken,
                take,
                rest_random,
            } => self.dig(
                library::Dig {
                    note_revealed,
                    attach_equipment,
                    entry_counters,
                    who,
                    count,
                    cards,
                    to,
                    rest,
                    reveal,
                    reveal_taken,
                    take,
                    rest_random,
                },
                p,
            ),
            Effect::PutInto {
                what,
                to,
                controller,
                entering,
                ..
            } => self.put_into(what, to, controller, entering, p),
            Effect::MoveAll {
                from,
                whose,
                cards,
                to,
                random_bottom,
                shuffle,
                controller,
                stat,
            } => self.move_all(
                moves::MoveAll {
                    from,
                    whose,
                    cards,
                    to,
                    random_bottom,
                    shuffle,
                    controller,
                    stat,
                },
                p,
            ),
            Effect::Madness
            | Effect::Miracle
            | Effect::WarpExile { .. }
            | Effect::Suspend { .. }
            | Effect::Cascade => {}
            Effect::BecomeMonarch { who } => self.become_monarch(who, p),
            Effect::ExchangeLifeTotals(rule) => self.exchange_life_totals(rule, p),
            Effect::ExchangeLifeWithStat { who, .. } => self.exchange_life_with_stat(who, p),
            Effect::SetLife { who, amount: a } => self.set_life(who, a, p),
            Effect::Draw { who, amount: a }
            | Effect::GainLife { who, amount: a }
            | Effect::AddMana { who, amount: a, .. }
            | Effect::PlayerCounters { who, count: a, .. }
            | Effect::LoseLife { who, amount: a } => {
                self.player(who, p);
                self.amount(a, p);
            }
            Effect::PersistentMana(m) => self.persistent_mana(m, p),
            Effect::AddManaCombination { who, of, amount: a } => {
                self.add_mana_combination(who, of, a, p)
            }
            Effect::ChooseManaFor { who, amount: a } => {
                self.player(who, p);
                self.amount(a, p);
                if !matches!(who, PlayerRef::Target(_)) {
                    p("choosing one color for another player needs a targeted recipient".into());
                }
            }
            Effect::AddManaOf { who, of, amount: a } => {
                self.player(who, p);
                self.amount(a, p);
                if of.len() < 2 {
                    p("AddManaOf with no choice is AddMana".into());
                }
            }
            Effect::CounterToBattlefieldIf(types) => {
                if mode.targets != [TargetFilter::Spell]
                    || !mode.groups.is_empty()
                    || &mode.effect != e
                    || !matches!(
                        types.as_slice(),
                        [CardType::Artifact | CardType::Creature]
                            | [CardType::Artifact, CardType::Creature]
                            | [CardType::Creature, CardType::Artifact]
                    )
                {
                    p("a conditional entry on countering needs one spell and artifact or creature types".into());
                }
            }
            Effect::CounterTo { what, to } => self.counter_to(what, to, p),
            Effect::CounterAndPreventActivations { .. } => {}
            Effect::ConniveThenPhase => {
                if !has_x || mode != &Mode::connive_then_phase() {
                    p(
                        "connive before phasing needs exactly X target creatures you control"
                            .into(),
                    );
                }
            }
            Effect::CounterAndSuppress => {
                if mode != &Mode::counter_and_suppress() {
                    p(
                    "counter and suppress needs one optional activated or triggered ability target"
                        .into(),
                );
                }
            }
            Effect::ExileSpellForSharedType | Effect::ExileSpellForLinkedCast => {}
            Effect::CounterWithCommanderBonus { scry, draw } => {
                self.counter_with_commander_bonus(scry, draw, p)
            }
            Effect::CounterDifferent => {
                if mode.targets != [TargetFilter::Spell]
                    || !mode.groups.is_empty()
                    || !matches!(mode.effect, Effect::CounterDifferent)
                {
                    p("counter followed by a different spell requires one spell target".into());
                }
            }
            Effect::CounterAndDestroySource { what } => match self.slot(what) {
                Some(
                    TargetFilter::AbilityOnStack { .. }
                    | TargetFilter::AbilityFromEitherType(_, _)
                    | TargetFilter::YourAbilityFromColorless
                    | TargetFilter::YourAbilityFrom(_),
                ) => {}
                other => p(format!(
                    "counter and destroy needs an ability target, got {other:?}"
                )),
            },
            Effect::ProtectSpell { what } => {
                if !matches!(self.slot(what), Some(TargetFilter::Spell)) {
                    p("counter prevention requires a spell target".into());
                }
            }
            Effect::Counter { what } => match self.slot(what) {
                Some(
                    TargetFilter::Spell
                    | TargetFilter::SpellMatching(_)
                    | TargetFilter::OnStack { .. }
                    | TargetFilter::AbilityOnStack { .. }
                    | TargetFilter::AbilityFromEitherType(_, _)
                    | TargetFilter::PlaneswalkerLoyalty
                    | TargetFilter::StackAlternatives { .. }
                    | TargetFilter::Targeting { .. },
                ) => {}
                other => p(format!("Counter needs a stack target slot, got {other:?}")),
            },
            Effect::EachPlayer(_) => {}
            // CR 115.7: a spell or ability on the stack, as a target.
            Effect::ReflectNext => {}
            Effect::RedirectToSource { what, all } => match (self.slot(what), *all) {
                (Some(TargetFilter::TargetsOnlyOneCreature), true)
                | (
                    Some(
                        TargetFilter::SingleTargetInstantOrSorcery
                        | TargetFilter::OnStack {
                            abilities: true,
                            single_target: false,
                        },
                    ),
                    false,
                ) => {}
                (other, _) => p(format!(
                    "redirect requires a matching spell or ability slot, got {other:?}"
                )),
            },
            Effect::GainCopyAndReselectSpell => {
                if !mode.groups.is_empty()
                    || mode.targets != [TargetFilter::TargetsOnlyOnePermanentOrPlayer]
                    || e != &mode.effect
                {
                    p(
                    "random reselection requires a spell targeting only one permanent or player"
                        .into(),
                );
                }
            }
            // D-1740. The trigger and complete instruction are checked together.
            Effect::ExileLibrariesFaceDown { keep, .. } => {
                if *keep == 0 {
                    p("expected a positive number of cards to keep in each library".into());
                }
            }
            Effect::CopyOtherSpellTarget | Effect::ExchangeAndRetargetSpell => {}
            Effect::ExchangeSpellAndCreature => self.exchange_spell_and_creature(p),
            Effect::GainAndRetargetSpell { what } => {
                if !matches!(
                    self.slot(what),
                    Some(TargetFilter::Spell | TargetFilter::SpellMatching(_))
                ) {
                    p("gaining control of a spell requires a spell target".into());
                }
            }
            Effect::ChangeTargets { what, .. } => match self.slot(what) {
                Some(
                    TargetFilter::Spell
                    | TargetFilter::SpellMatching(_)
                    | TargetFilter::OnStack { .. }
                    | TargetFilter::WithTargets,
                ) => {}
                other => p(format!(
                    "ChangeTargets needs a target on the stack, got {other:?}"
                )),
            },
            // CR 701.20: revealing until; the found cards and the rest go somewhere.
            Effect::DigUntil {
                until,
                count: a,
                found_to,
                rest_to,
                ..
            } => self.dig_until(until, a, found_to, rest_to, p),
            Effect::OfferSpellCopies => {
                if *mode != card_model::Mode::offer_spell_copies() {
                    p("a copy offer needs a single target instant or sorcery spell".into());
                }
            }
            Effect::CounterUnlessEachPaid(price) => {
                if *price == 0
                    || mode.effect != *e
                    || !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                {
                    p("a stack payment group requires one untargeted instruction with a positive price".into());
                }
            }
            Effect::CounterStack { count, .. } => self.counter_stack(count, p),
            Effect::CopySpellTargetingSource | Effect::CopySpellWithHaste => {}
            Effect::ExileOtherSpells | Effect::CopyControlledStack { .. } => {}
            Effect::CopyTargetedSpells => self.copy_targeted_spells(p),
            // CR 701.6a: "counter that spell or ability" of a "becomes the target" trigger.
            Effect::CopySpellForEach { affected, .. } => selector(affected, p),
            Effect::RevealAndCounterMatch
            | Effect::RevealTopForDraw(_)
            | Effect::RevealCreatureForLife => {}
            Effect::CounterIt { what } => {
                if *what != ObjRef::Triggering {
                    p(format!("CounterIt of {what:?}"));
                }
            }
            // CR 707.10: a spell or ability on the stack — a target, "that spell" of a cast
            // trigger, or the spell itself (storm).
            Effect::CopySpell {
                what,
                count: a,
                copier,
                ..
            } => self.copy_spell(what, a, copier, p),
            Effect::RedirectCombat => {
                if !mode.targets.is_empty() || mode.effect != Effect::RedirectCombat {
                    p("redirecting combat needs a standalone untargeted effect".into());
                }
            }
            Effect::ExtraPhases {
                phase,
                after,
                count,
                followed_by_main,
                ..
            } => self.extra_phases(phase, after, count, followed_by_main, p),
            Effect::ControlNextCombat { who } | Effect::ControlNextTurn { who, .. } => {
                self.player(who, p);
                if !matches!(who,PlayerRef::Target(i) if matches!(mode.targets.get(*i as usize),Some(TargetFilter::Player|TargetFilter::Opponent)))
                {
                    p("turn control requires a targeted player".into());
                }
            }
            Effect::ExtraTurns {
                who,
                count,
                special,
            } => {
                if special.is_some() && (*who != PlayerRef::You || *count != Amount::Fixed(1)) {
                    p("an extra turn rule applies to one turn granted to you".into());
                }
                self.player(who, p);
                self.amount(count, p);
            }
            Effect::PayOrLose(mana) => {
                if mana.has_x() || mana.has_phyrexian() {
                    p("a mandatory payment needs a fixed mana cost".into());
                }
            }
            Effect::OpponentsLoseWithout(cards) => {
                if cards.is_empty() {
                    p("a conditional loss needs a permanent filter".into());
                }
                for s in cards {
                    selector(s, p);
                }
            }
            Effect::LoseGame { who, at_life } => {
                if at_life.is_some() && *who != PlayerRef::Each {
                    p("life-qualified loss must check all players".into());
                }
                self.player(who, p)
            }
            Effect::FlipForLife => {
                if !matches!(mode.effect, Effect::FlipForLife)
                    || mode.targets != [TargetFilter::Opponent]
                    || !mode.groups.is_empty()
                {
                    p("a life stake needs exactly one target opponent".into());
                }
            }
            Effect::GoadForPower => {
                if mode.variable_targets()
                    != Some(card_model::VariableTargets::PerOpponent { required: false })
                    || !matches!(mode.targets.as_slice(), [TargetFilter::Permanent(filters)] if filters==&[card_model::Selector{types:vec![card_model::CardType::Creature],controller:card_model::Who::Opponent,..Default::default()}])
                {
                    p("goad for power needs one optional creature per opponent".into());
                }
            }
            Effect::RestartWithLinkedPermanents => {
                if !matches!(mode.effect, Effect::RestartWithLinkedPermanents)
                    || !mode.targets.is_empty()
                {
                    p("restart must be the complete untargeted loyalty instruction".into());
                }
            }
            Effect::EndCombatPhase | Effect::EndTurn { .. } => {}
            Effect::WinGame { who } => self.win_game(who, p),
            Effect::DamageEachPlayer { amount: a } => self.amount(a, p),
            Effect::ReturnToCommand { what } => {
                if *what != ObjRef::Noted {
                    p(
                        "return to command needs the commander remembered by the delayed trigger"
                            .into(),
                    );
                }
                self.obj(what, p);
            }
            Effect::ReturnToHand { what } if self.moves_spell(what) => {}
            Effect::Destroy { what }
            | Effect::ReturnToHand { what }
            | Effect::Apply { what, .. } => self.obj(what, p),
            Effect::DrawUpTo { who, amount: a } => {
                match who {
                    PlayerRef::Each | PlayerRef::EachOpponent => {
                        p("one player draws up to a number".into())
                    }
                    other => self.player(other, p),
                }
                self.amount(a, p);
            }
            Effect::DelayedTrigger {
                player: who,
                amount: a,
                objects,
                window,
                one,
                every_time,
                ..
            } => self.delayed_trigger(
                stack::DelayedTrigger {
                    who,
                    a,
                    objects,
                    window,
                    one,
                    every_time,
                },
                p,
            ),
            Effect::BeholdUntapFound(_) => self.behold_untap_found(p),
            Effect::BeholdForToken { .. } => {
                if !mode.targets.is_empty() || mode.effect != *e {
                    p("behold for a token must be a single untargeted instruction".into());
                }
            }
            Effect::TargetOpponentEmblem { abilities } => {
                if abilities.is_empty()
                    || mode.targets != [TargetFilter::Opponent]
                    || !mode.groups.is_empty()
                    || mode.effect != *e
                {
                    p(
                        "a targeted emblem needs a single opponent target and emblem abilities"
                            .into(),
                    );
                }
            }
            Effect::Emblem { abilities } | Effect::EachOpponentEmblem { abilities } => {
                if abilities.is_empty() {
                    p("an emblem with no ability".into());
                }
            }
            Effect::ApplyUntil { what, effects, .. } => {
                self.obj(what, p);
                if effects.is_empty() {
                    p("a timed change needs at least one effect".into());
                }
            }
            Effect::CombatLasting { about, abilities }
            | Effect::SourceControlLasting { about, abilities } => {
                if let Some(what) = about {
                    self.obj(what, p);
                }
                if abilities.is_empty() {
                    p("a combat rule needs an ability".into());
                }
            }
            Effect::Lasting {
                about,
                abilities,
                until_your_next_end_step,
                until_your_turn_begins,
                until_end_of_turn,
                while_source,
                until_your_next_turn,
            } => self.lasting(
                permanents::Lasting {
                    about,
                    abilities,
                    until_your_next_end_step,
                    until_your_turn_begins,
                    until_end_of_turn,
                    while_source,
                    until_your_next_turn,
                },
                p,
            ),
            Effect::PutCountersAll {
                what,
                controller,
                by_target,
                count,
                ..
            } => self.put_counters_all(what, controller, by_target, count, p),
            Effect::MoveCounters { route, count, kind } => {
                self.move_counters(route, count, kind, p)
            }
            Effect::RemoveCountersForPower => {
                if !has_x
                    || !mode.groups.is_empty()
                    || mode.targets
                        != [TargetFilter::Permanent(vec![
                            card_model::Selector::default(),
                        ])]
                {
                    p("removing counters for power needs X and one target permanent".into());
                }
            }
            Effect::RemoveCounters {
                from,
                kind,
                count,
                up_to,
            } => self.remove_counters(from, kind, count, up_to, p),
            Effect::MarkCounterRecipients { each, .. } => self.mark_counter_recipients(each, p),
            Effect::PutCountersPerCreature { what, .. } => {
                if what.types != [CardType::Creature] {
                    p("per-creature counters require creatures".into());
                }
                selector(what, p);
            }
            Effect::DoubleCountersAll { what, .. } => selector(what, p),
            Effect::DoubleCounters { what, .. } => self.obj(what, p),
            Effect::DoublePlayerCounters { who, .. } => self.player(who, p),
            Effect::ExileWithSuspend {
                what,
                time,
                counter,
            } => self.exile_with_suspend(what, time, counter, p),
            Effect::ThisSpellToTransformed { counter } => {
                if *counter != card_model::CounterKind::FINALITY {
                    p("unsupported counter on a returning spell".into());
                }
            }
            Effect::ThisSpellToExileWithTime(n) => {
                if *n == 0 {
                    p("a timed exile needs a positive number of counters".into());
                }
            }
            // Bound to its trigger and lasting rule in card validation.
            Effect::OpponentsCreateCopies { .. } => {}
            Effect::UnattachedDamageAndReturn(_) => {
                if mode.targets != [TargetFilter::AnyTarget] || !mode.groups.is_empty() {
                    p("detached Equipment damage requires one target".into());
                }
            }
            Effect::ChangeTypeWord { .. } => {
                if mode.type_word_destination().is_none() {
                    p("changing a creature type word needs a preceding control change on one target creature".into());
                }
            }
            Effect::EvolveCounter
            | Effect::NoteActivationMana
            | Effect::ExileResolvingSpell
            | Effect::ThisSpellToLibrary { .. } => {}
            Effect::ThisSpellTo { to, .. } => self.this_spell_to(to, p),
            Effect::Endure { what, count } => {
                if !matches!(what, ObjRef::This | ObjRef::Triggering) {
                    p("endure needs the source or the triggering permanent".into());
                }
                self.obj(what, p);
                self.amount(count, p);
            }
            Effect::Connive { what, count }
            | Effect::Explore { what, count }
            | Effect::PutCounters { what, count, .. } => {
                self.obj(what, p);
                self.amount(count, p);
            }
            Effect::ReturnWithFewerCounters(_)
            | Effect::ReturnWithCounterIf { .. }
            | Effect::ReturnWithTypeCounters => {}
            Effect::PutDepartedCounters { what } | Effect::PutSourceCounters { what } => {
                self.obj(what, p)
            }
            Effect::GrantCreatedTokens {
                create, keywords, ..
            } => self.grant_created_tokens(create, keywords, p),
            Effect::ExileThenProtect(affected) => {
                selector(affected, p);
                if !matches!(
                    mode.targets.as_slice(),
                    [TargetFilter::OpposingCreatureWithGreaterPower]
                ) || !mode.groups.is_empty()
                    || !affected.simple_branch()
                {
                    p("expected one opposing creature with greater power and a fixed protection filter".into());
                }
            }
            Effect::ThisExiledCardAttacks => {}
            Effect::ReselectAttack => self.single_attacker(p),
            Effect::MayExileCombatPartner => {}
            Effect::ExileForOwnerToken => self.obj(&ObjRef::Target(0), p),
            Effect::GoadWhileCounter { kind, rules } => {
                if mode != &Mode::return_with_goad(*kind, *rules) {
                    p("a lasting goad must follow the same countered return".into());
                }
            }
            Effect::KeepCreatureWithVow { .. } | Effect::RestrictHighestLifeBlocks { .. } => {}
            Effect::Parley(_) => {}
            Effect::RevealByType { count } => {
                if *count == 0 {
                    p("a type selection requires a nonempty reveal".into());
                }
            }
            Effect::RevealPair => {
                if mode.targets != [TargetFilter::Opponent] || !mode.groups.is_empty() {
                    p("a reciprocal reveal requires a single targeted opponent".into());
                }
            }
            Effect::ExileForCast(rule) => self.exile_for_cast(rule, p),
            Effect::LibraryCast(kind) => {
                if matches!(
                    kind,
                    card_model::LibraryCast::Look { count: 0, .. }
                        | card_model::LibraryCast::InstantOrSorceryByPower { count: 0 }
                ) {
                    p("a library cast needs a nonempty look".into());
                }
            }
            Effect::LookThenSacrifice { count } | Effect::PeekLandOrHand { count } => {
                if *count == 0 {
                    p("empty look with a required choice".into());
                }
            }
            Effect::RevealForMana { symbols, count } => {
                if *symbols == 0 || *count == 0 {
                    p("a mana reveal needs a positive symbol threshold and amount".into());
                }
            }
            Effect::PeekTakeOrLeave { cards } => {
                if cards.is_empty() {
                    p("an optional reveal requires a filter".into());
                }
                cards.iter().for_each(|s| selector(s, p));
            }
            Effect::EachMayChoose(choice) => self.each_may_choose(choice, p),
            Effect::PayXLifeToKeep(kind) => {
                if !has_x
                    || !mode.targets.is_empty()
                    || !card_model::KeepByType::PERMANENT_TYPES.contains(kind)
                {
                    p("paying X life to retain permanents requires X, a permanent type and no targets".into());
                }
            }
            Effect::KeepSome(spec) => self.keep_some(spec, p),
            Effect::KeepByType(spec) => self.keep_by_type(spec, p),
            Effect::ExchangeHandTop => {}
            Effect::TokenWithDepartedCounters { token } => {
                if token.is_empty()
                    || !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || mode.effect != *e
                {
                    p("a token receiving departed counters requires a single untargeted token instruction".into());
                }
            }
            Effect::TokenThenMill { count, .. } => {
                if *count == 0 {
                    p("a mill test on a token requires a positive mill count".into());
                }
            }
            Effect::PutLinkedCreature
            | Effect::PutLinkedCreatureWithCounters { .. }
            | Effect::LinkedOthersToGraveyards
            | Effect::LinkedToGraveyards
            | Effect::LinkedToHands
            | Effect::ReturnWithLinkedCards
            | Effect::LinkedGroupToHands
            | Effect::RandomLinkedEntry
            | Effect::LinkedToBattlefield { .. }
            | Effect::LinkedOwnersManifestDread
            | Effect::LinkedOwnerTokens { .. }
            | Effect::ExileForPowerTokens { .. }
            | Effect::TokenForExileCost { .. }
            | Effect::ExileTopForToken { .. } => {}
            Effect::PayToCopyHost { mana, .. } => {
                if mana.symbols.is_empty() || mana.has_x() {
                    p("paying to copy a host requires a fixed mana cost".into());
                }
            }
            Effect::BorrowOpponentCreatures { .. }
            | Effect::AttackRolls { .. }
            | Effect::EachMayDrawExceptCaster
            | Effect::EachMayDrawWithRestriction { .. } => {}
            Effect::EachMayDrawAndGain { life } => {
                if *life == 0 {
                    p("a reward for drawing requires a positive gain".into());
                }
            }
            Effect::MayReturnSharingPermanentType => {}
            Effect::FriendOrFoe(_) => {
                if !mode.targets.is_empty() || !mode.groups.is_empty() {
                    p("a friend or foe designation does not target".into());
                }
            }
            Effect::ChooseSweepNumber { min, max, .. } => {
                if min > max || !mode.targets.is_empty() {
                    p("a public number needs an ordered range and no targets".into());
                }
            }
            Effect::EachMayDiscardToDraw {
                on_match, on_other, ..
            } => {
                if e != &mode.effect
                    || !mode.targets.is_empty()
                    || !mode.groups.is_empty()
                    || !matches!(
                        &**on_match,
                        Effect::CreateToken {
                            who: PlayerRef::You,
                            count: Amount::Fixed(1..),
                            ..
                        }
                    )
                    || !matches!(
                        &**on_other,
                        Effect::PutCountersAll {
                            controller: None,
                            by_target: false,
                            count: Amount::Fixed(1..),
                            ..
                        }
                    )
                {
                    p(
                        "expected an untargeted group discard, then token and counter instructions"
                            .into(),
                    );
                }
                check_effect(on_match, mode, has_x, bound, p);
                check_effect(on_other, mode, has_x, bound, p);
            }
            Effect::EachMayRedrawByCommanderValue => {
                if !mode.targets.is_empty() || !mode.groups.is_empty() {
                    p("a commander-based redraw does not target".into());
                }
            }
            Effect::EachMayRedrawAndDamage { draws, damage } => {
                if *draws == 0 || *damage == 0 || !mode.targets.is_empty() {
                    p(
                        "an optional redraw needs positive draw and damage amounts and no targets"
                            .into(),
                    );
                }
            }
            Effect::EachMayRedraw { draws } | Effect::SecretNumbers { draws } => {
                if *draws == 0 {
                    p("a draw after a choice needs a positive count".into());
                }
            }
            Effect::DamageOpponentsAndGain(n) => {
                if *n == 0 {
                    p("a damage amount must be positive".into());
                }
            }
            Effect::DistributeBenefits { .. }
            | Effect::CreateBlockingToken { .. }
            | Effect::TokenFights { .. } => {}
            Effect::SearchForExiledCreatures => self.search_for_exiled_creatures(p),
            Effect::CloakForExiled => self.cloak_for_exiled(p),
            Effect::RevealCreaturePerExile => self.reveal_creature_per_exile(p),
            Effect::TokensForMoved { exiled, .. } => self.tokens_for_moved(exiled, p),
            Effect::CreateAuraToken { host, .. } => self.obj(host, p),
            Effect::CreateSizedToken {
                count, stats, who, ..
            } => {
                self.amount(count, p);
                self.amount(&stats.0, p);
                self.amount(&stats.1, p);
                self.player(who, p);
            }
            Effect::CreateAttackersPerOpponent { count, .. } => {
                if *count == 0 {
                    p("a positive number of attacking tokens per opponent required".into());
                }
            }
            Effect::Bolster(Amount::Fixed(0)) => {
                p("bolster requires a positive fixed count".into())
            }
            Effect::Bolster(count)
            | Effect::DistributeCounters { count, .. }
            | Effect::Amass { count, .. }
            | Effect::EmpowerJace { count, .. } => self.amount(count, p),
            Effect::Incubate {
                count,
                who,
                times: Some(times),
                ..
            } => {
                if !matches!(count, Amount::Fixed(_))
                    || *who != PlayerRef::You
                    || !matches!(**times, Amount::Fixed(2..) | Amount::X)
                {
                    p(
                        "repeated incubation needs a fixed counter count and a repetition count"
                            .into(),
                    );
                }
                self.amount(times, p);
            }
            Effect::Incubate {
                count: Amount::NotedExiledPermanents,
                who,
                ..
            } => {
                if !matches!(&mode.effect, Effect::Seq(v) if matches!(v.as_slice(), [Effect::Note(first),second] if second == e &&
                matches!(first.as_ref(), Effect::MoveAll{from:card_model::CardZone::Battlefield,to:card_model::CardDest::Exile,..})))
                {
                    p("counting exiled permanents requires a preceding mass exile".into());
                }
                self.player(who, p);
            }
            Effect::Incubate { count, who, .. }
            | Effect::Investigate { count, who, .. }
            | Effect::CreateToken { count, who, .. }
            | Effect::CreateTappedToken { count, who, .. }
            | Effect::CreateAttackingToken { count, who, .. } => {
                self.amount(count, p);
                self.player(who, p);
            }
            Effect::PreventNext { to, .. } | Effect::PreventNextCounted { to, .. } => {
                self.prevent_next(to, p)
            }
        }
    }
}

fn matching_land_search(mode: &card_model::Mode) -> bool {
    mode.targets.is_empty()
        && mode.groups.is_empty()
        && matches!(&mode.effect,card_model::Effect::Pay{who:card_model::PlayerRef::You,paid,unpaid,..}
            if paid.matching_land_search_details().is_some()
                && matches!(unpaid.as_ref(),card_model::Effect::Seq(v) if v.is_empty()))
}
