//! D-1697. See docs/rules-notes/d1697-compare-presence.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const HILLS: &str = "Name:Test Trail Survey\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | ConditionPresent$ Land.YouCtrl | ConditionCompare$ LTMost | Origin$ Library | Destination$ Hand | ChangeType$ Mountain | ChangeNum$ 2 | SpellDescription$ Text.\n\
 SVar:Most:PlayerCountOpponents$HighestValid Land.YouCtrl\n\
 Oracle:If an opponent controls more lands than you, find up to two Mountain cards, reveal them and put them into your hand.";
const BOUNCE: &str = "Name:Test Waterline\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Land | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn survey(b: usize, c: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                HILLS,
                BOUNCE,
                "Name:Test Trail Summit\nManaCost:no cost\nTypes:Land Mountain\nOracle:",
            ],
            &[],
        ),
        1697,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    sc.cards(B, Battlefield, &vec!["Island"; b]);
    sc.cards(C, Battlefield, &vec!["Swamp"; c]);
    sc.cards(A, Library, &["Mountain", "Mountain", "Mountain"]);
    sc.cards(A, Hand, &["Test Trail Survey", "Test Waterline"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Trail Survey").unwrap())).join(" ");
    assert!(
        text.contains("an opponent controls more lands than you"),
        "{text}"
    );
    s.cast("Test Trail Survey").pay();
    s
}
fn totals(s: &Script) -> (usize, usize) {
    (
        s.count(|e| matches!(e,Event::SearchedLibrary{player} if *player==A)),
        s.count(|e| matches!(e,Event::Shuffled{player} if *player==A)),
    )
}

#[test]
fn cr_608_2h_ties_and_joint_totals_do_not_satisfy_the_condition() {
    for mut s in [survey(2, 2), survey(1, 2), survey(0, 0)] {
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(totals(&s), (0, 0));
    }
    let mut s = survey(3, 2);
    s.cast("Test Waterline")
        .target("Island")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(totals(&s), (0, 0));
}

#[test]
fn cr_701_23_any_one_opponent_being_ahead_allows_one_private_search() {
    for (b, c, count) in [(1, 3, 2), (3, 3, 1), (4, 1, 0)] {
        let mut s = survey(b, c);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        replay.pass_all();
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
        assert_eq!(s.options().len(), 3);
        assert!(player_view(&s.st, B).decision.is_none());
        for game in [&mut s, &mut replay] {
            game.respond(Response::Pick((0..count).collect()));
            assert_eq!(totals(game), (1, 1));
            assert_eq!(game.st.zones.hands[A.index()].len(), 1 + count);
            assert_eq!(
                game.count(|e| matches!(e, Event::Revealed { .. })) > 0,
                count > 0
            );
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn reject_combinations_other_zones_and_different_permanent_sets() {
    let shape = HILLS.replace("ChangeType$ Mountain", "ChangeType$ Land");
    assert!(forge_test_blockers(&shape).is_empty());
    for bad in [
        shape.replace(
            "PlayerCountOpponents$HighestValid Land.YouCtrl",
            "Count$Valid Land.OppCtrl",
        ),
        shape.replace("HighestValid Land", "HighestValid Creature"),
        shape.replace("LTMost", "LTMost | ConditionZone$ Graveyard"),
        shape.replace("Land.YouCtrl", "Land.OppCtrl"),
        shape.replace("LTMost", "LEMost"),
        shape.replace("HighestValid", "LowestValid"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
