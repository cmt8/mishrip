//! D-725. See docs/rules-notes/d725-event-survivors.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LIMIT: &str = "Name:Test Evening Tithe\nManaCost:2\nTypes:Creature Demon\nPT:3/3\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ Opponent | TriggerZones$ Battlefield | Execute$ Choice | TriggerDescription$ Text.\n\
SVar:Choice:DB$ ChooseCard | Defined$ TriggeredPlayer | MinAmount$ 0 | Amount$ 2 | ControlledByPlayer$ Chooser | Choices$ Creature | ChoiceTitle$ Choose survivors | Reveal$ True | SubAbility$ Collect\n\
SVar:Collect:DB$ SacrificeAll | ValidCards$ Creature.nonChosenCard | Controller$ TriggeredPlayer | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearChosenCard$ True\nOracle:At the beginning of each opponent's end step, that player chooses up to two creatures they control, then sacrifices the rest.";
const FAST: &str =
    "Name:Test Evening Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nK:Flash\nOracle:Flash";
const GUARD: &str = "Name:Test Evening Guard\nManaCost:1\nTypes:Creature Knight\nPT:2/2\nK:Shroud\nK:Indestructible\nOracle:Shroud, indestructible";
fn scene(p: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LIMIT, FAST, GUARD], &[]),
        725,
    );
    sc.turn(p, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Evening Tithe");
    sc.card(C, Battlefield, "Test Evening Guard");
    sc
}
#[test]
fn only_that_player_chooses_including_a_creature_cast_in_response() {
    for keep in 0..=2 {
        let mut sc = scene(B);
        let first = sc.card(B, Battlefield, "Test Evening Guard");
        let second = sc.card(B, Battlefield, "Test Evening Guard");
        sc.card(B, Hand, "Test Evening Owl");
        sc.card(B, Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        let source = s.find(A, Battlefield, "Test Evening Tithe").unwrap();
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            words.contains("that player chooses up to two creatures they control"),
            "{words}"
        );
        s.pass_all().cast("Test Evening Owl").pay().pass_all();
        let last = s.find(B, Battlefield, "Test Evening Owl").unwrap();
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseSurvivors);
        assert_eq!(s.who(), B);
        assert!(matches!(
            s.decision().prim,
            Primitive::PickN { min: 0, max: 2 }
        ));
        assert_eq!(s.options().len(), 3);
        let indices = [last, first]
            .into_iter()
            .take(keep)
            .map(|id| {
                s.options()
                    .iter()
                    .position(|o| *o == OptionDesc::Card { card: id })
                    .unwrap()
            })
            .collect::<Vec<_>>();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(indices.clone()));
            assert_eq!(g.count(|e| matches!(e, Event::Sacrificed { .. })), 3 - keep);
            assert!(g.st.objects.contains_key(&source));
            assert!(g.find(C, Battlefield, "Test Evening Guard").is_some());
            assert!(!g.st.objects.contains_key(&second));
            assert_eq!(g.st.objects.contains_key(&last), keep >= 1);
            assert_eq!(g.st.objects.contains_key(&first), keep == 2);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn own_end_step_and_empty_opponent_board_do_not_sacrifice_anything() {
    for p in [A, B] {
        let mut s = Script::new(scene(p).build());
        s.pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
        assert!(s.find(C, Battlefield, "Test Evening Guard").is_some());
    }
}
#[test]
fn controller_and_choice_must_match() {
    for bad in [
        LIMIT.replace("Controller$ TriggeredPlayer", "Controller$ You"),
        LIMIT.replace("Controller$ TriggeredPlayer | ", ""),
        LIMIT.replace("MinAmount$ 0", "MinAmount$ 1"),
        LIMIT.replace("Choices$ Creature", "Choices$ Land"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
