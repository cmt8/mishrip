//! D-385. Invented games. See docs/rules-notes/d385-phase-life-checks.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const CHECK: &str = "Name:Test Ridge Camp\nManaCost:3\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | LifeTotal$ You | LifeAmount$ GE40 | TriggerZones$ Battlefield | Execute$ Prize | TriggerDescription$ Text.\n\
 SVar:Prize:DB$ WinsGame | Defined$ You\nOracle:Text.";
const FALL: &str = "Name:Test Long Climb\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RISE: &str = "Name:Test Soft Path\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn upkeep(test: &str, life: i32) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[test, FALL, RISE], &[]),
        385,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 8);
    }
    sc.card(P, Battlefield, "Test Ridge Camp");
    sc.cards(P, Hand, &["Test Long Climb", "Test Soft Path"]);
    sc.life(P, life);
    sc.turn(Q, Step::End);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    s
}

#[test]
fn comparison_boundaries_control_whether_the_ability_triggers() {
    for (op, values, text) in [
        ("GE40", [false, true, true], "40 or more life"),
        ("LE40", [true, true, false], "40 or less life"),
        ("EQ40", [false, true, false], "exactly 40"),
    ] {
        for (life, eligible) in (39..=41).zip(values) {
            let mut s = upkeep(&CHECK.replace("GE40", op), life);
            let src = s.find(P, Battlefield, "Test Ridge Camp").unwrap();
            let words = rules_text(s.st.card_def(src)).join(" ");
            assert!(words.contains(text), "{words}");
            assert_eq!(s.st.stack.len(), usize::from(eligible));
            if eligible {
                s.pass_all();
                assert_eq!(s.st.result.as_ref().unwrap().winner, Some(P));
            } else {
                s.cast(if life < 40 {
                    "Test Soft Path"
                } else {
                    "Test Long Climb"
                })
                .pay()
                .pass_all();
                assert_eq!(s.st.player(P).life, 40);
                assert!(s.st.stack.is_empty());
                assert!(s.st.result.is_none());
            }
        }
    }
}

#[test]
fn a_change_in_response_matters_only_if_it_persists() {
    for (op, spell, undo) in [
        ("GE40", "Test Long Climb", None),
        ("LE40", "Test Soft Path", None),
        ("EQ40", "Test Soft Path", None),
        ("GE40", "Test Long Climb", Some("Test Soft Path")),
    ] {
        let mut s = upkeep(&CHECK.replace("GE40", op), 40);
        assert_eq!(s.st.stack.len(), 1);
        s.cast(spell).pay().pass_all();
        if let Some(second) = undo {
            s.cast(second).pay().pass_all();
        }
        let mark = s.events.len();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            assert_eq!(
                g.st.result.as_ref().map(|r| r.winner),
                undo.map(|_| Some(P))
            );
        }
        assert_eq!(&s.events[mark..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn the_controller_is_independent_of_whose_upkeep_it_is() {
    let test = CHECK.replace("ValidPlayer$ You", "ValidPlayer$ Opponent");
    let test = test.replace("LifeAmount$ GE40", "LifeAmount$ LE10");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&test], &[]),
        385,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 8);
    }
    sc.card(Q, Battlefield, "Test Ridge Camp");
    sc.life(Q, 10);
    sc.turn(Q, Step::End);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.result.as_ref().unwrap().winner, Some(Q));
}

#[test]
fn other_subjects_unbound_counts_and_additional_conditions_stay_blocked() {
    for bad in [
        CHECK.replace("LifeTotal$ You", "LifeTotal$ OpponentGreatest"),
        CHECK.replace("LifeAmount$ GE40 | ", ""),
        CHECK.replace("GE40", "GEX"),
        CHECK.replace("GE40", "GE2147483648"),
        CHECK.replace("GE40", "EQ0"),
        CHECK.replace("GE40", "GE40 | IsPresent$ Creature.YouCtrl"),
        CHECK.replace("GE40", "GE40 | NoResolvingCheck$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
