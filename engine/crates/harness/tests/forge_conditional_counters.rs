//! D-333. See docs/rules-notes/d333-conditional-counters.md.
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FILTER: &str = "Name:Test Cold Wind\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | ConditionDefined$ Targeted | ConditionPresent$ Spell.Blue | SubAbility$ Next | SpellDescription$ Text.\n\
    SVar:Next:DB$ Draw | NumCards$ 1\nOracle:Counter target spell if it's blue. Draw a card.";
const MODES: &str = "Name:Test Cold Wind\nManaCost:0\nTypes:Instant\n\
    A:SP$ Charm | Choices$ Spell,Land\n\
    SVar:Spell:DB$ Counter | TargetType$ Spell | ValidTgts$ Card | ConditionDefined$ Targeted | ConditionPresent$ Spell.Blue | SpellDescription$ Text.\n\
    SVar:Land:DB$ Destroy | ValidTgts$ Land | ConditionDefined$ Targeted | ConditionPresent$ Card.Blue | SpellDescription$ Text.\n\
    Oracle:Choose one —\\n• Counter target spell if it's blue.\\n• Destroy target land if it's blue.";
const CLEAR: &str = "Name:Test Sharp Wind\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target spell.";

fn game(blue: bool, counter: &str) -> Script {
    let color = if blue { "U" } else { "R" };
    let spell = format!(
        "Name:Test Glow\nManaCost:{color}\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:You gain 3 life."
    );
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[&spell, counter, CLEAR], &[]),
        333,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 4);
    }
    sc.card(
        A,
        Zone::Battlefield,
        if blue { "Island" } else { "Mountain" },
    );
    sc.card(A, Zone::Hand, "Test Glow");
    sc.card(B, Zone::Hand, "Test Cold Wind");
    sc.card(B, Zone::Hand, "Test Sharp Wind");
    let mut s = Script::new(sc.build());
    s.cast("Test Glow").pay().pass().cast("Test Cold Wind");
    s
}

#[test]
fn color_is_a_resolution_test_including_within_a_mode() {
    for blue in [true, false] {
        for counter in [FILTER, MODES] {
            let mut s = game(blue, counter);
            let id = s.st.stack[0].id;
            if counter == MODES {
                s.mode(0);
            }
            s.target_object(id);
            let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
            s.pass_all();
            assert_eq!(
                s.st.zones.hands[B.index()].len(),
                1 + usize::from(counter == FILTER)
            );
            assert_eq!(s.st.stack.len(), usize::from(!blue));
            if !blue {
                s.pass_all();
            }
            assert_eq!(s.st.player(A).life, if blue { 20 } else { 23 });
        }
    }
}

#[test]
fn losing_the_target_skips_the_draw_too() {
    let mut s = game(false, FILTER);
    let id = s.st.stack[0].id;
    s.target_object(id)
        .cast("Test Sharp Wind")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.st.zones.hands[B.index()].is_empty());
    assert!(s.st.stack.is_empty());
}

#[test]
fn spell_tests_require_a_spell_and_unknown_conditions_stay_blocked() {
    for bad in [
        FILTER.replace("Spell.Blue", "Spell.Blue+kicked"),
        FILTER.replace("Spell.Blue", "Spell.Purple"),
        FILTER.replace(
            "Counter | TargetType$ Spell | ValidTgts$ Card",
            "Destroy | ValidTgts$ Permanent",
        ),
        FILTER.replace("ConditionDefined$ Targeted", "ConditionDefined$ Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
