//! D-1061. Look, choose and check mana value as a card enters.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LIGHT: &str = "Name:Test Snow Light\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Dig | DigNum$ 3 | ChangeNum$ 1 | Optional$ True | ChangeValid$ Creature | PrimaryPrompt$ Choose a creature | DestinationZone$ Library | LibraryPosition$ 0 | RememberChanged$ True | RestRandomOrder$ True | SubAbility$ Big | SpellDescription$ Text.\n\
SVar:Big:DB$ ChangeZone | Origin$ All | Destination$ Battlefield | Defined$ Remembered | ConditionDefined$ Remembered | ConditionPresent$ Creature.cmcGT2 | SubAbility$ Small\n\
SVar:Small:DB$ ChangeZone | Origin$ All | Destination$ Battlefield | WithCountersType$ P1P1 | WithCountersAmount$ 4 | Defined$ Remembered | ConditionDefined$ Remembered | ConditionPresent$ Creature.cmcLE2 | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
Oracle:Look at the top three cards of your library. You may put a creature card from among them onto the battlefield. If that card has mana value 2 or less, it enters with four additional +1/+1 counters on it. Put the rest on the bottom of your library in a random order.";
const FOX: &str =
    "Name:Test Snow Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/1\nK:etbCounter:P1P1:1\nOracle:Text.";
const ELK: &str = "Name:Test Snow Elk\nManaCost:3\nTypes:Creature Elk\nPT:3/1\nOracle:Text.";
const DOUBLE: &str = "Name:Test Snow Mirror\nManaCost:1\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ You | ValidObject$ Permanent.inZoneBattlefield,Player | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceCounter | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LIGHT, FOX, ELK, DOUBLE], &[]),
        1061,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.card(A, Hand, "Test Snow Light");
    sc
}
#[test]
fn the_boundary_bonus_combines_with_the_creatures_own_entry_and_is_replaceable() {
    for (name, expected) in [("Test Snow Fox", 10), ("Test Snow Elk", 0)] {
        let mut sc = board();
        sc.card(A, Battlefield, "Test Snow Mirror");
        let rest = sc.cards(A, Library, &["Island", "Test Snow Light"]);
        let card = sc.card(A, Library, name);
        let mut s = Script::new(sc.build());
        let words =
            rules_text(s.st.card_def(s.find(A, Hand, "Test Snow Light").unwrap())).join(" ");
        assert!(
            words.contains("mana value 2 or less")
                && words.contains("four additional +1/+1 counters"),
            "{words}"
        );
        s.cast("Test Snow Light").pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options(), [OptionDesc::Card { card }]);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let n = s.events.len();
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![0]));
            if expected > 0 {
                assert_eq!(g.kind(), ChoiceKind::ChooseReplacement);
                g.pick(
                    "apply the creature's own entry first",
                    |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==card),
                );
            }
            let id = g.find(A, Battlefield, name).unwrap();
            assert_eq!(g.st.object(id).counters_of(PlusOne), expected);
            let deck = g.st.zones.list(Library, A);
            assert_eq!(deck.len(), 10);
            assert!(deck[..2].iter().all(|x| rest.contains(x)));
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_decline_and_a_miss_leave_the_same_private_decision_and_public_events() {
    let mut views = vec![];
    let mut events = vec![];
    for name in ["Test Snow Fox", "Test Snow Light"] {
        let mut sc = board();
        let cards = sc.cards(A, Library, &["Island", name, "Island"]);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast("Test Snow Light").pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        views.push(player_view(&s.st, B));
        assert_eq!(s.options().len(), usize::from(name == "Test Snow Fox"));
        s.respond(Response::Pick(vec![]));
        assert!(s.st.zones.battlefield.is_empty());
        assert!(
            s.st.zones.list(Library, A)[..3]
                .iter()
                .all(|id| cards.contains(id))
        );
        events.push(EventView::new(&start, Seat::Spectator).redact(&s.events));
    }
    assert_eq!(views[0], views[1]);
    assert_eq!(events[0], events[1]);
}
#[test]
fn reject_overlapping_or_incomplete_tests_and_public_looks() {
    for bad in [
        LIGHT.replace("cmcLE2", "cmcLE3"),
        LIGHT.replace("cmcGT2", "cmcGE2"),
        LIGHT.replace("WithCountersAmount$ 4", "WithCountersAmount$ X"),
        LIGHT.replace("Origin$ All", "Origin$ Graveyard"),
        LIGHT.replace("Look at the top", "Reveal the top"),
        LIGHT.replace("Optional$ True", "Optional$ False"),
        LIGHT.replace("RestRandomOrder$ True", "RestRandomOrder$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
