//! D-2308. CR 603.7c–e. See docs/rules-notes/d2308-delayed-return-controller.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::controller_of, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WALKER: &str = "Test Fog Keeper";
const OWL: &str = "Test Fog Owl";
const KEEP: &str="Name:Test Fog Keeper
ManaCost:0
Types:Legendary Planeswalker Keeper
Loyalty:3
A:AB$ ChangeZone | Cost$ AddCounter<2/LOYALTY> | Planeswalker$ True | ValidTgts$ Permanent.YouOwn | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Later | SpellDescription$ Text.
SVar:Later:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Back | RememberObjects$ RememberedLKI | TriggerDescription$ Text. | SubAbility$ Forget
SVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ DelayTriggerRememberedLKI
SVar:Forget:DB$ Cleanup | ClearRemembered$ True
Oracle:[+2]: Exile target permanent you own. Return it to the battlefield under your control at the beginning of the next end step.";
const BIRD:&str="Name:Test Fog Owl
ManaCost:2
Types:Creature Bird
PT:2/3
A:AB$ ChangeZone | Cost$ U | Defined$ Self | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Wait | SpellDescription$ Text.
SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Back | RememberObjects$ Remembered | TriggerDescription$ Text.
SVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ DelayTriggerRememberedLKI
Oracle:{U}: Exile this creature. Return it to the battlefield under your control at the beginning of the next end step.";
const TAKE: &str = "Name:Test Fog Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Fog Net\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Planeswalker | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[KEEP, BIRD, TAKE, REMOVE], &[]),
        2308,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
#[test]
fn a_permanent_i_own_can_return_after_the_walker_leaves() {
    let mut sc = scene();
    let mine = sc.card(A, Battlefield, OWL);
    let theirs = sc.card(B, Battlefield, OWL);
    sc.cards(A, Hand, &[WALKER, "Test Fog Net"]);
    sc.card(B, Hand, "Test Fog Loan");
    let mut s = Script::new(sc.build());
    s.cast(WALKER).pass_all();
    let keeper = s.find(A, Battlefield, WALKER).unwrap();
    let text = rules_text(s.st.card_def(keeper)).join(" ");
    assert!(
        text.contains("under your control") && text.contains("next end step"),
        "{text}"
    );
    s.pass()
        .cast("Test Fog Loan")
        .target_object(mine)
        .pass_all();
    assert_eq!(controller_of(&s.st, mine), B);
    s.activate(WALKER);
    assert!(!s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Object(theirs)
        }));
    s.target_object(mine).pay().pass_all();
    assert_eq!(s.st.object(keeper).counters_of(CounterKind::LOYALTY), 5);
    let away = s.find(A, Exile, OWL).unwrap();
    s.cast("Test Fog Net").target_object(keeper).pass_all();
    assert!(s.find(A, Graveyard, WALKER).is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.stack[0].controller, A);
        g.pass_all();
        let returned = g.find(A, Battlefield, OWL).unwrap();
        assert_ne!(returned, away);
        assert_eq!(controller_of(&g.st, returned), A);
        assert_eq!(controller_of(&g.st, theirs), B);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_borrower_returns_the_source_to_themselves() {
    let mut sc = scene();
    let borrowed = sc.card(B, Battlefield, OWL);
    sc.card(A, Battlefield, "Island");
    sc.card(A, Hand, "Test Fog Loan");
    let mut s = Script::new(sc.build());
    s.cast("Test Fog Loan").target_object(borrowed).pass_all();
    s.activate(OWL).pay().pass_all();
    assert!(s.find(B, Exile, OWL).is_some());
    s.pass_all().pass_all();
    let returned = s.find(B, Battlefield, OWL).unwrap();
    assert_eq!(controller_of(&s.st, returned), A);
    assert_ne!(borrowed, returned);
}
#[test]
fn unsupported_variants_stay_blocked() {
    for bad in [
        KEEP.replace("YouOwn", "YouCtrl"),
        KEEP.replace("End of Turn", "Upkeep"),
        BIRD.replace("End of Turn", "Upkeep"),
        BIRD.replace("Origin$ Exile", "Origin$ Hand"),
        BIRD.replace("Defined$ DelayTriggerRememberedLKI", "Defined$ Self"),
        BIRD.replace("under your control", "under its owner's control"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
