//! D-1705. See docs/rules-notes/d1705-exile-until-target-leaves.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{GameConfig, ObjectId, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const WALKER: &str = "Name:Test Fleet Seer\nManaCost:1 W\nTypes:Planeswalker Seer\nLoyalty:2\n\
A:AB$ ChangeZone | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature.YouDontCtrl,Enchantment.YouDontCtrl | RememberChanged$ True | SubAbility$ Lock | SpellDescription$ Text.\n\
SVar:Lock:DB$ Effect | Triggers$ Open | Duration$ Permanent | ValidTgts$ Enchantment.YouCtrl | RememberObjects$ Remembered | ImprintCards$ ThisTargetedCard | ForgetOnMoved$ Exile | SubAbility$ Clear\n\
SVar:Open:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.IsImprinted | TriggerZones$ Command | TriggerController$ TriggeredCardController | Static$ True | Execute$ Return | TriggerDescription$ Text.\n\
SVar:Return:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End\n\
SVar:End:DB$ ChangeZone | Origin$ Command | Destination$ Exile | Defined$ Self\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:[−2]: Exile target creature or enchantment an opponent controls until target enchantment you control leaves the battlefield.";
const WALL: &str = "Name:Test Ice Pane\nManaCost:1\nTypes:Enchantment\nOracle:Text.";
const BEAR: &str = "Name:Test Ice Bear\nManaCost:G\nTypes:Creature Bear\nPT:2/2\nK:etbCounter:P1P1:2\nOracle:Text.";
const BREAK: &str = "Name:Test Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Frost Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WALKER, WALL, BEAR, BREAK, TAKE], &[]),
        1705,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(A, Hand, &["Test Crack", "Test Frost Theft"]);
    sc.card(B, Hand, "Test Frost Theft");
    let source = sc.card(A, Battlefield, "Test Fleet Seer");
    sc.counters(source, CounterKind::LOYALTY, 2);
    sc
}

fn setup() -> (Script, ObjectId, ObjectId) {
    let mut sc = scene();
    let other = sc.card(B, Battlefield, "Test Ice Bear");
    let wall = sc.card(A, Battlefield, "Test Ice Pane");
    let mut s = Script::new(sc.build());
    s.activate("Test Fleet Seer")
        .target_object(other)
        .target_object(wall)
        .pay();
    assert!(s.find(A, Graveyard, "Test Fleet Seer").is_some());
    (s, other, wall)
}

#[test]
fn the_exile_tracks_only_the_second_target_and_returns_without_the_stack() {
    let (mut s, _, wall) = setup();
    let walker = s.find(A, Graveyard, "Test Fleet Seer").unwrap();
    let text = rules_text(s.st.card_def(walker)).join(" ");
    assert!(
        text.contains("until target enchantment you control leaves the battlefield"),
        "{text}"
    );
    s.pass_all();
    let card = s.find(B, Exile, "Test Ice Bear").unwrap();
    assert_eq!(s.st.object(card).exiled_until, Some(wall));
    s.pass()
        .cast("Test Frost Theft")
        .target_object(wall)
        .pay()
        .pass_all();
    assert_eq!(s.st.object(card).exiled_until, Some(wall));
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast("Test Crack").target_object(wall).pay().pass_all();
    assert!(s.st.stack.is_empty());
    let returned = s.find(B, Battlefield, "Test Ice Bear").unwrap();
    assert_eq!(s.st.object(returned).counters_of(CounterKind::PlusOne), 2);
    assert_ne!(returned, card);
}

#[test]
fn cr_610_3a_if_the_second_target_has_already_left_nothing_moves() {
    let (mut s, other, wall) = setup();
    s.cast("Test Crack").target_object(wall).pay().pass_all();
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.st.zones.battlefield.contains(&other));
    assert!(s.find(B, Exile, "Test Ice Bear").is_none());
}

#[test]
fn an_illegal_first_or_second_target_prevents_the_exile() {
    for second in [true, false] {
        let (mut s, other, wall) = setup();
        if second {
            s.pass();
        }
        s.cast("Test Frost Theft")
            .target_object(if second { wall } else { other })
            .pay()
            .pass_all();
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert!(s.st.zones.battlefield.contains(&other));
        assert!(s.st.zones.battlefield.contains(&wall));
        assert!(s.find(B, Exile, "Test Ice Bear").is_none());
    }
}

#[test]
fn an_opposing_enchantment_is_also_legal_and_returns_to_its_owner() {
    let mut sc = scene();
    let other = sc.card(A, Battlefield, "Test Ice Pane");
    let wall = sc.card(A, Battlefield, "Test Ice Pane");
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Frost Theft")
        .target_object(other)
        .pay()
        .pass_all();
    s.activate("Test Fleet Seer")
        .target_object(other)
        .target_object(wall)
        .pay()
        .pass_all();
    assert!(s.find(A, Exile, "Test Ice Pane").is_some());
    s.cast("Test Crack").target_object(wall).pay().pass_all();
    let returned = s.find(A, Battlefield, "Test Ice Pane").unwrap();
    assert_eq!(engine_core::layers::controller_of(&s.st, returned), A);
}

#[test]
fn reject_other_durations_targets_and_return_instructions() {
    assert!(forge_test_blockers(WALKER).is_empty());
    for (from, to) in [
        ("Static$ True", "Static$ False"),
        ("Destination$ Any", "Destination$ Graveyard"),
        ("ValidTgts$ Enchantment.YouCtrl", "ValidTgts$ Enchantment"),
        ("ImprintCards$ ThisTargetedCard", "ImprintCards$ Targeted"),
        ("Defined$ Remembered", "Defined$ Self"),
        ("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("ForgetOnMoved$ Exile", "ForgetOnMoved$ Hand"),
    ] {
        assert!(
            !forge_test_blockers(&WALKER.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
