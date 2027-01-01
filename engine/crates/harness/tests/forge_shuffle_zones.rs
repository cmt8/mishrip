//! D-452. See docs/rules-notes/d452-shuffle-zones.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Command, Exile, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const GULL: &str = "Name:Test Tidal Gull\nManaCost:0\nTypes:Legendary Creature Bird\nPT:1/1\n\
 A:AB$ PutCounter | Cost$ T | CounterType$ P1P1 | SpellDescription$ Text.\n\
 T:Mode$ CounterAdded | CounterType$ P1P1 | CounterAmount$ EQ2 | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Tides | TriggerDescription$ Text.\n\
 SVar:Tides:DB$ ChangeZoneAll | Origin$ Graveyard,Hand | Destination$ Library | ChangeType$ Card.YouOwn | Shuffle$ True | SubAbility$ Gifts\n\
 SVar:Gifts:DB$ Draw | Defined$ You | NumCards$ 2 | SubAbility$ Leave\n\
 SVar:Leave:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile\n\
 Oracle:When the second +1/+1 counter is put on this creature, shuffle your hand and graveyard into your library, then draw two cards. Exile this creature.";
const WAVE: &str = "Name:Test Tidal Wave\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZoneAll | ChangeType$ Card | Origin$ Hand,Graveyard | Destination$ Library | Shuffle$ True | UseAllOriginZones$ True | SubAbility$ Gift | SpellDescription$ Text.\n\
 SVar:Gift:DB$ Draw | Defined$ Player | NumCards$ 2\n\
 Oracle:Each player shuffles their hand and graveyard into their library, then draws two cards.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GULL, WAVE], &[]),
        452,
    );
    sc.turn(B, Step::PrecombatMain);
    sc
}

fn shuffles(s: &Script) -> Vec<PlayerId> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::Shuffled { player } => Some(*player),
            _ => None,
        })
        .collect()
}

#[test]
fn counter_trigger_completes_both_moves_before_shuffling_and_drawing_then_exiles_its_source() {
    let mut sc = setup();
    let gull = sc.card(B, Battlefield, "Test Tidal Gull");
    sc.counters(gull, CounterKind::PlusOne, 1);
    sc.card(B, Hand, "Forest");
    sc.card(B, Graveyard, "Island");
    sc.card(A, Hand, "Swamp");
    sc.card(C, Graveyard, "Mountain");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(gull)).join(" ");
    assert!(
        text.contains("shuffle your hand and graveyard into your library"),
        "{text}"
    );
    s.activate("Test Tidal Gull").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(shuffles(&s), [B]);
    assert!(s.find(B, Hand, "Forest").is_some());
    assert!(s.find(B, Hand, "Island").is_some());
    assert!(s.find(B, Exile, "Test Tidal Gull").is_some());
    assert!(s.find(A, Hand, "Swamp").is_some());
    assert!(s.find(C, Graveyard, "Mountain").is_some());
    assert_eq!(s.st.player(B).drawn_this_turn, 2);
    let pos = |f: fn(&Event) -> bool| s.events.iter().position(f).unwrap();
    let shuffle = pos(|e| matches!(e, Event::Shuffled { .. }));
    assert!(
        pos(|e| matches!(
            e,
            Event::ZoneChange {
                from: Hand,
                to: Library,
                ..
            }
        )) < shuffle
    );
    assert!(
        pos(|e| matches!(
            e,
            Event::ZoneChange {
                from: Graveyard,
                to: Library,
                ..
            }
        )) < shuffle
    );
    assert!(shuffle < pos(|e| matches!(e, Event::Drew { .. })));
    assert!(
        s.events
            .iter()
            .rposition(|e| matches!(e, Event::Drew { .. }))
            .unwrap()
            < pos(|e| matches!(
                e,
                Event::ZoneChange {
                    from: Battlefield,
                    to: Exile,
                    ..
                }
            ))
    );
}

#[test]
fn every_player_shuffles_once_including_empty_sets_and_draws_from_their_own_library() {
    let mut sc = setup();
    sc.library(A, "Swamp", 3);
    sc.library(B, "Island", 2);
    sc.card(B, Hand, "Test Tidal Wave");
    sc.card(C, Hand, "Mountain");
    sc.card(C, Graveyard, "Mountain");
    let mut s = Script::new(sc.build());
    s.cast("Test Tidal Wave").pay().pass_all();
    assert_eq!(shuffles(&s), [B, C, A]);
    let draws: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Drew { player, .. } => Some(*player),
            _ => None,
        })
        .collect();
    assert_eq!(draws, [B, B, C, C, A, A]);
    assert!(
        s.events
            .iter()
            .rposition(|e| matches!(e, Event::Shuffled { .. }))
            .unwrap()
            < s.events
                .iter()
                .position(|e| matches!(e, Event::Drew { .. }))
                .unwrap()
    );
    assert!(s.find(B, Graveyard, "Test Tidal Wave").is_some());
    for (p, name) in [(A, "Swamp"), (B, "Island"), (C, "Mountain")] {
        assert_eq!(s.st.zones.hands[p.index()].len(), 2);
        assert!(s.find(p, Hand, name).is_some());
    }
    let view = player_view(&s.st, C);
    assert!(view.players[0].hand.is_none());
    assert!(view.players[0].library.is_none());
    assert_eq!(view.players[0].library_size, 1);
}

#[test]
fn replacement_can_remove_the_only_card_without_canceling_the_shuffle_and_replays() {
    for accept in [false, true] {
        let mut sc = setup();
        for p in [A, B, C] {
            sc.library(p, "Island", 2);
        }
        sc.commander(C, Hand, "Test Tidal Gull");
        sc.card(B, Hand, "Test Tidal Wave");
        let mut s = Script::new(sc.build());
        s.cast("Test Tidal Wave").pay().pass_all();
        assert_eq!((s.who(), s.kind()), (C, ChoiceKind::ChooseReplacement));
        assert!(player_view(&s.st, A).decision.is_none());
        assert!(shuffles(&s).is_empty());
        let n = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let pick = if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            };
            g.pick("commander", |_, o| *o == pick);
            assert_eq!(g.find(C, Command, "Test Tidal Gull").is_some(), accept);
            assert_eq!(shuffles(g), [B, C, A]);
            assert_eq!(g.st.zones.libraries[2].len(), usize::from(!accept));
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn incomplete_sets_conflicting_owners_and_unshuffled_destinations_are_rejected() {
    for bad in [
        GULL.replace("Card.YouOwn", "Card.OppOwn"),
        GULL.replace("Card.YouOwn", "Artifact.YouOwn"),
        GULL.replace("Shuffle$ True", "Shuffle$ False"),
        GULL.replace("Shuffle$ True", "Defined$ Opponent | Shuffle$ True"),
        GULL.replace("shuffle your", "each player shuffles their"),
        WAVE.replace(
            "Oracle:Each player",
            "Oracle:Exile Test Tidal Wave. Each player",
        ),
        WAVE.replace("UseAllOriginZones$ True", "UseAllOriginZones$ False"),
        WAVE.replace(
            "Origin$ Hand,Graveyard",
            "Origin$ Hand,Graveyard,Battlefield",
        ),
        WAVE.replace("Shuffle$ True | ", ""),
        WAVE.replace("ChangeType$ Card", "ChangeType$ Card | ValidTgts$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
