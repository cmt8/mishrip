//! D-1732. See docs/rules-notes/d1732-target-sacrifice.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Wire Wolf";
const WOLF:&str="Name:Test Wire Wolf
ManaCost:4
Types:Creature Wolf
PT:3/4
T:Mode$ Attacks | TriggerZones$ Battlefield | ValidCard$ Card.Self | Execute$ Point
SVar:Point:DB$ Pump | TargetMin$ 0 | TargetMax$ 1 | ValidTgts$ Permanent.nonLand | SubAbility$ Strike
SVar:Strike:DB$ DealDamage | NumDmg$ 3 | UnlessCost$ Sac<1/Permanent.nonLand+targetedBy/chosen object> | Defined$ TargetedController
Oracle:Text.";
const BOX: &str = "Name:Test Brass Box\nManaCost:3\nTypes:Artifact\nOracle:";
const SHIELD: &str = "Name:Test Stone Shield\nManaCost:2\nTypes:Artifact\nS:Mode$ CantSacrifice | ValidCause$ SpellAbility.OppCtrl | ValidCard$ Card.YouCtrl | ForCost$ False\nOracle:Text.";
const SAFE: &str = "Name:Test Lead Box\nManaCost:2\nTypes:Artifact\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True\nOracle:Text.";
const REMOVE: &str =
    "Name:Test Tidy\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";
const LOAN: &str = "Name:Test Lending\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent\nOracle:Text.";
fn scene() -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WOLF, BOX, SHIELD, SAFE, REMOVE, LOAN], &[]),
        1732,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let source = sc.card(A, Battlefield, NAME);
    let target = sc.card(C, Battlefield, "Test Brass Box");
    sc.card(C, Battlefield, "Test Brass Box");
    sc.cards(A, Hand, &["Test Lending", "Test Tidy"]);
    (sc, source, target)
}
fn start(sc: Scenario, attacker: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        words.contains("up to one target nonland permanent") && words.contains("deals 3 damage"),
        "{words}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    s
}
#[test]
fn cr_118_12_the_current_controller_can_only_sacrifice_the_actual_target() {
    for pay in [true, false] {
        let (sc, source, target) = scene();
        let mut s = start(sc, source);
        s.target_object(target).pass_all();
        assert_eq!((s.who(), s.kind()), (C, ChoiceKind::Sacrifice));
        assert_eq!(s.options(), [OptionDesc::Card { card: target }]);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Pick(if pay { vec![0] } else { vec![] }));
            assert_eq!(g.st.player(C).life, if pay { 40 } else { 37 });
            assert_eq!(g.st.player(B).life, 40);
            assert_eq!(g.st.still_there(target), !pay);
            assert_eq!(
                g.count(|e| matches!(e,Event::UnlessPaid{player:C,paid,..}if *paid==pay)),
                1
            );
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn cr_101_2_prohibitions_route_to_the_unpaid_consequence() {
    for opposing in [true, false] {
        let (mut sc, source, mut target) = scene();
        if opposing {
            sc.card(C, Battlefield, "Test Stone Shield");
        } else {
            target = sc.card(C, Battlefield, "Test Lead Box");
        }
        let mut s = start(sc, source);
        s.target_object(target).pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.still_there(target));
        assert_eq!(s.st.player(C).life, 37);
        assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
    }
}
#[test]
fn after_control_changes_your_own_sacrifice_is_allowed_and_the_owner_gets_the_card() {
    let (mut sc, source, target) = scene();
    sc.card(A, Battlefield, "Test Stone Shield");
    sc.card(C, Battlefield, "Test Stone Shield");
    let mut s = start(sc, source);
    s.target_object(target)
        .cast("Test Lending")
        .target_object(target)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::Sacrifice));
    s.respond(Response::Pick(vec![0]));
    let moved = s.find(C, Graveyard, "Test Brass Box").unwrap();
    assert_eq!(
        s.count(|e| matches!(e,Event::Sacrificed{player:A,object} if *object==moved)),
        1
    );
}
#[test]
fn no_damage_without_a_legal_target_but_the_trigger_outlives_its_source() {
    for removed in ["nothing", "target", "source"] {
        let (sc, source, target) = scene();
        let mut s = start(sc, source);
        if removed == "nothing" {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(target)
                .cast("Test Tidy")
                .target_object(if removed == "target" { target } else { source })
                .pay()
                .pass_all();
        }
        s.pass_all();
        if removed == "source" {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(
            s.st.player(C).life,
            if removed == "source" { 37 } else { 40 }
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(removed == "target")
        );
    }
}
#[test]
fn reject_other_payers_other_sacrifices_and_unchecked_targeting_modifiers() {
    for bad in [
        WOLF.replace("TargetedController", "You"),
        WOLF.replace("Sac<1/", "Sac<2/"),
        WOLF.replace("nonLand+targetedBy", "Red+targetedBy"),
        WOLF.replace("TargetMin$ 0", "TargetMin$ 1"),
        WOLF.replace("DB$ Pump", "DB$ Pump | NumAtt$ 2"),
        WOLF.replace("NumDmg$ 3", "NumDmg$ 3 | UnlessPayer$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
