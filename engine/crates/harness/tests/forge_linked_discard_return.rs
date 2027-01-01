//! D-979. See docs/rules-notes/d979-linked-discard-return.md.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BOX: &str = "Test Sea Chest";
const KITE: &str = "Test Rock Kite";
const BOAT: &str = "Test Paper Boat";
const HOST: &str = "Name:Test Sea Chest\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ Discarded | TriggerZones$ Battlefield | ValidCard$ Card.YouCtrl | Execute$ Rescue | TriggerDescription$ Text.\n\
 SVar:Rescue:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | Defined$ TriggeredCard\n\
 A:AB$ ChangeZoneAll | Origin$ Exile | Destination$ Hand | ChangeType$ Card.ExiledWithSource | Cost$ T Sac<1/CARDNAME> | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str =
    "Name:Test Rock Kite\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nK:Cycling:0\nOracle:Text.";
const PAPER: &str = "Name:Test Paper Boat\nManaCost:0\nTypes:Artifact\nK:Cycling:0\nOracle:Text.";
const STEAL: &str = "Name:Test Sea Raider\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact\nOracle:Text.";
const WIND: &str = "Name:Test Sea Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Artifact | Origin$ Battlefield | Destination$ Hand\nOracle:Text.";
const ERASE: &str = "Name:Test Sand Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, BIRD, PAPER, STEAL, WIND, ERASE], &[]),
        979,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, BOX);
    sc.cards(A, Hand, &[KITE, BOAT]);
    sc
}
fn cycle(s: &mut Script, card: &str) {
    s.activate(card).pay().pass_all().pass_all();
    assert!(s.find(A, Exile, card).is_some());
}
#[test]
fn cr_113_7a_the_activation_survives_sacrificing_its_source_and_returns_only_its_group() {
    let mut sc = scene();
    let other = sc.card(A, Exile, "Forest");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, BOX).unwrap())).join(" ");
    assert!(
        text.contains("discard")
            && text.contains("all cards exiled with")
            && text.contains("owners' hands"),
        "{text}"
    );
    cycle(&mut s, KITE);
    cycle(&mut s, BOAT);
    s.activate(BOX).pay();
    assert!(s.find(A, Graveyard, BOX).is_some());
    assert_eq!(s.st.zones.exile.len(), 3);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.find(A, Hand, KITE).is_some());
        assert!(g.find(A, Hand, BOAT).is_some());
        assert_eq!(g.st.zones.exile, [other]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_400_3_discarded_cards_keep_their_owners_after_control_changes() {
    let mut sc = scene();
    sc.cards(B, Hand, &["Test Sea Raider", BOAT]);
    let mut s = Script::new(sc.build());
    cycle(&mut s, KITE);
    s.pass()
        .cast("Test Sea Raider")
        .target(BOX)
        .pass_all()
        .pass()
        .activate(BOAT)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(B, Exile, BOAT).is_some());
    s.pass().activate(BOX).pay().pass_all();
    assert!(s.find(A, Hand, KITE).is_some());
    assert!(s.find(B, Hand, BOAT).is_some());
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn cr_400_7_the_discard_must_still_be_in_the_graveyard_and_a_new_source_starts_empty() {
    for replace in [false, true] {
        let mut sc = scene();
        sc.card(
            A,
            Hand,
            if replace {
                "Test Sand Wind"
            } else {
                "Test Sea Wind"
            },
        );
        let mut s = Script::new(sc.build());
        s.activate(KITE).pay();
        if replace {
            s.cast("Test Sand Wind")
                .target(KITE)
                .pass_all()
                .pass_all()
                .pass_all();
        } else {
            s.cast("Test Sea Wind")
                .target(BOX)
                .pass_all()
                .pass_all()
                .pass_all();
            s.cast(BOX).pass_all();
        }
        let old = s.find(A, Exile, KITE).unwrap();
        cycle(&mut s, BOAT);
        s.activate(BOX).pay().pass_all();
        assert_eq!(s.st.zones.exile, [old]);
        assert!(s.find(A, Hand, BOAT).is_some());
    }
}
#[test]
fn resolving_return_before_discard_trigger_excludes_that_card() {
    let mut s = Script::new(scene().build());
    cycle(&mut s, KITE);
    s.activate(BOAT)
        .pay()
        .activate(BOX)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, KITE).is_some());
    assert!(s.find(A, Exile, BOAT).is_some());
}
#[test]
fn no_unmatched_links_or_changed_destination() {
    for bad in [
        HOST.replace("Discarded", "Discarded | OptionalDecider$ You"),
        HOST.replace("Card.YouCtrl", "Card.OppCtrl"),
        HOST.replace("Card.ExiledWithSource", "Card.IsRemembered"),
        HOST.replace(
            "Destination$ Hand",
            "Destination$ Hand | RememberChanged$ True",
        ),
        HOST.replace("Defined$ TriggeredCard", "Defined$ Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
