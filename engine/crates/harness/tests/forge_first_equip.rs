//! D-504. See docs/rules-notes/d504-first-equip.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STATION: &str = "Name:Test Station\nManaCost:0\nTypes:Enchantment\n\
S:Mode$ CastWithFlash | ValidSA$ Activated.Equip | Caster$ You | Condition$ PlayerTurn | Description$ Text.\n\
S:Mode$ AlternativeCost | ValidSA$ Activated.Equip | ValidPlayer$ You | Cost$ 0 | CheckSVar$ Count | SVarCompare$ LT1 | Condition$ PlayerTurn | Description$ Text.\n\
SVar:Count:Count$ThisTurnActivated_Activated.Equip+YouCtrl\nOracle:Text.";
const PIN: &str =
    "Name:Test Pin\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:PayLife<3>\nOracle:Text.";
const BADGE: &str = "Name:Test Badge\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:2:Wizard.YouCtrl:Equip Wizard\nOracle:Text.";
const WITCH: &str = "Name:Test Novice\nManaCost:1\nTypes:Creature Wizard\nPT:1/1\nOracle:";
const CAT: &str = "Name:Test Kitten\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";
const RESP: &str = "Name:Test Nudge\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(station: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[station, PIN, BADGE, WITCH, CAT, RESP], &[]),
        504,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(
        A,
        Battlefield,
        &["Test Pin", "Test Badge", "Test Kitten", "Test Novice"],
    );
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn free(s: &Script) -> usize {
    s.options()
        .iter()
        .filter(|o| matches!(o, OptionDesc::EquipForZero { .. }))
        .count()
}
#[test]
fn cr_702_6c_use_the_first_discount_with_a_spell_on_the_stack() {
    let mut sc = scene(STATION);
    sc.cards(A, Battlefield, &["Test Station", "Test Station"]);
    sc.card(A, Hand, "Test Nudge");
    let mut s = Script::new(sc.build());
    let badge = s.find(A, Battlefield, "Test Badge").unwrap();
    let novice = s.find(A, Battlefield, "Test Novice").unwrap();
    s.cast("Test Nudge");
    assert_eq!(free(&s), 2);
    s.pick(
        "first",
        |_, o| matches!(o,OptionDesc::EquipForZero{source,..}if *source==badge),
    );
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.options().len(), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.target_object(novice);
        assert_eq!(free(g), 0);
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all();
        assert_eq!(g.st.object(badge).attached_to, Some(novice));
        g.activate("Test Pin")
            .target_object(novice)
            .pass_all()
            .pass_all();
        assert_eq!(g.st.player(A).life, 18);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn first_equip_before_the_permission_and_the_next_turn() {
    let mut sc = scene(STATION);
    sc.card(A, Hand, "Test Station");
    let mut s = Script::new(sc.build());
    s.activate("Test Pin").target("Test Kitten").pass_all();
    s.cast("Test Station").pass_all();
    assert_eq!(free(&s), 0);
    for _ in 0..80 {
        if s.st.turn.active == B && s.kind() == ChoiceKind::Priority {
            s.pass();
            assert_eq!(free(&s), 0);
            assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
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
    for _ in 0..80 {
        if s.st.turn.active == A && s.kind() == ChoiceKind::Priority {
            break;
        }
        s.pass();
    }
    assert_eq!(free(&s), 2);
}
#[test]
fn cr_602_2_the_alternative_can_replace_a_nonmana_cost() {
    let mut sc = scene(&STATION.replace("Condition$ PlayerTurn | ", ""));
    sc.turn(B, Step::PrecombatMain);
    sc.life(A, 1);
    sc.card(A, Battlefield, "Test Station");
    let mut s = Script::new(sc.build());
    s.pass();
    let pin = s.find(A, Battlefield, "Test Pin").unwrap();
    s.pick(
        "zero",
        |_, o| matches!(o,OptionDesc::EquipForZero{source,..}if *source==pin),
    );
    s.target("Test Novice").pass_all();
    assert_eq!(s.st.player(A).life, 1);
    assert_eq!(free(&s), 0);
}
#[test]
fn reject_unsupported_alternatives_and_limits() {
    for bad in [
        STATION.replace("LT1", "LT2"),
        STATION.replace("Cost$ 0", "Cost$ 1"),
        STATION.replace("Condition$ PlayerTurn", "Condition$ MissingDesignation"),
        STATION.replace("YouCtrl", "OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
