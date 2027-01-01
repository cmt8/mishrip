//! D-733. The damage total is set before choosing individual shares.
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SPELL: &str = "Name:Test Branched Beam\nManaCost:X R\nTypes:Sorcery\n\
A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ N | TargetMin$ 0 | TargetMax$ 2 | DividedAsYouChoose$ N | SpellDescription$ Text.\n\
SVar:X:Count$xPaid\nSVar:N:Count$Compare X LT4.X.Both\nSVar:Both:Count$xPaid/Twice\nOracle:Text.";
const BODY: &str =
    "Name:Test Practice Frame\nManaCost:0\nTypes:Creature Construct\nPT:0/5\nOracle:";
const BOUNCE: &str = "Name:Test Mind the Gap\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn cast(x: u32) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, BODY, BOUNCE], &[]),
        733,
    );
    sc.turn(A, Step::PrecombatMain);
    for _ in 0..7 {
        sc.card(A, Zone::Battlefield, "Mountain");
    }
    sc.cards(A, Zone::Hand, &["Test Branched Beam", "Test Mind the Gap"]);
    sc.card(B, Zone::Battlefield, "Test Practice Frame");
    let mut s = Script::new(sc.build());
    s.cast("Test Branched Beam").x(x);
    s
}

#[test]
fn the_targets_can_use_different_card_types() {
    let spell = SPELL.replace("ValidTgts$ Any", "ValidTgts$ Creature,Planeswalker");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&spell], &[]),
        739,
    );
    let id = sc.card(A, Zone::Hand, "Test Branched Beam");
    let st = sc.build();
    let words = card_model::describe::rules_text(st.card_def(id)).join(" ");
    assert!(
        words.contains("up to two target creatures and/or planeswalkers"),
        "{words}"
    );
}

#[test]
fn every_chosen_target_must_get_a_positive_share() {
    for x in [0, 1, 2] {
        let mut s = cast(x);
        if x > 0 {
            s.target_player(B);
        }
        if x > 1 {
            s.target_player(C);
        }
        assert_eq!(s.kind(), ChoiceKind::PayMana);
        s.pay().pass_all();
        assert_eq!(s.st.player(B).life, 40 - i32::from(x >= 1));
        assert_eq!(s.st.player(C).life, 40 - i32::from(x >= 2));
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
    }
}
#[test]
fn odd_shares_can_be_assigned_after_doubling() {
    for (x, total) in [(3, 3), (4, 8), (5, 10)] {
        let mut s = cast(x);
        s.target_player(B).target_player(C);
        assert_eq!(
            s.decision().prim,
            Primitive::Allocate {
                total,
                per_min: vec![1; 2],
                per_max: vec![total - 1; 2]
            }
        );
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.respond(Response::Allocate(vec![1, total - 1])).pay();
            assert_eq!(player_view(&game.st, C).stack[0].shares, [1, total - 1]);
            game.pass_all();
            assert_eq!(game.st.player(B).life, 39);
            assert_eq!(game.st.player(C).life, 41 - total as i32);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn losing_a_target_does_not_change_the_other_share() {
    let mut s = cast(4);
    s.target("Test Practice Frame")
        .target_player(B)
        .respond(Response::Allocate(vec![3, 5]))
        .pay()
        .cast("Test Mind the Gap")
        .target("Test Practice Frame")
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 35);
}
#[test]
fn require_the_same_total_and_the_exact_doubling_condition() {
    for card in [
        SPELL.replace("NumDmg$ N", "NumDmg$ X"),
        SPELL.replace("DividedAsYouChoose$ N", "DividedAsYouChoose$ X"),
        SPELL.replace("xPaid/Twice", "xPaid/Plus.2"),
        SPELL.replace("LT4.X.", "GE4.X."),
        SPELL.replace("TargetMin$ 0", "TargetMin$ 1"),
        SPELL.replace("X R", "R"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
