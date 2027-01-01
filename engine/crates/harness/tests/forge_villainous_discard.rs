//! D-2345. See docs/rules-notes/d2345-villainous-discard.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Hidden Plot";
const PLOT: &str = "Name:Test Hidden Plot\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Draw | NumCards$ 3 | Defined$ You | SubAbility$ Ask\n\
 SVar:Ask:DB$ VillainousChoice | Choices$ Drop,Allow | ValidTgts$ Opponent\n\
 SVar:Drop:DB$ Discard | Defined$ Targeted | NumCards$ 3 | Mode$ TgtChoose\n\
 SVar:Allow:DB$ Play | Valid$ Card.YouCtrl | ValidSA$ Spell | ValidZone$ Hand | WithoutManaCost$ True | Optional$ True\nOracle:Text.";
const GAIN: &str = "Name:Test Looming Tide\nManaCost:6 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 7\nOracle:Text.";
const HEX: &str = "Name:Test Dim Guard\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[PLOT, GAIN, HEX], &[]),
        2345,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    sc
}
fn start(sc: Scenario) -> Script {
    let mut g = Script::new(sc.build());
    let id = g.find(A, Hand, NAME).unwrap();
    let text = rules_text(g.st.card_def(id)).join(" ");
    assert!(
        text.contains("target opponent faces a villainous choice")
            && text.contains("without paying"),
        "{text}"
    );
    g.cast(NAME).target_player(B).pay().pass_all();
    assert!(matches!(g.kind(), ChoiceKind::ChooseOne { .. }));
    assert_eq!(g.who(), B);
    assert_eq!(g.options().len(), 2);
    assert_eq!(g.st.zones.hands[A.index()].len(), 3);
    assert_eq!(g.count(|e| matches!(e, Event::Drew { player: A, .. })), 3);
    assert!(player_view(&g.st, C).decision.is_none());
    g
}
fn answer(g: &mut Script, index: u8) {
    g.pick(
        "villainous choice",
        |_, o| matches!(o,OptionDesc::Instruction{index:i,..} if *i==index),
    );
}

#[test]
fn cast_a_newly_drawn_spell_during_resolution_or_decline_without_revealing_it() {
    for accept in [true, false] {
        let mut sc = scene();
        sc.card(A, Library, "Test Looming Tide");
        let mut g = start(sc);
        let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
        for game in [&mut g, &mut saved] {
            answer(game, 1);
            assert_eq!(game.who(), A);
            assert!(matches!(
                game.kind(),
                ChoiceKind::PlayNow { free: true, .. }
            ));
            assert!(player_view(&game.st, B).decision.is_none());
            assert!(player_view(&game.st, B).revealed.is_empty());
            assert_eq!(game.options().len(), 1);
            if accept {
                game.pick(
                    "spell",
                    |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Looming Tide"),
                )
                .pay();
                assert_eq!(game.st.stack.len(), 1);
                assert_eq!(game.st.player(A).life, 40);
                assert!(game.find(A, Graveyard, NAME).is_some());
                game.pass_all();
                assert_eq!(game.st.player(A).life, 47);
            } else {
                game.respond(Response::Pick(vec![]));
                assert!(game.st.stack.is_empty());
                assert!(game.find(A, Hand, "Test Looming Tide").is_some());
            }
        }
        assert_eq!(g.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn both_choices_are_offered_even_with_no_castable_spell_or_cards_to_discard() {
    for index in [0, 1] {
        let mut g = start(scene());
        answer(&mut g, index);
        assert!(g.st.stack.is_empty());
        assert!(g.st.zones.hands[B.index()].is_empty());
        assert_eq!(
            g.count(|e| matches!(e,Event::InstructionChosen{player:B,index:i,..} if *i==index)),
            1
        );
    }
}
#[test]
fn discard_as_many_as_possible_from_only_the_choosing_opponent() {
    for size in [1, 4] {
        let mut sc = scene();
        sc.cards(B, Hand, &vec!["Island"; size]);
        sc.card(C, Hand, "Island");
        let mut g = start(sc);
        answer(&mut g, 0);
        if g.kind() == ChoiceKind::Discard {
            assert_eq!(g.who(), B);
            g.respond(Response::Pick((0..size.min(3)).collect()));
        }
        g.keep_graveyard_order();
        assert_eq!(g.st.zones.hands[B.index()].len(), size.saturating_sub(3));
        assert_eq!(g.st.zones.graveyards[B.index()].len(), size.min(3));
        assert_eq!(g.st.zones.hands[C.index()].len(), 1);
        assert_eq!(g.st.zones.hands[A.index()].len(), 3);
    }
}
#[test]
fn an_illegal_sole_opponent_prevents_the_draw_as_well() {
    let mut sc = scene();
    sc.card(B, Hand, "Test Dim Guard");
    let mut g = Script::new(sc.build());
    g.cast(NAME)
        .target_player(B)
        .pass()
        .cast("Test Dim Guard")
        .pass_all()
        .pass_all();
    assert!(g.st.stack.is_empty());
    assert!(g.st.zones.hands[A.index()].is_empty());
    assert_eq!(
        g.count(|e| matches!(e, Event::InstructionChosen { .. } | Event::Drew { .. })),
        0
    );
}
#[test]
fn reject_other_actors_zones_costs_and_orders() {
    for bad in [
        PLOT.replace("Defined$ Targeted", "Defined$ You"),
        PLOT.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        PLOT.replace("ValidZone$ Hand", "ValidZone$ Graveyard"),
        PLOT.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        PLOT.replace("Drop,Allow", "Allow,Drop"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
