//! D-986. See docs/rules-notes/d986-exile-counter-choice.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const EXILE: &str = "Name:Test Gather Echoes\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | SubAbility$ Gather | SpellDescription$ Text.\n\
 SVar:Gather:DB$ PutCounter | Choices$ Creature.YouCtrl+IsCommander | CounterType$ CHARGE | CounterNum$ Strength\n\
 SVar:Strength:Targeted$CardPower\nOracle:Exile target creature. Put X charge counters on a commander creature you control, where X is the power of the creature exiled this way.";
const FOX: &str =
    "Name:Test Echo Fox\nManaCost:4\nTypes:Legendary Creature Fox\nPT:2/3\nK:Shroud\nOracle:Shroud";
const CAT: &str = "Name:Test Echo Cat\nManaCost:2\nTypes:Legendary Creature Cat\nPT:3/5\nOracle:";
const BEAR: &str = "Name:Test Echo Bear\nManaCost:6\nTypes:Creature Bear\nPT:2/4\nOracle:";
const BOUNCE: &str = "Name:Test Echo Gust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn exile(measure: &str, bear: &str, both: bool) -> (Script, ObjectId, ObjectId, Option<ObjectId>) {
    let spell = EXILE.replace("CardPower", measure);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&spell, FOX, CAT, bear, BOUNCE], &[]),
        986,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let target = sc.card(B, Battlefield, "Test Echo Bear");
    let fox = sc.commander(A, Battlefield, "Test Echo Fox");
    let cat = both.then(|| sc.commander(A, Battlefield, "Test Echo Cat"));
    sc.card(A, Battlefield, "Test Echo Bear");
    sc.commander(B, Battlefield, "Test Echo Cat");
    sc.counters(target, C::PlusOne, 1);
    let cast = sc.card(A, Hand, "Test Gather Echoes");
    sc.card(B, Hand, "Test Echo Gust");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(cast)).join(" ");
    assert!(
        text.contains("X charge counters") && text.contains("of the creature exiled this way"),
        "{text}"
    );
    s.cast("Test Gather Echoes").target_object(target).pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    (s, target, fox, cat)
}
#[test]
fn only_a_single_target_then_the_current_commanders_are_choices_even_through_shroud() {
    let (mut s, _, fox, cat) = exile("CardPower", BEAR, true);
    s.pass_all();
    let cat = cat.unwrap();
    assert!(s.find(B, Exile, "Test Echo Bear").is_some());
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: fox },
            OptionDesc::Card { card: cat }
        ]
    );
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("fox", |_, o| *o == OptionDesc::Card { card: fox });
        assert_eq!(g.st.object(fox).counters_of(C::CHARGE), 3);
        assert!(g.st.object(cat).counters.is_empty());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn use_the_departed_permanents_values_and_clamp_a_negative_result() {
    for (metric, n) in [("CardPower", 3), ("CardToughness", 5), ("CardManaCost", 6)] {
        let (mut s, _, fox, _) = exile(metric, BEAR, false);
        s.pass_all();
        assert_eq!(s.st.object(fox).counters_of(C::CHARGE), n);
    }
    let (mut s, _, fox, _) = exile("CardPower", &BEAR.replace("PT:2/4", "PT:-2/4"), true);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.object(fox).counters.is_empty());
}
#[test]
fn no_counters_if_the_exile_target_is_illegal() {
    let (mut s, bear, fox, _) = exile("CardPower", BEAR, true);
    s.pass()
        .cast("Test Echo Gust")
        .target_object(bear)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(B, Hand, "Test Echo Bear").is_some());
    assert!(s.st.object(fox).counters.is_empty());
    assert!(s.st.stack.is_empty());
}
#[test]
fn no_unrelated_parent_quantities_or_extra_targets() {
    for bad in [
        EXILE.replace("Targeted$CardPower", "Count$CardPower"),
        EXILE.replace("Destination$ Exile", "Destination$ Hand"),
        EXILE.replace("ValidTgts$ Creature", "ValidTgts$ Permanent"),
        EXILE.replace("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMax$ 2"),
        EXILE.replace(
            "CounterNum$ Strength",
            "CounterNum$ Strength | DividedAsYouChoose$ Strength",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
