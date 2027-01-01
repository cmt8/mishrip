//! Shapes of Forge's `ChangeZone` / `ChangeZoneAll` (decisions.md D-116): what the compiler
//! reads of an effect that moves cards between zones. Invented cards in Forge's script format,
//! compiled the way real ones are, then played. Rules text: docs/rules-notes/d116-zone-moves.md.

use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn creature(name: &str, cost: &str, types: &str, pt: &str, rest: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:Creature {types}\nPT:{pt}\n{rest}\nOracle:Text.")
}

fn spell(name: &str, cost: &str, kind: &str, rest: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{kind}\n{rest}\nOracle:Text.")
}

/// The same, with Oracle text of its own (the compiler reads some words back).
fn spell_saying(name: &str, cost: &str, kind: &str, rest: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{kind}\n{rest}\nOracle:{oracle}")
}

fn build(cards: &[String], setup: impl FnOnce(&mut Scenario)) -> Script {
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        31,
    );
    setup(&mut sc);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    Script::new(sc.build())
}

fn on_battlefield(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.name(id) == name)
        .collect()
}

fn text_of(card: &str) -> String {
    let cat = forge_test_catalog(&[card], &[]);
    let name = card.lines().next().unwrap().trim_start_matches("Name:");
    let id = cat.find(name).unwrap();
    card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t))).join(" ")
}

/// Everyone passes until the stack is empty again.
fn settle(s: &mut Script) {
    for _ in 0..20 {
        s.pass_all();
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty");
}

fn counters_on(s: &Script, id: ObjectId, kind: card_model::CounterKind) -> u32 {
    s.st.object(id).counters.get(&kind).copied().unwrap_or(0)
}

fn ox() -> String {
    creature("Test Ox", "2 G", "Ox", "3/3", "")
}

fn bear() -> String {
    creature("Test Bear", "1 G", "Bear", "2/2", "")
}

// ---------------------------------------------------------------------------------------
// 1. WithCountersType$: the card enters WITH the counters

// CR 122.6 (2026-11-06): "... counters being put on an object ... also [refers] to an object
// that's given counters as it enters the battlefield" (122.6a: the controller puts them). The
// permanent never exists without them, so no `CountersPut` event follows its arrival.
const RAISE: &str = "A:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | WithCountersType$ M1M1 | SpellDescription$ Text.";

fn raise() -> String {
    spell_saying(
        "Test Raise Weakened",
        "1 B",
        "Sorcery",
        RAISE,
        "Return target creature card from your graveyard to the battlefield with a -1/-1 counter on it.",
    )
}

#[test]
fn a_returned_card_enters_with_its_counter_not_after() {
    let mut s = build(&[raise(), bear()], |sc| {
        sc.card(P0, Zone::Graveyard, "Test Bear");
        sc.card(P0, Zone::Hand, "Test Raise Weakened");
        sc.cards(P0, Zone::Battlefield, &["Swamp", "Swamp"]);
    });
    s.cast("Test Raise Weakened").target("Test Bear").pay();
    settle(&mut s);
    let bears = on_battlefield(&s, "Test Bear");
    assert_eq!(bears.len(), 1);
    assert_eq!(
        counters_on(&s, bears[0], card_model::CounterKind::MinusOne),
        1
    );
    assert_eq!(chars(&s.st, bears[0]).power, Some(1));
    // It entered with the counter: nothing was "put" on it afterwards.
    assert_eq!(
        s.count(|e| matches!(e, Event::CountersPut { .. })),
        0,
        "counters it enters with are not put on it"
    );
}

#[test]
fn the_text_of_a_return_with_a_counter() {
    let t = text_of(&raise());
    assert!(
        t.contains("onto the battlefield with a -1/-1 counter on it"),
        "{t}"
    );
}

// CR 122.6, 614.1a: counters it enters with are counters being put on a permanent — a
// doubler for the player's counters applies to them.
#[test]
fn a_doubler_applies_to_the_counters_it_enters_with() {
    let twice = spell(
        "Test Counter Twice",
        "2",
        "Enchantment",
        "R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ValidCounterType$ M1M1 | ReplaceWith$ Repl | Description$ Text.\n\
         SVar:Repl:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
         SVar:X:ReplaceCount$CounterNum/Twice",
    );
    let mut s = build(&[raise(), ox(), twice], |sc| {
        sc.card(P0, Zone::Graveyard, "Test Ox");
        sc.card(P0, Zone::Hand, "Test Raise Weakened");
        sc.cards(
            P0,
            Zone::Battlefield,
            &["Swamp", "Swamp", "Test Counter Twice"],
        );
    });
    s.cast("Test Raise Weakened")
        .target("Test Ox")
        .pay()
        .pass_all();
    while s.kind() == ChoiceKind::ChooseReplacement {
        s.respond(Response::Pick(vec![0]));
    }
    settle(&mut s);
    let bears = on_battlefield(&s, "Test Ox");
    assert_eq!(bears.len(), 1, "{:?}", s.kind());
    assert_eq!(
        counters_on(&s, bears[0], card_model::CounterKind::MinusOne),
        2
    );
}

// "Exile target creature you control, then return that card to the battlefield under its
// owner's control with a +1/+1 counter on it" (the card is a new object: no old counters).
#[test]
fn exile_then_return_with_a_counter() {
    let flicker = spell_saying(
        "Test Flicker Grow",
        "W",
        "Instant",
        "A:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ DBReturn | SpellDescription$ Text.\n\
         SVar:DBReturn:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | WithCountersType$ P1P1 | SubAbility$ DBCleanup\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "Exile target creature you control, then return that card to the battlefield under its owner's control with a +1/+1 counter on it.",
    );
    let mut s = build(&[flicker, bear()], |sc| {
        sc.cards(P0, Zone::Battlefield, &["Test Bear", "Plains"]);
        sc.card(P0, Zone::Hand, "Test Flicker Grow");
    });
    s.cast("Test Flicker Grow").target("Test Bear").pay();
    settle(&mut s);
    let bears = on_battlefield(&s, "Test Bear");
    assert_eq!(bears.len(), 1);
    assert_eq!(
        counters_on(&s, bears[0], card_model::CounterKind::PlusOne),
        1
    );
    assert_eq!(chars(&s.st, bears[0]).power, Some(3));
    assert_eq!(s.count(|e| matches!(e, Event::CountersPut { .. })), 0);
}

// Counters put on a card after it moved anywhere else are not "enters with": not compiled.
#[test]
fn counters_for_other_destinations_stay_blocked() {
    let c = spell(
        "Test Hand Counters",
        "1",
        "Sorcery",
        "A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | WithCountersType$ P1P1 | SpellDescription$ Text.",
    );
    let blockers = forge_test_blockers(&c);
    assert!(
        blockers.iter().any(|b| b.contains("WithCountersType")),
        "{blockers:?}"
    );
}

// ---------------------------------------------------------------------------------------
// 2. TargetsWithDefinedController$ TriggeredCardController: the graveyard of the card that
// triggered the ability — for the ability's own source, its controller's ("your graveyard").

fn retriever() -> String {
    spell_saying(
        "Test Retriever",
        "2",
        "Artifact Creature Construct",
        "PT:1/1\n\
         T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ TrigChange | TriggerDescription$ Text.\n\
         SVar:TrigChange:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Artifact.Other | TargetsWithDefinedController$ TriggeredCardController",
        "When Test Retriever dies, return another target artifact card from your graveyard to your hand.",
    )
}

fn gizmo() -> String {
    spell("Test Gizmo", "1", "Artifact", "")
}

fn doom() -> String {
    spell(
        "Test Smiting",
        "B",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.",
    )
}

// CR 603.3a, 109.4 (2026-11-06): the ability's controller is the one who controlled its
// source; "your graveyard" is theirs. A card in an opponent's graveyard is not a target.
#[test]
fn only_the_controllers_graveyard_is_offered() {
    let mut s = build(&[retriever(), gizmo(), doom()], |sc| {
        sc.cards(P0, Zone::Battlefield, &["Test Retriever", "Swamp"]);
        sc.card(P0, Zone::Hand, "Test Smiting");
        sc.card(P0, Zone::Graveyard, "Test Gizmo");
        sc.card(P1, Zone::Graveyard, "Test Gizmo");
    });
    s.cast("Test Smiting")
        .target("Test Retriever")
        .pay()
        .pass_all();
    // The trigger's target: exactly one artifact card (ours) is offered.
    let targets: Vec<ObjectId> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: engine_core::stack::Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .filter(|id| s.st.object(*id).zone == Zone::Graveyard && s.name(*id) == "Test Gizmo")
        .collect();
    assert_eq!(targets.len(), 1, "{:?}", s.options());
    assert_eq!(s.st.object(targets[0]).owner, P0);
}

#[test]
fn the_text_of_a_card_from_your_graveyard() {
    let t = text_of(&retriever());
    assert!(
        t.contains("return another target artifact card from your graveyard to its owner's hand"),
        "{t}"
    );
}

// Another player's card is not named by this parameter alone: not compiled.
#[test]
fn the_controller_of_another_card_stays_blocked() {
    let c = creature(
        "Test Watcher",
        "2",
        "Spirit",
        "1/1",
        "T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ TrigChange | TriggerDescription$ Text.\n\
         SVar:TrigChange:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature | TargetsWithDefinedController$ TriggeredCardController",
    );
    let blockers = forge_test_blockers(&c);
    assert!(
        blockers
            .iter()
            .any(|b| b.contains("TargetsWithDefinedController")),
        "{blockers:?}"
    );
}

// D-978. Graveyard targets share one owner. A controller
// relation among battlefield targets requires a different rule.
#[test]
fn one_graveyard_is_a_constraint_on_the_whole_target_group() {
    let c = spell(
        "Test Decay",
        "1 B",
        "Sorcery",
        "A:SP$ ChangeZone | TargetMin$ 0 | TargetMax$ 3 | TargetsWithSameController$ True | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.",
    );
    let mut s = build(std::slice::from_ref(&c), |sc| {
        sc.card(P0, Zone::Hand, "Test Decay");
        sc.cards(P0, Zone::Battlefield, &["Swamp"; 2]);
        sc.cards(P1, Zone::Graveyard, &["Island", "Plains", "Mountain"]);
        sc.card(P0, Zone::Graveyard, "Forest");
    });
    s.cast("Test Decay");
    assert_eq!(s.options().len(), 4);
    s.target("Mountain");
    assert_eq!(s.options().len(), 2);
    s.target("Plains").target("Island").pay().pass_all();
    assert_eq!(s.st.zones.exile.len(), 3);
    assert!(s.find(P0, Zone::Graveyard, "Forest").is_some());

    let blockers = forge_test_blockers(&c.replace("Origin$ Graveyard", "Origin$ Battlefield"));
    assert!(
        blockers
            .iter()
            .any(|b| b.contains("TargetsWithSameController")),
        "{blockers:?}"
    );
}

// ---------------------------------------------------------------------------------------
// 3. Transformed$ True

const GRUB: &str = "Name:Test Grub\n\
    ManaCost:B\n\
    Types:Creature Insect\n\
    PT:1/1\n\
    A:AB$ ChangeZone | Cost$ 2 | Origin$ Graveyard | Destination$ Battlefield | ActivationZone$ Graveyard | SorcerySpeed$ True | Transformed$ True | SpellDescription$ Return NICKNAME from your graveyard to the battlefield transformed. Activate only as a sorcery.\n\
    AlternateMode:DoubleFaced\n\
    Oracle:{2}: Return Test Grub from your graveyard to the battlefield transformed. Activate only as a sorcery.\n\
    \n\
    ALTERNATE\n\
    \n\
    Name:Test Moth\n\
    ManaCost:no cost\n\
    Colors:black\n\
    Types:Creature Insect\n\
    PT:4/4\n\
    K:Flying\n\
    Oracle:Flying";

fn battlefield_named(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| chars(&s.st, id).name == name)
        .collect()
}

fn plain_scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 31);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc
}

// CR 712.11a (2026-11-06): a double-faced card put onto the battlefield transformed enters
// with its back face up.
#[test]
fn a_double_faced_card_returns_with_its_back_face_up() {
    let mut sc = plain_scenario(&[GRUB]);
    sc.card(P0, Zone::Graveyard, "Test Grub");
    sc.cards(P0, Zone::Battlefield, &["Swamp", "Swamp"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Grub").pay();
    settle(&mut s);
    let moths = battlefield_named(&s, "Test Moth");
    assert_eq!(moths.len(), 1);
    assert_eq!(s.st.object(moths[0]).face, 1);
    assert_eq!(chars(&s.st, moths[0]).power, Some(4));
}

// "Exile this creature, then return it to the battlefield transformed under your control":
// the noted card comes back as a new object with its back face up.
const SHIFTER: &str = "Name:Test Shifter\n\
    ManaCost:W\n\
    Types:Creature Human\n\
    PT:1/1\n\
    A:AB$ ChangeZone | Cost$ 1 | Origin$ Battlefield | Destination$ Exile | Defined$ Self | RememberChanged$ True | SubAbility$ DBReturn | SpellDescription$ Exile this creature, then return it to the battlefield transformed under your control.\n\
    SVar:DBReturn:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | GainControl$ True | SubAbility$ DBCleanup\n\
    SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True\n\
    AlternateMode:DoubleFaced\n\
    Oracle:{1}: Exile Test Shifter, then return it to the battlefield transformed under your control.\n\
    \n\
    ALTERNATE\n\
    \n\
    Name:Test Wolf\n\
    ManaCost:no cost\n\
    Colors:green\n\
    Types:Creature Wolf\n\
    PT:3/3\n\
    Oracle:Text.";

#[test]
fn exile_then_return_transformed() {
    let mut sc = plain_scenario(&[SHIFTER]);
    sc.cards(P0, Zone::Battlefield, &["Test Shifter", "Plains"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Shifter").pay();
    settle(&mut s);
    let wolves = battlefield_named(&s, "Test Wolf");
    assert_eq!(wolves.len(), 1, "{:?}", s.kind());
    assert_eq!(chars(&s.st, wolves[0]).power, Some(3));
}

// CR 712.11a: "If a player is instructed to put a card that isn't a double-faced card onto
// the battlefield transformed, that card stays in its current zone."
#[test]
fn a_card_that_is_not_double_faced_stays_where_it_is() {
    let raise = spell_saying(
        "Test Raise Changed",
        "1 B",
        "Sorcery",
        "A:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | Transformed$ True | SpellDescription$ Text.",
        "Return target creature card from your graveyard to the battlefield transformed.",
    );
    let bear = bear();
    let mut sc = plain_scenario(&[&raise, &bear, GRUB]);
    sc.cards(P0, Zone::Graveyard, &["Test Bear", "Test Grub"]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Raise Changed", "Test Raise Changed"],
    );
    sc.cards(P0, Zone::Battlefield, &["Swamp", "Swamp", "Swamp", "Swamp"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Raise Changed").target("Test Bear").pay();
    settle(&mut s);
    assert!(on_battlefield(&s, "Test Bear").is_empty());
    assert!(
        s.find(P0, Zone::Graveyard, "Test Bear").is_some(),
        "stays in the graveyard"
    );
    s.cast("Test Raise Changed").target("Test Grub").pay();
    settle(&mut s);
    assert_eq!(battlefield_named(&s, "Test Moth").len(), 1);
}

#[test]
fn the_text_of_a_transformed_return() {
    let t = text_of(GRUB);
    assert!(t.contains("transformed"), "{t}");
}

// ---------------------------------------------------------------------------------------
// 4. Cards chosen out of a hidden zone

fn rift() -> String {
    spell_saying(
        "Test Mind Rift",
        "1 B",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Hand | Destination$ Exile | ValidTgts$ Opponent | Chooser$ Targeted | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True | Hidden$ True | SpellDescription$ Text.",
        "Target opponent exiles a card from their hand.",
    )
}

// "Target opponent exiles a card from their hand": the opponent chooses which, from their
// own hand (CR 608.2d: the player the instruction tells makes the choice); the caster
// never sees the hand; the card is exiled face up.
#[test]
fn the_target_opponent_chooses_the_card_from_their_own_hand() {
    let mut s = build(&[rift(), bear(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Mind Rift");
        sc.cards(P0, Zone::Battlefield, &["Swamp", "Swamp"]);
        sc.cards(P1, Zone::Hand, &["Test Bear", "Test Ox"]);
    });
    s.cast("Test Mind Rift").target_player(P1).pay().pass_all();
    assert_eq!(s.who(), P1, "the opponent decides");
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 2);
    s.pick(
        "the Ox",
        |s, o| matches!(o, OptionDesc::Card { card } if s.name(*card) == "Test Ox"),
    );
    settle(&mut s);
    assert!(s.find(P1, Zone::Exile, "Test Ox").is_some());
    assert!(s.find(P1, Zone::Hand, "Test Bear").is_some());
}

#[test]
fn the_text_of_a_card_exiled_from_a_hand() {
    let t = text_of(&rift());
    assert!(t.to_lowercase().contains("exile"), "{t}");
}

// "Target opponent reveals their hand. You choose a nonland card from it": the caster
// chooses from another player's hand — a different chooser than the owner: not built.
#[test]
fn the_caster_choosing_from_another_hand_stays_blocked() {
    let c = spell(
        "Test Peek Theft",
        "1 B",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Hand | Destination$ Exile | DefinedPlayer$ Targeted | ValidTgts$ Opponent | Chooser$ You | ChangeType$ Card.nonLand | ChangeNum$ 1 | Mandatory$ True | SpellDescription$ Text.",
    );
    let blockers = forge_test_blockers(&c);
    assert!(!blockers.is_empty(), "{blockers:?}");
}

// Several cards: "target opponent exiles two cards from their hand" (ChangeNum$ 2): the
// opponent picks exactly two.
#[test]
fn the_target_opponent_exiles_two_cards() {
    let two = spell_saying(
        "Test Double Rift",
        "2 B",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Hand | Destination$ Exile | DefinedPlayer$ Targeted | ValidTgts$ Opponent | Chooser$ Targeted | ChangeType$ Card | ChangeNum$ 2 | IsCurse$ True | Mandatory$ True | SpellDescription$ Text.",
        "Target opponent exiles two cards from their hand.",
    );
    let mut s = build(&[two, bear(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Double Rift");
        sc.cards(P0, Zone::Battlefield, &["Swamp", "Swamp", "Swamp"]);
        sc.cards(P1, Zone::Hand, &["Test Bear", "Test Ox", "Test Bear"]);
    });
    s.cast("Test Double Rift")
        .target_player(P1)
        .pay()
        .pass_all();
    assert_eq!(s.who(), P1);
    s.respond(Response::Pick(vec![0, 1]));
    settle(&mut s);
    assert_eq!(s.st.zones.list(Zone::Exile, P1).len(), 2);
    assert_eq!(s.st.zones.list(Zone::Hand, P1).len(), 1);
}

// "Target opponent puts a card from their hand on top of their library": the same choice,
// to the top of that library.
#[test]
fn the_target_opponent_puts_a_card_on_top_of_their_library() {
    let c = spell_saying(
        "Test Rats Rift",
        "1 B",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Hand | Destination$ Library | LibraryPosition$ 0 | ValidTgts$ Opponent | Chooser$ Targeted | Mandatory$ True | ChangeType$ Card | ChangeNum$ 1 | IsCurse$ True | SpellDescription$ Text.",
        "Target opponent puts a card from their hand on top of their library.",
    );
    let mut s = build(&[c, bear(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Rats Rift");
        sc.cards(P0, Zone::Battlefield, &["Swamp", "Swamp"]);
        sc.cards(P1, Zone::Hand, &["Test Bear", "Test Ox"]);
    });
    s.cast("Test Rats Rift").target_player(P1).pay().pass_all();
    assert_eq!(s.who(), P1);
    s.pick(
        "the Bear",
        |s, o| matches!(o, OptionDesc::Card { card } if s.name(*card) == "Test Bear"),
    );
    settle(&mut s);
    let lib = s.st.zones.list(Zone::Library, P1);
    assert_eq!(s.name(*lib.last().unwrap()), "Test Bear", "on top");
    assert_eq!(s.st.zones.list(Zone::Hand, P1).len(), 1);
}

// "Target player searches their library for a basic land card, puts it onto the battlefield
// tapped, then shuffles": the target is the searcher and the owner of the card.
#[test]
fn a_targeted_player_searches_their_own_library() {
    let c = spell_saying(
        "Test Gift of Earth",
        "1 G",
        "Sorcery",
        "A:SP$ ChangeZone | ValidTgts$ Player | Origin$ Library | Destination$ Battlefield | Tapped$ True | ChangeType$ Land.Basic | ChangeTypeDesc$ basic land | Chooser$ Targeted | SpellDescription$ Text.",
        "Target player searches their library for a basic land card, puts it onto the battlefield tapped, then shuffles.",
    );
    let mut s = build(&[c], |sc| {
        sc.card(P0, Zone::Hand, "Test Gift of Earth");
        sc.cards(P0, Zone::Battlefield, &["Forest", "Forest"]);
    });
    s.cast("Test Gift of Earth")
        .target_player(P1)
        .pay()
        .pass_all();
    assert_eq!(s.who(), P1, "the target searches");
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    s.respond(Response::Pick(vec![0]));
    settle(&mut s);
    let lands: Vec<ObjectId> = on_battlefield(&s, "Forest")
        .into_iter()
        .filter(|&id| s.st.object(id).owner == P1)
        .collect();
    assert_eq!(lands.len(), 1);
    assert!(s.st.object(lands[0]).tapped);
    assert!(s.count(|e| matches!(e, Event::Shuffled { player } if *player == P1)) >= 1);
}

// ---------------------------------------------------------------------------------------
// 5. Mandatory$, Optional$, LibraryPosition$

// "Return target creature card from your graveyard to your hand" with `Mandatory$ True`:
// what a target is anyway.
#[test]
fn mandatory_on_a_targeted_move_changes_nothing() {
    let c = spell_saying(
        "Test Recollect",
        "1 B",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | Mandatory$ True | ValidTgts$ Creature.YouOwn | TgtPrompt$ Select target creature card in your graveyard | SpellDescription$ Text.",
        "Return target creature card from your graveyard to your hand.",
    );
    let mut s = build(&[c, bear()], |sc| {
        sc.card(P0, Zone::Hand, "Test Recollect");
        sc.card(P0, Zone::Graveyard, "Test Bear");
        sc.cards(P0, Zone::Battlefield, &["Swamp", "Swamp"]);
    });
    s.cast("Test Recollect").target("Test Bear").pay();
    settle(&mut s);
    assert!(s.find(P0, Zone::Hand, "Test Bear").is_some());
}

// "You may return up to one target creature card from your graveyard to your hand"
// (`Optional$`): the controller decides as it resolves.
#[test]
fn an_optional_move_is_a_may() {
    for accept in [true, false] {
        let c = spell_saying(
            "Test Maybe Recall",
            "1 B",
            "Sorcery",
            "A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | Optional$ True | ValidTgts$ Creature.YouOwn | TgtPrompt$ Select target creature card in your graveyard | SpellDescription$ Text.",
            "You may return target creature card from your graveyard to your hand.",
        );
        let mut s = build(&[c, bear()], |sc| {
            sc.card(P0, Zone::Hand, "Test Maybe Recall");
            sc.card(P0, Zone::Graveyard, "Test Bear");
            sc.cards(P0, Zone::Battlefield, &["Swamp", "Swamp"]);
        });
        s.cast("Test Maybe Recall")
            .target("Test Bear")
            .pay()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        let answer = if accept {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        };
        s.pick("may", |_, o| *o == answer);
        settle(&mut s);
        assert_eq!(
            s.find(P0, Zone::Hand, "Test Bear").is_some(),
            accept,
            "accept {accept}"
        );
    }
}

// CR 401.7 (2026-11-06): "If an effect causes a player to put a card into a library 'Nth
// from the top,' and that library has fewer than N cards in it, the player puts that card on
// the bottom of that library." Forge's `LibraryPosition$ 1` is the second card from the top.
fn second_from_top() -> String {
    spell_saying(
        "Test Bury Second",
        "2 U",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Library | ValidTgts$ Creature | LibraryPosition$ 1 | SpellDescription$ Text.",
        "Put target creature into its owner's library second from the top.",
    )
}

#[test]
fn a_creature_goes_second_from_the_top_of_its_owners_library() {
    let mut s = build(&[second_from_top(), bear()], |sc| {
        sc.card(P0, Zone::Hand, "Test Bury Second");
        sc.cards(P0, Zone::Battlefield, &["Island", "Island", "Island"]);
        sc.card(P1, Zone::Battlefield, "Test Bear");
    });
    s.cast("Test Bury Second").target("Test Bear").pay();
    settle(&mut s);
    let lib = s.st.zones.list(Zone::Library, P1);
    assert_eq!(lib.len(), 21);
    assert_eq!(s.name(lib[lib.len() - 2]), "Test Bear");
    assert_ne!(s.name(*lib.last().unwrap()), "Test Bear");
    assert!(on_battlefield(&s, "Test Bear").is_empty());
}

#[test]
fn a_library_with_fewer_cards_takes_it_on_the_bottom() {
    let mut sc = plain_scenario(&[&second_from_top(), &bear()]);
    // (plain_scenario puts 20 cards in each library: empty P1's.)
    sc.card(P0, Zone::Hand, "Test Bury Second");
    sc.cards(P0, Zone::Battlefield, &["Island", "Island", "Island"]);
    sc.card(P1, Zone::Battlefield, "Test Bear");
    let mut st = sc.build();
    let theirs: Vec<ObjectId> = st.zones.list(Zone::Library, P1).to_vec();
    for id in theirs {
        engine_core::actions::move_object(
            &mut st,
            id,
            Zone::Graveyard,
            engine_core::zones::LibraryPosition::Top,
            None,
        );
    }
    let mut s = Script::new(st);
    s.cast("Test Bury Second").target("Test Bear").pay();
    settle(&mut s);
    assert_eq!(s.st.zones.list(Zone::Library, P1).len(), 1);
    assert_eq!(s.name(s.st.zones.list(Zone::Library, P1)[0]), "Test Bear");
}

#[test]
fn the_text_of_a_second_from_the_top() {
    let t = text_of(&second_from_top());
    assert!(t.contains("second from the top"), "{t}");
}

// ---------------------------------------------------------------------------------------
// 6. ChangeZoneAll

// "Return all nonland permanents target player controls to their owner's hand": the
// target's permanents only, each to its owner's hand.
#[test]
fn all_the_permanents_a_target_player_controls_return() {
    let c = spell_saying(
        "Test Rebuke Wave",
        "3 U",
        "Instant",
        "A:SP$ ChangeZoneAll | ValidTgts$ Player | ChangeType$ Permanent.nonLand | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.",
        "Return all nonland permanents target player controls to their owner's hand.",
    );
    let mut s = build(&[c, bear(), ox()], |sc| {
        sc.card(P0, Zone::Hand, "Test Rebuke Wave");
        sc.cards(
            P0,
            Zone::Battlefield,
            &["Island", "Island", "Island", "Island", "Test Bear"],
        );
        sc.cards(P1, Zone::Battlefield, &["Test Ox", "Test Bear", "Forest"]);
    });
    s.cast("Test Rebuke Wave").target_player(P1).pay();
    settle(&mut s);
    assert_eq!(on_battlefield(&s, "Test Ox").len(), 0);
    assert_eq!(on_battlefield(&s, "Test Bear").len(), 1, "only P0's stays");
    assert_eq!(s.st.zones.list(Zone::Hand, P1).len(), 2);
    assert_eq!(on_battlefield(&s, "Forest").len(), 1, "lands stay");
}

// ---------------------------------------------------------------------------------------
// 5 (cont.). ThisDefinedAndTgts$ Self, TgtZone$

// "{T}: Return this creature and another target creature to their owners' hands."
#[test]
fn this_card_and_its_target_move_together() {
    let wiz = creature(
        "Test Twin Wizard",
        "2 U",
        "Wizard",
        "1/1",
        "A:AB$ ChangeZone | Cost$ 1 | ThisDefinedAndTgts$ Self | ValidTgts$ Creature.Other | TgtPrompt$ Select another target creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.",
    )
    .replace(
        "Oracle:Text.",
        "Oracle:{1}: Return Test Twin Wizard and another target creature to their owners' hands.",
    );
    let mut s = build(&[wiz, bear()], |sc| {
        sc.cards(P0, Zone::Battlefield, &["Test Twin Wizard", "Island"]);
        sc.card(P1, Zone::Battlefield, "Test Bear");
    });
    s.activate("Test Twin Wizard").target("Test Bear").pay();
    settle(&mut s);
    assert!(on_battlefield(&s, "Test Twin Wizard").is_empty());
    assert!(on_battlefield(&s, "Test Bear").is_empty());
    assert!(s.find(P0, Zone::Hand, "Test Twin Wizard").is_some());
    assert!(s.find(P1, Zone::Hand, "Test Bear").is_some());
}

// `TgtZone$ Battlefield` with `Origin$ Battlefield` says what is assumed anyway; another
// zone (the stack) is not compiled.
#[test]
fn a_target_zone_that_is_the_origin_changes_nothing() {
    let same = spell_saying(
        "Test Zone Bounce",
        "1 U",
        "Instant",
        "A:SP$ ChangeZone | ValidTgts$ Permanent.nonLand | TgtZone$ Battlefield | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.",
        "Return target nonland permanent to its owner's hand.",
    );
    let mut s = build(&[same, bear()], |sc| {
        sc.card(P0, Zone::Hand, "Test Zone Bounce");
        sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
        sc.card(P1, Zone::Battlefield, "Test Bear");
    });
    s.cast("Test Zone Bounce").target("Test Bear").pay();
    settle(&mut s);
    assert!(s.find(P1, Zone::Hand, "Test Bear").is_some());
    let stack = spell(
        "Test Stack Bounce",
        "1 U",
        "Instant",
        "A:SP$ ChangeZone | ValidTgts$ Card | TgtZone$ Stack,Battlefield | Origin$ Battlefield,Stack | Destination$ Hand | SpellDescription$ Text.",
    );
    let blockers = forge_test_blockers(&stack);
    assert!(
        !blockers.is_empty(),
        "a mixed-zone target needs explicit alternatives"
    );
}

#[allow(dead_code)]
fn unused(_: ChoiceKind, _: Response, _: PlayerId) {
    let _ = P1;
}
