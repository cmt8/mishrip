//! D-602. See docs/rules-notes/d602-group-power.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Copper Orchard";
const ORCHARD: &str = "Name:Test Copper Orchard\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ ChangesZoneAll | ValidCards$ Creature.!token+YouCtrl | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ Bud | TriggerDescription$ Text.\n\
 SVar:Bud:DB$ Token | TokenScript$ test_bud | TokenPower$ Z | TokenToughness$ Z\n\
 SVar:Z:TriggerObjectsCards$CardPower\n\
 Oracle:Whenever one or more nontoken creatures you control die, create a Plant creature token with base power and toughness each equal to the total power of those creatures.";
const TOKENS: [(&str, &str); 2] = [
    (
        "test_bud",
        "Name:Test Young Bud\nManaCost:no cost\nTypes:Creature Plant\nPT:*/*\nOracle:",
    ),
    (
        "test_sprout",
        "Name:Test Sprout\nManaCost:no cost\nTypes:Creature Plant\nPT:5/5\nOracle:",
    ),
];
const BEAR: &str = "Name:Test Hill Bear\nManaCost:3\nTypes:Creature Bear\nPT:3/2\nOracle:";
const SHADE: &str = "Name:Test Mountain Shade\nManaCost:0\nTypes:Creature Shade\nPT:-1/2\nOracle:";
const GROW: &str = "Name:Test Strong Roots\nManaCost:0\nTypes:Sorcery\nA:SP$ Token | TokenScript$ test_sprout | SpellDescription$ Text.\nOracle:Text.";
const DESTROY: &str = "Name:Test Frost\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Fading\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, BEAR, SHADE, GROW, DESTROY, EXILE], &TOKENS),
        602,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Frost", "Test Strong Roots", "Test Fading"]);
    sc
}
fn check(s: &Script, power: i32) {
    let id = s.find(A, Battlefield, "Test Young Bud").unwrap();
    let c = chars(&s.st, id);
    assert_eq!((c.power, c.toughness), (Some(power), Some(power)));
}
#[test]
fn filtered_deaths_use_signed_last_known_power_and_keep_their_count() {
    let mut sc = scene(ORCHARD);
    let bear = sc.card(A, Battlefield, "Test Hill Bear");
    sc.counters(bear, CounterKind::PlusOne, 2);
    sc.card(A, Battlefield, "Test Mountain Shade");
    sc.card(B, Battlefield, "Test Mountain Shade");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("one or more") && text.contains("total power of those creatures"),
        "{text}"
    );
    s.cast("Test Strong Roots")
        .pass_all()
        .cast("Test Frost")
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].facts.amount, 2);
    assert_eq!(s.st.stack[0].facts.dying_group_power, Some(4));
    s.cast("Test Fading").target("Test Hill Bear").pass_all();
    assert!(s.find(A, Exile, "Test Hill Bear").is_some());
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        check(g, 4);
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_source_that_dies_with_the_group_includes_itself() {
    let mut sc = scene(&ORCHARD.replace("Types:Artifact", "Types:Artifact Creature Plant\nPT:2/1"));
    sc.card(A, Battlefield, "Test Hill Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Frost")
        .pass_all()
        .keep_graveyard_order()
        .pass_all();
    check(&s, 5);
}
#[test]
fn a_nonpositive_total_creates_a_zero_size_token_before_state_based_actions() {
    let mut sc = scene(ORCHARD);
    sc.card(A, Battlefield, "Test Mountain Shade");
    let mut s = Script::new(sc.build());
    s.cast("Test Frost").pass_all();
    assert_eq!(s.st.stack[0].facts.dying_group_power, Some(0));
    s.pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::TokenCreated { .. })), 1);
    assert!(s.find(A, Battlefield, "Test Young Bud").is_none());
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_wrong_events_and_unbound_aggregates() {
    let tokens = TOKENS.map(|(key, script)| (key.to_string(), script.to_string()));
    for bad in [
        ORCHARD.replace(
            "TriggerObjectsCards$CardPower",
            "TriggerObjectsCards$CardToughness",
        ),
        ORCHARD.replace("Destination$ Graveyard", "Destination$ Exile"),
        ORCHARD.replace("Creature.!token+YouCtrl", "Artifact.YouCtrl"),
        ORCHARD
            .replace("ChangesZoneAll", "ChangesZone")
            .replace("ValidCards$", "ValidCard$"),
    ] {
        let lib = card_db::forge::Library::build(&[("bad".into(), bad.clone())], &tokens, None);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
