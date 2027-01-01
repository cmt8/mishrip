//! The decision boundary (spec §5): the engine SUSPENDS with a [`PendingDecision`] and the
//! driver answers with a [`Response`]. The engine never calls into the UI or AI.
//!
//! Four primitives describe the *shape* of an answer; [`ChoiceKind`] gives the semantic
//! context. Adding a decision = adding a `ChoiceKind` variant (exhaustive matches in UI/AI
//! then point at every site that must handle it).

use crate::ids::{ObjectId, PlayerId};
use crate::mana::ManaType;
use crate::stack::Target;
use alloc::vec::Vec;
use card_model::AbilityId;
use core::fmt;
use serde::{Deserialize, Serialize};

/// What the outside world submits: always an answer to the CURRENT pending decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Response {
    /// Indices into `PendingDecision::options` (a set; order is not significant).
    Pick(Vec<usize>),
    Number(u32),
    /// One amount per option (recipient), in option order.
    Allocate(Vec<u32>),
    /// A permutation of `0..n` (option indices); the meaning of "first" is documented on
    /// the `ChoiceKind` that asks.
    Order(Vec<usize>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingDecision {
    pub player: PlayerId,
    pub kind: ChoiceKind,
    pub prim: Primitive,
    /// Stable order (timestamp/seat order). Every option offered is legal.
    pub options: Vec<OptionDesc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Primitive {
    PickN {
        min: usize,
        max: usize,
    },
    PickNumber {
        min: u32,
        max: u32,
    },
    /// Distribute exactly `total` among `options.len()` recipients within per-recipient bounds.
    Allocate {
        total: u32,
        per_min: Vec<u32>,
        per_max: Vec<u32>,
    },
    /// Order all `options.len()` options.
    Order,
}

/// Semantic context for a decision. Exhaustive by design.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChoiceKind {
    /// CR 103.1: the chosen player picks who takes the first turn.
    ChooseStartingPlayer,
    /// CR 103.5: keep or mulligan.
    Mulligan,
    /// CR 103.5: choose cards to put on the bottom (PickN), then their order (Order:
    /// first listed is put on the bottom first, so the LAST listed ends up bottom-most).
    MulliganBottom,
    Priority,
    ChooseTargets {
        slot: u8,
    },
    ChooseModes,
    ChooseX,
    /// CR 601.2g–h: activate a mana ability while paying a cost (PickN), or choose which
    /// floating mana pays the generic part (Allocate over `OptionDesc::Mana`).
    PayMana,
    /// CR 508.1: one decision per potential attacker (pick 0 or 1 defender).
    DeclareAttackers,
    /// CR 509.1: one decision per potential blocker (pick 0 or 1 attacker).
    DeclareBlockers,
    /// CR 509.1d. Approve the cost of blocks proposed by another player.
    AcceptBlockCost {
        generic: u32,
    },
    /// CR 510.1c: divide a blocked creature's damage among its blockers.
    AssignCombatDamage,
    /// CR 603.3b: order your triggered abilities (Order; first listed goes on the stack
    /// first, so it resolves last).
    OrderTriggers,
    /// CR 704.5j: choose the legendary permanent to keep.
    LegendRule,
    ChooseReplacement,
    CommanderToCommandZone,
    SearchLibrary,
    /// CR 514.1 cleanup discard, and discard effects (CR 701.9).
    Discard,
    Sacrifice,
    MayAbility,
    /// CR 702.95a. A nontargeted choice on resolution.
    PairCreature {
        source: ObjectId,
    },
    /// D-472. Put this card into hand or leave it and repeat.
    KeepExiled,
    /// CR 608.2d. Choose one nonland to exclude from a casting offer.
    ExcludeFromCast,
    PayUnlessCost,
    /// Order cards going on top of a library (CR 401.4; Order: the FIRST listed ends up on
    /// top).
    ScryOrder,
    ChooseColor,
    ChoosePlayer,
    /// Choose cards for an effect that puts them somewhere: from your hand or graveyard,
    /// among permanents, or among cards you are looking at (PickN over `OptionDesc::Card`).
    ChooseCards,
    /// CR 701.22a: choose which of the cards you are looking at go to the bottom of your
    /// library (PickN; the rest stay on top).
    ScryBottom,
    /// CR 701.25a: choose which of the cards you are looking at go to your graveyard
    /// (PickN; the rest stay on top).
    SurveilGraveyard,
    /// Order cards going to the bottom of a library (CR 401.4; Order: the LAST listed ends
    /// up bottom-most, as for `MulliganBottom`).
    OrderBottom,
    /// CR 303.4f: choose what an Aura that is being put onto the battlefield enchants; also
    /// (D-114, CR 301.5c, 303.4d) which of several objects an effect attaches an Aura or
    /// Equipment to (options: `Card` for each).
    AuraHost,
    /// CR 508.4, 508.7. Choose an opponent, a planeswalker they control,
    /// or a battle they protect for an entering or reselected attacker.
    ChooseDefender {
        attacker: ObjectId,
    },
    /// CR 614.12a: "as this enters, you may [pay 2 life / reveal a card]. If you don't, it
    /// enters tapped" — `ability` of `object` (the card that is entering). Options:
    /// `Accept` (pay) or the `Card`s that may be revealed, then `Decline`. `tapped`: it
    /// enters tapped anyway (another effect, or the instruction that puts it there).
    AsEnters {
        object: ObjectId,
        ability: AbilityId,
        tapped: bool,
    },
    /// CR 601.2h: choose the cards to exile from your hand for a cost (PickN over `Card`).
    ExileFromHand,
    /// CR 601.2h: choose the permanents to return to their owner's hand for a cost.
    ReturnToHand,
    /// "Untap up to N lands": choose the permanents to untap (PickN over
    /// `OptionDesc::Card`, tapped permanents only).
    Untap,
    /// CR 701.34a: proliferate — choose any number of the permanents that have a counter
    /// (PickN over `OptionDesc::Card`).
    Proliferate,
    /// "Draw up to N cards": how many (PickNumber).
    DrawUpTo,
    /// TwoPlayers uses PickN 2 over distinct players. Otherwise
    /// choose a creature type (PickN 1 over `OptionDesc::CreatureType`: every creature type
    /// of CR 205.3m — those among the chooser's own cards first, most common first, then the
    /// rest alphabetically) or a color (over `OptionDesc::Color`, CR 105.4) — for permanent
    /// `object` as it enters ("as this enters, choose …", CR 614.12a: `ability` is the
    /// choosing ability), or for the resolving spell or ability `object` (CR 608.2c).
    Choose {
        what: card_model::ChoiceOf,
        object: ObjectId,
        ability: Option<AbilityId>,
    },
    /// CR 115.7: a new target for target `slot` (counted over all the modes) of the spell
    /// or ability `object` (`Target` options). Under "choose new targets" (115.7d) its
    /// current target is offered first, to keep it.
    NewTarget {
        object: ObjectId,
        slot: u32,
    },
    /// CR 601.2h: the permanents to tap for a cost ("tap two untapped artifacts you
    /// control"; crew, one creature at a time, `Decline` once enough power is tapped).
    TapForCost,
    /// CR 702.21a: pay the cost (`OptionDesc::PayCost` states it) or the spell or ability
    /// `at_stake` is countered (ward: "counter that spell or ability unless that player
    /// pays [cost]").
    PayToSave {
        at_stake: ObjectId,
    },
    /// CR 608.2g (D-103): a card to cast [or a land to play] now, as the resolving spell or
    /// ability `object` allows (PickN over `OptionDesc::Card`; min 0 when it says "may") —
    /// `free`: without paying its mana cost.
    PlayNow {
        object: ObjectId,
        free: bool,
    },
    /// CR 601.2h, 106.6 (D-110): which of the floating mana of type `mana` pays `total` of
    /// it (Allocate over `OptionDesc::PoolMana`, each at most what there is of it): some of
    /// it carries a rider that would apply here, or a restriction different from another's.
    SpendMana {
        mana: crate::mana::ManaType,
    },
    /// CR 608.2d (D-113): which one of the instructions the resolving spell or ability
    /// `object` offers happens (PickN of one over `OptionDesc::Instruction`) — "you choose:
    /// …, or …", a choice made as it resolves.
    ChooseOne {
        object: ObjectId,
    },
    /// CR 701.9b (D-117): choose which of `player`'s cards `player` discards — another
    /// player's choice, from the hand that player revealed or the decider looked at (PickN
    /// over `OptionDesc::Card`; the hand, those that may not be chosen too, is in
    /// `PlayerView::revealed`).
    DiscardFor {
        player: PlayerId,
    },
    /// D-117, D-169: choose cards of `owner`'s zone (including graveyard) for an effect that puts
    /// them somewhere — "you choose a nonland card from it and exile that card", "search
    /// target player's library" (CR 701.23a: the whole library is in
    /// `PlayerView::revealed`). PickN over `OptionDesc::Card`.
    ChooseFrom {
        owner: PlayerId,
        zone: crate::zones::Zone,
    },
    /// D-117: "discard `n` cards unless you discard a [quality] card" — the card of that
    /// quality to discard instead (PickN of one over `OptionDesc::Card`), or `Decline` to
    /// discard `n` cards (a `Discard` follows).
    DiscardInstead {
        n: u32,
    },
    /// CR 601.2b (D-124). Pick the nonhybrid equivalent for one pair of
    /// colors. Every listed split leaves the full cost payable.
    ChooseHybrid,
    /// CR 615.7, 616.1: simultaneous damage to `target`. With no shield selected,
    /// pick one shield or a replacement for a source's damage. With a shield,
    /// allocate the damage it prevents among the sources.
    PreventDamage {
        target: crate::events::DamageTarget,
        shield: Option<u32>,
    },
    /// CR 601.2h, 614.13a. Exile the indicated graveyard cards to pay a cost.
    ExileFromGraveyard,
    /// CR 601.2h: exile permanents you control to pay a cost.
    ExilePermanents,
    /// CR 701.47a: choose the Army to amass after any token creation.
    /// Pick one battlefield object from the Card options.
    Amass {
        subtype: card_model::CreatureType,
        count: u32,
    },
    /// CR 702.30a: pay this cost for the echo trigger from `source`, or
    /// decline and sacrifice the permanent if you still control it.
    PayEcho {
        source: ObjectId,
    },
    /// CR 601.2b: choose how many symbols of one color to pay with life.
    ChoosePhyrexian,
    /// CR 601.2b: exactly one mandatory additional payment.
    ChooseAdditionalCost,
    /// CR 608.2d, 701.26a–b. Accept the possible action for this
    /// permanent as it is now, or decline and leave it as it is.
    TapOrUntap {
        object: ObjectId,
        untap: bool,
    },
    /// CR 608.2d. Allocate between the available kinds and, if
    /// permitted, the amount left unused.
    RemoveCounters,
    /// CR 701.44d: choose one of your remaining permanents to explore next.
    ExploreOrder,
    /// CR 701.44a: pick the revealed nonland to put it into your
    /// graveyard, or pick nothing to leave it on top.
    ExploreGraveyard,
    /// CR 702.66a. Pick cards in your graveyard to pay generic mana.
    Delve,
    /// CR 118.8, 601.2b. Pay this additional cost or decline.
    PayOptionalCost(card_model::OptionalCostKind),
    /// CR 601.2d. Each chosen target gets at least one.
    /// CR 608.2d. In a nontargeted division, zero omits that permanent.
    Divide {
        kind: card_model::DivisionKind,
    },
    /// CR 705.2. The draw happens only after this choice.
    CallCoin,
    /// CR 608.2d, 701.27. Choose a non-targeted group to transform. The bounds come from PickN.
    TransformChoice,
    /// CR 702.116a. Choose the opponents for whom to make copies.
    Myriad,
    /// CR 701.36. Choose which creature token to copy.
    Populate,
    /// CR 508.1g. This attacker's optional cost.
    Exert {
        attacker: ObjectId,
        ability: card_model::AbilityId,
    },
    /// CR 702.123a. Accept puts counters on this permanent.
    Fabricate {
        source: ObjectId,
        count: u32,
    },
    /// CR 122.5. Allocate among available kinds or recipients.
    MoveCounters,
    /// CR 701.23. Choose one or more zones before seeing any library cards.
    SearchZones,
    /// CR 103.6a. Put a card on the battlefield or finish.
    OpeningHand,
    /// CR 103.6a. Exile one remaining card after the move.
    OpeningExile,
    /// CR 702.174a. Promise the gift to an opponent, or decline.
    Gift(card_model::Gift),
    /// D-338. Private order for processing selected cards, first to last.
    OrderDrawn,
    /// Put the indicated card back on top or pay its life price to keep it.
    PayForDrawn,
    /// D-691. Pay life to bottom the privately viewed cards or keep them.
    PayToLookAgain,
    /// CR 702.75a. Select one of the cards looked at in your library.
    Hideaway,
    /// CR 608.2d. Allocate the mana being added among legal types.
    ManaCombination,
    /// CR 601.2h. Pay the return before the chosen sacrifice?
    ReturnSourceFirst,
    /// CR 601.2h. Choose the next part of an activation cost.
    ManaDiscardFirst {
        before_tap: bool,
    },
    /// Private choice of which card to put in each location.
    DivideThree(card_model::ThreeDestinations),
    /// CR 702.26. A subset of the permanents that gained counters.
    PhaseOut,
    /// Select one legal target slot to change (CR 115.7b).
    Redirect {
        object: ObjectId,
    },
    /// CR 401.4. Group entering one library at the same depth.
    OrderAtDepth,
    /// CR 118.12. Choose a permanent or a hand card, or decline to lose life.
    PayOrLose {
        life: u32,
        remaining: u32,
    },
    /// CR 701.50c. Choose the next permanent to connive.
    ConniveOrder,
    /// CR 700.3d. Pick any subset, including none or all.
    SeparatePiles,
    /// D-621. Choose a fixed number of the cards another player found.
    ChooseFound {
        to_hand: bool,
    },
    /// CR 700.3. Choose the pile for your hand.
    TakePile,
    /// CR 713.8a–b, 731.3a–b. Order melded or merged components.
    OrderMeld {
        object: ObjectId,
        zone: crate::zones::Zone,
    },
    /// CR 404.3. Order the remaining cards, bottom first.
    OrderGraveyard,
    /// CR 701.3. Only the host was targeted.
    ChooseAttachments {
        host: ObjectId,
    },
    /// D-951. Choose an equipped creature, then one Equipment on it.
    UnattachEquipment {
        host: Option<ObjectId>,
    },
    /// CR 613.7m. Earlier timestamp first.
    OrderAttachments,
    /// CR 701.54a. Not a target.
    ChooseRingBearer,
    /// CR 707.10c. Put a retargetable extra copy on the stack
    /// next, or put one with fixed targets there first.
    AdditionalCopyFirst,
    /// CR 707.10. Declining ends a chain of optional spell copies.
    MayCopySpell {
        is_copy: bool,
    },
    /// CR 101.4. This permanent survives the upcoming sacrifice.
    KeepPermanent {
        controller: PlayerId,
        kind: card_model::CardType,
    },
    /// CR 702.47b. Private until all splices are announced.
    Splice,
    /// CR 201.4. Pick one name from the public catalog.
    ChooseCardName,
    /// CR 608.2d. Choose which of the offered permanents to keep.
    ChooseSurvivors,
    /// CR 101.4. Choose which of your permanents go on top.
    /// Those not chosen go on the bottom of the same library.
    ChooseLibraryTops,
    /// CR 608.2d, 614.12a. Select a permanent or card to copy.
    ChooseCopyModel,
    /// CR 701.20e. Only the chooser sees the available moves.
    ChooseTopDestination,
    /// D-708. Offered only for types represented in the reveal.
    TakeRevealedType(card_model::CardType),
    /// CR 724.2. The library owner is searching under another player's control.
    ControlledSearch {
        owner: PlayerId,
    },
    /// CR 616.1. The found card is still private.
    GrantSearch {
        owner: PlayerId,
        card: ObjectId,
    },
    /// D-750. Private, regardless of whether the card has miracle.
    RevealFirstDraw,
    /// CR 609.7a. The resolving spell does not target the source.
    ChooseDamageSource,
    /// CR 701.14a. Pair this creature with one other creature.
    ChooseFighter {
        other: ObjectId,
    },
    /// CR 608.2d. Announce the number on resolution.
    ChooseSweepNumber(card_model::NumberedSweep),
    /// CR 101.4. Revealed only after every player chooses.
    SecretNumber,
    /// CR 701.20a. Reveal a card as a spell's additional cost.
    RevealCost,
    /// D-1141. The source is already tapped. Choose cards in hand.
    RevealForMana,
    /// CR 400.6. Simultaneous events send this object to different zones.
    ChooseDestination {
        object: ObjectId,
    },
    /// CR 122.1. One kind listed by the instruction or present on the object.
    ChooseCounter,
    /// D-997. Choose a direction after selecting the kind.
    AdjustCounter,
    /// CR 701.63a. Put counters on this permanent or create a Spirit.
    Endure {
        object: ObjectId,
        count: u32,
    },
    /// CR 510.1e, 702.19b. Commit part of a later attacker's damage
    /// toward lethal on a blocker shared with an earlier trampler.
    AssignSharedDamage {
        attacker: ObjectId,
        blocker: ObjectId,
    },
    /// CR 609.4. The attacker remains blocked for all other purposes.
    AssignAsUnblocked {
        attacker: ObjectId,
        has_destination: bool,
    },
    /// D-1031. A negative remainder needs more negative power
    /// before this player can complete the selection.
    KeepByPower {
        remaining: i64,
    },
    /// CR 118.12. Select every permanent to pay this much life for.
    PayLifeToKeep {
        life: u32,
    },
    /// CR 310.9. A battle already on the battlefield is public.
    /// An entry may still be coming from a hidden zone.
    ChooseProtector {
        battle: Option<ObjectId>,
    },
    /// CR 701.3. Choose one legal Equipment as the instruction resolves.
    ChooseEquipment {
        optional: bool,
    },
    /// CR 101.4. Prior choices are public, and remain eligible.
    ChooseToDestroy,
    /// CR 608.2d. Untargeted placement. The minimum is one
    /// for blight and zero for an optional placement.
    ChooseForCounters {
        kind: card_model::CounterKind,
        count: u32,
    },
    /// CR 701.20. Reveal one card, privately choosing its origin first.
    RevealHandOrTop,
    /// CR 701.3. Optionally attach the incoming Equipment.
    ChooseEquipmentHost,
    /// D-1093. A choice to pay the complete discard cost.
    DiscardOrLose {
        cards: u32,
        life: u32,
    },
    /// CR 502.3. Choose another permanent for this untap step.
    ChooseUntap,
    /// CR 701.38d. Only additional, explicitly optional votes may be declined.
    Vote {
        optional: bool,
    },
    /// Choose a permanent owned by a money voter, regardless of controller.
    ChooseVotedOwner {
        voter: PlayerId,
    },
    /// CR 103.2b. A player may keep their registered card unrevealed.
    ChooseCompanion,
    /// CR 706.6. The roller chooses a die tied for lowest.
    IgnoreLowest,
    /// CR 706.4. Choose which die supplies the first result.
    ChooseDie,
    /// CR 701.9c. The card is visible to its owner.
    DiscardOnTop,
    /// CR 700.3a–d. Choose one pile. Every other permanent forms the other.
    SeparatePermanents {
        player: PlayerId,
    },
    /// CR 701.21. The chosen pile is sacrificed together.
    SacrificePile,
    /// CR 707.10d. Order the intended recipients, bottom copy first.
    OrderCopies,
    /// D-1377. Pick up to one new creature host for this object.
    ChooseAttachmentHost {
        object: ObjectId,
    },
    /// D-1294. Choose different beneficiaries on resolution.
    ChooseCounterPlacer,
    ChooseCardDrawer,
    ChooseTokenCreator,
    /// D-1381. One mandatory selection across hand and battlefield.
    ExileHandOrPermanent,
    /// CR 119.7. Choose during payment, without targeting.
    OpponentGainsLife {
        amount: u32,
    },
    /// CR 702.99. Choose up to one creature without targeting.
    Encode,
    /// CR 702.167. The offered cards and permanents can be mixed.
    CraftMaterials,
    /// CR 608.2g. Earlier payments are public.
    JoinForces {
        paid: u32,
    },
    /// D-1415. Each player chooses from the same public pool.
    ChooseToExile,
    /// D-1416. The public card offered is the current attached creature.
    CopyEquippedInstead,
    /// CR 702.140c. Placement of a resolving mutating creature spell.
    Mutate {
        object: ObjectId,
        spell: ObjectId,
    },
    /// D-1326. Exile another library card or check the shared total.
    ExileAgain {
        total: u32,
        limit: u16,
    },
    /// CR 615.5. Choose an opponent without targeting.
    GiveControl {
        object: ObjectId,
    },
    /// D-1331. Take nonlands from the player on the chosen side.
    TakeFromNeighbor,
    /// CR 608.2d. A Dragon may be chosen again for a later color.
    DragonForColor {
        color: card_model::Color,
    },
    /// CR 614.16. Choose one template for all tokens or decline.
    ChooseTokensInstead,
    /// CR 405.3, 707.10. A group of copies, bottom first.
    OrderStackCopies,
    /// CR 614.16. The public card offered is the enchanted permanent.
    CopyEnchantedInstead,
    /// CR 701.4a. Reveal a card or choose a permanent.
    Behold(card_model::CreatureType),
    /// CR 608.2d. A public choice that doesn't target.
    ChooseExcludedCreature,
    /// CR 701.27i. Not a triggered ability or a targeting choice.
    AsTransformsOpponent {
        source: ObjectId,
    },
    /// CR 608.2d, 612.2. Any existing creature type is legal.
    ReplaceCreatureType {
        object: ObjectId,
        to: card_model::CreatureType,
    },
    /// CR 701.25b. Decide before looking.
    SurveilExtra {
        additional: u32,
    },
    /// CR 705.2. Both faces are available for this original
    /// coin. Summarize the other results before choosing.
    KeepCoin {
        called_heads: Option<bool>,
        won_or_heads: u32,
        lost_or_tails: u32,
        remaining: u32,
    },
    /// D-1642. Only the separator sees the whole group.
    MakeFaceUpPile,
    /// One of the two piles is known only by size.
    ChoosePileForHand {
        recipient: PlayerId,
    },
    /// CR 508.1a. A different player chooses which creatures attack.
    ChooseAttacker {
        creature: ObjectId,
    },
    /// CR 508.1b. The active player chooses a destination for a selected attacker.
    AttackDestination {
        attacker: ObjectId,
    },
    /// CR 608.2d. The token has already entered the battlefield.
    ChooseLore {
        object: ObjectId,
    },
    /// CR 107.14. Number of energy counters to spend on resolution.
    SpendEnergy,
    /// D-1783, D-2139. Untargeted choice of a recipient on resolution.
    ChooseDamageRecipient {
        amount: u32,
    },
    /// CR 118.9, 608.2g. Choose a spell face or leave the card in exile.
    CastForDiscard,
    /// CR 700.3. Your opponent will choose one pile.
    SeparateCreatures,
    ChooseOpposingPile {
        player: PlayerId,
    },
    /// D-2121. A mandatory selection from a shared public pool.
    ChooseOneToDestroy,
    /// D-1847. Untargeted payment with a card in public exile.
    ProcessLinkedCreature,
    /// CR 101.4a. Earlier players' choices hide the hand card.
    OfferLand,
    /// D-1857. One creature for the entire first token event.
    CopyOtherCreatureInstead,
    /// D-1880. One destination for the entire chosen group.
    ChooseGroupDestination,
    /// CR 701.23a. One private choice from all three zones of this player.
    SearchNamedCards {
        owner: PlayerId,
    },
    /// D-2314. One generic mana payment for a chosen stack subset.
    PayForStack {
        generic: u32,
    },
    /// D-2327. Choose which mixed groups keep tails. All other mixed groups keep heads.
    ChooseTails,
    /// D-2328. Accept another flip or decline to keep the rewards earned.
    ContinueFlipping {
        wins: u32,
        rewards: u32,
    },
    /// D-2329. Choose the size of a batch before making any calls.
    ChooseCoinCount,
    /// D-2330. One public nomination from this opponent's permanents.
    NominateForDestruction {
        opponent: PlayerId,
    },
    /// CR 608.2d. Choose the friends. Every other player is a foe.
    ChooseFriends,
    /// CR 701.26. Protect this untapped creature from the tap instruction.
    KeepUntapped,
    /// CR 400.3. One creature this player controls, returned to its owner.
    ReturnControlledCreature,
    /// CR 123.5c. Which departing component retains all stickers?
    ChooseStickerComponent {
        object: ObjectId,
    },
    /// CR 123.3. Pick one available slot or decline.
    ChooseNameSticker {
        object: ObjectId,
    },
    /// CR 123.6b. Select the resulting name in word-boundary order.
    ChooseStickerPosition {
        object: ObjectId,
        id: crate::stickers::NameStickerId,
    },
    /// CR 701.71a. Choose one Jace planeswalker token.
    EmpowerJace {
        count: u32,
    },
    /// CR 119.4. Pay zero to pass this round. Paid is the player's
    /// accumulated price before the current offer.
    PayLifeForTokens {
        paid: u32,
    },
    /// CR 601.2h. Separate costs, one occurrence per group.
    OrderSacrificeCosts,
    /// CR 701.30c. Accept to put this publicly revealed card on the bottom.
    ClashBottom {
        /// The other participant's choice, when already announced.
        earlier_bottom: Option<bool>,
    },
    /// CR 701.59a. Once the threshold is met, extra cards are optional.
    CollectEvidence {
        remaining: u32,
    },
    /// CR 705.2. The winner may request a new flip for this much life.
    DoubleStakes {
        next: u32,
    },
    /// CR 701.38. Reveal every ballot together after the final voter.
    SecretVote {
        optional: bool,
    },
    /// CR 700.6. Remaining mana value to exile in historic cards.
    ExileHistoric {
        remaining: u32,
    },
    /// CR 701.3. Only the player is targeted.
    ChoosePlayerAuras {
        player: PlayerId,
    },
    /// D-2713. Pick which found land enters under this player's control.
    GiveLand {
        player: PlayerId,
    },
    /// CR 608.2f. Pick the next already announced target to process.
    NextDamageTarget,
    /// CR 101.4a. Pick one card in hand or one sacrificable permanent.
    DiscardOrSacrifice,
}

/// CR 701.38b. Public results only, independent of the active prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ballot {
    Word(VoteWord),
    Permanent(ObjectId),
    Player(PlayerId),
}
impl Ballot {
    pub fn label(
        self,
        name: impl FnOnce(ObjectId) -> alloc::string::String,
    ) -> alloc::string::String {
        match self {
            Self::Word(word) => word.label().into(),
            Self::Permanent(id) => name(id),
            Self::Player(p) => alloc::format!("P{}", p.0),
        }
    }
}

/// The words players can vote for. These have no meaning outside this vote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoteWord {
    Time,
    Money,
    Knowledge,
    Evidence,
    Bribery,
    Strength,
    Numbers,
    Profit,
    Security,
    Sprout,
    Harvest,
    Death,
    Taxes,
    Wild,
    Free,
    Planeswalk,
    Chaos,
    Denial,
    Duplication,
}

impl VoteWord {
    pub fn label(self) -> &'static str {
        match self {
            Self::Time => "Time",
            Self::Money => "Money",
            Self::Knowledge => "Knowledge",
            Self::Evidence => "Evidence",
            Self::Bribery => "Bribery",
            Self::Strength => "Strength",
            Self::Numbers => "Numbers",
            Self::Profit => "Profit",
            Self::Security => "Security",
            Self::Sprout => "Sprout",
            Self::Harvest => "Harvest",
            Self::Death => "Death",
            Self::Taxes => "Taxes",
            Self::Wild => "Wild",
            Self::Free => "Free",
            Self::Planeswalk => "Planeswalk",
            Self::Chaos => "Chaos",
            Self::Denial => "Denial",
            Self::Duplication => "Duplication",
        }
    }
}

impl ChoiceKind {
    pub(crate) fn controlled_search(self) -> Option<PlayerId> {
        match self {
            Self::ControlledSearch { owner } | Self::GrantSearch { owner, .. } => Some(owner),
            _ => None,
        }
    }
}

/// D-517. The price is separate from permission to
/// cast this card from its current zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PriceRoute {
    Zone {
        source: ObjectId,
        ability: card_model::AbilityId,
    },
    Normal,
    Retrace,
    Graveyard {
        source: ObjectId,
        ability: card_model::AbilityId,
        kind: card_model::CardType,
    },
    RemoveCounters {
        permission: card_model::AbilityId,
    },
    JumpStart,
    LifeAndDiscard {
        permission: card_model::AbilityId,
    },
}

/// A structured description of one option. Frames read the chosen option back from the
/// stored `PendingDecision`, so options are the single source of truth for what an index means.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OptionDesc {
    Pass,
    PlayLand {
        card: ObjectId,
    },
    CastSpell {
        card: ObjectId,
    },
    /// Activate non-mana activated ability `ability` of `source` (CR 602).
    ActivateAbility {
        source: ObjectId,
        ability: AbilityId,
    },
    /// Activate a `{T}` mana ability of `source` for one `mana` (CR 605; includes the
    /// intrinsic abilities of basic land types, CR 305.6).
    TapForMana {
        source: ObjectId,
        mana: ManaType,
        /// Which of the source's mana abilities, when it isn't one of the plain ones
        /// ("{T}: Add one mana", which are all one way to tap it): an ability that makes
        /// more, sacrifices the source, or makes mana with a restriction.
        ability: Option<AbilityId>,
    },
    /// A mode of a modal spell or ability (CR 700.2), by printed index.
    Mode {
        index: u8,
    },
    /// A legal target (CR 601.2c).
    Target {
        target: Target,
    },
    /// A mana type: a recipient of an `Allocate` of generic payment (CR 601.2h).
    Mana {
        mana: ManaType,
    },
    /// A replacement effect: ability `ability` of `source` (CR 616.1); `nth` tells apart
    /// the times `source` has that ability.
    Replacement {
        source: ObjectId,
        ability: AbilityId,
        nth: u8,
    },
    /// A prevention shield (CR 615.7, 616.1).
    Shield {
        id: u32,
    },
    /// A replacement or prevention effect a lasting effect carries (CR 611.2, 616.1):
    /// ability `index` of `GameState::lasting` entry `id`.
    Lasting {
        id: u32,
        index: u8,
    },
    /// "Yes" for an optional choice (e.g. CR 903.9a/b: put the commander into the command
    /// zone).
    Accept,
    /// "No" for an optional choice (decline an optional replacement effect).
    Decline,
    /// A triggered ability waiting to go on the stack (CR 603.3b).
    Trigger {
        source: ObjectId,
        ability: AbilityId,
        /// CR 603.3b. Public stack identity of the first-pass ability.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        observed: Option<ObjectId>,
        /// CR 508.3. Public attackers in this particular group.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        attackers: Vec<ObjectId>,
    },
    Player {
        player: PlayerId,
    },
    Keep,
    Mulligan,
    /// A card (hand discard, mulligan bottom, ordering).
    Card {
        card: ObjectId,
    },
    Attack {
        attacker: ObjectId,
        defender: PlayerId,
    },
    Block {
        blocker: ObjectId,
        attacker: ObjectId,
    },
    /// A recipient of divided damage.
    DamageRecipient {
        object: ObjectId,
    },
    /// D-956. Use the one shared play for a land. An independent
    /// permission can still provide an ordinary PlayLand option.
    ExileChoiceLand {
        card: ObjectId,
        face: u8,
        ability: AbilityId,
    },
    /// Play face `face` (not the front) of a card as a land (CR 712.9: a modal
    /// double-faced card's land face). `PlayLand` plays the front face.
    PlayLandFace {
        card: ObjectId,
        face: u8,
    },
    /// Cast face `face` (not the front) of a card (CR 712.8b). `CastSpell` casts the front
    /// face.
    CastFace {
        card: ObjectId,
        face: u8,
    },
    /// Cast `card` with its alternative cost `ability` (CR 118.9, 601.2b): "without paying
    /// its mana cost", flashback, evoke, overload. Offered right after `CastSpell` for the
    /// same card, in printed order.
    CastWith {
        card: ObjectId,
        /// The face being cast (0: the front, as for `CastSpell`; else as for `CastFace`).
        face: u8,
        ability: AbilityId,
    },
    /// A creature type to choose (CR 205.3m).
    CreatureType {
        name: card_model::CreatureType,
    },
    /// A color to choose (CR 105.4).
    Color {
        color: card_model::Color,
    },
    /// Attack a planeswalker (CR 506.3, 508.1b); its controller is the defending player.
    /// Offered after `Attack` on that player, the player's planeswalkers in timestamp order.
    AttackPlaneswalker {
        attacker: ObjectId,
        planeswalker: ObjectId,
    },
    /// CR 702.51a, 702.126a: tap this untapped creature or artifact to pay one mana of the
    /// spell's total cost — a mana of `mana`'s color, or (`None`) one generic mana.
    TapToPay {
        source: ObjectId,
        mana: Option<crate::mana::ManaType>,
    },
    /// Choose this cost on announcement (CR 601.2b) or pay it during resolution (CR 118.12).
    PayCost {
        cost: alloc::boxed::Box<card_model::Cost>,
    },
    /// The replacement or prevention effect the `kind` counters on `object` create (CR
    /// 122.1c shield, 122.1h finality; 616.1).
    CounterRule {
        object: ObjectId,
        kind: card_model::CounterKind,
    },
    /// The prevention effect of the protection of `target` (a permanent or player, CR
    /// 702.16e; 616.1).
    Protection {
        target: crate::stack::Target,
    },
    /// Floating mana of one type (CR 106.4), a recipient of a `SpendMana` allocation:
    /// plain mana (`ability: None`), or mana made by `ability`, which says what it carries
    /// (CR 106.6) — `restricted`: it can only be spent in certain ways; `source`: the
    /// source of its delayed triggered ability ("when that mana is spent …", D-110).
    PoolMana {
        #[serde(default, skip_serializing_if = "crate::mana::ManaOrigin::is_empty")]
        origin: crate::mana::ManaOrigin,
        mana: crate::mana::ManaType,
        ability: Option<AbilityId>,
        restricted: bool,
        source: Option<ObjectId>,
        /// CR 500.5. Retained through step and phase endings.
        #[serde(default, skip_serializing_if = "core::ops::Not::not")]
        persistent: bool,
    },
    /// One instruction of a `ChooseOne` (D-113): its place among them and what it says, as
    /// the card's text says it.
    Instruction {
        index: u8,
        text: alloc::string::String,
    },
    /// A color split for all occurrences of one hybrid symbol.
    HybridMana {
        choice: crate::mana::HybridChoice,
    },
    /// The damage that would be dealt by one source (CR 615.7). During
    /// replacement ordering, the effect offered on that damage (CR 616.1).
    DamageSource {
        source: ObjectId,
        amount: u32,
        replacement: Option<alloc::boxed::Box<OptionDesc>>,
    },
    /// CR 107.4f: how much colored mana and life the player will pay.
    PhyrexianMana {
        choice: crate::mana::PhyrexianChoice,
    },
    /// CR 726.2. Order a source-free ability by what triggered it. None
    /// means the end step, otherwise this is the creature that dealt damage.
    MonarchTrigger {
        creature: Option<ObjectId>,
    },
    /// One kind that can be removed. None is the unused portion
    /// of an optional quantity ("up to").
    CounterShare {
        from: crate::stack::Target,
        kind: Option<card_model::CounterKind>,
    },
    /// CR 601.2g–h: finish making mana and choose cards for delve.
    FinishWithDelve,
    Heads,
    Tails,
    /// CR 708.4. Cast this nameless 2/2 for {3}.
    CastFaceDown {
        card: ObjectId,
        how: card_model::FaceDown,
    },
    /// CR 116.2b. A special action, offered only to the controller.
    TurnFaceUp {
        object: ObjectId,
        kind: card_model::TurnUpKind,
        cost: card_model::ManaCost,
    },
    /// CR 702.62a. Pay the suspend cost and exile this card from hand.
    Suspend {
        card: ObjectId,
        ability: AbilityId,
    },
    /// CR 116.2m. Pay to unlock a door on a permanent you control.
    UnlockDoor {
        object: ObjectId,
        door: crate::rooms::Door,
        cost: card_model::ManaCost,
    },
    /// CR 702.170a. Exile from hand at sorcery timing and pay.
    Plot {
        card: ObjectId,
        cost: card_model::ManaCost,
    },
    /// CR 116.2h. Pay {2}, then exile the card face down.
    Foretell {
        card: ObjectId,
    },
    /// CR 702.52a. Mill N and return the public card instead of drawing.
    Dredge {
        card: ObjectId,
        n: u32,
    },
    /// CR 602.2a. The hand card stays private until this
    /// activation is chosen. It is revealed and exiled as the cost.
    ExileForMana {
        source: ObjectId,
        mana: ManaType,
        ability: AbilityId,
    },
    /// A share of the named counters to transfer. None leaves
    /// that share on the original permanent.
    CounterMove {
        from: ObjectId,
        to: Option<ObjectId>,
        kind: card_model::CounterKind,
    },
    /// A zone of the player's own to include in this search.
    SearchZone {
        zone: card_model::CardZone,
    },
    /// CR 607.2f. One of two printed words.
    Word(card_model::WordChoice),
    /// CR 205.2. One of the card types allowed by a choice.
    CardType {
        kind: card_model::CardType,
    },
    /// CR 702.120a, 702.172a, 702.183a. A payable combination of modes,
    /// with the aggregate additional mana to announce.
    Spree {
        modes: Vec<u8>,
        price: card_model::ManaCost,
    },
    /// CR 702.81a. The land discard can coexist with an alternative cost.
    CastRetrace {
        card: ObjectId,
        face: u8,
        alt: Option<AbilityId>,
    },
    /// Position among the original actual targets, including repetitions.
    RedirectSlot {
        slot: u32,
        target: Target,
    },
    /// CR 601.2b–c. Exact mana value targets can leave gaps
    /// in the set of legal and payable X announcements.
    AnnounceX {
        value: u32,
    },
    /// D-412. Play this land or cast this spell using exactly
    /// one available graveyard permission.
    GraveyardPlay {
        source: ObjectId,
        ability: AbilityId,
        kind: card_model::CardType,
        card: ObjectId,
        face: u8,
        alt: Option<AbilityId>,
        face_down: Option<card_model::FaceDown>,
    },
    /// CR 118.3, 601.2h. An optional means of paying for {B}.
    PayBlackWithLife {
        symbols: u32,
    },
    /// CR 601.2h. Pay the remaining mana with the pool.
    UseManaPool,
    /// An artifact creature may help pay one generic mana using
    /// either method when a spell has both.
    TapForGeneric {
        source: ObjectId,
        convoke: bool,
    },
    /// CR 609.7a. The position in the private reference list is
    /// sufficient even if a referenced object is in a hidden zone.
    DamageDealer {
        index: usize,
        label: alloc::string::String,
    },
    /// The public name and original identity, including objects
    /// that left before the instruction was reached.
    Conniver {
        creature: ObjectId,
        name: alloc::string::String,
    },
    /// CR 702.180b. Choose the optional tap with the cost.
    Harmonize {
        creature: Option<ObjectId>,
        reduction: u32,
    },
    /// D-471, D-1289. A whole pile of publicly identified objects.
    Pile {
        cards: Vec<ObjectId>,
    },
    /// CR 201.4. Independent of the contents of every hidden zone.
    CardName {
        name: alloc::string::String,
    },
    /// CR 702.6. Announce zero instead of this equip price.
    EquipForZero {
        source: ObjectId,
        ability: card_model::AbilityId,
    },
    /// D-706. Which card and which destination are one decision.
    LibraryCard {
        card: ObjectId,
        to: card_model::CardDest,
        reveal: bool,
    },
    /// CR 700.2d. A complete choice in printed order, including repeated modes.
    ModeGroup {
        modes: Vec<u8>,
    },
    /// D-518. The zone permission is chosen separately from any alternative cost.
    ZoneCast {
        source: ObjectId,
        ability: AbilityId,
        card: ObjectId,
        face: u8,
        alt: Option<AbilityId>,
        face_down: Option<card_model::FaceDown>,
    },
    /// CR 601.2b. Name the specific source used.
    LimitedCast {
        card: ObjectId,
        face: u8,
        source: ObjectId,
        ability: card_model::AbilityId,
        route: PriceRoute,
    },
    /// CR 702.179d. One of the triggers being ordered.
    SpeedTrigger,
    /// CR 118.8. Each accepted offer costs 2 life and reduces only
    /// matching colored mana. Zero declines all offers of this color.
    LifeForColor {
        color: card_model::Color,
        payments: u32,
    },
    /// CR 400.6. One of the conflicting destinations.
    MoveTo {
        zone: crate::zones::Zone,
    },
    /// CR 205.3i. A basic land type, even when no such land is present.
    BasicLand {
        kind: card_model::BasicLandType,
    },
    /// CR 107.1. One public number from a printed range.
    ChosenNumber {
        value: u32,
    },
    /// D-990, D-893. One option per available kind, including printed choices.
    ExistingCounter {
        target: crate::stack::Target,
        kind: card_model::CounterKind,
    },
    AdjustCounter {
        object: ObjectId,
        kind: card_model::CounterKind,
        add: bool,
    },
    /// CR 601.2d. The part of an optional division left unassigned.
    UnusedShare,
    /// CR 205.2a. An additional option for a card type choice.
    NontraditionalType {
        kind: card_model::NontraditionalType,
    },
    /// CR 118.8, 601.3. The spell's own graveyard permission.
    CastRemovingCounters {
        card: ObjectId,
        permission: card_model::AbilityId,
        alt: Option<card_model::AbilityId>,
    },
    /// CR 310.9b. The protector, not necessarily its controller, defends.
    AttackBattle {
        attacker: ObjectId,
        battle: ObjectId,
    },
    /// D-971. The returning permanent enters as both a creature
    /// and a planeswalker. Order this single entry replacement.
    EntryBothCounters {
        object: ObjectId,
    },
    /// D-1040. Order the conditional entry counter with other replacements.
    EntryCounter {
        object: ObjectId,
        kind: card_model::CounterKind,
    },
    /// CR 401.5. This option grants no permission to look at the card.
    RevealLibraryTop,
    /// D-1109. A public entrant, possibly gone by resolution.
    CopyCandidate {
        object: ObjectId,
        name: alloc::string::String,
    },
    Vote {
        word: VoteWord,
    },
    /// CR 103.2b. Visible only to this seat before acceptance.
    RevealCompanion {
        name: alloc::string::String,
    },
    /// CR 116.2g. The available companion is public.
    TakeCompanion {
        name: alloc::string::String,
    },
    /// CR 706.6. Original one-based position and natural face.
    IgnoreDie {
        position: u32,
        face: u32,
    },
    /// The one-based index among retained rolls and final value.
    DieResult {
        position: u8,
        result: u32,
    },
    /// CR 701.67b. Tap specifically for the optional cost,
    /// independent of any convoke or improvise on the spell.
    Waterbend {
        source: ObjectId,
    },
    /// D-1230. Units of a restricted group not used for this cost.
    KeepMana,
    /// CR 601.2b. Expanded cost before increases and reductions.
    MonocoloredHybrid {
        cost: card_model::ManaCost,
    },
    /// CR 702.120a. Announce the action per extra mode.
    Escalate {
        modes: Vec<u8>,
        action: card_model::EscalateAction,
    },
    /// CR 702.133a. Discard an additional card and exile on leaving the stack.
    CastJumpStart {
        card: ObjectId,
        face: u8,
        alt: Option<AbilityId>,
    },
    /// CR 727.2. The player affected can differ from the current holder.
    InitiativeTrigger {
        player: PlayerId,
        transfer: bool,
    },
    /// CR 702.140c. Always place at an outer end.
    Mutate {
        above: bool,
    },
    /// The neighbor from whom the chooser gains control.
    Direction {
        right: bool,
        from: PlayerId,
    },
    /// No object identities or deck positions.
    FaceDownPile {
        count: usize,
    },
    /// CR 602.2b, 702.6. Use this ability's second printed price.
    EquipAlternative {
        source: ObjectId,
        ability: card_model::AbilityId,
    },
    /// D-1747. Pick both keywords in one public choice.
    KeywordPair(card_model::KeywordPair),
    /// CR 701.20c, 702.94a. Select any subset of multiple independent
    /// miracle abilities. Only the drawing player sees this choice.
    RevealMiracle {
        card: ObjectId,
        instance: usize,
        price: Option<card_model::ManaCost>,
    },
    /// CR 602.2b. Activate at the second printed mana price.
    TapAlternative {
        source: ObjectId,
        ability: card_model::AbilityId,
    },
    /// CR 107.14, 602.2b. Choose the activation's printed energy price.
    EnergyAlternative {
        source: ObjectId,
        ability: card_model::AbilityId,
    },
    /// CR 702.37e. Turn a permanent face up by sacrificing permanents.
    MorphSacrifice {
        object: ObjectId,
        cost: alloc::boxed::Box<card_model::Cost>,
    },
    /// CR 123.3a. Two slots may carry the same words.
    NameSticker {
        id: crate::stickers::NameStickerId,
        word: alloc::string::String,
    },
    /// CR 716.3d, 616.1. Use the Adventure's own exile permission.
    ResolveAdventure {
        spell: ObjectId,
    },
    /// CR 721.3d, 616.1. Apply the Omen's own shuffle.
    ResolveOmen {
        spell: ObjectId,
    },
    /// CR 116.2d. A public source with its own generic price.
    IgnoreSearchBan {
        source: ObjectId,
        ability: AbilityId,
        cost: u32,
    },
    /// CR 118.8, 601.2b. The spell's own graveyard permission
    /// charges life and one discard independently of the mana cost.
    CastWithLifeAndDiscard {
        card: ObjectId,
        permission: card_model::AbilityId,
        alt: Option<card_model::AbilityId>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum IllegalResponse {
    NoPendingDecision,
    WrongShape,
    WrongCount { got: usize },
    IndexOutOfRange { index: usize },
    DuplicateIndex { index: usize },
    NumberOutOfRange { got: u32 },
    AllocationOutOfBounds { recipient: usize },
    AllocationTotal { got: u64, expected: u32 },
    NotAPermutation,
}

impl fmt::Display for IllegalResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl core::error::Error for IllegalResponse {}

fn check_indices(idx: &[usize], n: usize) -> Result<(), IllegalResponse> {
    for (i, &a) in idx.iter().enumerate() {
        if a >= n {
            return Err(IllegalResponse::IndexOutOfRange { index: a });
        }
        if idx[..i].contains(&a) {
            return Err(IllegalResponse::DuplicateIndex { index: a });
        }
    }
    Ok(())
}

impl PendingDecision {
    /// Shape validation. In M0 every shape-valid response is also semantically legal
    /// because only legal options are offered (CLAUDE.md "decision invariants").
    pub fn validate(&self, r: &Response) -> Result<(), IllegalResponse> {
        let n = self.options.len();
        match (&self.prim, r) {
            (Primitive::PickN { min, max }, Response::Pick(idx)) => {
                if idx.len() < *min || idx.len() > *max {
                    return Err(IllegalResponse::WrongCount { got: idx.len() });
                }
                check_indices(idx, n)
            }
            (Primitive::PickNumber { min, max }, Response::Number(x)) => {
                if x < min || x > max {
                    Err(IllegalResponse::NumberOutOfRange { got: *x })
                } else {
                    Ok(())
                }
            }
            (
                Primitive::Allocate {
                    total,
                    per_min,
                    per_max,
                },
                Response::Allocate(v),
            ) => {
                if v.len() != n {
                    return Err(IllegalResponse::WrongCount { got: v.len() });
                }
                for (i, a) in v.iter().enumerate() {
                    if *a < per_min[i] || *a > per_max[i] {
                        return Err(IllegalResponse::AllocationOutOfBounds { recipient: i });
                    }
                }
                let sum: u64 = v.iter().map(|a| u64::from(*a)).sum();
                if sum != u64::from(*total) {
                    return Err(IllegalResponse::AllocationTotal {
                        got: sum,
                        expected: *total,
                    });
                }
                Ok(())
            }
            (Primitive::Order, Response::Order(v)) => {
                if v.len() != n {
                    return Err(IllegalResponse::NotAPermutation);
                }
                check_indices(v, n).map_err(|_| IllegalResponse::NotAPermutation)
            }
            _ => Err(IllegalResponse::WrongShape),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn d(prim: Primitive, n: usize) -> PendingDecision {
        PendingDecision {
            player: PlayerId(0),
            kind: ChoiceKind::Priority,
            prim,
            options: vec![OptionDesc::Pass; n],
        }
    }

    #[test]
    fn pick_validation() {
        let p = d(Primitive::PickN { min: 1, max: 2 }, 3);
        assert!(p.validate(&Response::Pick(vec![0])).is_ok());
        assert!(p.validate(&Response::Pick(vec![2, 0])).is_ok());
        assert!(p.validate(&Response::Pick(vec![])).is_err());
        assert!(p.validate(&Response::Pick(vec![0, 0])).is_err());
        assert!(p.validate(&Response::Pick(vec![3])).is_err());
        assert!(p.validate(&Response::Number(1)).is_err());
    }

    #[test]
    fn allocate_and_order_validation() {
        let a = d(
            Primitive::Allocate {
                total: 4,
                per_min: vec![0, 0],
                per_max: vec![4, 4],
            },
            2,
        );
        assert!(a.validate(&Response::Allocate(vec![1, 3])).is_ok());
        assert!(a.validate(&Response::Allocate(vec![1, 2])).is_err());
        assert!(a.validate(&Response::Allocate(vec![4])).is_err());
        let o = d(Primitive::Order, 3);
        assert!(o.validate(&Response::Order(vec![2, 0, 1])).is_ok());
        assert!(o.validate(&Response::Order(vec![2, 2, 1])).is_err());
        assert!(o.validate(&Response::Order(vec![0, 1])).is_err());
    }
}
