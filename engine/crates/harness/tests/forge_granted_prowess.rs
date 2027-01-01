//! D-465. Prowess from a static grant belongs to its bearer.
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BELL: &str = "Name:Test Winter Bell\nManaCost:1\nTypes:Artifact Equipment\n\
    S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ Prowess | Description$ Text.\n\
    S:Mode$ Panharmonicon | ValidCard$ Creature.EquippedBy | Description$ Text.\n\
    K:Equip:1\nOracle:Equipped creature has prowess.\\nIf an ability of equipped creature triggers, that ability triggers an additional time.\\nEquip {1}";
const LEADER: &str = "Name:Test Ice Herald\nManaCost:3\nTypes:Creature Human Ally\nPT:1/2\n\
    K:Prowess\n\
    S:Mode$ Continuous | Affected$ Ally.YouCtrl+Other | AddKeyword$ Menace & Prowess | Description$ Text.\nOracle:Prowess\\nOther Allies you control have menace and prowess.";
const BEAR: &str =
    "Name:Test Ice Bear\nManaCost:0\nTypes:Creature Bear Ally\nPT:2/2\nK:Prowess\nOracle:Prowess";
const FOX: &str = "Name:Test Red Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const HEAT: &str = "Name:Test Warm Air\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Rust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[BELL, LEADER, BEAR, FOX, HEAT, REMOVE], &[]),
        465,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 4);
        sc.cards(p, Hand, &["Test Red Fox", "Test Warm Air", "Test Rust"]);
    }
    sc
}
fn ordered(s: &mut Script) {
    while s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
}
#[test]
fn granted_and_printed_instances_trigger_separately_on_qualifying_allies() {
    let mut sc = setup();
    let leader = sc.card(A, Battlefield, "Test Ice Herald");
    let bear = sc.card(A, Battlefield, "Test Ice Bear");
    let fox = sc.card(A, Battlefield, "Test Red Fox");
    let other = sc.card(B, Battlefield, "Test Ice Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Red Fox");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test Warm Air");
    ordered(&mut s);
    assert_eq!(s.st.stack.len(), 4);
    s.st = load_json(&save_json(&s.st)).unwrap();
    for _ in 0..4 {
        s.pass_all();
    }
    for (id, power) in [(leader, 2), (bear, 4), (fox, 1), (other, 2)] {
        assert_eq!(chars(&s.st, id).power, Some(power));
    }
}
#[test]
fn a_different_equipment_controller_does_not_get_the_creatures_trigger() {
    let mut sc = setup();
    let bell = sc.card(B, Battlefield, "Test Winter Bell");
    let fox = sc.card(A, Battlefield, "Test Red Fox");
    sc.attach(bell, fox);
    let mut s = Script::new(sc.build());
    s.cast("Test Warm Air");
    ordered(&mut s);
    assert_eq!(s.st.stack.len(), 3);
    s.pass().cast("Test Rust").target_object(bell).pay();
    assert_eq!(s.st.stack.len(), 4);
    s.pass_all();
    assert!(s.find(B, Graveyard, "Test Winter Bell").is_some());
    for _ in 0..3 {
        s.pass_all();
    }
    assert_eq!(chars(&s.st, fox).power, Some(3));
}
#[test]
fn a_malformed_grant_does_not_drop_the_extra_keyword() {
    for kw in ["Prowess:2", "Prowess & Unknown"] {
        assert!(
            !forge_test_blockers(
                &BELL.replace("AddKeyword$ Prowess", &format!("AddKeyword$ {kw}"))
            )
            .is_empty()
        );
    }
}
