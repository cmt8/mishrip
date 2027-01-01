//! D-1037. Keep one revealed land in the library until the offer is answered.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MAP: &str = "Name:Test Cowrie Map\nManaCost:2\nTypes:Artifact\n\
 A:AB$ ChangeZone | Cost$ T RemoveAnyCounter<1/Any/Permanent> | Origin$ Library | Destination$ Library | ChangeType$ Island | ChangeNum$ 1 | Reveal$ True | Shuffle$ False | RememberChanged$ True | SubAbility$ Place | SpellDescription$ Text.\n\
 SVar:Place:DB$ ChangeZone | Defined$ Remembered | ConditionCheckSVar$ Most | ConditionSVarCompare$ GTMine | Optional$ True | Origin$ Library | Destination$ Battlefield | Tapped$ True | ForgetChanged$ True | SubAbility$ Hold\n\
 SVar:Hold:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand | Shuffle$ True | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Most:PlayerCountOpponents$HighestValid Land.YouCtrl\nSVar:Mine:Count$Valid Land.YouCtrl\n\
 Oracle:Search your library for an Island card and reveal it. You may put it onto the battlefield tapped if an opponent has more lands. Otherwise, put it into your hand. Then shuffle.";
const SHORE: &str = "Name:Test Cloud Shore\nManaCost:no cost\nTypes:Land Island\nOracle:";
const TIDE: &str = "Name:Test Measured Tide\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Origin$ Library | Destination$ Library | ChangeType$ Land.Basic | Reveal$ True | Shuffle$ False | RememberChanged$ True | SubAbility$ Place | SpellDescription$ Text.\n\
 SVar:Place:DB$ ChangeZone | Defined$ Remembered | ConditionPresent$ Land.namedTest_Cloud_Shore+YouCtrl | Optional$ True | Origin$ Library | Destination$ Battlefield | Tapped$ True | ForgetChanged$ True | SubAbility$ Hold\n\
 SVar:Hold:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand | SubAbility$ Mix\n\
 SVar:Mix:DB$ Shuffle | Defined$ You | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Search your library for a basic land and reveal it. You may put it onto the battlefield tapped if you control a land named Test Cloud Shore. Otherwise, take it into hand. Then shuffle.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[MAP, SHORE, TIDE], &[]),
        1037,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 3);
        sc.card(p, Battlefield, "Island");
    }
    sc.card(A, Library, "Test Cloud Shore");
    sc
}
fn answer(s: &mut Script, take: bool) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.who(), A);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick("land offer", |_, o| {
        *o == if take {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}

#[test]
fn one_opponent_must_have_strictly_more_and_the_searcher_can_decline() {
    for (ahead, take) in [(false, false), (true, false), (true, true)] {
        let mut sc = scene();
        let map = sc.card(A, Battlefield, "Test Cowrie Map");
        let charge = sc.card(A, Battlefield, "Test Cowrie Map");
        sc.counters(charge, CounterKind::CHARGE, 1);
        if ahead {
            sc.card(C, Battlefield, "Swamp");
        }
        let mut s = Script::new(sc.build());
        s.pick(
            "activate",
            |_, o| matches!(o,OptionDesc::ActivateAbility {source,..} if *source==map),
        )
        .pass_all();
        assert!(s.st.object(map).tapped);
        assert_eq!(s.st.object(charge).counters_of(CounterKind::CHARGE), 0);
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.options().len(), 1);
        assert!(player_view(&s.st, B).revealed.is_empty());
        let found = s.find(A, Library, "Test Cloud Shore").unwrap();
        s.respond(Response::Pick(vec![0]));
        assert!(
            s.events
                .iter()
                .any(|e| matches!(e, Event::Revealed{player:A,cards} if cards==&[found]))
        );
        if ahead {
            assert_eq!(s.find(A, Library, "Test Cloud Shore"), Some(found));
            answer(&mut s, take);
        }
        let dest = if take { Battlefield } else { Hand };
        let moved = s
            .find(A, dest, "Test Cloud Shore")
            .unwrap_or_else(|| panic!("{ahead}/{take} {:?} {:?}", s.kind(), s.events));
        if take {
            assert!(s.st.object(moved).tapped);
        }
        assert_eq!(
            s.count(|e| matches!(e, Event::ZoneChange { from: Library, .. })),
            1
        );
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    }
}

#[test]
fn named_land_must_be_yours_and_a_miss_still_shuffles() {
    for (owner, miss) in [(B, false), (A, false), (A, true)] {
        let mut sc = scene();
        sc.card(owner, Battlefield, "Test Cloud Shore");
        sc.card(A, Hand, "Test Measured Tide");
        let mut s = Script::new(sc.build());
        s.cast("Test Measured Tide").pass_all();
        assert_eq!(s.options().len(), 3);
        if miss {
            s.respond(Response::Pick(vec![]));
            assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        } else {
            s.respond(Response::Pick(vec![0]));
            if owner == A {
                answer(&mut s, true);
            }
            assert!(
                s.find(A, if owner == A { Battlefield } else { Hand }, "Forest")
                    .is_some(),
                "{owner:?} {:?} {:?}",
                s.kind(),
                s.events
            );
        }
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    }
}

#[test]
fn require_exact_condition_reveal_and_final_shuffle() {
    for (script, old, new) in [
        (MAP, "GTMine", "GEMine"),
        (MAP, "HighestValid", "LowestValid"),
        (MAP, "Shuffle$ True", "Shuffle$ False"),
        (TIDE, "+YouCtrl", "+OppCtrl"),
        (TIDE, "Reveal$ True", "Reveal$ False"),
        (TIDE, "ForgetChanged$ True", "ForgetChanged$ False"),
        (TIDE, "Optional$ True", "Optional$ False"),
        (TIDE, "Defined$ You", "Defined$ Opponent"),
    ] {
        let bad = script.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
