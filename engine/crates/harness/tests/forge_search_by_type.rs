//! D-463. A found card remains in the library until the type test.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BIRD: &str = "Name:Test Soot Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const TREE: &str =
    "Name:Test Willow Arbor\nManaCost:no cost\nTypes:Land Creature Treefolk\nPT:1/1\nOracle:";
const CHARM: &str = "Name:Test Spring Charm\nManaCost:0\nTypes:Instant\n\
    A:SP$ Charm | Choices$ Find,Heal\n\
    SVar:Find:DB$ ChangeZone | Origin$ Library | Destination$ Library | ChangeType$ Creature,Land | ChangeNum$ 1 | Reveal$ True | Shuffle$ False | RememberChanged$ True | SubAbility$ Plant | SpellDescription$ Text.\n\
    SVar:Plant:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Battlefield | Tapped$ True | ConditionDefined$ Remembered | ConditionPresent$ Card.Land | ForgetChanged$ True | SubAbility$ Hold\n\
    SVar:Hold:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand | SubAbility$ Mix\n\
    SVar:Mix:DB$ Shuffle | Defined$ You | SubAbility$ Clear\n\
    SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
    SVar:Heal:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\n\
    Oracle:Choose one —\\n• Search your library for a creature or land card and reveal it. Put it onto the battlefield tapped if it is a land. Otherwise, put it into your hand. Then shuffle.\\n• You gain 2 life.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[BIRD, TREE, CHARM], &[]),
        463,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Zone::Hand, "Test Spring Charm");
    sc.card(A, Zone::Library, "Test Spring Charm");
    sc.card(B, Zone::Library, "Forest");
    sc
}
#[test]
fn reveal_one_match_before_moving_then_shuffle_once() {
    for (name, dest) in [
        ("Test Soot Owl", Zone::Hand),
        ("Test Willow Arbor", Zone::Battlefield),
        ("Forest", Zone::Battlefield),
    ] {
        let mut sc = scene();
        let found = sc.card(A, Zone::Library, name);
        sc.card(A, Zone::Library, "Island");
        let mut s = Script::new(sc.build());
        s.cast("Test Spring Charm").mode(0).pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options().len(), 2);
        assert!(player_view(&s.st, B).revealed.is_empty());
        assert_eq!(player_view(&s.st, A).revealed.len(), 3);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick(
            "the matching card",
            |_, o| matches!(o,OptionDesc::Card{card} if *card==found),
        );
        let got = s.find(A, dest, name).unwrap();
        assert_ne!(got, found);
        if dest == Zone::Battlefield {
            assert!(s.st.object(got).tapped);
        }
        let events: Vec<_> = s
            .events
            .iter()
            .filter_map(|e| match e {
                Event::SearchedLibrary { player: A } => Some("search"),
                Event::Revealed { player: A, cards } => {
                    assert_eq!(cards, &[found]);
                    Some("reveal")
                }
                Event::ZoneChange {
                    from: Zone::Library,
                    to,
                    ..
                } => {
                    assert_eq!(*to, dest);
                    Some("move")
                }
                Event::Shuffled { player: A } => Some("shuffle"),
                _ => None,
            })
            .collect();
        assert_eq!(events, ["search", "reveal", "move", "shuffle"]);
        assert!(player_view(&s.st, B).revealed.is_empty());
    }
}
#[test]
fn no_card_can_be_found_and_the_other_mode_never_searches() {
    for present in [true, false] {
        let mut sc = scene();
        if present {
            sc.card(A, Zone::Library, "Forest");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Spring Charm").mode(0).pass_all();
        if s.kind() == ChoiceKind::SearchLibrary {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::Revealed { .. }
                    | Event::ZoneChange {
                        from: Zone::Library,
                        ..
                    }
            )),
            0
        );
    }
    let mut s = Script::new(scene().build());
    s.cast("Test Spring Charm").mode(1).pass_all();
    assert_eq!(s.st.player(A).life, 22);
    assert_eq!(
        s.count(|e| matches!(e, Event::Shuffled { .. } | Event::SearchedLibrary { .. })),
        0
    );
}
#[test]
fn extra_conditions_counts_and_different_zones_remain_unsupported() {
    for (field, bad) in [
        ("ForgetChanged$ True", "ForgetChanged$ False"),
        ("Card.Land", "Card.Instant"),
        (
            "ConditionPresent$ Card.Land",
            "ConditionPresent$ Card.Land | ConditionCompare$ EQ0",
        ),
        ("Reveal$ True", "Reveal$ False"),
        ("ChangeNum$ 1", "ChangeNum$ 2"),
        ("Defined$ You", "Defined$ Opponent"),
        ("Tapped$ True", "Tapped$ True | Optional$ True"),
        (
            "Origin$ Library | Destination$ Hand",
            "Origin$ Exile | Destination$ Hand",
        ),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        let script = CHARM.replace(field, bad);
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
