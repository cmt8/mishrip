//! D-2046. Per-player differences in current permanent counts.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Mist Lynx";
const LYNX: &str = "Name:Test Mist Lynx\nManaCost:0\nTypes:Creature Cat\nPT:1/3\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Look | TriggerDescription$ Text.\n\
SVar:Look:DB$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Plains | ChangeNum$ Limit | Shuffle$ True\n\
SVar:Limit:PlayerCountPropertywithAtLeast1MoreLandsThanYou$Amount\nOracle:When this creature enters, search your library for up to X Plains cards, reveal the chosen cards and put them into your hand, then shuffle. X counts players with more lands.";
const LENS: &str = "Name:Test Blue Lens\nManaCost:1\nTypes:Artifact\n\
A:AB$ ChangeZone | Cost$ T Exile<1/CARDNAME> | Origin$ Library | Destination$ Battlefield | ChangeType$ Land.Basic | ChangeNum$ Limit | SpellDescription$ Text.\n\
SVar:Limit:PlayerCountPropertywithAtLeast2MoreLandsThanYou$Amount\nOracle:Text.";
const DUST: &str =
    "Name:Test Dust Wave\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Land\nOracle:Text.";
const MORE: &str = "Name:Test Higher Trail\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ Size\n\
SVar:Size:PlayerCountPropertywithAtLeast1MoreCreaturesThanYou$Amount\nOracle:Text.";
const PLAINS: &str = "Name:Test White Lake\nManaCost:no cost\nTypes:Land Plains\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[LYNX, LENS, DUST, MORE, PLAINS], &[]),
        2046,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Dust Wave", "Test Higher Trail"]);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 5);
        sc.card(p, Battlefield, "Island");
    }
    sc
}
#[test]
fn use_land_counts_at_resolution_reveal_only_picks_and_shuffle_even_at_zero() {
    for (players, remove, choose) in [
        (0, false, 0),
        (1, true, 0),
        (2, false, 0),
        (2, false, 1),
        (2, false, 2),
        (2, true, 1),
    ] {
        let mut sc = scene();
        if players > 0 {
            sc.card(B, Battlefield, "Swamp");
        }
        if players > 1 {
            sc.cards(C, Battlefield, &["Island"; 5]);
        }
        sc.cards(A, Library, &["Plains", "Plains", "Test White Lake"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("the number of players who control more lands than you")
                && text.contains("up to X")
                && text.contains("Plains"),
            "{text}"
        );
        s.cast(NAME).pay().pass_all();
        if remove {
            s.cast("Test Dust Wave").target("Swamp").pay().pass_all();
        }
        s.pass_all();
        let max = players - usize::from(remove);
        if s.kind() == ChoiceKind::SearchLibrary {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max });
            assert!(player_view(&s.st, B).revealed.is_empty());
            if max > 0 {
                assert_eq!(s.options().len(), 3);
                assert!(s.options().iter().any(|o|matches!(o,OptionDesc::Card{card} if s.st.card_def(*card).name=="Test White Lake")));
            }
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.respond(Response::Pick((0..choose).collect()));
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        } else {
            assert_eq!(max, 0);
        }
        assert_eq!(
            s.count(|e| matches!(e, Event::SearchedLibrary { player: A })),
            1
        );
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(
            s.events
                .iter()
                .filter_map(|e| match e {
                    Event::Revealed { player: A, cards } => Some(cards.len()),
                    _ => None,
                })
                .sum::<usize>(),
            choose
        );
        assert_eq!(s.st.zones.libraries[A.index()].len(), 8 - choose);
        assert_eq!(
            s.st.zones.hands[A.index()].len(),
            2 - usize::from(remove) + choose
        );
    }
}
#[test]
fn two_land_threshold_and_self_exile_cost() {
    let mut sc = scene();
    let lens = sc.card(A, Battlefield, "Test Blue Lens");
    sc.card(B, Battlefield, "Swamp");
    sc.cards(C, Battlefield, &["Island"; 2]);
    sc.card(A, Library, "Test White Lake");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(lens)).join(" ");
    assert!(
        text.contains("players who control at least two more lands than you"),
        "{text}"
    );
    s.activate("Test Blue Lens").pay().pass_all();
    assert!(s.find(A, Exile, "Test Blue Lens").is_some());
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options().len(), 5);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Battlefield, "Forest").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
}
#[test]
fn count_players_once_and_understand_other_permanent_types() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    sc.cards(B, Battlefield, &[NAME; 2]);
    sc.cards(C, Battlefield, &[NAME; 4]);
    sc.card(D, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Higher Trail").pay().pass_all();
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn reject_unsupported_types_differences_players_and_counts() {
    for tail in [
        "0MoreLandsThanYou$Amount",
        "11MoreLandsThanYou$Amount",
        "2MoreInstantsThanYou$Amount",
        "2MoreLandsThanTargeted$Amount",
        "2MoreLandsThanYou$LifeTotal",
        "2MoreSwampsThanYou$Amount",
    ] {
        let bad = LYNX.replace("1MoreLandsThanYou$Amount", tail);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
