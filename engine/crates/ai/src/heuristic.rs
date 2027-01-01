//! Heuristic agent v1 (spec §9 Phase A).
//!
//! Sees only its `PlayerView` (CLAUDE.md invariant 6) plus public card text from the catalog.
//! All scoring is integer arithmetic (no floats: spec §15 pitfall 4); ties are broken by
//! option order, so it is fully deterministic.
//!
//! Commander awareness (the documented Forge failures, spec §2): every blocking plan first
//! prevents lethal commander damage (CR 903.10a) — counting damage already taken from that
//! commander — then lethal life loss, then makes value blocks. Attacks favour lethal
//! (life or commander damage) and the highest-threat opponent.

use crate::RandomAgent;
use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use card_model::{
    AbilityDef, AsEnters, Body, CardCatalog, CardType, ContinuousEffect, CounterKind, Effect,
    Keyword, ReplaceWith,
};
use engine_core::decision::{ChoiceKind, OptionDesc, PendingDecision, Primitive, Response};
use engine_core::stack::Target;
use engine_core::view::{ObjectView, PlayerView};
use engine_core::{Agent, ObjectId, PlayerId};

// A simple preference for removing these counters from one's own
// side, and other kinds from opponents' permanents or players.
fn harmful(kind: CounterKind) -> bool {
    matches!(
        kind,
        CounterKind::MinusOne
            | CounterKind::Stat { subtract: true, .. }
            | CounterKind::STUN
            | CounterKind::FINALITY
            | CounterKind::POISON
    )
}

/// Whether an effect is meant for opponents or for yourself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Polarity {
    Harm,
    Help,
    TapOrUntap,
    Neutral,
}

/// Is an effect done to `who` something the spell's controller chooses a target for?
/// "Its controller gains life", "that player draws": it goes to someone else, whoever is
/// targeted — it says nothing about which target is best.
fn aimed(who: &card_model::PlayerRef) -> bool {
    matches!(
        who,
        card_model::PlayerRef::You | card_model::PlayerRef::Target(_)
    )
}

fn effect_polarity(e: &Effect) -> Polarity {
    match e {
        // Given to the target's controller, or to the player an event happened to (Beast
        // Within's token, Swords to Plowshares' life): a price, not the point.
        Effect::BecomeMonarch { who }
        | Effect::GainLife { who, .. }
        | Effect::Draw { who, .. }
        | Effect::ExtraTurns { who, .. }
        | Effect::WinGame { who }
        | Effect::LoseGame { who, .. }
        | Effect::Incubate { who, .. }
        | Effect::Investigate { who, .. }
        | Effect::CreateToken { who, .. }
        | Effect::CreateSizedToken { who, .. }
        | Effect::CreateTappedToken { who, .. }
        | Effect::CreateAttackingToken { who, .. }
        | Effect::AddMana { who, .. }
        | Effect::LoseLife { who, .. }
            if !aimed(who) =>
        {
            Polarity::Neutral
        }
        // Another player's choice: what it does.
        Effect::PlayerMay { effect, .. } | Effect::UnlessTapEntrant(effect) => {
            effect_polarity(effect)
        }
        Effect::IfDone { first, then } => match effect_polarity(first) {
            Polarity::Neutral => effect_polarity(then),
            p => p,
        },
        // "Exile it, then return it to the battlefield": a fresh start for one's own
        // permanent (its enters abilities again).
        Effect::Seq(v)
            if v.iter().any(|x| {
                matches!(
                    x,
                    Effect::PutInto {
                        what: card_model::ObjRef::Noted,
                        to: card_model::CardDest::Battlefield { .. },
                        ..
                    }
                )
            }) =>
        {
            Polarity::Help
        }
        Effect::RollPlanarDie => Polarity::Neutral,
        // The grant is for the caster, the following instruction
        // determines whose permanent or spell should be targeted.
        Effect::Seq(v) if matches!(v.last(), Some(Effect::SpendEnergy(_))) => {
            effect_polarity(v.last().expect("energy instruction"))
        }
        Effect::SpendEnergy(card_model::EnergyUse::Grow) => Polarity::Help,
        Effect::SpendEnergy(card_model::EnergyUse::DestroyThroughManaValue) => Polarity::Neutral,
        Effect::SpendEnergy(_) | Effect::TapThenPayEnergyToStun => Polarity::Harm,
        Effect::Seq(v) => v
            .iter()
            .map(effect_polarity)
            .find(|p| *p != Polarity::Neutral)
            .unwrap_or(Polarity::Neutral),
        Effect::ChooseLinkedCreatureForX
        | Effect::ChooseLinkedCard
        | Effect::ChooseMarkedExile(_)
        | Effect::Imprint(_)
        | Effect::Hideaway(_) => Polarity::Neutral,
        Effect::Note(inner)
        | Effect::GrantCreatedTokens { create: inner, .. }
        | Effect::If { then: inner, .. } => effect_polarity(inner),
        // (Whoever chooses, one of them happens: judged by the first that is not neutral.)
        Effect::FlipUntilStop(options) | Effect::ChooseOne { options, .. } => options
            .iter()
            .map(effect_polarity)
            .find(|p| *p != Polarity::Neutral)
            .unwrap_or(Polarity::Neutral),
        Effect::RollDice(roll) => roll
            .instructions()
            .map(effect_polarity)
            .find(|p| *p != Polarity::Neutral)
            .unwrap_or(Polarity::Neutral),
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
        } => match effect_polarity(then) {
            Polarity::Neutral => effect_polarity(otherwise),
            p => p,
        },
        Effect::RemoveWithSameName {
            action:
                card_model::SameNameAction::Recover | card_model::SameNameAction::ReanimateTapped,
            ..
        } => Polarity::Help,
        Effect::UnattachedDamageAndReturn(_)
        | Effect::DealDamage { .. }
        | Effect::Fight { .. }
        | Effect::ExchangeControl { .. }
        | Effect::TradeControlForTurn { .. }
        | Effect::SacrificeTargetOrDamage { .. }
        | Effect::ExchangeOrSacrifice
        | Effect::ExchangeForEnergy { .. }
        | Effect::Destroy { .. }
        | Effect::RemoveWithSameName { .. }
        | Effect::Counter { .. }
        | Effect::ExileSpellForLinkedCast
        | Effect::ExileSpellForSharedType
        | Effect::CounterDifferent
        | Effect::CounterWithCommanderBonus { .. }
        | Effect::SacrificePile
        | Effect::OpponentsDivideCreatures
        | Effect::CounterAndDestroySource { .. }
        | Effect::CounterAndSuppress
        | Effect::CounterToBattlefieldIf(_)
        | Effect::CounterAndPreventActivations { .. }
        | Effect::CounterTo { .. }
        | Effect::CounterIt { .. }
        | Effect::RevealTopForDraw(_)
        | Effect::RevealCreatureForLife
        | Effect::RevealAndCounterMatch
        | Effect::PayOrLose(_)
        | Effect::PaymentsPerCounter { .. }
        | Effect::RepeatedPayments { .. }
        | Effect::RepeatDoublePower
        | Effect::DoubleSpellX
        | Effect::Vote(_)
        | Effect::OpponentsLoseWithout(_)
        | Effect::OpponentsExileHandOrPermanent
        | Effect::DiscardOrSacrificeWithDefender
        | Effect::OpponentsSacrificeOrDiscard(_)
        | Effect::OpponentsSacrificeOrLose { .. }
        | Effect::OpponentsDiscardOrLose { .. }
        | Effect::DrawUnlessPayment { .. }
        | Effect::LossUnlessPayment { .. }
        | Effect::LoseGame { .. }
        | Effect::ControlNextCombat { .. }
        | Effect::ControlNextTurn { .. }
        | Effect::NamedCombatLifeLoss { .. }
        | Effect::LoseLife { .. }
        | Effect::ReturnToHand { .. }
        | Effect::ExileThenCopies
        | Effect::MayExileCombatPartner
        | Effect::ExileForOwnerToken
        | Effect::ExileThenProtect(_)
        | Effect::ExileByReveal(_)
        | Effect::Airbend { .. }
        | Effect::Exile { .. }
        | Effect::ExileWithSuspend { .. }
        | Effect::ExileUntilOpponentMonarch
        | Effect::ExileUntilTargetLeaves
        | Effect::ExileUntilSourceLeaves { .. }
        | Effect::ExileGraveyard { .. }
        | Effect::ExileTopAndRandom
        | Effect::ExileTopForTargetDamage
        | Effect::ExileCreatureAndGraveyard { .. }
        | Effect::Tap { .. }
        | Effect::TapControlled {
            action: card_model::TapAction::Tap,
            ..
        }
        | Effect::DivideXEvenly
        | Effect::DamageEachPlayer { .. } => Polarity::Harm,
        // Pointed at a player, these are meant for an opponent.
        Effect::Discard { who, .. }
        | Effect::RandomHandCard { who, .. }
        | Effect::LookAt { who, .. }
        | Effect::DiscardHand { who, .. }
        | Effect::Blight { who, .. }
        | Effect::SacrificeChoice { who, .. }
        | Effect::Sacrifice { who, .. } => match who {
            card_model::PlayerRef::Target(_) => Polarity::Harm,
            _ => Polarity::Neutral,
        },
        Effect::TapOrUntap { .. } | Effect::TapTargetsByControl { .. } => Polarity::TapOrUntap,
        Effect::Backup { .. }
        | Effect::Explore { .. }
        | Effect::Connive { .. }
        | Effect::GainControlOfCastTargets
        | Effect::Renown(_)
        | Effect::Monstrosity(_)
        | Effect::Adapt(_)
        | Effect::AllowNextAdapt => Polarity::Help,
        // Divided groups are judged by mode_polarity.
        Effect::ExploreAll(_)
        | Effect::Divide { .. }
        | Effect::Exploit
        | Effect::AirbendOtherCreatures { .. }
        | Effect::CreatureDamagesOthers { .. }
        | Effect::AmassedPowerDamage(_)
        | Effect::Fabricate(_)
        | Effect::Endure { .. }
        | Effect::SolveCase
        | Effect::Soulbond
        | Effect::Extort
        | Effect::Ninjutsu
        | Effect::Myriad
        | Effect::CreateAttackersPerOpponent { .. }
        | Effect::Embalm
        | Effect::EmbalmAtManaCost
        | Effect::Eternalize
        | Effect::Encore
        | Effect::SetClassLevel(_)
        | Effect::Saddle
        | Effect::Station { .. } => Polarity::Neutral,
        Effect::Reconfigure { target: None } => Polarity::Neutral,
        Effect::Reconfigure { target: Some(_) }
        | Effect::Untap { .. }
        | Effect::TapControlled {
            action:
                card_model::TapAction::Untap
                | card_model::TapAction::ControllerUntaps
                | card_model::TapAction::UntapBoth,
            ..
        }
        | Effect::AttachAllControlledEquipment
        | Effect::AttachEquipmentToChosen(_)
        | Effect::ReassignAttachments
        | Effect::AttachAny { .. }
        | Effect::AttachThis { .. }
        | Effect::EquipPlaneswalker
        | Effect::SacrificeDealerForKin
        | Effect::Attach { .. } => Polarity::Help,
        // A copy of the best thing there is: of yours, or of anyone's.
        Effect::CopyPermanent { .. }
        | Effect::BecomeCopy { .. }
        | Effect::BecomeCopyUntilYourTurn { .. }
        | Effect::BecomeCastSpell => Polarity::Help,
        // Putting a permanent into its owner's library or hand: aimed at an opponent's.
        Effect::PutInto { .. } | Effect::PutBelowByRoll(_) => Polarity::Harm,
        Effect::ChooseCards { .. }
        | Effect::Scry { .. }
        | Effect::Surveil { .. }
        | Effect::Manifest { .. }
        | Effect::AddLoreToCopies { .. }
        | Effect::FaceDownLibraryEntry { .. }
        | Effect::Dig { .. }
        | Effect::RevealPiles(_)
        | Effect::DivideRevealed { .. }
        | Effect::ExilePiles { .. }
        | Effect::PrivatePiles { .. }
        | Effect::AssignFoundLand
        | Effect::DivideSearch { .. }
        | Effect::DivideThree(_)
        | Effect::ExileExceptConvokerTypes { .. }
        | Effect::MoveAll { .. } => Polarity::Neutral,
        Effect::CopyMatching { .. }
        | Effect::OwnersChooseLibraryEnds(_)
        | Effect::TapAll(_)
        | Effect::TapTriggeringPlayersGroup(_)
        | Effect::UntapAll(_)
        | Effect::UntapDeclared(_)
        | Effect::UntapIncludingSource(_)
        | Effect::SacrificeAll(_)
        | Effect::MatchingSacrifices { .. }
        | Effect::ShareKeywords { .. }
        | Effect::TriggeringPlayerSacrifices
        | Effect::ControllerSacrifices { .. }
        | Effect::SacrificeThis
        | Effect::PayForEachCounter { .. }
        | Effect::ControllerSacrificesThis
        | Effect::UntapChosen { .. }
        | Effect::ReselectAttack
        | Effect::ThisExiledCardAttacks
        | Effect::RedirectCombat
        | Effect::RemoveFromCombat { .. }
        | Effect::Proliferate
        | Effect::CreateGoadedTokens { .. }
        | Effect::DrawIfMaintainedLife
        | Effect::TimeTravel
        | Effect::ShuffleOwnedPermanents
        | Effect::NameSticker(_)
        | Effect::ProliferateTimes(_)
        | Effect::ProliferateThenPhase => Polarity::Neutral,
        Effect::MarkCounterRecipients { .. }
        | Effect::PutCountersAll { .. }
        | Effect::MoveCounters { .. }
        | Effect::PutCountersPerCreature { .. }
        | Effect::ThisSpellToExileWithTime(_)
        | Effect::ThisSpellToTransformed { .. }
        | Effect::ExileResolvingSpell
        | Effect::ThisSpellToLibrary { .. }
        | Effect::ThisSpellTo { .. } => Polarity::Neutral,
        Effect::SurveilForResult { then, .. }
        | Effect::RemoveAmongForResult { then, .. }
        | Effect::RemoveChosenForResult { then, .. }
        | Effect::RemoveAllButForResult { then, .. }
        | Effect::RemoveForResult {
            from: card_model::ObjRef::This,
            then,
            ..
        } => effect_polarity(then),
        Effect::RemoveCountersForPower => Polarity::Harm,
        Effect::RemoveForResult { kind, .. } => {
            if harmful(*kind) {
                Polarity::Help
            } else {
                Polarity::Harm
            }
        }
        Effect::RemoveCounters { from, kind, .. } => match from {
            card_model::CounterSubject::Each(_) | card_model::CounterSubject::Players(_) => {
                Polarity::Neutral
            }
            _ if kind.is_some_and(harmful) => Polarity::Help,
            _ => Polarity::Harm,
        },
        Effect::ReturnWithFewerCounters(_)
        | Effect::ReturnFromExileAndDraw(_)
        | Effect::ReturnWithTypeCounters
        | Effect::ReturnWithCounterIf { .. }
        | Effect::ReturnTargetWithCounterIf { .. }
        | Effect::ReturnAurasOnCreatures
        | Effect::ReturnAnimated { .. }
        | Effect::PutDepartedCounters { .. }
        | Effect::PutSourceCounters { .. }
        | Effect::AttachOneEquipment { .. }
        | Effect::AttachNotedEquipment(_)
        | Effect::DoubleCounters { .. }
        | Effect::ChooseColorEvasion { .. }
        | Effect::DoubleCountersAll { .. }
        | Effect::DoublePlayerCounters { .. } => Polarity::Help,
        Effect::Harness
        | Effect::Prepare { prepared: true, .. }
        | Effect::Madness
        | Effect::Miracle => Polarity::Help,
        Effect::Prepare {
            prepared: false, ..
        } => Polarity::Harm,
        Effect::WarpExile { .. } => Polarity::Neutral,
        Effect::ExileThroughType(_) | Effect::OpponentsExileToManaValue(_) => Polarity::Harm,
        Effect::PlayNow { .. }
        | Effect::Suspend { .. }
        | Effect::ExileToPermanents
        | Effect::ExileToManaValue(_)
        | Effect::Cascade
        | Effect::Discover(_)
        | Effect::TargetOwnerDiscovers
        | Effect::DiscoverForTokens { .. } => Polarity::Help,
        // Poison is for an opponent; energy and experience for oneself.
        Effect::PlayerCounters { who, kind, .. } => match (who, *kind == CounterKind::POISON) {
            (card_model::PlayerRef::Target(_), true) => Polarity::Harm,
            (card_model::PlayerRef::Target(_), false) => Polarity::Help,
            _ => Polarity::Neutral,
        },
        Effect::EvolveCounter => Polarity::Help,
        Effect::PutCounters { kind, .. } => match kind {
            CounterKind::PlusOne
            | CounterKind::Stat {
                subtract: false, ..
            } => Polarity::Help,
            CounterKind::MinusOne | CounterKind::Stat { subtract: true, .. } => Polarity::Harm,
            // A charge counter on your own artifact, a lore counter on your Saga.
            CounterKind::Named(_) => Polarity::Help,
        },
        Effect::ApplyUntil { effects, .. } | Effect::Apply { effects, .. } => {
            continuous_polarity(effects)
        }
        // What it does is in abilities written elsewhere on the card: no preference.
        Effect::Lasting { .. }
        | Effect::DelayedTrigger { .. }
        | Effect::ChangeDayNight(_)
        | Effect::Emblem { .. }
        | Effect::EachOpponentEmblem { .. }
        | Effect::TargetOpponentEmblem { .. }
        | Effect::GainTargetActivations
        | Effect::GainCastActivations
        | Effect::SacrificeUnlessEnergy
        | Effect::SacrificeIt { .. } => Polarity::Neutral,
        Effect::Amass { .. }
        | Effect::EmpowerJace { .. }
        | Effect::DrawUpTo { .. }
        | Effect::Shuffle { .. }
        | Effect::LinkedOthersToGraveyards
        | Effect::LinkedToGraveyards
        | Effect::LinkedToHands
        | Effect::ReturnWithLinkedCards
        | Effect::LinkedGroupToHands
        | Effect::ShuffleSourceAndGraveyard
        | Effect::Venture
        | Effect::DungeonAction(_)
        | Effect::VentureUndercity
        | Effect::ExileExceptChosenColors
        | Effect::ReturnFaceDownForest { .. }
        | Effect::RestartWithLinkedPermanents
        | Effect::ReturnThisCardFaceDown
        | Effect::TakeInitiative { .. }
        | Effect::ReturnThenShuffleNonlands
        | Effect::ShuffleTargetPlayersCards
        | Effect::RandomMissingCounter(_)
        | Effect::PutChosenCounter { .. }
        | Effect::AddExistingCounter { .. }
        | Effect::AdjustCounters { .. }
        | Effect::AdjustTargetCounter(_)
        | Effect::ShuffleHandAndGraveyard { .. }
        | Effect::ChangeTargets { .. }
        | Effect::RedirectToSource { .. }
        | Effect::OfferSpellCopies
        | Effect::CopyControlledStack { .. }
        | Effect::CopySpellTargetingSource
        | Effect::CopySpellWithHaste
        | Effect::CopyTargetedSpells
        | Effect::CopySpellForEach { .. }
        | Effect::CopySpell { .. }
        | Effect::EachMayPutLand
        | Effect::OfferTargetExileForLands
        | Effect::DigUntil { .. } => Polarity::Neutral,
        Effect::TurnFaceUp { .. }
        | Effect::TurnFaceDown { .. }
        | Effect::ChooseForKeywords { .. }
        | Effect::ChooseWeakerAttackerForKeywords(_)
        | Effect::Bolster(_)
        | Effect::ChooseCounterRecipient { .. }
        | Effect::ChooseCounterRecipients { .. }
        | Effect::DistributeCounters { .. }
        | Effect::DistributeDepartedCounters(_)
        | Effect::ChooseCountersFromExile { .. }
        | Effect::ChooseTurnUp { .. }
        | Effect::OpponentsCreateCopies { .. }
        | Effect::ChangeTypeWord { .. }
        | Effect::Transform { .. }
        | Effect::TransformAny(_)
        | Effect::TransformMatching { .. } => Polarity::Neutral,
        Effect::EachTarget(inner)
        | Effect::TapForX { paid: inner, .. }
        | Effect::May(inner)
        | Effect::ReturnOneDealer(inner)
        | Effect::PayTargetEnergy(inner)
        | Effect::CantBeRegenerated(inner) => effect_polarity(inner),
        // A regeneration shield is for one's own permanent.
        Effect::Regenerate { .. } | Effect::RegenerateAll(_) => Polarity::Help,
        // CR 701.15: an opponent's creature made to attack someone else.
        Effect::Goad { .. } | Effect::RequireBlock { .. } => Polarity::Harm,
        Effect::Suspect { .. } | Effect::GoadSuspected | Effect::GainGoadedOrSuspected => {
            Polarity::Neutral
        }
        // CR 702.26b: out of harm's way (and out of the game) until its controller's next
        // untap step: mostly for one's own permanent (Teferi's Protection), but it is also
        // removal for a turn. Neither, then.
        Effect::PhaseOut { .. }
        | Effect::PhaseUntilSourceLeaves { .. }
        | Effect::ChangeDoor { .. } => Polarity::Neutral,
        // What happens either way: paying, or not paying.
        Effect::Pay { paid, unpaid, .. } => match effect_polarity(unpaid) {
            Polarity::Neutral => effect_polarity(paid),
            p => p,
        },
        Effect::Together(v) => v.first().map_or(Polarity::Neutral, effect_polarity),
        Effect::BecomeMonarch { .. }
        | Effect::GainLife { .. }
        | Effect::AddMana { .. }
        | Effect::ChooseManaFor { .. }
        | Effect::AddManaOf { .. }
        | Effect::ReturnAttachedToHost
        | Effect::ReturnWithAttachments
        | Effect::ReturnAuraOnEntrant
        | Effect::ReturnAuraOnTarget
        | Effect::ReturnDepartedAura
        | Effect::ReanimateAura { .. }
        | Effect::PersistentMana(_)
        | Effect::UntilCastLandMana { .. }
        | Effect::GrantCreatureGraveyardCasts(_)
        | Effect::GrantGraveyardPlays { .. }
        | Effect::GrantFlashback { .. }
        | Effect::AddManaCombination { .. }
        | Effect::ReturnToBattlefield { .. }
        | Effect::ReturnForEnergy { .. }
        | Effect::Draw { .. }
        | Effect::WinGame { .. }
        | Effect::EndCombatPhase
        | Effect::EndTurn { .. }
        | Effect::ExtraPhases { .. }
        | Effect::ExtraTurns { .. }
        | Effect::Incubate { .. }
        | Effect::Investigate { .. }
        | Effect::CreateToken { .. }
        | Effect::GoadWhileCounter { .. }
        | Effect::KeepCreatureWithVow { .. }
        | Effect::RevealByType { .. }
        | Effect::LookThenSacrifice { .. }
        | Effect::Parley(_)
        | Effect::RevealPair
        | Effect::LibraryCast(_)
        | Effect::ExileForCast(_)
        | Effect::PeekLandOrHand { .. }
        | Effect::PeekTakeOrLeave { .. }
        | Effect::RevealForMana { .. }
        | Effect::EachMayChoose(_)
        | Effect::AttachToControlledCreature
        | Effect::AttachToAnotherOpponent
        | Effect::KeepSome(_)
        | Effect::PayXLifeToKeep(_)
        | Effect::KeepByType(_)
        | Effect::ExchangeHandTop
        | Effect::TokenWithDepartedCounters { .. }
        | Effect::TokenThenMill { .. }
        | Effect::TokenForExileCost { .. }
        | Effect::BeholdForToken { .. }
        | Effect::BeholdUntapFound(_)
        | Effect::ExileTopForToken { .. }
        | Effect::TokenUnlessSacrifice { .. }
        | Effect::LinkedOwnersManifestDread
        | Effect::LinkedOwnerTokens { .. }
        | Effect::ExileForPowerTokens { .. }
        | Effect::LinkedToBattlefield { .. }
        | Effect::PayToCopyHost { .. }
        | Effect::SearchForExiledCreatures
        | Effect::CloakForExiled
        | Effect::TokensForMoved { .. }
        | Effect::RevealCreaturePerExile
        | Effect::DistributeBenefits { .. }
        | Effect::CreateBlockingToken { .. }
        | Effect::TokenFights { .. }
        | Effect::CreateAuraToken { .. }
        | Effect::LifeRoundsForTokens { .. }
        | Effect::PayEnergyForToken { .. }
        | Effect::CreateSizedToken { .. }
        | Effect::CreateTappedToken { .. }
        | Effect::CreateAttackingToken { .. }
        | Effect::ExileLinkedPrivateTop
        | Effect::ExileOpponentsTopPrivately
        | Effect::PrivateDig { .. }
        | Effect::SearchExilePlay { .. }
        | Effect::BargainSearch { .. }
        | Effect::NextFlash { .. }
        | Effect::NextCascade { .. }
        | Effect::NextCascadeAndMayPlaneswalk { .. }
        | Effect::NextTapPayment { .. }
        | Effect::ProtectNextSpell { .. }
        | Effect::ProtectSpell { .. }
        | Effect::ReflectNext
        | Effect::PreventNext { .. }
        | Effect::PreventNextCounted { .. } => Polarity::Help,
        // No target to be for or against: these hit everything that matches.
        Effect::EachPlayer(_)
        | Effect::FlipForLife
        | Effect::GoadForPower
        | Effect::GoadCreatures(_)
        | Effect::GoadAll(_)
        | Effect::PhaseOutAll(_)
        | Effect::UntapAndPhaseUntilSourceLeaves { .. }
        | Effect::DestroyStronger { .. }
        | Effect::DestroyCreaturesByStat(_)
        | Effect::DestroyWeaker
        | Effect::DestroyAll(_)
        | Effect::DestroyRandomFromOpponents(_)
        | Effect::DestroyOnTails(_)
        | Effect::DestroyByCombatHistory(_)
        | Effect::DestroyMatching { .. }
        | Effect::GiveControlToTriggeringPlayer
        | Effect::LendToTriggeringPlayer
        | Effect::DragonCountersByColor
        | Effect::TakeFromNeighbor
        | Effect::GiveControlToNeighbor { .. }
        | Effect::BorrowOpponentCreatures { .. }
        | Effect::GainTargetPlayersCreatures(_)
        | Effect::GiveTargetPermanent
        | Effect::GiveControlToTarget(_)
        | Effect::UnattachAndGrant(_)
        | Effect::LendEquippedCreature
        | Effect::TriggeringPlayerPutsCounters { .. }
        | Effect::ChooseOpponent(_)
        | Effect::DamageRandomOpponentOrWalker(_)
        | Effect::DamageChosenCreatureOrPlayer(_)
        | Effect::ExtraLoyaltyUses(_)
        | Effect::RecoverRandomGraveyard
        | Effect::ReturnAllWithChanges { .. }
        | Effect::ReturnDestroyedCreatures { .. }
        | Effect::ReturnDestroyedTargets
        | Effect::PutMilledPermanent(_)
        | Effect::PutMilledPermanents { .. }
        | Effect::PutAnyMilledTapped(_)
        | Effect::RecoverAnyMilled(_)
        | Effect::RecoverAllMilled(_)
        | Effect::RecoverMilled { .. }
        | Effect::PayForDrawn { .. }
        | Effect::PhaseOutCreatures(_)
        | Effect::ConniveConvokers
        | Effect::ConniveThenPhase
        | Effect::Recruit
        | Effect::ReturnOpponentsGreatestManaCreatures
        | Effect::OpponentsExileStrongest
        | Effect::DamageByExiledPower
        | Effect::ChooseCreatureAndModifyOthers { .. }
        | Effect::OpponentsSacrificeStrongest
        | Effect::OpponentsWhoLostLifeSacrificeStrongest
        | Effect::MatchDefenderHandOrPutCreature
        | Effect::DefendingPlayerSacrificesWeakest
        | Effect::TargetedSacrificeStrongest
        | Effect::DrawForEachDrawingOpponent
        | Effect::DrawForCardsDrawn
        | Effect::DrawWithDamageControllers(_)
        | Effect::DrawThenCountOnSource(_)
        | Effect::RingTempts
        | Effect::ExileToHandDamage { .. }
        | Effect::ExileUntilDuplicate
        | Effect::RestrictHighestLifeBlocks { .. }
        | Effect::ForbidDamagedLifeGain { .. }
        | Effect::RestrictDamagedPlayer { .. }
        | Effect::ScaleDamageToRecipient { .. }
        | Effect::ChooseDamageRedirect { .. }
        | Effect::ChooseForCombat { .. }
        | Effect::DamageOpponentsAndGain(_)
        | Effect::EachMayDrawExceptCaster
        | Effect::EachMayDrawAndGain { .. }
        | Effect::AttackRolls { .. }
        | Effect::EachMayDrawWithRestriction { .. }
        | Effect::EachMayDiscardToDraw { .. }
        | Effect::EachMayRedrawByCommanderValue
        | Effect::EachMayRedraw { .. }
        | Effect::EachMayRedrawAndDamage { .. }
        | Effect::MayReturnSharingPermanentType
        | Effect::ChooseSweepNumber { .. }
        | Effect::FriendOrFoe(_)
        | Effect::SecretNumbers { .. }
        | Effect::DiscardUpTo { .. }
        | Effect::IncreaseSpeed
        | Effect::MeldAttacking(_)
        | Effect::Meld { .. }
        | Effect::RepeatTokenMill { .. }
        | Effect::RepeatExileReturn
        | Effect::ExchangeArtifact
        | Effect::RepeatLandDraw { .. }
        | Effect::RepeatLook { .. }
        | Effect::RepeatExileCast { .. }
        | Effect::RepeatRevealLoss
        | Effect::ExileThenRevealNamed(_)
        | Effect::SearchNamedCards(_)
        | Effect::SearchNamedAndDraw(_)
        | Effect::SearchGraveyardName
        | Effect::OfferTokens { .. }
        | Effect::OfferLandSearch
        | Effect::SearchWhileBehind(_)
        | Effect::MillEach(_)
        | Effect::CastDefeated
        | Effect::VillainousExile { .. }
        | Effect::VillainousChoice(_)
        | Effect::CastExiledNonlands
        | Effect::CastOpponentsExiledNonlands
        | Effect::CastOtherExiled(_)
        | Effect::PayToLook
        | Effect::PayForLifeGainDraw
        | Effect::PayManaForDraw(_)
        | Effect::OfferTopForDamage
        | Effect::OpponentsPayLifeToExileTop
        | Effect::PayLifeForDraw
        | Effect::ReturnToCommand { .. }
        | Effect::DamagePlayerAndPermanents { .. }
        | Effect::DamageByEach { .. }
        | Effect::EachCreatureDamagesController(_)
        | Effect::DamageEach { .. }
        | Effect::ApplyWithSharedType(_)
        | Effect::ApplyWithinTargetPower(_)
        | Effect::ApplyAll { .. }
        | Effect::ApplyControlled { .. }
        | Effect::ApplyAllUntil { .. }
        | Effect::SourceControlLasting { .. }
        | Effect::CombatLasting { .. }
        | Effect::RepeatMillForColor { .. }
        | Effect::Mill { .. }
        | Effect::ExileTop { .. }
        | Effect::ChooseExiledForPlay
        | Effect::RevealHandOrTop
        | Effect::PutOneExiledLand
        | Effect::PutExiledPermanents(_)
        | Effect::RandomLinkedEntry
        | Effect::PutLinkedCreature
        | Effect::PutLinkedCreatureWithCounters { .. }
        | Effect::PutExiledLands { .. }
        | Effect::SearchExileRest { .. }
        | Effect::ExileBottom { .. }
        | Effect::ExileCorruptedTops
        | Effect::ExileHandsFaceDown
        | Effect::ExileTopFaceDown
        | Effect::ExileDamagedTop
        | Effect::MeasureExcess { .. }
        | Effect::SetX(_)
        | Effect::ChooseCommanderManaValue
        | Effect::JoinForces
        | Effect::CopyOtherSpellTarget
        | Effect::ExileLibrariesFaceDown { .. }
        | Effect::ExchangeAndRetargetSpell
        | Effect::ExchangeSpellAndCreature
        | Effect::GainAndRetargetSpell { .. }
        | Effect::GainCopyAndReselectSpell
        | Effect::OwnerCastNoted { .. }
        | Effect::RestrictReturnedName { .. }
        | Effect::ReplaceNextDraw { .. }
        | Effect::PlayerLasting { .. }
        | Effect::PlotNoted
        | Effect::ReturnChosenTypes
        | Effect::SacrificeAndReturn
        | Effect::ExchangeLifeWithStat { .. }
        | Effect::ExchangeLifeTotals(_)
        | Effect::SetLife { .. }
        | Effect::OpponentsChoose(_)
        | Effect::NoteActivationMana
        | Effect::DiscardOrSacrificeToDraw { .. }
        | Effect::Unattach { .. }
        | Effect::RevealDrawForAttacker
        | Effect::RevealDrawRemoveCounters(_)
        | Effect::CounterStack { .. }
        | Effect::CounterUnlessEachPaid(_)
        | Effect::ExileOtherSpells
        | Effect::SacrificeToTap { .. }
        | Effect::AttackRandomNewOpponent
        | Effect::Choose(_) => Polarity::Neutral,
    }
}

fn continuous_polarity(effects: &[ContinuousEffect]) -> Polarity {
    for e in effects {
        match e {
            ContinuousEffect::OwnerControl => return Polarity::Neutral,
            ContinuousEffect::GainControl
            | ContinuousEffect::LoseAllAbilities
            | ContinuousEffect::LoseKeywords(_)
            | ContinuousEffect::LoseLandwalk
            | ContinuousEffect::LoseProtection
            | ContinuousEffect::LoseWard
            | ContinuousEffect::CantHaveKeywords(_) => return Polarity::Harm,
            ContinuousEffect::SetPT(p, t) => {
                return if *p + *t <= 2 {
                    Polarity::Harm
                } else {
                    Polarity::Help
                };
            }
            ContinuousEffect::ModifyPT(p, t)
            | ContinuousEffect::ModifyEach {
                power: p,
                toughness: t,
                ..
            } => {
                return if *p + *t < 0 {
                    Polarity::Harm
                } else {
                    Polarity::Help
                };
            }
            ContinuousEffect::DoublePT { .. } | ContinuousEffect::TriplePT { .. } => {
                return Polarity::Help;
            }
            ContinuousEffect::ModifyByControllerCounters { negative, .. } => {
                return if *negative {
                    Polarity::Harm
                } else {
                    Polarity::Help
                };
            }
            ContinuousEffect::ModifyPTBy { power, toughness } => {
                return if power.negative || toughness.negative {
                    Polarity::Harm
                } else {
                    Polarity::Help
                };
            }
            ContinuousEffect::AddKeywords(_)
            | ContinuousEffect::ChosenKeywordPair(_)
            | ContinuousEffect::HexproofFromOwnColors
            | ContinuousEffect::ProtectionOutsideIdentity
            | ContinuousEffect::ProtectionKeepingAuras
            | ContinuousEffect::ProtectionFromControlledColors
            | ContinuousEffect::ProtectionKeepingAttachments
            | ContinuousEffect::AuraProtection(_)
            | ContinuousEffect::AddTypes { .. }
            | ContinuousEffect::AddAllCreatureTypes
            | ContinuousEffect::FixedActivations(_)
            | ContinuousEffect::GainTopActivated(_)
            | ContinuousEffect::GainCraftActivated
            | ContinuousEffect::GainCraftKeywords(_)
            | ContinuousEffect::GainLinkedActivated(_)
            | ContinuousEffect::GainActivated { .. }
            | ContinuousEffect::GrantAbilities(_) => {
                return Polarity::Help;
            }
            ContinuousEffect::SetColors(_)
            | ContinuousEffect::AddChosenColor
            | ContinuousEffect::SetChosenColor
            | ContinuousEffect::AddColors(_)
            | ContinuousEffect::SwitchPT
            | ContinuousEffect::SetPTBy { .. }
            | ContinuousEffect::SetCraftPower
            | ContinuousEffect::SetTypes { .. }
            | ContinuousEffect::RemoveSubtypes(_)
            | ContinuousEffect::SetChosenLandType
            | ContinuousEffect::SetLandTypes(_)
            | ContinuousEffect::MakeLegendary
            | ContinuousEffect::LoseLegendary
            | ContinuousEffect::LoseSnow
            | ContinuousEffect::RemoveTypes(_)
            | ContinuousEffect::AddChosenType
            | ContinuousEffect::AddLinkedCreatureTypes
            | ContinuousEffect::SetLinkedBase
            | ContinuousEffect::LoseCreatureTypes
            | ContinuousEffect::LoseGraveyardEnchant
            | ContinuousEffect::SetAttachedName
            | ContinuousEffect::SetAttachedCreatureType
            | ContinuousEffect::SetName(_)
            | ContinuousEffect::SetBaseEqual(_)
            | ContinuousEffect::SetBaseStat { .. }
            | ContinuousEffect::SetBasePT { .. } => {}
        }
    }
    Polarity::Neutral
}

fn kw_value(k: Keyword) -> i64 {
    match k {
        Keyword::DoubleStrike => 4,
        Keyword::Flying | Keyword::Deathtouch => 3,
        Keyword::FirstStrike | Keyword::Trample | Keyword::Lifelink | Keyword::Menace => 2,
        Keyword::Indestructible => 4,
        Keyword::Hexproof | Keyword::Shroud => 2,
        Keyword::HexproofFrom(_) | Keyword::HexproofFromAbilities => 1,
        Keyword::Fear
        | Keyword::Intimidate
        | Keyword::Landwalk(_)
        | Keyword::LandwalkWith(_)
        | Keyword::Shadow
        | Keyword::Horsemanship
        | Keyword::Skulk => 2,
        Keyword::Vigilance
        | Keyword::Haste
        | Keyword::Reach
        | Keyword::Flash
        | Keyword::Flanking => 1,
        Keyword::Changeling
        | Keyword::Devoid
        | Keyword::SplitSecond
        | Keyword::Retrace
        | Keyword::Ascend
        | Keyword::Storied
        | Keyword::StartYourEngines
        | Keyword::Convoke
        | Keyword::Improvise
        | Keyword::Delve
        | Keyword::Daybound
        | Keyword::Nightbound => 0,
        Keyword::Infect | Keyword::Toxic(_) => 2,
        Keyword::Wither => 1,
        Keyword::Defender => -1,
        Keyword::Protection(card_model::Quality::Everything) => 4,
        Keyword::Protection(_) => 2,
        Keyword::Dredge(_) => 0,
        Keyword::Phasing => -1,
        Keyword::Decayed => -2,
    }
}

/// A rough value of a permanent (higher = more important).
/// Which of several replacement effects on one event the affected player applies first
/// (CR 616.1; lower first). Tokens and +1/+1 counters are good to have: add before
/// multiplying, shrink last. Damage and -1/-1 counters are bad: prevent, shrink and
/// multiply before adding (D-073).
fn replacement_rank(a: &AbilityDef) -> u8 {
    use card_model::{Calc, Replaces};
    let AbilityDef::Replacement { replaces, with } = a else {
        return 5;
    };
    // CR 616.1. Prefer to apply an untapped entry last.
    if *with == ReplaceWith::EntersUntapped {
        return 6;
    }
    let good = match replaces {
        // Take a win immediately. Let an opponent take a draw
        // before doubling it for them if both would apply.
        Replaces::Draw(_) => {
            return match with {
                ReplaceWith::WinGame => 0,
                ReplaceWith::DrawForYou(1) => 1,
                _ => 2,
            };
        }
        Replaces::Tokens { .. }
        | Replaces::CreateTokens
        | Replaces::GainLife(_)
        | Replaces::GainLifeAtMost(_) => Some(true),
        Replaces::Counters { kind, .. } => Some(*kind != Some(CounterKind::MinusOne)),
        Replaces::PutCountersOnYourPermanents => Some(true),
        Replaces::Damage { .. } => Some(false),
        _ => None,
    };
    // 0 adds, 1 multiplies, 2 anything else, 3 shrinks, 4 prevents.
    let kind = match with {
        ReplaceWith::Scale(Calc::Plus(_)) | ReplaceWith::AddTokens { .. } => 0,
        ReplaceWith::Scale(Calc::Times(_)) | ReplaceWith::Twice => 1,
        ReplaceWith::Scale(
            Calc::Minus(_)
            | Calc::HalfDown
            | Calc::HalfUp
            | Calc::ThirdUp
            | Calc::AtMost(_)
            | Calc::From(_),
        ) => 3,
        ReplaceWith::Prevent | ReplaceWith::PreventWithFullParty => 4,
        _ => 2,
    };
    match good {
        Some(true) => kind,
        Some(false) => 4 - kind,
        None => 2,
    }
}

fn value(o: &ObjectView) -> i64 {
    let p = i64::from(o.power.unwrap_or(0));
    let t = i64::from(o.toughness.unwrap_or(0));
    let kw: i64 = o.keywords.iter().map(|k| kw_value(*k)).sum();
    let base = if o.card_types.contains(&CardType::Creature) {
        3 * p + 2 * t + kw
    } else if o.card_types.contains(&CardType::Planeswalker) {
        // A planeswalker is worth about a card's mana plus what its loyalty can still do.
        i64::from(o.mana_value) * 3 + 2 * loyalty(o)
    } else {
        i64::from(o.mana_value) * 2
    };
    base + i64::from(o.mana_value) + if o.is_commander { 6 } else { 0 }
}

/// A planeswalker's loyalty (CR 306.5c): its loyalty counters.
fn loyalty(o: &ObjectView) -> i64 {
    o.counters
        .iter()
        .find(|(k, _)| *k == card_model::CounterKind::LOYALTY)
        .map_or(0, |(_, n)| i64::from(*n))
}

fn defense(o: &ObjectView) -> i64 {
    o.counters
        .iter()
        .find(|(kind, _)| *kind == card_model::CounterKind::DEFENSE)
        .map_or(0, |(_, n)| i64::from(*n))
}

fn is_planeswalker(o: &ObjectView) -> bool {
    o.card_types.contains(&CardType::Planeswalker)
}

fn has(o: &ObjectView, k: Keyword) -> bool {
    o.keywords.contains(&k)
}

/// The poison counters its combat damage to a player gives (CR 702.90b infect, 702.164c
/// toxic).
fn poison_of(o: &ObjectView) -> i64 {
    if o.combat_damage_override == Some(0) {
        return 0;
    }
    let infect = if has(o, Keyword::Infect) { power(o) } else { 0 };
    infect + i64::from(Keyword::total_toxic(&o.keywords))
}

/// The life its damage to a player takes (none with infect, CR 120.3b).
fn life_power(o: &ObjectView) -> i64 {
    if has(o, Keyword::Infect) { 0 } else { power(o) }
}

/// The poison counters `p` has (CR 122.1f).
fn poison(v: &PlayerView, p: PlayerId) -> i64 {
    v.players[p.index()]
        .counters
        .iter()
        .find(|(k, _)| *k == CounterKind::POISON)
        .map_or(0, |(_, n)| i64::from(*n))
}

/// The amount available to assign in combat (CR 510.1a).
fn power(o: &ObjectView) -> i64 {
    o.combat_damage_override
        .map_or_else(|| i64::from(o.power.unwrap_or(0)).max(0), i64::from)
}

fn lethal_touch(o: &ObjectView) -> bool {
    o.combat_damage_override != Some(0) && has(o, Keyword::Deathtouch)
}

/// Damage still needed to destroy `o` (CR 704.5g); for a planeswalker that isn't a creature,
/// its loyalty (CR 120.3c, 704.5i).
fn remaining_toughness(o: &ObjectView) -> i64 {
    if o.card_types.contains(&CardType::Battle) {
        return defense(o);
    }
    if is_planeswalker(o) && !o.card_types.contains(&CardType::Creature) {
        return loyalty(o);
    }
    (i64::from(o.toughness.unwrap_or(0)) - i64::from(o.damage_marked)).max(0)
}

#[derive(Debug)]
pub struct HeuristicAgent {
    catalog: Arc<CardCatalog>,
    fallback: RandomAgent,
    /// The plan for the current combat's blocks: blocker → attacker.
    block_plan: BTreeMap<ObjectId, ObjectId>,
    block_key: Option<(u32, Vec<ObjectId>)>,
    /// The blockers already asked about in this combat. Being asked about one again means
    /// the declaration was illegal (a planned block wasn't possible, leaving a creature
    /// with menace blocked by one) and must be made anew.
    block_asked: Vec<ObjectId>,
    /// The plan for the current combat's attacks: attacker → defending player, and the
    /// planeswalker of theirs it attacks, if it attacks one.
    attack_plan: BTreeMap<ObjectId, (PlayerId, Option<ObjectId>)>,
    attack_key: Option<u32>,
    /// The modes chosen for the spell currently being cast (targets come next).
    last_modes: Vec<u8>,
    /// How often each ability was activated this turn (`ability_turn`). An ability that
    /// costs nothing would otherwise be activated every time this player has priority.
    ability_uses: BTreeMap<(ObjectId, card_model::AbilityId), u8>,
    ability_turn: u32,
    /// How often this agent did something other than pass when it had priority this turn
    /// (`ability_turn`).
    actions_this_turn: u32,
}

/// How many times the heuristic agent activates one ability in a turn.
const ABILITY_USES_PER_TURN: u8 = 3;

/// How many times the heuristic agent acts with priority in one turn before it only
/// passes. A loop it could repeat for ever (cast a creature that untaps its lands, return
/// it to hand, cast it again: every time a new object, so `ABILITY_USES_PER_TURN` doesn't
/// see it) is the player's to end (CR 733.1b, 104.4b: an optional loop isn't a draw); an
/// agent's budget is a count (invariant 7).
const ACTIONS_PER_TURN: u32 = 200;

impl HeuristicAgent {
    pub fn new(seed: u64, catalog: Arc<CardCatalog>) -> Self {
        HeuristicAgent {
            catalog,
            fallback: RandomAgent::new(seed),
            block_plan: BTreeMap::new(),
            block_key: None,
            block_asked: Vec::new(),
            attack_plan: BTreeMap::new(),
            attack_key: None,
            last_modes: Vec::new(),
            ability_uses: BTreeMap::new(),
            ability_turn: 0,
            actions_this_turn: 0,
        }
    }

    /// The player it plays. A view that is no player's (a spectator's, a replay's) is a
    /// mistake by whoever handed it over: it fails loudly rather than play as anyone.
    fn me(v: &PlayerView) -> PlayerId {
        v.viewer()
            .unwrap_or_else(|| panic!("the heuristic agent was handed a {:?} view", v.seat))
    }

    fn opponents(v: &PlayerView) -> Vec<PlayerId> {
        v.players
            .iter()
            .filter(|p| p.id != Self::me(v) && !p.has_lost)
            .map(|p| p.id)
            .collect()
    }

    fn find(v: &PlayerView, id: ObjectId) -> Option<&ObjectView> {
        v.hand
            .iter()
            .chain(&v.battlefield)
            .chain(&v.command)
            .chain(&v.exile)
            .chain(v.players.iter().flat_map(|p| &p.graveyard))
            .chain(v.players.iter().filter_map(|p| p.hand.as_ref()).flatten())
            // The top card of a library this player may see (CR 401.5).
            .chain(v.players.iter().filter_map(|p| p.library_top.as_ref()))
            // Cards the pending decision lets this player look at (a library search…).
            .chain(&v.revealed)
            .find(|o| o.id == id)
    }

    fn creatures_of(v: &PlayerView, p: PlayerId) -> impl Iterator<Item = &ObjectView> {
        v.battlefield
            .iter()
            .filter(move |o| o.controller == p && o.card_types.contains(&CardType::Creature))
    }

    fn life(v: &PlayerView, p: PlayerId) -> i64 {
        i64::from(v.players[p.index()].life)
    }

    /// Threat assessment T(q) (spec §9): board power aimed at everyone + how close q is to
    /// winning.
    fn threat(v: &PlayerView, q: PlayerId) -> i64 {
        let board: i64 = Self::creatures_of(v, q).map(value).sum();
        board + Self::life(v, q) / 2 + v.players[q.index()].hand_size as i64
    }

    /// Commander damage `victim` has taken from commander card `attacker`.
    fn commander_damage_taken(v: &PlayerView, victim: PlayerId, attacker: &ObjectView) -> i64 {
        v.players[victim.index()]
            .commander_damage
            .iter()
            .find(|(c, _)| *c == attacker.card_instance)
            .map_or(0, |(_, n)| i64::from(*n))
    }

    // --- Spells -----------------------------------------------------------------------------

    /// The body of the spell or ability currently being put on the stack (the top object).
    fn top_body(&self, v: &PlayerView) -> Option<Body> {
        let top = v.stack.last()?;
        // The face of the spell that is up (CR 712.6e).
        let def = self.catalog.get(self.catalog.face(top.card, top.face));
        match top.ability {
            None => def.spell_ability().cloned().or_else(|| {
                def.enchant().map(|f| {
                    let effects: Vec<ContinuousEffect> = def
                        .abilities
                        .iter()
                        .find_map(|a| match a {
                            AbilityDef::Static { effects, .. } => Some(effects.clone()),
                            _ => None,
                        })
                        .unwrap_or_default();
                    Body::Effect(card_model::Mode {
                        targets: vec![f],
                        groups: Vec::new(),
                        effect: Effect::Apply {
                            what: card_model::ObjRef::Target(0),
                            effects,
                            until_end_of_turn: false,
                        },
                    })
                })
            }),
            Some(a) => match self.catalog.ability(a) {
                AbilityDef::Activated { body, .. } | AbilityDef::Triggered { body, .. } => {
                    Some(body.clone())
                }
                _ => None,
            },
        }
    }

    /// D-133. A target chosen to deal damage wants strength. The second
    /// target is the opponent's, even if the first instruction was a pump.
    /// The two interchangeable slots of "two target creatures" can both
    /// be opponents' creatures.
    fn mode_polarity(m: &card_model::Mode, slot: u8) -> Polarity {
        use card_model::{DamageBy, ObjRef, TargetRef};
        fn pair(e: &Effect) -> Option<(u8, u8)> {
            match e {
                Effect::Fight {
                    first: ObjRef::Target(i),
                    second: ObjRef::Target(j),
                }
                | Effect::DealDamage {
                    by: DamageBy::Target(i) | DamageBy::TramplingTarget(i),
                    to: TargetRef::Target(j),
                    ..
                } if i != j => Some((*i, *j)),
                Effect::ExileUntilTargetLeaves => Some((1, 0)),
                Effect::Seq(v) => v.iter().find_map(pair),
                Effect::May(inner)
                | Effect::IfDone { then: inner, .. }
                | Effect::If { then: inner, .. } => pair(inner),
                _ => None,
            }
        }
        if let Some(d) = m.group_of(slot as usize).and_then(|g| g.division) {
            return effect_polarity(&d.kind.share(slot, d.total));
        }
        if let Some((source, recipient)) = pair(&m.effect) {
            if source == slot && m.group_of(slot as usize).is_none() {
                return Polarity::Help;
            }
            if recipient == slot {
                return Polarity::Harm;
            }
        }
        effect_polarity(&m.effect)
    }

    /// How good it is to point a `polarity` effect (dealing `dmg` damage, if any) at `t`.
    fn target_score(v: &PlayerView, t: &Target, polarity: Polarity, dmg: i64) -> i64 {
        let me = Self::me(v);
        match (t, polarity) {
            (Target::Player(q), Polarity::Harm) if *q != me => {
                let lethal = if dmg > 0 && Self::life(v, *q) <= dmg {
                    10_000
                } else {
                    0
                };
                lethal + Self::threat(v, *q) / 4
            }
            (Target::Player(q), Polarity::Help) if *q == me => 5,
            (Target::Object(id), _) => match Self::find(v, *id) {
                Some(o) => {
                    let mine = o.controller == me;
                    match polarity {
                        Polarity::Harm if !mine => {
                            let kills = dmg > 0 && remaining_toughness(o) <= dmg;
                            value(o) + if kills || dmg == 0 { 20 } else { -15 }
                        }
                        Polarity::Help if mine => value(o),
                        Polarity::TapOrUntap if mine == o.tapped => value(o),
                        _ => -1_000,
                    }
                }
                // A spell on the stack (counterspells).
                None => match v.stack.iter().find(|s| s.id == *id) {
                    Some(s) if s.controller != me && polarity == Polarity::Harm => 10,
                    _ => -1_000,
                },
            },
            _ => -1_000,
        }
    }

    fn damage_of(body: &Body, mode: u8) -> i64 {
        fn walk(e: &Effect) -> i64 {
            match e {
                Effect::UnattachedDamageAndReturn(n) => i64::from(*n),
                Effect::DealDamage { amount, .. } => match amount {
                    card_model::Amount::Fixed(n) => i64::from(*n),
                    _ => 2,
                },
                Effect::Seq(v) => v.iter().map(walk).max().unwrap_or(0),
                _ => 0,
            }
        }
        body.modes().get(mode as usize).map_or(0, |m| {
            m.groups
                .iter()
                .filter_map(|g| g.division)
                .filter(|d| d.kind == card_model::DivisionKind::Damage)
                .map(|d| i64::from(d.total))
                .fold(walk(&m.effect), i64::max)
        })
    }

    /// The best a spell/ability could do now, judged by its best target (or 0/positive for
    /// untargeted effects). Negative = don't.
    fn spell_score(
        &self,
        v: &PlayerView,
        card: card_model::CardDefId,
        ability: Option<card_model::AbilityId>,
    ) -> i64 {
        let def = self.catalog.get(card);
        let body = match ability {
            Some(a) => match self.catalog.ability(a) {
                AbilityDef::Activated { body, .. } => Some(body.clone()),
                _ => None,
            },
            None => def.spell_ability().cloned(),
        };
        let me = Self::me(v);
        let Some(body) = body else {
            // A permanent spell (or Aura).
            if let Some(_f) = def.enchant() {
                let harm = def.abilities.iter().any(|a| {
                    matches!(a, AbilityDef::Static { effects, .. } if continuous_polarity(effects) == Polarity::Harm)
                });
                let theirs = v
                    .battlefield
                    .iter()
                    .filter(|o| o.card_types.contains(&CardType::Creature))
                    .filter(|o| (o.controller != me) == harm)
                    .map(value)
                    .max();
                return theirs.map_or(-1, |b| b + 5);
            }
            return 10 + i64::from(def.mana_cost.as_ref().map_or(0, |m| m.mana_value())) * 5;
        };
        let mut best = -1;
        for (mi, m) in body.modes().iter().enumerate() {
            let pol = Self::mode_polarity(m, 0);
            let dmg = Self::damage_of(&body, mi as u8);
            let s = if m.targets.is_empty() {
                match &m.effect {
                    Effect::DamageEachPlayer { .. } => {
                        // Only if it kills someone and doesn't kill me.
                        let d = dmg.max(3);
                        let kills = Self::opponents(v).iter().any(|q| Self::life(v, *q) <= d);
                        if kills && Self::life(v, me) > d {
                            500
                        } else {
                            -1
                        }
                    }
                    Effect::EachPlayer(card_model::EachPlayerAction::SacrificeCreature(_)) => {
                        let mine = Self::creatures_of(v, me).count();
                        let theirs = Self::opponents(v)
                            .iter()
                            .filter(|q| Self::creatures_of(v, **q).count() > 0)
                            .count();
                        if mine <= 1 && theirs >= 1 { 20 } else { -1 }
                    }
                    Effect::EachPlayer(card_model::EachPlayerAction::Discard(_)) => {
                        if v.hand.len() <= 2 { 10 } else { -1 }
                    }
                    _ => 8,
                }
            } else {
                // Score against every visible target of the first slot.
                let mut cands: Vec<Target> = v
                    .battlefield
                    .iter()
                    .map(|o| Target::Object(o.id))
                    .chain(
                        v.players
                            .iter()
                            .filter(|p| !p.has_lost)
                            .map(|p| Target::Player(p.id)),
                    )
                    .chain(v.stack.iter().map(|s| Target::Object(s.id)))
                    .collect();
                if matches!(
                    m.targets[0],
                    card_model::TargetFilter::Spell
                        | card_model::TargetFilter::SpellMatching(_)
                        | card_model::TargetFilter::Targeting { .. }
                ) {
                    cands.retain(
                        |t| matches!(t, Target::Object(id) if v.stack.iter().any(|s| s.id == *id)),
                    );
                }
                // Roughly what the slot can target, by card type (a planeswalker is no
                // "target creature").
                let types_of = |t: &Target| -> Option<Vec<CardType>> {
                    match t {
                        Target::Object(id) => v
                            .battlefield
                            .iter()
                            .find(|o| o.id == *id)
                            .map(|o| o.card_types.clone()),
                        Target::Player(_) => None,
                    }
                };
                match &m.targets[0] {
                    card_model::TargetFilter::SpellOrPermanent { .. } => cands.retain(|t| matches!(t, Target::Object(id) if types_of(t).is_some() || v.stack.iter().any(|s| s.id==*id && s.ability_of.is_none()))),
                    card_model::TargetFilter::Creature => cands
                        .retain(|t| types_of(t).is_some_and(|ts| ts.contains(&CardType::Creature))),
                    card_model::TargetFilter::AnyTarget => cands.retain(|t| {
                        types_of(t).is_none_or(|ts| {
                            ts.contains(&CardType::Creature) || ts.contains(&CardType::Planeswalker)
                        })
                    }),
                    card_model::TargetFilter::Permanent(sels)
                        if sels.iter().all(|s| !s.types.is_empty()) =>
                    {
                        cands.retain(|t| {
                            types_of(t).is_some_and(|ts| {
                                sels.iter().any(|s| s.types.iter().any(|x| ts.contains(x)))
                            })
                        })
                    }
                    _ => {}
                }
                cands
                    .iter()
                    .map(|t| Self::target_score(v, t, pol, dmg))
                    .max()
                    .unwrap_or(-1)
            };
            best = best.max(s);
        }
        best
    }

    /// D-066: when `me` can make mana by sacrificing other permanents (Ashnod's Altar),
    /// roughly how much mana they have without doing that — so as not to cast a spell by
    /// sacrificing their board. `None` when they have no such ability.
    fn mana_without_sacrifices(&self, v: &PlayerView, me: PlayerId) -> Option<u32> {
        let mine: Vec<&ObjectView> = v
            .battlefield
            .iter()
            .filter(|o| o.controller == me)
            .collect();
        let mana_of = |o: &ObjectView| -> Vec<(card_model::Cost, u32)> {
            self.catalog
                .get(o.card)
                .abilities
                .iter()
                .chain(o.granted.iter().map(|a| self.catalog.ability(*a)))
                .filter_map(|a| match a {
                    AbilityDef::Mana { cost, produce, .. } => Some((cost.clone(), produce.count())),
                    _ => None,
                })
                .collect()
        };
        let altar = mine
            .iter()
            .any(|o| mana_of(o).iter().any(|(cost, _)| cost.sacrifice.is_some()));
        if !altar {
            return None;
        }
        let pool = v
            .players
            .iter()
            .find(|p| p.id == me)
            .map_or(0, |p| p.mana_pool.total());
        let mut n = pool;
        for o in mine.into_iter().filter(|o| !o.tapped) {
            let sick = o.card_types.contains(&CardType::Creature)
                && o.summoning_sick
                && !has(o, Keyword::Haste);
            let best = mana_of(o)
                .iter()
                .filter(|(cost, _)| cost.sacrifice.is_none() && !(cost.tap && sick))
                .map(|(cost, count)| {
                    count.saturating_sub(cost.mana.as_ref().map_or(0, |m| m.mana_value()))
                })
                .max();
            // A land's basic land types give it a mana ability too (CR 305.6).
            n += best.unwrap_or(u32::from(o.card_types.contains(&CardType::Land)));
        }
        Some(n)
    }

    fn priority(&mut self, v: &PlayerView, d: &PendingDecision) -> Response {
        let me = Self::me(v);
        let affordable = self.mana_without_sacrifices(v, me);
        if self.ability_turn != v.turn_number {
            self.ability_turn = v.turn_number;
            self.ability_uses.clear();
            self.actions_this_turn = 0;
        }
        let pass = d.options.iter().position(|o| matches!(o, OptionDesc::Pass));
        if let Some(i) = pass
            && self.actions_this_turn >= ACTIONS_PER_TURN
        {
            return Response::Pick(vec![i]);
        }
        let r = self.priority_action(v, d, me, affordable);
        if pass.is_some_and(|i| r != Response::Pick(vec![i])) {
            self.actions_this_turn += 1;
        }
        r
    }

    fn priority_action(
        &mut self,
        v: &PlayerView,
        d: &PendingDecision,
        me: PlayerId,
        affordable: Option<u32>,
    ) -> Response {
        // 1. Play a land (prefer one that doesn't enter tapped: basics first).
        let lands: Vec<usize> = d
            .options
            .iter()
            .enumerate()
            .filter(|(_, o)| matches!(o, OptionDesc::PlayLand { .. }))
            .map(|(i, _)| i)
            .collect();
        if let Some(&i) = lands.iter().find(|&&i| match &d.options[i] {
            OptionDesc::PlayLand { card } => Self::find(v, *card).is_some_and(|o| {
                self.catalog
                    .get(o.card)
                    .supertypes
                    .contains(&card_model::Supertype::Basic)
            }),
            _ => false,
        }) {
            return Response::Pick(vec![i]);
        }
        if let Some(&i) = lands.first() {
            return Response::Pick(vec![i]);
        }
        // The land face of a modal double-faced card (CR 712.9): while lands are short, or
        // when its other face can't be cast now anyway.
        let my_lands = v
            .battlefield
            .iter()
            .filter(|o| o.controller == me && o.card_types.contains(&CardType::Land))
            .count();
        if let Some(i) = d.options.iter().position(|o| match o {
            OptionDesc::PlayLandFace { card, .. }
            | OptionDesc::ExileChoiceLand { card, .. }
            | OptionDesc::GraveyardPlay {
                card,
                kind: CardType::Land,
                ..
            } => {
                my_lands < 5
                    || !d
                        .options
                        .iter()
                        .any(|x| matches!(x, OptionDesc::CastSpell { card: c } if c == card))
            }
            _ => false,
        }) {
            return Response::Pick(vec![i]);
        }
        // 2. The best spell or ability with a positive score.
        let my_main = v.active == me;
        let mut best: Option<(i64, usize)> = None;
        for (i, o) in d.options.iter().enumerate() {
            let s = match o {
                OptionDesc::CastSpell { card }
                | OptionDesc::CastWithLifeAndDiscard { card, .. }
                | OptionDesc::CastRemovingCounters { card, .. } => {
                    let Some(ov) = Self::find(v, *card) else {
                        continue;
                    };
                    let def = self.catalog.get(ov.card);
                    if affordable.is_some_and(|n| ov.mana_value > n) {
                        continue;
                    }
                    let permanent =
                        !def.has_type(CardType::Instant) && !def.has_type(CardType::Sorcery);
                    // Creatures with flash: on an opponent's turn only when the stack is empty.
                    if permanent && !my_main && !v.stack.is_empty() {
                        continue;
                    }
                    self.spell_score(v, ov.card, None) + if ov.is_commander { 20 } else { 0 }
                }
                // CR 708.5. Evaluate the public 2/2 or the card our
                // seat may inspect. Turning a permanent up is a special
                // action even with another object on the stack.
                OptionDesc::CastFaceDown { how, .. } => self.spell_score(v, how.card(), None),
                OptionDesc::MorphSacrifice { object, .. }
                | OptionDesc::TurnFaceUp { object, .. } => {
                    let Some(card) = Self::find(v, *object).and_then(|o| o.underneath) else {
                        continue;
                    };
                    self.spell_score(v, card, None).max(1)
                }
                // Another face of a modal double-faced card (CR 712.8b), judged as the spell
                // it would be.
                OptionDesc::GraveyardPlay {
                    kind: CardType::Land,
                    ..
                } => continue,
                OptionDesc::ZoneCast {
                    face_down: Some(how),
                    ..
                }
                | OptionDesc::GraveyardPlay {
                    face_down: Some(how),
                    ..
                } => self.spell_score(v, how.card(), None),
                OptionDesc::CastFace { card, face }
                | OptionDesc::ZoneCast {
                    card,
                    face,
                    alt: None,
                    ..
                }
                | OptionDesc::GraveyardPlay {
                    card,
                    face,
                    alt: None,
                    ..
                }
                | OptionDesc::CastJumpStart {
                    card,
                    face,
                    alt: None,
                }
                | OptionDesc::CastRetrace {
                    card,
                    face,
                    alt: None,
                } => {
                    let Some(ov) = Self::find(v, *card) else {
                        continue;
                    };
                    let entry = self.catalog.face(ov.underneath.unwrap_or(ov.card), *face);
                    let def = self.catalog.get(entry);
                    let permanent =
                        !def.has_type(CardType::Instant) && !def.has_type(CardType::Sorcery);
                    if permanent && !my_main && !v.stack.is_empty() {
                        continue;
                    }
                    let score = self.spell_score(v, entry, None);
                    if matches!(
                        o,
                        OptionDesc::CastRetrace { .. } | OptionDesc::CastJumpStart { .. }
                    ) {
                        score.saturating_sub(2)
                    } else {
                        score
                    }
                }
                OptionDesc::TakeCompanion { .. } => {
                    if affordable.is_some_and(|n| n < 3) {
                        continue;
                    }
                    3
                }
                OptionDesc::Foretell { card } => {
                    let Some(ov) = Self::find(v, *card) else {
                        continue;
                    };
                    if affordable.is_some_and(|v| v < 2) {
                        continue;
                    }
                    self.spell_score(v, ov.card, None).saturating_sub(2)
                }
                OptionDesc::UnlockDoor { object, door, cost } => {
                    let Some(ov) = Self::find(v, *object) else {
                        continue;
                    };
                    if affordable.is_some_and(|v| cost.mana_value() > v) {
                        continue;
                    }
                    self.spell_score(v, self.catalog.face(ov.card, door.face()), None)
                }
                OptionDesc::Plot { card, cost } => {
                    let Some(ov) = Self::find(v, *card) else {
                        continue;
                    };
                    if affordable.is_some_and(|v| cost.mana_value() > v) {
                        continue;
                    }
                    self.spell_score(v, ov.card, None).saturating_sub(1)
                }
                // Prefer casting now if possible. Otherwise discount
                // this spell for each upkeep before it can be cast.
                OptionDesc::Suspend { ability, .. } => {
                    let AbilityDef::Suspend { n, mana, .. } = self.catalog.ability(*ability) else {
                        continue;
                    };
                    if affordable.is_some_and(|v| mana.mana_value() > v) {
                        continue;
                    }
                    self.spell_score(v, ability.card, None)
                        .saturating_sub(i64::from(*n))
                }
                // An alternative cost (CR 118.9): taken when it costs no more than mana
                // and life it can spare — never cards from its hand or permanents for
                // nothing — and then preferred: free beats paying, overload beats one
                // target, flashback is a spell from the graveyard.
                OptionDesc::GraveyardPlay {
                    card,
                    face,
                    alt: Some(ability),
                    ..
                }
                | OptionDesc::LimitedCast {
                    card,
                    face,
                    ability,
                    ..
                }
                | OptionDesc::ZoneCast {
                    card,
                    face,
                    alt: Some(ability),
                    ..
                }
                | OptionDesc::CastWith {
                    card,
                    face,
                    ability,
                } => {
                    let Some(ov) = Self::find(v, *card) else {
                        continue;
                    };
                    let AbilityDef::AlternativeCost(alt) = self.catalog.ability(*ability) else {
                        continue;
                    };
                    let c = &alt.cost;
                    let pitches = c.sacrifice.is_some()
                        || c.discard.is_some()
                        || c.exile_from_hand.is_some()
                        || c.exile_permanents.is_some()
                        || c.return_to_hand.is_some()
                        || (c.life > 0 && Self::life(v, me) <= 10 + i64::from(c.life));
                    if pitches {
                        continue;
                    }
                    let entry = self.catalog.face(ov.underneath.unwrap_or(ov.card), *face);
                    let def = self.catalog.get(entry);
                    let permanent =
                        !def.has_type(CardType::Instant) && !def.has_type(CardType::Sorcery);
                    if permanent && !my_main && !v.stack.is_empty() {
                        continue;
                    }
                    let base = self.spell_score(v, entry, None);
                    match &alt.kind {
                        card_model::AltKind::LimitedPrice(price) if !price.life() => base + 30,
                        card_model::AltKind::LimitedPrice(_)
                        | card_model::AltKind::LibraryTopLife
                        | card_model::AltKind::ExileChoice(card_model::ExileChoice::Life)
                        | card_model::AltKind::ResolvingLife
                        | card_model::AltKind::LinkedExileLife => {
                            let life = def
                                .mana_cost
                                .as_ref()
                                .map_or(0, |m| i64::from(m.mana_value()));
                            if life > 0 && Self::life(v, me) <= life + 10 {
                                continue;
                            }
                            base - life
                        }
                        card_model::AltKind::Foretell
                        | card_model::AltKind::Disturb
                        | card_model::AltKind::MoreThanMeetsTheEye => base,
                        card_model::AltKind::Plot { .. } => base + 30,
                        card_model::AltKind::WithoutManaCost(_)
                        | card_model::AltKind::ExileChoice(
                            card_model::ExileChoice::Free
                            | card_model::ExileChoice::LinkedSpell
                            | card_model::ExileChoice::LinkedCard
                            | card_model::ExileChoice::SpellType(_),
                        ) => base + 30,
                        card_model::AltKind::Rather if c.mana.is_none() => base + 30,
                        card_model::AltKind::Rather => base + 5,
                        card_model::AltKind::Bestow { .. } => base,
                        card_model::AltKind::Impending { .. } => base,
                        card_model::AltKind::PermanentEnergyPrice => base,
                        card_model::AltKind::FixedSpellPrice
                        | card_model::AltKind::Spectacle
                        | card_model::AltKind::Mutate
                        | card_model::AltKind::Prowl(_)
                        | card_model::AltKind::Freerunning
                        | card_model::AltKind::Sneak
                        | card_model::AltKind::Emerge(_)
                        | card_model::AltKind::WebSlinging => {
                            let cheaper = c.mana.as_ref().zip(def.mana_cost.as_ref()).is_some_and(
                                |(price, normal)| price.mana_value() < normal.mana_value(),
                            );
                            if cheaper { base + 5 } else { base }
                        }
                        card_model::AltKind::Overload(_) | card_model::AltKind::Cleave(_) => {
                            base + 15
                        }
                        card_model::AltKind::GraveyardExile { .. }
                        | card_model::AltKind::Escape { .. }
                        | card_model::AltKind::Harmonize
                        | card_model::AltKind::Mayhem
                        | card_model::AltKind::Flashback
                        | card_model::AltKind::CommanderReducedFlashback => base - 2,
                        // Dash or blitz only when the creature can attack this
                        // turn. Prefer keeping it if both costs are payable.
                        card_model::AltKind::Dash { .. }
                        | card_model::AltKind::Blitz { .. }
                        | card_model::AltKind::GrantedBlitz { .. } => {
                            if !my_main || v.step != engine_core::turn::Step::PrecombatMain {
                                continue;
                            }
                            base - 2
                        }
                        // Prefer to keep a permanent in play when affordable.
                        card_model::AltKind::Madness { .. }
                        | card_model::AltKind::ReducedMiracle { .. }
                        | card_model::AltKind::Miracle { .. } => base,
                        card_model::AltKind::Warp { .. } => base / 2,
                        // Evoke: only when it can't be cast at all, for what entering does.
                        card_model::AltKind::Evoke => {
                            let castable = d.options.iter().any(
                                |x| matches!(x, OptionDesc::CastSpell { card: c2 } if c2 == card && *face == 0),
                            );
                            if castable {
                                continue;
                            }
                            base / 3
                        }
                    }
                }
                OptionDesc::EquipForZero { source, ability } => {
                    let Some(ov) = Self::find(v, *source) else {
                        continue;
                    };
                    if ov.attached_to.is_some() {
                        continue;
                    }
                    self.spell_score(v, ov.card, Some(*ability)) + 5
                }
                OptionDesc::ActivateAbility { source, ability }
                | OptionDesc::EquipAlternative { source, ability }
                | OptionDesc::TapAlternative { source, ability }
                | OptionDesc::EnergyAlternative { source, ability } => {
                    let used = self.ability_uses.get(&(*source, *ability)).copied();
                    if used.unwrap_or(0) >= ABILITY_USES_PER_TURN {
                        continue;
                    }
                    let mana = match self.catalog.ability(*ability) {
                        a @ AbilityDef::Activated { cost, .. } => {
                            let cost = if matches!(
                                o,
                                OptionDesc::EquipAlternative { .. }
                                    | OptionDesc::TapAlternative { .. }
                                    | OptionDesc::EnergyAlternative { .. }
                            ) {
                                a.activation_alternative().expect("legal alternative")
                            } else {
                                cost
                            };
                            cost.mana.as_ref().map_or(0, |m| m.mana_value())
                        }
                        _ => 0,
                    };
                    if affordable.is_some_and(|n| mana > n) {
                        continue;
                    }
                    let Some(ov) = Self::find(v, *source) else {
                        continue;
                    };
                    let base = self.spell_score(v, ov.card, Some(*ability));
                    match self.catalog.ability(*ability) {
                        // Keep a successful attachment instead of alternating
                        // between two reconfigure activations.
                        AbilityDef::Activated {
                            body:
                                Body::Effect(card_model::Mode {
                                    effect: Effect::Reconfigure { .. },
                                    ..
                                }),
                            ..
                        } if ov.attached_to.is_some() => continue,
                        // CR 701.64. Paying again can be legal,
                        // but does not grant another ability.
                        AbilityDef::Activated {
                            body:
                                Body::Effect(card_model::Mode {
                                    effect: Effect::Harness,
                                    ..
                                }),
                            ..
                        } if ov.harnessed => continue,
                        // Each legal level unlocks lasting abilities.
                        AbilityDef::Activated {
                            only_if: Some(card_model::Condition::ClassLevel { .. }),
                            ..
                        } => 18,
                        // Station (CR 702.184a). Build up to the final
                        // symbol when a creature can contribute now.
                        ability if ability.station_threshold().is_some() => {
                            let threshold = ability.station_threshold().unwrap();
                            let charged = ov
                                .counters
                                .iter()
                                .any(|(k, n)| *k == CounterKind::CHARGE && *n >= threshold);
                            let ready = v.battlefield.iter().any(|o| {
                                o.id != ov.id
                                    && o.controller == me
                                    && !o.tapped
                                    && o.card_types.contains(&CardType::Creature)
                                    && o.power.unwrap_or(0) > 0
                            });
                            if charged || !ready {
                                continue;
                            }
                            8
                        }
                        // A loyalty ability (CR 606): one a turn — a "+" or "0" one unless
                        // it would only hurt; a "−" one when it does something worth it
                        // (kills or removes something) and leaves the planeswalker alive,
                        // or is worth even losing it.
                        AbilityDef::Activated {
                            timing: card_model::Timing::Loyalty,
                            cost,
                            ..
                        } => {
                            if cost.add_counters.is_some() {
                                if base < -50 {
                                    continue;
                                }
                                base.max(0) + 20
                            } else {
                                let spent = cost.remove_counters.map_or(1, |(_, n)| i64::from(n));
                                let survives = spent < loyalty(ov);
                                if base >= 25 && (survives || base >= 80) {
                                    base + 25
                                } else {
                                    continue;
                                }
                            }
                        }
                        _ => base - 5,
                    }
                }
                _ => continue,
            };
            if s > 0 && best.is_none_or(|(b, _)| s > b) {
                best = Some((s, i));
            }
        }
        match best {
            Some((_, i)) => {
                if let OptionDesc::ActivateAbility { source, ability }
                | OptionDesc::EquipAlternative { source, ability }
                | OptionDesc::TapAlternative { source, ability }
                | OptionDesc::EnergyAlternative { source, ability }
                | OptionDesc::EquipForZero { source, ability } = &d.options[i]
                {
                    *self.ability_uses.entry((*source, *ability)).or_insert(0) += 1;
                }
                Response::Pick(vec![i])
            }
            None => Response::Pick(vec![
                d.options
                    .iter()
                    .position(|o| matches!(o, OptionDesc::Pass))
                    .unwrap_or(0),
            ]),
        }
    }

    // --- Combat -----------------------------------------------------------------------------

    fn plan_attacks(&mut self, v: &PlayerView) {
        let me = Self::me(v);
        self.attack_plan.clear();
        let opps = Self::opponents(v);
        let mut mine: Vec<&ObjectView> = Self::creatures_of(v, me)
            .filter(|o| !o.tapped && (!o.summoning_sick || has(o, Keyword::Haste)))
            .collect();
        mine.sort_by_key(|o| -value(o));
        // Crackback: keep a blocker home if opponents' total power threatens our life.
        let opp_power: i64 = opps
            .iter()
            .flat_map(|q| Self::creatures_of(v, *q))
            .map(power)
            .sum();
        let keep_home = Self::life(v, me) <= opp_power;
        let mut kept = false;
        for a in mine {
            let mut best: Option<(i64, (PlayerId, Option<ObjectId>))> = None;
            for &q in &opps {
                let blockers: Vec<&ObjectView> =
                    Self::creatures_of(v, q).filter(|b| !b.tapped).collect();
                let can_block = |b: &&ObjectView| {
                    !has(a, Keyword::Flying) || has(b, Keyword::Flying) || has(b, Keyword::Reach)
                };
                let able: Vec<&&ObjectView> = blockers.iter().filter(|b| can_block(b)).collect();
                let safe_from_blocks = Self::block_group(v, q, a).is_none_or(|n| able.len() < n);
                let killers = able
                    .iter()
                    .filter(|b| power(b) >= remaining_toughness(a) || lethal_touch(b))
                    .count();
                let safe = safe_from_blocks || killers == 0;
                if !safe {
                    continue;
                }
                let mut score = Self::threat(v, q) + power(a) * 10;
                if Self::life(v, q) <= life_power(a) || poison(v, q) + poison_of(a) >= 10 {
                    score += 10_000;
                }
                if a.is_commander && Self::commander_damage_taken(v, q, a) + power(a) >= 21 {
                    score += 10_000;
                }
                if best.is_none_or(|(b, _)| score > b) {
                    best = Some((score, (q, None)));
                }
                // CR 310.9. Prefer defeating our Siege when it is safe.
                // Its protector's board is the one that can block.
                for battle in v.battlefield.iter().filter(|o| {
                    o.controller == me
                        && o.protector == Some(q)
                        && o.card_types.contains(&CardType::Battle)
                }) {
                    let n = defense(battle);
                    if n > 0 && power(a) > 0 {
                        let gain = if power(a) >= n { 180 } else { 50 } + power(a).min(n) * 10;
                        if best.is_none_or(|(b, _)| gain > b) {
                            best = Some((gain, (q, Some(battle.id))));
                        }
                    }
                }
                // CR 506.3: or one of q's planeswalkers — worth it when the attacker can
                // take most of its loyalty, above all when it would kill it (unless hitting
                // the player is better, as when it is lethal).
                for pw in v
                    .battlefield
                    .iter()
                    .filter(|o| o.controller == q && is_planeswalker(o))
                {
                    let l = loyalty(pw);
                    let dealt = power(a).min(l);
                    let kills = power(a) >= l;
                    let pw_score = value(pw) * dealt / l.max(1) * 4
                        + if kills { 40 } else { 0 }
                        + Self::threat(v, q) / 4;
                    if dealt > 0 && best.is_none_or(|(b, _)| pw_score > b) {
                        best = Some((pw_score, (q, Some(pw.id))));
                    }
                }
            }
            if let Some((_, q)) = best {
                if keep_home && !kept && !has(a, Keyword::Vigilance) {
                    kept = true; // the most valuable creature stays home as a blocker
                    continue;
                }
                self.attack_plan.insert(a.id, q);
            }
        }
    }

    fn declare_attacker(&mut self, v: &PlayerView, d: &PendingDecision) -> Response {
        if self.attack_key != Some(v.turn_number) {
            self.attack_key = Some(v.turn_number);
            self.plan_attacks(v);
        }
        let pick = d.options.iter().position(|o| match o {
            OptionDesc::Attack { attacker, defender } => {
                self.attack_plan.get(attacker) == Some(&(*defender, None))
            }
            OptionDesc::AttackBattle {
                attacker,
                battle: planeswalker,
            }
            | OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker,
            } => self
                .attack_plan
                .get(attacker)
                .is_some_and(|(_, pw)| *pw == Some(*planeswalker)),
            _ => false,
        });
        Self::declare(v, d, pick)
    }

    /// The planned answer if it is offered; else "no" if that is; else (a requirement says
    /// it must) the offered choice that obeys most requirements (D-094). The engine offers
    /// only answers that lead to a legal declaration, so any of these is legal.
    fn declare(v: &PlayerView, d: &PendingDecision, pick: Option<usize>) -> Response {
        let min = match d.prim {
            Primitive::PickN { min, .. } => min,
            _ => 0,
        };
        // What attacking this way costs (CR 508.1h, D-099): the plan doesn't count mana, so
        // a taxed attack is left out when staying home is allowed. (Every offered answer is
        // payable; the engine sees to that.)
        let cost = |o: &OptionDesc| {
            v.declaration_rules
                .as_ref()
                .and_then(|p| {
                    p.rules
                        .creatures
                        .iter()
                        .flat_map(|c| &c.choices)
                        .find(|c| c.option == *o)
                })
                .map_or(0, |c| c.cost.saturating_add(c.phyrexian.len() as u32))
        };
        let pick = pick.filter(|&i| min > 0 || cost(&d.options[i]) == 0);
        if pick.is_some() || min == 0 || d.options.is_empty() {
            return Response::Pick(pick.into_iter().collect());
        }
        let obeys = |o: &OptionDesc| {
            v.declaration_rules
                .as_ref()
                .and_then(|p| {
                    p.rules
                        .creatures
                        .iter()
                        .flat_map(|c| &c.choices)
                        .find(|c| c.option == *o)
                })
                .map_or(0, |c| c.obeys)
        };
        let best = (0..d.options.len())
            .max_by_key(|&i| {
                (
                    obeys(&d.options[i]),
                    core::cmp::Reverse(cost(&d.options[i])),
                    core::cmp::Reverse(i),
                )
            })
            .unwrap_or(0);
        Response::Pick(vec![best])
    }

    /// Plan every block for this combat at once (blocks are asked one creature at a time).
    fn plan_blocks(&mut self, v: &PlayerView) {
        let me = Self::me(v);
        self.block_plan.clear();
        let Some(combat) = &v.combat else { return };
        let mut attackers: Vec<&ObjectView> = combat
            .attackers
            .iter()
            .filter(|a| a.defender == me)
            .filter_map(|a| Self::find(v, a.attacker))
            .collect();
        attackers.sort_by_key(|a| -power(a));
        let mut free: Vec<&ObjectView> = Self::creatures_of(v, me).filter(|b| !b.tapped).collect();
        free.sort_by_key(|b| value(b));
        let can_block = |b: &ObjectView, a: &ObjectView| {
            !has(a, Keyword::Flying) || has(b, Keyword::Flying) || has(b, Keyword::Reach)
        };
        let mut blocked: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
        // How much damage gets through if `a` is blocked by blockers with toughness `soak`.
        let through = |a: &ObjectView, soak: i64| -> i64 {
            if has(a, Keyword::Trample) {
                (power(a) - soak).max(0)
            } else {
                0
            }
        };
        let take = |a: &ObjectView,
                    free: &mut Vec<&ObjectView>,
                    blocked: &mut BTreeMap<ObjectId, Vec<ObjectId>>,
                    prefer_survivor: bool|
         -> bool {
            let Some(need) = Self::block_group(v, me, a) else {
                return false;
            };
            let mut chosen: Vec<usize> = Vec::new();
            let order: Vec<usize> = if prefer_survivor {
                // Survivors first, then killers, then the cheapest.
                let mut idx: Vec<usize> = (0..free.len()).collect();
                idx.sort_by_key(|&i| {
                    let b = free[i];
                    let survives = remaining_toughness(b) > power(a) && !lethal_touch(a);
                    (!survives, power(b) < remaining_toughness(a), value(b))
                });
                idx
            } else {
                (0..free.len()).collect()
            };
            for i in order {
                if can_block(free[i], a) {
                    chosen.push(i);
                    if chosen.len() == need {
                        break;
                    }
                }
            }
            if chosen.len() < need {
                return false;
            }
            chosen.sort_unstable();
            for i in chosen.into_iter().rev() {
                let b = free.remove(i);
                blocked.entry(a.id).or_default().push(b.id);
            }
            true
        };
        // 1. Lethal commander damage (CR 903.10a): block it whatever it costs.
        for a in attackers.iter().filter(|a| a.is_commander) {
            if Self::commander_damage_taken(v, me, a) + power(a) >= 21 {
                take(a, &mut free, &mut blocked, true);
            }
        }
        // 1b. Lethal poison (CR 704.5c): block infect and toxic attackers, the most poison
        // first, until fewer than ten would be had.
        let poison_in = |blocked: &BTreeMap<ObjectId, Vec<ObjectId>>| -> i64 {
            attackers
                .iter()
                .filter(|a| !blocked.contains_key(&a.id))
                .map(|a| poison_of(a))
                .sum()
        };
        let mut by_poison: Vec<&&ObjectView> =
            attackers.iter().filter(|a| poison_of(a) > 0).collect();
        by_poison.sort_by_key(|a| core::cmp::Reverse(poison_of(a)));
        for a in by_poison {
            if poison(v, me) + poison_in(&blocked) < 10 {
                break;
            }
            if !blocked.contains_key(&a.id) {
                take(a, &mut free, &mut blocked, true);
            }
        }
        // 2. Lethal damage to life: chump the biggest unblocked attackers until we survive.
        let incoming = |blocked: &BTreeMap<ObjectId, Vec<ObjectId>>| -> i64 {
            attackers
                .iter()
                .map(|a| match blocked.get(&a.id) {
                    None => life_power(a),
                    Some(bs) => {
                        let soak: i64 = bs
                            .iter()
                            .filter_map(|b| Self::find(v, *b))
                            .map(remaining_toughness)
                            .sum();
                        through(a, soak)
                    }
                })
                .sum()
        };
        for a in &attackers {
            if incoming(&blocked) < Self::life(v, me) {
                break;
            }
            if !blocked.contains_key(&a.id) {
                take(a, &mut free, &mut blocked, true);
            }
        }
        // 3. Value blocks: a blocker that survives, or trades with something worth more.
        for a in &attackers {
            if blocked.contains_key(&a.id) || Self::block_group(v, me, a) != Some(1) {
                continue;
            }
            if let Some(i) = free.iter().position(|b| {
                let survives = remaining_toughness(b) > power(a) && !lethal_touch(a);
                let kills = power(b) >= remaining_toughness(a) || lethal_touch(b);
                can_block(b, a) && (survives || (kills && value(b) < value(a)))
            }) {
                let b = free.remove(i);
                blocked.entry(a.id).or_default().push(b.id);
            }
        }
        for (a, bs) in blocked {
            for b in bs {
                self.block_plan.insert(b, a);
            }
        }
    }

    /// Smallest legal positive block, or none when restrictions conflict.
    fn block_group(v: &PlayerView, defender: PlayerId, a: &ObjectView) -> Option<usize> {
        let ordinary = if has(a, Keyword::Menace) { 2 } else { 1 };
        if a.blocker_limits.is_empty() {
            return Some(ordinary as usize);
        }
        let (min, max) = card_model::BlockerLimit::bounds(
            &a.blocker_limits,
            Self::creatures_of(v, defender).count(),
        );
        let need = min.max(ordinary);
        max.is_none_or(|limit| need <= limit)
            .then_some(need as usize)
    }

    fn declare_blocker(&mut self, v: &PlayerView, d: &PendingDecision) -> Response {
        let key: Vec<ObjectId> = v
            .combat
            .as_ref()
            .map(|c| c.attackers.iter().map(|a| a.attacker).collect())
            .unwrap_or_default();
        if self.block_key.as_ref() != Some(&(v.turn_number, key.clone())) {
            self.block_key = Some((v.turn_number, key));
            self.block_asked.clear();
            self.plan_blocks(v);
        }
        // A second slot for the same blocker is still the same
        // declaration. Keep the plan for all the other creatures.
        if let Some(OptionDesc::Block { blocker, .. }) = d.options.first() {
            if self.block_asked.contains(blocker) {
                if !v.declaration_rules.as_ref().is_some_and(|p| {
                    p.rules
                        .creatures
                        .iter()
                        .zip(&p.answered)
                        .any(|(c, a)| c.creature == *blocker && a.is_some())
                }) {
                    self.block_plan.clear();
                }
            } else {
                self.block_asked.push(*blocker);
            }
        }
        let pick = d.options.iter().position(|o| {
            matches!(o, OptionDesc::Block { blocker, attacker }
                if self.block_plan.get(blocker) == Some(attacker))
        });
        Self::declare(v, d, pick)
    }

    // --- Generic choices --------------------------------------------------------------------

    /// Pick exactly `n` options with the lowest `keep` value (discard, sacrifice, bottom).
    fn pick_worst(
        &self,
        v: &PlayerView,
        d: &PendingDecision,
        n: usize,
        keep: impl Fn(&ObjectView) -> i64,
    ) -> Response {
        let mut idx: Vec<(i64, usize)> = d
            .options
            .iter()
            .enumerate()
            .map(|(i, o)| match o {
                OptionDesc::Card { card } => (Self::find(v, *card).map_or(0, &keep), i),
                _ => (0, i),
            })
            .collect();
        idx.sort();
        let mut picks: Vec<usize> = idx.into_iter().take(n).map(|(_, i)| i).collect();
        picks.sort_unstable();
        Response::Pick(picks)
    }

    fn hand_keep_value(v: &PlayerView, o: &ObjectView) -> i64 {
        let lands_out = v
            .battlefield
            .iter()
            .filter(|b| b.controller == Self::me(v) && b.card_types.contains(&CardType::Land))
            .count() as i64;
        if o.card_types.contains(&CardType::Land) {
            if lands_out >= 5 {
                0
            } else {
                60 - lands_out * 5
            }
        } else {
            40 - i64::from(o.mana_value) + if o.is_commander { 100 } else { 0 }
        }
    }

    fn choose_targets(&mut self, v: &PlayerView, d: &PendingDecision, slot: u8) -> Response {
        let body = self.top_body(v);
        let (pol, dmg, division) = match &body {
            Some(b) => {
                // The decision counts slots across all the selected modes
                // (cast.rs). The effect within a mode numbers its own from 0.
                let modes: &[u8] = match b {
                    card_model::Body::Modal { .. }
                    | card_model::Body::OptionalPlayerPair(_)
                    | card_model::Body::DistinctOpponentModes(_) => &self.last_modes,
                    // CR 700.2b. No decision recorded this mode.
                    card_model::Body::RandomMode(_) => {
                        v.stack.last().map_or(&[][..], |top| top.modes.as_slice())
                    }
                    card_model::Body::Fused(_) | card_model::Body::Simultaneous(_) => &[0, 1],
                    card_model::Body::Effect(_) => &[0],
                };
                let mut local = slot as usize;
                modes
                    .iter()
                    .find_map(|&index| {
                        let m = b.modes().get(index as usize)?;
                        if local >= m.targets.len() {
                            local -= m.targets.len();
                            return None;
                        }
                        Some((
                            Self::mode_polarity(m, local as u8),
                            Self::damage_of(b, index),
                            m.group_of(local)
                                .filter(|g| g.division.is_some())
                                .map(|g| local > usize::from(g.first)),
                        ))
                    })
                    .unwrap_or((Polarity::Neutral, 0, None))
            }
            None => (Polarity::Harm, 0, None),
        };
        let scores = d.options.iter().enumerate().map(|(i, o)| match o {
            OptionDesc::Target { target } => (Self::target_score(v, target, pol, dmg), i),
            _ => (-1_000_000, i),
        });
        if let Primitive::PickN { min, max } = d.prim
            && max > 1
        {
            let mut ranked: Vec<_> = scores.collect();
            ranked.sort_unstable_by_key(|&(s, i)| (core::cmp::Reverse(s), i));
            let n = ranked
                .iter()
                .take_while(|(s, _)| *s > 0)
                .count()
                .clamp(min, max);
            return Response::Pick(ranked.into_iter().take(n).map(|(_, i)| i).collect());
        }
        let (score, best) = scores
            .max_by_key(|(s, i)| (*s, core::cmp::Reverse(*i)))
            .unwrap_or((0, 0));
        // Prefer one good recipient of the entire amount to spreading
        // it thinly or being forced to include a friendly target.
        if matches!(d.prim, Primitive::PickN { min: 0, .. })
            && division.is_some_and(|already_chose| already_chose || score < 0)
        {
            return Response::Pick(Vec::new());
        }
        Response::Pick(vec![best])
    }

    fn choose_modes(&mut self, v: &PlayerView, d: &PendingDecision, min: usize) -> Response {
        let body = self.top_body(v);
        let mut scored: Vec<(i64, usize)> = d
            .options
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let Some(b) = &body else { return (0, i) };
                let score = |index: &u8| {
                    let m = &b.modes()[*index as usize];
                    let pol = Self::mode_polarity(m, 0);
                    let dmg = Self::damage_of(b, *index);
                    if m.targets.is_empty() {
                        6
                    } else {
                        let cands: Vec<Target> = v
                            .battlefield
                            .iter()
                            .map(|o| Target::Object(o.id))
                            .chain(
                                v.players
                                    .iter()
                                    .filter(|p| !p.has_lost)
                                    .map(|p| Target::Player(p.id)),
                            )
                            .collect();
                        cands
                            .iter()
                            .map(|t| Self::target_score(v, t, pol, dmg))
                            .max()
                            .unwrap_or(-1)
                    }
                };
                let s = match o {
                    OptionDesc::Mode { index } => score(index),
                    OptionDesc::Spree { modes, .. }
                    | OptionDesc::Escalate { modes, .. }
                    | OptionDesc::ModeGroup { modes } => modes.iter().map(score).sum(),
                    _ => 0,
                };
                (s, i)
            })
            .collect();
        scored.sort_by_key(|(s, i)| (-*s, *i));
        let mut picks: Vec<usize> = scored.iter().take(min.max(1)).map(|(_, i)| *i).collect();
        picks.sort_unstable();
        self.last_modes = picks
            .iter()
            .flat_map(|&i| match &d.options[i] {
                OptionDesc::Mode { index } => core::slice::from_ref(index),
                OptionDesc::Spree { modes, .. }
                | OptionDesc::Escalate { modes, .. }
                | OptionDesc::ModeGroup { modes } => modes.as_slice(),
                _ => &[],
            })
            .copied()
            .collect();
        Response::Pick(picks)
    }

    fn allocate_damage(
        &self,
        v: &PlayerView,
        d: &PendingDecision,
        total: u32,
        per_min: &[u32],
        per_max: &[u32],
    ) -> Response {
        let mut alloc: Vec<u32> = per_min.to_vec();
        let mut left = total - per_min.iter().sum::<u32>();
        // Kill the most valuable recipients first.
        let mut order: Vec<usize> = (0..d.options.len()).collect();
        order.sort_by_key(|&i| match &d.options[i] {
            OptionDesc::DamageRecipient { object } => -Self::find(v, *object).map_or(0, value),
            _ => 0,
        });
        for &i in &order {
            if let OptionDesc::DamageRecipient { object } = &d.options[i] {
                let need = Self::find(v, *object).map_or(0, remaining_toughness) as u32;
                let add = need
                    .saturating_sub(alloc[i])
                    .min(left)
                    .min(per_max[i] - alloc[i]);
                alloc[i] += add;
                left -= add;
            }
        }
        for &i in &order {
            let add = left.min(per_max[i] - alloc[i]);
            alloc[i] += add;
            left -= add;
        }
        Response::Allocate(alloc)
    }
}

impl HeuristicAgent {
    /// CR 614.12a: "as this enters, you may pay 2 life / reveal a card; if you don't, it
    /// enters tapped". Revealing costs nothing: reveal. (Discarding for a permanent that
    /// otherwise goes to the graveyard: always.) Life is paid only when the mana
    /// is wanted now — on its own turn, a card in hand or the command zone that it could
    /// cast only with this land untapped — with life to spare, and not for a permanent
    /// that enters tapped anyway.
    /// "Choose a creature type / a color": the one most common among its own creatures and
    /// creature cards it can see (battlefield, hand, graveyard, command zone) — the colors
    /// of its own cards for a color. Ties, and nothing seen, go to the engine's order (its
    /// own deck's types first).
    fn choose_value(&self, v: &PlayerView, d: &PendingDecision) -> usize {
        let me = Self::me(v);
        let mine: Vec<&ObjectView> = v
            .battlefield
            .iter()
            .filter(|o| o.controller == me)
            .chain(&v.hand)
            .chain(v.command.iter().filter(|o| o.owner == me))
            .chain(
                v.players
                    .iter()
                    .filter(|p| p.id == me)
                    .flat_map(|p| &p.graveyard),
            )
            .collect();
        let score = |o: &OptionDesc| -> usize {
            mine.iter()
                .map(|x| self.catalog.get(x.card))
                .filter(|def| match o {
                    OptionDesc::CardType { kind } => def.has_type(*kind),
                    OptionDesc::CreatureType { name } => {
                        def.has_type(CardType::Creature)
                            && def.creature_types.iter().any(|t| t == name.name())
                    }
                    OptionDesc::Color { color } => def.printed_colors().contains(color),
                    _ => false,
                })
                .count()
        };
        let mut best = (0, 0);
        for (i, o) in d.options.iter().enumerate() {
            let s = score(o);
            if s > best.1 {
                best = (i, s);
            }
        }
        best.0
    }

    fn as_enters(
        &self,
        v: &PlayerView,
        d: &PendingDecision,
        ability: card_model::AbilityId,
        tapped: bool,
    ) -> usize {
        let decline = d
            .options
            .iter()
            .position(|o| *o == OptionDesc::Decline)
            .unwrap_or(0);
        let first = |want: fn(&OptionDesc) -> bool| d.options.iter().position(want);
        if let AbilityDef::Replacement {
            with: ReplaceWith::MayEnterTappedForCounters { kind, .. },
            ..
        } = self.catalog.ability(ability)
        {
            return if matches!(*kind, CounterKind::ENERGY | CounterKind::EXPERIENCE) {
                first(|o| *o == OptionDesc::Accept).unwrap_or(decline)
            } else {
                decline
            };
        }
        // Riot (CR 702.136): prefer the permanent +1/+1 bonus even
        // when it enters tapped or has haste from another source.
        if matches!(
            self.catalog.ability(ability),
            AbilityDef::Replacement {
                with: ReplaceWith::Riot,
                ..
            }
        ) {
            return first(|o| *o == OptionDesc::Accept).unwrap_or(decline);
        }
        // "If this would enter, you may discard a land card instead … if you don't, put it
        // into its owner's graveyard": whatever is asked is worth the permanent.
        if matches!(
            self.catalog.ability(ability),
            AbilityDef::Replacement {
                with: ReplaceWith::EntersOnlyIfYou(_),
                ..
            }
        ) {
            return first(|o| matches!(o, OptionDesc::Card { .. } | OptionDesc::Accept))
                .unwrap_or(decline);
        }
        // "You may have this enter as a copy of …": the most valuable permanent offered
        // (earliest on a tie) — never nothing, which is usually a 0/0.
        if matches!(
            self.catalog.ability(ability),
            AbilityDef::Replacement {
                with: ReplaceWith::ExchangeText
                    | ReplaceWith::EntersAsCopy { .. }
                    | ReplaceWith::EntersAsCopyWithEmbalm { .. },
                ..
            }
        ) {
            let mut best: Option<(i64, usize)> = None;
            for (i, o) in d.options.iter().enumerate() {
                if let OptionDesc::Card { card } = o
                    && let Some(ov) = Self::find(v, *card)
                {
                    let score = value(ov);
                    if best.is_none_or(|(b, _)| score > b) {
                        best = Some((score, i));
                    }
                }
            }
            return best.map_or(decline, |(_, i)| i);
        }
        if tapped {
            return decline;
        }
        // Avoid revealing cards when control of a matching permanent
        // already satisfies the entry condition.
        if let AbilityDef::Replacement {
            with: ReplaceWith::EntersTappedUnlessYou(AsEnters::RevealOrControl(kind)),
            ..
        } = self.catalog.ability(ability)
            && v.battlefield.iter().any(|o| {
                Some(o.controller) == v.viewer()
                    && (o.all_creature_types || o.subtypes.iter().any(|s| s == kind.name()))
            })
        {
            return decline;
        }
        if let Some(i) = first(|o| matches!(o, OptionDesc::Card { .. })) {
            return i;
        }
        let Some(pay) = d.options.iter().position(|o| *o == OptionDesc::Accept) else {
            return decline;
        };
        let life_cost = match self.catalog.ability(ability) {
            AbilityDef::Replacement {
                with:
                    ReplaceWith::EntersTappedUnlessYou(AsEnters::PayLife(n))
                    | ReplaceWith::ChooseLandThenPayLife(n),
                ..
            } => *n as i32,
            _ => 0,
        };
        let me = Self::me(v);
        let life = v.players.iter().find(|p| p.id == me).map_or(0, |p| p.life);
        if v.active != me || life - life_cost < 10 {
            return decline;
        }
        let untapped = v
            .battlefield
            .iter()
            .filter(|o| o.controller == me && !o.tapped && o.card_types.contains(&CardType::Land))
            .count() as u32;
        let wanted = v
            .hand
            .iter()
            .chain(v.command.iter().filter(|o| o.owner == me))
            .filter(|o| !o.card_types.contains(&CardType::Land))
            .any(|o| o.mana_value == untapped + 1);
        if wanted { pay } else { decline }
    }
}

impl Agent for HeuristicAgent {
    fn decide(&mut self, v: &PlayerView, d: &PendingDecision) -> Response {
        let me = Self::me(v);
        let r = match (d.kind, &d.prim) {
            (ChoiceKind::ChooseCompanion, _) => Response::Pick(vec![0]),
            (ChoiceKind::ChooseStartingPlayer, _) => Response::Pick(vec![
                d.options
                    .iter()
                    .position(|o| matches!(o, OptionDesc::Player { player } if *player == me))
                    .unwrap_or(0),
            ]),
            (ChoiceKind::Mulligan, _) => {
                let lands = v
                    .hand
                    .iter()
                    .filter(|o| o.card_types.contains(&CardType::Land))
                    .count();
                let keep = (2..=5).contains(&lands) || v.hand.len() <= 5;
                let want = if keep {
                    OptionDesc::Keep
                } else {
                    OptionDesc::Mulligan
                };
                Response::Pick(vec![d.options.iter().position(|o| *o == want).unwrap_or(0)])
            }
            // Behold a permanent before revealing a card. Decline is last.
            (ChoiceKind::OpeningHand | ChoiceKind::Gift(_) | ChoiceKind::Behold(_), _) => {
                Response::Pick(vec![0])
            }
            (
                ChoiceKind::MulliganBottom
                | ChoiceKind::Discard
                | ChoiceKind::ExileFromHand
                | ChoiceKind::OpeningExile,
                Primitive::PickN { min, .. },
            ) => self.pick_worst(v, d, *min, |o| Self::hand_keep_value(v, o)),
            (
                ChoiceKind::Sacrifice
                | ChoiceKind::ReturnToHand
                | ChoiceKind::Delve
                | ChoiceKind::CollectEvidence { .. }
                | ChoiceKind::ExileHistoric { .. }
                | ChoiceKind::ExileFromGraveyard
                | ChoiceKind::ProcessLinkedCreature
                | ChoiceKind::DiscardOrSacrifice
                | ChoiceKind::ExileHandOrPermanent
                | ChoiceKind::ExilePermanents,
                Primitive::PickN { min, .. },
            ) => self.pick_worst(v, d, *min, value),
            // CR 702.167. Preserve permanents by preferring cards
            // that are already in the graveyard.
            (ChoiceKind::CraftMaterials, Primitive::PickN { min, .. }) => {
                self.pick_worst(v, d, *min, |o| {
                    if v.battlefield.iter().any(|b| b.id == o.id) {
                        value(o).max(1)
                    } else {
                        0
                    }
                })
            }
            // A search, or cards to put somewhere from hand: as many as allowed, the most
            // expensive first.
            // D-117: another player's cards, shown to this player in `revealed` — what they
            // discard, or what goes into exile: the most expensive, as many as must be.
            (ChoiceKind::DiscardFor { .. }, Primitive::PickN { min, .. }) => {
                self.pick_worst(v, d, *min, |o| -i64::from(o.mana_value))
            }
            // "Discard two unless you discard an artifact": one card is less than two — the
            // least useful of those offered.
            (ChoiceKind::DiscardOrLose { life, cards }, _) => {
                let pay = Self::life(v, d.player) <= i64::from(life) + 4
                    || life >= cards.saturating_mul(4);
                let answer = if pay {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                };
                Response::Pick(vec![
                    d.options.iter().position(|o| *o == answer).unwrap_or(0),
                ])
            }
            (ChoiceKind::PayOrLose { life, remaining }, _) => {
                // Preserve enough life to survive the remaining rounds.
                let risk = i64::from(life.saturating_mul(remaining));
                let low = Self::life(v, d.player) <= risk + 4;
                let chosen = d
                    .options
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, option)| match option {
                        OptionDesc::Card { card } => Self::find(v, *card).map_or(0, |o| {
                            if v.hand.iter().any(|c| c.id == *card) {
                                Self::hand_keep_value(v, o)
                            } else {
                                value(o)
                            }
                        }),
                        _ if low => i64::MAX,
                        _ => i64::from(life) * 2,
                    })
                    .map_or(0, |(i, _)| i);
                Response::Pick(vec![chosen])
            }
            (ChoiceKind::DiscardInstead { .. }, _) => {
                let best = d
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, o)| match o {
                        OptionDesc::Card { card } => Some((
                            Self::find(v, *card).map_or(0, |c| Self::hand_keep_value(v, c)),
                            i,
                        )),
                        _ => None,
                    })
                    .min();
                let decline = d.options.iter().position(|o| *o == OptionDesc::Decline);
                Response::Pick(vec![best.map(|(_, i)| i).or(decline).unwrap_or(0)])
            }
            // Include every offered search zone or opponent.
            (ChoiceKind::SearchZones | ChoiceKind::Myriad, Primitive::PickN { max, .. }) => {
                Response::Pick((0..*max).collect())
            }
            (ChoiceKind::TransformChoice, _) => {
                // The Incubator carrying the most +1/+1 counters.
                let best = d
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, option)| {
                        let OptionDesc::Card { card } = option else {
                            return None;
                        };
                        let c = Self::find(v, *card)?;
                        let n = c
                            .counters
                            .iter()
                            .find(|(k, _)| *k == CounterKind::PlusOne)
                            .map_or(0, |(_, n)| *n);
                        Some((n, core::cmp::Reverse(i)))
                    })
                    .max()
                    .map_or(0, |(_, i)| i.0);
                Response::Pick(vec![best])
            }
            (ChoiceKind::Amass { count, .. }, _) => {
                // Rescue a new 0/0 if possible. Among equals, prefer the
                // more valuable attacker, then the first in battlefield order.
                let i = d
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, option)| {
                        let OptionDesc::Card { card } = option else {
                            return None;
                        };
                        let o = Self::find(v, *card)?;
                        let save = count > 0 && o.toughness == Some(0);
                        Some((save, value(o), core::cmp::Reverse(i)))
                    })
                    .max()
                    .map_or(0, |(_, _, i)| i.0);
                Response::Pick(vec![i])
            }
            // A shared removal pool may contain our own permanents.
            (
                ChoiceKind::ChooseToDestroy
                | ChoiceKind::ChooseOneToDestroy
                | ChoiceKind::NominateForDestruction { .. }
                | ChoiceKind::ChooseToExile,
                _,
            ) => {
                let best = d
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, option)| {
                        let OptionDesc::Card { card } = option else {
                            return None;
                        };
                        let obj = Self::find(v, *card)?;
                        let opposing = Some(obj.controller) != v.viewer();
                        if !opposing && d.kind != ChoiceKind::ChooseOneToDestroy {
                            return None;
                        }
                        // If forced to choose from our own permanents, prefer
                        // the cheapest. Any opposing option takes precedence.
                        let score = if opposing {
                            obj.mana_value
                        } else {
                            u32::MAX - obj.mana_value
                        };
                        Some((opposing, score, core::cmp::Reverse(i)))
                    })
                    .max();
                Response::Pick(best.into_iter().map(|(_, _, i)| i.0).collect())
            }
            // D-2314. Prefer the largest public investment and
            // leave objects with known counter protection alone.
            (ChoiceKind::PayForStack { .. }, Primitive::PickN { max, .. }) => {
                let mut ranked: Vec<_> = d
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, opt)| {
                        let OptionDesc::Card { card } = opt else {
                            return None;
                        };
                        let item = v.stack.iter().find(|s| s.id == *card && !s.uncounterable)?;
                        Some((core::cmp::Reverse(item.spent_to_cast.total()), i))
                    })
                    .collect();
                ranked.sort_unstable();
                let mut picks: Vec<_> = ranked.into_iter().take(*max).map(|(_, i)| i).collect();
                picks.sort_unstable();
                Response::Pick(picks)
            }
            // Optional rescue may include opponents' creatures.
            (
                ChoiceKind::ChooseSurvivors | ChoiceKind::PayLifeToKeep { .. },
                Primitive::PickN { min: 0, max },
            ) => {
                let limit = match d.kind {
                    ChoiceKind::PayLifeToKeep { life } if life > 0 => {
                        let affordable = (Self::life(v, Self::me(v)) - 1).max(0) / i64::from(life);
                        (*max).min(affordable as usize)
                    }
                    _ => *max,
                };
                let mut own: Vec<_> = d
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, opt)| {
                        let OptionDesc::Card { card } = opt else {
                            return None;
                        };
                        let obj = Self::find(v, *card)?;
                        (Some(obj.controller) == v.viewer())
                            .then_some((core::cmp::Reverse(obj.mana_value), i))
                    })
                    .collect();
                own.sort_unstable();
                let mut picks: Vec<_> = own.into_iter().take(limit).map(|(_, i)| i).collect();
                picks.sort_unstable();
                Response::Pick(picks)
            }
            // Resolution presents unused, less flexible Dragons first.
            (ChoiceKind::DragonForColor { .. }, _) => Response::Pick(vec![0]),
            (ChoiceKind::ChooseTokensInstead, _) => Response::Pick(vec![0]),
            (ChoiceKind::TakeFromNeighbor, _) => {
                let score = |o: &OptionDesc| match o {
                    OptionDesc::Direction { from, .. } => v
                        .battlefield
                        .iter()
                        .filter(|b| {
                            b.controller == *from && !b.card_types.contains(&CardType::Land)
                        })
                        .map(value)
                        .sum::<i64>(),
                    _ => i64::MIN,
                };
                Response::Pick(vec![
                    (0..d.options.len())
                        .max_by_key(|&i| score(&d.options[i]))
                        .unwrap_or(0),
                ])
            }
            (ChoiceKind::Mutate { object, spell }, _) => {
                // Both choices retain the abilities. Prefer the larger
                // printed body for our creature and the smaller for theirs.
                let above = Self::find(v, object)
                    .zip(v.stack.iter().find(|s| s.id == spell))
                    .is_some_and(|(host, spell)| {
                        let p = self.catalog.get(spell.card);
                        let score = |power: Option<i32>, toughness: Option<i32>| {
                            i64::from(power.unwrap_or(0)) + i64::from(toughness.unwrap_or(0))
                        };
                        let larger =
                            score(p.power, p.toughness) > score(host.power, host.toughness);
                        larger == (host.controller == me)
                    });
                Response::Pick(vec![
                    d.options
                        .iter()
                        .position(|o| *o == OptionDesc::Mutate { above })
                        .unwrap_or(0),
                ])
            }
            (ChoiceKind::ChooseGroupDestination, _) => Response::Pick(vec![
                d.options
                    .iter()
                    .position(|o| {
                        matches!(
                            o,
                            OptionDesc::MoveTo {
                                zone: engine_core::zones::Zone::Battlefield
                            }
                        )
                    })
                    .unwrap_or(0),
            ]),
            (ChoiceKind::ChooseTopDestination, _) => {
                let score = |option: &OptionDesc| match option {
                    OptionDesc::LibraryCard {
                        to: card_model::CardDest::Battlefield { .. },
                        ..
                    } => 3,
                    OptionDesc::LibraryCard {
                        to: card_model::CardDest::Hand,
                        ..
                    } => 2,
                    OptionDesc::LibraryCard {
                        to: card_model::CardDest::Stay,
                        ..
                    } => 1,
                    _ => 0,
                };
                Response::Pick(vec![
                    d.options
                        .iter()
                        .enumerate()
                        .max_by_key(|(i, o)| (score(o), core::cmp::Reverse(*i)))
                        .map_or(0, |(i, _)| i),
                ])
            }
            (ChoiceKind::RevealHandOrTop, _) => {
                let owner = v.deciding_for.unwrap_or(d.player);
                let best = d.options.iter().enumerate().max_by_key(|(i, o)| {
                    let card = match o {
                        OptionDesc::Card { card } => Self::find(v, *card),
                        OptionDesc::RevealLibraryTop => {
                            v.players[owner.index()].library_top.as_ref()
                        }
                        _ => None,
                    };
                    let rank = match card {
                        Some(c) if c.card_types.contains(&CardType::Creature) => (2, c.mana_value),
                        None => (1, 0),
                        Some(_) => (0, 0),
                    };
                    (rank, core::cmp::Reverse(*i))
                });
                Response::Pick(vec![best.map_or(0, |(i, _)| i)])
            }
            (
                ChoiceKind::ChooseForCounters {
                    kind: CounterKind::MinusOne,
                    ..
                },
                Primitive::PickN { min: 1, .. },
            ) => self.pick_worst(v, d, 1, |o| i64::from(o.mana_value)),
            (ChoiceKind::KeepPermanent { controller, .. }, _) if v.viewer() != Some(controller) => {
                self.pick_worst(v, d, 1, |o| i64::from(o.mana_value))
            }
            (
                ChoiceKind::KeepPermanent { .. }
                | ChoiceKind::TakeRevealedType(_)
                | ChoiceKind::ChooseCopyModel
                | ChoiceKind::ReturnControlledCreature
                | ChoiceKind::KeepUntapped
                | ChoiceKind::CopyEquippedInstead
                | ChoiceKind::CopyEnchantedInstead
                | ChoiceKind::CopyOtherCreatureInstead
                | ChoiceKind::ChooseLibraryTops
                | ChoiceKind::ChooseUntap
                | ChoiceKind::ChooseSurvivors
                | ChoiceKind::PayLifeToKeep { .. }
                | ChoiceKind::ChooseForCounters { .. }
                | ChoiceKind::KeepByPower { .. }
                | ChoiceKind::ChooseRingBearer
                | ChoiceKind::KeepExiled
                | ChoiceKind::ExcludeFromCast
                | ChoiceKind::Hideaway
                | ChoiceKind::SearchLibrary
                | ChoiceKind::SearchNamedCards { .. }
                | ChoiceKind::ControlledSearch { .. }
                | ChoiceKind::ChooseExcludedCreature
                | ChoiceKind::OfferLand
                | ChoiceKind::ChooseCards
                | ChoiceKind::UnattachEquipment { .. }
                | ChoiceKind::ChooseAttachmentHost { .. }
                | ChoiceKind::ChooseEquipmentHost
                | ChoiceKind::ChooseEquipment { .. }
                | ChoiceKind::ChoosePlayerAuras { .. }
                | ChoiceKind::ChooseAttachments { .. }
                | ChoiceKind::PairCreature { .. }
                | ChoiceKind::ChooseFrom { .. },
                Primitive::PickN { max, .. },
            ) => {
                let mut ranked: Vec<(i64, usize)> = d
                    .options
                    .iter()
                    .enumerate()
                    .map(|(i, o)| match o {
                        OptionDesc::Card { card } => (
                            Self::find(v, *card).map_or(0, |c| i64::from(c.mana_value)),
                            i,
                        ),
                        _ => (0, i),
                    })
                    .collect();
                ranked.sort_by_key(|(v, i)| (std::cmp::Reverse(*v), *i));
                let mut picks: Vec<usize> = ranked.iter().take(*max).map(|(_, i)| *i).collect();
                picks.sort_unstable();
                Response::Pick(picks)
            }
            // Keep a revealed nonland on top, including for the next
            // exploration. As with scry and surveil, decline the move.
            (
                ChoiceKind::ExploreGraveyard
                | ChoiceKind::ScryBottom
                | ChoiceKind::SurveilGraveyard,
                Primitive::PickN { min, .. },
            ) => Response::Pick((0..*min).collect()),
            // Give the most valuable permanent first chance at a counter.
            // CR 705.1. Neither face has better odds.
            (ChoiceKind::CallCoin | ChoiceKind::IgnoreLowest, _) => Response::Pick(vec![0]),
            (ChoiceKind::ContinueFlipping { wins, rewards }, _) => {
                Response::Pick(vec![usize::from(wins >= rewards)])
            }
            // Take the win rather than risk it on a second flip.
            (ChoiceKind::DoubleStakes { .. }, _) => Response::Pick(vec![1]),
            (ChoiceKind::ChooseTails, _) => Response::Pick(
                d.options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, o)| {
                        let OptionDesc::Card { card } = o else {
                            return None;
                        };
                        (Some(Self::find(v, *card)?.controller) != v.viewer()).then_some(i)
                    })
                    .collect(),
            ),
            (ChoiceKind::KeepCoin { called_heads, .. }, _) => {
                Response::Pick(vec![usize::from(called_heads == Some(false))])
            }
            (ChoiceKind::ChooseDie, _) => {
                let best = d
                    .options
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, o)| match o {
                        OptionDesc::DieResult { result, .. } => *result,
                        _ => 0,
                    })
                    .map_or(0, |(i, _)| i);
                Response::Pick(vec![best])
            }
            (ChoiceKind::ExploreOrder | ChoiceKind::LegendRule | ChoiceKind::Populate, _) => {
                let best = d
                    .options
                    .iter()
                    .enumerate()
                    .max_by_key(|(i, o)| match o {
                        OptionDesc::Card { card } => (Self::find(v, *card).map_or(0, value), *i),
                        _ => (0, *i),
                    })
                    .map_or(0, |(i, _)| i);
                Response::Pick(vec![best])
            }
            // D-139. Every option can finish paying. Preserve life, including
            // when paying more would put this player at zero (CR 119.4).
            (ChoiceKind::Splice, _) => Response::Pick(if d.options.is_empty() {
                Vec::new()
            } else {
                vec![0]
            }),
            (ChoiceKind::ChoosePhyrexian | ChoiceKind::ChooseAdditionalCost, _) => {
                Response::Pick(vec![
                    d.options
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, o)| match o {
                            OptionDesc::PhyrexianMana { choice } => choice.life,
                            OptionDesc::LifeForColor { payments, .. } => 2 * payments,
                            OptionDesc::PayCost { cost } => cost.life,
                            _ => u32::MAX,
                        })
                        .unwrap()
                        .0,
                ])
            }
            (ChoiceKind::Priority, _) => self.priority(v, d),
            // A different player's attackers can be sent at us. Avoid
            // volunteering them or committing our mana to a proposed tax.
            (ChoiceKind::ChooseAttacker { .. } | ChoiceKind::AttackDestination { .. }, _) => {
                Response::Pick(vec![
                    d.options
                        .iter()
                        .position(|o| *o == OptionDesc::Decline)
                        .unwrap_or(0),
                ])
            }
            (ChoiceKind::DeclareAttackers, _) => self.declare_attacker(v, d),
            (ChoiceKind::DeclareBlockers, _) => self.declare_blocker(v, d),
            (ChoiceKind::ChooseModes, Primitive::PickN { min, .. }) => {
                self.choose_modes(v, d, *min)
            }
            (ChoiceKind::TapForCost, _)
                if v.stack
                    .last()
                    .and_then(|top| top.ability)
                    .and_then(|id| self.catalog.ability(id).station_threshold())
                    .is_some() =>
            {
                let best = d
                    .options
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, option)| match option {
                        OptionDesc::Card { card } => Self::find(v, *card).map_or(0, power),
                        _ => 0,
                    })
                    .expect("creature available for station")
                    .0;
                Response::Pick(vec![best])
            }
            (ChoiceKind::ChooseTargets { slot }, _) => self.choose_targets(v, d, slot),
            (ChoiceKind::Divide { kind }, Primitive::Allocate { total, per_min, .. }) => {
                let mut shares = per_min.clone();
                let extra = total - shares.iter().sum::<u32>();
                let polarity = effect_polarity(&kind.share(0, *total));
                let damage = if kind == card_model::DivisionKind::Damage {
                    i64::from(extra + 1)
                } else {
                    0
                };
                let best = d
                    .options
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, option)| match option {
                        OptionDesc::Target { target } => {
                            Self::target_score(v, target, polarity, damage)
                        }
                        OptionDesc::Card { card } => Self::target_score(
                            v,
                            &engine_core::stack::Target::Object(*card),
                            polarity,
                            damage,
                        ),
                        _ => i64::MIN,
                    })
                    .expect("recipients of a division")
                    .0;
                shares[best] += extra;
                Response::Allocate(shares)
            }
            // The exact mana value options are in ascending order.
            (ChoiceKind::ChooseX, Primitive::PickN { .. }) => {
                Response::Pick(vec![d.options.len() - 1])
            }
            (ChoiceKind::PayLifeForTokens { paid }, Primitive::PickNumber { max, .. }) => {
                Response::Number(if paid == 0 { (*max / 4).min(3) } else { 0 })
            }
            (ChoiceKind::JoinForces { .. }, Primitive::PickNumber { max, .. }) => {
                Response::Number(*max)
            }
            // D-1070. Score the visible creatures each side
            // stands to lose to the chosen number.
            (ChoiceKind::ChooseFriends, _) => Response::Pick(
                d.options
                    .iter()
                    .position(
                        |o| matches!(o, OptionDesc::Player{player} if Some(*player)==v.viewer()),
                    )
                    .into_iter()
                    .collect(),
            ),
            (ChoiceKind::ChooseSweepNumber(action), Primitive::PickNumber { min, max }) => {
                let best = (*min..=*max)
                    .max_by_key(|&n| {
                        v.players
                            .iter()
                            .map(|p| {
                                let creatures = Self::creatures_of(v, p.id);
                                let losses = match action {
                                    card_model::NumberedSweep::DestroyByPower => creatures
                                        .filter(|o| {
                                            o.power.is_some_and(|p| p >= n as i32)
                                                && !o.keywords.contains(&Keyword::Indestructible)
                                        })
                                        .count(),
                                    card_model::NumberedSweep::Sacrifice => {
                                        creatures.take(n as usize).count()
                                    }
                                } as i64;
                                if p.id == me { -losses } else { losses }
                            })
                            .sum::<i64>()
                    })
                    .unwrap_or(*min);
                Response::Number(best)
            }
            // Keep a full hand. With fewer cards, risk at most
            // one third of the current life total to draw afresh.
            (ChoiceKind::SecretNumber, Primitive::PickNumber { min, max }) => {
                let budget = (Self::life(v, me).max(0) / 3) as u32;
                let want = 7_u32.saturating_sub(v.hand.len() as u32);
                Response::Number(budget.min(want).clamp(*min, *max))
            }
            // D-905. Refill up to seven without paying more than a
            // third of our life or drawing the last card in the library.
            (ChoiceKind::ChooseX, Primitive::PickNumber { max, .. })
                if v.stack.last().and_then(|top| top.ability).is_some_and(|a| {
                    matches!(self.catalog.ability(a), AbilityDef::Triggered {
                        body: Body::Effect(card_model::Mode { effect: Effect::May(inner), .. }), ..
                    } if matches!(**inner,Effect::PayLifeForDraw))
                }) =>
            {
                let budget = (Self::life(v, me).max(0) / 3) as u32;
                let want = 7_u32.saturating_sub(v.hand.len() as u32);
                let available = v
                    .players
                    .iter()
                    .find(|p| p.id == me)
                    .map_or(0, |p| p.library_size.saturating_sub(1) as u32);
                Response::Number((*max).min(budget).min(available).min(want))
            }
            // "Pay X life" (an additional cost): never more than a third of its life.
            (ChoiceKind::ChooseX, Primitive::PickNumber { max, .. })
                if v.stack.last().is_some_and(|top| {
                    top.ability.is_none()
                        && self
                            .catalog
                            .get(top.card)
                            .abilities
                            .iter()
                            .any(|a| matches!(a, AbilityDef::AdditionalCost(c) if c.life_x))
                }) =>
            {
                let third = (Self::life(v, Self::me(v)).max(0) / 3) as u32;
                Response::Number((*max).min(third))
            }
            // A planeswalker's "−X" (CR 606.6): all but one counter, to keep it.
            (ChoiceKind::ChooseX, Primitive::PickNumber { max, .. })
                if v.stack.last().and_then(|top| top.ability).is_some_and(|a| {
                    matches!(self.catalog.ability(a), AbilityDef::Activated { cost, .. }
                        if cost.remove_x_counters.is_some())
                }) =>
            {
                Response::Number(max.saturating_sub(1))
            }
            (
                ChoiceKind::PayOptionalCost(
                    card_model::OptionalCostKind::Multikicker(_)
                    | card_model::OptionalCostKind::Replicate(_)
                    | card_model::OptionalCostKind::Casualty(_)
                    | card_model::OptionalCostKind::Offspring
                    | card_model::OptionalCostKind::Squad(_),
                ),
                Primitive::PickNumber { min, max },
            )
            | (ChoiceKind::ChooseLore { .. }, Primitive::PickNumber { min, max })
            | (ChoiceKind::SpendEnergy | ChoiceKind::ChooseX, Primitive::PickNumber { min, max }) => {
                Response::Number(super::sampled_max(&d.kind, *min, *max))
            }
            // Commit only what a later attacker normally needs. Avoid
            // overassignment if an earlier trampler can supply lethal.
            (
                ChoiceKind::AssignAsUnblocked {
                    has_destination, ..
                },
                _,
            ) => {
                let answer = if has_destination {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                };
                Response::Pick(vec![
                    d.options.iter().position(|o| *o == answer).unwrap_or(0),
                ])
            }
            (ChoiceKind::AssignSharedDamage { .. }, Primitive::PickNumber { .. }) => {
                Response::Number(0)
            }
            // Trample: as much as allowed to the player (lethal to blockers is required first).
            (ChoiceKind::AssignCombatDamage, Primitive::PickNumber { max, .. }) => {
                Response::Number(*max)
            }
            (
                ChoiceKind::AssignCombatDamage,
                Primitive::Allocate {
                    total,
                    per_min,
                    per_max,
                },
            ) => self.allocate_damage(v, d, *total, per_min, per_max),
            // CR 615.7: cover the most dangerous sources first. All shares
            // have a minimum of zero and a maximum of that source's damage.
            (ChoiceKind::PreventDamage { .. }, Primitive::Allocate { total, per_max, .. }) => {
                let mut shares = vec![0; per_max.len()];
                let mut left = *total;
                let mut order: Vec<_> = (0..per_max.len()).collect();
                order.sort_by_key(|&i| match &d.options[i] {
                    OptionDesc::DamageSource { source, .. } => {
                        Self::find(v, *source).map_or(2, |c| {
                            if c.keywords.contains(&Keyword::Infect)
                                || c.keywords.contains(&Keyword::Deathtouch)
                            {
                                0
                            } else if c.is_commander || c.keywords.contains(&Keyword::Lifelink) {
                                1
                            } else {
                                2
                            }
                        })
                    }
                    _ => 2,
                });
                for i in order {
                    shares[i] = per_max[i].min(left);
                    left -= shares[i];
                }
                Response::Allocate(shares)
            }
            // Several effects that change how much (D-073): the order that gives the most of
            // what is good for us, the least of what is bad.
            (ChoiceKind::ChooseReplacement | ChoiceKind::PreventDamage { .. }, _)
                if !d.options.contains(&OptionDesc::Accept) =>
            {
                let rank = |o: &OptionDesc| match o {
                    OptionDesc::DamageSource {
                        replacement: Some(effect),
                        ..
                    } => match effect.as_ref() {
                        OptionDesc::Protection { .. } => 0,
                        OptionDesc::Replacement { ability, .. } => {
                            replacement_rank(self.catalog.ability(*ability))
                        }
                        _ => 5,
                    },
                    OptionDesc::Replacement { ability, .. } => {
                        replacement_rank(self.catalog.ability(*ability))
                    }
                    // A prevention shield: prevent first.
                    OptionDesc::Shield { .. } => 0,
                    // Protection prevents all of it and uses nothing up (CR 702.16e).
                    OptionDesc::Protection { .. } => 0,
                    _ => 5,
                };
                let best = (0..d.options.len())
                    .min_by_key(|&i| rank(&d.options[i]))
                    .unwrap_or(0);
                Response::Pick(vec![best])
            }
            // Prefer keeping the commander; otherwise the first offered effect.
            (ChoiceKind::ChooseReplacement | ChoiceKind::CommanderToCommandZone, _) => {
                Response::Pick(vec![
                    d.options
                        .iter()
                        .position(|o| *o == OptionDesc::Accept)
                        .unwrap_or(0),
                ])
            }
            (ChoiceKind::ChooseFound { to_hand }, Primitive::PickN { min, .. }) => {
                // Deny the opponent the most valuable of the revealed cards.
                let mut order: Vec<_> = (0..d.options.len()).collect();
                order.sort_by_key(|&i| {
                    let value = if let OptionDesc::Card { card } = d.options[i] {
                        Self::find(v, card).map_or(1, |o| Self::hand_keep_value(v, o))
                    } else {
                        1
                    };
                    if to_hand {
                        value
                    } else {
                        value.saturating_neg()
                    }
                });
                order.truncate(*min);
                Response::Pick(order)
            }
            (ChoiceKind::SeparatePermanents { player }, _) if player == me => {
                Response::Pick(Vec::new())
            }
            (
                ChoiceKind::SeparatePiles
                | ChoiceKind::MakeFaceUpPile
                | ChoiceKind::SeparateCreatures
                | ChoiceKind::SeparatePermanents { .. },
                Primitive::PickN { .. },
            ) => {
                // Balance by the value of cards visible to the separator.
                let mut scores: Vec<_> = d
                    .options
                    .iter()
                    .enumerate()
                    .map(|(i, o)| {
                        let value = if let OptionDesc::Card { card } = o {
                            Self::find(v, *card).map_or(1, |o| {
                                if matches!(
                                    d.kind,
                                    ChoiceKind::SeparatePiles | ChoiceKind::MakeFaceUpPile
                                ) {
                                    Self::hand_keep_value(v, o)
                                } else {
                                    value(o)
                                }
                                .max(1)
                            })
                        } else {
                            1
                        };
                        (i, value)
                    })
                    .collect();
                scores.sort_by_key(|&(_, score)| core::cmp::Reverse(score));
                let mut total = [0i64; 2];
                let mut first = Vec::new();
                for (i, score) in scores {
                    let pile = usize::from(total[0] > total[1]);
                    total[pile] += score;
                    if pile == 0 {
                        first.push(i);
                    }
                }
                Response::Pick(first)
            }
            (ChoiceKind::SacrificePile | ChoiceKind::ChooseOpposingPile { .. }, _) => {
                let opposing = matches!(d.kind, ChoiceKind::ChooseOpposingPile { .. });
                let best = d
                    .options
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, o)| match o {
                        OptionDesc::Pile { cards } => {
                            let total = cards
                                .iter()
                                .filter_map(|id| Self::find(v, *id))
                                .map(|o| value(o).max(1))
                                .sum::<i64>();
                            if opposing { -total } else { total }
                        }
                        _ => i64::MAX,
                    })
                    .map_or(0, |(i, _)| i);
                Response::Pick(vec![best])
            }
            (ChoiceKind::TakePile | ChoiceKind::ChoosePileForHand { .. }, _) => {
                let hostile =
                    matches!(d.kind,ChoiceKind::ChoosePileForHand{recipient} if recipient!=me);
                let best = d
                    .options
                    .iter()
                    .enumerate()
                    .max_by_key(|(_, o)| {
                        let value = match o {
                            OptionDesc::Pile { cards } => cards
                                .iter()
                                .filter_map(|id| Self::find(v, *id))
                                .map(|o| Self::hand_keep_value(v, o).max(1))
                                .sum::<i64>(),
                            // Use only the public count, never hidden names.
                            OptionDesc::FaceDownPile { count } => *count as i64 * 40,
                            _ => 0,
                        };
                        if hostile { -value } else { value }
                    })
                    .map_or(0, |(i, _)| i);
                Response::Pick(vec![best])
            }
            (ChoiceKind::DivideThree(places), Primitive::Order) => {
                // Keep the best card and spend the next-best on the
                // top of the library or this turn's exile permission.
                let mut order: Vec<_> = (0..d.options.len()).collect();
                order.sort_by_key(|&i| match d.options[i] {
                    OptionDesc::Card { card } => {
                        -Self::find(v, card).map_or(0, |o| Self::hand_keep_value(v, o))
                    }
                    _ => 0,
                });
                if places == card_model::ThreeDestinations::HandBottomExile && order.len() == 3 {
                    order.swap(1, 2);
                }
                Response::Order(order)
            }
            (ChoiceKind::OrderTriggers, Primitive::Order)
            | (ChoiceKind::MulliganBottom, Primitive::Order) => {
                Response::Order((0..d.options.len()).collect())
            }
            (ChoiceKind::PayMana, Primitive::Allocate { total, per_max, .. }) => {
                // Spend the most plentiful floating mana on generic costs.
                let mut alloc = vec![0u32; per_max.len()];
                let mut left = *total;
                let mut order: Vec<usize> = (0..per_max.len()).collect();
                order.sort_by_key(|&i| core::cmp::Reverse(per_max[i]));
                for i in order {
                    let add = left.min(per_max[i]);
                    alloc[i] += add;
                    left -= add;
                }
                Response::Allocate(alloc)
            }
            // D-110: it is asked only when what some of the mana carries would apply here
            // (the spell can't be countered, a scry or a card when it is spent): spend that
            // mana first, plain mana last.
            (ChoiceKind::SpendMana { .. }, Primitive::Allocate { total, per_max, .. }) => {
                let mut alloc = vec![0u32; per_max.len()];
                let mut left = *total;
                let mut order: Vec<usize> = (0..per_max.len()).collect();
                order.sort_by_key(|&i| {
                    matches!(d.options[i], OptionDesc::PoolMana { ability: None, .. })
                });
                for i in order {
                    let add = left.min(per_max[i]);
                    alloc[i] += add;
                    left -= add;
                }
                Response::Allocate(alloc)
            }
            (ChoiceKind::PayMana, Primitive::PickN { .. }) => {
                // The cheapest mana first: tap what stays before sacrificing what doesn't
                // (Treasure), before paying mana for mana, taking damage or paying life,
                // and sacrifice another permanent last (D-066).
                let price = |i: usize, o: &OptionDesc| match o {
                    OptionDesc::ExileForMana { .. } => 12,
                    OptionDesc::ActivateAbility { .. } => 1,
                    OptionDesc::TapForMana {
                        ability: Some(a), ..
                    } => match self.catalog.ability(*a) {
                        // D-252b. A leading filter can complete the
                        // payment from the pool. Later entries may cycle.
                        AbilityDef::Mana { cost, .. } if cost.only_mana() => {
                            if i == 0 {
                                0
                            } else {
                                u32::MAX
                            }
                        }
                        AbilityDef::Mana { cost, then, .. } => {
                            u32::from(cost.sacrifice_self) * 2
                                + u32::from(cost.exert_self) * 2
                                + u32::from(cost.mana.is_some())
                                + u32::from(then.is_some()) * 3
                                + cost.life * 4
                                + u32::from(cost.energy > 0) * 2
                                + u32::from(cost.remove_counters.is_some()) * 4
                                + u32::from(cost.sacrifice.is_some()) * 20
                        }
                        _ => 0,
                    },
                    _ => 0,
                };
                let best = (0..d.options.len())
                    .min_by_key(|&i| {
                        let extra = match &d.options[i] {
                            OptionDesc::TapForMana { source, .. }
                            | OptionDesc::ExileForMana { source, .. } => Self::find(v, *source)
                                .and_then(|o| o.mana_life_tax)
                                .map_or(0, |n| n.get().saturating_mul(4)),
                            _ => 0,
                        };
                        (price(i, &d.options[i]).saturating_add(extra), i)
                    })
                    .unwrap_or(0);
                Response::Pick(vec![best])
            }
            // "You may draw", "its controller may search their library": what a "may"
            // offers is nearly always worth having.
            // A permanent controlled by someone else should not
            // receive the counters. Make the tokens in that case.
            (
                ChoiceKind::Fabricate { source, .. } | ChoiceKind::Endure { object: source, .. },
                _,
            ) => {
                let counters = Self::find(v, source).is_some_and(|o| o.controller == Self::me(v));
                let choice = if counters {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                };
                Response::Pick(vec![
                    d.options.iter().position(|o| *o == choice).unwrap_or(0),
                ])
            }
            (ChoiceKind::TapOrUntap { object, untap }, _) => {
                // A response may have changed which action is possible.
                let yes =
                    Self::find(v, object).is_some_and(|o| (o.controller == Self::me(v)) == untap);
                let answer = if yes {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                };
                Response::Pick(vec![
                    d.options.iter().position(|o| *o == answer).unwrap_or(0),
                ])
            }
            // D-477. Take one free copy. Always accepting on a copy
            // can create a voluntary loop even when hands are empty.
            (ChoiceKind::MayCopySpell { is_copy }, _) => {
                let answer = if is_copy {
                    OptionDesc::Decline
                } else {
                    OptionDesc::Accept
                };
                Response::Pick(vec![
                    d.options.iter().position(|o| *o == answer).unwrap_or(0),
                ])
            }
            (
                ChoiceKind::AdditionalCopyFirst
                | ChoiceKind::MayAbility
                | ChoiceKind::SurveilExtra { .. }
                | ChoiceKind::Exert { .. },
                _,
            ) => Response::Pick(vec![
                d.options
                    .iter()
                    .position(|o| matches!(o, OptionDesc::Accept))
                    .unwrap_or(0),
            ]),
            // CR 701.21a: declining echo has no cost once the source is gone
            // or someone else controls it.
            (ChoiceKind::PayEcho { source }, _)
                if !v
                    .battlefield
                    .iter()
                    .any(|o| o.id == source && o.controller == d.player) =>
            {
                Response::Pick(vec![
                    d.options
                        .iter()
                        .position(|o| matches!(o, OptionDesc::Decline))
                        .unwrap_or(0),
                ])
            }
            // Leave a few mana value points of headroom before taking a risk.
            (ChoiceKind::ExileAgain { total, limit }, _) => {
                let more = total == 0 || total.saturating_add(4) <= u32::from(limit);
                Response::Pick(vec![
                    d.options
                        .iter()
                        .position(|o| matches!(o, OptionDesc::Accept) == more)
                        .unwrap_or(0),
                ])
            }
            // A new look can be offered repeatedly. Keep the current
            // group rather than paying down to zero life.
            (ChoiceKind::PayToLookAgain, _) => Response::Pick(vec![
                d.options
                    .iter()
                    .position(|o| matches!(o, OptionDesc::Decline))
                    .unwrap_or(0),
            ]),
            // Paying is nearly always right: it is offered only when it can be afforded,
            // and it buys the effect or stops the harm — an opponent's "unless that player
            // pays {1}" is a card (or a Treasure) they don't get.
            (
                ChoiceKind::PayUnlessCost
                | ChoiceKind::PayEcho { .. }
                | ChoiceKind::PayOptionalCost(_),
                _,
            ) => Response::Pick(vec![
                d.options
                    .iter()
                    .position(|o| match o {
                        OptionDesc::Accept => true,
                        OptionDesc::PayCost { cost } => {
                            cost.life == 0 || i64::from(cost.life) < Self::life(v, me)
                        }
                        _ => false,
                    })
                    .or_else(|| d.options.iter().position(|o| *o == OptionDesc::Decline))
                    .unwrap_or(0),
            ]),
            // Remove beneficial counters from opposing permanents
            // and harmful counters from our own when unambiguous.
            (ChoiceKind::AsEnters { ability, .. }, Primitive::PickN { min: 0, max })
                if matches!(
                    self.catalog.ability(ability),
                    AbilityDef::Replacement {
                        with: ReplaceWith::EntersByRemovingCounters { .. },
                        ..
                    }
                ) =>
            {
                Response::Pick(
                    d.options
                        .iter()
                        .enumerate()
                        .filter_map(|(i, o)| {
                            let OptionDesc::Card { card } = o else {
                                return None;
                            };
                            let c = Self::find(v, *card)?;
                            c.counters
                                .iter()
                                .all(|(kind, _)| harmful(*kind) == (c.controller == Self::me(v)))
                                .then_some(i)
                        })
                        .take(*max)
                        .collect(),
                )
            }
            (ChoiceKind::AsEnters { ability, .. }, Primitive::PickN { min, .. })
                if matches!(
                    self.catalog.ability(ability),
                    AbilityDef::Replacement {
                        with: ReplaceWith::EntersOnlyIfYou(AsEnters::SacrificeLands { .. }),
                        ..
                    }
                ) =>
            {
                self.pick_worst(v, d, *min, value)
            }
            // Devour small tokens first. A creature with no
            // printed toughness needs at least one sacrifice.
            (ChoiceKind::AsEnters { ability, .. }, Primitive::PickN { min: 0, .. })
                if matches!(
                    self.catalog.ability(ability),
                    AbilityDef::Replacement {
                        with: ReplaceWith::Devour { .. },
                        ..
                    }
                ) =>
            {
                let picks: Vec<usize> = d
                    .options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, o)| {
                        let OptionDesc::Card { card } = o else {
                            return None;
                        };
                        let c = Self::find(v, *card)?;
                        (c.token && c.power.unwrap_or(0) <= 1 && c.toughness.unwrap_or(0) <= 1)
                            .then_some(i)
                    })
                    .collect();
                if picks.is_empty() && self.catalog.get(ability.card).toughness == Some(0) {
                    self.pick_worst(v, d, 1, value)
                } else {
                    Response::Pick(picks)
                }
            }
            (
                ChoiceKind::AsEnters {
                    ability, tapped, ..
                },
                _,
            ) => Response::Pick(vec![self.as_enters(v, d, ability, tapped)]),
            // Phase out our permanents targeted by opposing spells
            // or abilities still waiting on the stack.
            (ChoiceKind::PhaseOut, Primitive::PickN { max, .. }) => Response::Pick(
                d.options
                    .iter()
                    .enumerate()
                    .filter_map(|(i, o)| {
                        let OptionDesc::Card { card } = o else {
                            return None;
                        };
                        v.stack
                            .iter()
                            .any(|item| {
                                item.controller != Self::me(v)
                                    && item.targets.contains(&Target::Object(*card))
                            })
                            .then_some(i)
                    })
                    .take(*max)
                    .collect(),
            ),
            // Proliferate: its own permanents with +1/+1 counters, others' with -1/-1
            // counters (and none with both).
            (ChoiceKind::Proliferate, Primitive::PickN { max, .. }) => Response::Pick(
                d.options
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| match o {
                        OptionDesc::Card { card } => Self::find(v, *card).is_some_and(|c| {
                            let has = |k| c.counters.iter().any(|(kind, n)| *kind == k && *n > 0);
                            let (plus, minus) =
                                (has(CounterKind::PlusOne), has(CounterKind::MinusOne));
                            if c.controller == Self::me(v) {
                                plus && !minus
                            } else {
                                minus && !plus
                            }
                        }),
                        _ => false,
                    })
                    .map(|(i, _)| i)
                    .take(*max)
                    .collect(),
            ),
            (ChoiceKind::AdjustCounter, Primitive::PickN { .. }) => {
                let choice = d
                    .options
                    .iter()
                    .position(|o| {
                        let OptionDesc::AdjustCounter { object, kind, add } = *o else {
                            return false;
                        };
                        // A time counter delays a suspended spell.
                        let delays =
                            kind == CounterKind::TIME && v.exile.iter().any(|c| c.id == object);
                        let mine =
                            Self::find(v, object).is_some_and(|c| c.controller == Self::me(v));
                        add == (mine != (delays || harmful(kind)))
                    })
                    .unwrap_or(0);
                Response::Pick(vec![choice])
            }
            (ChoiceKind::ChooseCounter, Primitive::PickN { .. }) => {
                let i = d
                    .options
                    .iter()
                    .position(|o| {
                        let OptionDesc::ExistingCounter { target, kind } = *o else {
                            return false;
                        };
                        let mine = match target {
                            Target::Player(p) => p == Self::me(v),
                            Target::Object(id) => {
                                Self::find(v, id).is_some_and(|c| c.controller == Self::me(v))
                            }
                        };
                        mine != harmful(kind)
                    })
                    .unwrap_or(0);
                Response::Pick(vec![i])
            }
            // Prefer a useful removal over leaving the quantity
            // unused. Use the least useful options last if forced.
            (
                ChoiceKind::RemoveCounters | ChoiceKind::MoveCounters,
                Primitive::Allocate { total, per_max, .. },
            ) => {
                let mut order: Vec<_> = (0..per_max.len()).collect();
                order.sort_by_key(|&i| {
                    if let OptionDesc::CounterMove { to, kind, .. } = d.options[i] {
                        return match to.and_then(|t| Self::find(v, t)) {
                            Some(card) if (card.controller == Self::me(v)) != harmful(kind) => 0,
                            None => 1,
                            _ => 2,
                        };
                    }
                    let OptionDesc::CounterShare {
                        from,
                        kind: Some(kind),
                    } = d.options[i]
                    else {
                        return 1;
                    };
                    let mine = match from {
                        Target::Player(p) => p == Self::me(v),
                        Target::Object(o) => {
                            Self::find(v, o).is_some_and(|c| c.controller == Self::me(v))
                        }
                    };
                    if mine == harmful(kind) { 0 } else { 2 }
                });
                let mut shares = vec![0; per_max.len()];
                let mut left = *total;
                for i in order {
                    shares[i] = left.min(per_max[i]);
                    left -= shares[i];
                }
                Response::Allocate(shares)
            }
            // "Draw up to N cards": all of them.
            (
                ChoiceKind::ChooseCoinCount | ChoiceKind::DrawUpTo,
                Primitive::PickNumber { max, .. },
            ) => Response::Number(*max),
            // "Untap up to N lands": its own permanents, as many as allowed.
            (ChoiceKind::Untap, Primitive::PickN { max, .. }) => Response::Pick(
                d.options
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| match o {
                        OptionDesc::Card { card } => {
                            Self::find(v, *card).is_some_and(|c| c.controller == Self::me(v))
                        }
                        _ => false,
                    })
                    .map(|(i, _)| i)
                    .take(*max)
                    .collect(),
            ),
            (
                ChoiceKind::Choose {
                    what: card_model::ChoiceOf::TwoPlayers,
                    ..
                },
                _,
            ) => {
                let mut picks: Vec<_> = (0..d.options.len()).collect();
                picks.sort_by_key(
                    |&i| matches!(d.options[i],OptionDesc::Player{player} if player==Self::me(v)),
                );
                picks.truncate(2);
                Response::Pick(picks)
            }
            (ChoiceKind::ReplaceCreatureType { object, to }, _) => {
                // Prefer a type visibly present on the permanent.
                let card = Self::find(v, object);
                let i = d.options.iter().position(|option| {
                    matches!(option, OptionDesc::CreatureType {name}
                    if *name!=to && card.is_some_and(|o|o.subtypes.iter().any(|s|s==name.name())))
                });
                Response::Pick(vec![i.unwrap_or(0)])
            }
            (ChoiceKind::Choose { .. }, _) => Response::Pick(vec![self.choose_value(v, d)]),
            _ => return self.fallback.decide(v, d),
        };
        if d.validate(&r).is_ok() {
            r
        } else {
            self.fallback.decide(v, d)
        }
    }
}
