//! D-1582. See docs/rules-notes/d1582-optional-target-filter.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WEAVER: &str = "Name:Test Grove Weaver\nManaCost:1\nTypes:Creature Wizard\nPT:1/3\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Quiet | TriggerDescription$ Text.\n\
SVar:Quiet:DB$ Animate | ValidTgts$ Artifact.OppCtrl,Creature.OppCtrl,Planeswalker.OppCtrl | TargetMin$ 0 | TargetMax$ 1 | RemoveAllAbilities$ True | Duration$ UntilYourNextTurn | SubAbility$ Shape\n\
SVar:Shape:DB$ Animate | Defined$ Targeted.Creature | Power$ 3 | Toughness$ 2 | Duration$ UntilYourNextTurn\nOracle:Text.";
const CRANE: &str = "Name:Test Grove Crane\nManaCost:3\nTypes:Artifact Creature Bird\nPT:4/5\nK:Flying\nOracle:Flying";
const RING: &str =
    "Name:Test Grove Circlet\nManaCost:2\nTypes:Artifact\nK:Indestructible\nOracle:Indestructible";
const MIST: &str = "Name:Test Grove Mist\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn attack() -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WEAVER, CRANE, RING, MIST], &[]),
        1582,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let attacker = sc.card(A, Battlefield, "Test Grove Weaver");
    let crane = sc.card(B, Battlefield, "Test Grove Crane");
    sc.counters(crane, CounterKind::PlusOne, 1);
    let ring = sc.card(B, Battlefield, "Test Grove Circlet");
    sc.card(A, Hand, "Test Grove Mist");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        words.contains("up to one target") && words.contains("if it's a creature"),
        "{words}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 2);
    (s, attacker, crane, ring)
}
fn upkeep(s: &mut Script, p: PlayerId) {
    for _ in 0..80 {
        if s.st.turn.active == p
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("no upkeep");
}
#[test]
fn the_creature_loses_abilities_and_changes_base_stats_until_the_controllers_next_turn() {
    let (mut s, attacker, crane, _) = attack();
    s.target_object(crane)
        .cast("Test Grove Mist")
        .target_object(attacker)
        .pass_all()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        upkeep(g, B);
        let c = chars(&g.st, crane);
        assert!(!c.has(Keyword::Flying));
        assert_eq!((c.power, c.toughness), (Some(4), Some(3)));
        upkeep(g, A);
        let c = chars(&g.st, crane);
        assert!(c.has(Keyword::Flying));
        assert_eq!((c.power, c.toughness), (Some(5), Some(6)));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_noncreature_loses_its_abilities_without_becoming_a_creature() {
    let (mut s, _, crane, ring) = attack();
    s.target_object(ring).pass_all();
    let c = chars(&s.st, ring);
    assert!(!c.has(Keyword::Indestructible));
    assert_eq!((c.power, c.toughness), (None, None));
    assert!(chars(&s.st, crane).has(Keyword::Flying));
}
#[test]
fn declining_or_losing_the_target_makes_no_other_permanent_a_target() {
    for removed in [true, false] {
        let (mut s, _, crane, ring) = attack();
        if removed {
            s.target_object(crane)
                .cast("Test Grove Mist")
                .target_object(crane)
                .pass_all();
        } else {
            s.respond(Response::Pick(Vec::new()));
        }
        s.pass_all();
        assert!(chars(&s.st, ring).has(Keyword::Indestructible));
        if !removed {
            assert!(chars(&s.st, crane).has(Keyword::Flying));
        }
    }
}
#[test]
fn ambiguous_targets_remain_blocked() {
    for bad in [
        WEAVER.replace("TargetMax$ 1", "TargetMax$ 2"),
        WEAVER.replace("Targeted.Creature", "Targeted.OppCtrl"),
        WEAVER.replace(
            "Defined$ Targeted.Creature",
            "Defined$ Targeted.Creature | ValidTgts$ Creature",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
