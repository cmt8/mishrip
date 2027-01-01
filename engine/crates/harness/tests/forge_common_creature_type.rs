//! D-1158. A largest group must have a single creature type in common.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId, mana::ManaType, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const METER: &str = "Name:Test Orchard Bell\nManaCost:3\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T | Produced$ Any | Amount$ X | SpellDescription$ Text.\n\
SVar:X:Count$MostProminentCreatureType Creature.YouCtrl\nOracle:Text.";
const PRIZE: &str = "Name:Test Orchard Prize\nManaCost:0\nTypes:Instant\n\
A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\n\
SVar:X:Count$MostProminentCreatureType Creature.YouCtrl\nOracle:Text.";
const RABBIT: &str =
    "Name:Test Orchid Hare\nManaCost:2\nTypes:Creature Rabbit Scout\nPT:1/1\nOracle:Text.";
const HOUND: &str =
    "Name:Test Plum Hound\nManaCost:2\nTypes:Creature Dog Scout\nPT:1/1\nOracle:Text.";
const DOG: &str = "Name:Test Orchard Dog\nManaCost:2\nTypes:Creature Dog\nPT:1/1\nOracle:Text.";
const WILD: &str = "Name:Test Orchard Wild\nManaCost:2\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const NONE: &str =
    "Name:Test Orchard Fruit\nManaCost:2\nTypes:Artifact Creature Food\nPT:1/1\nOracle:Text.";
const GREEN: &str =
    "Name:Test Orchard Grove\nManaCost:G G G\nTypes:Creature Treefolk\nPT:1/4\nOracle:Text.";
const MIXED: &str =
    "Name:Test Orchard Sky\nManaCost:G U\nTypes:Creature Bird\nPT:1/3\nOracle:Text.";
const KILL: &str = "Name:Test Orchard Axe\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                METER, PRIZE, RABBIT, HOUND, DOG, WILD, NONE, GREEN, MIXED, KILL,
            ],
            &[],
        ),
        1158,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(B, Battlefield, &["Test Orchard Wild"; 5]);
    sc.card(A, Battlefield, "Test Orchard Bell");
    sc.cards(
        A,
        Hand,
        &[
            "Test Orchard Prize",
            "Test Orchard Grove",
            "Test Orchard Sky",
        ],
    );
    sc
}
#[test]
fn one_type_for_the_whole_group_and_one_color_for_the_whole_payment() {
    let mut sc = board();
    sc.cards(
        A,
        Battlefield,
        &[
            "Test Orchid Hare",
            "Test Plum Hound",
            "Test Orchard Dog",
            "Test Orchard Wild",
        ],
    );
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, "Test Orchard Bell").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains(
            "the greatest number of creatures you control that have a creature type in common"
        ),
        "{text}"
    );
    assert!(!s.can_cast("Test Orchard Sky"));
    assert!(s.can_cast("Test Orchard Grove"));

    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut replay] {
        t.tap("Test Orchard Bell", ManaType::Green);
        assert_eq!(t.st.player(A).mana_pool.amounts[ManaType::Green.index()], 3);
        t.cast("Test Orchard Grove").pay().pass_all();
        assert!(t.find(A, Battlefield, "Test Orchard Grove").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn no_creature_types_all_types_and_one_creature() {
    for (cards, n) in [
        (&[][..], 0),
        (&["Test Orchard Fruit", "Test Orchard Fruit"][..], 0),
        (&["Test Orchard Wild", "Test Orchard Wild"][..], 2),
        (&["Test Orchid Hare"][..], 1),
        (
            &["Test Plum Hound", "Test Plum Hound", "Test Orchard Wild"][..],
            3,
        ),
        (
            &["Test Orchid Hare", "Test Plum Hound", "Test Orchard Dog"][..],
            2,
        ),
    ] {
        let mut sc = board();
        sc.cards(A, Battlefield, cards);
        let mut s = Script::new(sc.build());
        s.cast("Test Orchard Prize").pay().pass_all();
        assert_eq!(s.st.player(A).life, 40 + n);
    }
}
#[test]
fn a_plain_tap_can_add_zero_mana_with_priority() {
    let mut s = Script::new(board().build());
    let bell = s.find(A, Battlefield, "Test Orchard Bell").unwrap();
    assert!(!s.can_cast("Test Orchard Grove"));
    s.activate("Test Orchard Bell");
    assert!(s.st.object(bell).tapped);
    assert_eq!(s.st.player(A).mana_pool.amounts, [0; 6]);
}
#[test]
fn recalculate_at_resolution() {
    let mut sc = board();
    let hound = sc.card(A, Battlefield, "Test Plum Hound");
    sc.cards(A, Battlefield, &["Test Orchard Dog", "Test Orchard Wild"]);
    sc.card(A, Hand, "Test Orchard Axe");
    let mut s = Script::new(sc.build());
    s.cast("Test Orchard Prize")
        .pay()
        .cast("Test Orchard Axe")
        .target_object(hound)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn reject_other_populations_and_costs_that_can_change_the_count() {
    for bad in [
        METER.replace("Creature.YouCtrl", "Creature.DefenderCtrl"),
        METER.replace("Creature.YouCtrl", "Creature.YouCtrl+untapped"),
        METER.replace("Creature.YouCtrl", "Creature.YouCtrl/Plus.1"),
        METER.replace("Cost$ T", "Cost$ T Sac<1/CARDNAME>"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
