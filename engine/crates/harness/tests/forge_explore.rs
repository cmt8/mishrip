//! D-156. Invented games and scripts. See docs/rules-notes/d156-explore.md.

use card_model::{CounterKind, describe::rules_text};
use engine_core::client::{EventView, Seat};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, seat_view, step,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const SCOUT: &str = "Name:Test Hiker\nManaCost:0\nTypes:Creature Human Scout\nPT:2/2\nOracle:Text.";
const REMOVE: &str = "Name:Test Vanish\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn spell(body: &str) -> String {
    format!(
        "Name:Test Outing\nManaCost:0\nTypes:Sorcery\nA:SP$ {body} | SpellDescription$ Text.\nOracle:Text."
    )
}

fn watcher(filter: &str) -> String {
    format!(
        "Name:Test Camp\nManaCost:1\nTypes:Enchantment\n\
        T:Mode$ Explores | ValidCard$ Creature.YouCtrl {filter} | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ PutCounter | CounterType$ P1P1\nOracle:Text."
    )
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut cards = cards.to_vec();
    cards.extend([SCOUT, REMOVE]);
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&cards, &[]),
        156,
    );
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn plus(s: &Script, object: ObjectId) -> u32 {
    s.st.object(object).counters_of(CounterKind::PlusOne)
}

fn explorations(s: &Script) -> Vec<(PlayerId, ObjectId, Option<bool>)> {
    s.events
        .iter()
        .filter_map(|event| match event {
            Event::Explored {
                player,
                object,
                land,
            } => Some((*player, *object, *land)),
            _ => None,
        })
        .collect()
}

fn choose(s: &mut Script, pick: Vec<usize>, bad: &[Vec<usize>]) {
    let player = s.who();
    let view = player_view(&s.st, player);
    let mut agent = ai::HeuristicAgent::new(1, s.st.catalog.clone());
    let mut random = ai::RandomAgent::new(1);
    for result in [
        agent.decide(&view, s.decision()),
        random.decide(&view, s.decision()),
    ] {
        s.decision().validate(&result).unwrap();
    }
    let before = s.st.state_hash();
    for invalid in bad {
        assert!(step(&mut s.st, Response::Pick(invalid.clone())).is_err());
        assert_eq!(s.st.state_hash(), before);
    }
    let mut loaded = load_json(&save_json(&s.st)).unwrap();
    let mut cloned = s.st.clone();
    let pick = Response::Pick(pick);
    let a = step(&mut loaded, pick.clone()).unwrap();
    let b = step(&mut cloned, pick.clone()).unwrap();
    assert_eq!(a.truth, b.truth);
    assert_eq!(a.next, b.next);
    s.respond(pick);
    assert_eq!(s.st.state_hash(), loaded.state_hash());
}

// CR 701.44a. The target's controller reveals and decides. Counters
// and replacement effects precede the choice. The same object can be
// revealed twice without moving or changing the library order.
#[test]
fn a_nonland_on_top_twice_then_in_the_graveyard() {
    let double = "Name:Test Echo\nManaCost:1\nTypes:Enchantment\n\
        R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ValidCounterType$ P1P1 | ReplaceWith$ More | Description$ Text.\n\
        SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
        SVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
    let mut sc = scenario(&[double, &spell("Explore | Num$ 2 | ValidTgts$ Creature")]);
    let scout = sc.card(P1, Zone::Battlefield, "Test Hiker");
    sc.card(P1, Zone::Battlefield, "Test Echo");
    let secret = sc.card(P1, Zone::Library, "Forest");
    let top = sc.card(P1, Zone::Library, "Test Hiker");
    let id = sc.card(P0, Zone::Hand, "Test Outing");
    let start = sc.build();
    assert!(
        rules_text(start.card_def(id))
            .join(" ")
            .contains("Target creature explores twice")
    );
    let mut s = Script::new(start.clone());
    s.cast("Test Outing").target_object(scout).pass_all();
    for n in 1..=2 {
        assert_eq!(s.who(), P1);
        assert_eq!(s.kind(), ChoiceKind::ExploreGraveyard);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options(), &[OptionDesc::Card { card: top }]);
        assert_eq!(plus(&s, scout), 2 * n);
        assert_eq!(explorations(&s).len(), (n - 1) as usize);
        assert_eq!(player_view(&s.st, P1).revealed.len(), 1);
        for seat in [Seat::Player(P0), Seat::Spectator] {
            let visible = seat_view(&s.st, seat);
            assert!(visible.decision.is_none());
            assert_eq!(visible.waiting, Some((P1, ChoiceKind::ExploreGraveyard)));
            let told = EventView::new(&start, seat).redact(&s.events);
            assert!(
                told.iter()
                    .any(|e| matches!(e, Event::Identified { object, .. } if *object == top))
            );
            assert!(
                !told
                    .iter()
                    .any(|e| matches!(e, Event::Identified { object, .. } if *object == secret))
            );
            assert!(
                told.iter()
                    .any(|e| matches!(e, Event::Revealed { cards, .. } if cards == &[top]))
            );
        }
        choose(
            &mut s,
            if n == 1 { vec![] } else { vec![0] },
            &[vec![1], vec![0, 0]],
        );
    }
    assert_eq!(
        s.count(|e| matches!(e, Event::NoLongerRevealed { cards } if cards == &[top])),
        1
    );
    assert_eq!(
        s.count(|e| matches!(e, Event::Revealed { cards, .. } if cards == &[top])),
        2
    );
    assert_eq!(explorations(&s), vec![(P1, scout, Some(false)); 2]);
    assert!(!s.st.objects.contains_key(&top));
    assert!(s.find(P1, Zone::Graveyard, "Test Hiker").is_some());
    assert_eq!(s.st.zones.list(Zone::Library, P1), &[secret]);
}

// CR 701.44b. The unqualified trigger also fires for an empty
// library, but neither revealed-card filter does. No land is drawn.
#[test]
fn empty_library_and_revealed_card_filters() {
    for (card, result) in [
        (None, None),
        (Some("Forest"), Some(true)),
        (Some("Test Hiker"), Some(false)),
    ] {
        for (filter, wanted) in [
            ("", None),
            ("| ValidExplored$ Land", Some(true)),
            ("| ValidExplored$ Card.nonLand", Some(false)),
        ] {
            let mut sc = scenario(&[&watcher(filter), &spell("Explore | ValidTgts$ Creature")]);
            let scout = sc.card(P0, Zone::Battlefield, "Test Hiker");
            let camp = sc.card(P0, Zone::Battlefield, "Test Camp");
            sc.card(P1, Zone::Battlefield, "Test Camp");
            if let Some(card) = card {
                sc.card(P0, Zone::Library, card);
            }
            sc.card(P0, Zone::Hand, "Test Outing");
            let mut s = Script::new(sc.build());
            s.cast("Test Outing").target_object(scout).pass_all();
            if result == Some(false) {
                s.respond(Response::Pick(vec![0]));
            }
            assert_eq!(explorations(&s), vec![(P0, scout, result)]);
            assert_eq!(plus(&s, scout), u32::from(result != Some(true)));
            assert_eq!(
                s.find(P0, Zone::Hand, "Forest").is_some(),
                result == Some(true)
            );
            assert_eq!(
                s.count(|e| matches!(e, Event::Drew { .. } | Event::DrewFromEmptyLibrary { .. })),
                0
            );
            let fires = wanted.is_none() || result == wanted;
            assert_eq!(s.st.stack.len(), usize::from(fires));
            if fires {
                let explored = s
                    .events
                    .iter()
                    .position(|e| matches!(e, Event::Explored { .. }))
                    .unwrap();
                let triggered = s
                    .events
                    .iter()
                    .position(|e| matches!(e, Event::Triggered { source, .. } if *source == camp))
                    .unwrap();
                assert!(explored < triggered);
                s.pass_all();
                assert_eq!(plus(&s, camp), 1);
            }
        }
    }
}

// CR 701.44c, 608.2h. The explorer changed hands and then left
// before the trigger that names it could resolve.
#[test]
fn triggering_permanent_uses_its_last_controller() {
    let camp = "Name:Test Expedition\nManaCost:1\nTypes:Enchantment\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Go | TriggerDescription$ Text.\n\
        SVar:Go:DB$ Explore | Defined$ TriggeredCardLKICopy\nOracle:Text.";
    let take = "Name:Test Recruit\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[camp, take, &watcher("")]);
    sc.card(P0, Zone::Battlefield, "Test Expedition");
    let watch = sc.card(P1, Zone::Battlefield, "Test Camp");
    sc.cards(P0, Zone::Hand, &["Test Hiker", "Test Vanish"]);
    sc.card(P1, Zone::Hand, "Test Recruit");
    sc.card(P1, Zone::Library, "Test Hiker");
    let mut s = Script::new(sc.build());
    s.cast("Test Hiker").pass_all();
    let scout = s.find(P0, Zone::Battlefield, "Test Hiker").unwrap();
    s.pass()
        .cast("Test Recruit")
        .target_object(scout)
        .pass_all();
    s.cast("Test Vanish")
        .target_object(scout)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::ExploreGraveyard);
    assert_eq!(s.who(), P1);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(explorations(&s), vec![(P1, scout, Some(false))]);
    assert_eq!(s.count(|e| matches!(e, Event::CountersPut { .. })), 0);
    assert!(s.find(P1, Zone::Graveyard, "Test Hiker").is_some());
    s.pass_all();
    assert_eq!(plus(&s, watch), 1);
}

// CR 701.44d. Even after a reveal you can still choose the order of
// your other explorers. AP chooses first, even if NAP's entered first.
#[test]
fn repeat_the_order_choice_after_each_completed_exploration() {
    let mut sc = scenario(&[&spell("Explore | Defined$ Valid Creature.Human")]);
    let last = sc.card(P1, Zone::Battlefield, "Test Hiker");
    let ids = sc.cards(P0, Zone::Battlefield, &["Test Hiker"; 3]);
    sc.cards(P0, Zone::Library, &["Test Hiker", "Forest"]);
    sc.card(P0, Zone::Hand, "Test Outing");
    let mut s = Script::new(sc.build());
    s.cast("Test Outing").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ExploreOrder);
    assert_eq!(s.who(), P0);
    assert_eq!(s.options().len(), 3);
    choose(&mut s, vec![1], &[vec![], vec![0, 1], vec![3]]);
    assert_eq!(explorations(&s), vec![(P0, ids[1], Some(true))]);
    assert_eq!(s.kind(), ChoiceKind::ExploreOrder);
    assert_eq!(s.options().len(), 2);
    choose(&mut s, vec![1], &[vec![2]]);
    assert_eq!(s.kind(), ChoiceKind::ExploreGraveyard);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(
        explorations(&s),
        vec![
            (P0, ids[1], Some(true)),
            (P0, ids[2], Some(false)),
            (P0, ids[0], None),
            (P1, last, None)
        ]
    );
    for id in [ids[0], ids[2], last] {
        assert_eq!(plus(&s, id), 1);
    }
}

#[test]
fn entering_source_that_died_before_its_trigger_resolves() {
    let explorer = "Name:Test Guide\nManaCost:0\nTypes:Creature Human\nPT:1/1\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Go | TriggerDescription$ Text.\n\
        SVar:Go:DB$ Explore\nOracle:Text.";
    let mut sc = scenario(&[explorer]);
    sc.cards(P0, Zone::Hand, &["Test Guide", "Test Vanish"]);
    sc.card(P0, Zone::Library, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Guide").pass_all();
    let scout = s.find(P0, Zone::Battlefield, "Test Guide").unwrap();
    s.cast("Test Vanish")
        .target_object(scout)
        .pass_all()
        .pass_all();
    assert_eq!(explorations(&s), vec![(P0, scout, Some(true))]);
    assert!(s.find(P0, Zone::Hand, "Forest").is_some());
}

#[test]
fn returning_card_explores_twice_as_a_new_permanent() {
    let ret = "Name:Test Rebuild\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ ChangeZone | Origin$ Graveyard | ValidTgts$ Creature.YouOwn | Destination$ Battlefield | RememberChanged$ True | SubAbility$ Go | SpellDescription$ Text.\n\
        SVar:Go:DB$ Explore | Num$ 2 | Defined$ Remembered | SubAbility$ Forget\n\
        SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
    let mut sc = scenario(&[ret]);
    let old = sc.card(P0, Zone::Graveyard, "Test Hiker");
    sc.card(P0, Zone::Hand, "Test Rebuild");
    let mut s = Script::new(sc.build());
    s.cast("Test Rebuild").target_object(old).pass_all();
    let scout = s.find(P0, Zone::Battlefield, "Test Hiker").unwrap();
    assert_ne!(scout, old);
    assert_eq!(plus(&s, scout), 2);
    assert_eq!(explorations(&s), vec![(P0, scout, None); 2]);
}

// CR 608.2b. The activated ability needs a legal target. Being
// instructed to explore as a specific permanent is different.
#[test]
fn map_activation_costs_and_invalid_target() {
    let chart = "Name:Test Chart Token\nManaCost:no cost\nColors:colorless\nTypes:Artifact Map\n\
        A:AB$ Explore | Cost$ 1 T Sac<1/CARDNAME/this chart> | ValidTgts$ Creature.YouCtrl | SorcerySpeed$ True | SpellDescription$ Text.\nOracle:Target creature you control explores once.";
    let make = spell("Token | TokenScript$ c_a_test_chart");
    let catalog = forge_test_catalog(&[SCOUT, REMOVE, &make], &[("c_a_test_chart", chart)]);
    for remove in [true, false] {
        let mut sc = Scenario::new(GameConfig::free_for_all(2), catalog.clone(), 156);
        sc.turn(P0, Step::PrecombatMain);
        sc.cards(P0, Zone::Hand, &["Test Outing", "Test Vanish"]);
        sc.card(P0, Zone::Battlefield, "Forest");
        let scout = sc.card(P0, Zone::Battlefield, "Test Hiker");
        sc.card(P1, Zone::Battlefield, "Test Hiker");
        let mut s = Script::new(sc.build());
        s.cast("Test Outing").pass_all();
        let map = s.find(P0, Zone::Battlefield, "Test Chart Token").unwrap();
        s.activate("Test Chart Token");
        assert_eq!(s.options().len(), 1);
        s.target_object(scout).pay();
        assert!(!s.st.objects.contains_key(&map));
        if remove {
            s.cast("Test Vanish").target_object(scout).pass_all();
        }
        s.pass_all();
        if remove {
            assert!(explorations(&s).is_empty());
            assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
        } else {
            assert_eq!(plus(&s, scout), 1);
        }
    }
}

#[test]
fn reject_unsupported_explorers_counts_and_filter_combinations() {
    for line in [
        "Explore",
        "Explore | ValidTgts$ Player",
        "Explore | ValidTgts$ Creature | TargetMax$ 2",
        "Explore | ValidTgts$ Creature | Defined$ Self",
        "Explore | Defined$ Valid Creature | ValidTgts$ Creature",
        "Explore | Defined$ Valid Creature | Num$ 2",
        "Explore | Defined$ Remembered",
        "Explore | Defined$ TriggeredCardLKICopy",
        "Explore | Num$ Unknown | ValidTgts$ Creature",
        "Explore | ValidTgts$ Creature | RememberExplored$ True",
    ] {
        assert!(!forge_test_blockers(&spell(line)).is_empty(), "{line}");
    }
    for why in ["| ValidExplored$ Artifact", "| FirstTime$ True"] {
        assert!(!forge_test_blockers(&watcher(why)).is_empty(), "{why}");
    }
    assert!(
        !forge_test_blockers(&watcher("").replace("Creature.YouCtrl", "Creature.Red")).is_empty()
    );
}

#[test]
fn no_mixing_opposing_graveyards() {
    let text = "Name:Test Trail\nManaCost:1\nTypes:Creature Elf\nPT:1/1\n\
        A:AB$ ChangeZone | Cost$ 1 | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card.OppOwn | TargetMin$ 2 | TargetMax$ 2 | SubAbility$ Go | SpellDescription$ Text.\n\
        SVar:Go:DB$ Explore\nOracle:Text.";
    assert!(
        forge_test_blockers(text)
            .iter()
            .any(|b| b == "targets:one opponent's graveyard")
    );
}

// CR 701.44a, 122.6. One player controls the instruction but the
// exploring permanent's controller puts the counter on it.
#[test]
fn a_rivals_explorer_places_its_own_counter() {
    let tracker = "Name:Test Compass\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ CounterAddedOnce | ValidCard$ Creature | CounterType$ P1P1 | ValidSource$ You | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
    let mut sc = scenario(&[tracker, &spell("Explore | ValidTgts$ Creature")]);
    for p in [P0, P1] {
        sc.card(p, Zone::Battlefield, "Test Compass");
    }
    let explorer = sc.card(P1, Zone::Battlefield, "Test Hiker");
    sc.card(P0, Zone::Hand, "Test Outing");
    let mut s = Script::new(sc.build());
    s.cast("Test Outing").target_object(explorer).pass_all();
    assert_eq!(plus(&s, explorer), 1);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, P1);
    s.pass_all();
    assert_eq!(s.st.player(P1).life - s.st.player(P0).life, 3);
}
