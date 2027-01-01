//! D-2496. CR 108.4a, 113.6m, 400.7, 603.2c and 701.34a.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const YAK: &str = "Test Meadow Yak";
const SUN: &str = "Test Meadow Sun";
const WATCH: &str = "Name:Test Meadow Yak\nManaCost:2 G\nTypes:Creature Ox\nPT:2/3\n\
T:Mode$ Proliferate | ValidPlayer$ You | Execute$ Lift | TriggerZones$ Graveyard | IsPresent$ Card.StrictlySelf | PresentZone$ Graveyard | PresentPlayer$ You | TriggerDescription$ Text.\n\
SVar:Lift:DB$ ChangeZone | Defined$ Self | Origin$ Graveyard | Destination$ Hand\nOracle:When you proliferate, return this card from your graveyard to your hand.";
const GROW: &str = "Name:Test Meadow Sun\nManaCost:0\nTypes:Instant\nA:SP$ Proliferate | Amount$ 2 | SpellDescription$ Text.\nOracle:Proliferate twice.";
const RAISE: &str = "Name:Test Meadow Rise\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Meadow Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[WATCH, GROW, RAISE, KILL], &[]),
        2496,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Plains", 8);
    }
    sc.card(A, Hand, SUN);
    sc
}
fn grow(s: &mut Script) {
    s.cast(SUN).pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 2);
}
#[test]
fn two_empty_proliferations_return_only_the_owners_graveyard_object_once() {
    let mut sc = scene();
    let mine = sc.card(A, Graveyard, YAK);
    let theirs = sc.card(B, Graveyard, YAK);
    let live = sc.card(A, Battlefield, YAK);
    let away = sc.card(A, Exile, YAK);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(mine)).join(" ");
    assert!(
        text.contains("When you proliferate, return this card from your graveyard to your hand"),
        "{text}"
    );
    grow(&mut s);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let returned = g.find(A, Hand, YAK).unwrap();
        g.pass_all();
        assert_eq!(g.find(A, Hand, YAK), Some(returned));
        assert!(g.st.stack.is_empty());
        for id in [theirs, live, away] {
            assert!(g.st.still_there(id));
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn leaving_and_reentering_the_graveyard_breaks_both_return_links() {
    let mut sc = scene();
    let old = sc.card(A, Graveyard, YAK);
    sc.cards(A, Hand, &["Test Meadow Rise", "Test Meadow Fall"]);
    let mut s = Script::new(sc.build());
    grow(&mut s);
    s.cast("Test Meadow Rise").target_object(old).pass_all();
    let live = s.find(A, Battlefield, YAK).unwrap();
    s.cast("Test Meadow Fall").target_object(live).pass_all();
    let now = s.find(A, Graveyard, YAK).unwrap();
    assert_ne!(old, now);
    s.pass_all().pass_all();
    assert!(s.st.still_there(now));
    assert!(s.find(A, Hand, YAK).is_none());
}
#[test]
fn the_player_identity_and_source_zone_must_match_the_self_return() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for bad in [
        WATCH.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        WATCH.replace("PresentPlayer$ You", "PresentPlayer$ Opponent"),
        WATCH.replace("Card.StrictlySelf", "Card"),
        WATCH.replace("Destination$ Hand", "Destination$ Battlefield"),
        WATCH.replace("PresentZone$ Graveyard", "PresentZone$ Exile"),
        WATCH.replace("Defined$ Self", "Defined$ Remembered"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
