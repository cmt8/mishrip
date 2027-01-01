//! D-1818. Pay an optional mill before choosing from the entire graveyard.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH:&str="Name:Test Den Records
ManaCost:2
Types:Artifact
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Fetch | TriggerDescription$ Text.
SVar:Fetch:AB$ ChangeZone | Cost$ Mill<3> | Origin$ Graveyard | Destination$ Hand | ChangeType$ Fox.Creature+YouOwn | ChangeNum$ 2 | Hidden$ True | SelectPrompt$ Pick your foxes
Oracle:At the beginning of your end step, you may mill three cards. If you do, return up to two Fox creature cards from your graveyard to your hand.";
const FIX: &str = "Name:Test Blue Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:Text.";
const FOX: &str = "Name:Test Red Fox\nManaCost:1\nTypes:Creature Fox\nPT:3/3\nOracle:Text.";
const BAT: &str = "Name:Test Bat\nManaCost:1\nTypes:Creature Bat\nPT:2/1\nOracle:Text.";
fn scene(size: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WATCH, FIX, FOX, BAT], &[]),
        1818,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Den Records");
    sc.card(A, Graveyard, "Test Red Fox");
    sc.card(B, Graveyard, "Test Red Fox");
    sc.card(A, Library, "Test Blue Fox");
    sc.card(A, Library, "Test Bat");
    sc.library(A, "Forest", size - 2);
    sc.library(B, "Forest", 6);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    s
}
#[test]
fn cr_118_12_recover_old_and_new_cards_after_milling() {
    let mut s = scene(3);
    let id = s.find(A, Battlefield, "Test Den Records").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("you may mill three cards. If you do, return up to two Fox creature cards from your graveyard to your hand"),"{text}");
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.st.zones.libraries[A.index()].len(), 3);
    s.pick("mill", |_, o| *o == OptionDesc::Accept)
        .keep_graveyard_order();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert_eq!(s.options().len(), 2);
    assert!(s.st.zones.libraries[A.index()].is_empty());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Pick(vec![0, 1]));
        assert!(g.find(A, Hand, "Test Red Fox").is_some());
        assert!(g.find(A, Hand, "Test Blue Fox").is_some());
        assert!(g.find(B, Graveyard, "Test Red Fox").is_some());
        assert!(g.find(A, Graveyard, "Test Bat").is_some());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_701_17b_insufficient_library_or_decline_never_opens_the_return_choice() {
    for n in [2, 3] {
        let mut s = scene(n);
        if n == 3 {
            s.pick("skip", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.libraries[A.index()].len(), n);
        assert!(s.find(A, Graveyard, "Test Red Fox").is_some());
    }
}
#[test]
fn a_player_can_pay_and_still_return_nothing() {
    let mut s = scene(3);
    s.pick("mill", |_, o| *o == OptionDesc::Accept)
        .keep_graveyard_order()
        .respond(Response::Pick(vec![]));
    assert_eq!(s.st.zones.graveyards[A.index()].len(), 4);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn mismatched_counts_missing_optionality_and_other_graveyards_stay_blocked() {
    for (a, b) in [
        ("Mill<3>", "Mill<4>"),
        ("Mill<3>", "Mill<X>"),
        ("Mill<3>", "Mill<3> T"),
        ("ChangeNum$ 2", "ChangeNum$ 1"),
        ("Fox.Creature", "Fox"),
        ("YouOwn", "OppOwn"),
        ("return up to", "return"),
        ("may mill", "must mill"),
        ("Hidden$ True", "Hidden$ True | Mandatory$ True"),
    ] {
        assert!(!forge_test_blockers(&WATCH.replace(a, b)).is_empty(), "{b}");
    }
}
