//! D-1641. See docs/rules-notes/d1641-private-dig-reveals.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Bronze Pilot";
const PILOT: &str = "Name:Test Bronze Pilot\nManaCost:0\nTypes:Creature Pilot\nPT:1/2\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Workshop | TriggerDescription$ Text.\n\
 SVar:Workshop:DB$ Dig | DigNum$ 3 | ChangeNum$ 1 | Optional$ True | ChangeValid$ Equipment,Vehicle | Reveal$ True | RestRandomOrder$ True\n\
 Oracle:When this creature enters, look at the top three cards of your library. You may reveal an Equipment or Vehicle card from among them and put it into your hand. Put the rest on the bottom of your library in a random order.";
const MANY: &str = "Name:Test Bronze Pilot\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Dig | DigNum$ 3 | ChangeNum$ Any | ChangeValid$ Artifact | DestinationZone$ Hand | DestinationZone2$ Library | Reveal$ True | RestRandomOrder$ True | SpellDescription$ Text.\n\
 Oracle:Look at the top three cards of your library. You may reveal any number of artifact cards from among them and put the revealed cards into your hand. Put the rest on the bottom of your library in a random order.";
const BOAT: &str =
    "Name:Test Silver Boat\nManaCost:1\nTypes:Artifact Vehicle\nPT:2/2\nK:Crew:2\nOracle:Crew 2";
const POLE: &str =
    "Name:Test Copper Pole\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:2\nOracle:Equip {2}";

fn scene(card: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, BOAT, POLE], &[]),
        1641,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Hand, NAME);
    sc
}

fn look(s: &mut Script, card: &str) {
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("look at the top three cards")
            && text.contains("you may reveal")
            && text.contains("random order"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    if card == PILOT {
        s.pass_all();
    }
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
}

#[test]
fn the_look_stays_private_whether_or_not_there_are_matches() {
    for card in [PILOT, MANY] {
        let mut views = vec![];
        let mut streams = vec![];
        for top in ["Test Silver Boat", "Forest"] {
            let mut sc = scene(card);
            let ids = sc.cards(A, Library, &["Forest", top, "Forest"]);
            let start = sc.build();
            let mut s = Script::new(start.clone());
            look(&mut s, card);
            assert_eq!(s.options().len(), usize::from(top != "Forest"));
            views.push(player_view(&s.st, B));
            s.respond(Response::Pick(vec![]));
            assert!(s.st.zones.hands[A.index()].is_empty());
            assert!(
                s.st.zones.list(Library, A)[..3]
                    .iter()
                    .all(|id| ids.contains(id))
            );
            assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
            streams.push(EventView::new(&start, Seat::Spectator).redact(&s.events));
        }
        assert_eq!(views[0], views[1]);
        assert_eq!(streams[0], streams[1]);
    }
}

#[test]
fn only_the_chosen_artifacts_are_revealed_and_put_into_hand() {
    for (card, picks) in [(PILOT, vec![0]), (PILOT, vec![1]), (MANY, vec![0, 1])] {
        let mut sc = scene(card);
        let ids = sc.cards(
            A,
            Library,
            &["Test Silver Boat", "Forest", "Test Copper Pole"],
        );
        let mut s = Script::new(sc.build());
        look(&mut s, card);
        assert_eq!(s.options().len(), 2);
        assert_eq!(
            s.decision().validate(&Response::Pick(vec![0, 1])).is_ok(),
            card == MANY
        );
        let chosen = picks
            .iter()
            .map(|&i| match s.options()[i] {
                OptionDesc::Card { card } => card,
                _ => panic!(),
            })
            .collect::<Vec<_>>();
        assert!(chosen.iter().all(|id| [ids[0], ids[2]].contains(id)));
        let n = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(picks.clone()));
            assert_eq!(g.st.zones.hands[A.index()].len(), chosen.len());
            assert_eq!(g.count(|e|matches!(e,Event::Revealed{cards,..} if cards.len()==chosen.len()&&cards.iter().all(|id|chosen.contains(id)))),1);
            assert_eq!(g.count(|e| matches!(e, Event::Drew { .. })), 0);
            assert!(g.st.zones.list(Library, A)[..3 - chosen.len()].contains(&ids[1]));
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn incomplete_or_conflicting_instructions_do_not_override_a_reveal_flag() {
    for bad in [
        PILOT.replace("DigNum$ 3", "DigNum$ 4"),
        PILOT.replace("Equipment,Vehicle", "Equipment"),
        PILOT.replace("Optional$ True | ", ""),
        PILOT.replace("You may reveal", "Reveal"),
        PILOT.replace("in a random order", "in any order"),
        PILOT.replace("Reveal$ True", "Reveal$ True | NoReveal$ True"),
        PILOT.replace("Reveal$ True", "Reveal$ True | DestinationZone$ Graveyard"),
        MANY.replace("ChangeNum$ Any", "ChangeNum$ All"),
        MANY.replace("any number of", "up to two"),
        MANY.replace("Reveal$ True", "Reveal$ True | SubAbility$ Gain")
            + "\nSVar:Gain:DB$ GainLife | LifeAmount$ 2",
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
