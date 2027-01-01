//! D-1029. See docs/rules-notes/d1029-paired-source-target.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MASK:&str="Name:Test Battle Mask
ManaCost:0
Types:Creature Shapeshifter
PT:1/1
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Mirror | TriggerDescription$ You may copy another target creature you control. If you do, both creatures rush.
SVar:Mirror:DB$ Clone | ValidTgts$ Creature.Other+YouCtrl | NewName$ Test Battle Mask | Duration$ UntilEndOfTurn | SubAbility$ Boost
SVar:Boost:DB$ Pump | Defined$ Targeted & Self | NumAtt$ +3 | KW$ Haste | ConditionPresent$ Card.Self | SubAbility$ Rush
SVar:Rush:DB$ Effect | StaticAbilities$ Fight | ForgetOnMoved$ Battlefield | RememberObjects$ Targeted & Self | ConditionPresent$ Card.Self
SVar:Fight:Mode$ MustAttack | ValidCreature$ Creature.IsRemembered | Description$ Text.
Oracle:You may copy another target creature you control.";
const BAT: &str =
    "Name:Test Dusk Bat\nManaCost:0\nTypes:Creature Bat\nPT:2/3\nK:Flying\nOracle:Flying";
const BOUNCE: &str = "Name:Test Return\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const M: &str = "Test Battle Mask";
const F: &str = "Test Dusk Bat";
fn combat() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MASK, BAT, BOUNCE, ECHO], &[]),
        1029,
    );
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(B, Battlefield, F);
    sc.cards(A, Hand, &[M, F, "Test Return", "Test Echo"]);
    let mut s = Script::new(sc.build());
    s.cast(M).pass_all().cast(F).pass_all();
    let mask = s.find(A, Battlefield, M).unwrap();
    let bat = s.find(A, Battlefield, F).unwrap();
    let text = rules_text(s.st.card_def(mask)).join(" ");
    assert!(
        text.contains("haste") && text.contains("attacks") && text.contains("copy"),
        "{text}"
    );
    s.pass_all();
    assert!(!text.contains("if it's on the battlefield"), "{text}");
    assert_eq!(s.options().len(), 1);
    s.target_object(bat);
    (s, mask, bat)
}
fn copy(s: &mut Script) {
    s.pass_all().pick("yes", |_, o| *o == OptionDesc::Accept);
}
#[test]
fn effects_after_a_copy_are_not_copiable_and_both_creatures_have_to_attack() {
    let (mut s, mask, bat) = combat();
    copy(&mut s);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    for (id, name) in [(mask, M), (bat, F)] {
        let c = chars(&s.st, id);
        assert_eq!(c.name, name);
        assert_eq!((c.power, c.toughness), (Some(5), Some(3)));
        assert!(c.has(Keyword::Flying) && c.has(Keyword::Haste));
    }
    s.cast("Test Echo").target_object(mask).pass_all();
    let echo = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| s.st.object(id).is_token)
        .unwrap();
    let c = chars(&s.st, echo);
    assert_eq!(c.name, M);
    assert_eq!(c.power, Some(2));
    assert!(!c.has(Keyword::Haste));
    s.pass_all();
    for _ in 0..2 {
        assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        s.respond(Response::Pick(vec![0]));
    }
}
#[test]
fn later_departure_keeps_the_requirement_on_the_other_and_cleanup_expires_the_copy() {
    let (mut s, mask, bat) = combat();
    copy(&mut s);
    s.cast("Test Return")
        .target_object(bat)
        .pass_all()
        .pass_all();
    assert_eq!(
        s.options(),
        &[OptionDesc::Attack {
            attacker: mask,
            defender: B
        }]
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.respond(Response::Pick(vec![0]));
    for _ in 0..12 {
        if s.st.turn.active != A {
            break;
        }
        if s.kind() == ChoiceKind::DeclareBlockers {
            s.respond(Response::Pick(vec![]));
        } else {
            s.pass_all();
        }
    }
    assert_eq!(s.st.turn.active, B);
    let c = chars(&s.st, mask);
    assert_eq!(c.power, Some(1));
    assert!(!c.has(Keyword::Haste));
    assert!(s.st.lasting.is_empty());
}
#[test]
fn decline_or_a_source_missing_on_resolution_leaves_the_target_unchanged() {
    for missing in [false, true] {
        let (mut s, mask, bat) = combat();
        if missing {
            s.cast("Test Return").target_object(mask).pass_all();
            copy(&mut s);
        } else {
            s.pass_all()
                .pick("decline", |_, o| *o == OptionDesc::Decline);
            assert_eq!(chars(&s.st, mask).power, Some(1));
        }
        let c = chars(&s.st, bat);
        assert_eq!(c.power, Some(2));
        assert!(!c.has(Keyword::Haste));
        assert!(s.st.lasting.is_empty());
    }
}
#[test]
fn losing_the_target_removes_the_whole_trigger_before_the_optional_decision() {
    let (mut s, mask, bat) = combat();
    s.cast("Test Return")
        .target_object(bat)
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert_eq!(chars(&s.st, mask).power, Some(1));
    assert!(s.st.lasting.is_empty());
}
#[test]
fn ambiguous_pairs_and_other_zones_are_rejected() {
    for bad in [
        MASK.replace("Creature.Other+YouCtrl", "Creature.YouCtrl"),
        MASK.replace(
            "Creature.Other+YouCtrl",
            "Creature.Other+YouCtrl | TargetMin$ 0 | TargetMax$ 1",
        ),
        MASK.replace(
            "ConditionPresent$ Card.Self",
            "ConditionPresent$ Card.Self | ConditionZone$ Graveyard",
        ),
        MASK.replace(
            "ForgetOnMoved$ Battlefield",
            "ForgetOnMoved$ Battlefield | Duration$ Permanent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
