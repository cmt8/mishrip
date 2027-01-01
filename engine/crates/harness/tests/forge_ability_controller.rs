//! D-1372. See docs/rules-notes/d1372-ability-controller.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::controller_of,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const VISITOR:&str="Name:Test Visiting Judge
ManaCost:0
Types:Creature Bird
PT:2/4
K:Flash
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Menu | TriggerDescription$ Text.
SVar:Menu:DB$ Charm | MinCharmNum$ 0 | Choices$ Deny,Destroy
SVar:Deny:DB$ Counter | TargetType$ Spell,Activated,Triggered | ValidTgts$ Card,Emblem | RememberForCounter$ True | SubAbility$ Grant
SVar:Destroy:DB$ Destroy | ValidTgts$ Creature.Other,Planeswalker.Other | SubAbility$ Grant
SVar:Grant:DB$ Draw | Defined$ TargetedController | NumCards$ 2
Oracle:Flash";
const TAX: &str = "Name:Test Refusal\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell,Activated,Triggered | ValidTgts$ Card,Emblem | SubAbility$ Charge\nSVar:Charge:DB$ LoseLife | Defined$ TargetedController | LifeAmount$ X\nSVar:X:Count$Valid Creature.YouCtrl\nOracle:Text.";
const UNIT: &str = "Name:Test Patient Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nA:AB$ GainLife | Cost$ T | LifeAmount$ 5 | SpellDescription$ Text.\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Reward | TriggerDescription$ Text.\nSVar:Reward:DB$ GainLife | LifeAmount$ 4\nOracle:Text.";
const CLAIM: &str = "Name:Test Transfer\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const REBUKE: &str = "Name:Test Objection\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const SAFE: &str = "Name:Test Shielded Request\nManaCost:0\nTypes:Instant\nR:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[VISITOR, TAX, UNIT, CLAIM, REBUKE, SAFE], &[]),
        1372,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(B, Hand, "Test Visiting Judge");
    sc
}
#[test]
fn cr_113_8_ability_controller_remains_the_activator_after_source_control_changes() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, "Test Patient Bird");
    sc.card(C, Hand, "Test Transfer");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(B, Hand, "Test Visiting Judge").unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("up to one") && text.contains("its controller draws"),
        "{text}"
    );
    s.activate("Test Patient Bird").pass();
    let ability = s.st.stack[0].id;
    s.cast("Test Visiting Judge")
        .pass_all()
        .mode(0)
        .target_object(ability);
    s.pass()
        .pass()
        .cast("Test Transfer")
        .target_object(source)
        .pass_all();
    assert_eq!(controller_of(&s.st, source), C);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
    assert!(s.st.zones.hands[C.index()].is_empty());
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn cr_608_2b_no_draw_after_a_prior_counter_removes_the_sole_target() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Patient Bird");
    sc.card(A, Hand, "Test Objection");
    let mut s = Script::new(sc.build());
    s.activate("Test Patient Bird").pass();
    let ability = s.st.stack[0].id;
    s.cast("Test Visiting Judge")
        .pass_all()
        .mode(0)
        .target_object(ability);
    s.cast("Test Objection")
        .target_object(ability)
        .pass_all()
        .pass_all();
    assert!(s.st.zones.hands[A.index()].is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
}
#[test]
fn cr_609_3_counter_failure_does_not_cancel_the_draw() {
    for uncounterable in [false, true] {
        let mut sc = scene();
        let spell = if uncounterable {
            "Test Shielded Request"
        } else {
            "Test Patient Bird"
        };
        sc.card(A, Hand, spell);
        let mut s = Script::new(sc.build());
        s.cast(spell).pass();
        let id = s.st.stack[0].id;
        s.cast("Test Visiting Judge")
            .pass_all()
            .mode(0)
            .target_object(id)
            .pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), 2);
        assert_eq!(s.st.stack.len(), usize::from(uncounterable));
        if uncounterable {
            s.pass_all();
            assert_eq!(s.st.player(A).life, 43);
        }
    }
}
#[test]
fn cr_608_2h_another_target_and_its_last_controller_or_choose_no_mode() {
    for decline in [false, true] {
        let mut sc = scene();
        let other = sc.card(C, Battlefield, "Test Patient Bird");
        let mut s = Script::new(sc.build());
        s.pass().cast("Test Visiting Judge").pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseModes);
        if decline {
            s.respond(Response::Pick(Vec::new()));
            assert!(s.st.stack.is_empty());
            assert!(s.st.zones.hands[C.index()].is_empty());
        } else {
            s.mode(1);
            assert_eq!(
                s.options(),
                &[OptionDesc::Target {
                    target: Target::Object(other)
                }]
            );
            s.target_object(other).pass_all();
            assert_eq!(s.st.zones.hands[C.index()].len(), 2);
            assert!(s.find(C, Graveyard, "Test Patient Bird").is_some());
        }
    }
}
#[test]
fn a_triggered_ability_has_a_controller_after_it_is_removed() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Patient Bird");
    sc.card(B, Hand, "Test Refusal");
    sc.cards(B, Battlefield, &["Test Patient Bird"; 3]);
    let mut s = Script::new(sc.build());
    s.cast("Test Patient Bird").pass_all().pass();
    let trigger = s.st.stack[0].id;
    s.cast("Test Refusal").target_object(trigger).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 37);
    assert_eq!(s.st.player(B).life, 40);
}
#[test]
fn unrecognized_memory_or_ability_ownership_stays_blocked() {
    for bad in [
        VISITOR.replace("RememberForCounter$ True", "RememberForCounter$ False"),
        VISITOR.replace("TargetedController", "TargetedOwner"),
        VISITOR.replace(
            "DB$ Draw | Defined$ TargetedController",
            "DB$ Draw | Defined$ You",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
