//! D-933. CR 107.3, 303.4, 701.20 and 701.24.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, client::Seat,
    player_view, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Silt Serpent";
const WAKE: &str = "Name:Test Silt Serpent\nManaCost:X G\nTypes:Creature Serpent\nPT:1/2\n\
 K:etbCounter:P1P1:X\nSVar:X:Count$xPaid\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Look | TriggerDescription$ Text.\n\
 SVar:Look:DB$ Dig | DigNum$ X | Reveal$ True | ChangeNum$ 1 | ChangeValid$ Permanent.nonLand+cmcLEX | DestinationZone$ Battlefield | LibraryPosition2$ 0 | SubAbility$ Mix | Optional$ True | RestRandomOrder$ True\n\
 SVar:Mix:DB$ Shuffle | Defined$ You\n\
 Oracle:When you cast this spell, reveal the top X cards of your library. You may put a nonland permanent card from among them with mana value X or less onto the battlefield. Then shuffle the rest into your library.\n";
const RING: &str = "Name:Test Silt Band\nManaCost:2\nTypes:Artifact\nOracle:";
const FOX: &str = "Name:Test Silt Fox\nManaCost:3\nTypes:Creature Fox\nPT:2/3\nOracle:";
const STOP: &str = "Name:Test Silt Cut\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const AURA: &str = "Name:Test Silt Veil\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WAKE, RING, FOX, STOP, AURA], &[]),
        933,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 5]);
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Test Silt Cut");
    sc
}
fn shuffled(s: &Script) {
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::LibraryArranged { .. })), 0);
    assert!(player_view(&s.st, A).revealed.is_empty());
    assert!(player_view(&s.st, B).revealed.is_empty());
}
#[test]
fn reveal_and_filter_by_announced_x_even_when_the_spell_is_countered() {
    for counter in [false, true] {
        let mut sc = scene();
        let cards = sc.cards(A, Library, &["Test Silt Fox", "Test Silt Band"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("shuffle")
                && text.contains("mana value")
                && !text.contains("random order"),
            "{text}"
        );
        s.cast(NAME).x(2).pay();
        assert_eq!(s.st.stack.len(), 2);
        if counter {
            s.pass().cast("Test Silt Cut").target(NAME).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options(), [OptionDesc::Card { card: cards[1] }]);
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            assert_eq!(seat_view(&s.st, seat).revealed.len(), 2);
        }
        assert_eq!(s.count(|e|matches!(e,Event::Revealed{player:A,cards:ids} if ids.as_slice()==[cards[1],cards[0]])),1);
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.respond(Response::Pick(vec![0]));
            assert!(g.find(A, Battlefield, "Test Silt Band").is_some());
            assert!(g.find(A, Library, "Test Silt Fox").is_some());
            shuffled(g);
            if counter {
                assert!(g.find(A, Graveyard, NAME).is_some());
            } else {
                g.pass_all();
                let id = g.find(A, Battlefield, NAME).unwrap();
                assert_eq!(g.st.object(id).counters_of(PlusOne), 2);
            }
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn zero_misses_and_declines_all_shuffle_without_an_ordering_prompt() {
    for x in 0..=3 {
        let mut sc = scene();
        sc.cards(A, Library, &["Test Silt Fox", "Test Silt Cut", "Island"]);
        let mut s = Script::new(sc.build());
        s.cast(NAME).x(x).pay().pass_all();
        if x == 3 {
            assert_eq!(s.options().len(), 1);
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.list(Library, A).len(), 11);
        assert_eq!(
            s.count(|e| matches!(e, Event::Revealed { .. })),
            usize::from(x > 0)
        );
        shuffled(&s);
    }
}
#[test]
fn an_aura_stays_revealed_through_the_host_choice_and_stays_in_the_library_without_one() {
    for hosts in [false, true] {
        let mut sc = scene();
        let ids = if hosts {
            sc.cards(B, Battlefield, &["Test Silt Fox"; 2])
        } else {
            Vec::new()
        };
        sc.card(A, Library, "Test Silt Veil");
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .x(1)
            .pay()
            .pass_all()
            .respond(Response::Pick(vec![0]));
        if hosts {
            assert_eq!(s.kind(), ChoiceKind::AuraHost);
            let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut restored] {
                assert_eq!(seat_view(&g.st, Seat::Spectator).revealed.len(), 1);
                g.pick("host", |_, o| *o == OptionDesc::Card { card: ids[0] });
                let veil = g.find(A, Battlefield, "Test Silt Veil").unwrap();
                assert_eq!(g.st.object(veil).attached_to, Some(ids[0]));
            }
            assert_eq!(s.st.state_hash(), restored.st.state_hash());
        } else {
            assert!(s.find(A, Library, "Test Silt Veil").is_some());
        }
        shuffled(&s);
    }
}
#[test]
fn the_reveal_and_immediate_shuffle_must_agree() {
    for bad in [
        WAKE.replace(" | SubAbility$ Mix", ""),
        WAKE.replace("Defined$ You", "Defined$ Opponent"),
        WAKE.replace("Defined$ You", "Defined$ You | Condition$ Metalcraft"),
        WAKE.replace("Reveal$ True", "Reveal$ False"),
        WAKE.replace("Optional$ True", "Optional$ False"),
        WAKE.replace("LibraryPosition2$ 0", "LibraryPosition2$ -1"),
        WAKE.replace("RestRandomOrder$ True", "RestRandomOrder$ False"),
        WAKE.replace(
            "shuffle the rest into your library",
            "put the rest on top in any order",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
