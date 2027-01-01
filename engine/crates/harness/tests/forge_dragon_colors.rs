//! D-1338. A Dragon can be chosen for more than one color.
use card_model::{Color, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::Battlefield,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const COURT: &str = "Name:Test Rainbow Court\nManaCost:3\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Dragon.YouCtrl | AddKeyword$ Indestructible | Description$ Text.\n\
 T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ PutCounter | Choices$ Dragon.ChosenColor+YouCtrl | ChoiceTitle$ Choose a recipient | CounterType$ P1P1 | CounterNum$ 1 | RememberPut$ True | ForColor$ True | SubAbility$ Prize\n\
 SVar:Prize:DB$ WinsGame | ConditionCheckSVar$ Total | ConditionSVarCompare$ EQ5 | SubAbility$ Forget\n\
 SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nSVar:Total:Count$RememberedSize\nOracle:Text.";
const DOUBLE: &str = "Name:Test Twice More\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\nSVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const NO: &str = "Name:Test Standoff\nManaCost:3\nTypes:Artifact\nR:Event$ GameWin | ActiveZones$ Battlefield | ValidPlayer$ Opponent | Layer$ CantHappen | Description$ Text.\nOracle:Text.";
const BAR: &str = "Name:Test Rigid\nManaCost:G\nTypes:Creature Dragon\nPT:1/1\nS:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const OTHERS: &str = "Name:Test Other\nManaCost:W U B R G\nTypes:Creature Bird\nPT:2/2\nOracle:";
const KIN: &str = "Name:Test Kin\nManaCost:G\nTypes:Kindred Enchantment Dragon\nOracle:";
fn scene() -> Scenario {
    let creatures=["W","U","B","R","G","W U B R G"].map(|mana|format!("Name:Test Wings {mana}\nManaCost:{mana}\nTypes:Creature Dragon\nPT:2/2\nK:Shroud\nOracle:Shroud"));
    let mut cards = vec![COURT, DOUBLE, NO, BAR, OTHERS, KIN];
    cards.extend(creatures.iter().map(String::as_str));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        1338,
    );
    sc.turn(B, Step::End);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Battlefield, "Test Rainbow Court");
    sc.card(A, Battlefield, "Test Other");
    sc.card(B, Battlefield, "Test Wings W U B R G");
    sc
}
fn resolve(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let card = s.find(A, Battlefield, "Test Rainbow Court").unwrap();
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("for each color") && text.contains("five Dragons"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    s.pass_all();
    s
}
#[test]
fn five_different_recipients_including_a_noncreature_and_shrouded_dragons() {
    for deny in [false, true] {
        let mut sc = scene();
        if deny {
            sc.card(B, Battlefield, "Test Standoff");
        }
        let ids = [
            "Test Wings W",
            "Test Wings U",
            "Test Wings B",
            "Test Wings R",
            "Test Kin",
        ]
        .map(|name| sc.card(A, Battlefield, name));
        let s = resolve(sc);
        assert_eq!(
            s.st.result.as_ref().and_then(|r| r.winner),
            (!deny).then_some(A)
        );
        for id in ids {
            assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
        }
    }
}
#[test]
fn one_five_color_dragon_gets_ten_counters_and_no_win() {
    let mut sc = scene();
    let all = sc.card(A, Battlefield, "Test Wings W U B R G");
    sc.card(A, Battlefield, "Test Twice More");
    let s = resolve(sc);
    assert_eq!(s.st.object(all).counters_of(CounterKind::PlusOne), 10);
    assert!(s.st.result.is_none());
}
#[test]
fn repeated_picks_survive_saving_and_precede_all_placements() {
    let mut sc = scene();
    let all = sc.card(A, Battlefield, "Test Wings W U B R G");
    let ids =
        ["W", "U", "B", "R", "G"].map(|c| sc.card(A, Battlefield, &format!("Test Wings {c}")));
    let mut s = resolve(sc);
    for (color, id) in Color::ALL.into_iter().zip(ids) {
        assert_eq!(s.kind(), ChoiceKind::DragonForColor { color });
        assert_eq!(s.who(), A);
        assert_eq!(s.options().len(), 2);
        assert!(s.options().contains(&OptionDesc::Card { card: id }));
        assert_eq!(s.st.object(all).counters_of(CounterKind::PlusOne), 0);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick("repeat", |_, o| *o == OptionDesc::Card { card: all });
    }
    assert_eq!(s.st.object(all).counters_of(CounterKind::PlusOne), 5);
    assert!(s.st.result.is_none());
}
#[test]
fn missing_or_prohibited_recipients_are_skipped() {
    let mut sc = scene();
    let barred = sc.card(A, Battlefield, "Test Rigid");
    let ids = ["W", "U", "B", "R"].map(|c| sc.card(A, Battlefield, &format!("Test Wings {c}")));
    sc.card(A, Battlefield, "Test Twice More");
    let s = resolve(sc);
    assert!(s.st.result.is_none());
    assert_eq!(s.st.object(barred).counters_of(CounterKind::PlusOne), 0);
    for id in ids {
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
    }
    let s = resolve(scene());
    assert!(s.st.result.is_none());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn reject_other_recipients_counts_or_memory() {
    for (x, y) in [
        ("EQ5", "EQ4"),
        ("Dragon.", "Bird."),
        ("CounterNum$ 1", "CounterNum$ 2"),
        ("RememberPut$ True", "RememberPut$ False"),
        ("Count$RememberedSize", "Count$Valid Creature"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("ForColor$ True", "ForColor$ False"),
    ] {
        assert!(!forge_test_blockers(&COURT.replace(x, y)).is_empty(), "{x}");
    }
}
