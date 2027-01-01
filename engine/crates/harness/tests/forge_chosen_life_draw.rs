//! D-905. CR 107.3f, 118.12, 119.4 and 121.2.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BELL: &str = "Name:Test Creek Bell\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Price | TriggerDescription$ Text.\n\
 SVar:Price:AB$ Draw | Cost$ PayLife<X> | NumCards$ X\nSVar:X:Count$xPaid\n\
 Oracle:At the beginning of your end step, you may pay any amount of life. If you do, draw that many cards.";
const CHIME: &str = "Name:Test Creek Chime\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Price | TriggerDescription$ Text.\n\
 SVar:Price:AB$ Draw | Cost$ PayLife<X> | NumCards$ X\nSVar:X:TriggerCount$LifeAmount\n\
 Oracle:Whenever you gain life, you may pay that much life. If you do, draw that many cards.";
const FREEZE: &str = "Name:Test Still Pond\nManaCost:0\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Bell Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Creek Well\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Creek Mist\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 2 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
fn setup(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BELL, CHIME, FREEZE, BREAK, GAIN, LOSS], &[]),
        905,
    );
    sc.turn(active, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.life(A, 6);
    sc.cards(B, Hand, &["Test Bell Break", "Test Creek Mist"]);
    sc
}
#[test]
fn agent_avoids_a_lethal_payment_or_empty_library() {
    use ai::HeuristicAgent;
    use engine_core::{Agent, Response};
    for (life, cards, n) in [(6, 12, 2), (1, 12, 0), (40, 2, 1), (40, 12, 7)] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[BELL], &[]),
            905,
        );
        sc.turn(A, Step::PostcombatMain);
        sc.life(A, life);
        sc.library(A, "Forest", cards);
        sc.card(A, Battlefield, "Test Creek Bell");
        let mut s = Script::new(sc.build());
        let mut bot = HeuristicAgent::new(3, s.st.catalog.clone());
        s.pass_all()
            .pass_all()
            .pick("accept", |_, o| *o == OptionDesc::Accept);
        assert_eq!(
            bot.decide(&player_view(&s.st, A), s.decision()),
            Response::Number(n)
        );
    }
}
#[test]
fn the_amount_is_chosen_on_resolution_and_only_the_payer_sees_the_choice() {
    for n in [0, 3] {
        let mut sc = setup(A);
        let id = sc.card(A, Battlefield, "Test Creek Bell");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(text.contains("you may pay any amount of life"), "{text}");
        s.pass_all()
            .pass()
            .cast("Test Creek Mist")
            .target_player(A)
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        s.pick("accept", |_, o| *o == OptionDesc::Accept);
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 4 });
        assert!(player_view(&s.st, B).decision.is_none());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.x(n);
            assert_eq!(g.st.player(A).life, 4 - n as i32);
            assert_eq!(g.st.player(A).drawn_this_turn, n);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn a_removed_source_can_still_resolve_and_life_cannot_be_overpaid() {
    for frozen in [false, true] {
        let mut sc = setup(A);
        let id = sc.card(A, Battlefield, "Test Creek Bell");
        if frozen {
            sc.card(A, Battlefield, "Test Still Pond");
        }
        let mut s = Script::new(sc.build());
        s.pass_all()
            .pass()
            .cast("Test Bell Break")
            .target_object(id)
            .pass_all()
            .pass_all();
        s.pick("accept", |_, o| *o == OptionDesc::Accept);
        let max = if frozen { 0 } else { 6 };
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
        s.x(max);
        assert_eq!(s.st.player(A).drawn_this_turn, max);
        assert_eq!(s.st.is_over(), !frozen);
    }
}
#[test]
fn only_the_controllers_end_step_and_only_if_accepted() {
    for active in [A, B] {
        let mut sc = setup(active);
        sc.card(A, Battlefield, "Test Creek Bell");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.stack.len(), usize::from(active == A));
        if active == A {
            s.pass_all()
                .pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.st.player(A).life, 6);
        assert_eq!(s.st.player(A).drawn_this_turn, 0);
    }
}
#[test]
fn a_triggering_life_gain_fixes_the_price_and_draw_count() {
    let mut sc = setup(A);
    sc.card(A, Battlefield, "Test Creek Chime");
    sc.card(A, Hand, "Test Creek Well");
    let mut s = Script::new(sc.build());
    s.cast("Test Creek Well")
        .pass_all()
        .pass()
        .cast("Test Creek Mist")
        .target_player(A)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 7);
    s.pick(
        "pay three life",
        |_, o| matches!(o,OptionDesc::PayCost{cost}if cost.life==3),
    );
    assert_eq!(s.st.player(A).drawn_this_turn, 3);
    assert_eq!(s.st.player(A).life, 4);
}
#[test]
fn reject_other_amounts_triggers_and_draw_recipients() {
    for bad in [
        BELL.replace("NumCards$ X", "NumCards$ 2"),
        BELL.replace("NumCards$ X", "NumCards$ X | Defined$ Opponent"),
        BELL.replace("Count$xPaid", "TriggerCount$LifeAmount"),
        BELL.replace("Phase$ End of Turn", "Phase$ Upkeep"),
        BELL.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        BELL.replace("any amount", "up to three"),
        CHIME.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
