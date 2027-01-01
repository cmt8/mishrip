# CLAUDE.md: apnap — MTG rules engine (Commander + 1v1) and desktop app

Rust workspace. `docs/spec.md` is the architecture source of truth; deviations are logged in
`docs/decisions.md` (D-xxx) and must be told to the user before they are made. The
Comprehensive Rules (effective **2026-11-06**) are at `docs/rules/MagicCompRules.txt`
(gitignored — never commit it). When the spec and the CR disagree, **the CR wins**: flag it.

## What this project is for (the user, 2026-11-12)
The product is the **engine**: a pure state machine advanced one `step` at a time, correct
by the Comprehensive Rules, that many different apps can embed. The desktop app is only a
reference client. So: no app polish and no app-only features; keep the app building and
its tests passing as a consumer of the public API. Everything a client needs must come
out of `PendingDecision`, `PlayerView` and events — a feature is not done if a client
would have to read `GameState` to use it. Correctness, the step/decision API, events,
serialization and determinism come before UI and before AI strength.

## Invariants (never violate)
1. engine-core has NO I/O, threads, wall clock, or ambient RNG. Randomness = `state.rng`
   only. engine-core and card-model are `#![no_std]` (D-003); keep them that way.
2. Every observable mutation goes through `actions::execute(GameAction)`. No direct writes
   to GameState from frame/effect code (bookkeeping fields of frames excepted).
3. Never read CardDef printed characteristics for objects on battlefield/stack — use
   `layers::chars(state, id)`.
4. A static ability's effect exists only if its source currently has that ability when the
   effect would begin to apply (checked during the layer walk); once it has applied in one
   layer it keeps applying to the same objects in later layers (CR 613.6, D-023).
5. Option lists are emitted in stable order (timestamp, then seat order). Never iterate
   HashMap. IDs are monotonic u32.
6. The AI never sees GameState — only PlayerView (+ Determinizer for search).
7. AI budgets are iteration counts, never time.
8. Unverified cards do not load in strict mode. Never approximate a card.
9. Cite rules as `// CR 613.8 (2026-11-06)`. Before implementing a rules area, extract the
   current text into `docs/rules-notes/<area>.md` and write tests from that text, not from
   the spec. Mandatory for 603, 613, 614–616, 704, 800.4, 903.9 (spec paraphrases unverified).
10. Externally tagged serde enums only (RON limitation).
11. The engine never calls out. Anything that needs a player choice SUSPENDS: return
    `Flow::ask(...)` from a `Frame`. State needed after a suspension lives in the frame,
    never in a Rust local (D-002; rules in `frames/mod.rs`).
14. Replaceable events (zone moves incl. dying/destroy/discard/ETB, damage, draws, tokens,
    counters, life) are `replacement::Proposed` events pushed as `Frame::Apply` — never
    `execute`d directly from frame code (D-024). Triggers are detected only from what an
    Apply batch performed (D-025) — except "becomes tapped" (D-080): tapping is not a
    replaceable event, so `GameAction::Tap` itself calls `triggers::detect_tapped`.
12. Illegal responses are rejected before any mutation (state hash unchanged).
13. No Wizards/Scryfall assets in the repo (card data/images are fetched at runtime into the
    XDG cache). Test cards are invented ("Test …"). The project is GPL-3.0-or-later (D-046):
    Forge's card scripts (GPL v3) are compiled into our cards, and its sources may be read
    to learn what a script feature means — but the scripts are fetched into the cache, not
    committed (they contain card names and Oracle text), and engine code is written for
    this engine, not transplanted. Non-GPL-compatible engines stay design references only.
15. The Forge compiler (`card_db::forge`) never drops or guesses: a card compiles only if
    every line, parameter, filter property and expression of its script is understood;
    anything else is a named blocker. A word in a filter is a subtype only if it is a
    known subtype. Every script feature the compiler accepts needs a test of its meaning.

## Conventions
- Library: index 0 = bottom, last = top. Stack/graveyard: last = top. Battlefield: timestamp order.
- `Response::Pick` is a set; ordered answers use `Order`. `MulliganBottom/Order`: last listed
  ends up bottom-most.
- `StepOutput::truth` is engine truth with hidden information (D-014): for replays and
  hashes only. A client gets events only through `engine_core::client::EventView` for its
  seat (`Seat::Player | Spectator | Everyone`, D-090): hidden objects become
  `client::HIDDEN`, unseen moves `Event::MovedUnseen`, each newly visible object is named
  once by `Event::Identified`. Every new `Event` variant must be handled in `client.rs`
  (what each seat may see, `object_ids`), and `crates/harness/tests/client_view.rs`
  (property test against a knowledge model) must pass. `PlayerView::waiting` tells every
  seat who decides and what kind of decision, never the options.
- A client's whole input is the catalog, its `view::seat_view` (`player_view` for a
  player; `Seat::Spectator` = public only, `Seat::Everyone` = every hand and library, for
  replays), its `PendingDecision` and its `EventView` events (D-092; crate docs of
  engine-core). Client code — app `ui.rs`/`cardview.rs`/`combat.rs`/`art.rs`,
  `harness::text`, crate `ai` — never names `GameState` or a session's `st`;
  `cargo xtask check-deps` enforces it. `tests/client_boundary.rs` plays whole games over
  JSON; `tests/knowledge` is the shared model of what a seat may know. Its name scan
  (`leaks()`) has two deliberate, narrow exemptions (a stack ability named after a source
  the seat knew; a land type inside a landwalk keyword) and `the_leak_check_still_bites`
  must keep failing on a planted leak.
  `PlayerView::viewer()` is `None` for a spectator's or everyone's view; agents fail loudly
  on one. While a seat declares attackers or blockers, `PlayerView::declaration` previews
  every creature still to be asked, in order, with its options (D-093).
- Declarations are judged as a whole (D-094, `engine_core::declaration`): each question
  offers only answers that still lead to a legal declaration (CR 508.1d/509.1c: no
  restriction broken, the most requirements obeyed), so none is refused or undone
  (`BlockDeclarationIllegal` is no longer emitted); a later creature's options are those
  previewed or fewer. `PlayerView::declaration_rules` gives the deciding seat the same
  `Rules` the engine uses (`legal`, `judge` → `Refusal`, `example`). `Rules::best` is exact
  (tested against brute force) and never enumerates declarations: attacks in closed form,
  blocks by min-cost flow with branch and bound on menace — exponential in the worst case
  (many menace attackers and many blockers with requirements). Goad is a designation,
  `GameObject::goaded` (`Event::Goaded`/`GoadEnded`, `ObjectView::goaded`), not an ability.
  Not built: "can't block alone", provoke, goad for other durations, "attacks a specific
  player if able". Tests: `forge_declarations.rs`.
- Costs to attack (CR 508.1d, 508.1f–j; D-099): "can't attack you unless their controller
  pays {2} for each …" is `CombatRule::AttackTax { on, amount }` (generic mana only). After
  the last answer the chosen attackers are tapped (508.1f) and only then is the total
  determined (`Event::AttackCost`) and paid, through the ordinary payment — so an attacker
  without vigilance can't tap for mana to pay. Only payable declarations are offered:
  `Rules::budget` is what the player could pay, `Creature::mana` what each candidate takes
  away from it by attacking, each `Choice::cost` what the attack costs
  (`Refusal::CantPay`); the per-creature losses are added up (exact while no creature's
  mana depends on another being untapped; a debug assertion checks before payment).
  508.1d's "most requirements" is counted over declarations that pay nothing. A resolved
  "attacks this turn if able" isn't locked in (CR 611.2c). `Rules::legal_with_work` counts
  the judge's work (`tests/declaration_work.rs`, ignored). Not built: costs to block,
  exert, non-mana or conditional attack costs. Tests: `forge_attack_costs.rs`.
- Events say what a client would otherwise guess (D-090 part 2): `ResolutionBegan`,
  `SpellCast { face, alt, tax }`, `AbilityActivated { text, triggered }` (a trigger's link
  to its stack object), `AbilityRemoved { reason: StackExit }`, `ContinuousEffectBegan`
  with its effects and duration, `ManaPaid { mana }`, `ManaAdded { source, restricted }`,
  `MayChosen`, `UnlessPaid`, `SearchFound` (a count only for other seats), `ZoneChange
  { creature, face, position }`, `Tapped`/`Untapped { cause: TapCause }`. A new fact a
  client needs goes into an event or a view, never into a client reading `GameState`. New
  `Event` variants are appended last (the hasher writes variant indices). A field with
  hidden content needs a direct test of what the opponent sees, not only the property
  test (a model can share the redaction's mistake). Tests: `tests/events.rs`.
- An ability is named by `AbilityId { card, index, granted }` — where its text is written —
  never by a bare index into its object's card: an object can have abilities of other
  cards (`CardDef::granted`, `ContinuousEffect::GrantAbilities`, D-064), and have one twice.
  Read abilities through `layers::abilities(st, id)` and `st.catalog.ability(id)`.
- A rule that holds for a while on no permanent ("can't be blocked this turn", "prevent all
  combat damage this turn") is an `effects::Lasting`, never an ability given to the
  creature (CR 113.12). Whatever reads abilities of permanents for combat rules or
  replacement effects reads `effects::lasting_abilities(st)` too.
- A rule about a player ("no maximum hand size", extra land plays, "you have hexproof",
  "play with the top card of your library revealed", "you may play lands from your
  graveyard") is an `AbilityDef::PlayerRule`, read through `engine_core::players` (D-070),
  never a flag written into `GameState`.
- A card with several faces (D-071) is one `CardDef` with `faces` and a `Layout`; each face
  is also a catalog entry (`catalog.face(card, n)`, `CardDef::face_of`). In every zone but
  the battlefield and the stack a card has its front face's characteristics (CR 712.8a);
  which face a permanent or spell shows is `GameObject::face`, read through
  `layers::chars` / `chars_as`. A permission to play or cast from a zone is judged by the
  face played (`players::may_play_face_from`, CR 601.3e). Tests: `forge_faces.rs`.
- "Those cards" (D-069): what an effect just moved is remembered only within the chain
  that remembers it and forgets it as its last link (`Effect::Note`, `ObjRef::Noted`,
  `Selector::noted`, `Amount::Noted*`, `PlayerRef::NotedControllers`); this is not
  `Affected/ObjFilter::Remembered`. `Effect::If` is a condition counted when the instruction
  is reached; `Effect::IfDone` is "if you do". Tests: `forge_remember.rs`.
- An alternative cost (CR 118.9: "rather than pay", "without paying its mana cost",
  flashback, evoke, overload) is `AbilityDef::AlternativeCost`, chosen as
  `OptionDesc::CastWith { card, face, ability }` and turned into an ordinary cost before
  payment (`frames/altcost.rs`, D-072); never a second payment path. Tests: `forge_altcost.rs`.
- Effects that change how much (tokens, counters, damage, life) are
  `ReplaceWith::Scale/AddTokens/ReplaceTokens` on `Replaces::Tokens/Counters/Damage/GainLife`
  (D-073). A created token enters through `Proposed::TokenEnters`, one per token, and is
  modified like any permanent entering (CR 111.2, 614.12); "as it would exist on the
  battlefield" is `replacement::as_it_would_exist`. "Triggers an additional time" is
  `AbilityDef::AdditionalTrigger`, counted in `triggers::queue_caused` (CR 603.2d); "can't be
  countered" is `AbilityDef::CantBeCountered`. One event creates at most
  `MAX_TOKENS_AT_ONCE` = 10,000 tokens of a kind (a deviation from the CR the user approved on 2026-11-12; the cut is said by
  `Event::TokensCapped { wanted, made }`).
  Tests: `forge_doublers.rs`.
- A delayed triggered ability (CR 603.7, D-075) is `Effect::DelayedTrigger` with a
  `DelayWindow`, kept in `GameState::delayed`: it triggers once, and what it refers to (a
  player, an amount, objects — D-081) is fixed as it is created — whether or not the rest
  of the spell did anything, unless the card says "if you do". Remembered objects live in
  the delayed ability, travel with it onto the stack and are its "those cards"; one that
  changed zones is a new object and is left alone (CR 603.7c), except a card the effect
  itself exiled and brings back. Tests: `forge_staples.rs`, `forge_delayed.rs`.
- Reflexive and lasting triggers (D-106). "When you do" (CR 603.12) is a delayed ability
  with `DelayWindow::Reflexive` / `Trigger::Reflexive`: made only where the action really
  happened ("you may X. When you do" has its "if you do" inside the "may";
  `translate::when_you_do`, also for each Branch half), put on the stack the next time a
  player would get priority, targets chosen then, its source remembered as it was. A
  delayed ability with a duration that triggers every time (Forge's `Effect:Triggers`, CR
  603.7b) is a delayed ability with `every_time`, seen by every trigger detector, never
  an ability given to a permanent; it outlives its source and leaves with its controller
  (800.4a). A trigger doubler counts only abilities its source really has (603.2d): no
  delayed ability is doubled. A pending or stack ability whose source leaves keeps the
  source's last known characteristics (113.7a, `GameAction::RecordPendingSourceLki`).
  Clients: `Event::DelayedCreated { every_time, .. }`, `Event::DelayedEnded`. In what a
  Forge effect carries, `Self` means the effect object: blocked by name, never read as
  the card. Not built: such abilities about the object itself, a host, a choice or
  remembered cards; mana triggers for a while (High Tide); `ImmediateTrigger:TriggerAmount`;
  `Effect:Boon`; other durations. `trig:zone unstated`: D-111.
  Tests: `forge_reflexive.rs`, `forge_effect_triggers.rs`.
- A permanent entering as a copy of an Aura (or a token copy of one) is attached, as it
  enters, to what its controller chooses, untargeted; with nothing legal it doesn't enter
  (CR 303.4f/g, D-081).
- A new top-level `GameState` field changes every golden state hash even while it is empty
  (the stable hasher writes a tag for skipped fields): re-bless, and check that the event
  logs did not change.
- A choice made as a permanent enters or while a spell resolves (D-076: a creature type, a
  color) lives on the object (`GameObject::chosen`), is copied onto an ability on the
  stack (`StackObject::chosen`), or stays in the resolve frame — never on a card. "Of the
  chosen type" is `Selector::chosen`, bound with `engine_core::chosen::bind`/`bind_for`
  before it is matched: any new place that matches a selector directly must bind first,
  and new `Effect`/`Amount` variants need an arm in `Effect::selectors_mut`. Unbound means
  nothing was chosen (CR 607.5a). Changeling is `Characteristics::all_creature_types`,
  from the printed keyword only. A token's own as-enters choice is not asked yet (comment
  in `replacement::applicable`). Tests: `forge_chosen.rs`.
- Regeneration (CR 701.19, D-079) is a shield (`effects::Shield::regenerate`) that replaces
  the next destruction this turn — by a destroy effect, lethal damage or deathtouch, never
  sacrifice or toughness 0 — with `Proposed::Regenerate`. "It can't be regenerated" on a
  destroy effect is `Effect::CantBeRegenerated` / `MoveCause::DestroyNoRegen`; as a rule
  that holds it is `AbilityDef::CantBeRegenerated`, read by `replacement::can_be_regenerated`.
  Tests: `forge_regen.rs`.
- A copy (CR 707, D-074) carries `copy::Copiable { card, except }` in `GameObject::copy`;
  `copy::base` is layer 1a and the one place `layers::chars_as` and the layer walk start
  from — never `card_def` for a permanent that may be a copy. Entering as a copy is
  `ReplaceWith::EntersAsCopy` (asked as `ChoiceKind::AsEnters`; the copied card's own
  "enters" effects then apply); becoming one is `Effect::BecomeCopy` (for good only);
  token copies are `Effect::CopyPermanent` through `CreateTokens`/`TokenEnters`, so
  doublers double them. A token copy of a double-faced permanent is double-faced (707.8a).
  Not built: "until end of turn" copies, Populate, Myriad.
  Tests: `forge_copies.rs`.
- "This ability costs {1} less to activate for each …" is `AbilityDef::Activated::reduce`
  (generic mana only, counted as the total cost is determined; D-080). "Their first/second
  spell each turn" is `Trigger::Cast::nth` over `PlayerState::cast_this_turn` (each spell as
  it was when cast). An unless-cost of {X} is the X the resolution worked out.
  Tests: `forge_top100.rs`.
- Changing targets (CR 115.7, D-082): "you may choose new targets" offers the current
  target first (it may be kept); "change the target of … with a single target" offers only
  other legal targets and leaves it if there are none. "Becomes the target" triggers
  (D-089) hook in there. A mass move of "your" cards touches only your zones and only
  you shuffle. Tests: `forge_top1000.rs`.
- Counters (CR 122, D-084) have one representation: `CounterKind::PlusOne/MinusOne/
  Named(CounterName)`; doublers, proliferate, "enters with", counter costs
  (`Cost::remove_counters/add_counters`, through the replacement pipeline) take any kind;
  only ±1 annihilate. Kinds with rules of their own are blocked by name until built.
  Built (CR 122.1b–d, 122.1h; D-101): a keyword counter is a layer-6 effect in the layer
  walk with the counters' own timestamp (`GameObject::counter_stamps`, CR 613.7c; the
  permanent's if it entered with them); shield counters are one replacement and one
  prevention effect in the 614–616 pipeline (destruction by an effect only — the
  state-based one is `MoveCause::DestroyByRule` —, all damage of one batch for one
  counter); a stun counter replaces untapping inside `GameAction::Untap` (untapping, like
  tapping, is not a replaceable event); a finality counter turns a move to the graveyard
  from the battlefield into exile. A client is told by `Event::CounterInstead`. Not built:
  defense, hone, decayed and exalted counters, keyword counters off the battlefield.
  Tests: `forge_rule_counters.rs`.
  Sagas (CR **715** in this edition) are `Trigger::Chapter(n)`; the first lore counter is
  an ordinary "enters with" replacement compiled onto each Saga, the one each turn a
  turn-based action (505.4), the sacrifice a state-based action (`sagas.rs`, 704.5s).
  Tests: `forge_counters.rs`, `forge_sagas.rs`.
- Counters on players (CR 122.1, D-096): `PlayerState::counters` with the same
  `CounterKind` as permanents (POISON, ENERGY, EXPERIENCE), given through
  `Proposed::PlayerCounters` (replaceable: `Replaces::PlayerCounters`, doublers), removed
  only as a cost (`Cost::energy`, CR 107.14). What damage does besides life loss is decided
  where deathtouch and lifelink are read (`DamageTraits` on `Proposed::Damage`: infect,
  wither, toxic) and follows the damage as events of its own (CR 120.4c): infect to a
  player is poison and no life loss, to a creature −1/−1 counters; toxic adds poison to
  combat damage. Ten poison is a state-based loss, `LossReason::Poison` (704.5c; Commander
  doesn't change the number). Proliferate offers players after permanents, in seat order.
  Every seat's `PlayerView` shows each player's counters. Tests: `forge_player_counters.rs`.
- A copy of a spell or ability (CR 707.10, D-085) is `Effect::CopySpell` →
  `GameAction::CopyStackObject`: on the stack with everything decided for the original
  (modes, X, targets, costs paid), not cast, controlled by who made it; "you may choose new
  targets" is D-082's choice, asked per copy as it is made. A spell that left the stack is
  copied from `GameState::left_stack` (608.2h). Storm is `Trigger::CastThis`, counting every
  player's spells in `PlayerState::cast_this_turn`; "cast or copy" is `Trigger::Cast::copies`.
  Not built: replicate, casualty, conspire, cascade, "cast a copy". Tests:
  `forge_spell_copies.rs`.
- Planeswalkers (CR 306, 606; D-086): loyalty is the LOYALTY counter kind; starting loyalty
  is a compiled "enters with N loyalty counters" (so doublers and copies apply); loyalty
  abilities are `Timing::Loyalty` with exactly one loyalty cost (+N, 0, −N,
  `Cost::remove_x_counters` for −X), once per permanent per turn
  (`GameState::loyalty_activated`). Damage to one removes loyalty (120.3c). An attacker's
  options are each opponent, then that player's planeswalkers
  (`OptionDesc::AttackPlaneswalker`, `AttackInfo::planeswalker`; `defender` stays the
  player). Tests: `forge_planeswalkers.rs`, `crates/app/tests/planeswalkers.rs`.
- Tapping other permanents to pay (D-087): "tap an untapped creature you control" is
  `Cost::tap_others`, chosen in `CastStage::ChooseTap`; Convoke/Improvise are units of mana
  in the payment planner (`OptionDesc::TapToPay`), never a path around it; Crew is
  `Cost::crew` and makes the Vehicle an artifact creature in layer 4 until end of turn. The
  planner keeps offers exact: a creature tapped for mana can't also be the one tapped as
  the cost. Gaining control (`GainControl`) is a layer-2 effect on D-029's control layer.
  Tests: `forge_tap_costs.rs`.
- An emblem (CR 114, D-088) is a `GameObject` in its owner's command zone with
  `emblem: Some(abilities)`: no characteristics, not a permanent, its abilities read like
  any object's through `layers::abilities` and working from the command zone; it leaves
  with its owner. Clients see it in `PlayerView::players[p].emblems` and `EmblemCreated`.
  It is not `effects::Lasting` (a rule a resolving spell leaves on no object for a while).
  Tests: `forge_emblems.rs`.
- Revealing (CR 701.20, D-089): a card found by a search or a look is revealed only on its
  way to a hidden zone and only if the card says "reveal" (Forge reveals more; guard
  `oracle:reveals`). "Reveal cards until …" is `Effect::DigUntil`. Revealed library cards
  stop being known when that library is shuffled or arranged (701.20d): `EventView` and
  the knowledge model in `client_view.rs` both end it on `Event::LibraryArranged`.
  "Becomes the target" (`Trigger::BecomesTarget`, on the permanent itself) fires on cast,
  on an ability or copy put on the stack, and on a changed target (not a kept one), once
  per spell or ability. Ward (CR 702.21a) is that trigger with `Effect::CounterIt` unless
  the cost is paid: asked as `ChoiceKind::PayToSave { at_stake }` with
  `OptionDesc::PayCost`, reported by `Event::PaidToSave`; `StackView::about` names what a
  trigger on the stack is about. Tests: `forge_ward.rs`, `forge_dig_until.rs`.
- A continuous effect that reaches cards outside the battlefield ("the same is true for
  creature spells you control and creature cards you own that aren't on the battlefield",
  "each instant and sorcery card in your graveyard has flashback") is `Affected::InZones
  { cards, zones }` (D-091), computed by the one layer walk: objects of the reached zones
  join the view only while such an effect exists, starting from `copy::base` of the face
  they have there. Off the battlefield the filter is about cards ("you control" = you own,
  CR 108.4a; on the stack the spell's controller). Counts, "as long as", Domain and devotion
  still see only permanents (`Walk::permanents`). Flashback given this way is an
  `AlternativeCost` (`own_mana`: the cost is the card's mana cost). The walk's shortcuts
  (partial `depends`, `could_matter`, the prefilter) are checked against the slow way by
  the `layer-audit` feature: run it after any change to `layers.rs`. Open: CR 613.8a's
  "what it does" dependency was never built (no compiled card can hit it; D-091).
  Every creature type in CR 205.3m is a known subtype; a two-word one ("Time Lord") is one
  subtype everywhere a type line is read: `card_model::split_subtypes` (D-098).
  Tests: `forge_zones.rs`.
- A token "created tapped" is `Effect::CreateTappedToken` → `Proposed::CreateTokens
  { tapped }` → `TokenEnters { tapped }` (D-097): doubled tokens enter tapped too, a token
  another effect adds does not; entering tapped is not becoming tapped (CR 110.5b), so
  `Trigger::BecomesTapped` doesn't fire. Forge's `StrictlyOther` is `Selector::other` (an
  object here is one incarnation, CR 400.7). Tests: `forge_small_shapes.rs`, `forge_subtypes.rs`.
- Two card types at once (D-100): `Selector::types` is "any of these", `Selector::all_types`
  "all of these" (`Creature.Artifact` = an artifact creature), matched on final
  characteristics in `layers::matches_parts`. "This turn" look-backs (CR 608.2i, D-100):
  `GameObject::arrived { turn, from }` is set where a zone change or a creation makes the
  object (never by a change of control) and read as `Selector::entered` through
  `Facts::arrival`; `GameState::zone_entries` records every zone change of the turn with
  the object as it last was (entering the battlefield: as it entered, CR 603.6a), written
  only by `actions`, cleared as a turn begins; `Amount::EnteredThisTurn { to, from, what }`
  counts the record, never the current zone ("creatures that died this turn" counts tokens
  and cards that have since moved on). Neither is in a view: a client has its events; the
  AI's determinized worlds start with an empty record. Not built: entries into the stack
  or command zone, `entered` inside such a count; alternatives of different shapes
  (`Creature.Artifact+YouCtrl,Vehicle.YouCtrl`) where one selector is taken today.
  Tests: `forge_two_types.rs`, `forge_this_turn.rs`.
- Life gained or lost this turn (CR 119, D-104): `PlayerState::life_gained_this_turn` /
  `life_lost_this_turn`, written only in `actions::change_life` (what was really gained or
  lost after replacements; never netted; infect damage is no life loss), cleared where
  `cast_this_turn` is, shown to every seat in `PlayerPublic`; `Amount::LifeThisTurn
  { players, gained }`. A token script's `Colors:colorless` is accepted. Tests:
  `forge_life_this_turn.rs`, `forge_colorless_token.rs`.
- A permission to play specific cards (D-103: "exile the top card; until end of turn you
  may play it") is an `effects::Lasting` carrying `PlayerRule::PlayThose { zone, cards }`
  and its own `Lasting::objects`, fixed as it begins from "those cards" — judged in
  `players::may_play_face_from` like every permission, whoever owns the card; a card that
  moved again is a new object and no longer covered (CR 400.7). Durations: this turn,
  until the end of your next turn (`until_next_turn_after`), while it stays there. Timing
  and land plays are ordinary. Casting or playing while an effect resolves (CR 608.2g) is
  `Effect::PlayNow` → `ChoiceKind::PlayNow` → the ordinary `CastFrame`; "without paying
  its mana cost" is `CastFrame::free` (CR 118.9, X = 0), never a second payment path.
  "Exile the top N cards" is `Effect::ExileTop`, not a `Dig` (nobody looks). Clients:
  `Event::MayPlay`, `LastingView::objects`, `Event::CastWhileResolving { spell, by, free }`
  just before `SpellCast`. Not built: "spend mana as though it were any color" (guard
  `oracle:spend mana as though`), other durations, Hideaway (needs face-down exile).
  Tests: `forge_play_permission.rs`, `forge_play_now.rs`.
- Small shapes of D-105: `Selector::counters` ("with a +1/+1 counter on it"; counters are
  in `Characteristics::counters`, filled in before the layer walk, so last known
  information has them); `ContinuousEffect::DoublePT` (CR 701.10: +X/+0 with X counted as
  it resolves, one `ModifyPT` per creature); `Amount::ResolvedThisTurn` over
  `GameState::resolved_this_turn` ("the second time this ability has resolved this turn":
  counted as the resolution begins, per object and ability, a copy counts for the same
  ability); `TargetFilter::PlayerOr(selectors)` ("target player or planeswalker";
  "or battle" matches nothing while no battle exists). Tests: `forge_counter_filters.rs`,
  `forge_double.rs`, `forge_resolved_this_turn.rs`, `forge_player_or.rs`.
- Protection (CR 702.16, D-108) is `Keyword::Protection(Quality)` (a color, colorless,
  multicolored, monocolored, a card type, snow, a creature type, everything, each
  opponent, the chosen color), judged in one place, `engine_core::protection::has_quality`,
  on the source's characteristics (last known once it has left). Its four consequences:
  targeting in `targeting::is_legal` (choice and the 608.2b recheck), damage as a
  prevention effect in the 614–616 pipeline (`RepKey::Protection`), Auras and Equipment in
  the 704.5m/n state-based actions and wherever something is attached, blocking in
  `frames::combat::can_block`. A player's protection is `PlayerRule::Protection`; "gains
  protection from the color of your choice" is a layer-6 keyword with the color chosen on
  resolution. The chosen color is bound in the layer walk, never left in final
  characteristics. Not built: "this effect doesn't remove this Aura" (702.16n/p), qualities
  by mana value or a chosen player or card type, "damage can't be prevented" (nothing has
  it yet). Tests: `forge_protection.rs`.
- Phasing (CR 702.26, D-108): a phased-out permanent keeps its id and sits in
  `Zone::PhasedOut` — an implementation device, NOT a rules zone (702.26d: it stays on the
  battlefield and is treated as though it doesn't exist) — so every battlefield loop skips
  it by default; the places that must see it name it (untap step, cleanup damage, leaving
  the game, the token SBA, views; listed in D-108). Phasing is not a zone change and not a
  replaceable event: `GameAction::PhaseOut`/`PhaseIn`, `Event::PhasedOut { indirectly }`/
  `PhasedIn`, `PlayerView::phased_out`; attachments phase indirectly; a phased-out
  creature leaves combat. A negative zone test (`!= Zone::Battlefield`) is where a
  phased-out permanent can slip through: think of it when writing one. One mechanism
  records last known information for whatever leaves or phases out
  (`actions::remember_as_it_was`; read through `GameState::still_there`). A leaving
  player's control effects end (CR 800.4a; `GainControl` guarded in the layer walk).
  `harness fuzz --check` runs the invariants and `phased_out_untouched` after every step;
  `APNAP_FORGE_FOCUS=<text>` fills forge decks half with cards whose text has it. Not
  built: `PhaseInOrOut`, triggers on phasing, "can't phase", skipping an untap step
  (702.26m). Tests: `forge_phasing.rs`.
- What players may cast and activate, and when (CR 601.3, 602.5, 101.2; D-109):
  `PlayerRule::CantCast { spells, from, more_than, unless_sorcery_timing }`,
  `CantActivate { sources, zones, abilities }`, `CastAsThoughFlash { spells }`, on a
  permanent or carried by an `effects::Lasting`. One place decides whether a player may
  begin to cast a face from where the card is, `players::may_begin_to_cast` (timing, then
  every prohibition; a prohibition beats any permission), and it builds the options, so a
  forbidden cast is never offered — also for alternative costs, commanders and
  `Effect::PlayNow` (`CastTime::Resolving`). `players::forbids_activation` is asked for
  activated and loyalty abilities and by the payment planner's `mana_ways`, so a forbidden
  mana ability is never counted. "More than N spells each turn" counts
  `PlayerState::cast_this_turn`, spells cast before the rule arrived included (our reading
  of 608.2i; the CR doesn't say). The flash permission gives the card nothing (609.4):
  it is not flash given by the layer system (still not built). A lasting rule may hold
  "until your next turn" (`Lasting::until_your_turn_begins`, `LastingView`; ends in
  `begin_turn`, 800.4m), also a player's protection. Oracle guard `oracle:says when a rule
  holds`. Not built: `Phases$`, `Caster$ Player.!Active`, `CantPlayLand`, named cards,
  mana-value conditions, `CantActivate` of cards in every zone, flash for loyalty
  abilities or Equip. Tests: `forge_cast_rules.rs`.
- Small shapes of D-107: a token "put onto the battlefield attacking" (CR 508.4) is
  `GameAction::EnterCombat` after it entered: never declared (no attack triggers,
  requirements, restrictions or costs), its controller chooses the defender
  (`ChoiceKind::ChooseDefender`, `Event::EnteredAttacking`) among opponents still in the
  game and their planeswalkers; in the beginning of combat step too (CR 506.2), so
  `GameState::combat` can exist before attackers are declared and a creature already
  attacking is not offered for declaration (our rule; the CR is silent). Doubling counters
  (`api:MultiplyCounter`) goes through `Proposed::PutCounters`. Countering activated and
  triggered abilities: `TargetType$` kinds are compiled exactly or blocked
  (`Counter:TargetType`). `api:Branch` is `Effect::IfElse` (one half alone: a plain
  `Effect::If`). Not built: Myriad (`kw:Myriad`: needs a defender named by the effect and
  the delayed exile), `TokenBlocking`, `Attacking$` on `ChangeZone`/`DigUntil` (an "enters
  attacking" trigger filter is judged before `EnterCombat` runs), abilities that can't be
  countered. Tests: `forge_enters_attacking.rs`, `forge_multiply_counters.rs`,
  `forge_counter_ability.rs`, `forge_branch.rs`.
- What mana abilities make (CR 605, 106; D-102): a mana ability resolves as it is activated
  and the payment planner counts its amount before paying, with the same function the
  activation uses (`frames::mana::mana_amount`) — so only amounts that paying with mana
  abilities can't change compile (`card_db::mana_countable`: not life, not tapped/untapped
  counts, none with a sacrifice in the cost). `ManaProduce::CombinationCounted`,
  `Chosen { also, count }` (the color chosen as the permanent entered; none chosen: only
  `also`, CR 607.5a), `ColorAmong { from }`. A triggered mana ability (CR 605.1b, 605.4a,
  106.12a: "whenever enchanted land is tapped for mana, …") is `AbilityDef::ManaTrigger
  { tapped, by, adds, to }`: it never uses the stack, resolves right after the mana
  ability that triggered it (`mana::add_extras`; a choice of type is `Frame::ManaExtras`)
  and is counted by the planner (`ManaWay::extra`/`same`, `plan_yield`) — uncounted, never
  overcounted, in the two shapes the planner can't express. A `TapsForMana` trigger that
  is not a mana ability (CR 605.5a) stays `trig:TapsForMana not a mana ability`.
  Tests: `forge_mana_amounts.rs`, `forge_mana_triggers.rs`.
- The zone a trigger works from (CR 113.6, D-111): a Forge trigger without
  `TriggerZones$` gets the battlefield only where its event can only happen there and
  the card is a permanent card: "this card enters" (`ChangesZone` to the battlefield with
  a `Self` alternative) and combat or damage triggers of the permanent or of what it is
  attached to. Everything else stays `trig:zone unstated (<kind>)`: an event of this
  permanent, casting this spell, this card moving between other zones, a step or turn,
  a plane, …. Guard `oracle:a trigger names another zone` (only for these defaults).
  `filter:.Self+…` on "this card enters" is `ObjFilter::ThisMatching(Selector)`, judged
  once as the trigger fires. "If you cast it" reads `Arrived::cast { by, from }`, set
  only as a card is cast (also by `Effect::PlayNow`) and carried to the permanent:
  copies, tokens, blinked and reanimated permanents were not cast. Other small shapes: a
  mode count decided as the spell is cast (`Body::Modal::more`, CR 601.2b/700.2a);
  `PlayerRule::CantChangeLife { gain, loss }` in `actions::change_life` (damage is still
  dealt; life can't be paid, nor by mana abilities — checked first in `mana_ways`);
  `Selector::mana_costs` (an exact mana cost). An attack tax counts a land creature's
  mana from its land type (CR 305.6). Tests: `forge_trigger_zones.rs`,
  `forge_mode_count.rs`, `forge_life_rules.rs`.
- Zone-change triggers on batches and off the battlefield (CR 603.2c, 603.6, 603.10;
  D-112). One performed `Apply` batch is one event: "whenever one or more … [change
  zones]" is `Trigger::ChangesZone { from, to, what, one_or_more }`, one pending trigger
  per ability per batch ("that many" is `EventFacts::amount`); one wrath is one trigger,
  two destroy instructions two. Whether it looks back follows its wording
  (`Trigger::looks_back`: origin exactly the battlefield or a graveyard — the object as
  it last was there, by sources that existed just before; otherwise judged after the
  event). Dies/leaves/sacrifice triggers never count a permanent that entered in the same
  batch as a source. A destination that may be a hand or library compiles only if the
  trigger looks back from a public zone (no hidden card is ever named); moves into the
  stack or command zone don't compile. Casting from a graveyard moves the card outside
  any batch, so `frames/cast.rs` calls `triggers::detect_left_graveyard` (a second
  exception to D-025, like D-080's). "Triggers only once each turn" is
  `AbilityDef::Triggered::once_each_turn`, counted as it triggers in
  `GameState::triggered_this_turn` (`GameAction::NoteTriggered`); it beats a trigger
  doubler (our reading, Forge's too). Several Forge trigger lines of one printed ability
  are joined into `Trigger::Any` only if effect, condition and "may" are equal; one
  occurrence matching two of its conditions triggers it once. `Trigger::TokensCreated
  { by, what, one_or_more }` (a permanent spell's copy becoming a token is not created,
  CR 111.13). Guard `oracle:says one or more`. Not built: `Graveyard->Battlefield` and
  `Exile->Any` triggers, once-each-turn on a given ability, limits above one,
  `OnlyFirst$`. Tests: `forge_batch_triggers.rs`, `forge_zone_triggers.rs`,
  `forge_batch_meeting.rs`.
- Attaching by an effect (CR 701.3, 301.5, 303.4; D-114): one judge of what may be
  attached to what, `engine_core::attach` (`may_enchant` — every enchant ability, no
  targeting, so hexproof doesn't matter; `may_equip`; `may_attach`), used by the 704.5m/n
  state-based actions, Auras entering (`replacement::aura_hosts`) and every attach
  effect. `attach::attach` does nothing for an illegal host or the one it is already on;
  otherwise `GameAction::Attach` with a new timestamp (613.7e). Not a replaceable event,
  not a zone change. `Effect::Attach { what, to }` (`AttachThis` kept); when `to` names
  several objects the attachment's controller chooses among the legal ones only
  (`ChoiceKind::AuraHost`; one: not asked; none: nothing moves). Living weapon and For
  Mirrodin! compile to their triggered abilities ("it" is the token really created).
  Equip with a quality (`K:Equip:cost:valid`, CR 702.6c) narrows only that ability's
  target. Not built: Auras that return a card (Animate Dead: design at the end of
  D-114 — an enchant ability swapped in layer 6, a CR 607.2c link on the Aura object),
  `Attach:Choices`, equip given by a static, "becomes attached" triggers, Bestow,
  Reconfigure, `defined:card Enchanted` shapes. Tests: `forge_attach.rs`.
- "Each player …" / "for each opponent, …" (CR 101.4, 608.2e–f; D-115): Forge's
  `RepeatEach` always runs one player after another; the printed card usually means one
  simultaneous event. A loop over players compiles only if every instruction of its body
  is done to or by the player of that repetition (`for_players` in `translate.rs`); then
  each instruction is one action for all those players at once, several in lockstep.
  Forge's order is never compiled; anything else is `RepeatEach:an instruction not for
  that player`. An amount about that player is `Amount::PerPlayer(inner)` (counted for
  every player before anything happens, 608.2h; refused elsewhere by card-db). A
  `ChangeZoneAll` with `RememberChanged$` notes what it moved. Not built: loops over
  cards (`RepeatEach:RepeatCards`), "each opponent may … for each who doesn't" (needs a
  second note in one chain), the greatest-power sacrifice, `StartingWith$`, unless-costs
  paid in turn, several players choosing in `GenericChoice`. Tests: `forge_for_each.rs`.
- Zone-move shapes (D-116): `Effect::PutInto { counters, transformed, below }` — a card
  put onto the battlefield with counters enters with them (CR 122.6: through
  `Proposed::Move`, doublers apply, no counters-put event after); "transformed" enters
  with its back face, and a card that isn't double-faced stays where it is (CR 712.11);
  `LibraryPosition::Beneath(n)` ("second from the top", CR 401.7). A move from a hand or
  library compiles only when the player whose zone it is chooses (`ChooseCards { who:
  Target }`); another chooser is `ChangeZone:{Hand|Library} of another player, chosen by
  someone else`. Blocked by name: targets sharing a controller, different names, random
  picks (no action draws from `state.rng` for one), `ChangeZoneAll:<from>-><to>` shapes.
  Tests: `forge_zone_shapes.rs`.
- Choices in another player's hidden zone, and random picks (CR 701.20, 701.9, 701.23,
  402.3; D-117): who picks is `card_model::Picker` (`Owner | Player | Random`), how a
  hand is shown `HandShown` (`No | Revealed | LookedAt`), on `Effect::Discard` and
  `Effect::ChooseCards`; one loop (`Work::ChooseCards`: whose zone, who picks). A random
  pick draws only through `GameAction::Random` from `state.rng`, among the qualifying
  cards in their zone's order; nobody is asked or shown anything before it. Decisions
  `ChoiceKind::DiscardFor { player }`, `ChooseFrom { owner, zone }`, `DiscardInstead
  { n }` name whose cards, never which. A revealed or looked-at hand stops being known
  once the effect is done (`Event::NoLongerRevealed`; `EventView` and the knowledge
  model both forget); `Event::SearchedLibraryOf`. A choice among cards hidden from some
  seat is always asked, even with no or only forced options (a skipped decision would
  tell). "Reveal" vs "look at" follows the Oracle text; a script that differs is
  blocked. Not built: `RevealNumber`, `RevealTgtChoose`, optional or any-number
  discards, random picks from a library, a target searching their own library for
  someone else (Gifts Ungiven). Tests: `forge_hidden_choices.rs`.
- Riders (D-118): Forge's `AtEOT$` on `Token`/`Pump`/`Animate`/`ChangeZone` ("sacrifice /
  exile / destroy / return it at the beginning of the next end step", "your next end
  step", "end of combat", "your next upkeep") is an ordinary delayed trigger about what
  the instruction made or touched (D-075); under a "may" it exists only if you did.
  Adapt (CR 701.46a) is an `Effect::If` on this permanent's +1/+1 counters; Support
  (CR 701.41a) an up-to-N target group, "other" on a permanent's own ability. Blocked
  with what each needs written in D-118: `ActivationLimit` (no per-turn activation
  count), `ConditionDefined` about one object, `Animate.RemoveCreatureTypes`, base
  power and toughness counted as it resolves, Bolster, Monstrosity, dividing counters.
  Tests: `forge_riders.rs`.
- Four pieces of D-119. "Activate only once each turn" / "only once" (CR 602.5b):
  `AbilityDef::Activated::limit`, counted per object and `AbilityId` in
  `GameState::activated_this_turn` / `activated_this_game` (`GameAction::NoteActivated`),
  judged where options are built; limited mana abilities stay blocked. A condition
  about one object (CR 608.2c/h): `Condition::Is { what, matches, negated }`, only in
  `Effect::If`/`IfElse`, judged as the instruction is reached, on the object while it
  is where the effect expects it, else as it last existed; nothing known decides
  nothing (608.2b). "Loses all other creature types" (CR 205.1a–b):
  `ContinuousEffect::LoseCreatureTypes`, layer 4, before the same effect's `AddTypes`.
  Base power and toughness counted as the effect begins, or only one of them
  (CR 613.4b): `ContinuousEffect::SetBasePT { power, toughness }`. "Entered the
  battlefield under your control this turn" is the look-back `Amount::EnteredThisTurn`.
  Open: `ContinuousEffect::RemoveTypes` keeps every subtype where CR 205.1a removes
  those of a removed card type; `RemoveCardTypes$`/`RemoveLandTypes$` stay blocked.
  Tests: `forge_activation_limit.rs`, `forge_object_conditions.rs`,
  `forge_type_setting.rs`, `forge_base_pt.rs`.
- Small shapes of D-113. A choice an effect offers as it resolves ("create a Food token
  or a Treasure token", CR 608.2d; Forge's `api:GenericChoice`) is `Effect::ChooseOne
  { who, options }`: not modes (700.2), so no option has targets; asked as
  `ChoiceKind::ChooseOne` over `OptionDesc::Instruction { index, text }`, told to every
  seat by `Event::InstructionChosen`. One chooser only; several players choosing
  (CR 101.4), options with an unless-cost or that may be impossible, random and secret
  choices stay blocked by name. Cumulative upkeep (CR 702.24) compiles to its triggered
  ability: an age counter (an ordinary `PutCounters`), then `Effect::PayForEachCounter
  { kind, cost, unpaid }` — all or nothing, through the ordinary payment; mana and life
  costs only (a cost with a choice per counter stays blocked).
  One instruction with several targets (parts 3–4) runs once per target, together, each
  target judged on its own as it resolves (CR 608.2b) — also for zone moves and for
  `Lasting` rules; "if you do" is counted once around them. Several targets put into a
  place in a library stay blocked (CR 401.4: the owner arranges them; not asked yet).
  `Selector::created` is "a token an effect created" (it came from no zone; a permanent
  spell's copy is not one), on the live object or on the turn's entry record. `CheckSVar$`
  on an activated ability is an activation condition. "Each player draws X" counts X
  once (608.2h); `Amount::NotedMostOfOnePlayer` is "the greatest number … this way".
  Tests: `forge_choose_one.rs`, `forge_cumulative_upkeep.rs`.
- Mana with riders (CR 106.6, D-110): what a unit of pool mana carries is read off the
  mana ability that made it (`AbilityDef::Mana::spend` and `riders: ManaRiders
  { uncounterable, when_spent }`). Restricted units stay apart
  (`PlayerState::restricted_mana`); rider units without a restriction are counted in
  `mana_pool` and noted in `PlayerState::rider_mana`, so everything that judges
  payability is unchanged; mana is added through `mana::add_made`
  (`GameAction::AddCarriedMana`). Which floating mana pays is asked only when it matters
  (`CastStage::Spend`, `ChoiceKind::SpendMana` over `OptionDesc::PoolMana`); otherwise
  restricted first, then plain, then rider mana. "That spell can't be countered" is
  `StackObject::uncounterable` (a copy can be countered, CR 707.10); "when that mana is
  spent to cast …" is `Trigger::ManaSpent`, one trigger per unit, resolving before the
  spell. Clients: `Event::ManaCarries`, `Event::CarriedManaSpent`,
  `PlayerPublic::carried_mana`, `StackView::uncounterable`. Forge's `Activation$
  Metalcraft | Threshold | Hellbent` is an activation condition on any activated or mana
  ability; a mana ability with a condition or riders is its own way in the planner (never
  merged into the permanent's plain way). `ManaProduce::EachColorAmong`. Two commanders:
  "shares a creature type with your commander" means either (our reading). Open: a mana
  ability's own mana cost is paid without asking which rider mana to keep. Not built:
  riders that add counters or keywords, persistent or combat mana, other ability words,
  Phyrexian mana, `Mana:cost tapXType`, devotion to a chosen color (Nykthos).
  Tests: `forge_mana_riders.rs`.
- The heuristic agent acts at most `ACTIONS_PER_TURN` = 200 times with priority in one
  turn, then only passes: an optional loop (cast, untap lands, bounce, cast again — each
  time a new object) is the player's to end (CR 733.1b, 104.4b), and a soak game that
  never ends is a failure (`Stuck`).
- The text of a compiled card (`card_model::describe`) is written like a printed card:
  number words, "this creature/land/Equipment", "Then" between instructions, a predefined
  token's reminder text on first mention; "dies" only for what is necessarily a creature
  (otherwise "is put into a graveyard from the battlefield": printed convention — CR 700.4
  itself doesn't limit "dies"), "equipped creature", "in any order" (D-098). The Oracle guard (`oracle_words_missing`) reads
  phrases out of that text; `guard_phrases_are_still_written` pins them — a new guard
  phrase or a reworded one goes into that test. `crates/app/tests/glyphs.rs` checks every
  non-ASCII character the texts produce can be drawn.
- New dependency in engine-core/card-model ⇒ add to `PURE_ALLOWLIST` in `crates/xtask` AND
  log a decision. Must be `no_std`-capable with `default-features = false`.

## Commands
```
cargo fmt --all && rustfmt --edition 2024 crates/harness/tests/forge_*.rs && cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p harness --test 'suite_*' forge_ward::       # one feature file: harness's build.rs groups tests/forge_*.rs into the programs suite_0..7 (D-2165)
cargo xtask check-deps                                    # dependency direction + purity
cargo test --release --workspace --features engine-core/layer-audit   # after any change to layers.rs: the walk's shortcuts against the slow way (D-091); also `harness --features engine-core/layer-audit -- fuzz …` prints comparison counts
cargo build -p engine-core -p card-model --target thumbv7em-none-eabihf   # no_std proof
cargo run -p harness -- run --seed 42 --games 10          # random-agent games (--setup m0 | m1-Np)
cargo run --release -p harness -- fuzz --setup m2-4p --games 1000 --threads 8   # soak (m0 | m1-Np | m2-Np)
cargo run -p harness -- determinism --seed 42 --runs 3    # identical hashes
cargo run -p harness -- watch --seed 42                   # narrated random-agent game
cargo run -p harness -- play [--setup cmd-4p] [--seed N]  # you (P0) vs random agents in the terminal
cargo run --release -p harness -- fuzz --setup cmd-4p --agents h-vs-r --games 200   # AI strength
cargo run -p harness -- run --seed 42 --save-replay r.json && cargo run -p harness -- replay r.json
cargo run -p harness -- bless                             # ONLY when a hash change is intended; review why
cargo run --release -p app                                # the desktop app (you are P0); downloads card images into ~/.cache/apnap
APNAP_SHOT_DIR=/tmp/shots cargo test -p app --test screenshot -- --ignored   # render the UI to PNGs (APNAP_SHOT_SETUP="<menu label>", APNAP_SHOT_SIZE=2560x1440)
cargo run --release -p harness -- fuzz --setup real-4p --games 1000 --threads 8      # real-card decks
cargo run --release -p harness -- fuzz --setup precon-4p --games 200 --threads 8     # the four precons, as far as they compile (D-053); first entry in the app's menu
cargo run -p harness -- fetch-cards                       # printed data for the precons + basics -> ~/.cache/apnap (tests need it)
cargo run -p harness -- coverage [--verbose]              # which precon cards are scripted/verified
cargo run --release -p harness -- fetch-forge             # Forge's card scripts (pinned commit) -> ~/.cache/apnap/forge (git, network)
cargo xtask bundle [--out DIR] [--with-images]           # one folder to zip and send (D-095): app + harness + apnap-data (scripts, card data from the local cache) -> dist/apnap; the programs read an apnap-data folder next to them before any cache
cargo xtask bundle --target x86_64-pc-windows-gnu --out dist/apnap-windows   # the same for Windows (needs mingw-w64-gcc and the rustup target; not run here, only built)
cargo run --release -p harness -- forge-coverage [--top N] [--families] [--sample N [--with TEXT]] [--why TEXT [--all]]   # how many of ALL cards compile; what blocks the rest (--families: by kind of feature); --why lists the cards behind a blocker
cargo run --release -p harness -- forge-coverage --top 0 --ranked [N]   # compile rate by EDHREC rank tiers; blockers and most played blocked cards in the top N (default 1000); needs the bulk file (fetch-bulk)
cargo run --release -p harness -- forge-coverage --verify-ranked 5000   # require every ranked Commander-legal card to compile and resolve by name in one catalog, including printing aliases
cargo run --release -p harness -- forge-coverage --ranked-list 5000 > ranked.csv   # one row per ranked Commander-legal card with its script, status and blockers. Includes cards with no matching script.
cargo run --release -p harness --example card-evidence -- --top 10000 > evidence.csv   # D-2514, see docs/coverage.md
cargo run --release -p harness --example card-evidence -- --checks --strict             # named interactions on cached definitions
cargo test -p engine-core --test replay_ids                                         # D-2191, review new IDs before recording additions
cargo run --release -p harness -- fuzz --setup forge-4p --games 400 --threads 8      # random decks drawn from EVERY compiled card (finds what precon decks never reach)
APNAP_TRACE=1 cargo run --release -p harness -- run --seed N --setup forge-4p        # a game that doesn't end: where it is, every 2,000 decisions
APNAP_TRACE_AT=5000 cargo run --release -p harness -- run --seed N --setup forge-4p  # the 40 decisions from the 5,000th on: board, options, answers, events
```

## Forge: Forgejo, not GitHub (D-2164)
`origin` is a Forgejo instance (git.thackston.dev, `cmt/apnap`); `gh` doesn't work with it.
CI is `.forgejo/workflows/ci.yml` (Linux, on every push and pull request); the long
`harness fuzz` soaks run once a night (`nightly.yml`, D-2166), so a red nightly run can
come from any push of the day before: run the soak for your change's area yourself;
`cross-platform.yml` (macOS, Windows) is started by hand and needs runners that don't
exist yet. In a workflow, an action that data.forgejo.org doesn't mirror needs its full
URL, pinned to a commit. The runner's image has no Rust: the job installs it.
```
git push origin HEAD:refs/for/main/<topic> -o title="…" -o description="{base64}$(base64 -w0 body.md)"   # open a pull request over SSH, no branch or token needed
git push origin HEAD:refs/for/main/<topic> -o force-push=true     # update that open pull request
curl -s "https://git.thackston.dev/api/v1/repos/cmt/apnap/actions/runs?limit=5"        # CI runs, newest first (public: no token)
curl -s https://git.thackston.dev/api/v1/repos/cmt/apnap/actions/runs/<run id>/jobs    # its jobs and their status
curl -sL https://git.thackston.dev/api/v1/repos/cmt/apnap/actions/jobs/<job id>/logs   # a job's log
```

## Definition of done for any change
- fmt + clippy `-D warnings` clean; all tests pass; check-deps + no_std build pass.
- Rules work: an atomic test citing the CR number, written from `docs/rules-notes/`.
- Golden hashes unchanged, or re-blessed with the reason stated in the commit message.
- Determinism: same seed 3× identical; save/load and clone mid-game replay identically.

## Layout
- `crates/engine-core` — pure engine. `engine.rs` (new_game/start/step), `frames/`
  (continuation stack: setup, turn, priority, cast, resolve, combat), `actions.rs`
  (chokepoint, move_object, LeaveGame = 800.4a), `sba.rs`, `layers.rs` (chars; printed-only until M2),
  `decision.rs`, `events.rs`, `state.rs`, `view.rs`, `rng.rs`, `hash.rs`.
- `crates/card-model` — card vocabulary types (no_std; externally tagged; ManaCost as text).
- `crates/cards` — `data/` (self-contained: invented "Test …" cards, tokens, basics),
  `scripts/` (real cards: behaviour only, D-035), `decks/*.ron`. Embedded by `build.rs`.
- `crates/card-db/src/forge/` — `parse.rs` (lossless reader of Forge scripts),
  `translate.rs` (the compiler; `Blockers`), `mod.rs` (pinned commit, fetch, paths).
- `crates/card-db` — parses + validates RON into a `CardCatalog` (strict mode rejects
  unverified cards; every verified card must name existing tests); `scryfall.rs` (runtime
  fetch + cache), `real.rs` (script + printed data -> CardDef).
- `crates/ai` — agents: RandomAgent, HeuristicAgent (D-033). `crates/harness` — CLI, `Setup`
  (m0 / m1-Np / m2-Np / cmd-Np / real-Np = decks of verified real cards, D-038 /
  precon-Np = the precons minus the cards that don't compile yet, D-053),
  `--agents random|heuristic|h-vs-r`,
  `script::Script` test driver, determinism/golden/property/rules tests.
- `crates/app` — the desktop app: `session.rs` (game + AI seats + stops + save/replay, no
  graphics; `declaration`/`declare` = a whole attack or block), `ui.rs` (egui view: the
  table grid, decisions, pacing, the enlarged card next to the pointer), `combat.rs`
  (planning attacks/blocks on the table, D-040), `cardview.rs` (card widget: image or
  drawn proxy, badges, motion, arrows, mana-symbol text),
  `art.rs` (Scryfall images/symbols: worker threads + cache, one texture per exact pixel
  size; tokens pictured by Scryfall's token cards; `Art::disabled()` in tests),
  `session.rs` also answers for the human where MTGO would (stops, own spell on top of
  the stack, F4/F6 yields: D-054), tests driven headlessly with
  egui_kittest (D-036, D-037). `card-db/src/images.rs` = image/symbol paths + download.
- `crates/xtask` — check-deps.
- Engine extras: `stack.rs` (StackObject), `targeting.rs` (choose + 608.2b legality in one
  place), `frames/cast.rs` (601.2/602.2, and putting triggers on the stack), `frames/resolve.rs`
  (work list; last known information about targets in `TargetInfo`, D-068), `replacement.rs` + `frames/apply.rs` (614–616 pipeline), `triggers.rs` +
  `frames/put_triggers.rs` (603), `frames/check.rs` (117.5/704.3), `effects.rs` (resolved
  continuous effects, shields), `frames/mana.rs` (mana abilities: what a permanent can make, their costs,
  the payment planner; D-066), `players.rs` (rules about players: hand size, land plays,
  hexproof, the top card of the library, playing from other zones; D-070), `testing.rs` (feature `test-support`: scenario builder, D-022).

## Direction (2026-11-09, D-046): every real card, by compiling Forge's scripts
The user's goal is "every non-silver bordered card ever printed, for the most part,
eventually". Forge scripts 33,248 of Scryfall's 33,499 real cards with ~760 top-level
features (184 effect APIs, 131 trigger modes, 105 static modes, 35 replacement events, 243
keywords, 41 cost kinds, a filter language, an expression language). `card_db::forge`
compiles those scripts into `CardDef`s. **Work loop:** run `harness forge-coverage`, take
the blocker that alone stops the most cards, read what it means in `docs/forge/` (and
Forge's Java under `~/.cache/apnap/forge/repo` — sparse-checkout more of it as needed),
extend the vocabulary/engine *generally* (not for one card), add its test, re-run. Read a
`--sample` of compiled cards against their Oracle text after every step: it is how
mis-compilations were found. The 90 hand-scripted cards are the regression set
(`tests/forge_compile.rs`: the compiler must reproduce each of them).

**Coverage on 2026-12-31.** The pinned data has 25,954 of 33,535 real cards
(77.4%), 26,270 of 34,463 Forge scripts (76.2%) and 835 of 864 tokens compiling.
Preconstructed decks cover all 275 slots.

All 4,989 Commander-legal names through EDHREC rank 5,000 in this snapshot
compile and resolve in a combined game catalog. Eleven rank numbers have no
eligible entry. Through rank 6,000 the count is 5,989 of 5,989. Through rank
10,000 the count is 8,996 of 9,988 (90.1%). Use `forge-coverage --verify-ranked
5000` for the combined catalog and `forge-coverage --ranked-list 10000` for blockers.

[Card evidence](docs/coverage.md) reports reproducible plays separately from
compilation. Both seeded plays completed for 8,996 of the 9,988 eligible cards.
24 of those cards passed a named interaction in the report. All 29 named checks
passed across the whole cache. The counts describe this snapshot and only the
specific interactions registered in the report. Keep all three measures distinct.

**Earlier baseline (D-119).** 14,556 of 34,463 scripts compiled (42.2%). From 2026-11-10 the order of work was
EDHREC popularity; since 2026-11-21 (the user, with the top 100 at 100%): family sweeps
of effects that already exist (`forge-coverage --families`, the "alone" column), Sonnet
agents for compiler-only shapes, Opus for rules areas, and one full check per feature
on the agent's side (after it merged main) plus one on main. Measured after D-119: all of
the 100 most played Commander cards compile, 91% of the top 300,
73% of the top 1,000, 48% of the top 5,000
(`forge-coverage --top 0 --ranked`, which joins `edhrec_rank` from the Scryfall bulk file). Precons: `harness coverage --verbose` lists what blocks
the rest. Feature tests live in `crates/harness/tests/forge_features.rs` and, one file per
feature area since D-066, `forge_<area>.rs` next to it (never a program of its own: 1,700 of
them filled the disk; `crates/harness/build.rs` groups them by name, a new file needs no
registration, D-2165): invented cards written
in Forge's format, compiled by `harness::forge_test_catalog` and played (`forge_test_blockers`
for "this must not compile"). Four guards catch compiler holes — keep them: a line that
yields nothing without a named blocker is `unexplained:*`; every compiled card goes through
`card_db::validate` (`invalid:*`); the compiled card is read back against its Oracle text
for words Forge scripts leave out or add (`oracle:*`: "may", "another target", a target
narrowed to "you control", "unless"); and the `forge-Np` soak plays random decks of all of
them. A script found by reading to differ from its card goes into `SCRIPT_DIFFERS` in
`translate.rs` (`script:differs from the card`). A `#` line in a script is a comment, as in
Forge, but only reviewed comment texts are ignored (`forge/comments.rs`, D-078: `HARMLESS`;
`INCOMPLETE` ones block the card; anything else is `comment:unreviewed`). A variable Forge
fills in at run time (`AFLifeLost`) is never read as its placeholder value
(`expr:set by an effect …`, `SET_WHILE_RESOLVING`); `AFLifeLost` right after a life loss is
`Amount::LifeLostThisWay` (D-075).
References written from Forge's sources: `docs/forge/script-format.md` (file format, costs,
filters, `Defined$`, expressions), `effects.md` (every effect API), and
`triggers-statics-replacements-keywords.md`. Read the relevant section before compiling a
feature: Forge's defaults are often not what the key names suggest (flags are tested for
presence, `Defined$ Targeted` means every target of the chain, a trigger that runs an
`AB$` with a cost is "you may pay", triggers without `TriggerZones$` work from any zone).
The following gaps were recorded at D-119. Some have since been addressed,
including day and night, delve, disturb and draw replacements. Check the
current coverage report and `docs/decisions.md` for each specific case.

Open at D-119 were the full generated-text-vs-Oracle round trip (a word-level guard exists),
flip, meld, prepare and specialize cards, Fuse, Aftermath, Rooms, day/night, disturb,
craft, "enters/cast transformed" and "when this transforms" triggers (modal double-faced,
transforming, Adventure, Omen and split cards are built, D-071), "X target creatures", changing a target to a fixed or restricted one (CR 115.7b/c), delve, tap costs inside mana abilities, gaining control for other durations than "until end of turn" or for good, draw and mana replacement effects, effects that change life
loss, memory that outlives a resolution other than a permission to play those cards (D-103; effect objects remembering
cards for other rules, linked abilities per CR 607, delayed triggers that keep remembered cards past their chain), face-down exile and Hideaway, defense, hone, decayed and exalted counters (other named counters are built, D-084; keyword, shield, stun and finality counters, D-101; counters on players, D-096), energy in mana abilities, "pay any amount of {E}", rad and ticket counters, replacement effects about counters "you would put" (who puts them isn't recorded), "as this enters, choose …" other than a creature type or a color (D-076; how a permanent enters is otherwise built, D-067:
`ReplaceWith::EntersTappedUnless…`, the choice asked inside `ApplyFrame` as
`ChoiceKind::AsEnters`), "sacrifice … instead" lands, "lands enter untapped", "exile it
instead. When you do, …", static regeneration and "when it regenerates this way", keywords given to spells that the permanent keeps (CR 400.7b), flash/convoke/improvise given to cards off
the battlefield, power/toughness or control changed off the battlefield (types, colors, keywords and flashback given there are built, D-091), "becomes the target" of something other than the permanent itself, heroic, ward with a choice of costs, read ahead and transforming Sagas, loyalty abilities that add mana, "can be your commander",
and of Forge's "Effect" objects everything but combat rules and "prevent all damage"
(`effects::Lasting`, D-065: no triggers, no characteristic changes, nothing about
players yet). `forge-coverage --families` ranks what is left by kind of feature.

## Current milestone: M4 — IN PROGRESS (started 2026-11-09), on `main` (`m4-wip` merged 2026-11-10)
Decisions: D-034 (precons: Calling All Angels, Wretched Ranks, Reign of Dragons,
Tramplesaurus Rex), D-035 (real-card pipeline; Scryfall data only in the user's cache),
D-037 (card images, mana symbols, proxies, AI pacing), D-038 (subtype selectors; `real-Np`
interim decks), D-040 (combat planned on the table, players in a grid, one main button),
D-041 (card batch 2: mass effects, permanent targets, exile, tokens, attack triggers).
Tokens are named per CR 111.4 ("Zombie Token") and referenced from scripts by `key`.
Order: groundwork (DONE: frozen decklists, `harness fetch-cards`, `harness coverage`,
real-card script format) → egui app (DONE: D-036; mouse-only, save/load/replay; card
images + mana symbols + paced AI turns: D-037; Arena-style combat + table grid: D-040) → cards deck by deck until `harness
coverage` is 100% (IN PROGRESS: 88 of 254 real cards verified; three of the four
commanders (Lathliss, Ghalta, and Giada/Gisa still missing); playable now as the three
`real-Np` decks; batches logged as D-038, D-041..D-045. NEXT,
in order of cards unlocked: costs that need a choice (sacrifice another creature, discard,
pay life) and additional costs on spells, with Treasure/Clue tokens; "may"; damage and combat-damage triggers; hexproof/indestructible/ward; multi-mana
abilities (payment feasibility rework, D-021); graveyard targets; equipment; cycling and
flashback; monarch; the one-off cards. Each card needs a script, a test, and never an
approximation) → precon setups in the app menu, 10,000-game soak.
Real-card scripts hold behaviour only: no Oracle text in them, not even in comments.
Real-card work needs `cargo run -p harness -- fetch-cards` once (network).
Acceptance (spec §13 M4): coverage 100% verified, each card >= 1 test, 10,000 AI 4-player
games clean, the app playable by mouse with a widget per ChoiceKind, save/load/replay in app.

### Future scope (not M4)
The user wants 1v1 Modern, Legacy, Vintage etc. later (D-039): formats are configuration
(GameConfig + per-format deck legality in card-db), never engine forks; don't hard-code
Commander or the precon pool anywhere new.

## Previous milestone: M3 — DONE (2026-11-09).
M3 delivered: combat keywords (first/double strike, trample + deathtouch, lifelink, vigilance,
menace; D-031), Auras + layer-2 control with summoning-sickness tracking (D-029/D-030),
Commander (903: command zone, tax, commander damage, 903.9a SBA choice, 903.9b optional
replacement, color identity + deck validation; D-032), heuristic AI v1 (D-033).
Tests: `rules_m3.rs` (spec's three Commander/800.4 golden cases + keyword/Aura/903 tests),
`ai_m3.rs` (AI never takes avoidable lethal commander damage — property test, mutation-checked;
AI beats random agents), determinism over Commander setups; CI soaks cmd-4p.
M4 starts with: pick four real precons, Scryfall import (card-db, XDG cache), RON scripts for
every card in them, the egui app.

### M2 summary
Layers (613), replacement/prevention (614–616), triggers + LKI (603), state check (704);
decisions D-023–D-028.

### M1 summary
M1 delivered priority/casting/abilities/resolution, 2–8 players with CR 800.4a/j/k, RON
cards via card-db, the scenario builder; decisions D-018–D-022, limits D-021.

### M0 summary
M0 delivered: workspace, CI, ids/zones/GameState, move_object, seeded RNG, step() with
PendingDecision suspension, serde round-trip, harness with random agents; all three M0
acceptance criteria tested (`crates/harness/tests/determinism.rs`).
Known M0 simplifications to remove later: see D-010.
Spec discrepancies already found: see the end of `docs/decisions.md`.
