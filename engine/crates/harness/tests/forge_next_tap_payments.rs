//! D-511. See docs/rules-notes/d511-next-tap-payments.md.
use card_model::Keyword;
use engine_core::mana::ManaType::{Blue, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HALL: &str = "Name:Test Tool Annex\nManaCost:no cost\nTypes:Land\n\
A:AB$ Effect | Cost$ U T | StaticAbilities$ Tools | ForgetOnCast$ Card.YouCtrl | SpellDescription$ Text.\n\
SVar:Tools:Mode$ Continuous | Affected$ Card.YouCtrl | AffectedZone$ Stack | AddKeyword$ Improvise | Description$ Text.\nOracle:Text.";
const AUX: &str = "Name:Test Tool Ring\nManaCost:1\nTypes:Artifact\nOracle:";
const ELF: &str = "Name:Test Tool Clerk\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nOracle:";
const NOTE: &str = "Name:Test Written Note\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Tiny Note\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CRUSH: &str = "Name:Test Sinkhole Burst\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
fn scene(hall: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[hall, AUX, ELF, NOTE, FREE, CRUSH], &[]),
        511,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &["Test Tool Annex", "Island"]);
    sc.cards(
        A,
        Hand,
        &["Test Written Note", "Test Tiny Note", "Test Tool Clerk"],
    );
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_611_2_grant_survives_the_source_and_waits_for_payment() {
    let mut sc = scene(HALL);
    let ring = sc.card(A, Battlefield, "Test Tool Ring");
    sc.card(A, Hand, "Test Sinkhole Burst");
    let mut s = Script::new(sc.build());
    s.activate("Test Tool Annex").tap("Island", Blue);
    assert!(!s.can_cast("Test Written Note"));
    s.cast("Test Sinkhole Burst")
        .target("Test Tool Annex")
        .pass_all()
        .pass_all();
    assert!(s.can_cast("Test Written Note"));
    assert!(!s.can_cast("Test Tool Clerk"));
    assert_eq!(
        player_view(&s.st, B).players[0].next_tap_payments,
        [Keyword::Improvise]
    );
    // D-1843. Keep the original pending payment format alongside
    // grants of triggered abilities to the next spell.
    let saved = save_json(&s.st);
    let wire: serde_json::Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        wire["players"][0]["next_tap_payments"][0]["keyword"],
        "Improvise"
    );
    s.st = load_json(&saved).unwrap();
    s.cast("Test Written Note");
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("pay with artifact", |_, o| {
            *o == OptionDesc::TapToPay {
                source: ring,
                mana: None,
            }
        });
        assert!(g.st.object(ring).tapped);
        let spell = g.st.stack[0].id;
        assert!(engine_core::layers::chars(&g.st, spell).has(Keyword::Improvise));
        assert!(
            player_view(&g.st, A).players[0]
                .next_tap_payments
                .is_empty()
        );
        g.pass_all();
        assert_eq!(g.st.player(A).life, 21);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_601_2i_all_instructions_are_used_by_a_zero_mana_spell() {
    let mut sc = scene(HALL);
    sc.cards(
        A,
        Battlefield,
        &["Test Tool Annex", "Island", "Test Tool Ring"],
    );
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        s.activate("Test Tool Annex").tap("Island", Blue).pass_all();
    }
    assert!(s.can_cast("Test Written Note"));
    s.cast("Test Tiny Note").pass_all();
    assert!(!s.can_cast("Test Written Note"));
}
#[test]
fn cr_702_51a_convoke_pays_a_color_and_unspent_instructions_expire() {
    let hall = HALL.replace("Improvise", "Convoke");
    for spend in [true, false] {
        let mut sc = scene(&hall);
        let clerk = sc.card(A, Battlefield, "Test Tool Clerk");
        let mut s = Script::new(sc.build());
        s.activate("Test Tool Annex").tap("Island", Blue).pass_all();
        assert!(s.can_cast("Test Tool Clerk"));
        if spend {
            s.cast("Test Tool Clerk").pick("convoke", |_, o| {
                *o == OptionDesc::TapToPay {
                    source: clerk,
                    mana: Some(Green),
                }
            });
            assert!(s.st.object(clerk).tapped);
            s.pass_all();
        } else {
            for _ in 0..45 {
                if s.st.turn.active == B {
                    break;
                }
                match s.kind() {
                    ChoiceKind::Priority => s.pass_all(),
                    ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                        s.respond(Response::Pick(Vec::new()))
                    }
                    k => panic!("{k:?}"),
                };
            }
            assert_eq!(s.st.turn.active, B);
            assert!(
                player_view(&s.st, A).players[0]
                    .next_tap_payments
                    .is_empty()
            );
        }
    }
}
#[test]
fn refuse_other_cast_instructions_and_grant_shapes() {
    for bad in [
        HALL.replace(
            "ForgetOnCast$ Card.YouCtrl",
            "ForgetOnCast$ Creature.YouCtrl",
        ),
        HALL.replace("Affected$ Card.YouCtrl", "Affected$ Card.OppCtrl"),
        HALL.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        HALL.replace("Improvise", "Flying"),
        HALL.replace("StaticAbilities$", "Duration$ Permanent | StaticAbilities$"),
        HALL.replace("AddKeyword$", "Condition$ PlayerTurn | AddKeyword$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
