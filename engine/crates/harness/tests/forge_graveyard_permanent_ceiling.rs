//! D-1490. See docs/rules-notes/d1490-graveyard-permanent-ceiling.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CALL: &str = "Name:Test Unearth Gears\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZone | ValidTgts$ Permanent.nonLand+cmcLEX+YouOwn | Origin$ Graveyard | Destination$ Battlefield | SpellDescription$ Text.\n\
SVar:X:Count$ValidGraveyard Permanent.YouOwn\nOracle:Text.";
const GEAR: &str =
    "Name:Test Pale Motor\nManaCost:3\nTypes:Artifact Creature Construct\nPT:1/2\nOracle:";
const LARGE: &str = "Name:Test Great Machine\nManaCost:4\nTypes:Artifact\nOracle:";
const EXILE: &str = "Name:Test Clear Away\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene(land: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CALL, GEAR, LARGE, EXILE], &[]),
        1490,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Plains", 6);
    }
    let spell = sc.card(A, Hand, "Test Unearth Gears");
    sc.card(A, Hand, "Test Clear Away");
    let small = sc.card(A, Graveyard, "Test Pale Motor");
    let other = sc.card(A, Graveyard, "Test Great Machine");
    if land {
        sc.card(A, Graveyard, "Forest");
    }
    sc.cards(A, Graveyard, &["Test Clear Away", "Test Unearth Gears"]);
    sc.cards(B, Graveyard, &["Test Pale Motor", "Plains", "Forest"]);
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("number of permanent cards in your graveyard"),
        "{text}"
    );
    (s, small, other)
}

#[test]
fn count_the_target_and_lands_once_excluding_other_graveyards_and_nonpermanent_cards() {
    let (s, _, _) = scene(false);
    assert!(!s.can_cast("Test Unearth Gears"));
    let (mut s, small, _) = scene(true);
    s.cast("Test Unearth Gears");
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(small)
        }]
    );
    s.target_object(small).pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Pale Motor").is_some());
}

#[test]
fn losing_a_different_card_can_disqualify_the_unchanged_target() {
    for permanent in [true, false] {
        let (mut s, small, other) = scene(true);
        let exile = if permanent {
            other
        } else {
            s.find(A, Graveyard, "Test Clear Away").unwrap()
        };
        s.cast("Test Unearth Gears")
            .target_object(small)
            .pay()
            .cast("Test Clear Away")
            .target_object(exile)
            .pay()
            .pass_all();
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            assert!(g.st.still_there(small));
            g.pass_all();
            assert_eq!(g.st.still_there(small), permanent);
            assert_eq!(
                g.find(A, Battlefield, "Test Pale Motor").is_some(),
                !permanent
            );
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}

#[test]
fn reject_other_owners_or_other_counted_zones() {
    for bad in [
        CALL.replace("cmcLEX+YouOwn", "cmcLEX+OppOwn"),
        CALL.replace("Permanent.YouOwn", "Creature.YouOwn"),
        CALL.replace("ValidGraveyard", "ValidExile"),
        CALL.replace("Permanent.YouOwn", "Permanent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
