//! The action vocabulary and its immediate results.

use super::*;

/// CR 120.4b. Both sides of a hit on a permanent are sampled before
/// applying any of the simultaneous results.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermanentHit {
    pub recipient: ObjectId,
    pub dealer: crate::objects::DamageDealer,
    pub amount: u32,
    pub other_creature: bool,
}

// An action is built and executed on the spot, never stored: the size of the largest
// variant (the one that carries last known information) doesn't matter.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameAction {
    /// CR 728.1–5. Rebuild all surviving seats and physical cards.
    Restart {
        starting: PlayerId,
        exempt: Vec<ObjectId>,
    },
    /// CR 702.16p. Start or end the attachment exception of an Aura.
    KeepAttachments {
        source: ObjectId,
        attachments: Option<Vec<ObjectId>>,
    },
    ChooseLinked {
        source: ObjectId,
        player: PlayerId,
        choice: crate::objects::LinkedChoice,
    },
    ChangeTypeWord {
        player: PlayerId,
        object: ObjectId,
        word: card_model::TypeWord,
    },
    /// CR 612.5. Immediate on the original, as it enters on the new object.
    ChangeText {
        object: ObjectId,
        text: Box<crate::effects::RulesText>,
    },
    /// CR 702.95. A single relationship, in both directions.
    Pair {
        player: PlayerId,
        first: ObjectId,
        second: ObjectId,
    },
    Unpair {
        member: ObjectId,
    },
    /// CR 400.7: the moved object becomes a new object.
    MoveZone {
        object: ObjectId,
        to: Zone,
        position: LibraryPosition,
        /// Controller on the battlefield/stack; defaults to the owner.
        controller: Option<PlayerId>,
        /// Entering the battlefield tapped (CR 614.1c–d).
        tapped: bool,
        /// Counters it enters with (CR 122.6).
        counters: Vec<(CounterKind, u32)>,
        /// The face it is put onto the stack or battlefield with (CR 712.8–712.11); 0 for
        /// the default: the front face, or from the stack the face that was up there.
        face: u8,
        /// It enters as a copy (CR 707.5): these are its copiable values.
        copy: Option<Box<crate::copy::Copiable>>,
        /// CR 611.2e. The resolving effect's entry characteristics.
        entering: Option<Box<crate::effects::EnteringEffect>>,
        meld: Option<crate::meld::MeldMove>,
    },
    /// CR 111.1: create a token (from a token definition) on the battlefield.
    CreateToken {
        token_pt: Option<(i32, i32)>,
        token: CardDefId,
        creator: PlayerId,
        controller: PlayerId,
        /// How it enters, as replacement effects modified it (CR 614.1c–d, 111.6).
        tapped: bool,
        counters: Vec<(CounterKind, u32)>,
        /// A token that's a copy (CR 707, 111.3): its copiable values.
        copy: Option<Box<crate::copy::Copiable>>,
        entering: Option<Box<crate::effects::EnteringEffect>>,
    },
    /// CR 704.5k: worlds entering together share the same starting time.
    WorldEnteredTogether {
        object: ObjectId,
        since: Timestamp,
    },
    /// CR 707.4: a permanent becomes a copy — these are its copiable values from now on.
    BecomeCopy {
        object: ObjectId,
        origin: Option<ObjectId>,
        values: crate::copy::Copiable,
        until_end_of_turn: bool,
    },
    /// CR 707.5. Entry as a copy that ends in cleanup.
    CopyUntilCleanup {
        object: ObjectId,
        prior: Option<Box<crate::copy::Copiable>>,
    },
    /// CR 122.1: put counters on a permanent.
    PutCounters {
        object: ObjectId,
        kind: CounterKind,
        n: u32,
    },
    /// CR 704.5q: remove counters.
    RemoveCounters {
        object: ObjectId,
        kind: CounterKind,
        n: u32,
    },
    /// CR 704.5d / 111.7: a token outside the battlefield ceases to exist.
    CeaseToExist {
        object: ObjectId,
    },
    /// CR 611.2: a continuous effect from a resolving spell or ability begins.
    AddContinuous {
        source: ObjectId,
        controller: PlayerId,
        affected: Vec<ObjectId>,
        effects: Vec<ContinuousEffect>,
        until_end_of_turn: bool,
        /// The card the effects are written on.
        card: CardDefId,
    },
    /// CR 609.7a, 615.8. One use for a chosen source.
    AddReflection {
        player: PlayerId,
        reflection: Box<crate::effects::Reflection>,
    },
    /// CR 615.7: create a prevention shield.
    AddShield {
        target: Target,
        amount: u32,
    },
    /// CR 509.4. Creatures entering as blockers of specified attackers.
    EnterBlocking {
        pairs: Vec<(ObjectId, ObjectId)>,
    },
    /// CR 509.1g–i: commit the legal declaration before looking for triggers.
    DeclareBlockers {
        blocks: Vec<(ObjectId, ObjectId)>,
    },
    /// CR 802.4. One defender in a multiplayer declaration.
    DeclareDefenderBlocks {
        player: PlayerId,
        blocks: Vec<(ObjectId, ObjectId)>,
    },
    /// CR 508.7. Keep the original declaration and change only the live destination.
    ReselectAttack {
        attacker: ObjectId,
        defender: PlayerId,
        planeswalker: Option<ObjectId>,
        battle: Option<ObjectId>,
    },
    /// CR 508.1d. Keep the requirements observed before payment.
    NoteRequiredAttackers(Vec<ObjectId>),
    /// CR 508.1k: commit the entire declaration after attack costs are paid.
    DeclareAttackers {
        player: PlayerId,
        attacks: Vec<crate::state::AttackInfo>,
    },
    /// CR 601.2i: `player` cast `spell` (remembered as it is now, for "their first … spell
    /// each turn").
    /// An ability of `source` begins to resolve (CR 608.2): one more time this turn.
    NoteResolved {
        source: ObjectId,
        ability: AbilityId,
    },
    /// CR 602.2b. Payment history required by an activated ability.
    NoteActivationPayment {
        ability: ObjectId,
        paid_from: crate::mana::PaidFrom,
    },
    NoteCast {
        /// Card immediately before it became a spell (CR 400.7h).
        previous: ObjectId,
        player: PlayerId,
        spell: ObjectId,
        jump_start: bool,
        paid_from: crate::mana::PaidFrom,
        phyrexian_life: u32,
    },
    /// CR 723.3a. This permanent becomes prepared.
    Prepare {
        object: ObjectId,
    },
    /// CR 723.3b. Remove the designation from a prepared permanent.
    Unprepare {
        object: ObjectId,
    },
    /// CR 603.2h. The player chose to perform this optional action.
    NoteActionTaken {
        source: ObjectId,
        ability: AbilityId,
        player: PlayerId,
    },
    /// CR 700.2a–b. This mode is unavailable for future announcements.
    NoteMode {
        source: ObjectId,
        ability: AbilityId,
        mode: u8,
        restriction: card_model::ModeRestriction,
    },
    /// D-112: an ability of `source` that triggers only once each turn has triggered.
    NoteTriggered {
        source: ObjectId,
        ability: AbilityId,
    },
    /// D-119 (CR 602.5b): an activated ability of `source` with a limit on its use has been
    /// activated (its activation is complete). Counted for the turn, and for the game when
    /// its limit is for the game.
    NoteActivated {
        source: ObjectId,
        ability: AbilityId,
    },
    /// D-2139. Only the resolving ability of this object receives extra uses.
    GrantLoyaltyUses {
        source: ObjectId,
        player: PlayerId,
        ability: AbilityId,
        count: u32,
    },
    /// CR 606.3. Record every loyalty activation of this object.
    NoteLoyalty {
        source: ObjectId,
        player: PlayerId,
        permission: crate::state::LoyaltyUse,
    },
    /// CR 602.2, 605.3. Reserve the first artifact activation this turn.
    NoteArtifactActivation {
        player: PlayerId,
    },
    /// CR 601.2f. Remember the declared targets before paying.
    NoteCreatureTargetActivation {
        player: PlayerId,
    },
    /// CR 702.6. The first activation has happened.
    NoteEquip {
        player: PlayerId,
    },
    /// CR 400.7, 611.2c. Spend only the grant containing this
    /// specific exile object, not a prior or later resolution.
    UseExileChoice {
        player: PlayerId,
        card: ObjectId,
        ability: AbilityId,
    },
    UsePrice {
        source: ObjectId,
        ability: AbilityId,
        player: PlayerId,
    },
    UseLinkedLand {
        source: ObjectId,
        ability: AbilityId,
    },
    UseZoneCast {
        card: ObjectId,
        source: ObjectId,
        ability: AbilityId,
        player: PlayerId,
    },
    /// D-412. Announced as a play or cast begins.
    UseGraveyardPlay {
        source: ObjectId,
        ability: AbilityId,
        player: PlayerId,
        card: ObjectId,
        kind: card_model::CardType,
    },
    /// CR 701.15a: `by` goads the permanent (nothing happens if `by` already has, 701.15d).
    Goad {
        object: ObjectId,
        by: PlayerId,
    },
    /// CR 701.15a, 800.4m: the goads of these players end (their next turn begins, or would).
    EndGoads {
        by: Vec<PlayerId>,
    },
    /// D-109 (CR 500.4, 800.4m): the "until your next turn" lasting effects of these players
    /// end (their next turn begins, or would).
    EndUntilYourTurn {
        of: Vec<PlayerId>,
    },
    /// CR 701.19a: create a regeneration shield on a permanent ("regenerate it").
    AddRegenerationShield {
        object: ObjectId,
    },
    /// CR 701.19a, 614.8: the permanent regenerates — all damage is removed from it, it is
    /// tapped, and it is removed from combat.
    Regenerate {
        object: ObjectId,
    },
    /// CR 611.2: abilities begin to work for a while on no object.
    AddLasting {
        /// CR 611.2d. A number locked in as an effect resolves.
        fixed_count: Option<u32>,
        source: ObjectId,
        controller: PlayerId,
        abilities: Vec<AbilityId>,
        about: Option<ObjectId>,
        until_end_of_turn: bool,
        while_source: bool,
        /// The cards it is about (D-103), fixed now.
        objects: Vec<ObjectId>,
        /// "Until the end of your next turn".
        until_your_next_turn: bool,
        /// "Until your next turn" (D-109): ends as its controller's next turn begins.
        until_your_turn_begins: bool,
        /// D-613. Expire at the beginning of the controller's next end step.
        until_your_next_end_step: bool,
        until_end_of_combat: bool,
        while_controlled: bool,
        while_counter: Option<CounterKind>,
        affected_player: Option<PlayerId>,
        spell_name: Option<alloc::string::String>,
    },
    /// CR 114.2: `owner` gets an emblem with these abilities of `card`'s granted list.
    CreateEmblem {
        card: CardDefId,
        abilities: Vec<u16>,
        owner: PlayerId,
    },
    /// CR 603.7: a delayed triggered ability is created (its `id` is assigned here).
    AddDelayed {
        delayed: crate::effects::Delayed,
    },
    /// CR 603.7c: it has triggered (or can't any more) and is gone.
    RemoveDelayed {
        id: u32,
    },
    /// Use up `n` of a shield's remaining prevention.
    ConsumeShield {
        id: u32,
        n: u32,
    },
    /// CR 731.3a–b. Order just the components of one departed object.
    OrderComponents {
        owner: PlayerId,
        zone: Zone,
        cards: Vec<crate::CardInstanceId>,
    },
    /// D-1323. A replacement has affected the next entry batch.
    EndEntryCopies {
        ids: alloc::collections::BTreeSet<u32>,
    },
    /// CR 502.3: every restriction that lasted through this untap step expires.
    EndUntapRestrictions {
        ids: alloc::collections::BTreeSet<u32>,
    },
    /// CR 614.10a: one replacement effect skips this untap step.
    SkipUntapStep {
        id: u32,
    },
    /// CR 614.10a. Consume one scheduled extra turn.
    SkipExtraTurn {
        player: PlayerId,
    },
    /// CR 614.10: skip this upkeep entirely.
    SkipUpkeep,
    /// CR 614.10: skip this draw step entirely.
    SkipDrawStep,
    /// CR 500.4, 611.2a. Expire play permissions before end-step triggers.
    BeginEndStep {
        active: PlayerId,
    },
    /// CR 702.30a: all beginning-of-upkeep triggers have read control history.
    BeginUpkeep {
        active: PlayerId,
    },
    /// CR 514.2: "until end of turn" and "this turn" effects end.
    ExpireEndOfTurn,
    /// CR 303.4: attach an Aura to an object.
    Attach {
        aura: ObjectId,
        to: ObjectId,
    },
    /// CR 701.3c: a permanent attached to a different object gets a new timestamp.
    NewTimestamp {
        object: ObjectId,
    },
    /// CR 704.5n: an Equipment becomes unattached (it stays on the battlefield).
    Unattach {
        object: ObjectId,
    },
    /// CR 704.3, 704.5n. All illegal attachments in one check.
    UnattachTogether {
        objects: Vec<ObjectId>,
    },
    /// CR 613.1b / 302.6: a permanent's (layered) controller changed; it is summoning sick
    /// for its new controller.
    ControlChanged {
        object: ObjectId,
        controller: PlayerId,
    },
    /// CR 903.8: a commander was cast from the command zone (the tax grows).
    CommanderCast {
        player: PlayerId,
        card: crate::ids::CardInstanceId,
    },
    /// CR 608.2h. Remember a declared attacker's last destination.
    RecordAttackLki {
        attacker: ObjectId,
        had_destination: bool,
    },
    /// CR 608.2h, 707.2. A copy trigger remembers the
    /// copiable values of one of its tokens on departure.
    RecordTokenLki {
        object: ObjectId,
        values: crate::copy::Copiable,
    },
    /// CR 113.7a: an ability on the stack remembers its source as it last existed.
    RecordSourceLki {
        ability: ObjectId,
        chars: Characteristics,
        is_token: bool,
        tapped: bool,
        attacking: bool,
    },
    /// CR 113.7a, 603.3: so does a triggered ability that has triggered and waits to be put
    /// on the stack — every pending trigger of `source`, which is leaving the battlefield.
    RecordPendingSourceLki {
        source: ObjectId,
        chars: Characteristics,
        is_token: bool,
        tapped: bool,
        attacking: bool,
    },
    /// CR 121.1. Drawing from an empty library sets the CR 704.5b flag.
    Draw {
        player: PlayerId,
    },
    Shuffle {
        player: PlayerId,
    },
    /// CR 701.24b. Cards found and staying in this library
    /// remain there but do not participate in the shuffle.
    ShuffleExcept {
        player: PlayerId,
        found: Vec<ObjectId>,
    },
    /// D-691. Keep the last group looked at out of the randomization.
    ShuffleBelow {
        player: PlayerId,
        keep: usize,
    },
    /// CR 508.1f, 601.2h, 701.26a. One instruction taps the set.
    TapTogether {
        objects: Vec<ObjectId>,
        cause: crate::events::TapCause,
    },
    Tap {
        object: ObjectId,
        /// What tapped it (reported in the event).
        cause: crate::events::TapCause,
    },
    /// CR 508.4: a creature put onto the battlefield attacking (not declared as an
    /// attacker): it attacks `defender`, or the planeswalker `planeswalker` they control. It
    /// is unblocked (CR 508.4d) until a blocker is declared for it.
    EnterCombat {
        attacker: ObjectId,
        defender: PlayerId,
        planeswalker: Option<ObjectId>,
        battle: Option<ObjectId>,
    },
    /// CR 701.27: a double-faced permanent turns over.
    Transform {
        object: ObjectId,
    },
    /// CR 608.2f. The matching group was determined before turning.
    TransformTogether(Vec<ObjectId>),
    ChooseTransformOpponent {
        opponent: PlayerId,
    },
    /// CR 716.3d: an Adventure spell is resolving: once exiled, `player` may cast it.
    SendOnAdventure {
        spell: ObjectId,
        player: PlayerId,
    },
    Untap {
        object: ObjectId,
        cause: crate::events::TapCause,
    },
    /// CR 502.3, 603.10. All the permanents in one instruction.
    UntapTogether {
        objects: Vec<ObjectId>,
        cause: crate::events::TapCause,
    },
    AddMana {
        origin: crate::mana::ManaOrigin,
        amount: u32,
        player: PlayerId,
        mana: ManaType,
        /// What made it (reported in the event).
        source: Option<ObjectId>,
    },
    /// CR 608.2c. On resolution, update the permanent's payment note.
    RememberManaType {
        source: ObjectId,
        ability: AbilityId,
        mana: ManaType,
    },
    /// CR 601.2h: pay specific symbols plus the chosen generic allocation.
    PayMana {
        /// D-1140. A pending activation, before its instruction to note a type.
        note_for: Option<ObjectId>,
        /// CR 601.2h. Only the spell itself records this payment.
        spell: Option<ObjectId>,
        player: PlayerId,
        requirement: ManaRequirement,
        generic: [u32; 6],
    },
    /// CR 500.5: unspent mana empties as a step ends.
    EmptyManaPool {
        player: PlayerId,
        keep: [bool; 6],
        convert: Option<ManaType>,
    },
    /// CR 120.3: damage to a player causes life loss; to a creature, it is marked.
    Damage {
        source: ObjectId,
        target: DamageTarget,
        amount: u32,
        combat: bool,
        /// The source had deathtouch (CR 702.2b, 704.5h).
        deathtouch: bool,
        /// The source had infect / wither (CR 120.3b, 120.3d): to a player the damage is no
        /// loss of life, to a creature it isn't marked — the counters that are its result
        /// are a replaceable event of their own (`frames::apply`, CR 120.4c).
        infect: bool,
        wither: bool,
    },
    GainLife {
        player: PlayerId,
        amount: u32,
    },
    LoseLife {
        player: PlayerId,
        amount: u32,
    },
    /// CR 514.2.
    RemoveDamage {
        object: ObjectId,
    },
    /// CR 727. Taking it again still causes a venture trigger.
    TakeInitiative {
        player: PlayerId,
    },
    EnterDungeonRoom {
        player: PlayerId,
        room: card_model::DungeonRoom,
    },
    CompleteDungeon {
        player: PlayerId,
    },
    /// CR 726.1–4. Change the one public designation.
    BecomeMonarch {
        player: PlayerId,
    },
    LoseGame {
        player: PlayerId,
        reason: LossReason,
    },
    /// CR 602.2a / 603.3: create an activated or triggered ability object on the stack.
    PutAbilityOnStack {
        controller: PlayerId,
        source: ObjectId,
        source_card: CardDefId,
        ability: AbilityId,
        triggered: bool,
        source_lki: Option<Characteristics>,
        /// The object whose event triggered the ability, and its last known information.
        subject: Option<ObjectId>,
        subject_lki: Option<Characteristics>,
        facts: crate::triggers::EventFacts,
        /// A delayed triggered ability's objects (CR 603.7c).
        remembered: Vec<ObjectId>,
        token_group: Vec<crate::triggers::TokenToCopy>,
    },
    /// CR 608.2h: an ability on the stack remembers the triggering object as it last
    /// existed, once that object leaves the battlefield.
    RecordSubjectLki {
        ability: ObjectId,
        chars: Characteristics,
    },
    /// CR 601.2b–c: record the announced modes, X and targets of a stack object.
    SetStackChoices {
        object: ObjectId,
        modes: Vec<u8>,
        x: u32,
        targets: Vec<Vec<Target>>,
        target_gaps: crate::stack::TargetGaps,
    },
    /// CR 107.3i, 202.3e. Double the value on the spell, not its payment.
    DoubleSpellX {
        object: ObjectId,
    },
    /// CR 608.2n / 608.2b / 701.6a: an ability leaves the stack and ceases to exist.
    RemoveAbility {
        ability: ObjectId,
        /// Why (reported in the event).
        reason: crate::events::StackExit,
    },
    /// CR 800.4a: a player leaves a multiplayer game.
    LeaveGame {
        player: PlayerId,
    },
    /// CR 404.3. A permutation of the graveyard cards that
    /// just arrived in one batch, first card deepest.
    OrderGraveyard {
        player: PlayerId,
        cards: Vec<ObjectId>,
    },
    /// CR 401.4 / 701.22a: put cards that are in `player`'s library on its top and/or its
    /// bottom. They stay in the library, so they stay the same objects (CR 400.7 is about
    /// changing zones).
    ArrangeLibrary {
        player: PlayerId,
        /// The first listed ends up on top.
        top: Vec<ObjectId>,
        /// The last listed ends up bottom-most.
        bottom: Vec<ObjectId>,
        /// The bottom cards go in a random order instead of the listed one.
        random_bottom: bool,
    },
    /// CR 106.6: add mana that carries what mana ability `ability` says about it: a
    /// restriction on how it can be spent (kept apart from the pool) and/or what spending
    /// it does (a unit of the pool, noted; D-110).
    AddCarriedMana {
        origin: crate::mana::ManaOrigin,
        amount: u32,
        player: PlayerId,
        mana: ManaType,
        ability: AbilityId,
        chosen: Option<card_model::Chosen>,
        source: Option<ObjectId>,
    },
    /// CR 106.6: `amount` of the restricted mana at `entry` is about to pay for something
    /// it may be spent on (`on`, as `Event::CarriedManaSpent` says): it joins the rest of
    /// the pool, to be paid with it.
    ReleaseRestrictedMana {
        player: PlayerId,
        entry: u32,
        amount: u32,
        on: Option<ObjectId>,
    },
    /// D-110: `amount` of the noted pool units at `rider_mana[entry]` are the ones about to
    /// pay (with the `PayMana` that follows).
    SpendRiderMana {
        player: PlayerId,
        entry: u32,
        amount: u32,
        on: Option<ObjectId>,
    },
    /// D-509. These ordinary units are committed to the next PayMana.
    SpendOriginMana {
        player: PlayerId,
        entry: u32,
        amount: u32,
    },
    /// D-1843. Give the recipient's next spell a cascade trigger.
    NextCascade {
        player: PlayerId,
        source: ObjectId,
        card: CardDefId,
        trigger: u16,
    },
    /// D-511. Provide a payment keyword for the next cast.
    NextTapPayment {
        player: PlayerId,
        grant: crate::state::NextTapPayment,
    },
    /// CR 609.4. Until the first matching cast this turn.
    NextFlash {
        player: PlayerId,
        kind: crate::state::NextFlash,
    },
    /// D-339. Protect the next matching spell this turn.
    ProtectNextSpell {
        player: PlayerId,
        types: Vec<card_model::CardType>,
    },
    /// CR 106.6, 611.2. The spell cannot be countered because of a
    /// mana rider or an instruction covering the next spell.
    SetUncounterable {
        object: ObjectId,
    },
    /// CR 701.9. Record only a completed discard, after replacements.
    RecordDiscard {
        player: PlayerId,
        card: ObjectId,
        revealed: bool,
    },
    /// CR 701.21a. An actual sacrifice at a cost or during resolution.
    RecordSacrifice {
        player: PlayerId,
        object: ObjectId,
        kinds: Vec<card_model::SacrificeKind>,
    },
    /// CR 608.2h: record the characteristics at payment on the stack object.
    SetSacrifices {
        object: ObjectId,
        sacrifices: Vec<Characteristics>,
    },
    /// CR 400.7j. Only chosen cards in exile, excluding the source.
    RememberPaidExile {
        activation: ObjectId,
        card: ObjectId,
    },
    /// CR 702.167c. Keep separate from the source to return.
    RememberCraftMaterial {
        activation: ObjectId,
        card: ObjectId,
    },
    /// D-779. The visible characteristics of a paid discard.
    SetPaidDiscard {
        object: ObjectId,
        card: alloc::boxed::Box<Characteristics>,
    },
    /// CR 112.2, 613.1b. Keep the casting and all choices intact.
    GainSpellControl {
        object: ObjectId,
        controller: PlayerId,
    },
    /// CR 115.7: the spell or ability `object` on the stack now has these targets.
    SetTargets {
        object: ObjectId,
        targets: Vec<Vec<crate::stack::Target>>,
    },
    /// CR 506.4: an attacking or blocking creature that stopped being a creature is
    /// removed from combat.
    RemoveFromCombat {
        object: ObjectId,
    },
    /// CR 601.2b: the spell is being cast with this alternative cost (an ability of its
    /// card).
    SetCastAlt {
        object: ObjectId,
        ability: card_model::AbilityId,
    },
    /// CR 614.12a: what `player` chose for permanent `object` as it entered ("as this
    /// enters, choose a creature type"): the permanent has it from now on (CR 607.2d).
    SetChosen {
        object: ObjectId,
        player: PlayerId,
        chosen: card_model::Chosen,
    },
    /// CR 707.10d. Assign every slot to one permanent or player.
    CopyForTarget {
        original: ObjectId,
        controller: PlayerId,
        target: Target,
    },
    /// CR 707.10: put a copy of the spell or ability `original` on the stack under
    /// `controller`'s control, with everything decided for it; `except` are exceptions of
    /// the copy effect written on card `written_on` (CR 707.9). Returns the copy's id.
    CopyStackObject {
        original: ObjectId,
        controller: PlayerId,
        except: Vec<card_model::CopyExcept>,
        written_on: card_model::CardDefId,
    },
    /// CR 122.1: put counters on a player (poison, energy, experience).
    PutPlayerCounters {
        player: PlayerId,
        kind: CounterKind,
        n: u32,
    },
    /// CR 107.14: remove counters from a player (paying {E}).
    RemovePlayerCounters {
        player: PlayerId,
        kind: CounterKind,
        n: u32,
    },
    /// CR 702.26b, 702.26g–h: these permanents phase out, at once, and with each the Auras
    /// and Equipment attached to it (indirectly). Not a zone change and not a replaceable
    /// event (D-108): no trigger, no new object (702.26d).
    PhaseOut {
        objects: Vec<ObjectId>,
    },
    /// CR 610.4. Only directly phased permanents track the source.
    PhaseOutUntil {
        objects: Vec<ObjectId>,
        until: crate::objects::PhaseReturn,
    },
    /// CR 610.4d. Return one simultaneous set after their sources leave.
    PhaseInOnDeparture {
        objects: Vec<ObjectId>,
    },
    /// CR 702.26c, 702.26g, 702.26i: these phased-out permanents phase in, at once, with
    /// what phased out indirectly with them.
    PhaseIn {
        objects: Vec<ObjectId>,
    },
    /// D-117: a number in `0..below`, each equally likely, from the game's random stream
    /// (invariant 1) — "discard a card at random" picks among the cards that qualify, in
    /// the order of their zone. Nothing else changes and nothing is told: the pick shows
    /// only in what the effect then does with it.
    Random {
        below: u32,
    },
    /// CR 701.16a, 608.2i: remember the investigation itself, separately
    /// from the Clues created after applying replacement effects.
    NoteInvestigation {
        player: PlayerId,
    },
    /// CR 610.3b. Only a future change to an opponent ends this exile.
    SetMonarchExile {
        card: ObjectId,
        controller: Option<PlayerId>,
    },
    /// CR 610.3. Only the exact object in exile can return (CR 400.7).
    SetExileDuration {
        card: ObjectId,
        source: Option<ObjectId>,
    },
    /// CR 400.7f (2026-11-06). Associate a pending host-leaves trigger
    /// with the graveyard object its Aura source became.
    RecordDepartedAura {
        source: ObjectId,
        host: ObjectId,
        card: ObjectId,
    },
    /// CR 601.2b: announced on the spell, including when cast for free.
    SetOptionalCost {
        object: ObjectId,
        kind: card_model::OptionalCostKind,
    },
    /// CR 601.2d: assigned amounts, in target order.
    SetDivision {
        object: ObjectId,
        choice: crate::stack::DivisionChoice,
    },
    /// CR 601.2h, 602.2b, 702.184a. Remember the permanent
    /// chosen for the cost, including for copies (CR 707.10).
    SetAbilitySubject {
        ability: ObjectId,
        object: ObjectId,
    },
    SolveCase {
        object: ObjectId,
    },
    /// CR 702.122b. Tapping to pay the activation cost is crewing.
    NoteCrew {
        ability: ObjectId,
        vehicle: ObjectId,
        crew: Vec<ObjectId>,
    },
    /// CR 702.171c. Track the creatures used even if the ability never resolves.
    NoteSaddlers {
        mount: ObjectId,
        riders: Vec<ObjectId>,
    },
    Saddle {
        object: ObjectId,
    },
    SetNextAdapt {
        object: ObjectId,
        active: bool,
    },
    BecomeMonstrous {
        object: ObjectId,
        amount: u32,
    },
    SetClassLevel {
        object: ObjectId,
        level: u8,
    },
    /// CR 500.7. Insert one grant immediately after the current turn.
    GrantExtraTurns(crate::turn::ExtraTurns),
    /// CR 724.1. Wait until the player's next actual turn.
    ScheduleControl {
        player: PlayerId,
        controller: PlayerId,
        extra: bool,
    },
    /// CR 104.2b. End a game with a winner by effect.
    WinGame {
        player: PlayerId,
    },
    /// CR 500.8–10. Insert after the specified phase.
    GrantExtraPhases {
        after: card_model::PhaseBoundary,
        phase: card_model::AddedPhase,
        count: u32,
        followed_by_main: bool,
        delayed: Option<u32>,
        redirected: Option<crate::turn::RedirectedAttack>,
    },
    /// CR 701.57b. Complete the action after all its zone changes.
    Discover {
        player: PlayerId,
        amount: u32,
    },
    /// CR 708.4, 701.40a, 701.58a. Set the characteristics before
    /// announcing a spell or proposing the battlefield entry.
    FaceDown {
        object: ObjectId,
        how: card_model::FaceDown,
    },
    /// CR 116.2b, 708.8. After payment, with no zone change.
    TurnFaceUp {
        object: ObjectId,
    },
    /// CR 702.62a. A creature spell cast by the suspend trigger.
    SuspendHaste {
        spell: ObjectId,
    },
    /// D-216. A resolved change with a specified end before or
    /// after cleanup.
    AddContinuousUntil {
        source: ObjectId,
        controller: PlayerId,
        affected: Vec<ObjectId>,
        effects: Vec<ContinuousEffect>,
        until: card_model::EffectBoundary,
        card: CardDefId,
    },
    /// CR 611.2a. The land keeps this mana ability indefinitely
    /// if the payment card has already left exile.
    LandManaUntilCast {
        source: ObjectId,
        controller: PlayerId,
        land: ObjectId,
        card: CardDefId,
        grant: u16,
        exiled: Option<ObjectId>,
    },
    /// CR 511.3. Remove all creatures from combat and end
    /// effects running through this combat.
    EndCombat,
    /// CR 725.1a. Abandon only the abilities already waiting to be stacked.
    ForgetWaitingTriggers,
    /// CR 701.40f, 701.58f. Entry was prohibited.
    CancelManifest {
        object: ObjectId,
    },
    /// CR 709.5g. An effect takes away one designation.
    LockDoor {
        player: PlayerId,
        object: crate::ObjectId,
        door: crate::rooms::Door,
    },
    /// CR 709.5e–f. Payment or an effect grants one designation.
    UnlockDoor {
        player: PlayerId,
        object: crate::ObjectId,
        door: crate::rooms::Door,
    },
    /// CR 702.170a. Exile and payment have both finished.
    MarkPlotted {
        object: ObjectId,
    },
    /// CR 702.47b. All cards are revealed together.
    Splice {
        object: ObjectId,
        cards: Vec<ObjectId>,
    },
    /// D-481. Only a successful move to exile creates this permission.
    GrantSearchCard {
        object: ObjectId,
        player: PlayerId,
    },
    /// D-873. Both permissions end as soon as this object leaves exile.
    GrantPrivatePlay {
        object: ObjectId,
        player: PlayerId,
        permission: card_model::ExilePlay,
    },
    /// CR 406.3. Preserve the searcher's right to look
    /// at this card while it remains in exile.
    LookInExile {
        object: ObjectId,
        player: PlayerId,
    },
    /// CR 406.3a. Turn a card face up immediately before casting from exile.
    RevealInExile {
        object: ObjectId,
    },
    /// CR 400.7k. An uncast card leaves exile for a public zone.
    FollowMadness {
        old: ObjectId,
        new: ObjectId,
    },
    /// D-214. Publish all hits in a simultaneous batch together.
    RecordDamage(Vec<(ObjectId, DamageTarget, u32, bool)>),
    /// D-1810. Types and controllers at the instant of the hit.
    RecordDamageDealers(Vec<PermanentHit>),
    /// CR 702.173a. The controller at the moment of damage.
    EnableFreerunning(PlayerId),
    /// D-1354. Publish the types after the whole damage batch.
    RecordCombatDamageTypes(
        crate::state::CombatDamageTypes,
        Vec<(alloc::string::String, PlayerId)>,
    ),
    /// D-830. Use the sources as they were when the batch happened.
    RecordNoncombatDamage(Vec<(PlayerId, Vec<card_model::Color>, u32)>),
    /// CR 732.1–2. The game itself acquires this designation.
    SetTimeOfDay(crate::turn::TimeOfDay),
    /// CR 702.190b. Remember the attack for a permanent spell.
    SneakPaid {
        spell: ObjectId,
        defender: DamageTarget,
    },
    /// CR 608.2h. Remember the returned creature's mana value.
    NoteReturnedManaValue {
        spell: ObjectId,
        returned: ObjectId,
    },
    /// CR 702.49c. The attack returned as a cost fixes the defender.
    NinjutsuPaid {
        ability: ObjectId,
        defender: DamageTarget,
    },
    /// CR 509.1c. Record a requirement without forcing an illegal block.
    RequireBlock(crate::state::BlockRequirement),
    /// CR 702.141. Set the new token's attack assignment.
    RequireAttack {
        object: ObjectId,
        opponents: Vec<PlayerId>,
    },
    /// CR 701.43d. Only a particular optional attack cost may
    /// have an associated "when you do" trigger.
    Exert {
        player: PlayerId,
        object: ObjectId,
        linked: Option<AbilityId>,
    },
    EndExert {
        player: PlayerId,
    },
    /// CR 400.7a. A layer-six grant tied to a spell.
    GrantSpell {
        spell: ObjectId,
        source: ObjectId,
        controller: PlayerId,
        effects: Vec<ContinuousEffect>,
        until_end_of_turn: bool,
        card: CardDefId,
    },
    /// CR 106.6, 601.2i. One grant per matching mana spent.
    ManaHaste {
        spell: ObjectId,
        source: ObjectId,
        ability: AbilityId,
    },
    /// CR 607.2a. Record the exact source and exiling ability.
    LinkExile {
        object: ObjectId,
        source: ObjectId,
        ability: AbilityId,
        viewer: Option<PlayerId>,
    },
    /// CR 702.131a–c. This player's permanent public designation.
    GetCitysBlessing {
        player: PlayerId,
    },
    /// CR 701.64a. This permanent becomes harnessed if necessary.
    Harness {
        object: ObjectId,
    },
    /// CR 702.51a. This tap paid for the spell through convoke.
    NoteConvoker {
        object: ObjectId,
        creature: ObjectId,
    },
    /// D-1717. Top-card visibility and donated abilities wait
    /// until plotting from the library finishes.
    HideTopForPlot(PlayerId),
    /// CR 401.5. A spell, activation or plot action is complete.
    RevealChangedTop,
    /// CR 701.3, 613.7m. All selected using the same view,
    /// ordered by their new relative timestamps.
    AttachTogether {
        /// Each pair is an attachment and its new host.
        attachments: Vec<(ObjectId, ObjectId)>,
    },
    /// CR 607.2d, 701.3. Choices indexed by the simultaneous move.
    AttachWithChoices {
        attachments: Vec<(ObjectId, ObjectId)>,
        choices: Vec<(u32, PlayerId, crate::objects::LinkedChoice)>,
    },
    /// CR 702.103e. Illegal Aura target as resolution begins.
    EndBestow {
        spell: ObjectId,
    },
    /// CR 701.54. Complete the choice, even with no creature.
    Tempt {
        player: PlayerId,
        bearer: Option<ObjectId>,
    },
    /// CR 303.4b. Enchant a player as this Aura enters.
    AttachToPlayer {
        aura: ObjectId,
        player: PlayerId,
    },
    /// CR 707.12. Copy a public card within exile for a subsequent cast.
    CopyInExile {
        original: ObjectId,
        player: PlayerId,
    },
    /// CR 701.65a. The post-replacement exile object.
    MarkAirbent {
        object: ObjectId,
    },
    /// CR 702.192a. Use the resolving spell's printed identity,
    /// independent of the original card's current zone.
    CopyResolvedSpell {
        original: ObjectId,
        player: PlayerId,
        card: CardDefId,
    },
    /// CR 702.179a–d. A player's speed is independent of objects.
    IncreaseSpeed {
        player: PlayerId,
    },
    MarkSpeedTrigger {
        player: PlayerId,
    },
    /// CR 701.20a. Reveal a card to pay for a spell.
    ShowPayment {
        object: ObjectId,
        card: ObjectId,
    },
    /// CR 101.4, 615.5. Each affected permanent supplies its
    /// own control-changing effect in the same damage event.
    GiveControl {
        grants: Vec<(ObjectId, PlayerId)>,
    },
    /// CR 701.12b. Both control changes take effect together.
    ExchangeControl {
        source: ObjectId,
        card: CardDefId,
        grants: [(ObjectId, PlayerId); 2],
    },
    /// CR 611.2c. All sets take effect before checking
    /// for any newly ended control-dependent effects.
    ControlGroups {
        source: ObjectId,
        card: CardDefId,
        groups: Vec<(PlayerId, Vec<ObjectId>)>,
        haste: bool,
        until_end_of_turn: bool,
    },
    /// CR 310.9. Designate a protector without changing control.
    SetProtector {
        battle: ObjectId,
        player: PlayerId,
    },
    /// CR 123.3. Only an available name sticker on an owned permanent.
    PlaceNameSticker {
        player: PlayerId,
        object: ObjectId,
        id: crate::stickers::NameStickerId,
        after: u32,
    },
    RevealStickerSheets {
        player: PlayerId,
    },
    RevealCompanion {
        player: PlayerId,
        card: CardDefId,
    },
    SetAsideCommanders(Vec<ObjectId>),
    TakeCompanion {
        player: PlayerId,
    },
    /// CR 702.140c, 731.2. A resolving creature spell merges.
    Mutate {
        object: ObjectId,
        spell: ObjectId,
        above: bool,
    },
    /// CR 701.60. Set the designation and give both abilities once.
    Suspect {
        object: ObjectId,
        source: ObjectId,
        controller: PlayerId,
        card: CardDefId,
        cant_block: u16,
    },
    /// CR 608.2h. Keep a group member's controller at departure.
    RecordDamageController {
        object: ObjectId,
        controller: PlayerId,
    },
    /// CR 702.99c. The actual exile object grants one ability.
    Encode {
        card: ObjectId,
        bearer: ObjectId,
        trigger: u16,
    },
    /// CR 614.5, 616.1. A single-use replacement was applied.
    ConsumeDrawReplacement {
        id: u32,
    },
    /// CR 607.2c. Keep the identity of the linked token creator.
    LinkCreatedToken {
        object: ObjectId,
        source: ObjectId,
        ability: AbilityId,
    },
    /// CR 122.6. Public results of one simultaneous batch.
    RecordCounterTotals(Vec<(PlayerId, card_model::CounterHistory, u32)>),
    /// CR 120.10. A creature or planeswalker this player
    /// controlled was dealt excess damage this turn.
    RecordPermanentExcess(PlayerId),
    /// CR 601.2c, 603.2e. A permanent became a target.
    NoteTargeted {
        object: ObjectId,
        by: PlayerId,
    },
    /// CR 702.195. Grant the enduring story designation once.
    GetEnduringStory {
        player: PlayerId,
    },
    /// CR 701.23. Begin an actual search of this player's own library.
    NoteLibrarySearch {
        player: PlayerId,
    },
    /// D-2326. Add a departed token's mana value to its batch's
    /// running total while a delayed payment waits or is on the stack.
    RecordDepartedTokenMana {
        object: ObjectId,
        mana_value: u32,
    },
    /// CR 402.3, 701.20. A continuous rule changes what
    /// the public event stream may identify.
    HandVisibility {
        player: PlayerId,
        cards: Vec<ObjectId>,
        shown: bool,
    },
    /// CR 702.56b. Distinguish a grant from the printed price.
    NoteGrantedReplicate {
        object: ObjectId,
        grant: AbilityId,
        count: u32,
    },
    /// CR 607.1d, 607.2a. The card in exile can be referenced
    /// by this specific token's departure trigger.
    LinkDeathCopy {
        card: ObjectId,
        token: ObjectId,
        ability: AbilityId,
    },
    /// CR 614.10. Advance past a whole main or combat phase.
    SkipPhase,
    /// CR 505.1b. Release additions waiting for the second actual main phase.
    BeginSecondMain,
    /// D-2348. One requirement for the current combat only.
    RequireCombatAttack {
        object: ObjectId,
        player: PlayerId,
    },
    BecomeRenowned {
        object: ObjectId,
    },
    /// CR 608.2c. A player instructed to tap one or more permanents.
    TapByEffect {
        player: PlayerId,
        objects: Vec<ObjectId>,
    },
    Bend {
        player: PlayerId,
        kind: crate::turn::Bend,
    },
    /// CR 608.2h. Record only the types of a departing group member.
    RecordGraveyardTypes {
        object: ObjectId,
        types: Vec<card_model::CardType>,
    },
    /// CR 702.153b. This additional cost belongs to one stack grant.
    NoteGrantedCasualty {
        object: ObjectId,
        grant: AbilityId,
    },
    /// CR 702.175b. Link a paid price to one of the entry triggers.
    NoteGrantedOffspring {
        object: ObjectId,
        grant: AbilityId,
    },
    /// CR 116.2d. Finish the special action after its payment.
    IgnoreSearchBan {
        player: PlayerId,
        source: ObjectId,
        ability: AbilityId,
    },
    /// CR 500.4, 611.2a. A copy with a player-specific deadline.
    BecomeCopyUntilTurn {
        object: ObjectId,
        origin: Option<ObjectId>,
        values: crate::copy::Copiable,
        controller: PlayerId,
    },
    /// CR 724.1a, 614.10a. Control of a player during a combat phase.
    ScheduleCombatControl {
        player: PlayerId,
        controller: PlayerId,
    },
    BeginCombatControl,
    /// D-2614. Entry choices already determined the final values.
    RegisterEntryCopy {
        object: ObjectId,
        prior: Option<alloc::boxed::Box<crate::copy::Copiable>>,
        until_turned_down: bool,
    },
    /// CR 708.11. Apply before the model's other turn-up effects.
    CopyWhileTurningUp {
        object: ObjectId,
        values: crate::copy::Copiable,
    },
    /// CR 601.2h, 602.2b, 707.10. Remove the whole payment
    /// and retain the actual count for the ability and its copies.
    PayAllCounters {
        source: ObjectId,
        kind: card_model::CounterKind,
        ability: ObjectId,
    },
    /// CR 614.10. Skip untap without consuming a one-use effect.
    SkipUntap,
    /// CR 122.6. Actual lore placements, including on entry.
    RecordLorePlacements(Vec<(PlayerId, ObjectId)>),
    /// CR 608.2b,h. Keep a graveyard target's characteristics
    /// for a paired target's legality after a zone change.
    RecordGraveyardTarget {
        spell: ObjectId,
        object: ObjectId,
        chars: Characteristics,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionResult {
    Done,
    /// The new object id after a zone change (or the new ability object).
    Moved(ObjectId),
    /// The drawn card's new id, or `None` if the library was empty.
    Drew(Option<ObjectId>),
    /// What `GameAction::Random` drew.
    Random(u32),
    /// CR 603.7. The new delayed ability's ID in this game.
    Delayed(u32),
}
