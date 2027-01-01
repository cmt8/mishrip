//! D-1083. The caster's turn matters, not the watcher's.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Sun Watcher\nManaCost:0\nTypes:Creature Cat\nPT:1/1\n\
T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ Player.!Active | TriggerZones$ Battlefield | Execute$ Hit | TriggerDescription$ Text.\n\
SVar:Hit:DB$ DealDamage | Defined$ TriggeredActivator | NumDmg$ 4\nOracle:Text.";
const GIFT: &str = "Name:Test Sun Gift\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Sun Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn board(watch: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[watch, GIFT, MIRROR], &[]),
        1083,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
        sc.cards(p, Hand, &["Test Sun Gift", "Test Sun Mirror"]);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(B, Battlefield, "Test Sun Watcher");
    Script::new(sc.build())
}
#[test]
fn active_player_does_not_trigger_but_controller_and_third_player_do() {
    for p in [A, B, C] {
        let mut s = board(WATCH);
        let text = rules_text(s.st.card_def(s.find(B, Battlefield, "Test Sun Watcher").unwrap()))
            .join(" ");
        assert!(
            text.contains("if it isn't that player's turn")
                && text.contains("4 damage to that player"),
            "{text}"
        );
        for _ in 0..p.0 {
            s.pass();
        }
        s.cast("Test Sun Gift");
        assert_eq!(s.st.stack.len(), if p == A { 1 } else { 2 });
        if p != A {
            assert_eq!(s.st.stack.last().unwrap().controller, B);
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pass_all();
            assert_eq!(s.st.player(p).life, 16);
        }
        s.pass_all();
        for q in [A, B, C] {
            assert_eq!(
                s.st.player(q).life,
                if p != q {
                    20
                } else if p == A {
                    22
                } else {
                    18
                }
            );
        }
    }
}
#[test]
fn the_copy_spell_is_cast_but_the_copy_it_makes_is_not() {
    let mut s = board(&WATCH.replace(
        "DealDamage | Defined$ TriggeredActivator | NumDmg$ 4",
        "Draw | Defined$ TriggeredActivator",
    ));
    s.cast("Test Sun Gift")
        .pass()
        .pass()
        .cast("Test Sun Mirror")
        .target("Test Sun Gift");
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(C).drawn_this_turn, 1);
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
    assert_eq!((s.st.player(A).life, s.st.player(C).life), (22, 22));
}
#[test]
fn reject_unknown_player_guards_extra_conditions_and_card_filters() {
    for bad in [
        WATCH.replace("Player.!Active", "Player.!Opponent"),
        WATCH.replace(
            "Player.!Active",
            "Player.!Active | ActivatorThisTurnCast$ EQ2",
        ),
        WATCH.replace("ValidCard$ Card", "ValidCard$ Instant"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
