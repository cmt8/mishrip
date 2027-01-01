//! D-546. See docs/rules-notes/d546-exact-x-target.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAND: &str = "Test Living Garden";
const CLONE: &str = "Name:Test Living Garden
ManaCost:no cost
Types:Land
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.
A:AB$ Clone | Cost$ X T | ValidTgts$ Artifact.YouCtrl+cmcEQX+!token | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:This land becomes a copy of target nontoken artifact you control with mana value X.";
const ZERO: &str = "Name:Test Tin\nManaCost:0\nTypes:Artifact\nOracle:";
const ONE: &str = "Name:Test Bronze\nManaCost:1\nTypes:Artifact\nOracle:";
const TWO: &str = "Name:Test Copper\nManaCost:2\nTypes:Artifact\nOracle:";
const THREE: &str = "Name:Test Silver\nManaCost:3\nTypes:Artifact\nK:Shroud\nOracle:Shroud";
const FOUR: &str = "Name:Test Gold\nManaCost:4\nTypes:Artifact\nOracle:";
const LIQUID: &str = "Name:Test Alloy\nManaCost:1\nTypes:Artifact\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const MAKE: &str = "Name:Test Press\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_coin | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str = "Name:Test Coin\nManaCost:no cost\nTypes:Artifact\nOracle:";
fn setup(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[CLONE, ZERO, ONE, TWO, THREE, FOUR, LIQUID, MAKE],
            &[("test_coin", TOKEN)],
        ),
        546,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    for _ in 0..n {
        sc.card(A, Battlefield, "Forest");
    }
    sc
}
#[test]
fn cr_601_2_x_is_payable_and_has_a_legal_target() {
    let mut sc = setup(3);
    let garden = sc.card(A, Battlefield, LAND);
    let tin = sc.card(A, Battlefield, "Test Tin");
    sc.card(B, Battlefield, "Test Bronze");
    let copper = sc.card(A, Battlefield, "Test Copper");
    sc.card(A, Battlefield, "Test Silver");
    sc.card(A, Battlefield, "Test Gold");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(garden)).join(" ");
    assert!(
        text.contains("mana value X") && text.contains("nontoken"),
        "{text}"
    );
    s.activate(LAND);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(
        s.options(),
        [
            OptionDesc::AnnounceX { value: 0 },
            OptionDesc::AnnounceX { value: 2 }
        ]
    );
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(1)).is_err());
    assert_eq!(before, s.st.state_hash());
    let json = save_json(&s.st);
    for (x, id, name) in [(0, tin, "Test Tin"), (2, copper, "Test Copper")] {
        let mut loaded = Script::new(load_json(&json).unwrap());
        loaded.x(x);
        assert_eq!(
            loaded.options(),
            [OptionDesc::Target {
                target: Target::Object(id)
            }]
        );
        assert_eq!(loaded.st.stack.last().unwrap().x, x);
        assert!(!loaded.st.object(garden).tapped);
        loaded.target_object(id).pay().pass_all();
        assert!(loaded.st.object(garden).tapped);
        assert_eq!(chars(&loaded.st, garden).name, name);
        assert_eq!(
            loaded.count(|e| matches!(e,Event::ZoneChange{old,..} if *old==garden)),
            0
        );
        assert_eq!(
            loaded.count(|e| matches!(e,Event::XChosen{x:y,..} if *y==x)),
            1
        );
    }
}
#[test]
fn cr_601_2_the_land_cannot_pay_for_its_own_tap_ability() {
    for n in 0..=2 {
        let mut sc = setup(n);
        sc.card(A, Battlefield, LAND);
        sc.card(A, Battlefield, "Test Copper");
        let s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })),
            n == 2
        );
    }
}
#[test]
fn cr_608_2_changed_mana_value_makes_the_target_illegal() {
    let mut sc = setup(1);
    let garden = sc.card(A, Battlefield, LAND);
    let alloy = sc.card(A, Battlefield, "Test Alloy");
    sc.card(B, Battlefield, "Test Copper");
    let mut s = Script::new(sc.build());
    s.activate(LAND).x(1).target_object(alloy).pay();
    s.activate("Test Alloy").target("Test Copper").pass_all();
    assert_eq!(chars(&s.st, alloy).mana_value(), 2);
    assert_eq!(chars(&s.st, garden).name, LAND);
    assert!(s.st.object(garden).tapped);
}
#[test]
fn cr_601_2_duplicate_mana_values_offer_one_x_and_both_targets() {
    let mut sc = setup(2);
    sc.card(A, Battlefield, LAND);
    sc.cards(A, Battlefield, &["Test Copper"; 2]);
    sc.card(A, Hand, "Test Press");
    let mut s = Script::new(sc.build());
    s.cast("Test Press").pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Coin").is_some());
    s.activate(LAND);
    assert_eq!(s.options(), [OptionDesc::AnnounceX { value: 2 }]);
    s.x(2);
    assert_eq!(s.options().len(), 2);
}
#[test]
fn other_costs_target_counts_and_variables_do_not_use_this_path() {
    for bad in [
        CLONE.replace("Count$xPaid", "Count$CardPower"),
        CLONE.replace("cmcEQX", "cmcLEX"),
        CLONE.replace("X T", "T"),
        CLONE.replace("!token", "!token | TargetMin$ 0 | TargetMax$ 1"),
        CLONE.replace("!token", "!token | SubAbility$ Lost"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
