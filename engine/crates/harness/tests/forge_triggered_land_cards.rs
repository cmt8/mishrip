//! D-595. See docs/rules-notes/d595-triggered-land-cards.md.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Reef Glider";
const REEF: &str = "Name:Test Reef Glider\nManaCost:2\nTypes:Artifact Vehicle\nPT:3/4\n\
 T:Mode$ ChangesZoneAll | ValidCards$ Land.YouOwn | Origin$ Library | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ Put | TriggerDescription$ Land cards.\n\
 SVar:Put:DB$ ChangeZoneAll | ChangeType$ Card.TriggeredCards | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True\n\
 K:Crew:1\nOracle:Whenever one or more land cards are put into your graveyard from your library, put them onto the battlefield tapped.\\nCrew 1";
const CURRENT: &str = "Name:Test Current\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 3 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Dry Tide\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const TIDE: &str = "Name:Test Reef Tide\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ ChangesZoneAll | ValidCards$ Land.YouCtrl | Origin$ Any | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Whenever one or more lands you control enter, you gain 1 life.";
const ASH: &str = "Name:Test Reef Ash\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\n\
 SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[REEF, CURRENT, EXILE, TIDE, ASH], &[]),
        595,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Graveyard, "Swamp");
    sc.cards(A, Hand, &["Test Current", "Test Current", "Test Dry Tide"]);
    sc.cards(
        A,
        Library,
        &[
            "Mountain",
            "Test Current",
            "Test Current",
            "Island",
            NAME,
            "Forest",
        ],
    );
    sc.library(B, "Plains", 6);
    sc
}
#[test]
fn one_batch_of_the_watched_lands_enters_tapped() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Reef Tide");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("one or more land cards")
            && text.contains("your graveyard from your library")
            && text.contains("put those cards onto the battlefield tapped"),
        "{text}"
    );
    s.cast("Test Current")
        .target_player(A)
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].remembered.len(), 2);
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        for land in ["Island", "Forest"] {
            assert!(g.st.object(g.find(A, Battlefield, land).unwrap()).tapped);
        }
        assert!(g.find(A, Graveyard, "Swamp").is_some());
        assert!(g.find(A, Graveyard, NAME).is_some());
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 41);
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn independent_groups_and_one_card_missing_on_resolution() {
    let mut s = Script::new(scene().build());
    for _ in 0..2 {
        s.cast("Test Current")
            .target_player(A)
            .pass_all()
            .keep_graveyard_order();
    }
    assert_eq!(s.st.stack.len(), 2);
    let id = s.find(A, Graveyard, "Forest").unwrap();
    s.cast("Test Dry Tide")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Battlefield, "Mountain").is_some());
    assert!(s.find(A, Graveyard, "Island").is_some());
    s.pass_all();
    assert!(s.find(A, Battlefield, "Island").is_some());
    assert!(s.find(A, Exile, "Forest").is_some());
    assert!(s.find(A, Graveyard, "Swamp").is_some());
}
#[test]
fn no_trigger_for_someone_elses_cards_or_exile_instead() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Reef Ash");
    let mut s = Script::new(sc.build());
    for p in [A, B] {
        s.cast("Test Current")
            .target_player(p)
            .pass_all()
            .keep_graveyard_order();
        assert!(s.st.stack.is_empty());
    }
    assert!(s.find(A, Exile, "Forest").is_some());
    assert!(s.find(B, Graveyard, "Plains").is_some());
}
#[test]
fn refuse_hidden_or_unbound_groups() {
    for bad in [
        REEF.replace("Origin$ Library", "Origin$ Hand"),
        REEF.replace("Destination$ Graveyard", "Destination$ Hand"),
        REEF.replace("Land.YouOwn", "Card.OppOwn"),
        REEF.replace("TriggeredCards", "TriggeredCard"),
        REEF.replace("Tapped$ True", "Tapped$ True | SubAbility$ Put"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
