//! D-294. See docs/rules-notes/d294-search.md. Invented scripts only.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LUCK: &str = "Name:Test Last Chance\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Card | Mandatory$ True | NoShuffle$ True | SubAbility$ Lose | SpellDescription$ Text.\n\
    SVar:Lose:DB$ Discard | Defined$ You | Mode$ Random | NumCards$ 1 | SubAbility$ Mix\n\
    SVar:Mix:DB$ Shuffle | Defined$ You\nOracle:Search your library for a card, put it into your hand, then discard a card at random. Shuffle your library.";
const BOTH: &str = "Name:Test Last Chance\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature.OppCtrl | SubAbility$ First | SpellDescription$ Text.\n\
    SVar:First:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | DefinedPlayer$ TargetedController | ChangeType$ Land.Basic | SubAbility$ Second\n\
    SVar:Second:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | DefinedPlayer$ You | ChangeType$ Land.Basic\n\
    Oracle:Destroy target creature an opponent controls. Its controller may search their library for a basic land card, put it onto the battlefield, then shuffle. You may search your library for a basic land card, put it onto the battlefield, then shuffle.";
const MIX: &str = "Name:Test Last Chance\nManaCost:0\nTypes:Instant\n\
    A:SP$ Shuffle | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Target player shuffles their library.";

fn start(spell: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[
                spell,
                "Name:Test Brass Sproutling\nManaCost:G\nTypes:Creature Plant\nPT:1/1\nOracle:",
            ],
            &[],
        ),
        294,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 5);
    sc.library(B, "Island", 6);
    sc.card(B, Zone::Battlefield, "Test Brass Sproutling");
    sc.card(A, Zone::Hand, "Test Last Chance");
    Script::new(sc.build())
}

#[test]
fn unrestricted_search_then_random_discard_then_a_single_shuffle() {
    let mut s = start(LUCK);
    s.cast("Test Last Chance").pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Pick(vec![0]));
    let events: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::SearchedLibrary { player: A } => Some("search"),
            Event::Revealed { .. } => Some("reveal"),
            Event::Discarded { player: A, .. } => Some("discard"),
            Event::Shuffled { player: A } => Some("shuffle"),
            _ => None,
        })
        .collect();
    assert_eq!(events, ["search", "discard", "shuffle"]);
    assert!(s.find(A, Zone::Graveyard, "Forest").is_some());
}

#[test]
fn a_targeted_shuffle_searches_nothing() {
    let mut s = start(MIX);
    s.cast("Test Last Chance").target_player(B).pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Shuffled { player: A } | Event::SearchedLibrary { .. } | Event::Revealed { .. }
        )),
        0
    );
}

#[test]
fn each_searcher_can_decline_independently_before_seeing_any_cards() {
    for choices in [[true, true], [true, false], [false, true], [false, false]] {
        let mut s = start(BOTH);
        s.cast("Test Last Chance")
            .target("Test Brass Sproutling")
            .pass_all();
        for (p, accept) in [B, A].into_iter().zip(choices) {
            assert_eq!((s.who(), s.kind()), (p, ChoiceKind::MayAbility));
            assert!(
                player_view(&s.st, p)
                    .revealed
                    .iter()
                    .all(|c| s.st.object(c.id).zone != Zone::Library)
            );
            s.pick("decide whether to search", |_, o| {
                matches!(
                    (o, accept),
                    (OptionDesc::Accept, true) | (OptionDesc::Decline, false)
                )
            });
            if accept {
                assert_eq!((s.who(), s.kind()), (p, ChoiceKind::SearchLibrary));
                s.respond(Response::Pick(if p == B { vec![] } else { vec![0] }));
            }
            assert_eq!(
                s.count(|e| matches!(e,Event::SearchedLibrary{player} if *player==p)),
                usize::from(accept)
            );
            assert_eq!(
                s.count(|e| matches!(e,Event::Shuffled{player} if *player==p)),
                usize::from(accept)
            );
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.find(A, Zone::Battlefield, "Forest").is_some(), choices[1]);
    }
}

#[test]
fn ambiguous_search_or_shuffle_stays_blocked() {
    for bad in [
        BOTH.replace("You may search", "Search"),
        MIX.replace("Player |", "Creature |"),
        MIX.replace("Player |", "Player | Defined$ You |"),
        MIX.replace("Player |", "Player | Optional$ True |"),
        MIX.replace("ValidTgts$ Player", "Defined$ Remembered"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
