//! Resolving the top object of the stack (CR 608). Text: docs/rules-notes/608-resolution.md.
//!
//! An effect resolves as an explicit **work list** inside the frame (D-020): each item is
//! one instruction (CR 608.2c "in the order written"). An instruction that changes the game
//! produces proposed events, which go through the replacement pipeline in an `ApplyFrame`
//! pushed on top of this frame (D-024). Resolution then resumes with the next item. Any
//! item can suspend for a choice (APNAP each-player choices, CR 101.4; replacement choices
//! inside an action, CR 616.1) and resume exactly where it stopped.

mod amounts;
mod attachments;
mod cast;
mod changes;
mod conditions;
mod continuous;
mod counter_effects;
mod counter_spells;
mod counters;
mod damage;
mod delayed;
mod dig;
mod discard;
mod distribution;
mod dungeon;
mod effects;
mod energy;
mod groups;
mod lasting;
mod library;
mod life;
mod linked;
mod movement;
mod payments;
mod permanents;
mod piles;
mod references;
mod reveals;
mod rolls;
mod sacrifice;
mod search;
mod spell_copies;
mod stack;
mod token_effects;
mod tokens;
mod turns;
mod visibility;
mod vote;
mod work;

use super::{ApplyFrame, Flow, Frame, Input};
use crate::actions::{GameAction, execute};
use crate::decision::{ChoiceKind, OptionDesc, Primitive};
use crate::events::{DamageTarget, Event};
use crate::ids::{CardInstanceId, ObjectId, PlayerId};
use crate::layers::{Characteristics, chars};
use crate::replacement::{MoveCause, Proposed};
use crate::stack::{StackKind, Target};
use crate::state::GameState;
use crate::targeting::is_legal;
use crate::triggers::condition_holds;
use crate::zones::Zone;
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use card_model::ContinuousEffect;
use card_model::{
    AbilityDef, Amount, Body, CardType, Condition, DamageBy, EachPlayerAction, Effect, Keyword,
    Measure, ObjRef, PermanentChoice, PlayerRef, Selector, TargetFilter, TargetRef,
};
use card_model::{CardDest, CardZone, ManifestMode, Take};
use core::ops::ControlFlow::{Break, Continue};
use counters::{
    add_existing_counter, chosen_counter_placements, double_counters, existing_counters, removable,
    remove_counters,
};
use damage::{damage_source_name, damage_sources};
use groups::{each_player_options, permanent_piles, picked_cards, power_choices};
use library::{card_fits, remaining_mana_value, shares_land_type, zone_cards};
use linked::among_noted;
use movement::{
    can_enter_under, can_put_onto_battlefield, card_dest, card_zone, move_to, move_with_cause,
};
use permanents::{back_face_to_enter, can_transform};
use serde::{Deserialize, Serialize};
use spell_copies::redirect_slots;
use stack::{counter_on_stack, stack_target_rules};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Work {
    /// CR 701.38. Voting and its consequences are part of one resolution.
    Voting(Box<vote::Voting>),
    ChooseVotedOwner {
        k: usize,
        voter: PlayerId,
    },
    /// D-491. Stable private object identities in the order offered.
    ChooseDamageSource(Vec<ObjectId>),
    /// D-845. The controller can return any subset of the
    /// targeted cards. The player choices precede a single move.
    ReturnTargets {
        cards: Vec<ObjectId>,
        controller: Option<PlayerId>,
        optional: bool,
    },
    /// Perform `effect` for the `k`-th chosen mode (targets = `targets[k]`).
    Eval {
        k: usize,
        effect: Box<Effect>,
    },
    /// CR 608.2h. Use the type set of the first sacrifice before
    /// its move. Each group records actual sacrifices separately.
    OfferMatchingSacrifices {
        k: usize,
        start: usize,
        life_loss: u32,
        draw: u32,
    },
    AfterMatchingSacrifices {
        k: usize,
        start: usize,
        life_loss: u32,
        draw: u32,
    },
    /// CR 608.2d. Choose a single card or up to N cards from
    /// a previously identified group to put onto the battlefield.
    ChooseEntry {
        cards: Vec<ObjectId>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        entering: Vec<ContinuousEffect>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        up_to: Option<usize>,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        tapped: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        counters: Option<(card_model::CounterKind, u32)>,
    },
    /// CR 608.2d. One marked card in exile, chosen on resolution.
    ChooseMarkedExile(card_model::CounterKind),
    /// CR 607.3. One card linked to the original source.
    ChooseLinkedCard,
    /// CR 406.3, 608.2d. Check all public land cards belonging to
    /// the same player, after the top-card move has completed.
    PutExiledLands {
        owner: PlayerId,
    },
    /// D-957. One land from these newly exiled cards only.
    PutOneExiledLand,
    /// D-374. The ability's controller makes this nontargeted choice.
    ChooseOpponent {
        k: usize,
        action: card_model::OpponentAction,
    },
    /// D-375. A choice from the actual public destinations of this mill.
    RecoverMilled {
        cards: Vec<Selector>,
        must: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        up_to: Option<usize>,
    },
    /// CR 121.5, 609.3. A private selection from the cards still in hand.
    ChooseDrawn {
        count: u8,
        life: u32,
    },
    OrderDrawn {
        life: u32,
    },
    PayForDrawn {
        card: ObjectId,
        life: u32,
    },
    /// "You may [effect]": ask the controller, then perform it or not.
    May {
        k: usize,
        effect: Box<Effect>,
    },
    /// CR 101.4: players choose in APNAP order (later players know earlier choices,
    /// 101.4b); then all the actions happen simultaneously.
    EachPlayerChoose {
        choice: PlayerChoice,
        /// How many each player chooses (all they can, if fewer).
        n: u32,
        order: Vec<PlayerId>,
        next: usize,
        chosen: Vec<(PlayerId, Vec<ObjectId>)>,
    },
    /// Players choose cards in a zone of their own, in APNAP order, and then all the
    /// chosen cards are put somewhere at once (CR 101.4). In a library this is a search
    /// (CR 701.23; several players: 701.23i).
    ChooseCards {
        spec: Box<ChooseSpec>,
        order: Vec<PlayerId>,
        next: usize,
        chosen: Vec<(PlayerId, Vec<ObjectId>)>,
        /// The player choosing now has said they will ("may search": `spec.optional`).
        #[serde(default)]
        willing: bool,
        /// The cards the player choosing now has chosen so far, where they choose one at a
        /// time (`spec.share_land_type`).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        partial: Vec<ObjectId>,
        /// The hand cards revealed or looked at so far (`spec.shown`), which stop being so
        /// once the chosen cards have moved (CR 701.20a).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        showing: Vec<ObjectId>,
    },
    /// D-481. Deal with competing effects for each find before
    /// moving those cards. Each pair is the searcher and their card.
    GrantSearch {
        found: Vec<(PlayerId, ObjectId)>,
        granted: Vec<PlayerId>,
    },
    /// CR 701.24: these players shuffle their libraries.
    Shuffle {
        players: Vec<PlayerId>,
    },
    /// Put cards somewhere. Two or more going to the top or bottom of `player`'s library
    /// are put there in an order chosen by `by` — their owner (CR 401.4), or the player an
    /// effect has put them there "in any order" — unless `random`.
    Place {
        player: PlayerId,
        by: PlayerId,
        cards: Vec<ObjectId>,
        to: CardDest,
        random: bool,
        ordered: bool,
    },
    /// CR 701.42. Choose by current characteristics, then verify physical cards in exile.
    Meld {
        primary: alloc::string::String,
        partner: alloc::string::String,
        kind: card_model::CardType,
        result: alloc::string::String,
    },
    JoinMeld {
        primary: alloc::string::String,
        partner: alloc::string::String,
        result: alloc::string::String,
        other: ObjectId,
    },
    /// D-1326. Reuse the existing remembered set across all iterations.
    RepeatExileCast {
        k: usize,
        limit: u16,
    },
    /// D-691. Persist the current private group through the decision.
    RepeatLook {
        count: u32,
        life: u32,
        looking: Vec<ObjectId>,
    },
    /// CR 701.22 / 701.25. Start a simultaneous look. An older
    /// save may already have offered the first player a split.
    Scry {
        players: Vec<PlayerId>,
        n: u32,
        surveil: bool,
        looking: Vec<ObjectId>,
    },
    /// D-494. Finish all personal choices before revealing any of
    /// them. Each person gets the same prompts on a private look.
    DigGroups {
        piles: Vec<LibraryGroup>,
        player: usize,
        category: usize,
        spec: Box<DigSpec>,
    },
    /// "Look at the top `n` cards of `player`'s library; put some somewhere and the rest
    /// somewhere else." `chooser` — the effect's controller — looks, picks and orders.
    /// `looking`: the cards, top first, once they look.
    Dig {
        player: PlayerId,
        chooser: PlayerId,
        n: u32,
        spec: Box<DigSpec>,
        looking: Vec<ObjectId>,
    },
    /// D-933. Keep a public selection visible through battlefield
    /// entry choices. The immediately following shuffle ends it.
    RevealedForEntry(Vec<ObjectId>),
    /// Zone changes about to be proposed. An Aura that would be put onto the battlefield
    /// without being cast needs something to enchant first (CR 303.4f–g); `checked` moves
    /// have been looked at.
    Move {
        moves: Vec<Proposed>,
        checked: usize,
    },
    /// CR 118.12: `player` may pay `cost` now; then `paid` or `unpaid` is performed.
    Pay {
        k: usize,
        player: PlayerId,
        cost: Box<card_model::Cost>,
        paid: Box<Effect>,
        unpaid: Box<Effect>,
    },
    /// "[That player] may [effect]": `player`, not the controller, decides (CR 608.2d:
    /// the player the instruction names makes its choices).
    PlayerMay {
        k: usize,
        player: PlayerId,
        effect: Box<Effect>,
    },
    /// "If you do, [then]": the instruction before it has been carried out; `then` happens
    /// if that changed anything — any event since `since` (`GameState::event_count`). An
    /// instruction with nothing left to act on (the card is gone) does nothing at all.
    IfDone {
        k: usize,
        then: Box<Effect>,
        since: u64,
    },
    /// CR 106.4. The recipient chooses one type unless a different
    /// player was instructed to choose the color (D-1786).
    AddManaOf {
        player: PlayerId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chooser: Option<PlayerId>,
        of: Vec<crate::mana::ManaType>,
        count: u32,
    },
    /// The instruction being noted ([`Effect::Note`]) has been performed: the tokens it
    /// created join "those cards", and noting stops.
    EndNote,
    /// One chosen mode is done: what it noted means nothing to the next (CR 700.2).
    ForgetNoted,
    /// A "lose life" instruction has been carried out: the life the players lost to it
    /// ("the life lost this way") is how far each of these players' life totals went
    /// down from what it was before it (`before`), negative changes counting as none.
    LifeLost {
        before: Vec<(PlayerId, i32)>,
    },
    /// For a bounded untap instruction the controller chooses among the tapped ones that
    /// match, then they are untapped.
    UntapChosen {
        what: Box<card_model::Selector>,
        n: u32,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        must: bool,
    },
    /// D-683. The choice is made at this instruction, not at casting.
    ChooseForKeywords {
        k: usize,
        pool: Vec<ObjectId>,
        keywords: Vec<Keyword>,
    },
    /// CR 608.2g (D-103): the controller casts [or plays] up to `left` of `cards` now.
    PlayNow {
        /// D-473. Override the caster without changing the controller
        /// of the spell that grants the permission.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caster: Option<PlayerId>,
        /// CR 118.14. Only for this cast, including the price preview.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        any_type: bool,
        /// CR 608.2g. When present, refresh the caster's hand and
        /// graveyard on each iteration and debit the chosen spell.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shared_limit: Option<u32>,
        /// D-2500. Ask even if no card from this private group is legal.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        private_hand: bool,
        cards: Vec<ObjectId>,
        cast_only: bool,
        spells: Vec<card_model::Selector>,
        free: bool,
        optional: bool,
        left: Option<u32>,
        /// D-171: evaluate alternative spell faces separately (CR 601.3e).
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        faces: bool,
    },
    /// CR 701.34a: the controller proliferates.
    Proliferate,
    /// D-1133. The count fixed before the first proliferation,
    /// independent of replacements affecting each one.
    RemainingProliferations(u32),
    /// `player` chooses how many cards, up to `max`, to draw; then draws them.
    DrawUpTo {
        player: PlayerId,
        max: u32,
    },
    /// CR 115.7: the controller chooses new targets for the spell or ability `object`, slot
    /// by slot (`chosen` so far, all its targets in order); `single`: "change the target"
    /// (115.7a), else "choose new targets" (115.7d).
    ChangeTargets {
        object: ObjectId,
        single: bool,
        chosen: Vec<Target>,
        /// The targets of a copy just put on the stack (CR 707.10c): every final target
        /// "becomes the target", not only the changed ones (D-089).
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        fresh: bool,
        /// D-1752. Mandatory reselection after copying, excluding
        /// the resolving controller and that player's permanents.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        random_others: bool,
    },
    /// CR 101.4. All types are announced before the first entry.
    ReturnChosenTypes {
        pending: Vec<PlayerId>,
        types: Vec<card_model::CreatureType>,
    },
    /// "Choose a creature type." (CR 608.2c): the controller chooses now; the instructions
    /// after it read the choice (`ResolveFrame::chosen`).
    Choose {
        what: card_model::ChoiceOf,
    },
    /// CR 709.5f–g. A nontargeted instruction chooses the Room first.
    ChooseRoom,
    ChooseDoor {
        object: ObjectId,
        allow_lock: bool,
    },
    /// CR 608.2d (D-113): `chooser` picks one of `options` (of mode `k`) now; it happens.
    ChooseOne {
        k: usize,
        chooser: PlayerId,
        options: Vec<Effect>,
    },
    /// CR 707.10: `remaining` more copies of the spell or ability `original` to put on the
    /// stack, one at a time; `new_targets`: its controller may choose new targets for each
    /// before the next is made (CR 707.10c).
    CopySpell {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        haste_and_sacrifice: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        copier: Option<PlayerId>,
        original: ObjectId,
        remaining: u32,
        /// CR 707.10d. One forced target per ordinary copy, next at the end.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        fixed_targets: Vec<ObjectId>,
        /// D-625. Compute once, before making any of the copies.
        #[serde(default, skip_serializing_if = "is_zero")]
        extra: u32,
        new_targets: bool,
        except: Vec<card_model::CopyExcept>,
    },
    /// CR 701.3 (D-114): attach each of `what` (first one first) to one of `hosts` — the
    /// one its controller chooses when there are several (CR 301.5c, 303.4d).
    Attach {
        what: Vec<ObjectId>,
        hosts: Vec<ObjectId>,
        /// D-2200. An explicit instruction to choose a host.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        chooser: Option<PlayerId>,
    },
    /// CR 701.20a, 701.20e (D-117): the part of the effect these revealed or looked-at
    /// hand cards mattered to is done; those still in a hand stop being shown.
    EndShown {
        cards: Vec<ObjectId>,
    },
    /// CR 701.16a, 608.2h: players and number fixed when the instruction was reached.
    /// Only one creation batch is in flight at a time, including replacement choices.
    Investigate {
        token: card_model::CardDefId,
        players: Vec<PlayerId>,
        remaining: u32,
    },
    /// CR 701.47a: choose from the Armies after token replacements.
    Amass {
        k: usize,
        subtype: card_model::CreatureType,
        count: u32,
        remember: bool,
    },
    /// Apply the additional type after the counters and their replacements.
    AmassType {
        k: usize,
        subtype: card_model::CreatureType,
        count: u32,
        army: Option<ObjectId>,
    },
    /// CR 608.2d. A choice on resolution between kinds of counters
    /// to remove, including an unused amount if allowed.
    RemoveCounters {
        from: Target,
        available: Vec<(card_model::CounterKind, u32)>,
        total: u32,
        up_to: bool,
    },
    /// CR 701.44d. Either one explorer repeated `times` or a group
    /// exploring once each, one at a time in the players' chosen order.
    Explore {
        remaining: Vec<ActingPermanent>,
        times: u32,
        /// CR 614.5. A continuation from one already replaced event.
        #[serde(default)]
        replaced: bool,
    },
    /// After any counter replacements, choose whether to move this card.
    ExploreGraveyard {
        player: PlayerId,
        card: ObjectId,
    },
    /// After any zone-change replacements, complete the instruction.
    Explored {
        explorer: ActingPermanent,
        revealed: Option<(ObjectId, bool)>,
    },
    /// After the draws, discards and any counters and replacements.
    Connived {
        actor: ActingPermanent,
        count: u32,
    },
    /// CR 702.85a: examine the last card exiled, then exile another
    /// or offer to cast the match. The exiled cards are noted in order.
    Cascade,
    /// D-1066. Only new cards that actually reached exile count.
    ExileToManaValue {
        remaining: u32,
        seen: usize,
        previous: Option<ObjectId>,
    },
    /// D-473. Use the player's and spell's last known information.
    MillForSpell {
        player: PlayerId,
        name: alloc::string::String,
    },
    OrderMilled {
        player: PlayerId,
        cards: Vec<CardInstanceId>,
    },
    /// D-1205. Read each library to its own first match. Card
    /// identities and the last tops survive replacement choices.
    ExileForCast {
        rule: card_model::ExileForCast,
        players: Vec<PlayerId>,
        found: Vec<ObjectId>,
        seen: usize,
        previous: Vec<ObjectId>,
        value: u32,
    },
    FindDifferent {
        player: PlayerId,
        name: alloc::string::String,
    },
    /// Put the cards left in exile back on the bottom of the library.
    ReturnCascaded,
    /// Randomize just the cards that returned, after replacements.
    RandomBottom {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        library: Option<PlayerId>,
        cards: Vec<CardInstanceId>,
    },
    /// CR 705.2. Ask before the draw. Suspended flips keep their
    /// own tally, not a tally on the source permanent.
    FlipCoin {
        k: usize,
        player: PlayerId,
        count: Option<u32>,
        no_call: bool,
        flipped: u32,
        wins: u32,
        #[serde(default)]
        doublers: u32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        coins: Vec<Coin>,
        won_or_heads: Box<Effect>,
        lost_or_tails: Box<Effect>,
    },
    /// The value in scope for a branch. Pop after the last of its
    /// instructions, even after suspending for a player or a replacement.
    Outcome(u32),
    /// CR 118.3c. A mandatory cost already covered by floating mana.
    PayAvailable {
        cost: Box<card_model::Cost>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<u32>,
    },
    /// CR 701.57a. Same search as cascade, with an inclusive bound.
    Discover {
        limit: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<PlayerId>,
    },
    /// Move the match to hand only if the player didn't cast it.
    DiscoverHand {
        card: ObjectId,
    },
    /// Restore the surrounding instruction's notes, then record the
    /// completed action after the library bottom has been randomized.
    Discovered {
        limit: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<PlayerId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reward: Option<(card_model::CardDefId, u32)>,
        noted: Vec<NotedCard>,
        noting: Option<Noting>,
    },
    /// CR 701.40e, 701.58e. A separate entry per card. Only
    /// manifest dread lets the player look before deciding.
    Manifest {
        player: PlayerId,
        how: ManifestMode,
        remaining: u32,
        looking: Vec<ObjectId>,
    },
    /// CR 701.40f, 701.58f, 701.62a. Check that entry happened
    /// before putting any cards left from the look in the graveyard.
    AfterManifest {
        player: PlayerId,
        card: ObjectId,
        looking: Vec<ObjectId>,
    },
    ManifestedDread {
        player: PlayerId,
    },
    /// CR 702.35a. The card's owner, even on a copied trigger,
    /// chooses whether to cast for the madness cost.
    Madness {
        card: ObjectId,
        ability: card_model::AbilityId,
    },
    /// CR 608.2d. Choose a face-down permanent on resolution.
    ChooseTurnUp {
        what: Box<Selector>,
        optional: bool,
    },
    /// One of the offered permanents is transformed without targeting.
    TransformChoice {
        options: Vec<ObjectId>,
    },
    /// Choose any subset of eligible opponents for Myriad.
    Myriad,
    /// D-1055. Choose from the live set after the previous
    /// instruction and its replacements have finished.
    ChooseCopyModel {
        options: Vec<ObjectId>,
        optional: bool,
        until_end_of_turn: bool,
    },
    /// CR 701.36a. Choose the original as this instruction resolves.
    Populate {
        /// Choose an ordinary permanent rather than populating.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        permanent: bool,
        options: Vec<ObjectId>,
        gains: Vec<card_model::Keyword>,
        tapped: bool,
        attacking: bool,
    },
    /// CR 702.123a. Choose on resolution, before replacement.
    Fabricate {
        k: usize,
        count: u32,
    },
    /// CR 122.5. Collect all shares before a single Apply batch.
    MoveCounters(CounterMoves),
    /// CR 607.2a. Wait until after any replacement and movement.
    LinkExile,
    /// CR 106.4, 608.2d. The complete amount is known at this point.
    AddManaCombination {
        player: PlayerId,
        of: Vec<crate::mana::ManaType>,
        count: u32,
    },
    /// CR 118.12a. Pay by tapping the identified entrant.
    TapEntrant {
        k: usize,
        player: PlayerId,
        entrant: ObjectId,
        unpaid: Box<Effect>,
    },
    /// CR 611.2c. The creation instruction may include replacements
    /// and decisions. Only grant to its new tokens once they have entered.
    GrantCreatedTokens {
        k: usize,
        tokens_from: u32,
        keywords: Vec<card_model::Keyword>,
        until_end_of_turn: bool,
    },
    /// CR 701.20e, 608.2c. One private look, up to three destinations.
    DivideThree {
        places: card_model::ThreeDestinations,
        looking: Vec<ObjectId>,
    },
    /// D-433. Selected permanents and totals just before placement.
    PhaseProliferated {
        before: Vec<(ObjectId, u64)>,
    },
    TapForX {
        k: usize,
        what: Vec<Selector>,
        paid: Box<Effect>,
    },
    /// D-378. The source is fixed. Choose only the slot to change.
    Redirect {
        object: ObjectId,
        all: bool,
    },
    /// D-472. This instruction's face-up exiles alone count.
    UniqueExile {
        seen: Vec<card_model::CardDefId>,
        step: UniqueStep,
    },
    /// D-591. Public counters before the opponents' draws.
    CountDrawingOpponents {
        before: Vec<(PlayerId, u32)>,
        /// D-1321. Put the reward on the source instead of drawing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        counters: Option<(usize, card_model::CounterKind)>,
        /// D-680. Count cards, including draws redirected to another player.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        per_card: bool,
    },
    /// CR 401.4, 401.7. Only cards actually placed together
    /// in this library may be arranged.
    OrderAtDepth {
        player: PlayerId,
        originals: Vec<ObjectId>,
        /// D-1736. Secondary physical cards have no zone entry of
        /// their own. Retain the departing permanent for each one.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        additional: Vec<(ObjectId, CardInstanceId)>,
        /// D-1054. None uses the original fixed depth.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        end: Option<CardDest>,
    },
    /// CR 101.4. Complete the public choices before moving anything.
    ChooseLibraryEnds {
        groups: Vec<(PlayerId, Vec<ObjectId>)>,
        chosen: Vec<(PlayerId, Vec<ObjectId>)>,
    },
    /// D-593. After accepting the optional payment.
    PayForLifeGainDraw {
        k: usize,
    },
    /// D-905. Only the amount of life remains to be chosen.
    PayLifeForDraw {
        k: usize,
    },
    /// CR 701.50c. Each choice waits for the previous connive.
    ConniveOrder {
        remaining: Vec<ActingPermanent>,
    },
    /// D-621. Only the cards actually found and still in the library.
    DivideFound {
        opponent: PlayerId,
        choose: u32,
        to_hand: bool,
    },
    /// D-471. All cards remain revealed in the library through
    /// the final decision on graveyard order.
    Piles {
        cards: Vec<ObjectId>,
        step: PileStep,
    },
    /// Replacement decisions can suspend a pile move.
    FinishPiles(Vec<ObjectId>),
    /// CR 702.95a. The other entrant is fixed, the source's own entry is open.
    Soulbond,
    /// D-951. Separate nontargeted creature and Equipment choices.
    Unattach {
        host: Option<ObjectId>,
        keyword: Keyword,
    },
    /// CR 701.3. Determine the legal attachments and order their timestamps.
    AttachAny {
        host: ObjectId,
        auras: bool,
        equipment: bool,
    },
    OrderAttachments {
        host: ObjectId,
    },
    /// D-575. The host is identified before mana abilities can
    /// change which objects remain on the battlefield.
    OfferHostCopy {
        host: ObjectId,
        cost: Box<card_model::Cost>,
        token: card_model::CardDefId,
    },
    PaidHostCopy {
        host: ObjectId,
        original: Box<crate::copy::Copiable>,
        token: card_model::CardDefId,
    },
    FallbackToken {
        token: card_model::CardDefId,
        tokens_from: u32,
    },
    /// CR 701.54. The emblem exists before the choice.
    ChooseRingBearer,
    /// CR 107.3f, 603.12. The controller agreed to pay.
    ReflexiveX {
        k: usize,
        ability: u16,
        color: Option<card_model::Color>,
    },
    /// D-703. APNAP, with all of one player's choices together.
    KeepByType {
        spec: card_model::KeepByType,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        vow: Option<u16>,
        pending: Vec<(PlayerId, CardType)>,
        chosen: Vec<(PlayerId, Vec<ObjectId>)>,
    },
    /// D-873, D-874. Only original face-down results qualify.
    GrantPrivatePlay {
        player: PlayerId,
        permission: card_model::ExilePlay,
    },
    /// D-513. The search and shuffle have finished.
    BargainCast {
        max_mana_value: u32,
    },
    /// Move only the same object if still uncast.
    UncastToHand {
        card: ObjectId,
    },
    /// D-740. One simultaneous round at a time. Remember physical
    /// cards until the replacement pipeline reports their destinations.
    ExileNonlands {
        players: Vec<PlayerId>,
        pending: Vec<(PlayerId, ObjectId, CardInstanceId)>,
        found: Vec<ObjectId>,
        /// D-964. When set, include lands and exclude one nonland
        /// before the controller may cast this many spells.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after_exclusion: Option<u32>,
    },
    OfferExiled {
        cards: Vec<ObjectId>,
        after_exclusion: Option<u32>,
    },
    /// D-704. Separated by counter and sacrifice replacement windows.
    SacrificeOthers {
        kept: Vec<ObjectId>,
    },
    BeginVowRestrictions {
        restriction: u16,
        kept: Vec<ObjectId>,
    },
    /// D-742, D-651. All choices are public before any opponent
    /// searches, draws or creates tokens.
    #[serde(alias = "OfferSearch")]
    Offer {
        remaining: Vec<PlayerId>,
        accepted: Vec<PlayerId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tokens: Option<TokenReward>,
    },
    OfferCreation {
        players: Vec<PlayerId>,
        token: card_model::CardDefId,
        count: u32,
    },
    RepeatSearch,
    /// One final shuffle per actual searcher, including misses.
    ShuffleSearchers(Vec<PlayerId>),
    /// D-700. Let only the controller look at the noted cards.
    LookInExile,
    /// CR 608.2c. The hand and library moves are separate.
    ExchangeHand,
    TakeForExchange,
    /// CR 201.4, 608.2c. Choose before inspecting any library.
    ChooseCardName {
        count: u32,
        k: usize,
        /// D-2040. Name before privately searching this opponent's zones.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        search: Option<PlayerId>,
    },
    RevealNamed(alloc::string::String),
    /// D-706. Keep the original private group through the choice.
    PeekDestination {
        n: u32,
        reveal_if: Option<Vec<Selector>>,
        /// D-1775. Minimum colored symbols and amount to add.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mana: Option<(u32, u32)>,
        looking: Vec<ObjectId>,
    },
    LandFallback {
        card: ObjectId,
    },
    /// D-707. Cards stay in the library while announcing a spell.
    FinishLibraryCast {
        kind: card_model::LibraryCast,
        cards: Vec<ObjectId>,
    },
    /// D-708. Public group and earlier decisions persist during
    /// the per-type choices. The cards have not moved yet.
    RevealTypes {
        cards: Vec<ObjectId>,
        pending: Vec<CardType>,
        taken: Vec<ObjectId>,
    },
    TakeRevealedPair(Vec<ObjectId>),
    /// D-709. This exact group was seen before the sacrifice.
    AfterLookSacrifice {
        looking: Vec<ObjectId>,
        noted_from: usize,
    },
    /// CR 702.94a. The same hand object, for its linked cost only.
    Miracle {
        card: ObjectId,
        ability: card_model::AbilityId,
    },
    /// D-719. Bind both parts to this resolution's choice.
    ColorEvasion {
        k: usize,
        toxic: Option<u32>,
        restrictions: [u16; 5],
    },
    /// D-772. Only the creature is targeted.
    ChooseHighestLife {
        k: usize,
        rule: u16,
    },
    /// D-776. Capture the original creatures before creation.
    FightCreatedTokens {
        rivals: Vec<ObjectId>,
        tokens_from: u32,
    },
    /// Pair the smaller group with distinct creatures in the
    /// larger group. Resolve all the fights at the same time.
    PairFights {
        unpaired: Vec<ObjectId>,
        pool: Vec<ObjectId>,
        pairs: Vec<(ObjectId, ObjectId)>,
    },
    /// D-1071. An optional choice during resolution.
    MayReturnSharingPermanentType,
    /// CR 608.2d. One public number for the next instruction.
    ChooseSweepNumber {
        k: usize,
        min: u8,
        max: u8,
        action: card_model::NumberedSweep,
    },
    /// D-777. The numbers remain private until everyone has
    /// chosen. Never publish a partial list.
    SecretNumbers {
        choices: Vec<(PlayerId, u32)>,
        draws: u32,
    },
    // D-777 and D-663 share these two phases. Preserve old saves.
    #[serde(rename = "DiscardAboveMinimum")]
    DiscardParticipatingHands {
        players: Vec<PlayerId>,
        draws: u32,
    },
    #[serde(rename = "DrawAboveMinimum")]
    DrawForParticipants {
        players: Vec<PlayerId>,
        draws: u32,
    },
    /// D-787. Candidates are determined when this instruction begins.
    CounterRecipient {
        /// CR 122.6. A chosen player may choose the creature and put
        /// the counters on it independently of the controller.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<PlayerId>,
        pool: Vec<ObjectId>,
        kind: card_model::CounterKind,
        count: u32,
        optional: bool,
    },
    DamageOpponentsAndGain {
        amount: u32,
    },
    /// D-657. Preserve the original X until damage has been computed.
    MeasureExcess {
        k: usize,
        damage: Box<Effect>,
        only: Option<u8>,
    },
    RepeatForSubtype {
        k: usize,
        token: alloc::string::String,
        subtype: card_model::CreatureType,
    },
    RepeatLandDraw {
        k: usize,
        tapped: bool,
        draws: u8,
    },
    /// CR 608.2g. Only a successful cast during this instruction
    /// prevents the subsequent damage.
    UnlessCast {
        k: usize,
        before: usize,
        amount: u32,
    },
    /// D-811. Keep secret answers here until the last opponent answers.
    OpponentsChoose {
        k: usize,
        choices: card_model::OpponentChoices,
        answers: Vec<(PlayerId, u8)>,
    },
    GroupReward {
        k: usize,
        reward: card_model::GroupReward,
        players: Vec<PlayerId>,
    },
    BorrowCreatures {
        k: usize,
        players: Vec<PlayerId>,
        selected: Vec<ObjectId>,
    },
    /// D-816. Calculate the cost after receiving the energy.
    PayForExchanged {
        k: usize,
    },
    /// CR 603.12a. Wait until all token creation and entry
    /// replacements have run before counting complete groups.
    TokenTriggers {
        k: usize,
        ability: u16,
        tokens_from: u32,
        token: card_model::CardDefId,
        count: u32,
    },
    /// D-982. Compare immediately after the replacement window,
    /// before any other instruction can change this source.
    CounterTriggers {
        k: usize,
        ability: u16,
        kind: card_model::CounterKind,
        before: u32,
    },
    /// CR 702.100b. Observe the placement immediately after Apply.
    AfterEvolve {
        object: ObjectId,
        before: u32,
    },
    /// D-984, D-1007. Keep the original objects and amounts across Apply.
    CounterResult {
        k: usize,
        kind: card_model::CounterKind,
        before: Vec<(ObjectId, u32)>,
        then: Box<Effect>,
    },
    /// D-990. Suspended while the controller picks one kind.
    AddExistingCounter {
        target: Target,
        /// D-2183. Multiple tokens from one creation share the choice.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        others: Vec<Target>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fixed: Option<card_model::CounterKind>,
        kinds: Vec<card_model::CounterKind>,
    },
    /// D-995. Continue after all counter replacement decisions.
    BecomeMonstrous {
        amount: u32,
    },
    /// D-997. Apply all changes together after the last choice.
    AdjustCounters {
        object: ObjectId,
        kinds: Vec<card_model::CounterKind>,
        choose_one: bool,
        changes: Vec<(card_model::CounterKind, bool)>,
    },
    /// D-656. Check each permanent after the placement batch.
    CounterRecipients {
        kind: card_model::CounterKind,
        before: Vec<(ObjectId, u32)>,
    },
    /// CR 400.7, 702.62a. Follow one move through its replacements.
    GrantSuspend(CardInstanceId),
    /// D-1007. One untargeted choice for simultaneous removals.
    ChooseRemoval {
        k: usize,
        pool: Vec<ObjectId>,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        one: bool,
        kind: card_model::CounterKind,
        then: Box<Effect>,
    },
    /// D-1010. Controller and size are fixed when endure is reached.
    Endure {
        object: ObjectId,
        player: PlayerId,
        count: u32,
    },
    /// D-663, D-672, D-1149. Collect all public choices before taking
    /// any action. Only the whole-table redraw starts with a discard.
    OfferRedraw {
        players: Vec<PlayerId>,
        next: usize,
        draws: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        life: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exclude: Option<PlayerId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        restriction: Option<u16>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        damage: Option<u32>,
    },
    RewardDrawers {
        before: Vec<(PlayerId, u32)>,
        amount: u32,
    },
    ChooseExiledForPlay,
    CastDefeated(ObjectId),
    /// D-684. No card identity is attached to the top-card option.
    RevealHandOrTop,
    /// D-1034. Pick one legal Equipment before any multi-host choice.
    ChooseEquipment {
        hosts: Vec<ObjectId>,
        from_source: bool,
        optional: bool,
    },
    /// D-1048. Only the actual incoming Equipment can attach.
    OfferEquipmentHost(CardInstanceId),
    /// CR 118.12. After all discard costs have been processed.
    UnpaidLifeLoss {
        players: Vec<PlayerId>,
        life: u32,
    },
    /// CR 608.2d. Choose among the entrants on this trigger.
    CopyOneEntrant,
    /// D-1112. For each unfinished library keep the remaining
    /// amount and last attempted top card, independent of the others.
    OpponentsExileToManaValue {
        progress: Vec<(PlayerId, u32, Option<ObjectId>)>,
        seen: usize,
    },
    /// D-1330. One replaceable roll per player, in APNAP order.
    AttackRolls {
        k: usize,
        rule: u16,
        sides: u16,
        players: Vec<PlayerId>,
        results: Vec<u32>,
    },
    /// D-1150. Empty before rolling. During tie choices the
    /// remaining dice keep their original positions and faces.
    RollDice {
        k: usize,
        roll: Box<card_model::DiceRoll>,
        extra: u32,
        faces: Vec<(u32, u32)>,
    },
    /// D-1153. After replacements and modifiers, before the rest
    /// of the instruction. Both values survive a suspended choice.
    ChooseRoll {
        k: usize,
        results: [u32; 2],
        then: Box<Effect>,
    },
    ChosenRoll {
        chosen: u32,
        other: u32,
    },
    /// CR 708.11. Wait for any as-turned-up counter placements.
    TurnUp(ObjectId),
    /// CR 725.1. Abort this resolution along with every older one.
    EndTurn,
    /// CR 118.12. Processed after each player has had a chance to pay.
    #[serde(rename = "RestrictAttacks")]
    PerPlayerRule {
        players: Vec<PlayerId>,
        rule: u16,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        during_their_next_turn: bool,
    },
    /// D-1229. CR 608.2g. The contiguous set of completed casts
    /// starts here. No player receives priority between them.
    CastOwnerLoss {
        before: usize,
    },
    /// CR 608.2h. Payments can change the count.
    AfterSacrificePayments {
        k: usize,
        players: Vec<PlayerId>,
        life: Box<Amount>,
    },
    /// CR 701.22c, 701.25b. Lock in all choices before any moves.
    ScryPlan {
        piles: Vec<LibraryGroup>,
        player: usize,
        step: ScryStep,
        surveil: bool,
    },
    ScryDone {
        counts: Vec<(PlayerId, u32)>,
        surveil: bool,
    },
    /// CR 701.20e. The look ends when the player finishes choosing a spell.
    FinishHandLook(Vec<ObjectId>),
    /// D-1364. All matches remain revealed during the choice.
    ChooseFound {
        player: PlayerId,
        found: Vec<ObjectId>,
        to: CardDest,
        decline_to_hand: bool,
    },
    /// CR 508.7. The effect's controller chooses an opponent of the attacker.
    ReselectAttack(ObjectId),
    /// D-1239. Resolve after all the accepted hands and draws.
    DamageParticipants {
        players: Vec<PlayerId>,
        amount: u32,
    },
    /// CR 706.2, 706.6. Tally only the results that were kept.
    DiceCounts {
        odd: u32,
        even: u32,
        maximum: u32,
    },
    /// CR 903.3. Choose which eligible commander defines X.
    ChooseCommanderManaValue,
    /// D-1294. Completed choices survive intervening replacements.
    DistributeBenefits {
        chosen: Vec<PlayerId>,
        token: card_model::CardDefId,
    },
    /// CR 707.10d. Stack order, bottom copy first.
    OrderCopies {
        original: ObjectId,
        controller: PlayerId,
        targets: Vec<ObjectId>,
    },
    /// CR 700.3. Keep the battlefield order, including for empty piles.
    DividePermanents {
        player: PlayerId,
        cards: Vec<ObjectId>,
        first: Option<Vec<ObjectId>>,
    },
    /// D-1377. A nonempty list waits for a host selection.
    /// An empty list waits for the relative timestamp order.
    AssignAttachments {
        remaining: Vec<ObjectId>,
        chosen: Vec<(ObjectId, ObjectId)>,
    },
    /// CR 111.1. Capture the tokens actually created, after replacements.
    MillAfterTokens {
        k: usize,
        tokens_from: u32,
        count: u32,
        color: card_model::Color,
        kind: card_model::CounterKind,
    },
    /// CR 701.17c. Only public cards moved by this mill can qualify.
    RewardMilledColor {
        start: usize,
        tokens: Vec<ObjectId>,
        color: card_model::Color,
        kind: card_model::CounterKind,
    },
    /// D-1301. Last on resolution, before the card leaves the stack.
    Encode(u16),
    /// CR 701.17c. Inspect just the public cards in this pass.
    RepeatForColor {
        k: usize,
        nonland: bool,
    },
    /// CR 701.55d. Finish each player's actions before asking the next.
    VillainousExile {
        players: Vec<PlayerId>,
        count: u32,
    },
    DamageFromExile {
        player: PlayerId,
        cards: Vec<CardInstanceId>,
    },
    /// CR 608.2d. Choose a permanent, then recompute the group after the move.
    ReturnBeforeShuffle(PlayerId),
    ShuffleNonlands(PlayerId),
    /// D-1397. Mandatory after a search, unlike the optional
    /// attachment after a private look.
    RequireEquipmentHost(CardInstanceId),
    /// D-1398. Retain legal graveyard targets through the host's entry.
    ReturnAttachments {
        host: Option<CardInstanceId>,
        cards: Vec<ObjectId>,
    },
    /// CR 608.2c–d. Additional passes after this choice.
    RepeatExileReturn(u32),
    /// CR 400.7j. Return just the cards exiled in one pass.
    ReturnNotedExiles,
    VentureUndercity(PlayerId),
    Venture(PlayerId),
    Oubliette(Vec<ObjectId>),
    DrawForRoom {
        left: u8,
        cards: Vec<ObjectId>,
    },
    /// D-1317. Public choices in APNAP order. Move nothing until all have chosen.
    ExileExceptChosenColors {
        pending: Vec<PlayerId>,
        choices: Vec<(PlayerId, card_model::Color)>,
    },
    /// D-1406. Up to two legal ways to stop the draw.
    DrawUnlessPayment {
        k: usize,
        player: PlayerId,
        life: u32,
    },
    /// CR 608.2c,g. In reverse order, so each response consumes
    /// the last entry before this resolution waits for its payment.
    JoinForces {
        players: Vec<PlayerId>,
        paid: u32,
    },
    /// CR 701.23. The search has ended. Its chosen card is
    /// the only remaining object visible from this library.
    FoundDestination {
        card: ObjectId,
        revealed: bool,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        artifact: bool,
    },
    /// D-1320. Preserve the sacrificed permanent's last mana value
    /// through a private search and the optional payment.
    SearchAfterArtifact {
        k: usize,
    },
    CompareArtifact {
        k: usize,
        credit: u32,
    },
    /// CR 118.12. One decision, followed by a payment if accepted.
    DiscardOrSacrificeToDraw {
        k: usize,
        what: CardType,
        count: u32,
    },
    /// D-1584. Each nonempty group belongs to one opponent.
    CombineCreatures {
        kind: card_model::CreatureType,
        groups: Vec<Vec<ObjectId>>,
        chosen: Vec<ObjectId>,
    },
    /// D-1331. Choose the same direction for every player.
    TakeFromNeighbor,
    /// CR 702.140c. The target was legal as resolution began.
    Mutate {
        object: ObjectId,
        spell: ObjectId,
    },
    /// CR 608.2h. Resume after any replacements on the exile.
    CopiesForOthers {
        except: PlayerId,
        values: Box<crate::copy::Copiable>,
    },
    /// D-1338. Accumulate all the choices before placing counters.
    DragonForColor {
        index: u8,
        chosen: Vec<ObjectId>,
    },
    CheckDragonCounters(Vec<(ObjectId, u32)>),
    /// CR 603.12, 701.3. Choose one of the remembered Equipment
    /// or decline, then choose the host if several are possible.
    AttachNotedEquipment {
        hosts: Vec<ObjectId>,
        equipment: Option<ObjectId>,
    },
    /// CR 608.2h. The sacrifice and reveal are separate instructions.
    SacrificeDealerForKin(Option<Box<Characteristics>>),
    /// D-1439. One original ID per copy, including additions.
    OrderStackCopies(Vec<ObjectId>),
    /// D-1549. After the immediate cast choices, enumerate only
    /// spells bound to this resolution's exile replacement.
    CopyRecastPair(u16),
    /// CR 603.7a. Choose an opponent on each resolution, independent
    /// of previous choices made for the same source.
    ChooseDelayedOpponent(Box<crate::effects::Delayed>),
    /// D-1349. Only a completed cast precludes putting a land.
    LandUnlessCast {
        k: usize,
        before: usize,
    },
    /// D-1440. A previous top and the size of the exile group
    /// before that attempt, excluding the original from the test.
    FindSpellType {
        player: PlayerId,
        types: Vec<CardType>,
        previous: Option<(ObjectId, usize)>,
    },
    /// CR 607.2c. The first possible instance created during
    /// this instruction, before any creation replacements.
    ReplacePriorTokens {
        tokens_from: u32,
    },
    /// CR 608.2f. Two parts of one simultaneous placement, each
    /// referring to a different list of targets.
    EvalTogether(Box<[Effect; 2]>),
    /// CR 701.24b. A find replacement resolves before the
    /// shuffle. Exclude only cards still in the searched library.
    ShuffleSearch {
        players: Vec<PlayerId>,
        found: Vec<ObjectId>,
        below: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hand_if: Option<card_model::CreatureType>,
    },
    /// D-1445. Finish each opponent's offer, including choosing
    /// new targets, before asking the next opponent.
    OfferSpellCopies {
        original: ObjectId,
        pending: Vec<PlayerId>,
        accepted: u32,
    },
    /// CR 603.5, 701.4a. Resolve the optional payment privately.
    BeholdForToken {
        k: usize,
        kind: card_model::CreatureType,
        token: alloc::string::String,
    },
    /// D-1685. The choice and its modifier resolve together.
    ChooseExcludedCreature {
        k: usize,
        power: i32,
        toughness: i32,
    },
    /// D-1752. Between these two instructions only the copies
    /// themselves are placed on the stack, even if multiplied.
    ReselectCopiedSpells {
        original: ObjectId,
        first_copy: usize,
    },
    TypeWord {
        object: ObjectId,
        to: card_model::CreatureType,
    },
    /// D-1464. Make the APNAP choices before any private look.
    SurveilExtra {
        counts: Vec<(PlayerId, u32)>,
        pending: Vec<(usize, u32)>,
    },
    GoadCreated {
        tokens_from: u32,
        goad: u16,
    },
    PayToLook {
        k: usize,
    },
    PayEnergyForToken {
        k: usize,
        token: alloc::string::String,
    },
    /// D-1642. The public subset is empty until the separator acts.
    PrivatePiles {
        cards: Vec<ObjectId>,
        face_up: Vec<ObjectId>,
        step: PrivatePileStep,
    },
    /// CR 608.2d. Make each choice before applying the counter batch.
    AddLoreToCopies {
        max: u32,
        remaining: Vec<ObjectId>,
        placements: Vec<Proposed>,
    },
    SpendEnergy {
        k: usize,
        action: card_model::EnergyUse,
    },
    /// CR 608.2c–d. Some fixes the random opponent and their walkers.
    /// None permits any creature or player (D-2139).
    ChooseDamageRecipient {
        opponent: Option<PlayerId>,
        amount: u32,
    },
    /// CR 118.9, 608.2g. This cast has an alternative cost supplied
    /// by the resolving effect.
    CastForDiscard {
        card: ObjectId,
    },
    /// CR 101.4. All opponents divide before the controller chooses.
    OpposingPiles {
        groups: Vec<(PlayerId, Vec<ObjectId>)>,
        first: Vec<(PlayerId, Vec<ObjectId>)>,
        chosen: Vec<Vec<ObjectId>>,
    },
    /// CR 608.2d. Non-targeting battlefield choice.
    ChooseDamageRedirect {
        pool: Vec<ObjectId>,
        rule: u16,
    },
    /// CR 118.12. A sacrifice is offered only to this controller.
    SacrificeTargetOrDamage {
        object: ObjectId,
        amount: u32,
    },
    /// CR 121.6c. Only an original draw continues with a value.
    DrawForAttacker(Option<u32>),
    DistributeCounters {
        kind: card_model::CounterKind,
        count: u32,
    },
    BeholdUntapFound {
        k: usize,
        kind: card_model::CreatureType,
    },
    /// D-1833. Cards found by the preceding search stay in
    /// place until all other cards have been exiled.
    ExileUnchosen,
    OrderFound,
    ArrangeFound,
    /// D-1744. This choice is made on resolution.
    CopyOtherSpellTarget,
    /// D-1515. Compare each removable kind after the event is complete.
    PowerFromRemoved {
        k: usize,
        object: ObjectId,
        before: Vec<(card_model::CounterKind, u32)>,
    },
    /// D-2133. Check the actual result of each hand move.
    AfterLandOffers(Vec<(PlayerId, CardInstanceId)>),
    /// D-2142. Only legal targets are tracked through the exile batch.
    SearchForRemaining(Vec<ObjectId>),
    /// D-1869. Resume the suspended entry with the retained die total.
    EntryCounters {
        kind: card_model::CounterKind,
        total: u32,
    },
    /// CR 605.3b. Report actual production after the remaining
    /// instructions of this mana ability have completed.
    ManaResolved(u32),
    /// D-2037. A separate payment opportunity for each player.
    OfferToCounter {
        k: usize,
        player: PlayerId,
        cost: Box<card_model::Cost>,
    },
    /// D-2157. Check whether the triggering spell actually went
    /// to exile before offering another card to the original caster.
    OfferLinkedSpell(PlayerId),
    /// D-2506. The original hand cards pending verification after exile.
    DrawForHandExiles {
        owner: PlayerId,
        cards: Vec<CardInstanceId>,
    },
    /// D-2508. The first possible token instance from this instruction.
    CopyDepartedCountersToTokens(u32),
    /// D-2185. Evaluate the graveyard payment after the grant.
    PayForReturn {
        k: usize,
    },
    /// D-2314. Keep the original order of unpaid stack objects.
    /// The number of earlier choices identifies the next payer.
    PayForStack {
        price: u32,
        groups: Vec<(PlayerId, Vec<ObjectId>)>,
        chosen: Vec<(PlayerId, Vec<ObjectId>)>,
    },
    /// D-2186. The recipients are selected as one group.
    ChooseCounterRecipients {
        pool: Vec<ObjectId>,
        kind: card_model::CounterKind,
        count: u32,
        limit: u8,
    },
    /// D-2513. Keep the serialized shape of optional AttachAny unchanged.
    AttachAllControlledEquipment {
        host: ObjectId,
    },
    /// D-2518. The original TransformChoice always requires exactly one.
    TransformAny {
        options: Vec<ObjectId>,
    },
    /// CR 608.2g. A single immediate cast can determine whether a
    /// later instruction applies. Ignore all casts before the offer.
    CastResult {
        k: usize,
        before: usize,
        if_cast: bool,
        then: Box<Effect>,
    },
    /// CR 608.2g. Keep the specific alternative cost across the
    /// choice. Hand contents are private even if no spell is legal.
    PlayForLife {
        price: u16,
        spells: Vec<card_model::Selector>,
    },
    /// D-2327. After sampling, each missing face can be chosen
    /// independently. The objects remain in original battlefield order.
    FlipForDestruction {
        player: PlayerId,
        faces: Vec<(ObjectId, Option<bool>)>,
        doublers: u32,
    },
    /// D-2328. Retain only the current flip and the length of this streak.
    FlipUntilStop {
        k: usize,
        player: PlayerId,
        rewards: Vec<Effect>,
        wins: u32,
        doublers: u32,
        coins: Vec<Coin>,
    },
    /// D-2329. The public number precedes the entire batch.
    ChooseCoinCount {
        k: usize,
        min: u8,
        max: u8,
        won: Box<Effect>,
        lost: Box<Effect>,
    },
    /// D-2330. One controller answers for every nonempty group.
    NominateForDestruction {
        groups: Vec<(PlayerId, Vec<ObjectId>)>,
        chosen: Vec<ObjectId>,
    },
    /// CR 607.2a, 608.2d. Match the X of this activation only.
    ChooseLinkedCreatureForX,
    /// CR 608.2d. One public decision assigns all players.
    ChooseFriends(card_model::FriendOrFoe),
    /// CR 701.9. Actual discards for this instruction only.
    DrawForFriendDiscards(Vec<(PlayerId, u32)>),
    /// CR 608.2h. Evaluate hand sizes only after all friends draw.
    DamageFoesByHand(Vec<PlayerId>),
    /// CR 115.7d. This spell's current controller chooses its
    /// targets, whether or not the preceding exchange succeeded.
    SpellControllerRetarget {
        object: ObjectId,
        chosen: Vec<Target>,
    },
    /// CR 607.1d. A replacement can make more than one linked copy.
    LinkDeathCopies {
        tokens_from: u32,
        cards: Vec<ObjectId>,
        ability: card_model::AbilityId,
    },
    /// CR 608.2h. Read both life totals after replacements.
    LifeDifferenceToken {
        k: usize,
        players: [PlayerId; 2],
        token: alloc::string::String,
    },
    /// CR 608.2h. Use the live card after a preceding life gain.
    RevealedPowerLoss {
        card: ObjectId,
        last_power: i32,
    },
    /// CR 400.7, 121.5. Take this same card without drawing.
    TakeRevealedCard(ObjectId),
    /// CR 701.55d. Finish one option before the next player chooses.
    VillainousChoice {
        k: usize,
        players: Vec<PlayerId>,
        choice: card_model::VillainousChoice,
    },
    /// CR 406.3. Count permanent cards after replacement effects.
    ExileToPermanents {
        remaining: u32,
        previous: Option<ObjectId>,
        found: Vec<ObjectId>,
    },
    BecomeRenowned,
    /// CR 701.42. After choosing the other attacker, wait for
    /// both proposed moves to exile before checking the cards.
    MeldAttacking {
        pair: card_model::MeldPair,
        other: Option<ObjectId>,
    },
    /// CR 101.4, 121.2b. Eligible players announce in APNAP order.
    OfferCommanderRedraw {
        players: Vec<PlayerId>,
        next: usize,
    },
    /// CR 608.2h. Evaluate once after all hands have been discarded.
    DrawByCommanderValue {
        players: Vec<PlayerId>,
    },
    /// CR 702.6e. Only this attach action treats a planeswalker as a creature.
    EquipPlaneswalker {
        equipment: ObjectId,
        host: ObjectId,
    },
    /// CR 701.56. Collect all choices before changing any counters.
    TimeTravel {
        remaining: Vec<ObjectId>,
        changes: Vec<(ObjectId, bool)>,
    },
    /// CR 701.66b. Verify that this instruction installed a new return.
    CheckEarthbend {
        first_id: u32,
        ability: u16,
    },
    /// CR 608.2c. After any draw and its replacements have finished.
    NoteLife(card_model::AbilityId),
    /// CR 608.2g. The next spell must still be eligible when cast.
    PlayOpponentsExile {
        left: u32,
    },
    /// CR 123.6. Resolve one placement over two independent choices.
    NameSticker {
        reward: card_model::NameStickerReward,
        selected: Option<crate::stickers::NameStickerId>,
    },
    /// CR 701.24. Owner counts from before the departure batch.
    RevealByPermanentCount(Vec<(PlayerId, u32)>),
    /// CR 303.4f. Wait for the first group of entrants before
    /// choosing any hosts for the second group.
    EnterRevealedEnchantments(Vec<ObjectId>),
    /// CR 101.4. The chosen permutations remain private.
    OrderUnplacedCards {
        cards: Vec<ObjectId>,
        ordered: Vec<(PlayerId, Vec<ObjectId>)>,
    },
    /// CR 101.4a. A public decision to participate and a private
    /// choice of card in APNAP order. No hand has changed yet.
    OfferDiscardForDraw {
        k: usize,
        next: usize,
        chosen: Vec<ObjectId>,
        effect: Box<Effect>,
    },
    /// CR 701.9c. Record actual discards and whether each was revealed.
    DrawForDiscarders {
        k: usize,
        effect: Box<Effect>,
        discarded: Vec<(PlayerId, ObjectId, bool)>,
    },
    /// CR 701.71a. Choose after all token creation replacements.
    EmpowerJace {
        count: u32,
    },
    /// CR 608.2b–d. Choose any subset of the legal targets
    /// still present after earlier instructions.
    PhaseTargets {
        k: usize,
    },
    /// CR 702.85b. One land from the current cascade group.
    PutOneExiledLandTapped,
    /// CR 119.4, 608.2c. The controller starts every round. Keep
    /// each price separate from any replacement of its life loss.
    LifeRoundsForTokens {
        token: card_model::CardDefId,
        totals: Vec<(PlayerId, u32)>,
        next: usize,
        any_paid: bool,
    },
    /// D-2448. Read the previous controllers and powers from the
    /// completed exile before creating tokens for all players.
    TokensAfterExile {
        k: usize,
        token: alloc::string::String,
    },
    /// CR 111.2, 614.16. Address actual tokens by their creators,
    /// including replacement additions to this creation event.
    CountersByCreator {
        tokens_from: u32,
        totals: Vec<(PlayerId, u32)>,
    },
    /// CR 701.30b. Choose only after reaching this instruction.
    ChooseClasher {
        k: usize,
        won: Box<Effect>,
        otherwise: Box<Effect>,
    },
    /// CR 701.30c. Reveals in APNAP order followed by the decisions
    /// collected so far. The libraries still have their original order.
    Clash {
        k: usize,
        opponent: PlayerId,
        cards: Vec<ObjectId>,
        bottom: Vec<bool>,
        won: Box<Effect>,
        otherwise: Box<Effect>,
    },
    /// D-2382. After acceptance, X is chosen independently
    /// for each resolution of the attack trigger.
    PayManaForDraw {
        k: usize,
        mana: card_model::ManaCost,
    },
    /// CR 608.2g, 707.12. Resume an offer for one specific exiled
    /// object at its linked price. The original wire name also covers
    /// offers for the card itself when no copy was made.
    PlayCopyForPrice {
        card: ObjectId,
        price: u16,
    },
    /// CR 728. End the old resolution, including any pending work.
    RestartGame,
    /// CR 707.10c. Each copy, including any extra copy,
    /// can have new targets and gains haste if permanent.
    CopySpellWithHaste {
        original: ObjectId,
        remaining: u32,
    },
    /// CR 705.2. One retained result at a time, with the current stake.
    StakedFlip {
        k: usize,
        stake: u32,
        doublers: u32,
        coins: Vec<Coin>,
    },
    /// Resolve both changes before the winner decides on another flip.
    OfferDoubleStakes {
        k: usize,
        winner: PlayerId,
        next: u32,
    },
    /// CR 608.2d. Select any subset without targeting.
    ChooseForCombat {
        pool: Vec<ObjectId>,
        rule: u16,
    },
    /// CR 614.5. Finish each preliminary draw before resuming
    /// ordinary connive, remembering which effects already applied.
    ConniveAfterDraw {
        actor: ActingPermanent,
        applied: Vec<crate::replacement::RepKey>,
    },
    /// D-2471. The current card stays public while the first
    /// remaining opponent considers the life payment.
    OfferExileByLife {
        players: Vec<PlayerId>,
        revealed: Option<ObjectId>,
    },
    /// D-2472. One simultaneous batch across permanent/kind pairs.
    /// None means the batch is complete and its result can be read.
    RemoveAmongForResult {
        k: usize,
        before: Vec<(ObjectId, card_model::CounterKind, u32)>,
        chosen: Option<Vec<u32>>,
        then: Option<Box<Effect>>,
    },
    /// CR 701.62a. After the simultaneous manifests, put every
    /// looked-at card still in its owner's library in their graveyard.
    DreadRemainders(Vec<(PlayerId, Vec<ObjectId>)>),
    /// CR 400.7j, 608.2c. Resume after each actual move.
    ExileToHandDamage {
        repeat_at: u32,
        received: u32,
        step: ExileToHandStep,
    },
    /// D-2477. The final split supplies the count before zone changes
    /// and their replacements. Evaluate only after surveil completes.
    SurveilKept {
        k: usize,
        kept: u32,
        then: Box<Effect>,
    },
    /// CR 614.6. Check the actual arrival before exiling again.
    ExileThroughType {
        player: PlayerId,
        kind: CardType,
        seen: usize,
        previous: Option<ObjectId>,
    },
    /// CR 701.3b, 613.7m. Select, then timestamp, the moving Auras.
    AttachPlayerAuras {
        player: PlayerId,
    },
    /// D-2485. Keep this card revealed while opponents decide.
    OfferTopForDamage {
        card: ObjectId,
        players: Vec<PlayerId>,
    },
    /// CR 400.7j, 608.2h. After the move and its replacements.
    DamageFromRevealedCard {
        player: PlayerId,
        card: CardInstanceId,
        before: u32,
    },
    /// D-2713. Assign one land, then put all of this searcher's
    /// lands onto the battlefield in the same batch.
    GiveLand {
        owner: PlayerId,
        cards: Vec<ObjectId>,
    },
    /// D-2490. The paid instruction waits for the move's replacements.
    ReturnOneDealer {
        k: usize,
        paid: Box<Effect>,
    },
    /// CR 725.2. Discard normal resolution continuations in combat.
    EndCombatPhase,
    /// CR 201.2b. Selected models and eligible remaining names.
    CopyDifferentNames {
        options: Vec<ObjectId>,
        chosen: Vec<ObjectId>,
    },
    /// CR 701.59. Collect one group before creating the reflexive
    /// trigger. None means no X has been chosen yet.
    CollectEvidence {
        k: usize,
        ability: u16,
        x: Option<u32>,
        selected: Vec<ObjectId>,
    },
    /// CR 608.2c. Keep actual tap results through the payment
    /// prompt and the subsequent optional creature choice.
    EnergyForStun {
        k: usize,
        tapped: Vec<ObjectId>,
        paid: Option<u32>,
    },
    /// CR 608.2d. The pending combat link carries all opposing IDs.
    MayExileCombatPartner,
    /// CR 608.2f. One player's group, processed one target at a time.
    ExileTopForTargets(Vec<Target>),
    DamageFromExiledTop {
        target: Target,
        before: usize,
    },
    /// CR 608.2c, 701.20a. Inspect the library only after completing
    /// all prior entrances and shuffles for this spell.
    RevealCreatureFor(PlayerId),
    /// CR 608.2d. Choose the host before selecting any Equipment.
    ChooseEquipmentBearer(Vec<ObjectId>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PrivatePileStep {
    Opponent {
        separates: bool,
    },
    Separate(PlayerId),
    Choose(PlayerId),
    Order {
        hand: Vec<ObjectId>,
        grave: Vec<ObjectId>,
    },
    /// CR 608.2c. Only start the second pile after the first exile batch.
    ExileNext(u32),
    /// CR 700.3d. Even an empty pile is a valid choice.
    TurnPileUp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScryStep {
    Split,
    Bottom,
    Top,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PileStep {
    Opponent,
    AssignLand,
    Separate(PlayerId),
    Assign {
        opponent: PlayerId,
        count: usize,
        to_hand: bool,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        lands: bool,
    },
    Take {
        separator: PlayerId,
        first: Vec<ObjectId>,
    },
    Order {
        // D-1700. Also used for the remainder entering tapped.
        #[serde(rename = "hand")]
        rest: Vec<ObjectId>,
        grave: Vec<ObjectId>,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        lands: bool,
    },
    /// D-1118. Choose the player who assigns the two revealed cards.
    PairOpponent,
    /// D-1407. After the reveal choose an opponent to assign
    /// this many cards to the graveyard, or all if fewer.
    DivideOpponent(u32),
    DivideLands(u32),
    /// CR 700.3. Keep the unchosen pile in the library.
    BottomOpponent,
    BottomSeparate(PlayerId),
    BottomTake {
        separator: PlayerId,
        first: Vec<ObjectId>,
    },
    /// CR 401.4. The membership of each pile is public. The order is private.
    BottomOrder {
        hand: Vec<ObjectId>,
        bottom: Vec<ObjectId>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExileToHandStep {
    Next,
    Exiling {
        old: ObjectId,
        instance: CardInstanceId,
    },
    Taking {
        instance: CardInstanceId,
        again: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UniqueStep {
    Next,
    Exiled {
        old: ObjectId,
        instance: CardInstanceId,
    },
    Choose(ObjectId),
    Kept(CardInstanceId),
}

use crate::players::printed_names;

/// CR 705.2. One logical flip. A missing result means the
/// alternatives contain both faces, so the player must decide.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coin {
    called_heads: Option<bool>,
    heads: Option<bool>,
}

impl Coin {
    /// CR 614.5. Every doubler replaces each leaf of the preceding
    /// replacement. Stop sampling once both results are available.
    /// Ignored coins have no side effects, no events and no triggers.
    /// Count with one bit per doubler to avoid overflowing 2^n.
    fn flip(st: &mut GameState, doublers: u32) -> Option<bool> {
        let mut toss = || {
            let crate::actions::ActionResult::Random(n) =
                execute(st, GameAction::Random { below: 2 })
            else {
                unreachable!("random draw")
            };
            n == 0
        };
        let first = toss();
        let mut bits = vec![false; doublers as usize];
        while let Some(i) = bits.iter().position(|b| !*b) {
            bits[..i].fill(false);
            bits[i] = true;
            if toss() != first {
                return None;
            }
        }
        Some(first)
    }

    /// CR 705.1–2. Publish one retained face per original flip.
    /// An uncalled result has no winner, so it can only return its face.
    fn record(self, st: &mut GameState, player: PlayerId) -> bool {
        let heads = self.heads.expect("face retained");
        let called_heads = self.called_heads;
        st.emit(Event::CoinFlipped {
            player,
            heads,
            called_heads,
        });
        if let Some(called) = called_heads {
            let won = called == heads;
            crate::triggers::detect_coin_flip(st, player, won);
            won
        } else {
            heads
        }
    }

    /// Fixed batches expose all alternatives before discarding
    /// any. A flip-until-loss loop keeps a single result at a time.
    fn choose(
        st: &mut GameState,
        coins: &mut Vec<Self>,
        doublers: u32,
        batch: u32,
        no_call: bool,
        input: Option<Input>,
    ) -> Option<ChoiceKind> {
        let mut answer = input.map(|i| matches!(i.picked_one(), Some(OptionDesc::Heads)));
        while coins.len() < batch as usize {
            let called_heads = if no_call {
                None
            } else if let Some(call) = answer.take() {
                Some(call)
            } else {
                return Some(ChoiceKind::CallCoin);
            };
            coins.push(Self {
                called_heads,
                heads: Self::flip(st, doublers),
            });
        }
        if let Some(keep) = answer {
            coins
                .iter_mut()
                .find(|coin| coin.heads.is_none())
                .expect("mixed coin")
                .heads = Some(keep);
        }
        let called_heads = coins.iter().find(|coin| coin.heads.is_none())?.called_heads;
        let mut won_or_heads = 0;
        let mut lost_or_tails = 0;
        for coin in coins.iter() {
            if let Some(heads) = coin.heads {
                if coin.called_heads.unwrap_or(true) == heads {
                    won_or_heads += 1;
                } else {
                    lost_or_tails += 1;
                }
            }
        }
        Some(ChoiceKind::KeepCoin {
            called_heads,
            won_or_heads,
            lost_or_tails,
            remaining: batch - won_or_heads - lost_or_tails,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CounterMoves {
    /// Last question first. Each offers destinations for one kind
    /// (including leaving it), or kinds for a single transfer.
    choices: Vec<(u32, Vec<OptionDesc>)>,
    transfers: Vec<(ObjectId, ObjectId, card_model::CounterKind, u32)>,
    /// D-1638. At least one across all kinds, when possible.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    positive: bool,
}

impl CounterMoves {
    fn possible(&self) -> bool {
        !self.transfers.is_empty() || !self.choices.is_empty()
    }

    fn record(&mut self, input: Input) {
        for (option, &n) in input.decision.options.iter().zip(input.allocation()) {
            if n > 0
                && let OptionDesc::CounterMove {
                    from,
                    to: Some(to),
                    kind,
                } = *option
            {
                self.transfers.push((from, to, kind, n));
            }
        }
    }

    /// CR 122.5, 614.16. Remove once per donor and kind. Multiple
    /// donors place their combined quantity of a kind at once,
    /// including for replacements which add a fixed amount.
    fn events(self, by: PlayerId) -> Vec<Proposed> {
        use alloc::collections::BTreeMap;
        let mut removed = BTreeMap::new();
        let mut placed = BTreeMap::new();
        let mut events = Vec::new();
        let mut puts = Vec::new();
        for (from, to, kind, n) in self.transfers {
            let i = *removed.entry((from, kind)).or_insert_with(|| {
                events.push(Proposed::RemoveCounters {
                    object: from,
                    kind,
                    n: 0,
                });
                events.len() - 1
            });
            if let Proposed::RemoveCounters { n: total, .. } = &mut events[i] {
                *total += n;
            }
            let j = *placed.entry((to, kind)).or_insert_with(|| {
                puts.push(Proposed::PutCounters {
                    object: to,
                    kind,
                    count: 0,
                    from_effect: true,
                    by: Some(by),
                });
                puts.len() - 1
            });
            if let Proposed::PutCounters { count, .. } = &mut puts[j] {
                *count = count.saturating_add(n);
            }
        }
        events.extend(puts);
        events
    }
}

/// A permanent instructed to explore, connive or endure. CR 608.2h, 701.44c, 701.50b use
/// its last known information even after it leaves the battlefield.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActingPermanent {
    object: ObjectId,
    last: Box<Characteristics>,
}

impl ActingPermanent {
    fn live(st: &GameState, object: ObjectId) -> Self {
        Self {
            object,
            last: Box::new(chars(st, object)),
        }
    }

    fn update(&mut self, st: &GameState) {
        if st.still_there(self.object) {
            *self.last = chars(st, self.object);
        }
    }
}

/// One of "those cards" (D-069): a card an instruction of this resolution moved, or a
/// token it created — followed through the later moves this resolution makes of it
/// (CR 400.7j: other parts of the effect can find an object it moved to a public zone).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotedCard {
    /// The object it is now, as far as this resolution knows.
    pub object: ObjectId,
    /// Where this resolution last put it (or left it, if a search found it).
    pub at: Zone,
    /// Later instructions can act on it: it went to a public zone, or was found by a
    /// search and stayed where it was.
    pub findable: bool,
    /// As it was just before the noted instruction moved it (CR 608.2h: last known
    /// information of a permanent that left the battlefield).
    pub before: Option<Characteristics>,
    /// The instruction moved its own source. A reflexive trigger's
    /// "another target card" excludes the card it became (CR 400.7e).
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub was_source: bool,
}

/// An instruction whose results are being noted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Noting {
    /// Card instances numbered from here on were created while it was performed: tokens.
    pub tokens_from: u32,
    /// Only cards put into this zone are noted (the first place of a Dig).
    pub only_to: Option<Zone>,
    /// CR 400.7j, 701.17c. Follow a milled or found card to its
    /// actual public destination. Retain the old save key.
    #[serde(
        rename = "milled",
        default,
        skip_serializing_if = "core::ops::Not::not"
    )]
    pub follow_actual: bool,
    /// CR 713.8c. Counting permanents that left, not their component cards.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub count_permanents: bool,
}

/// A zone change this resolution proposed: looked at once the events have been performed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moving {
    pub old: ObjectId,
    pub card: CardInstanceId,
    pub to: Zone,
    pub before: Characteristics,
}

/// D-651. Controller and opponent rewards share the same printed unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenReward {
    pub token: card_model::CardDefId,
    pub count: u32,
    pub draw: bool,
}

/// The fixed part of a [`Work::ChooseCards`] (amounts already worked out, CR 608.2h).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChooseSpec {
    /// CR 406.3. Exile the found card privately.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub exile_face_down: bool,
    pub from: CardZone,
    pub cards: Vec<card_model::Selector>,
    pub count: u32,
    /// D-649. If players have different limits, fix them together
    /// before the first player chooses (CR 608.2h, 701.23i).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub counts: Vec<(PlayerId, u32)>,
    pub must: bool,
    pub to: CardDest,
    pub reveal: bool,
    pub shuffle: bool,
    /// Each player decides whether to (`Effect::ChooseCards::optional`).
    #[serde(default)]
    pub optional: bool,
    /// Every card chosen shares a land type with each other one (CR 205.3i).
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub share_land_type: bool,
    /// Applied across the entire selection before moving any cards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<card_model::CardSelectionRule>,
    /// Who picks among each player's cards (D-117).
    #[serde(default, skip_serializing_if = "Chooser::is_owner")]
    pub by: Chooser,
    /// A hand is revealed, or looked at by the picker, before the choice (CR 701.20).
    #[serde(default, skip_serializing_if = "card_model::HandShown::is_no")]
    pub shown: card_model::HandShown,
    /// The chosen cards are discarded (CR 701.9a): `to` is their owner's graveyard.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub discard: bool,
    /// D-332. Zones offered alongside the library. After the decision
    /// this holds the additional zones being searched alongside `from`.
    /// D-1049. A choice from hand can start with the graveyard
    /// already included. No search or zone decision is needed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub search_also: Vec<CardZone>,
    /// One choice among all public zones of this kind (D-169).
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub from_all: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub gain_control: bool,
}

impl ChooseSpec {
    /// Only interdependent choices need to be made in sequence.
    /// A common exile duration leaves the entire set available.
    fn pick_one_at_a_time(&self) -> bool {
        self.share_land_type
            || self.selection.is_some_and(|r| {
                !matches!(
                    r,
                    card_model::CardSelectionRule::ExileUntilSourceLeaves
                        | card_model::CardSelectionRule::SharesNameWithChosen
                        | card_model::CardSelectionRule::GiveOneLand
                        | card_model::CardSelectionRule::AttackIfType(_)
                )
            })
    }

    fn count_for(&self, player: PlayerId) -> usize {
        self.counts
            .iter()
            .find(|&&(p, _)| p == player)
            .map_or(self.count, |&(_, n)| n) as usize
    }
}

/// Who picks the cards of a [`Work::ChooseCards`] (D-117; CR 701.9b).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Chooser {
    /// Each player, among their own.
    #[default]
    Owner,
    /// This player, among each player's.
    Player(PlayerId),
    /// Nobody: at random (`GameAction::Random`).
    Random,
}

impl Chooser {
    fn player_for(self, owner: PlayerId) -> Option<PlayerId> {
        match self {
            Self::Owner => Some(owner),
            Self::Player(p) => Some(p),
            Self::Random => None,
        }
    }

    pub fn is_owner(&self) -> bool {
        *self == Chooser::Owner
    }
}

/// D-494. A private group and that player's choices, in printed order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryGroup {
    player: PlayerId,
    looking: Vec<ObjectId>,
    taken: Vec<ObjectId>,
}

/// The fixed part of a [`Work::Dig`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DigSpec {
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub attach_equipment: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_counters: Option<card_model::EntryCounterBonus>,
    /// CR 702.75a. Conceal and link the selected card on reaching exile.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub hideaway: bool,
    /// CR 406.3. Ordinary face-down exile without a hideaway link.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub private_exile: bool,
    pub reveal: bool,
    pub take: Take,
    pub cards: Vec<card_model::Selector>,
    pub to: CardDest,
    pub reveal_taken: bool,
    pub rest: CardDest,
    pub rest_random: bool,
}

/// What each player picks in a [`Work::EachPlayerChoose`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerChoice {
    /// CR 701.9: cards from their hand to discard.
    Discard,
    /// CR 701.21: permanents they control that match, to sacrifice.
    Sacrifice(Box<card_model::Selector>),
    /// D-117: "discard N cards unless you discard a [quality] card" — first, whether to
    /// discard one card matching `unless` instead; `declined`: the player choosing now has
    /// said no, and discards N.
    DiscardUnless {
        unless: Vec<card_model::Selector>,
        declined: bool,
        /// D-1223. Only the chosen alternative is a payment.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        paid: Vec<ObjectId>,
    },
    /// CR 701.50d: a simultaneous discard that counts nonland cards.
    Connive(ObjectId),
    /// CR 701.70a. Remember which mode may create a token.
    Recruit(usize),
    /// D-176: choose each qualifying permanent at most once,
    /// regardless of how many alternatives it matches.
    SacrificeFrom {
        cards: Vec<Selector>,
        up_to: bool,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        greatest_mana_value: bool,
    },
    /// CR 702.110a. Choose zero or one creature for this exploit.
    Exploit,
    /// D-467. Pick one payment or take the loss, then resolve all choices.
    PayOrLose { life: u32, remaining: u32 },
    /// D-705. Choose who stays in play before one simultaneous move.
    KeepSome(card_model::KeepSome),
    /// D-2300. Keep the price per permanent through all choices.
    PayLifeToKeep { kind: CardType, life: u32 },
    /// CR 107.1b. Greatest actual power, even if negative.
    SacrificeStrongest,
    /// CR 101.4. Shared destruction pool or one eligible creature per chooser.
    MayChoose(PermanentChoice),
    /// D-1093. Decline or pay by discarding exactly n cards.
    DiscardOrLose { life: u32 },
    /// CR 101.4a, 701.40. Secret hand choices, one entry batch.
    ManifestHand,
    /// D-1901. Combine the sacrifices and unpaid opponents' tokens.
    SacrificeForToken(card_model::CardDefId),
    /// D-1356. An optional public payment with a subsequent penalty.
    SacrificeOrLose {
        k: usize,
        what: Box<Selector>,
        life: Box<Amount>,
    },
    /// CR 101.4, 608.2h. Freeze each player's amount before
    /// choosing. Index the amounts in the same APNAP order.
    SacrificeByPlayer {
        what: Box<Selector>,
        counts: Vec<u32>,
    },
    /// CR 101.4a. Hand identities remain private until the exile.
    ExileHandOrPermanent,
    /// CR 701.68a. Mandatory, if any eligible creature exists.
    Blight(u32),
    /// D-1664. Like SacrificeStrongest but no sacrifice prohibitions.
    ExileStrongest,
    /// D-1595. Mandatory, public choice, including ties at zero.
    ReturnGreatestManaCreature,
    /// D-1510. Include that player's graveyard in the same event.
    ExileCreatureAndGraveyard,
    /// CR 118.12. Run a single continuation after all payments.
    SacrificeFor {
        k: usize,
        what: Box<Selector>,
        paid: Box<Effect>,
    },
    /// D-2133. Zero or one land card from hand.
    OfferLand,
    /// D-2142. Public decisions, then one exile batch.
    OfferTargetExile(Vec<ObjectId>),
    /// D-2333. Choose one untapped creature before tapping all others.
    KeepUntapped,
    /// D-2333. Copy the chosen creature under its controller's control.
    CopyCreature,
    /// D-2333. Return the chosen creature to its owner's hand.
    ReturnCreature,
    /// CR 107.1b. Keep all ties at the lowest signed power.
    SacrificeWeakest,
    /// CR 101.4a, 701.62. Private top cards, in APNAP order.
    ManifestDread(Vec<(PlayerId, Vec<ObjectId>)>),
    /// CR 101.4. Combine a mandatory discard or sacrifice from
    /// each player in one simultaneous group.
    DiscardOrSacrifice,
}

/// A target of the resolving spell or ability as it is now, or as it last existed where
/// it was targeted (CR 608.2h).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetInfo {
    pub object: ObjectId,
    /// It is a spell on the stack (else a permanent or a graveyard card).
    pub spell: bool,
    pub controller: PlayerId,
    pub owner: PlayerId,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    /// CR 202.3e: on the stack, X counts as the number chosen for it.
    pub mana_value: u32,
    /// What its damage does (CR 702.2b, 702.15b).
    pub deathtouch: bool,
    pub lifelink: bool,
    /// Infect, wither, toxic (CR 702.90d: as it last existed).
    #[serde(
        default,
        skip_serializing_if = "crate::replacement::DamageTraits::is_plain"
    )]
    pub traits: crate::replacement::DamageTraits,
    /// Its characteristics: what protection judges damage it deals by (CR 702.16e, D-108).
    pub chars: alloc::boxed::Box<Characteristics>,
}

impl TargetInfo {
    /// Noncombat damage from the permanent itself, with its own abilities.
    fn damage(&self, st: &GameState, target: DamageTarget, amount: u32) -> Proposed {
        Proposed::Damage {
            source: self.object,
            deathtouch: self.deathtouch,
            lifelink: self.lifelink,
            target,
            amount,
            combat: false,
            traits: self.traits,
            source_lki: (!st.still_there(self.object)).then(|| self.chars.clone()),
        }
    }

    /// The object as it is now, if it is still where it was targeted (CR 400.7: anywhere
    /// else it would be a new object).
    fn now(st: &GameState, object: ObjectId) -> Option<TargetInfo> {
        let o = st.objects.get(&object)?;
        let c = chars(st, object);
        // CR 202.3b: a transformed back face has its front face's mana value.
        let printed = c.mana_value();
        match o.zone {
            Zone::Stack => {
                let s = st.stack_object(object)?;
                Some(TargetInfo {
                    object,
                    spell: true,
                    controller: s.controller,
                    owner: o.owner,
                    power: c.power,
                    toughness: c.toughness,
                    mana_value: c.mana_value_with_x(s.x),
                    deathtouch: c.has(Keyword::Deathtouch),
                    lifelink: c.has(Keyword::Lifelink),
                    traits: crate::replacement::DamageTraits::of(&c),
                    chars: alloc::boxed::Box::new(c),
                })
            }
            // D-611. Preserve a graveyard target's characteristics
            // before the move just as for a permanent (CR 608.2h).
            Zone::Battlefield | Zone::Graveyard => Some(TargetInfo {
                object,
                spell: false,
                controller: c.controller,
                owner: o.owner,
                power: c.power,
                toughness: c.toughness,
                mana_value: printed,
                deathtouch: c.has(Keyword::Deathtouch),
                lifelink: c.has(Keyword::Lifelink),
                traits: crate::replacement::DamageTraits::of(&c),
                chars: alloc::boxed::Box::new(c),
            }),
            _ => None,
        }
    }
}

/// D-119: what a condition about one object sees of it (`ResolveFrame::seen`).
// Short-lived, one at a time: the size difference costs nothing.
#[allow(clippy::large_enum_variant)]
enum Seen {
    /// The object itself, where the effect expects it.
    Live(ObjectId),
    /// As it last existed there (its owner, where known; a selector about one object never
    /// asks who owns it, card-db).
    Known {
        id: ObjectId,
        chars: Characteristics,
        owner: PlayerId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolveFrame {
    /// The stack object being resolved (`None` until started).
    pub object: Option<ObjectId>,
    pub controller: PlayerId,
    /// What deals damage etc.: the spell itself, or the ability's source (CR 113.7a).
    pub source: ObjectId,
    /// The ability's source as it last existed, if it has left the battlefield.
    pub source_lki: Option<Characteristics>,
    /// The object whose event triggered this ability, and its last known information.
    #[serde(default)]
    pub subject: Option<ObjectId>,
    #[serde(default)]
    pub subject_lki: Option<Characteristics>,
    pub x: u32,
    pub targets: Vec<Vec<Target>>,
    #[serde(default, skip_serializing_if = "crate::stack::TargetGaps::is_empty")]
    pub target_gaps: crate::stack::TargetGaps,
    pub filters: Vec<Vec<TargetFilter>>,
    /// Remaining work; last = next.
    pub work: Vec<Work>,
    /// The total power of what was sacrificed to pay for this (CR 608.2h).
    #[serde(default)]
    pub sacrificed_power: u32,
    /// What else the triggering event carries ("that player", "that much").
    #[serde(default)]
    pub facts: crate::triggers::EventFacts,
    /// Where the resolving spell goes instead of its owner's graveyard, and whether the
    /// owner then shuffles ("exile this spell", "shuffle it into its owner's library").
    #[serde(default)]
    pub spell_to: Option<(card_model::CardDest, bool)>,
    /// What is known about each target that was legal as resolution began (`[k][slot]`):
    /// kept up to date while it is where it was targeted, so that once it is gone it is
    /// what it last was there (CR 608.2h) — "its controller", "its power". A target that
    /// was illegal tells nothing (CR 608.2b).
    #[serde(default)]
    pub target_info: Vec<Vec<Option<TargetInfo>>>,
    /// CR 113.8, 608.2b,h. A targeted ability can have a controller
    /// without a card object. Store legal (mode, printed slot, id) triples.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ability_targets: Vec<(usize, usize, ObjectId)>,
    /// The card the resolving text is written on: the spell's, or the ability's (which
    /// is another card's than its source's when the ability was given to the source).
    pub card: card_model::CardDefId,
    /// "Those cards": what instructions of this resolution noted (D-069).
    #[serde(default)]
    pub noted: Vec<NotedCard>,
    /// CR 120.8. Actual players dealt damage by a noted instruction.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) damaged_players: Vec<PlayerId>,
    /// The instruction being performed is noted.
    #[serde(default)]
    pub noting: Option<Noting>,
    /// Zone changes proposed and not yet looked at (for noting, and to follow those cards).
    #[serde(default)]
    pub moving: Vec<Moving>,
    /// The life lost to the most recent "lose life" instruction ("the life lost this
    /// way"). Serialized only once there has been one.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub life_lost: u32,
    /// The ability being resolved (`None` for a spell): what "this ability has resolved N
    /// times this turn" counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ability: Option<card_model::AbilityId>,
    /// "The chosen type" of the resolving text (CR 607.2d): what it chose itself while
    /// resolving ("choose a creature type. Destroy all creatures that aren't of the chosen
    /// type"), else what was chosen for the ability's source as it entered.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chosen: Vec<card_model::Chosen>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Most instructions add work or finish in place. A pause returns control to the
/// frame driver. Keep ownership of the resolver in `run` until that happens.
type Progress = core::ops::ControlFlow<Pause>;

enum Pause {
    Ask(PlayerId, ChoiceKind, Primitive, Vec<OptionDesc>),
    AskOne(PlayerId, ChoiceKind, Vec<OptionDesc>),
    PushAll(Vec<Frame>),
    Finish(Flow),
}

impl Pause {
    // Reserve space for both the resolver and its child in the frame driver's
    // output vector. No extra box is needed for the temporary pause.
    fn push(child: Frame) -> Self {
        let mut next = Vec::with_capacity(2);
        next.push(child);
        Self::PushAll(next)
    }

    fn into_flow(self, frame: ResolveFrame) -> Flow {
        // A choice suspends this exact frame. New work goes above it, in the
        // original push order, so the last additional frame runs first.
        let resume = || Frame::Resolve(Box::new(frame));
        match self {
            Self::Ask(player, kind, primitive, options) => {
                Flow::ask(resume(), player, kind, primitive, options)
            }
            Self::AskOne(player, kind, options) => Flow::ask_one(resume(), player, kind, options),
            Self::PushAll(next) if next.is_empty() => Flow::then(resume()),
            Self::PushAll(mut next) => {
                next.insert(0, resume());
                Flow::Continue(next)
            }
            Self::Finish(flow) => flow,
        }
    }
}

impl ResolveFrame {
    pub(crate) fn new() -> Self {
        ResolveFrame {
            object: None,
            controller: PlayerId(0),
            source: ObjectId(0),
            source_lki: None,
            subject: None,
            subject_lki: None,
            x: 0,
            targets: Vec::new(),
            target_gaps: Default::default(),
            filters: Vec::new(),
            work: Vec::new(),
            sacrificed_power: 0,
            facts: Default::default(),
            spell_to: None,
            target_info: Vec::new(),
            ability_targets: Vec::new(),
            card: card_model::CardDefId(0),
            noted: Vec::new(),
            damaged_players: Vec::new(),
            noting: None,
            moving: Vec::new(),
            life_lost: 0,
            ability: None,
            chosen: Vec::new(),
        }
    }

    /// D-1165, D-2332. Count actual discards in this batch only.
    /// A subsequent draw can depend on a single payer or each
    /// member of the friend group independently.
    pub(super) fn count_discards(&mut self, events: &[Event]) {
        if let Some(Work::DrawForFriendDiscards(counts)) = self.work.last_mut() {
            for event in events {
                if let Event::Discarded { player, .. } = event
                    && let Some((_, count)) = counts.iter_mut().find(|(p, _)| p == player)
                {
                    *count = count.saturating_add(1);
                }
            }
            return;
        }
        if let [.., Work::Outcome(n), Work::Eval { effect, .. }] = self.work.as_mut_slice()
            && matches!(
                effect.as_ref(),
                Effect::Draw {
                    amount: Amount::Outcome(card_model::Outcome::HandDiscards),
                    ..
                }
            )
        {
            *n = n.saturating_add(events.iter().filter(|event|
                matches!(event, Event::Discarded{player,..} if *player==self.controller)
            ).count() as u32);
        }
    }

    /// CR 701.70. The discard was of a known nonland. Resolve
    /// the token as the next instruction once that move is finished.
    pub(super) fn recruit_nonland(&mut self, k: usize) {
        self.queue_effect(
            k,
            Effect::CreateToken {
                token: card_model::RECRUIT_TOKEN.into(),
                count: Amount::Fixed(1),
                who: PlayerRef::You,
            },
        );
    }

    /// A mana ability (CR 605.3b) or draw replacement (CR 121.6b)
    /// resolves without targets or a stack object. The effect finishes
    /// without removing anything from the stack.
    pub(crate) fn without_stack(
        controller: PlayerId,
        source: ObjectId,
        card: card_model::CardDefId,
        effect: Effect,
        source_lki: Option<Characteristics>,
    ) -> Self {
        let mut f = ResolveFrame::new();
        f.object = Some(source);
        f.controller = controller;
        f.source = source;
        f.card = card;
        f.source_lki = source_lki;
        f.targets = vec![Vec::new()];
        f.filters = vec![Vec::new()];
        f.target_info = vec![Vec::new()];
        f.work = vec![Work::Eval {
            k: 0,
            effect: Box::new(effect),
        }];
        f
    }

    /// D-2035. The last instruction is at the bottom of the work list.
    pub(super) fn after_production(&mut self, amount: u32) {
        self.work.insert(0, Work::ManaResolved(amount));
    }

    /// The tap ability's amount is known after production replacements.
    pub(super) fn set_production(&mut self, source: ObjectId, amount: u32) -> bool {
        if self.source == source
            && let Some(Work::ManaResolved(total)) = self.work.first_mut()
        {
            *total = amount;
            true
        } else {
            false
        }
    }

    pub(super) fn tokens(
        token: card_model::CardDefId,
        controller: PlayerId,
        count: u32,
        tapped: bool,
        attacking: bool,
    ) -> Proposed {
        Proposed::CreateTokens {
            initial_counters: Vec::new(),
            attach_to: None,
            token_pt: None,
            token,
            count,
            controller,
            more: Vec::new(),
            tapped,
            attacking,
            blocking: None,
            copy: None,
        }
    }

    /// CR 106.6, 500.5. Associate each unit with the resolving
    /// trigger or spell for retention and spending rules.
    fn add_mana(&self, st: &mut GameState, player: PlayerId, mana: card_model::ManaType) {
        let source = Some(self.source);
        let origin = crate::mana::ManaOrigin::at(st, self.source, self.last_source(st));
        let producer = self
            .object
            .and_then(|id| st.stack_object(id))
            .and_then(|so| match &so.kind {
                StackKind::Ability { ability, .. } => st
                    .catalog
                    .ability(*ability)
                    .persistent_mana()
                    .map(|_| *ability),
                StackKind::Spell => st
                    .catalog
                    .get(self.card)
                    .abilities
                    .iter()
                    .position(|a| {
                        matches!(a, AbilityDef::Spell(_)) && a.persistent_mana().is_some()
                    })
                    .map(|i| card_model::AbilityId::printed(self.card, i as u16)),
            });
        let action = if let Some(ability) = producer {
            GameAction::AddCarriedMana {
                origin,
                amount: 1,
                player,
                mana,
                source,
                chosen: None,
                ability,
            }
        } else {
            GameAction::AddMana {
                origin,
                amount: 1,
                player,
                mana,
                source,
            }
        };
        execute(st, action);
    }

    /// D-413. A land can also add mana through a nonmana
    /// ability or a delayed instruction. A land card outside
    /// the battlefield isn't a land (CR 109.2).
    fn mana_added(&self, st: &mut GameState, p: PlayerId, mask: crate::mana::ManaMask) {
        if mask == 0 || !self.source_chars(st).is_some_and(|c| c.is(CardType::Land)) {
            return;
        }
        if st.still_there(self.source) {
            if st.object(self.source).zone != Zone::Battlefield {
                return;
            }
        } else if let Some(so) = self.object.and_then(|id| st.stack_object(id))
            && let StackKind::Ability { ability, .. } = so.kind
        {
            use card_model::{ActivationZone, Trigger};
            match st.catalog.ability(ability) {
                AbilityDef::Activated { from, .. } if *from != ActivationZone::Battlefield => {
                    return;
                }
                AbilityDef::Triggered { when, .. }
                    if when.events().iter().any(|e| {
                        matches!(
                            e,
                            Trigger::Cycles { this: true, .. }
                                | Trigger::EntersWhileInGraveyard(_)
                                | Trigger::EntersWhileInExile(_)
                                | Trigger::WhileSuspended(_)
                                | Trigger::CastWhileInGraveyard(_)
                                | Trigger::DrawWhileInGraveyard { .. }
                                | Trigger::RingTemptedWhileInGraveyard
                                | Trigger::ProliferatesWhileInGraveyard
                                | Trigger::MilledWhileInGraveyard { .. }
                                | Trigger::CrimeWhileInGraveyard
                                | Trigger::DiesWhileInGraveyard(_)
                                | Trigger::CastThis
                                | Trigger::CastThisReplicate
                                | Trigger::CastThisCasualty
                                | Trigger::CastThisKicked(_)
                                | Trigger::CastThisKicker(_)
                        )
                    }) =>
                {
                    return;
                }
                _ => {}
            }
        }
        super::mana::land_mana_added(st, p, mask);
    }

    // Fresh instructions start at the first object or player. A suspended
    // instruction instead requeues its original cursor and partial choices.
    fn queue_effect(&mut self, k: usize, effect: Effect) {
        self.work.push(Work::Eval {
            k,
            effect: Box::new(effect),
        });
    }

    /// Start Aura host checks at the first move (CR 303.4f–g).
    fn queue_moves(&mut self, moves: Vec<Proposed>) {
        self.work.push(Work::Move { moves, checked: 0 });
    }

    fn begin_player_choices(&mut self, choice: PlayerChoice, n: u32, order: Vec<PlayerId>) {
        self.work.push(Work::EachPlayerChoose {
            choice,
            n,
            order,
            next: 0,
            chosen: Vec::new(),
        });
    }

    fn begin_card_choices(&mut self, order: Vec<PlayerId>, spec: ChooseSpec) {
        self.work.push(Work::ChooseCards {
            spec: Box::new(spec),
            order,
            next: 0,
            chosen: Vec::new(),
            willing: false,
            partial: Vec::new(),
            showing: Vec::new(),
        });
    }

    pub(crate) fn run(mut self, st: &mut GameState, input: Option<Input>) -> Flow {
        self.settle(st);
        if self.object.is_none()
            && let Some(flow) = self.start(st)
        {
            return flow;
        }
        match self.run_work(st, input) {
            Continue(()) => self.finish(st),
            Break(pause) => pause.into_flow(self),
        }
    }
}

/// Per chosen mode: each target slot's filter, and the groups of slots.
struct TargetRules {
    filters: Vec<Vec<TargetFilter>>,
    groups: Vec<Vec<card_model::TargetGroup>>,
    distinct_players: bool,
}

/// CR 608.2b,h. Only inspect mode rules for an actual two-card
/// target set. The pre-move batch may already have captured this
/// object before an individual graveyard departure.
pub(crate) fn tracks_graveyard_partner(
    st: &GameState,
    so: &crate::stack::StackObject,
    object: ObjectId,
) -> bool {
    let contains = |pair: &[Target]| pair.len() == 2 && pair.contains(&Target::Object(object));
    so.targets.iter().any(|pair| contains(pair))
        && !so.departed_targets.iter().any(|(old, _)| *old == object)
        && stack_target_rules(st, so).is_some_and(|rules| {
            so.targets.iter().zip(rules.groups).any(|(pair, groups)| {
                contains(pair)
                    && groups
                        .iter()
                        .any(|g| g.pair == Some(card_model::TargetRelation::SharedCreatureType))
            })
        })
}

/// The top `n` cards of `player`'s library (all of it, if smaller), top card first.
pub(super) fn top_cards(st: &GameState, player: PlayerId, n: u32) -> Vec<ObjectId> {
    crate::players::library_cards(st, player)
        .take(n as usize)
        .collect()
}

pub(crate) fn transformable(st: &GameState, object: ObjectId) -> bool {
    let o = st.object(object);
    o.zone == Zone::Battlefield && crate::copy::turning(&st.catalog, o).next().is_some()
}

/// CR 702.24a. One combined cost for all counters after replacements.
/// Sacrifice choices are distinct, and the source itself can qualify.
fn cost_times(cost: &card_model::Cost, n: u32) -> card_model::Cost {
    let mana = cost.mana.as_ref().map(|m| {
        let mut generic = 0u32;
        let mut symbols = Vec::new();
        for s in &m.symbols {
            match s {
                card_model::ManaSymbol::Generic(g) => generic += g * n,
                other => (0..n).for_each(|_| symbols.push(*other)),
            }
        }
        if generic > 0 || symbols.is_empty() {
            symbols.insert(0, card_model::ManaSymbol::Generic(generic));
        }
        card_model::ManaCost { symbols }
    });
    card_model::Cost {
        mana,
        life: cost.life * n,
        sacrifice: cost
            .sacrifice
            .as_ref()
            .filter(|_| n > 0)
            .map(|choice| card_model::CostChoice {
                count: n,
                what: choice.what.clone(),
            }),
        ..cost.clone()
    }
}
