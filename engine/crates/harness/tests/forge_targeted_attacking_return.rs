//! D-2309. CR 118.12, 508.3–4, 608.2b. See docs/rules-notes/d2309-targeted-attacking-return.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LEAD: &str = "Test Amber Caller";
const BIRD: &str = "Test Amber Swift";
const CALL:&str="Name:Test Amber Caller
ManaCost:3
Types:Creature Human
PT:3/2
T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Wake | TriggerDescription$ Text.
SVar:Wake:AB$ ChangeZone | Cost$ WB WB | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl+powerLE2 | Tapped$ True | Attacking$ True
Oracle:Test. If you do, return target creature card with power 2 or less from your graveyard to the battlefield tapped and attacking.";
const FLY: &str = "Name:Test Amber Swift
ManaCost:2
Types:Creature Bird
PT:2/3
K:Defender
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Grow | TriggerDescription$ Text.
SVar:Grow:DB$ GainLife | LifeAmount$ 2
Oracle:Defender";
const OUT: &str = "Name:Test Amber Fire\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn setup(source: &str) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[source, FLY, OUT], &[]),
        2309,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Plains", "Swamp"]);
    let id = sc.card(A, Battlefield, LEAD);
    let card = sc.card(A, Graveyard, BIRD);
    let large = sc.card(A, Graveyard, LEAD);
    let other = sc.card(B, Graveyard, BIRD);
    sc.card(A, Hand, "Test Amber Fire");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("tapped and attacking"), "{text}");
    s.pass_all().pass_all();
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    (s, card, large, other)
}
fn payment(s: &mut Script, yes: bool) {
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| {
        if yes {
            matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    })
    .pay();
}
fn defender(s: &mut Script) {
    let id = s.find(A, Battlefield, BIRD).unwrap();
    assert!(s.st.object(id).tapped);
    assert_eq!(s.kind(), ChoiceKind::ChooseDefender { attacker: id });
    s.pick("another opponent", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: C,
        }
    });
    assert!(s.st.stack.is_empty());
    assert!(
        s.st.combat
            .as_ref()
            .unwrap()
            .attackers
            .iter()
            .any(|a| a.attacker == id && a.defender == C)
    );
    s.st.check_invariants().unwrap();
}
#[test]
fn choose_a_legal_target_before_the_optional_hybrid_payment() {
    for pay in [false, true] {
        let (mut s, card, large, other) = setup(CALL);
        for id in [large, other] {
            assert!(!s.has(|_, o| *o
                == OptionDesc::Target {
                    target: Target::Object(id)
                }));
        }
        s.target_object(card).pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            payment(g, pay);
            if pay {
                defender(g);
            } else {
                assert!(g.find(A, Graveyard, BIRD).is_some());
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn missing_target_at_resolution_skips_payment() {
    let (mut s, card, _, _) = setup(CALL);
    s.target_object(card)
        .cast("Test Amber Fire")
        .target_object(card)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Exile, BIRD).is_some());
    assert!(!s.st.object(s.find(A, Battlefield, "Swamp").unwrap()).tapped);
}
#[test]
fn direct_returns_and_mana_value_limits() {
    for filter in ["Creature.YouCtrl", "Creature.YouCtrl+cmcLE2"] {
        let source = CALL
            .replace("AB$ ChangeZone | Cost$ WB WB", "DB$ ChangeZone")
            .replace("Creature.YouCtrl+powerLE2", filter)
            .replace(
                "If you do, return target creature card with power 2 or less",
                "Return target creature card",
            );
        let (mut s, card, large, _) = setup(&source);
        assert_eq!(
            s.has(|_, o| *o
                == OptionDesc::Target {
                    target: Target::Object(large)
                }),
            filter == "Creature.YouCtrl"
        );
        s.target_object(card).pass_all();
        defender(&mut s);
    }
}
#[test]
fn keep_different_targets_and_attack_conditions_blocked() {
    for bad in [
        CALL.replace("Tapped$ True", "Tapped$ False"),
        CALL.replace("Attacking$ True", "Attacking$ False"),
        CALL.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        CALL.replace("Card.Self", "Creature.YouCtrl"),
        CALL.replace("If you do", "When you do"),
        CALL.replace("tapped and attacking.", "tapped and attacking that player."),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
