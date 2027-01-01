//! Events: what DID happen (post-replacement, once M2 lands). Every event is folded into
//! `GameState::log_hash` as it is emitted, so the hash is a fingerprint of the whole game.
//!
//! Events are engine-level truth and include hidden information (e.g. which card was
//! drawn). A client sees them only through `client::EventView::redact` for its seat (D-090).

use crate::ids::{CardInstanceId, ObjectId, PlayerId};
use crate::mana::ManaType;
use crate::stack::Target;
use crate::turn::Step;
use crate::zones::Zone;
use alloc::vec::Vec;
use card_model::CounterKind;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DamageTarget {
    Player(PlayerId),
    Object(ObjectId),
}

/// Why a permanent became tapped or untapped (D-090 part 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TapCause {
    /// Paying a cost ({T}, "tap an untapped creature you control", crew).
    Cost,
    /// Tapped for mana: a mana ability, or as part of the payment planner's choices.
    Mana,
    /// Declared as an attacker (CR 508.1f).
    Attack,
    /// A resolving spell or ability ("tap target creature", "untap all lands").
    Effect,
    /// The untap step (CR 502.3).
    UntapStep,
}

/// Why an ability left the stack (D-090 part 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StackExit {
    /// It resolved.
    Resolved,
    /// It didn't: all its targets were illegal (CR 608.2b, `Fizzled`).
    NoLegalTargets,
    /// A spell or ability countered it (CR 701.6).
    Countered,
    /// Its controller left the game (CR 800.4a).
    ControllerLeft,
    /// Putting it on the stack was abandoned: a triggered ability with no legal mode or
    /// target (CR 603.3c–d).
    Abandoned,
    /// Its intervening "if" was false as it would resolve (CR 603.4): it did nothing.
    ConditionFalse,
    /// Exiled when a spell or ability ended the turn (CR 725.1b).
    Exiled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LossReason {
    /// CR 704.5a
    ZeroLife,
    /// CR 704.5b
    DrewFromEmptyLibrary,
    /// CR 704.6c / 903.10a: 21 or more combat damage from one commander.
    CommanderDamage,
    /// CR 704.5c / 122.1f: ten or more poison counters.
    Poison,
    /// CR 104.3e. A resolving instruction.
    Effect,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    GameStarted {
        seed: u64,
        num_players: u8,
    },
    StartingPlayerChosen {
        chooser: PlayerId,
        starting: PlayerId,
    },
    Shuffled {
        player: PlayerId,
    },
    MulliganDeclared {
        player: PlayerId,
        mulligan: bool,
    },
    TurnBegan {
        turn: u32,
        active: PlayerId,
    },
    StepBegan {
        step: Step,
    },
    ZoneChange {
        old: ObjectId,
        new: ObjectId,
        card_instance: CardInstanceId,
        from: Zone,
        to: Zone,
        /// As it last existed where it was (CR 608.2h): a creature (it "dies" if it went
        /// from the battlefield to a graveyard, CR 700.4), and the face it had up there
        /// (CR 712.6). D-090 part 2.
        creature: bool,
        face: u8,
        /// Where in the library it went (top or bottom), if it went to one (CR 401.4).
        position: Option<crate::zones::LibraryPosition>,
    },
    Drew {
        player: PlayerId,
        card: ObjectId,
    },
    DrewFromEmptyLibrary {
        player: PlayerId,
    },
    PriorityPassed {
        player: PlayerId,
    },
    /// CR 602.2a: an ability object was created on the stack.
    /// An activated or (`triggered`) triggered ability was put on the stack as the object
    /// `ability`; its text is `text` (CR 602.2a, 603.3). A triggered one is the one a
    /// `Triggered` event of the same `source` and `text` announced.
    AbilityActivated {
        player: PlayerId,
        ability: ObjectId,
        source: ObjectId,
        text: card_model::AbilityId,
        triggered: bool,
    },
    /// CR 601.2b / 700.2a
    ModesChosen {
        object: ObjectId,
        modes: Vec<u8>,
    },
    /// CR 107.3a
    XChosen {
        object: ObjectId,
        x: u32,
    },
    /// CR 601.2c
    TargetsChosen {
        object: ObjectId,
        targets: Vec<Target>,
    },
    /// CR 608.2b: every target illegal; the spell or ability doesn't resolve.
    Fizzled {
        object: ObjectId,
    },
    /// CR 701.6a
    Countered {
        object: ObjectId,
    },
    /// An ability left the stack (CR 608.2n) or ceased to exist (CR 800.4a).
    /// The ability `ability` left the stack without resolving, or after resolving: why.
    AbilityRemoved {
        ability: ObjectId,
        reason: StackExit,
    },
    /// CR 701.21a
    Sacrificed {
        player: PlayerId,
        object: ObjectId,
    },
    /// CR 800.4a: an object left the game with its owner.
    ObjectLeftGame {
        object: ObjectId,
    },
    /// CR 800.4a
    PlayerLeftGame {
        player: PlayerId,
    },
    /// CR 111.2. The controller of the creation event is the creator
    /// and owner. An entry replacement may change who controls the token.
    TokenCreated {
        object: ObjectId,
        card: card_model::CardDefId,
        controller: PlayerId,
    },
    /// CR 122
    CountersPut {
        object: ObjectId,
        kind: CounterKind,
        n: u32,
    },
    CountersRemoved {
        object: ObjectId,
        kind: CounterKind,
        n: u32,
    },
    /// CR 704.5d
    CeasedToExist {
        object: ObjectId,
    },
    /// CR 611.2
    /// CR 611.2: a resolving spell or ability made a continuous effect: `effects` on the
    /// objects `affected` (locked in, CR 611.2c), or rules that hold on no object
    /// (`abilities` of `card`, about `about`: "can't be blocked this turn"), until end of
    /// turn or for good. What it does is written in `effects` / `abilities`.
    ContinuousEffectBegan {
        id: u32,
        source: ObjectId,
        card: card_model::CardDefId,
        effects: Vec<card_model::ContinuousEffect>,
        affected: Vec<ObjectId>,
        abilities: Vec<card_model::AbilityId>,
        about: Option<ObjectId>,
        until_end_of_turn: bool,
    },
    /// CR 615: `amount` damage that would have been dealt to `target` was prevented.
    DamagePrevented {
        target: DamageTarget,
        amount: u32,
    },
    /// CR 614: a replacement effect from `source` modified an event.
    Replaced {
        source: ObjectId,
    },
    /// CR 303.4
    Attached {
        aura: ObjectId,
        to: ObjectId,
    },
    /// CR 112.2, 613.1b: the spell or permanent is now controlled by `controller`.
    ControlChanged {
        object: ObjectId,
        controller: PlayerId,
    },
    /// CR 509.1 / 734: a block declaration broke a restriction (menace) and was undone. No
    /// longer emitted (D-094): every answer offered leads to a legal declaration.
    BlockDeclarationIllegal {
        player: PlayerId,
    },
    /// CR 603.2: a triggered ability of `source` triggered.
    Triggered {
        source: ObjectId,
        controller: PlayerId,
        ability: card_model::AbilityId,
    },
    LandPlayed {
        player: PlayerId,
        land: ObjectId,
    },
    /// CR 601.2i: `spell` became cast, with face `face` up (CR 712.8), for its alternative
    /// cost `alt` if one was chosen (CR 118.9: flashback, evoke, overload, "without paying
    /// its mana cost"), and `tax` generic mana of commander tax in its total cost (CR 903.8).
    SpellCast {
        player: PlayerId,
        spell: ObjectId,
        face: u8,
        alt: Option<card_model::AbilityId>,
        tax: u32,
    },
    Resolved {
        spell: ObjectId,
    },
    Tapped {
        object: ObjectId,
        cause: TapCause,
    },
    Untapped {
        object: ObjectId,
        cause: TapCause,
    },
    /// One mana added to `player`'s pool, by `source` (a mana ability's permanent, or the
    /// source of the resolving spell or ability); `restricted`: it can be spent only as its
    /// ability says (CR 106.6).
    ManaAdded {
        player: PlayerId,
        mana: ManaType,
        source: Option<ObjectId>,
        restricted: bool,
    },
    /// `player` paid `amount` mana from their pool: these (one entry per mana).
    ManaPaid {
        player: PlayerId,
        amount: u32,
        mana: Vec<ManaType>,
    },
    ManaEmptied {
        player: PlayerId,
        amount: u32,
    },
    AttackerDeclared {
        attacker: ObjectId,
        defender: PlayerId,
    },
    BlockerDeclared {
        blocker: ObjectId,
        attacker: ObjectId,
    },
    DamageDealt {
        source: ObjectId,
        target: DamageTarget,
        amount: u32,
        combat: bool,
    },
    LifeChanged {
        player: PlayerId,
        delta: i32,
        life: i32,
    },
    DamageRemoved {
        object: ObjectId,
    },
    Discarded {
        player: PlayerId,
        card: ObjectId,
    },
    PlayerLost {
        player: PlayerId,
        reason: LossReason,
    },
    /// `winner: None` = draw (CR 104.4a).
    GameOver {
        winner: Option<PlayerId>,
    },
    /// CR 704.5n: an Equipment became unattached.
    Unattached {
        object: ObjectId,
    },
    /// CR 701.23a: `player` searched their library (looked at every card in it).
    SearchedLibrary {
        player: PlayerId,
    },
    /// CR 701.20a: these cards were shown to all players.
    Revealed {
        player: PlayerId,
        cards: Vec<ObjectId>,
    },
    /// CR 701.20e: `player` looked at the top `count` cards of their library.
    LookedAtLibrary {
        player: PlayerId,
        count: u32,
    },
    /// CR 701.22: `player` scried `count`, putting `bottom` of the cards on the bottom.
    Scried {
        player: PlayerId,
        count: u32,
        bottom: u32,
    },
    /// CR 701.25: `player` surveilled `count`, putting `graveyard` of the cards into their
    /// graveyard.
    Surveilled {
        player: PlayerId,
        count: u32,
        graveyard: u32,
    },
    /// Cards of `player`'s library were put on its top and/or bottom without leaving it.
    LibraryArranged {
        player: PlayerId,
        top: u32,
        bottom: u32,
    },
    /// CR 701.20e: `player` looked at these cards (hidden from everyone else).
    LookedAt {
        player: PlayerId,
        cards: Vec<ObjectId>,
    },
    /// CR 702.29c: `player` cycled `card` — discarded it to pay for its cycling ability.
    /// Follows the `Discarded` event for the same card.
    Cycled {
        player: PlayerId,
        card: ObjectId,
    },
    /// CR 506.4: a permanent stopped being a creature and was removed from combat.
    RemovedFromCombat {
        object: ObjectId,
    },
    /// CR 701.27a: the permanent turned over; `face` is the face now up. It is the same
    /// object (CR 701.27c).
    Transformed {
        object: ObjectId,
        face: u8,
    },
    /// `player` chose `chosen` for `object`: as the permanent entered (CR 614.12a), or for
    /// the spell or ability `object` while it resolved (CR 608.2c). Public.
    Chose {
        player: PlayerId,
        object: ObjectId,
        chosen: card_model::Chosen,
    },
    /// CR 701.19a: the permanent regenerated instead of being destroyed (damage removed,
    /// tapped, removed from combat: those have their own events before this one).
    Regenerated {
        object: ObjectId,
    },
    /// CR 707.4 / 707.5: `object` is now a copy of `card` (it became one, or entered or was
    /// created as one).
    BecameCopy {
        object: ObjectId,
        card: card_model::CardDefId,
    },
    /// CR 115.7: the spell or ability `object` has new targets (see the stack).
    TargetsChanged {
        object: ObjectId,
    },
    /// CR 707.10: `controller` put `copy`, a copy of the spell or ability `original`, on
    /// the stack (not cast, not activated).
    CopiedOnStack {
        copy: ObjectId,
        original: ObjectId,
        controller: PlayerId,
    },
    /// CR 508.1b: the attacker just declared (`AttackerDeclared`, with the planeswalker's
    /// controller as the defending player) attacks this planeswalker.
    AttacksPlaneswalker {
        attacker: ObjectId,
        planeswalker: ObjectId,
    },
    /// CR 114.2: `player` got the emblem `object` (in the command zone), whose abilities
    /// are these of `card`'s granted list. Public.
    EmblemCreated {
        object: ObjectId,
        player: PlayerId,
        card: card_model::CardDefId,
        abilities: alloc::vec::Vec<u16>,
    },
    /// Never emitted by the engine: added by [`crate::client::EventView::redact`] when the
    /// seat gets to see `object` (it entered a public zone, was drawn into the seat's hand,
    /// was revealed or looked at): it is `card`, with face `face` up.
    Identified {
        object: ObjectId,
        card: card_model::CardDefId,
        face: u8,
        owner: PlayerId,
    },
    /// Never emitted by the engine: what [`crate::client::EventView::redact`] says instead
    /// of a `ZoneChange` the seat can't follow (one side is in a hidden zone it may not see):
    /// a card of `owner`'s moved from `from` to `to`. The unseen side's id is
    /// [`crate::client::HIDDEN`] (CR 400.2, 400.7).
    MovedUnseen {
        owner: PlayerId,
        old: ObjectId,
        new: ObjectId,
        from: crate::zones::Zone,
        to: crate::zones::Zone,
        /// Where in the library it went, if it went to one: public (CR 401.4).
        position: Option<crate::zones::LibraryPosition>,
    },
    /// CR 702.21a: `player` chose to pay (`paid`) or not to pay the cost that keeps the
    /// spell or ability `at_stake` from being countered.
    PaidToSave {
        player: PlayerId,
        at_stake: ObjectId,
        paid: bool,
    },
    /// CR 608.2: the spell or ability `object` (on top of the stack) begins to resolve.
    ResolutionBegan {
        object: ObjectId,
    },
    /// "You may …" (CR 608.2d): `player` chose, as `object` resolved, whether to do it.
    MayChosen {
        player: PlayerId,
        object: ObjectId,
        yes: bool,
    },
    /// "… unless [player] pays …" (CR 118.12): whether they paid, as `object` resolved.
    UnlessPaid {
        player: PlayerId,
        object: ObjectId,
        paid: bool,
    },
    /// What `player`'s search of a library found (CR 701.23a), possibly nothing: those cards,
    /// still in the library. Another seat may learn only how many, unless they are revealed.
    SearchFound {
        player: PlayerId,
        cards: Vec<ObjectId>,
    },
    /// An effect would have created `wanted` tokens of one kind at once; at most `made` were
    /// (`effects::MAX_TOKENS_AT_ONCE`, a limit of this engine the user approved, not a rule).
    TokensCapped {
        controller: PlayerId,
        token: card_model::CardDefId,
        wanted: u64,
        made: u32,
    },
    /// CR 701.15a: `by` goaded `object` (public). Not said again if `by` had already goaded
    /// it (CR 701.15d).
    Goaded {
        object: ObjectId,
        by: PlayerId,
    },
    /// CR 701.15a: `object` is no longer goaded by `by` — that player's next turn began
    /// (or would have, CR 800.4m).
    GoadEnded {
        object: ObjectId,
        by: PlayerId,
    },
    /// CR 122.1: `n` counters of `kind` were put on `player` (poison, energy, experience).
    /// Public.
    PlayerCountersPut {
        player: PlayerId,
        kind: CounterKind,
        n: u32,
    },
    /// `n` counters of `kind` were removed from `player` (CR 107.14: paying {E}). Public.
    PlayerCountersRemoved {
        player: PlayerId,
        kind: CounterKind,
        n: u32,
    },
    /// A counter's rule replaced an event (CR 122.1c, d, h): a shield counter was removed
    /// instead of `object` being destroyed or dealt damage, a stun counter instead of its
    /// untapping, or it went to exile instead of a graveyard (a finality counter). The
    /// counter's removal is its own `CountersRemoved`. Public.
    CounterInstead {
        object: ObjectId,
        kind: CounterKind,
        instead_of: Instead,
    },
    /// CR 508.1h: the total cost to attack `player` determined for the attackers just chosen
    /// ({`total`}, generic; locked in). The payment that follows is reported by `ManaPaid`.
    /// Public.
    AttackCost {
        player: PlayerId,
        total: u32,
    },
    /// CR 509.1d. The generic price locked for this defender's blockers.
    BlockCost {
        player: PlayerId,
        total: u32,
    },
    /// CR 508.1h. One combined price including Phyrexian symbols.
    AttackManaCost {
        player: PlayerId,
        cost: card_model::ManaCost,
    },
    /// D-103: lasting effect `id` lets `player` play these cards (CR 601.3, 611.2) `until`
    /// — the cards an effect exiled or looked at. Each that changes zones again is a new
    /// object and no longer one of them (CR 400.7). An id another seat may not know is
    /// hidden from it like any id.
    MayPlay {
        id: u32,
        player: PlayerId,
        cards: Vec<ObjectId>,
        until: Until,
    },
    /// D-103: `spell` is being cast while `by` resolves, by its instructions (CR 608.2g:
    /// "cast [it]", "you may cast …"), not at a time a player has priority. `free`: the
    /// effect lets it be cast without paying its mana cost (CR 118.9; X is 0, CR 107.3b);
    /// otherwise the mana cost is paid as usual, or an alternative cost of the card named
    /// by the `SpellCast` that follows (the `alt` field there). Emitted just before that
    /// `SpellCast`. Public.
    CastWhileResolving {
        spell: ObjectId,
        by: ObjectId,
        free: bool,
    },
    /// CR 508.4: `attacker` was put onto the battlefield attacking (or an effect made it
    /// attacking) and is attacking `defender` — or the planeswalker `planeswalker` that
    /// `defender` controls. It was never declared as an attacker, so nothing that triggers
    /// on attacking triggers. Public.
    EnteredAttacking {
        attacker: ObjectId,
        defender: PlayerId,
        planeswalker: Option<ObjectId>,
    },
    /// CR 603.7 (D-106): delayed triggered ability `id` was made, controlled by `controller`,
    /// with the text of `ability`, its source `source` (CR 603.7d–e) and about `objects`
    /// (603.7c). How long it waits: `every_time` (CR 603.7b: a stated duration — it
    /// triggers every time until then, not once), `until_end_of_turn` (it ends at the
    /// cleanup of the one turn it waits in, 514.2 — this turn, or with `from_next_turn` the
    /// next; without it, when it has triggered — or, every time, with the game),
    /// `from_next_turn` (it can trigger only from the next turn on),
    /// `until_end_of_combat` (expires at combat end), or
    /// `until_your_turn` (expires at the start of the controller's next turn). When it
    /// triggers, `Triggered` names the same `ability`; when it ends, `DelayedEnded`.
    /// Public; each object as the seat may know it.
    DelayedCreated {
        id: u32,
        controller: PlayerId,
        source: ObjectId,
        ability: card_model::AbilityId,
        objects: Vec<ObjectId>,
        every_time: bool,
        until_end_of_turn: bool,
        from_next_turn: bool,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        until_your_turn: bool,
        /// CR 603.7b, 514.2. The first subsequent cleanup of this player ends the watch.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        through_next_turn_of: Option<PlayerId>,
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        until_end_of_combat: bool,
    },
    /// CR 603.7b, 514.2 (D-106): delayed triggered ability `id` (of a `DelayedCreated`) is
    /// gone: it has triggered (once), or its duration is over. Public.
    DelayedEnded {
        id: u32,
    },
    /// CR 702.26b, 702.26g: these permanents phased out — `objects` directly, `indirectly`
    /// the Auras and Equipment attached to them. They keep their ids: phasing is no zone
    /// change (702.26d), and each is now in `PlayerView::phased_out`. Public (D-108).
    PhasedOut {
        objects: Vec<ObjectId>,
        indirectly: Vec<ObjectId>,
    },
    /// CR 702.26c: these permanents phased in (with what had phased out indirectly with
    /// them): they are on the battlefield again, as they were. Public (D-108).
    PhasedIn {
        objects: Vec<ObjectId>,
    },
    /// CR 106.6 (D-110): the mana `ManaAdded` just reported carries what mana ability
    /// `ability` says about it — a restriction on how it can be spent and/or what spending
    /// it does (the ability's text says which). Public.
    ManaCarries {
        player: PlayerId,
        mana: ManaType,
        ability: card_model::AbilityId,
    },
    /// CR 106.6, 601.2h (D-110): `amount` mana of type `mana` made by `ability` (as
    /// `ManaCarries` said) is being spent, on the spell `on` (or the source of the ability
    /// being paid for; `None`: a cost paid while something resolves, a mana ability's own
    /// cost, or mana spent because nothing else could pay). Followed by its `ManaPaid`.
    /// Public.
    CarriedManaSpent {
        player: PlayerId,
        mana: ManaType,
        amount: u32,
        ability: card_model::AbilityId,
        on: Option<ObjectId>,
    },
    /// CR 608.2d (D-113): `player` chose, as the spell or ability `object` resolved, the
    /// instruction `index` of its choice (`text`, as the card says it). Public: a choice made
    /// on resolution is made openly.
    InstructionChosen {
        player: PlayerId,
        object: ObjectId,
        index: u8,
        text: alloc::string::String,
    },
    /// CR 701.23a (D-117): `player` searched `owner`'s library — another player's (a
    /// player's own is `SearchedLibrary`). What they found follows as `SearchFound`.
    SearchedLibraryOf {
        player: PlayerId,
        owner: PlayerId,
    },
    /// CR 701.20a, 701.20e, 402.3 (D-117): these cards, revealed or looked at in a hand for
    /// an effect, or revealed while exploring a library (D-156), are no
    /// longer shown. The relevant part of the effect is done, or the
    /// hand has ceased to be public (D-1720).
    NoLongerRevealed {
        cards: Vec<ObjectId>,
    },
    /// CR 601.2b, 602.2b. The hybrid portion of the cost as announced,
    /// before targets. Actual mana expenditure is reported by `ManaPaid`.
    HybridChosen {
        object: ObjectId,
        choices: Vec<crate::mana::HybridChoice>,
    },
    /// CR 701.16a: one public action, however many tokens its creation event made.
    Investigated {
        player: PlayerId,
        first_this_turn: bool,
    },
    /// CR 701.47b–c (D-136): the player completed the amass action. The
    /// chosen Army, if any, is public. `count` is the instructed amount,
    /// independent of counter replacements.
    Amassed {
        player: PlayerId,
        subtype: card_model::CreatureType,
        count: u32,
        army: Option<ObjectId>,
    },
    /// CR 601.2b, 602.2b: the mana/life split at announcement.
    PhyrexianChosen {
        object: ObjectId,
        choices: Vec<crate::mana::PhyrexianChoice>,
    },
    /// CR 726.1–4. A public change in designation.
    BecameMonarch {
        player: PlayerId,
    },
    /// CR 601.2b: the announced cost, before choosing targets. The
    /// individual cards used to pay it aren't chosen until CR 601.2h.
    AdditionalCostChosen {
        object: ObjectId,
        cost: alloc::boxed::Box<card_model::Cost>,
    },
    /// CR 701.44b–c. The permanent completed exploration. `land`
    /// describes what it revealed, if anything, before any move.
    Explored {
        player: PlayerId,
        object: ObjectId,
        land: Option<bool>,
    },
    /// CR 701.50b, d–f. Public completion of a single nonzero
    /// connive instruction. No hidden cards are named here.
    Connived {
        player: PlayerId,
        object: ObjectId,
        count: u32,
    },
    /// CR 601.2d. The allocation is public before payment.
    DivisionChosen {
        object: ObjectId,
        targets: Vec<Target>,
        shares: Vec<u32>,
    },
    /// CR 705.2. The face and (for a called flip) the call are
    /// public. No call means there was no winner or loser.
    CoinFlipped {
        player: PlayerId,
        heads: bool,
        called_heads: Option<bool>,
    },
    /// CR 706.1–2. Public natural faces in draw order and the
    /// amount added to each. One event for the batch.
    DiceRolled {
        player: PlayerId,
        sides: u16,
        natural: Vec<u32>,
        modifier: i64,
    },
    /// CR 717.2c. Emitted only on an actual change in level.
    ClassLevelChanged {
        object: ObjectId,
        level: u8,
    },
    /// CR 500.7. Scheduled after the current turn, ahead of all
    /// previously created extra turns. No object names are needed.
    ExtraTurnsGranted {
        player: PlayerId,
        count: u32,
        skip_untap: bool,
        lose_at_end: bool,
    },
    /// CR 500.8–10. Inserted after the current phase.
    ExtraPhasesGranted {
        phase: card_model::AddedPhase,
        count: u32,
        followed_by_main: bool,
    },
    /// CR 701.57b. Only the player and the discover value are needed.
    Discovered {
        player: PlayerId,
        amount: u32,
    },
    /// CR 708.4, 701.40a, 701.58a. Announce the method. No printed identity.
    FaceDown {
        object: ObjectId,
        how: card_model::FaceDown,
    },
    /// CR 702.37e, 702.168d. Announce the special action's cost.
    TurnUpCost {
        object: ObjectId,
        cost: card_model::ManaCost,
    },
    /// CR 708.8. Same object, now face up.
    TurnedFaceUp {
        object: ObjectId,
    },
    /// CR 500.4, 511.3. The preceding continuous effect has a
    /// specified end other than the usual cleanup.
    EffectEndsAt {
        id: u32,
        controller: PlayerId,
        until: card_model::EffectBoundary,
    },
    /// CR 701.40f, 701.58f. The card stays in its former zone.
    ManifestPrevented {
        object: ObjectId,
    },
    /// CR 701.62b. All possible instructions have completed.
    ManifestedDread {
        player: PlayerId,
    },
    /// CR 709.5g. The named door lost its unlocked designation.
    DoorLocked {
        player: PlayerId,
        object: crate::ObjectId,
        door: crate::rooms::Door,
    },
    /// CR 709.5h. This door unlocked on entry or afterwards.
    DoorUnlocked {
        player: PlayerId,
        object: crate::ObjectId,
        door: crate::rooms::Door,
    },
    /// CR 702.170a. This exiled card became plotted.
    Plotted {
        object: ObjectId,
    },
    /// CR 723.3c. A prepare spell is available in exile.
    Prepared {
        object: ObjectId,
        spell: ObjectId,
        card: card_model::CardDefId,
        player: PlayerId,
    },
    /// CR 723.3b–c. The permanent lost its prepared designation.
    Unprepared {
        object: ObjectId,
    },
    /// CR 732.1a. A first designation is distinct from a switch.
    TimeOfDayChanged {
        previous: Option<crate::turn::TimeOfDay>,
        now: crate::turn::TimeOfDay,
    },
    /// CR 702.141. A token must attack one of these players this turn if able.
    AttackRequired {
        object: ObjectId,
        opponents: Vec<PlayerId>,
    },
    /// CR 701.43. Each exertion is a separate event.
    Exerted {
        player: PlayerId,
        object: ObjectId,
    },
    /// CR 514.2. The temporary copy effect on this object ended.
    CopyEffectEnded {
        object: ObjectId,
    },
    /// CR 702.131c. A player can receive this only once.
    GotCitysBlessing {
        player: PlayerId,
    },
    /// CR 701.64. This permanent became harnessed.
    Harnessed {
        object: ObjectId,
    },
    /// CR 106.6, 106.12b. One original unit multiplied at
    /// production. Every unit carries the same ability, if any.
    /// A single unit retains the D-090 and D-110 events.
    ManaBundleAdded {
        player: PlayerId,
        mana: ManaType,
        amount: u32,
        source: Option<ObjectId>,
        restricted: bool,
        ability: Option<card_model::AbilityId>,
    },
    /// D-412. Which type and source the player chose as the play began.
    GraveyardPlayChosen {
        player: PlayerId,
        source: ObjectId,
        card: ObjectId,
        kind: card_model::CardType,
    },
    /// CR 404.3. The order of a simultaneous group, bottom first.
    GraveyardOrdered {
        player: PlayerId,
        cards: Vec<ObjectId>,
    },
    /// CR 701.54. A completed temptation and the creature chosen this time, if any.
    Tempted {
        player: PlayerId,
        bearer: Option<ObjectId>,
        times: u32,
    },
    /// CR 303.4b. The player an Aura enchants.
    AttachedToPlayer {
        aura: ObjectId,
        player: PlayerId,
    },
    /// CR 707.12. This copy can be cast. It has not yet been cast.
    CopiedInExile {
        original: ObjectId,
        copy: ObjectId,
        player: PlayerId,
        card: card_model::CardDefId,
    },
    /// CR 201.4, 608.2d. The chosen name is public.
    CardNameChosen {
        player: PlayerId,
        object: ObjectId,
        name: alloc::string::String,
    },
    /// D-517. Only the public price source, without
    /// the hidden-zone identity of the card.
    PriceChosen {
        player: PlayerId,
        source: ObjectId,
        ability: card_model::AbilityId,
    },
    /// D-518. The public source of a limited zone allowance.
    ZoneCastChosen {
        player: PlayerId,
        source: ObjectId,
        ability: card_model::AbilityId,
    },
    /// CR 101.4, 608.2d. A public number or all secret
    /// numbers revealed at the same time.
    NumbersRevealed {
        object: ObjectId,
        choices: Vec<(PlayerId, u32)>,
    },
    /// CR 702.179a–d. New public speed after an increase.
    SpeedIncreased {
        player: PlayerId,
        speed: u8,
    },
    /// CR 601.2b. Announced before targets. Actual payment is later.
    LifeForColorChosen {
        object: ObjectId,
        color: card_model::Color,
        payments: u32,
    },
    /// CR 702.95. Public battlefield objects, independent of card identity.
    Paired {
        first: ObjectId,
        second: ObjectId,
    },
    Unpaired {
        first: ObjectId,
        second: ObjectId,
    },
    /// CR 720.3b. The permanent became solved.
    CaseSolved {
        object: ObjectId,
    },
    /// D-995. The original number, before counter replacements.
    BecameMonstrous {
        object: ObjectId,
        amount: u32,
    },
    /// CR 724.1. `extra` also grants a turn after the next one.
    TurnControlScheduled {
        player: PlayerId,
        controller: PlayerId,
        extra: bool,
    },
    /// CR 724.3. Other players continue to act for themselves.
    TurnControlBegan {
        player: PlayerId,
        controller: PlayerId,
    },
    /// CR 310.9. Public designation as a battle enters or protection changes.
    BattleProtected {
        battle: ObjectId,
        player: PlayerId,
    },
    /// CR 508.1b, 508.4. Entering attacking is not declaring an attacker.
    AttacksBattle {
        attacker: ObjectId,
        battle: ObjectId,
        protector: PlayerId,
        entered: bool,
    },
    /// CR 509.1c. A requirement to block one particular attacker.
    BlockRequired {
        blocker: ObjectId,
        attacker: ObjectId,
        this_combat: bool,
    },
    /// CR 713.6. Two cards in exile entered as a single permanent.
    Melded {
        object: ObjectId,
        partner: ObjectId,
    },
    /// CR 713.8. A second card arrived from the same permanent.
    MeldSeparated {
        old: ObjectId,
        new: ObjectId,
        owner: PlayerId,
        card: card_model::CardDefId,
        card_instance: CardInstanceId,
        to: Zone,
        position: Option<crate::zones::LibraryPosition>,
    },
    /// CR 701.38d. All of one player's votes at their place in turn order.
    Voted {
        player: PlayerId,
        votes: Vec<crate::decision::Ballot>,
    },
    /// CR 106.4, 614.6. Previously unspent mana changed type.
    /// Includes only units whose type actually changed.
    ManaConverted {
        player: PlayerId,
        mana: ManaType,
        amount: u32,
    },
    /// CR 107.3i. X changed after the spell was cast.
    SpellXDoubled {
        spell: ObjectId,
        x: u32,
    },
    /// CR 103.2b. Public, but still outside the game.
    CompanionRevealed {
        player: PlayerId,
        card: card_model::CardDefId,
    },
    /// CR 116.2g. Clients hide the new hand id from other players.
    CompanionToHand {
        player: PlayerId,
        card: card_model::CardDefId,
        object: ObjectId,
    },
    /// CR 103.2c. After a companion choice, before shuffling.
    CommanderSetAside {
        player: PlayerId,
        card: card_model::CardDefId,
        object: ObjectId,
    },
    /// CR 612.5. The public rules text of this permanent changed.
    TextChanged {
        object: ObjectId,
    },
    /// CR 706.6. Public evidence of the ignored face. It never
    /// appears in DiceRolled and cannot cause a die-roll trigger.
    DieIgnored {
        player: PlayerId,
        position: u32,
        face: u32,
    },
    /// CR 706.4. Which of the two retained results was chosen.
    DieChosen {
        player: PlayerId,
        position: u8,
        result: u32,
    },
    /// CR 701.20e. The looked-at face is private to the observer.
    RandomHandLook {
        player: PlayerId,
        owner: PlayerId,
        card: Option<card_model::CardDefId>,
    },
    /// CR 701.61a. Public. The actual moves show which cost was paid.
    Foraged {
        player: PlayerId,
    },
    /// CR 702.171b. The designation was applied.
    BecameSaddled {
        object: ObjectId,
    },
    /// CR 609.4. Applies only to the next adapt action this turn.
    AdaptPermission {
        object: ObjectId,
        active: bool,
    },
    /// CR 601.2b. Announce the expanded cost before reductions.
    MonocoloredHybridChosen {
        object: ObjectId,
        cost: card_model::ManaCost,
    },
    /// CR 508.7. A new destination for an existing attacker.
    AttackReselected {
        attacker: ObjectId,
        defender: PlayerId,
        planeswalker: Option<ObjectId>,
        battle: Option<ObjectId>,
    },
    /// CR 509.4. A creature entered blocking without being declared.
    EnteredBlocking {
        blocker: ObjectId,
        attacker: ObjectId,
    },
    /// CR 727.5. Repeated takes are observable.
    TookInitiative {
        player: PlayerId,
    },
    EnteredUndercityRoom {
        player: PlayerId,
        object: ObjectId,
        room: card_model::UndercityRoom,
    },
    CompletedDungeon {
        player: PlayerId,
        object: ObjectId,
    },
    /// D-1405. Repeat the preceding public failed-draw and replacement
    /// events in this step. No choices or successful draws are elided.
    RepeatedDrawEvents {
        previous: u64,
        repetitions: DrawCount,
    },
    /// CR 702.140, 731.2. A spell became part of the same permanent.
    Mutated {
        object: ObjectId,
        spell: ObjectId,
        above: bool,
    },
    /// CR 731.3. One more component arrived, without a second departure.
    MergedSeparated {
        old: ObjectId,
        new: ObjectId,
        card_instance: CardInstanceId,
        owner: PlayerId,
        card: card_model::CardDefId,
        to: Zone,
        position: Option<crate::zones::LibraryPosition>,
    },
    /// CR 708.9. Reveal only the card and the old merged permanent.
    RevealedComponent {
        object: ObjectId,
        card: card_model::CardDefId,
        owner: PlayerId,
    },
    /// CR 701.60. Only the initial designation.
    Suspected {
        object: ObjectId,
    },
    /// CR 607.2d. A publicly chosen value for a linked ability.
    LinkedChoice {
        player: PlayerId,
        source: ObjectId,
        value: crate::objects::LinkedValue,
    },
    /// CR 612.2. A public choice, including an unused creature type.
    TypeWordChanged {
        player: PlayerId,
        object: ObjectId,
        word: card_model::TypeWord,
    },
    /// CR 702.195. Public designation for the rest of the game.
    GotEnduringStory {
        player: PlayerId,
    },
    /// D-1900. Other dungeons have their own command-zone object.
    EnteredDungeonRoom {
        player: PlayerId,
        object: ObjectId,
        room: card_model::DungeonRoom,
    },
    /// D-2330. Public battlefield choices and the resulting selection.
    /// No result when none of the nominees could be destroyed.
    RandomPermanentChosen {
        player: PlayerId,
        nominees: Vec<ObjectId>,
        selected: Option<ObjectId>,
    },
    /// D-2331. This designation applies to this resolution only.
    FriendsAndFoes {
        player: PlayerId,
        friends: Vec<PlayerId>,
        foes: Vec<PlayerId>,
    },
    /// CR 702.37e. Show the sacrifice cost before the special action's payment.
    MorphSacrifice {
        object: ObjectId,
        cost: alloc::boxed::Box<card_model::Cost>,
    },
    /// D-2348. This choice precedes the declaration and may prove impossible.
    RandomDefenderChosen {
        object: ObjectId,
        player: PlayerId,
    },
    BecameRenowned {
        object: ObjectId,
    },
    /// CR 103.2d. All sheets are revealed, only these three remain available.
    StickerSheetsRevealed {
        player: PlayerId,
        sheets: Vec<card_model::NameStickerSheet>,
        selected: [u32; 3],
    },
    /// CR 123.6b. Announce the new name including earlier stickers.
    NameStickerPlaced {
        player: PlayerId,
        object: ObjectId,
        sticker: crate::stickers::NameSticker,
        name: alloc::string::String,
    },
    /// CR 608.2d. Public even if the chosen player cannot act.
    RandomPlayerChosen {
        chooser: PlayerId,
        player: PlayerId,
    },
    /// CR 101.4. The next participant knows this choice, even
    /// though neither player has moved a card yet.
    ClashPositionChosen {
        player: PlayerId,
        bottom: bool,
    },
    /// CR 701.30d. A tie or no revealed cards means no winner.
    Clashed {
        player: PlayerId,
        opponent: PlayerId,
        winner: Option<PlayerId>,
    },
    /// CR 728. The previous game ended without a result. The
    /// engine includes the unshuffled cards to reset EventView's
    /// private index. Clients receive only public cards here.
    GameRestarted {
        starting: PlayerId,
        cards: Vec<RestartedCard>,
    },
    /// CR 116.2d. This player's exception lasts until cleanup.
    SearchBanIgnored {
        player: PlayerId,
        source: ObjectId,
        ability: card_model::AbilityId,
    },
    /// CR 724.1a, 614.10a. This instruction waits for actual combat.
    CombatControlScheduled {
        player: PlayerId,
        controller: PlayerId,
    },
    /// CR 724.4. Visibility changes at this point in the event stream.
    CombatControlChanged {
        player: PlayerId,
        controller: Option<PlayerId>,
    },
}

/// A new object for a card in a restarted game, before shuffling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestartedCard {
    pub object: ObjectId,
    pub owner: PlayerId,
    pub card: card_model::CardDefId,
    pub zone: Zone,
}

/// Exact remaining draws. Keep a large power as an exponent and an
/// offset instead of allocating digits proportional to the value of X.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawCount {
    Fixed(u32),
    TwoToPower {
        exponent: u32,
        completed: u64,
    },
    /// CR 121.2a. An instruction-level bonus before the first draw.
    PowerPlus {
        exponent: u32,
        extra: u32,
    },
}

impl DrawCount {
    pub(crate) fn plus_one(self) -> Self {
        match self {
            Self::Fixed(u32::MAX) => Self::TwoToPower {
                exponent: 32,
                completed: 0,
            },
            Self::Fixed(n) => Self::Fixed(n + 1),
            Self::TwoToPower {
                exponent,
                completed: 0,
            } => Self::PowerPlus { exponent, extra: 1 },
            Self::TwoToPower {
                exponent,
                completed,
            } => Self::TwoToPower {
                exponent,
                completed: completed - 1,
            },
            Self::PowerPlus { exponent, extra } => Self::PowerPlus {
                exponent,
                extra: extra + 1,
            },
        }
    }
}

impl core::fmt::Display for DrawCount {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Fixed(n) => write!(f, "{n}"),
            Self::PowerPlus { exponent, extra } => write!(f, "(2^{exponent} + {extra})"),
            Self::TwoToPower {
                exponent,
                completed,
            } => write!(f, "(2^{exponent} - {completed})"),
        }
    }
}

/// How long a permission to play cards lasts ([`Event::MayPlay`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Until {
    /// CR 514.2: until the cleanup of this turn.
    EndOfTurn,
    /// Until the cleanup of the player's next turn.
    EndOfYourNextTurn,
    /// For as long as each card stays where it is.
    WhileThere,
    /// CR 702.185a. After this turn, while the card stays in exile.
    AfterThisTurn,
    /// CR 500.4, 611.2a. Until the player's next end step begins.
    YourNextEndStep,
    /// CR 611.2a. Until that player exiles another card with this source.
    NextLinkedExile,
    /// CR 611.2a. The granting player's deadline can differ from
    /// the player who is allowed to play the card.
    NextEndStepOf(PlayerId),
}

/// What a counter's rule replaced ([`Event::CounterInstead`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Instead {
    /// CR 122.1c: destruction as the result of an effect.
    Destroyed,
    /// CR 122.1c: this much damage from this source (prevented).
    Damage { source: ObjectId, amount: u32 },
    /// CR 122.1d: an untap, for this reason.
    Untap(TapCause),
    /// CR 122.1h: being put into a graveyard from the battlefield (exiled instead).
    PutIntoGraveyard,
}

/// CR 107.1b, 706.2. Use signed arithmetic before clamping the result.
pub fn die_result(face: u32, modifier: i64) -> u32 {
    i64::from(face)
        .saturating_add(modifier)
        .clamp(0, i64::from(u32::MAX)) as u32
}
