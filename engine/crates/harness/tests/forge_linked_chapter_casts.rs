//! D-1623. Saga chapters that exile a group and then spend mana on its spells.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, mana::ManaType::Green,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SONG: &str = "Name:Test Low Songs\nManaCost:0\nTypes:Enchantment Saga\n\
K:Chapter:3:Take,Add,Add\n\
SVar:Take:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | Hidden$ True | Mandatory$ True | DefinedPlayer$ Player | Chooser$ You | ChangeType$ Instant,Sorcery\n\
SVar:Add:DB$ Mana | Produced$ G | Amount$ X | SubAbility$ Read | SpellDescription$ Text.\n\
SVar:Read:DB$ Play | Valid$ Instant.ExiledWithSource,Sorcery.ExiledWithSource | ValidSA$ Spell | ManaConversion$ AnyType->AnyType | ValidZone$ Exile | Optional$ True\n\
SVar:X:Count$CardCounters.LORE\nOracle:Text.";
const PAGE: &str = "Name:Test Extra Page\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ LORE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Sky Drop\nManaCost:U U\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const WIND: &str = "Name:Test Sea Wind\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const VOID: &str = "Name:Test Wild Tide\nManaCost:4 B B\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 7 | SpellDescription$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Torn Page\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SONG, PAGE, DROP, WIND, VOID, CUT], &[]),
        1623,
    );
    for seat in [A, B, C] {
        sc.library(seat, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[
            "Test Low Songs",
            "Test Extra Page",
            "Test Extra Page",
            "Test Torn Page",
            "Test Sea Wind",
        ],
    );
    sc.card(B, Exile, "Test Sea Wind");
    sc.card(C, Graveyard, "Forest");
    sc
}
fn resolve_opening(sc: Scenario) -> (Script, ObjectId) {
    let mut s = Script::new(sc.build());
    s.cast("Test Low Songs").pay().pass_all();
    let saga = s.find(A, Battlefield, "Test Low Songs").unwrap();
    let text = rules_text(s.st.card_def(saga)).join(" ");
    assert!(
        text.contains("exiled with this Saga") && text.contains("mana of any type"),
        "{text}"
    );
    s.pass_all();
    (s, saga)
}
fn advance(s: &mut Script, saga: ObjectId) {
    s.cast("Test Extra Page")
        .target_object(saga)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn choose_one_spell_in_each_graveyard_and_cast_only_a_linked_spell() {
    let mut sc = setup();
    let first = sc.card(A, Graveyard, "Test Sea Wind");
    let other = sc.card(B, Graveyard, "Test Sky Drop");
    sc.card(B, Graveyard, "Test Sea Wind");
    let (mut s, saga) = resolve_opening(sc);
    for chosen in [first, other] {
        if s.has(|_, o| *o == OptionDesc::Card { card: chosen }) {
            assert_eq!(s.who(), A);
            s.pick("exile a spell", |_, o| {
                *o == OptionDesc::Card { card: chosen }
            });
        }
    }
    let ours = s.find(A, Exile, "Test Sea Wind").unwrap();
    let theirs = s.find(B, Exile, "Test Sky Drop").unwrap();
    assert!(s.find(B, Graveyard, "Test Sea Wind").is_some());
    assert!(s.find(C, Graveyard, "Forest").is_some());
    advance(&mut s, saga);
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    assert_eq!(s.options().len(), 2);
    for card in [ours, theirs] {
        assert!(s.options().contains(&OptionDesc::Card { card }));
    }
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.pick("cast a sorcery", |_, o| {
            *o == OptionDesc::Card { card: theirs }
        })
        .pay();
        assert_eq!(game.st.stack.len(), 1);
        assert_eq!(game.st.stack[0].controller, A);
        assert!(
            game.events
                .iter()
                .any(|e| matches!(e,Event::ManaPaid{player:A,mana,..}if mana==&[Green,Green]))
        );
        game.pass_all();
        assert_eq!(game.st.player(A).life, 45);
        assert!(game.find(B, Graveyard, "Test Sky Drop").is_some());
        advance(game, saga);
        game.pass_all();
        assert_eq!(game.options(), [OptionDesc::Card { card: ours }]);
        game.respond(Response::Pick(vec![]));
        assert!(game.find(A, Graveyard, "Test Low Songs").is_some());
        assert_eq!(game.st.player(A).mana_pool.amounts[Green.index()], 3);
        assert!(!game.can_cast("Test Sea Wind"));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn the_cast_is_still_available_if_the_source_leaves_before_resolution() {
    let mut sc = setup();
    sc.card(B, Graveyard, "Test Sky Drop");
    let (mut s, saga) = resolve_opening(sc);
    let card = s.find(B, Exile, "Test Sky Drop").unwrap();
    advance(&mut s, saga);
    s.cast("Test Torn Page")
        .target_object(saga)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Low Songs").is_some());
    s.pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card }]);
}
#[test]
fn a_card_must_still_be_linked_and_affordable() {
    let mut sc = setup();
    sc.card(A, Graveyard, "Test Wild Tide");
    sc.card(B, Graveyard, "Test Sky Drop");
    let (mut s, saga) = resolve_opening(sc);
    let card = s.find(B, Exile, "Test Sky Drop").unwrap();
    engine_core::actions::move_object(
        &mut s.st,
        card,
        Hand,
        engine_core::zones::LibraryPosition::Top,
        None,
    );
    let id = s.find(B, Hand, "Test Sky Drop").unwrap();
    engine_core::actions::move_object(
        &mut s.st,
        id,
        Exile,
        engine_core::zones::LibraryPosition::Top,
        None,
    );
    advance(&mut s, saga);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], 2);
}
#[test]
fn mismatched_links_and_prices_stay_blocked() {
    for bad in [
        SONG.replace("ChangeType$ Instant,Sorcery", "ChangeType$ Creature"),
        SONG.replace("DefinedPlayer$ Player", "DefinedPlayer$ Player.Opponent"),
        SONG.replace("Optional$ True", "Optional$ False"),
        SONG.replace("AnyType->AnyType", "AnyType->AnyColor"),
        SONG.replace("Optional$ True", "Optional$ True | WithoutManaCost$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2358. The life gain looks only at the current exile. The following
// two chapters must use all linked cards still in exile (CR 607.3).
const SAGA:&str="Name:Test Lost Songs
ManaCost:0
Types:Enchantment Saga
K:Chapter:3:Bury,Boost,Back
SVar:Bury:DB$ ChangeZone | ChangeNum$ 1 | ChangeType$ Permanent.YouOwn | Mandatory$ True | Origin$ Graveyard | Destination$ Exile | Hidden$ True | RememberChanged$ True | SubAbility$ Heal
SVar:Heal:DB$ GainLife | Defined$ You | LifeAmount$ Remembered$CardManaCost | SubAbility$ Done
SVar:Done:DB$ Cleanup | ClearRemembered$ True
SVar:Boost:DB$ PutCounter | ValidTgts$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ ExiledWith$CardManaCost
SVar:Back:DB$ ChangeZone | Defined$ Self & ExiledWith | Origin$ Battlefield,Exile | Destination$ Hand
Oracle:II — Put counters on target creature you control.";
const PRISM: &str = "Name:Test Song Prism\nManaCost:0\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const GUIDE: &str =
    "Name:Test Song Guide\nManaCost:2 G\nTypes:Legendary Creature Human\nPT:2/2\nOracle:";
const VASE: &str = "Name:Test Song Vase\nManaCost:X G\nTypes:Artifact\nOracle:";
const LOST: &str = "Test Lost Songs";
const HUMAN: &str = "Test Song Guide";
const ITEM: &str = "Test Song Vase";

fn lost_songs() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SAGA, PAGE, CUT, PRISM, GUIDE, VASE, WIND], &[]),
        2358,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[LOST, "Test Extra Page", "Test Extra Page", "Test Torn Page"],
    );
    sc.card(A, Battlefield, HUMAN);
    sc.card(B, Battlefield, HUMAN);
    sc.card(B, Graveyard, ITEM);
    sc.card(A, Graveyard, "Test Sea Wind");
    sc
}

fn start(sc: Scenario) -> (Script, ObjectId) {
    let mut s = Script::new(sc.build());
    s.cast(LOST).pass_all();
    let saga = s.find(A, Battlefield, LOST).unwrap();
    assert_eq!(s.st.stack.len(), 1);
    (s, saga)
}

fn chapter_two(s: &mut Script, saga: ObjectId, n: u32) {
    let creature = s.find(A, Battlefield, HUMAN).unwrap();
    s.cast("Test Extra Page")
        .target_object(saga)
        .pass_all()
        .target_object(creature)
        .pass_all();
    assert_eq!(
        s.st.object(creature)
            .counters_of(card_model::CounterKind::PlusOne),
        n
    );
}

#[test]
fn copied_opening_chapters_each_gain_life_once_and_share_the_later_links() {
    let mut sc = lost_songs();
    sc.card(A, Battlefield, "Test Song Prism");
    let vase = sc.card(A, Graveyard, ITEM);
    let guide = sc.card(A, Graveyard, HUMAN);
    let (mut s, saga) = start(sc);
    let first = s.st.stack[0].id;
    s.activate("Test Song Prism")
        .target_object(first)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.options().len(), 2);
    s.pick("first exile", |_, o| *o == OptionDesc::Card { card: vase });
    assert_eq!(s.st.player(A).life, 41);
    s.pass_all();
    if s.has(|_, o| *o == OptionDesc::Card { card: guide }) {
        s.pick("second exile", |_, o| {
            *o == OptionDesc::Card { card: guide }
        });
    }
    assert_eq!(s.st.player(A).life, 44);
    assert_eq!(s.st.zones.exile.len(), 2);
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    chapter_two(&mut g, saga, 4);
    advance(&mut g, saga);
    let mut removed = Script::new(load_json(&save_json(&g.st)).unwrap());
    removed
        .cast("Test Torn Page")
        .target_object(saga)
        .pass_all()
        .pass_all();
    assert!(removed.find(A, Graveyard, LOST).is_some());
    g.pass_all();
    assert!(g.find(A, Hand, LOST).is_some());
    for game in [g, removed] {
        assert!(game.find(A, Hand, HUMAN).is_some() && game.find(A, Hand, ITEM).is_some());
        assert!(game.st.zones.exile.is_empty());
    }
}

#[test]
fn a_commander_leaving_exile_counts_for_life_only_and_no_eligible_card_means_zero() {
    for commander in [false, true] {
        let mut sc = lost_songs();
        let cmd = commander.then(|| sc.commander(A, Graveyard, HUMAN));
        let (mut s, saga) = start(sc);
        s.pass_all();
        if let Some(card) = cmd {
            if s.has(|_, o| *o == OptionDesc::Card { card }) {
                s.pick("commander", |_, o| *o == OptionDesc::Card { card });
            }
            assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
            s.pick("return", |_, o| *o == OptionDesc::Accept);
            assert!(s.find(A, Command, HUMAN).is_some());
        }
        assert_eq!(s.st.player(A).life, if commander { 43 } else { 40 });
        chapter_two(&mut s, saga, 0);
        advance(&mut s, saga);
        s.pass_all();
        assert!(s.find(A, Hand, LOST).is_some());
        assert!(s.find(A, Hand, HUMAN).is_none());
    }
}

#[test]
fn reject_unmatched_or_ambiguous_graveyard_chapters() {
    for script in [
        SAGA.replace("Permanent.YouOwn", "Card"),
        SAGA.replace("Creature.YouCtrl", "Creature"),
        SAGA.replace("Bury,Boost,Back", "Bury,Boost,Boost"),
        SAGA.replace("ExiledWith$CardManaCost", "1"),
        SAGA.replace("Self & ExiledWith", "Self"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
