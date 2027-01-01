//! D-1413. Finish gaining control of the group before one temptation.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const STORY: &str = "Name:Test Stolen Wings\nManaCost:0\nTypes:Enchantment Saga\nK:Chapter:2:Take,Heal\n\
SVar:Take:DB$ GainControl | ValidTgts$ Creature.OppCtrl | TargetMin$ 0 | TargetMax$ Groups | TargetsForEachPlayer$ True | LoseControl$ EOT | Untap$ True | AddKWs$ Haste | SubAbility$ Tempt | SpellDescription$ Text.\n\
SVar:Groups:PlayerCountOpponents$Amount\n\
SVar:Tempt:DB$ RingTemptsYou\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const OWL: &str = "Name:Test Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const BREAK: &str = "Name:Test Downpour\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup(choose: [bool; 2]) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[STORY, OWL, BREAK], &[]),
        1413,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let saga = sc.card(A, Hand, "Test Stolen Wings");
    sc.card(A, Hand, "Test Downpour");
    let b = sc.card(B, Battlefield, "Test Owl");
    let c = sc.card(C, Battlefield, "Test Owl");
    for id in [b, c] {
        sc.tapped(id);
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(saga)).join(" ");
    assert!(
        text.contains("For each opponent") && text.contains("Untap those"),
        "{text}"
    );
    assert_eq!(text.matches("the Ring tempts you").count(), 1, "{text}");
    s.cast("Test Stolen Wings").pass_all();
    for (id, take) in [b, c].into_iter().zip(choose) {
        if take {
            s.target_object(id);
        } else {
            s.respond(Response::Pick(vec![]));
        }
    }
    (s, b, c)
}
#[test]
fn both_new_creatures_can_be_the_one_bearer() {
    let (mut s, b, c) = setup([true, true]);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseRingBearer);
    assert_eq!(s.options().len(), 2);
    for id in [b, c] {
        assert!(s.options().contains(&OptionDesc::Card { card: id }));
        assert!(!s.st.object(id).tapped);
        let creature = chars(&s.st, id);
        assert_eq!(creature.controller, A);
        assert!(creature.has(Keyword::Haste));
    }
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pick("bearer", |_, o| *o == OptionDesc::Card { card: c });
        assert_eq!(g.st.ring_bearer(A), Some(c));
        assert_eq!(g.count(|e| matches!(e, Event::Tempted { .. })), 1);
        g.pass_all().pass_all();
        assert_eq!(chars(&g.st, c).controller, C);
        assert_eq!(g.st.ring_bearer(A), None);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn legal_empty_group_still_tempts_the_controller_once() {
    let (mut s, b, c) = setup([false, false]);
    s.pass_all();
    assert_eq!(
        s.count(|e| matches!(e, Event::Tempted { bearer: None, .. })),
        1
    );
    for id in [b, c] {
        assert!(s.st.object(id).tapped);
    }
}
#[test]
fn only_losing_the_last_target_prevents_temptation() {
    for other in [false, true] {
        let (mut s, b, c) = setup([true, other]);
        s.cast("Test Downpour")
            .target_object(b)
            .pass_all()
            .pass_all();
        if other && s.kind() == ChoiceKind::ChooseRingBearer {
            s.pick("survivor", |_, o| *o == OptionDesc::Card { card: c });
        }
        assert_eq!(s.st.ring_bearer(A), other.then_some(c));
        assert_eq!(
            s.count(|e| matches!(e, Event::Tempted { .. })),
            usize::from(other)
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(!other)
        );
    }
}
#[test]
fn other_recipients_and_chained_instructions_stay_blocked() {
    for bad in [
        STORY.replace("DB$ RingTemptsYou", "DB$ RingTemptsYou | Defined$ Targeted"),
        STORY.replace("DB$ RingTemptsYou", "DB$ RingTemptsYou | SubAbility$ Heal"),
        STORY.replace("SubAbility$ Tempt", "SubAbility$ Heal"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
