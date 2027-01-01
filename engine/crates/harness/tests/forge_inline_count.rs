//! D-548. See docs/rules-notes/d548-inline-count.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPRING: &str = "Name:Test Spring\nManaCost:0\nTypes:Creature Construct\nPT:1/2\nT:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Life | TriggerDescription$ Text.\nSVar:Life:DB$ GainLife | LifeAmount$ Count$Valid Permanent.Colorless+YouCtrl\nOracle:Text.";
const CREATE: &str = "Name:Test Fern\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_plant | RememberTokens$ True | SubAbility$ Grow | SpellDescription$ Text.\nSVar:Grow:DB$ PutCounter | Defined$ Remembered | CounterType$ P1P1 | CounterNum$ Count$Valid Creature.YouCtrl | SubAbility$ Clear\nSVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const PLANT: &str = "Name:Test Plant\nManaCost:no cost\nTypes:Creature Plant\nPT:1/1\nOracle:";
const MOSS: &str = "Name:Test Moss\nManaCost:G\nTypes:Creature Plant\nPT:1/1\nOracle:";
#[test]
fn cr_608_2h_count_uses_the_current_board_at_each_instruction() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPRING, CREATE, MOSS], &[("test_plant", PLANT)]),
        548,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest", "Test Moss"]);
    sc.cards(B, Battlefield, &["Test Spring", "Forest"]);
    let spring = sc.card(A, Hand, "Test Spring");
    sc.card(A, Hand, "Test Fern");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spring)).join(" ");
    assert!(
        text.contains("colorless") && text.contains("you control"),
        "{text}"
    );
    s.cast("Test Spring")
        .pay()
        .cast("Test Fern")
        .pay()
        .pass_all();
    let plant = s.find(A, Battlefield, "Test Plant").unwrap();
    // The new token and the green creature. The spell remains on the stack.
    assert_eq!(s.st.object(plant).counters_of(CounterKind::PlusOne), 2);
    s.pass_all();
    // Only the land and the new token are colorless.
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn unknown_properties_and_unsupported_aggregates_remain_blocked() {
    for bad in [
        "Creature.Unknown",
        "Card.Self",
        "Land.YouCtrl$Missing",
        "Land.YouCtrl/Broken",
    ] {
        let src = SPRING.replace("Permanent.Colorless+YouCtrl", bad);
        assert!(!forge_test_blockers(&src).is_empty(), "{src}");
    }
}
