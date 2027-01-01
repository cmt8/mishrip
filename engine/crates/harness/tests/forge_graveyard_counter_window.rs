//! D-2807. CR 122.3, 400.7, 404.1, 603.2c, 603.4, 603.6c and 603.10.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Test Vale Fox";
const MILL: &str = "Test Vale Mist";
const CURE: &str = "Test Vale Light";
const FALL: &str = "Test Vale Fall";
const WIPE: &str = "Test Vale Storm";
const SEED: &str = "Test Vale Seed";
const WATCH: &str = "Name:Test Vale Fox\nManaCost:0\nTypes:Creature Fox\nPT:5/6\n\
K:etbCounter:M1M1:4\n\
T:Mode$ ChangesZoneAll | ValidCards$ Permanent.YouOwn+!token | Origin$ Any | Destination$ Graveyard | TriggerZones$ Battlefield | IsPresent$ Card.Self+counters_GE1_M1M1 | NoResolvingCheck$ True | Execute$ Pay | TriggerDescription$ Text.\n\
SVar:Pay:DB$ RemoveCounter | Defined$ Self | CounterType$ M1M1 | CounterNum$ 1\nOracle:Whenever one or more permanent cards are put into your graveyard from anywhere while this creature has a counter, remove a counter.";
const SHINE: &str = "Name:Test Vale Light\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Vale Mist\nManaCost:0\nTypes:Instant\nA:SP$ Mill | ValidTgts$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Vale Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const STORM: &str = "Name:Test Vale Storm\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Vale Seed\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_vale_plant | SpellDescription$ Text.\nOracle:Text.";
const PLANT: &str =
    "Name:Test Vale Plant\nManaCost:no cost\nColors:green\nTypes:Creature Plant\nPT:1/1\nOracle:";
const ASH: &str = "Name:Test Vale Ash\nManaCost:0\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Burn | Description$ Text.\nSVar:Burn:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[watch, SHINE, DROP, KILL, STORM, GROW, ASH],
            &[("test_vale_plant", PLANT)],
        ),
        2807,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.library(B, "Forest", 7);
    sc.cards(A, Hand, &[MILL, MILL, CURE, FALL, WIPE, SEED]);
    sc
}
fn enough(s: &Script, id: ObjectId, n: u32) {
    assert_eq!(s.st.object(id).counters_of(K::MinusOne), n);
}
#[test]
fn one_per_group_and_only_the_controllers_graveyard() {
    let mut sc = scene(WATCH);
    sc.library(A, "Forest", 7);
    sc.card(A, Hand, FOX);
    let mut s = Script::new(sc.build());
    s.cast(FOX).pass_all();
    let fox = s.find(A, Battlefield, FOX).unwrap();
    let text = rules_text(s.st.card_def(fox)).join(" ");
    assert!(
        text.contains("while this creature has a -1/-1 counter")
            && text.contains("permanent cards")
            && text.contains("from anywhere"),
        "{text}"
    );
    enough(&s, fox, 4);
    assert_eq!(chars(&s.st, fox).power, Some(1));
    s.cast(MILL)
        .target_player(B)
        .pass_all()
        .keep_graveyard_order();
    assert!(s.st.stack.is_empty());
    s.cast(MILL)
        .target_player(A)
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        enough(g, fox, 3);
        assert_eq!(chars(&g.st, fox).power, Some(2));
    }
    assert_eq!(saved.st.state_hash(), s.st.state_hash());
}
#[test]
fn a_threshold_in_the_event_is_not_rechecked_on_resolution() {
    let watch = WATCH.replace("GE1_M1M1", "GE2_M1M1");
    let mut sc = scene(&watch);
    sc.library(A, "Forest", 7);
    let fox = sc.card(A, Battlefield, FOX);
    sc.counters(fox, K::MinusOne, 2);
    let mut s = Script::new(sc.build());
    s.cast(MILL)
        .target_player(A)
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 1);
    s.cast(CURE).target_object(fox).pass_all();
    enough(&s, fox, 1);
    s.pass_all();
    enough(&s, fox, 0);
    s.cast(MILL)
        .target_player(A)
        .pass_all()
        .keep_graveyard_order();
    assert!(s.st.stack.is_empty());
}
#[test]
fn no_trigger_for_nonpermanent_cards_tokens_or_a_redirected_arrival() {
    for (library, replaced) in [(CURE, false), ("Forest", true)] {
        let mut sc = scene(WATCH);
        sc.library(A, library, 7);
        let fox = sc.card(A, Battlefield, FOX);
        sc.counters(fox, K::MinusOne, 2);
        if replaced {
            sc.card(B, Battlefield, "Test Vale Ash");
        }
        let mut s = Script::new(sc.build());
        s.cast(MILL)
            .target_player(A)
            .pass_all()
            .keep_graveyard_order();
        assert!(s.st.stack.is_empty());
        s.cast(SEED)
            .pass_all()
            .cast(FALL)
            .target("Test Vale Plant")
            .pass_all();
        assert!(s.st.stack.is_empty());
        enough(&s, fox, 2);
    }
}
#[test]
fn battlefield_arrivals_use_the_new_graveyard_card_and_watchers_must_survive() {
    let mut sc = scene(WATCH);
    sc.library(A, "Forest", 7);
    let fox = sc.card(A, Battlefield, FOX);
    sc.counters(fox, K::MinusOne, 2);
    let land = sc.card(A, Battlefield, "Forest");
    sc.card(A, Battlefield, FOX);
    let mut s = Script::new(sc.build());
    s.cast(FALL).target_object(land).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    enough(&s, fox, 1);
    s.cast(WIPE).pass_all().keep_graveyard_order();
    assert!(s.st.stack.is_empty());
}
#[test]
fn unsupported_counter_windows_are_blocked() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for bad in [
        WATCH.replace("GE1_M1M1", "GE0_M1M1"),
        WATCH.replace("GE1_M1M1", "EQ1_M1M1"),
        WATCH.replace(
            "graveyard from anywhere while",
            "graveyard from anywhere, if",
        ),
        WATCH.replace("Origin$ Any", "Origin$ Battlefield"),
        WATCH.replace("ChangesZoneAll", "ChangesZone"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
