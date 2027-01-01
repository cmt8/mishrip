//! D-1715. See docs/rules-notes/d1715-death-opponents.md.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const APPLE: &str = "Name:Test Red Apple\nManaCost:4\nTypes:Artifact\n\
 T:Mode$ ChangesZone | ValidCard$ Creature.counters_GE1_BOUNTY | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ Gift | TriggerDescription$ Text.\n\
 SVar:Gift:DB$ Draw | NumCards$ 1 | Defined$ Player.OpponentOf TriggeredCardController | SubAbility$ Heal\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 3 | Defined$ Player.OpponentOf TriggeredCardController\nOracle:Text.";
const GOAT: &str = "Name:Test Goat\nManaCost:2\nTypes:Creature Goat\nPT:2/2\nOracle:";
const TAKE: &str = "Name:Test Lure\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Giant Wind\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Permanent.nonLand | SpellDescription$ Text.\nOracle:Text.";

fn death(owner: PlayerId, stolen: bool, marked: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[APPLE, GOAT, TAKE, SWEEP], &[]),
        1715,
    );
    sc.turn(C, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    let watch = sc.card(A, Battlefield, "Test Red Apple");
    let goat = sc.card(owner, Battlefield, "Test Goat");
    if marked {
        sc.counters(
            goat,
            CounterKind::Named(CounterName::new("bounty").unwrap()),
            2,
        );
    }
    sc.cards(C, Hand, &["Test Giant Wind", "Test Lure"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(watch)).join(" ");
    assert!(
        text.contains("each of its controller's opponents draws a card")
            && text.contains("gains 3 life"),
        "{text}"
    );
    if stolen {
        s.cast("Test Lure").target_object(goat).pass_all();
    }
    s.cast("Test Giant Wind").pass_all().keep_graveyard_order();
    assert!(s.find(A, Graveyard, "Test Red Apple").is_some());
    assert!(s.find(owner, Graveyard, "Test Goat").is_some());
    s
}

#[test]
fn use_the_last_controller_even_when_the_watcher_also_leaves() {
    for (owner, stolen, recipients) in [(A, false, [C, B]), (B, false, [C, A]), (B, true, [A, B])] {
        let mut s = death(owner, stolen, true);
        assert_eq!(s.st.stack.len(), 1);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            let mark = g.events.len();
            g.pass_all();
            let events = &g.events[mark..];
            let draws: Vec<_> = events
                .iter()
                .filter_map(|event| match event {
                    Event::Drew { player, .. } => Some(*player),
                    _ => None,
                })
                .collect();
            assert_eq!(draws, recipients);
            for p in [A, B, C] {
                assert_eq!(
                    g.st.player(p).life,
                    if recipients.contains(&p) { 43 } else { 40 }
                );
            }
            let last_draw = events
                .iter()
                .rposition(|e| matches!(e, Event::Drew { .. }))
                .unwrap();
            let first_gain = events
                .iter()
                .position(|e| matches!(e, Event::LifeChanged { .. }))
                .unwrap();
            assert!(last_draw < first_gain);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn an_unmarked_creature_is_not_an_event() {
    let s = death(B, false, false);
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::Drew { .. } | Event::LifeChanged { .. })),
        0
    );
}

#[test]
fn refuse_wrong_sources_roles_optional_draws_and_unbound_amounts() {
    for bad in [
        APPLE.replace("Destination$ Graveyard", "Destination$ Exile"),
        APPLE.replace("TriggeredCardController", "TriggeredCardOwner"),
        APPLE.replace("NumCards$ 1", "NumCards$ 1 | OptionalDecider$ True"),
        APPLE.replace("LifeAmount$ 3", "LifeAmount$ X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
