//! D-1716. See docs/rules-notes/d1716-opponent-target-count.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, PlayerId, Primitive, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HORN: &str = "Name:Test Snow Horn\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Lift | TriggerDescription$ Text.\n\
 SVar:Lift:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | TargetMin$ 0 | TargetMax$ Limit | ValidTgts$ Card.Fox+YouCtrl\n\
 SVar:Limit:PlayerCountOpponents$Amount\nOracle:Text.";
const FOX: &str = "Name:Test Snow Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const BIRD: &str = "Name:Test Snow Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const SONG: &str = "Name:Test Snow Chant\nManaCost:1\nTypes:Kindred Enchantment Fox\nOracle:";
const WIND: &str = "Name:Test Snow Gust\nManaCost:1\nTypes:Kindred Instant Fox\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ERASE: &str = "Name:Test Snow Drift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn scene(players: u8) -> Script {
    assert!(
        forge_test_blockers(HORN).is_empty(),
        "{:?}",
        forge_test_blockers(HORN)
    );
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[HORN, FOX, BIRD, SONG, WIND, ERASE], &[]),
        1716,
    );
    sc.turn(A, Step::PrecombatMain);
    for i in 0..players {
        sc.library(PlayerId(i), "Island", 8);
    }
    sc.cards(A, Hand, &["Test Snow Horn", "Test Snow Drift"]);
    sc.cards(
        A,
        Graveyard,
        &[
            "Test Snow Fox",
            "Test Snow Chant",
            "Test Snow Gust",
            "Test Snow Bird",
        ],
    );
    sc.card(B, Graveyard, "Test Snow Fox");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, "Test Snow Horn").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("up to X target Fox cards") && text.contains("number of opponents you have"),
        "{text}"
    );
    s.cast("Test Snow Horn").pass_all();
    s
}

#[test]
fn one_pool_only_own_cards_and_a_limit_at_trigger_placement() {
    for players in 2..=4 {
        let mut s = scene(players);
        let max = usize::from(players - 1);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max });
        assert_eq!(s.options().len(), 3);
        if players < 4 {
            let before = s.st.state_hash();
            assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1, 2])).is_err());
            assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 0])).is_err());
            assert_eq!(s.st.state_hash(), before);
        }
        s.respond(Response::Pick(vec![])).pass_all();
        assert_eq!(s.st.zones.battlefield.len(), 1);
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
    }
}

#[test]
fn recheck_each_target_and_leave_a_kindred_instant_in_the_graveyard() {
    for remove in [false, true] {
        let mut s = scene(4);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![0, 1, 2]));
            if remove {
                let fox = g.find(A, Graveyard, "Test Snow Fox").unwrap();
                g.cast("Test Snow Drift").target_object(fox).pass_all();
            }
            g.pass_all();
            assert_eq!(g.find(A, Battlefield, "Test Snow Fox").is_some(), !remove);
            assert!(g.find(A, Battlefield, "Test Snow Chant").is_some());
            assert!(g.find(A, Graveyard, "Test Snow Gust").is_some());
            assert!(g.find(A, Graveyard, "Test Snow Bird").is_some());
            assert!(g.find(B, Graveyard, "Test Snow Fox").is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn reject_unsupported_target_roles_and_bounds() {
    for bad in [
        HORN.replace("YouCtrl", "OppCtrl"),
        HORN.replace("TargetMin$ 0", "TargetMin$ 1"),
        HORN.replace(
            "PlayerCountOpponents$Amount",
            "PlayerCountOpponents$Amount/Plus.1",
        ),
        HORN.replace(
            "TargetMax$ Limit",
            "TargetMax$ Limit | TargetsForEachPlayer$ True",
        ),
        HORN.replace(
            "Destination$ Battlefield | TargetMin",
            "Destination$ Exile | TargetMin",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
