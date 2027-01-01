//! D-1679. See docs/rules-notes/d1679-source-creature-type.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test River Envoy";
const ENVOY:&str="Name:Test River Envoy\nManaCost:0\nTypes:Creature Fox\nPT:1/3
K:ETBReplacement:Other:Type
SVar:Type:DB$ ChooseType | Type$ Creature | SpellDescription$ Text.
S:Mode$ Continuous | AffectedDefined$ Self | AddType$ ChosenType | Description$ Text.
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Study | TriggerDescription$ Text.
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Study | TriggerDescription$ Text.
SVar:Study:AB$ Discard | Cost$ Draw<X/You> | NumCards$ 1 | Mode$ TgtChoose | Defined$ You
SVar:X:Count$Valid Creature.Other+sharesCreatureTypeWith+YouCtrl
Oracle:Choose a creature type and add the chosen type.";
const FROG: &str = "Name:Test Pond Frog\nManaCost:2\nTypes:Creature Frog\nPT:2/2\nOracle:";
const TWO: &str = "Name:Test Pond Friend\nManaCost:1\nTypes:Creature Fox Frog\nPT:1/1\nOracle:";
const CAT: &str = "Name:Test Pond Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";
const SEND: &str = "Name:Test Run Home\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn setup(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ENVOY, FROG, TWO, CAT, SEND], &[]),
        1679,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Test Run Home");
    sc.card(B, Battlefield, "Test Pond Friend");
    sc
}
fn enter(mut sc: Scenario) -> Script {
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    s.pick(
        "Frog",
        |_, o| matches!(o,OptionDesc::CreatureType{name} if name.name()=="Frog"),
    );
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("other creatures you control that share a creature type with it"),
        "{text}"
    );
    s
}
fn accept(s: &mut Script, want: u32) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("draw", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.player(A).drawn_this_turn, want);
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.player(A).discarded_this_turn, 1);
}
#[test]
fn cr_608_2h_count_matching_creatures_once_even_after_the_entrant_leaves() {
    for leave in [true, false] {
        let mut sc = setup(Step::PrecombatMain);
        sc.cards(
            A,
            Battlefield,
            &["Test Pond Frog", "Test Pond Friend", "Test Pond Cat"],
        );
        let mut s = enter(sc);
        if leave {
            s.cast("Test Run Home").target(NAME).pay().pass_all();
        }
        accept(&mut s, 2);
    }
}
#[test]
fn cr_118_12_zero_can_still_pay_for_the_following_discard() {
    let mut s = enter(setup(Step::PrecombatMain));
    accept(&mut s, 0);
    let mut s = enter(setup(Step::PrecombatMain));
    s.pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.player(A).discarded_this_turn, 0);
}
#[test]
fn cr_508_1_the_attacker_is_the_same_subject_but_peers_are_checked_at_resolution() {
    let mut sc = setup(Step::BeginningOfCombat);
    let id = sc.card(A, Battlefield, NAME);
    let peers = sc.cards(A, Battlefield, &["Test Pond Friend", "Test Pond Friend"]);
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.cast("Test Run Home")
        .target_object(peers[0])
        .pay()
        .pass_all();
    accept(&mut s, 1);
}
#[test]
fn refuse_a_source_that_may_differ_from_the_event_subject() {
    for bad in [
        ENVOY.replace("Card.Self", "Creature.YouCtrl"),
        ENVOY.replace("sharesCreatureTypeWith", "sharesCreatureTypeWith Other"),
        ENVOY.replace("+YouCtrl", "+Other+YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
