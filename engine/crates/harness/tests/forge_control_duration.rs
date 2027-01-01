//! D-1306. Source control is a duration, not a check on a later untap.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, players::max_hand_size, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Test Glacier";
const FROST:&str="Name:Test Glacier
ManaCost:0
Types:Creature Elemental
PT:1/4
A:AB$ Tap | Cost$ 0 | ValidTgts$ Creature | SubAbility$ Block | SpellDescription$ Text.
SVar:Block:DB$ Effect | RememberObjects$ Targeted | ForgetOnMoved$ Battlefield | ReplacementEffects$ Prevent | Duration$ AsLongAsControl
SVar:Prevent:Event$ Untap | ValidCard$ Card.IsRemembered | ValidStepTurnToController$ You | Layer$ CantHappen | Description$ Text.
Oracle:Tap target creature. It doesn't untap during its controller's untap step for as long as you control Test Glacier.";
const BOOK: &str = "Name:Test Story
ManaCost:0
Types:Enchantment Saga
K:Chapter:2:Page,End
SVar:Page:DB$ Draw | NumCards$ 1 | SubAbility$ Unlimited | SpellDescription$ Text.
SVar:Unlimited:DB$ Effect | StaticAbilities$ Rule | Duration$ AsLongAsControl
SVar:Rule:Mode$ Continuous | Affected$ You | SetMaxHandSize$ Unlimited
SVar:End:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.
Oracle:Text.";
const BEAR: &str = "Name:Test Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
const THAW: &str = "Name:Test Thaw\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ERASE: &str = "Name:Test Shatter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | LoseControl$ EOT | SpellDescription$ Text.\nOracle:Text.";
fn scene(text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[text, BOOK, BEAR, THAW, ERASE, TAKE], &[]),
        1306,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc
}
fn upkeep(s: &mut Script, who: PlayerId) {
    for _ in 0..100 {
        if s.st.turn.active == who && s.st.turn.step == Step::Upkeep {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("no upkeep")
}
#[test]
fn the_rule_persists_through_multiple_untap_steps_and_does_not_prevent_other_untaps() {
    let mut sc = scene(FROST);
    let source = sc.card(A, Battlefield, SOURCE);
    let id = sc.card(B, Battlefield, "Test Bear");
    sc.card(A, Hand, "Test Thaw");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("as long as you control") && !text.contains("next untap"),
        "{text}"
    );
    s.activate(SOURCE).target_object(id).pay().pass_all();
    assert!(s.st.object(id).tapped);
    upkeep(&mut s, B);
    assert!(s.st.object(id).tapped);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        upkeep(g, A);
        upkeep(g, B);
        assert!(g.st.object(id).tapped);
        g.pass()
            .cast("Test Thaw")
            .target_object(id)
            .pay()
            .pass_all();
        assert!(!g.st.object(id).tapped);
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn losing_the_source_before_resolution_does_not_stop_the_tap_but_never_starts_a_rule() {
    let mut sc = scene(FROST);
    let src = sc.card(A, Battlefield, SOURCE);
    let id = sc.card(B, Battlefield, "Test Bear");
    sc.card(A, Hand, "Test Shatter");
    let mut s = Script::new(sc.build());
    s.activate(SOURCE)
        .target_object(id)
        .pay()
        .cast("Test Shatter")
        .target_object(src)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.object(id).tapped);
    upkeep(&mut s, B);
    assert!(!s.st.object(id).tapped);
}
#[test]
fn regaining_control_at_cleanup_never_restarts_the_effect() {
    let mut sc = scene(FROST);
    let src = sc.card(A, Battlefield, SOURCE);
    let id = sc.card(B, Battlefield, "Test Bear");
    sc.card(B, Hand, "Test Borrow");
    let mut s = Script::new(sc.build());
    s.activate(SOURCE).target_object(id).pay().pass_all();
    s.pass()
        .cast("Test Borrow")
        .target_object(src)
        .pay()
        .pass_all();
    assert!(s.st.object(id).tapped);
    upkeep(&mut s, B);
    assert!(!s.st.object(id).tapped);
    assert_eq!(engine_core::layers::controller_of(&s.st, src), A);
}
#[test]
fn several_targets_are_independent_including_an_already_tapped_one() {
    let text = FROST
        .replace(
            "Creature | SubAbility",
            "Creature | TargetMin$ 0 | TargetMax$ 2 | SubAbility",
        )
        .replace("Tap target creature", "Tap up to two target creatures");
    let mut sc = scene(&text);
    sc.card(A, Battlefield, SOURCE);
    let a = sc.card(B, Battlefield, "Test Bear");
    let b = sc.card(B, Battlefield, "Test Bear");
    sc.st.objects.get_mut(&b).unwrap().tapped = true;
    sc.card(A, Hand, "Test Shatter");
    let mut s = Script::new(sc.build());
    s.activate(SOURCE).target_object(a).target_object(b).pay();
    s.cast("Test Shatter")
        .target_object(a)
        .pay()
        .pass_all()
        .pass_all();
    upkeep(&mut s, B);
    assert!(s.st.object(b).tapped);
}
#[test]
fn a_chapter_can_change_hand_size_only_while_its_source_is_controlled() {
    for early in [false, true] {
        let mut sc = scene(FROST);
        sc.cards(A, Hand, &["Test Story", "Test Shatter"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Story").pay().pass_all();
        let saga = s.find(A, Battlefield, "Test Story").unwrap();
        assert_eq!(max_hand_size(&s.st, A), Some(7));
        if early {
            s.cast("Test Shatter").target_object(saga).pay().pass_all();
        }
        s.pass_all();
        if !early {
            assert_eq!(max_hand_size(&s.st, A), None);
            assert_eq!(max_hand_size(&s.st, B), Some(7));
            s.cast("Test Shatter").target_object(saga).pay().pass_all();
        }
        assert_eq!(max_hand_size(&s.st, A), Some(7));
        assert!(s.find(A, Hand, "Forest").is_some());
    }
}
#[test]
fn reject_wrong_step_binding_unrelated_memory_and_other_duration_rules() {
    for bad in [
        FROST.replace("Layer$ CantHappen", "Layer$ Other"),
        FROST.replace("Card.IsRemembered", "Card.Self"),
        FROST.replace("RememberObjects$ Targeted", "RememberObjects$ Remembered"),
        FROST.replace("TurnToController$ You", "TurnToController$ Opponent"),
        BOOK.replace("Affected$ You", "Affected$ Opponent"),
        BOOK.replace("Unlimited\nSVar:End", "4\nSVar:End"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
