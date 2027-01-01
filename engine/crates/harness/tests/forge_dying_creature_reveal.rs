//! D-1399. Reveal using the equipped creature's last types.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GEAR: &str = "Name:Test Relic Key\nManaCost:1\nTypes:Artifact Equipment\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.AttachedBy | Execute$ Find | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Find:DB$ DigUntil | Valid$ Creature.sharesCreatureTypeWith TriggeredCardLKICopy | FoundDestination$ Hand | RevealedDestination$ Library | RevealedLibraryPosition$ -1 | RevealRandomOrder$ True\n\
K:Equip:1\nOracle:Whenever equipped creature dies, you may reveal cards until you reveal a creature card that shares a creature type with it. Put that card into your hand and the rest on the bottom of your library in a random order.";
const FOX: &str = "Name:Test Key Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:Text.";
const DRAGON: &str = "Name:Test Key Drake\nManaCost:2\nTypes:Creature Dragon\nPT:3/2\nOracle:Text.";
const CAT: &str = "Name:Test Key Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/1\nOracle:Text.";
const DEN: &str = "Name:Test Key Den\nManaCost:2\nTypes:Kindred Artifact Fox\nOracle:Text.";
const VOID: &str = "Name:Test Key Void\nManaCost:2\nTypes:Creature\nPT:1/1\nOracle:Text.";
const MANY: &str = "Name:Test Key Shifter\nManaCost:2\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const TYPE: &str = "Name:Test Key Banner\nManaCost:2\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddType$ Dragon | Description$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Key Winter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
const SWEEP: &str = "Name:Test Key Sweep\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature,Artifact | SpellDescription$ Text.\nOracle:Destroy all creatures and artifacts.";

fn setup(host: &str, deck: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[GEAR, FOX, DRAGON, CAT, DEN, VOID, MANY, TYPE, KILL, SWEEP],
            &[],
        ),
        1399,
    );
    sc.library(B, "Forest", 6);
    sc.cards(A, Library, deck);
    sc.cards(
        A,
        Hand,
        &["Test Key Winter", "Test Key Winter", "Test Key Sweep"],
    );
    let id = sc.card(A, Battlefield, host);
    let key = sc.card(A, Battlefield, "Test Relic Key");
    sc.attach(key, id);
    sc
}
fn reveal(s: &mut Script, accept: bool) -> Vec<String> {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    let names: std::collections::BTreeMap<_, _> =
        s.st.zones
            .list(Library, A)
            .iter()
            .map(|&id| (id, s.name(id)))
            .collect();
    s.pick("find", |_, o| {
        *o == if accept {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
    s.events
        .iter()
        .find_map(|e| match e {
            Event::Revealed { player: A, cards } => {
                Some(cards.iter().map(|id| names[id].clone()).collect())
            }
            _ => None,
        })
        .unwrap_or_default()
}

#[test]
fn the_last_types_include_a_temporary_type_even_after_the_grant_is_lost() {
    let mut sc = setup(
        "Test Key Fox",
        &[
            "Test Key Fox",
            "Test Key Drake",
            "Test Key Cat",
            "Test Key Den",
        ],
    );
    sc.card(A, Battlefield, "Test Key Banner");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, "Test Relic Key").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("shares a creature type with it") && text.contains("random order"),
        "{text}"
    );
    s.cast("Test Key Winter")
        .target("Test Key Fox")
        .pay()
        .pass_all();
    s.cast("Test Key Winter")
        .target("Test Key Banner")
        .pay()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        assert_eq!(
            reveal(g, true),
            ["Test Key Den", "Test Key Cat", "Test Key Drake"]
        );
        assert!(g.find(A, Hand, "Test Key Drake").is_some());
        let lib = g.st.zones.list(Library, A);
        assert_eq!(lib.len(), 3);
        assert_eq!(g.name(*lib.last().unwrap()), "Test Key Fox");
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn changelings_need_at_least_one_creature_type_to_share() {
    for (host, top, found) in [
        ("Test Key Fox", "Test Key Shifter", true),
        ("Test Key Shifter", "Test Key Cat", true),
        ("Test Key Shifter", "Test Key Void", false),
        ("Test Key Void", "Test Key Shifter", false),
    ] {
        let mut s = Script::new(setup(host, &["Island", top]).build());
        s.cast("Test Key Winter").target(host).pay().pass_all();
        let seen = reveal(&mut s, true);
        assert_eq!(seen.len(), if found { 1 } else { 2 });
        assert_eq!(s.find(A, Hand, top).is_some(), found);
    }
}

#[test]
fn simultaneous_departure_still_offers_the_choice_and_declining_reveals_nothing() {
    for accept in [true, false] {
        let mut s = Script::new(setup("Test Key Fox", &["Island", "Test Key Fox"]).build());
        s.cast("Test Key Sweep").pay().pass_all();
        if s.decision().prim == engine_core::Primitive::Order {
            s.respond(engine_core::Response::Order(vec![0, 1]));
        }
        assert!(s.find(A, Graveyard, "Test Relic Key").is_some());
        assert_eq!(reveal(&mut s, accept).is_empty(), !accept);
        assert_eq!(s.find(A, Hand, "Test Key Fox").is_some(), accept);
    }
}

#[test]
fn other_events_and_references_require_their_own_checks() {
    assert!(forge_test_blockers(GEAR).is_empty());
    for bad in [
        GEAR.replace("TriggeredCardLKICopy", "TriggeredPlayer"),
        GEAR.replace("Destination$ Graveyard", "Destination$ Hand"),
        GEAR.replace("RevealRandomOrder$ True", "RevealRandomOrder$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
