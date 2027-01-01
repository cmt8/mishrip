//! D-1624. A resolving spell returns transformed only after a graveyard cast.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TALE: &str = "Name:Test Start Anew\nManaCost:U\nTypes:Sorcery\n\
A:SP$ GainLife | LifeAmount$ 3 | SubAbility$ Leave | SpellDescription$ Text.\n\
SVar:Leave:DB$ ChangeZone | Origin$ Stack | Destination$ Exile | RememberChanged$ True | ConditionDefined$ Self | ConditionPresent$ Card.wasCastFromGraveyard | SubAbility$ Turn\n\
SVar:Turn:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | Transformed$ True | WithCountersType$ FINALITY | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nK:Flashback:1 U\nAlternateMode:DoubleFaced\nOracle:Text.\\nFlashback {1}{U}\n\nALTERNATE\n\n\
Name:Test Living Book\nManaCost:no cost\nColors:blue\nTypes:Enchantment Creature Saga Spirit\nPT:2/3\nK:Chapter:2:Read,Read\n\
SVar:Read:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Second Reading\nManaCost:0\nTypes:Instant\nA:SP$ Play | TgtZone$ Graveyard | ValidTgts$ Instant.OppOwn,Sorcery.OppOwn | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True\nOracle:Text.";
const CUT: &str = "Name:Test Lost Pages\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const STOP: &str = "Name:Test Shut Book\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card\nOracle:Text.";
const COPY: &str = "Name:Test Shared Book\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TALE, LIFT, CUT, STOP, COPY], &[]),
        1624,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Battlefield, &["Island"; 3]);
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn flashback_cast_exiles_then_transforms_with_lore_and_finality() {
    let mut sc = setup();
    let front = sc.card(A, Hand, "Test Start Anew");
    sc.card(A, Hand, "Test Lost Pages");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(front)).join(" ");
    assert!(
        text.contains("cast from a graveyard") && text.contains("finality counter"),
        "{text}"
    );
    s.cast("Test Start Anew").pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Start Anew").is_some());
    assert_eq!(s.st.player(A).life, 43);
    s.cast_with("Test Start Anew").pay();
    let spell = s.st.stack[0].id;
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut restored] {
        game.pass_all();
        assert_eq!(
            game.count(|e| matches!(e,Event::Resolved{spell:id} if *id==spell)),
            1
        );
        assert_eq!(game.st.player(A).life, 46);
        let book = game.find(A, Battlefield, "Test Living Book").unwrap();
        assert_eq!(game.st.object(book).counters_of(CounterKind::LORE), 1);
        assert_eq!(game.st.object(book).counters_of(CounterKind::FINALITY), 1);
        assert_eq!(game.st.stack.len(), 1);
        game.pass_all();
        assert_eq!(game.st.player(A).life, 47);
        game.cast("Test Lost Pages")
            .target_object(book)
            .pay()
            .pass_all();
        assert!(game.find(A, Exile, "Test Start Anew").is_some());
        assert!(game.find(A, Graveyard, "Test Start Anew").is_none());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn a_different_permission_counts_but_the_owner_gets_the_permanent() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Second Reading");
    let grave = sc.card(B, Graveyard, "Test Start Anew");
    let mut s = Script::new(sc.build());
    s.cast("Test Second Reading")
        .target_object(grave)
        .pay()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.respond(Response::Pick(vec![0])).pay().pass_all();
    assert_eq!(s.st.player(A).life, 43);
    let book = s.find(B, Battlefield, "Test Living Book").unwrap();
    assert_eq!(s.st.object(book).controller, B);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 41);
}
#[test]
fn an_uncast_copy_gains_life_without_a_transformed_return() {
    let mut sc = setup();
    sc.card(A, Graveyard, "Test Start Anew");
    sc.card(A, Hand, "Test Shared Book");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Start Anew").pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Shared Book")
        .target_object(spell)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.find(A, Battlefield, "Test Living Book").is_none());
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Living Book").is_some());
}

#[test]
fn countering_the_spell_keeps_it_in_exile_without_a_return() {
    let mut sc = setup();
    sc.card(A, Graveyard, "Test Start Anew");
    sc.card(B, Hand, "Test Shut Book");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Start Anew").pay();
    let spell = s.st.stack[0].id;
    s.pass()
        .cast("Test Shut Book")
        .target_object(spell)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert!(s.find(A, Exile, "Test Start Anew").is_some());
    assert!(s.find(A, Battlefield, "Test Living Book").is_none());
}
#[test]
fn reject_other_destinations_counters_and_extra_qualifications() {
    for bad in [
        TALE.replace("Destination$ Exile", "Destination$ Hand"),
        TALE.replace("Transformed$ True", "Transformed$ False"),
        TALE.replace("WithCountersType$ FINALITY", "WithCountersType$ LOYALTY"),
        TALE.replace(
            "ConditionDefined$ Self",
            "ConditionDefined$ Self | ConditionCompare$ EQ0",
        ),
        TALE.replace("AlternateMode:DoubleFaced", "AlternateMode:Modal"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
