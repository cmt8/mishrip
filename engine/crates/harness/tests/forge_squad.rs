//! D-1198. Invented squads, additional payments and token copies.
//! See docs/rules-notes/d1198-squad.md.
use card_model::{OptionalCostKind::Squad, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Primitive, Response, player_view,
    testing::Scenario,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BAND: &str = "Name:Test Landing Crew\nManaCost:U\nTypes:Creature Crab Soldier\nPT:1/3\nK:Squad:1 U\nOracle:Text.";
const KILL: &str = "Name:Test Crush Hull\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Mirror Launch\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const HUSH: &str = "Name:Test Calm Dock\nManaCost:1\nTypes:Artifact\n\
    S:Mode$ DisableTriggers | ValidCause$ Creature | ValidMode$ ChangesZone,ChangesZoneAll | Destination$ Battlefield | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Double Berth\nManaCost:1\nTypes:Artifact\n\
    R:Event$ CreateToken | ValidToken$ Card.YouCtrl | ActiveZones$ Battlefield | ReplaceWith$ More | Description$ Text.\n\
    SVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";

fn setup(lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BAND, KILL, MIRROR, HUSH, DOUBLE], &[]),
        1198,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    for _ in 0..lands {
        sc.card(A, Battlefield, "Island");
    }
    sc.cards(
        A,
        Hand,
        &["Test Landing Crew", "Test Crush Hull", "Test Mirror Launch"],
    );
    sc
}

fn cast(s: &mut Script, n: u32, max: u32) {
    let card = s.find(A, Hand, "Test Landing Crew").unwrap();
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("Squad {1}{U}") && text.contains("for each time its squad cost was paid"),
        "{text}"
    );
    s.cast("Test Landing Crew");
    if max > 0 {
        assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Squad(0)));
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
        s.st = load_json(&save_json(&s.st)).unwrap();
        let before = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Number(max + 1)).is_err());
        assert_eq!(s.st.state_hash(), before);
        s.respond(Response::Number(n));
    }
    s.pay();
    let view = player_view(&s.st, B);
    assert_eq!(view.stack[0].optional, (n > 0).then_some(Squad(n)));
    assert_eq!(harness::text::board(&view).contains("squad paid"), n > 0);
    assert_eq!(
        s.st.object(s.st.stack[0].id).spent_to_cast.total(),
        1 + 2 * n
    );
}
fn copies(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.name(id) == "Test Landing Crew" && s.st.object(id).is_token)
        .count()
}

#[test]
fn choose_only_affordable_repetitions_and_trigger_once_when_paid() {
    for n in 0..=2 {
        let mut s = Script::new(setup(6).build());
        cast(&mut s, n, 2);
        s.pass_all();
        assert_eq!(s.st.stack.len(), usize::from(n > 0));
        if n > 0 {
            s.pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(copies(&s), n as usize);
    }
    let mut sc = setup(1);
    sc.cards(A, Battlefield, &["Forest", "Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    cast(&mut s, 0, 0);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(copies(&s), 0);
}

#[test]
fn a_departed_source_keeps_its_paid_count_and_copiable_values() {
    let mut sc = setup(5);
    sc.card(A, Battlefield, "Test Double Berth");
    let mut s = Script::new(sc.build());
    cast(&mut s, 2, 2);
    s.pass_all()
        .cast("Test Crush Hull")
        .target("Test Landing Crew")
        .pass_all();
    assert!(s.find(A, Battlefield, "Test Landing Crew").is_none());
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(copies(&s), 4);
    assert!(s.st.stack.is_empty());
}

#[test]
fn a_spell_copy_inherits_the_choice_and_permanent_copies_do_not() {
    let mut s = Script::new(setup(5).build());
    cast(&mut s, 2, 2);
    s.cast("Test Mirror Launch")
        .target("Test Landing Crew")
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    for _ in 0..2 {
        s.pass_all().pass_all();
    }
    assert_eq!(copies(&s), 5);
    assert!(s.st.stack.is_empty());
}
#[test]
fn entry_suppression_applies_to_the_squad_trigger() {
    let mut sc = setup(5);
    sc.card(B, Battlefield, "Test Calm Dock");
    let mut s = Script::new(sc.build());
    cast(&mut s, 2, 2);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(copies(&s), 0);
}
#[test]
fn unsupported_prices_or_multiple_linked_payments_do_not_compile() {
    for price in [
        "X",
        "0",
        "1 Discard<1/Card>",
        "UG",
        "2\nK:Offspring:1",
        "1\nK:Squad:2",
    ] {
        let bad = BAND.replace("Squad:1 U", &format!("Squad:{price}"));
        assert!(!forge_test_blockers(&bad).is_empty(), "{price}");
    }
    let instant = KILL.replace("Types:Instant", "Types:Instant\nK:Squad:1");
    assert!(!forge_test_blockers(&instant).is_empty());
}
