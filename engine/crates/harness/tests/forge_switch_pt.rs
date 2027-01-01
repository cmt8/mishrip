//! D-287. Invented cards. See docs/rules-notes/d287-switch-pt.md.
use card_model::{CounterKind, Keyword};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BODY: &str = "Name:Test Blue Bear\nManaCost:0\nTypes:Creature Bear\nPT:1/4\nOracle:Text.";
const SWAP: &str = "Name:Test Blue Swap\nManaCost:0\nTypes:Instant\n\
    A:SP$ Pump | ValidTgts$ Creature | KW$ HIDDEN CARDNAME's power and toughness are switched | SpellDescription$ Text.\nOracle:Text.";
const WAVE: &str = "Name:Test Blue Wave\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ PumpAll | ValidCards$ Creature | KW$ HIDDEN CARDNAME's power and toughness are switched | SpellDescription$ Text.\nOracle:Text.";
const PLUS: &str = "Name:Test Blue Spark\nManaCost:0\nTypes:Instant\n\
    A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +3 | NumDef$ +1 | SpellDescription$ Text.\nOracle:Text.";
const ERASE: &str = "Name:Test Blue Veil\nManaCost:0\nTypes:Instant\n\
    A:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const TURNER: &str = "Name:Test Blue Adept\nManaCost:0\nTypes:Creature Human\nPT:2/5\n\
    A:AB$ Pump | Cost$ 0 | Defined$ Self | KW$ Flying & HIDDEN CARDNAME's power and toughness are switched | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BODY, SWAP, WAVE, PLUS, ERASE, TURNER], &[]),
        287,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 20);
    }
    sc
}

fn pt(s: &Script, id: ObjectId) -> (i32, i32) {
    let c = chars(&s.st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}

#[test]
fn cr_613_4d_later_modifications_apply_before_both_switches() {
    let mut sc = setup();
    let body = sc.card(A, Battlefield, "Test Blue Bear");
    sc.counters(body, CounterKind::PlusOne, 2);
    sc.cards(
        A,
        Hand,
        &["Test Blue Swap", "Test Blue Swap", "Test Blue Spark"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Blue Swap")
        .target_object(body)
        .pay()
        .pass_all();
    assert_eq!(pt(&s, body), (6, 3));
    s.cast("Test Blue Spark")
        .target_object(body)
        .pay()
        .pass_all();
    assert_eq!(pt(&s, body), (7, 6));
    s.st = harness::load_json(&harness::save_json(&s.st)).unwrap();
    s.cast("Test Blue Swap")
        .target_object(body)
        .pay()
        .pass_all();
    assert_eq!(pt(&s, body), (6, 7));
}

#[test]
fn cr_613_1f_the_switch_is_not_a_granted_ability() {
    let mut sc = setup();
    let body = sc.card(A, Battlefield, "Test Blue Adept");
    sc.card(A, Hand, "Test Blue Veil");
    let mut s = Script::new(sc.build());
    s.activate("Test Blue Adept").pay().pass_all();
    assert!(chars(&s.st, body).has(Keyword::Flying));
    assert_eq!(pt(&s, body), (5, 2));
    s.cast("Test Blue Veil")
        .target_object(body)
        .pay()
        .pass_all();
    assert!(!chars(&s.st, body).has(Keyword::Flying));
    assert_eq!(pt(&s, body), (5, 2));
    for _ in 0..80 {
        if s.st.turn.step == Step::Upkeep {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(pt(&s, body), (2, 5));
}

#[test]
fn cr_611_2c_only_creatures_in_the_original_set_are_switched() {
    let mut sc = setup();
    let body = sc.card(B, Battlefield, "Test Blue Bear");
    let hand = sc.card(A, Hand, "Test Blue Bear");
    let yard = sc.card(A, Graveyard, "Test Blue Bear");
    sc.card(A, Hand, "Test Blue Wave");
    let mut s = Script::new(sc.build());
    s.cast("Test Blue Wave").pay().pass_all();
    assert_eq!(pt(&s, body), (4, 1));
    assert_eq!(pt(&s, hand), (1, 4));
    assert_eq!(pt(&s, yard), (1, 4));
    s.cast("Test Blue Bear").pay().pass_all();
    let later = s.find(A, Battlefield, "Test Blue Bear").unwrap();
    assert_eq!(pt(&s, later), (1, 4));
}

#[test]
fn switch_refuses_unsupported_durations_zones_and_near_spellings() {
    for bad in [
        SWAP.replace("ValidTgts$ Creature", "ValidTgts$ Creature | TgtZone$ Hand"),
        SWAP.replace(
            "ValidTgts$ Creature",
            "ValidTgts$ Creature | Duration$ UntilUntapped",
        ),
        SWAP.replace("are switched", "are switched twice"),
        WAVE.replace("are switched", "are switched & Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
