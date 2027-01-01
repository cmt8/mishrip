//! Revealing cards until one is found (decisions.md D-089; Forge's `DigUntil`). Invented
//! cards in Forge's script format, compiled the way real ones are and then played.
//! Rules text: docs/rules-notes/d089-ward-dig-until.md.

use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, GameState, PlayerId, Primitive, Response};
use harness::forge_test_catalog;
use harness::script::Script;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 31);
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn settle(s: &mut Script) {
    for _ in 0..5_000 {
        if s.next.is_none() || (s.st.stack.is_empty() && s.kind() == ChoiceKind::Priority) {
            return;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..(*min).max(1)).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("did not settle");
}

fn names(s: &Script, zone: Zone, p: PlayerId) -> Vec<String> {
    s.st.zones
        .list(zone, p)
        .iter()
        .map(|&c| s.name(c))
        .collect()
}

const LOOKOUT: &str = "Name:Test Lookout\nManaCost:2 G\nTypes:Creature Elf\nPT:1/3\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigDigUntil | TriggerDescription$ Text.\n\
    SVar:TrigDigUntil:DB$ DigUntil | Valid$ Land | ValidDescription$ land | FoundDestination$ Battlefield | Tapped$ True | RevealedDestination$ Library | RevealedLibraryPosition$ -1 | RevealRandomOrder$ True\n\
    Oracle:When this creature enters, reveal cards from the top of your library until you reveal a land card. Put that card onto the battlefield tapped and the rest on the bottom of your library in a random order.";

// CR 701.20 (2026-11-06): "reveal cards from the top of your library until you reveal a land
// card. Put that card onto the battlefield tapped and the rest on the bottom of your library
// in a random order." Every card revealed is revealed to every player (the events, and
// another seat's log, name them), and where each went.
#[test]
fn reveal_until_a_land_onto_the_battlefield() {
    let mut sc = scenario(&[LOOKOUT]);
    sc.library(P0, "Forest", 3);
    // Top of the library last: Elf, Elf, then the Forests.
    sc.cards(P0, Zone::Library, &["Test Elf", "Test Elf"]);
    sc.library(P1, "Forest", 5);
    sc.cards(P0, Zone::Battlefield, &["Forest", "Forest", "Forest"]);
    sc.card(P0, Zone::Hand, "Test Lookout");
    let st0: GameState = sc.build();
    let mut s = Script::new(st0.clone());
    s.cast("Test Lookout").pay();
    settle(&mut s);
    let revealed: Vec<Vec<String>> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Revealed { player, cards } if *player == P0 => Some(
                cards
                    .iter()
                    .map(|&c| st0.catalog.get(st0.object(c).card).name.clone())
                    .collect(),
            ),
            _ => None,
        })
        .collect();
    assert_eq!(revealed, [["Test Elf", "Test Elf", "Forest"]]);
    let forests =
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Forest" && s.st.object(id).tapped)
            .count();
    assert_eq!(
        forests,
        3 + 1,
        "the land found, tapped (and the three paid with)"
    );
    let lib = names(&s, Zone::Library, P0);
    assert_eq!(
        &lib[..2],
        ["Test Elf", "Test Elf"],
        "the rest at the bottom"
    );
    // Another seat sees the revealed cards by name.
    let theirs = harness::narrate(&st0, &s.events, engine_core::client::Seat::Player(P1));
    // P1's own stream (redacted): the reveal is there, with the cards it shows.
    let mut view = engine_core::client::EventView::new(&st0, engine_core::client::Seat::Player(P1));
    let seen = view.redact(&s.events);
    let shown = seen
        .iter()
        .find_map(|e| match e {
            Event::Revealed { player, cards } if *player == P0 => Some(cards.clone()),
            _ => None,
        })
        .expect("revealed to P1 too");
    assert_eq!(shown.len(), 3);
    assert!(!shown.contains(&engine_core::client::HIDDEN));
    assert!(
        theirs
            .iter()
            .any(|l| l.contains("reveals") && l.contains("Test Elf")),
        "{theirs:#?}"
    );
    let cat = forge_test_catalog(&[LOOKOUT], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Lookout").unwrap()));
    assert_eq!(
        text,
        [
            "When this creature enters, reveal cards from the top of your library until you reveal a land card. Put that card onto the battlefield tapped and the rest on the bottom of your library in a random order."
        ]
    );
}

// "Until you reveal a basic land card. Put that card into your hand and all other cards
// revealed this way into your graveyard." Nothing found: every card is revealed and put away.
#[test]
fn reveal_until_into_hand_rest_to_graveyard() {
    let druid = "Name:Test Hermit\nManaCost:1 G\nTypes:Creature Druid\nPT:1/1\n\
        A:AB$ DigUntil | Cost$ G | Valid$ Land.Basic | ValidDescription$ basic land | FoundDestination$ Hand | RevealedDestination$ Graveyard | SpellDescription$ Text.\n\
        Oracle:{G}: Reveal cards from the top of your library until you reveal a basic land card. Put that card into your hand and all other cards revealed this way into your graveyard.";
    let mut sc = scenario(&[druid]);
    sc.library(P0, "Forest", 1);
    sc.cards(P0, Zone::Library, &["Test Elf", "Test Golem"]);
    sc.library(P1, "Forest", 5);
    sc.cards(P0, Zone::Battlefield, &["Forest", "Forest", "Test Hermit"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Hermit").pay();
    settle(&mut s);
    assert!(s.find(P0, Zone::Hand, "Forest").is_some());
    assert_eq!(names(&s, Zone::Graveyard, P0), ["Test Golem", "Test Elf"]);
    assert!(s.st.zones.list(Zone::Library, P0).is_empty());
    // Again with nothing left: nothing is revealed.
    s.activate("Test Hermit").pay();
    settle(&mut s);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 1);
}

// "Each opponent reveals cards from the top of their library until they reveal a land card,
// then puts those cards into their graveyard" (no `FoundDestination$`: the found card goes
// with the rest).
#[test]
fn each_opponent_reveals_until() {
    let grind = "Name:Test Grinder\nManaCost:2 U B\nTypes:Creature Horror\nPT:2/2\n\
        A:AB$ DigUntil | Cost$ U | Defined$ Player.Opponent | Valid$ Land | ValidDescription$ land | RevealedDestination$ Graveyard | SpellDescription$ Text.\n\
        Oracle:{U}: Each opponent reveals cards from the top of their library until they reveal a land card, then puts those cards into their graveyard.";
    let mut sc = scenario(&[grind]);
    sc.library(P0, "Forest", 5);
    sc.library(P1, "Island", 2);
    sc.cards(P1, Zone::Library, &["Test Elf", "Test Golem"]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Test Grinder"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Grinder").pay();
    settle(&mut s);
    let mut gy = names(&s, Zone::Graveyard, P1);
    gy.sort();
    assert_eq!(gy, ["Island", "Test Elf", "Test Golem"]);
    assert_eq!(names(&s, Zone::Graveyard, P1).len(), 3);
    assert_eq!(s.st.zones.list(Zone::Library, P1).len(), 1);
}

// CR 701.20d: "If cards in a player's library are shuffled or otherwise reordered, any
// revealed cards that are reordered stop being revealed." The rest put on the bottom (in a
// random order) is no longer known to another seat: drawing one later tells P1 nothing.
#[test]
fn the_rest_put_on_the_bottom_stops_being_revealed() {
    let draw = "Name:Test Glimpse\nManaCost:G\nTypes:Sorcery\n\
        A:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Draw two cards.";
    let mut sc = scenario(&[LOOKOUT, draw]);
    // Bottom to top: Forest, Elf, Elf. The dig takes the Forest; the Elves go to the bottom.
    sc.card(P0, Zone::Library, "Forest");
    sc.cards(P0, Zone::Library, &["Test Elf", "Test Elf"]);
    sc.library(P1, "Forest", 5);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Forest", "Forest", "Forest", "Forest"],
    );
    sc.cards(P0, Zone::Hand, &["Test Lookout", "Test Glimpse"]);
    let st0: GameState = sc.build();
    let mut s = Script::new(st0.clone());
    s.cast("Test Lookout").pay();
    settle(&mut s);
    let before = s.events.len();
    s.cast("Test Glimpse").pay();
    settle(&mut s);
    let mut view = engine_core::client::EventView::new(&st0, engine_core::client::Seat::Player(P1));
    let seen = view.redact(&s.events);
    // The draws, as P1 is told them: unseen moves of hidden cards.
    let draws: Vec<&Event> = seen
        .iter()
        .filter(|e| {
            matches!(e, Event::MovedUnseen { from: Zone::Library, to: Zone::Hand, old, .. }
                if *old == engine_core::client::HIDDEN)
        })
        .collect();
    assert_eq!(draws.len(), 2, "{:?}", &seen[before.min(seen.len())..]);
    assert!(
        !seen.iter().any(|e| matches!(
            e,
            Event::ZoneChange {
                from: Zone::Library,
                to: Zone::Hand,
                ..
            }
        )),
        "P1 doesn't follow the drawn Elves"
    );
}

// D-634. CR 608.2h. A destroyed permanent's controller and all its
// card types come from its last battlefield characteristics.
const CURRENT:&str="Name:Test Wild Current
ManaCost:0
Types:Instant
A:SP$ Destroy | ValidTgts$ Permanent.OppCtrl | SubAbility$ Turn | SpellDescription$ Text.
SVar:Turn:DB$ DigUntil | Defined$ TargetedController | Valid$ Permanent.sharesCardTypeWith Targeted | FoundDestination$ Battlefield | RevealedDestination$ Library | RevealedLibraryPosition$ -1 | RevealRandomOrder$ True
Oracle:Destroy target permanent an opponent controls. Its controller reveals cards until they reveal a permanent card that shares a card type with it.";
const VESSEL: &str =
    "Name:Test Still Vessel\nManaCost:3\nTypes:Artifact Creature Golem\nPT:2/3\nOracle:";
const STONE: &str = "Name:Test Still Stone\nManaCost:1\nTypes:Artifact\nOracle:";
const ROOT: &str =
    "Name:Test Still Root\nManaCost:1\nTypes:Enchantment\nK:Indestructible\nOracle:Indestructible";
const HIDE: &str = "Name:Test Still Step\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Return target permanent to its owner's hand.";
fn surge(victim: &str, lib: &[&str]) -> Script {
    let mut sc = scenario(&[CURRENT, VESSEL, STONE, ROOT, HIDE]);
    sc.library(P0, "Forest", 4);
    sc.cards(P1, Zone::Library, lib);
    sc.card(P0, Zone::Hand, "Test Wild Current");
    sc.card(P0, Zone::Hand, "Test Still Step");
    let id = sc.card(P0, Zone::Battlefield, victim);
    let mut st = sc.build();
    st.objects.get_mut(&id).unwrap().controller = P1;
    st.generation += 1;
    let mut s = Script::new(st);
    s.cast("Test Wild Current").target_object(id).pay();
    s
}
#[test]
fn either_type_of_a_destroyed_multitype_permanent_can_stop_the_reveal() {
    for hit in ["Test Still Stone", "Test Elf"] {
        let mut s = surge(
            "Test Still Vessel",
            &["Test Still Vessel", hit, "Island", "Test Still Root"],
        );
        let mut copy = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.pass_all();
            assert_eq!(
                g.count(|e| matches!(e,Event::Revealed{player:P1,cards} if cards.len()==3)),
                1
            );
            assert!(g.find(P0, Zone::Graveyard, "Test Still Vessel").is_some());
            assert!(g.find(P1, Zone::Battlefield, hit).is_some());
            assert_eq!(
                names(g, Zone::Library, P1).last().unwrap(),
                "Test Still Vessel"
            );
            assert_eq!(g.st.zones.libraries[0].len(), 4);
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 0);
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn indestructible_still_reveals_and_failure_to_match_keeps_every_card() {
    let mut s = surge(
        "Test Still Root",
        &["Island", "Test Still Stone", "Test Elf"],
    );
    s.pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{player:P1,cards} if cards.len()==3)),
        1
    );
    assert!(s.find(P0, Zone::Battlefield, "Test Still Root").is_some());
    let mut lib = names(&s, Zone::Library, P1);
    lib.sort();
    assert_eq!(lib, ["Island", "Test Elf", "Test Still Stone"]);
}
#[test]
fn an_illegal_target_at_resolution_does_not_reveal() {
    let mut s = surge("Test Still Vessel", &["Test Elf"]);
    let id = s.find(P0, Zone::Battlefield, "Test Still Vessel").unwrap();
    s.cast("Test Still Step")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(P0, Zone::Hand, "Test Still Vessel").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    assert_eq!(names(&s, Zone::Library, P1), ["Test Elf"]);
}
#[test]
fn reject_other_controllers_filters_and_missing_random_order() {
    for bad in [
        CURRENT.replace("TargetedController", "You"),
        CURRENT.replace("TargetedController", "TargetedOwner"),
        CURRENT.replace("With Targeted", "With Remembered"),
        CURRENT.replace("RevealRandomOrder$ True", "RevealRandomOrder$ False"),
        CURRENT.replace("FoundDestination$ Battlefield", "FoundDestination$ Hand"),
        CURRENT.replace("SP$ Destroy", "SP$ Tap"),
    ] {
        assert!(
            !harness::forge_test_blockers(&bad).is_empty(),
            "compiled {bad}"
        );
    }
}

#[test]
fn kindred_can_be_the_shared_type_but_a_kindred_instant_cannot_enter() {
    let old = "Name:Test Old Light\nManaCost:1\nTypes:Kindred Enchantment Elf\nOracle:";
    let new = "Name:Test New Light\nManaCost:1\nTypes:Kindred Artifact Goblin\nOracle:";
    let skip = "Name:Test Flash Light\nManaCost:1\nTypes:Kindred Instant Elf\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[CURRENT, old, new, skip]);
    sc.library(P0, "Forest", 3);
    sc.card(P0, Zone::Hand, "Test Wild Current");
    let target = sc.card(P1, Zone::Battlefield, "Test Old Light");
    sc.cards(
        P1,
        Zone::Library,
        &["Test New Light", "Test Flash Light", "Test Elf"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Wild Current")
        .target_object(target)
        .pay()
        .pass_all();
    assert!(s.find(P1, Zone::Battlefield, "Test New Light").is_some());
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{player:P1,cards} if cards.len()==3)),
        1
    );
    assert!(s.find(P1, Zone::Library, "Test Flash Light").is_some());
}

// D-1364. Choices made among publicly revealed matches.
const THREAD: &str = "Name:Test Thread
ManaCost:0
Types:Sorcery
A:SP$ DigUntil | Valid$ Aura | FoundDestination$ Battlefield | OptionalFoundMove$ True | OptionalNoDestination$ Hand | RevealedDestination$ Library | RevealedLibraryPosition$ -1 | RevealRandomOrder$ True | SpellDescription$ Text.
Oracle:Reveal cards until you find an Aura. You may put it onto the battlefield. If you don't, put it into your hand. Put the rest on the bottom of your library in random order.";
const LACE: &str = "Name:Test Lace\nManaCost:W\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
const HOUND: &str =
    "Name:Test Veiled Hound\nManaCost:2\nTypes:Creature Dog\nPT:2/2\nK:Shroud\nOracle:Shroud";
const DOE: &str = "Name:Test Shielded Doe\nManaCost:2\nTypes:Creature Elk\nPT:2/2\nK:Protection from white\nOracle:Protection from white";

fn thread(script: &str, library: &[&str], host: bool) -> Script {
    let mut sc = scenario(&[script, LACE, HOUND, DOE, STONE]);
    sc.library(P1, "Forest", 3);
    sc.cards(P0, Zone::Library, library);
    sc.card(P0, Zone::Hand, "Test Thread");
    sc.card(P0, Zone::Battlefield, "Test Shielded Doe");
    if host {
        sc.card(P1, Zone::Battlefield, "Test Veiled Hound");
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Thread").pay().pass_all();
    s
}

#[test]
fn an_offered_aura_can_enchant_a_shrouded_creature_or_go_to_hand() {
    for (host, enter) in [(true, true), (true, false), (false, false)] {
        let mut s = thread(THREAD, &["Forest", "Test Lace", "Island", "Mountain"], host);
        assert_eq!(
            s.count(|e| matches!(e, Event::Revealed{cards,..} if cards.len()==3)),
            1
        );
        if host {
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            assert_eq!(s.options().len(), 1);
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
            let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.respond(Response::Pick(if enter { vec![0] } else { vec![] }));
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(names(&s, Zone::Library, P0).last().unwrap(), "Forest");
        assert_eq!(s.st.zones.list(Zone::Library, P0).len(), 3);
        assert_eq!(s.find(P0, Zone::Hand, "Test Lace").is_none(), enter);
        if enter {
            let lace = s.find(P0, Zone::Battlefield, "Test Lace").unwrap();
            let dog = s.find(P1, Zone::Battlefield, "Test Veiled Hound").unwrap();
            assert_eq!(s.st.object(lace).attached_to, Some(dog));
        }
    }
}

#[test]
fn choose_any_subset_of_eligible_matches_and_randomize_the_entire_remainder() {
    let spell = THREAD
        .replace("Aura |", "Permanent.nonLand | Amount$ 3 |")
        .replace("OptionalNoDestination$ Hand | ", "")
        .replace(
            "an Aura. You may put it onto the battlefield. If you don't, put it into your hand.",
            "three nonland permanent cards. Put any number of them onto the battlefield.",
        );
    let mut s = thread(
        &spell,
        &[
            "Swamp",
            "Test Still Stone",
            "Test Lace",
            "Forest",
            "Test Elf",
        ],
        false,
    );
    // The Elf has not entered yet, so it cannot be the Aura's host.
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{cards,..} if cards.len()==4)),
        1
    );
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(P0, Zone::Battlefield, "Test Elf").is_some());
    let lib = names(&s, Zone::Library, P0);
    assert_eq!(lib.last().unwrap(), "Swamp");
    assert_eq!(lib.len(), 4);
    assert!(
        lib.contains(&"Test Still Stone".to_string()) && lib.contains(&"Test Lace".to_string())
    );
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn shuffle_after_a_decline_or_failed_search_without_a_bottom_order_prompt() {
    let spell = THREAD
        .replace("OptionalNoDestination$ Hand | ", "")
        .replace("RevealRandomOrder$ True", "Shuffle$ True")
        .replace("If you don't, put it into your hand. Put the rest on the bottom of your library in random order.", "Then shuffle.");
    for hit in [true, false] {
        let mut s = thread(
            &spell,
            &[
                "Forest",
                if hit { "Test Lace" } else { "Swamp" },
                "Island",
                "Mountain",
            ],
            true,
        );
        if hit {
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 1);
        assert_eq!(s.st.zones.list(Zone::Library, P0).len(), 4);
    }
}

#[test]
fn unsupported_fallbacks_and_multi_card_hand_instructions_fail_closed() {
    for card in [
        THREAD.replace(
            "OptionalNoDestination$ Hand",
            "OptionalNoDestination$ Exile",
        ),
        THREAD.replace("OptionalFoundMove$ True", "OptionalFoundMove$ False"),
        THREAD.replace("OptionalFoundMove$ True | ", ""),
        THREAD.replace("Valid$ Aura", "Valid$ Aura | Amount$ 2"),
        THREAD.replace("FoundDestination$ Battlefield", "FoundDestination$ Hand"),
        THREAD.replace("RevealRandomOrder$ True", "RevealRandomOrder$ False"),
    ] {
        assert!(!harness::forge_test_blockers(&card).is_empty(), "{card}");
    }
}
