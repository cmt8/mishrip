//! D-1849. Commanders in two public zones, followed by a graveyard shuffle.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SIGNAL: &str = "Name:Test Beacon Drum\nManaCost:1\nTypes:Artifact\n\
A:AB$ ChangeZoneAll | Cost$ T Exile<1/CARDNAME> | ChangeType$ Card.IsCommander+YouOwn | Origin$ Command,Graveyard | Destination$ Hand | SubAbility$ Mix | SpellDescription$ Text.\n\
SVar:Mix:DB$ ChangeZoneAll | ChangeType$ Card.YouOwn | Origin$ Graveyard | Destination$ Library | Shuffle$ True\nOracle:Return your commanders from the command zone and graveyard to your hand. Then shuffle your graveyard into your library.";
const CAPTAIN: &str = "Name:Test Rough Captain\nManaCost:1\nTypes:Legendary Creature Bird\nPT:2/2\nK:Partner\nOracle:Partner";
const PILOT: &str = "Name:Test Reed Pilot\nManaCost:1\nTypes:Legendary Creature Elf\nPT:2/2\nK:Partner\nOracle:Partner";
const HOST: &str = "Test Beacon Drum";
const FIRST: &str = "Test Rough Captain";
const SECOND: &str = "Test Reed Pilot";
fn setup() -> Scenario {
    assert_eq!(forge_test_blockers(SIGNAL), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SIGNAL, CAPTAIN, PILOT], &[]),
        1849,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, HOST);
    sc.commander(B, Command, FIRST);
    sc.commander(B, Graveyard, SECOND);
    sc.card(A, Command, "Island");
    sc
}

#[test]
fn cr_903_9b_independent_replacements_precede_the_group_and_the_shuffle() {
    for (one, two) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut sc = setup();
        let first = sc.commander(A, Command, FIRST);
        let second = sc.commander(A, Graveyard, SECOND);
        sc.card(A, Graveyard, "Mountain");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, HOST).unwrap())).join(" ");
        assert!(
            text.contains("all commanders you own")
                && text.contains("shuffle your graveyard into your library"),
            "{text}"
        );
        s.activate(HOST).pass_all();
        assert!(s.find(A, Exile, HOST).is_some());
        let answer = |s: &mut Script, take| {
            assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, A));
            s.pick("commander", |_, o| {
                *o == if take {
                    OptionDesc::Decline
                } else {
                    OptionDesc::Accept
                }
            });
        };
        answer(&mut s, one);
        assert_eq!(s.st.object(first).zone, Command);
        assert_eq!(s.st.object(second).zone, Graveyard);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
        let mark = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            answer(g, two);
            assert_eq!(g.kind(), ChoiceKind::Priority);
            for (take, name) in [(one, FIRST), (two, SECOND)] {
                let id = g.find(A, if take { Hand } else { Command }, name).unwrap();
                assert!(g.st.is_commander(id));
            }
            assert!(g.find(B, Command, FIRST).is_some());
            assert!(g.find(B, Graveyard, SECOND).is_some());
            assert!(g.find(A, Command, "Island").is_some());
            assert!(g.find(A, Library, "Mountain").is_some());
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn cr_701_24d_shuffle_even_with_an_empty_graveyard_and_no_eligible_commander() {
    let mut sc = setup();
    sc.commander(A, Battlefield, FIRST);
    sc.commander(A, Hand, SECOND);
    let mut s = Script::new(sc.build());
    s.activate(HOST).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Battlefield, FIRST).is_some());
    assert!(s.find(A, Hand, SECOND).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
}
#[test]
fn unsupported_zone_combinations_and_owners_are_blocked() {
    for (from, to) in [
        ("Command,Graveyard", "Command,Hand"),
        ("IsCommander+YouOwn", "IsCommander+OppOwn"),
        ("IsCommander+YouOwn", "YouOwn"),
        ("Destination$ Hand", "Destination$ Exile"),
    ] {
        assert!(
            !forge_test_blockers(&SIGNAL.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
