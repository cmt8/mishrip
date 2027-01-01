//! D-1585. See docs/rules-notes/d1585-opponent-hand-threshold.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SCHOOL: &str = "Name:Test Twilight Lessons\nManaCost:0\nTypes:Enchantment Class\n\
K:Class:2:0:AddTrigger$ Check\n\
SVar:Check:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Opponent | CheckSVar$ Limit | SVarCompare$ LE1 | Execute$ Lose | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Lose:DB$ LoseLife | Defined$ TriggeredPlayer | LifeAmount$ 3\n\
K:Class:3:0:AddTrigger$ Payoff\n\
SVar:Payoff:Mode$ Phase | Phase$ Draw | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Bonus | TriggerDescription$ Text.\n\
SVar:Bonus:DB$ Draw | NumCards$ N | Defined$ TriggeredPlayer\n\
SVar:Limit:TriggeredPlayer$CardsInHand\nSVar:N:PlayerCountOpponents$HasPropertyHasCardsInHand_Card_LE1\nOracle:Text.";
const IDEAS: &str = "Name:Test New Chapters\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn setup(level: u8, step: Step, b: usize, c: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCHOOL, IDEAS], &[]),
        1585,
    );
    sc.turn(A, step);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(A, Battlefield, "Test Twilight Lessons");
    if b > 0 {
        sc.card(B, Hand, "Test New Chapters");
        for _ in 1..b {
            sc.card(B, Hand, "Forest");
        }
    }
    for _ in 0..c {
        sc.card(C, Hand, "Forest");
    }
    let mut st = sc.build();
    st.objects.get_mut(&id).unwrap().class_level = Some(level);
    let words = rules_text(st.card_def(id)).join(" ");
    assert!(
        words.contains("if that player has one or fewer cards")
            && words.contains("each opponent who has one or fewer cards"),
        "{words}"
    );
    Script::new(st)
}
#[test]
fn an_upkeep_checks_only_its_own_player_twice_even_at_the_higher_level() {
    for (level, hand, respond) in [
        (1, 1, false),
        (2, 0, false),
        (3, 1, false),
        (3, 1, true),
        (2, 2, false),
    ] {
        let mut s = setup(level, Step::End, hand, 0);
        s.pass_all();
        assert_eq!((s.st.turn.active, s.st.turn.step), (B, Step::Upkeep));
        let triggers = level >= 2 && hand <= 1;
        assert_eq!(s.st.stack.len(), usize::from(triggers));
        assert!(player_view(&s.st, A).players[B.index()].hand.is_none());
        if !triggers {
            continue;
        }
        if respond {
            s.cast("Test New Chapters").pass_all();
        }
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            assert_eq!(g.st.player(B).life, if respond { 40 } else { 37 });
            assert_eq!(g.st.player(A).life, 40);
            assert_eq!(g.st.player(C).life, 40);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn draw_for_current_opponents_after_the_turn_based_draw() {
    for (level, b, c, respond, expected) in [
        (2, 0, 0, false, 0),
        (3, 0, 1, false, 2),
        (3, 2, 0, false, 1),
        (3, 2, 2, false, 0),
        (3, 1, 0, true, 1),
    ] {
        let mut s = setup(level, Step::Upkeep, b, c);
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Draw);
        assert_eq!(s.st.zones.hands[A.index()].len(), 1);
        assert_eq!(s.st.stack.len(), usize::from(level == 3));
        if respond {
            s.pass().cast("Test New Chapters").pass_all();
        }
        if level == 3 {
            s.pass_all();
        }
        assert_eq!(s.st.zones.hands[A.index()].len(), 1 + expected);
        assert!(player_view(&s.st, B).players[A.index()].hand.is_none());
    }
}
#[test]
fn reject_other_subjects_terms_and_nonconstant_limits() {
    for bad in [
        SCHOOL.replace("TriggeredPlayer$CardsInHand", "TriggeredTarget$CardsInHand"),
        SCHOOL.replace("LE1", "LEx"),
        SCHOOL.replace("HasCardsInHand_Card", "HasCardsInHand_Creature"),
        SCHOOL.replace("PlayerCountOpponents", "PlayerCountYou"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
