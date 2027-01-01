//! D-2730. CR 508.4, 510.4, 603.3d and 608.2b.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Dawn Ninja";
const SCRIPT:&str="Name:Test Dawn Ninja
ManaCost:3
Types:Creature Ninja
PT:4/4
K:Sneak:G
K:First Strike
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Raise | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Raise:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | ValidTgts$ Creature | TargetsWithDefinedController$ TriggeredTarget | TargetMin$ 0 | TargetMax$ 1 | Tapped$ True | Attacking$ TriggeredTarget
Oracle:Sneak {G}\\nPut that creature onto the battlefield under your control. It enters tapped and attacking that player.";
const BIRD: &str = "Name:Test Dawn Bird\nManaCost:2\nTypes:Creature Bird\nPT:3/2\nK:First Strike\nT:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Life | TriggerDescription$ Text.\nSVar:Life:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const BEAR: &str = "Name:Test Dawn Bear\nManaCost:2\nTypes:Creature Bear\nPT:3/2\nOracle:Text.";
const KILL: &str = "Name:Test Cold Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Lose Trail\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn damage(first: bool, model: &str) -> (Script, ObjectId) {
    let text = if first {
        SCRIPT.to_string()
    } else {
        SCRIPT.replace("K:First Strike\n", "")
    };
    assert_eq!(forge_test_blockers(&text), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&text, BIRD, BEAR, KILL, EXILE], &[]),
        2730,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Graveyard, model);
    sc.card(B, Graveyard, model);
    sc.card(C, Graveyard, "Island");
    let card = sc.card(C, Graveyard, model);
    sc.cards(B, Hand, &["Test Cold Cut", "Test Lose Trail"]);
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: C, .. })
        })
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(C).life, 36);
    assert_eq!(
        (s.kind(), s.who()),
        (ChoiceKind::ChooseTargets { slot: 0 }, A)
    );
    assert_eq!(
        s.options(),
        &[OptionDesc::Target {
            target: Target::Object(card)
        }]
    );
    (s, card)
}
#[test]
fn only_creatures_present_at_the_first_step_can_have_struck_first() {
    for first in [true, false] {
        for model in ["Test Dawn Bird", "Test Dawn Bear"] {
            let (mut s, card) = damage(first, model);
            s.target_object(card).pass_all();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            let attacker = s.find(C, Battlefield, model).unwrap();
            assert!(s.st.object(attacker).tapped);
            assert_eq!(chars(&s.st, attacker).controller, A);
            assert!(s.st.stack.is_empty());
            s.pass_all();
            assert_eq!(s.st.player(C).life, if first { 33 } else { 36 });
            assert_eq!(s.st.player(A).life, 40);
            assert_eq!(s.st.player(B).life, 40);
        }
    }
}
#[test]
fn removing_the_source_preserves_the_player_while_removing_the_target_stops_the_return() {
    for source in [false, true] {
        let (mut s, card) = damage(true, "Test Dawn Bird");
        let id = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
        assert!(
            text.contains("that player's graveyard")
                && text.contains("under your control")
                && text.contains("tapped and attacking")
                && text.contains("sneak"),
            "{text}"
        );
        s.target_object(card).pass();
        if source {
            s.cast("Test Cold Cut").target_object(id);
        } else {
            s.cast("Test Lose Trail").target_object(card);
        }
        s.pay().pass_all();
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        if source {
            let attacker = s.find(C, Battlefield, "Test Dawn Bird").unwrap();
            assert!(
                s.st.combat
                    .as_ref()
                    .unwrap()
                    .attackers
                    .iter()
                    .any(|a| a.attacker == attacker && a.defender == C)
            );
        } else {
            assert!(s.find(C, Exile, "Test Dawn Bird").is_some());
            assert!(s.find(C, Battlefield, "Test Dawn Bird").is_none());
        }
        s.pass_all();
        assert_eq!(s.st.player(C).life, if source { 33 } else { 36 });
    }
}
#[test]
fn choose_no_target() {
    let (mut s, _) = damage(true, "Test Dawn Bear");
    s.respond(Response::Pick(vec![])).pass_all();
    assert!(s.find(C, Graveyard, "Test Dawn Bear").is_some());
    assert!(s.find(C, Battlefield, "Test Dawn Bear").is_none());
}
#[test]
fn reject_unlinked_recipients_noncombat_and_changed_destinations() {
    for (from, to) in [
        ("CombatDamage$ True", "CombatDamage$ False"),
        ("TargetMin$ 0", "TargetMin$ 1"),
        ("GainControl$ True", "GainControl$ False"),
        ("ValidTgts$ Creature", "ValidTgts$ Card"),
        (
            "TargetsWithDefinedController$ TriggeredTarget",
            "TargetsWithDefinedController$ You",
        ),
        ("Tapped$ True", "Tapped$ False"),
        ("Attacking$ TriggeredTarget", "Attacking$ True"),
    ] {
        assert!(
            !forge_test_blockers(&SCRIPT.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
