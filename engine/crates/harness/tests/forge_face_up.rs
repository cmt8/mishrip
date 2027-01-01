//! D-2208. See docs/rules-notes/d2208-face-up.md.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GRANT:&str="Name:Test Copper Banner
ManaCost:2
Types:Artifact
A:AB$ AnimateAll | Cost$ Sac<1/CARDNAME> | ValidCards$ Creature.YouCtrl+!token+faceUp | Triggers$ Bloom
SVar:Bloom:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Plant | TriggerDescription$ Text.
SVar:Plant:DB$ Manifest
Oracle:Text.";
const CAT: &str = "Name:Test Copper Lynx\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nOracle:";
const FOG: &str = "Name:Test Copper Mist\nManaCost:0\nTypes:Instant\nA:SP$ Manifest\nOracle:Text.";
const SQUALL: &str = "Name:Test Copper Gale\nManaCost:0\nTypes:Sorcery\nA:SP$ DestroyAll | ValidCards$ Creature\nOracle:Text.";
const MINT: &str = "Name:Test Copper Mint\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ c_2_2_a_test_bird\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "c_2_2_a_test_bird",
    "Name:Test Copper Bird\nManaCost:no cost\nTypes:Artifact Creature Bird\nPT:2/2\nOracle:Text.",
);
#[test]
fn cr_611_2c_only_eligible_creatures_as_the_grant_resolves() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GRANT, CAT, FOG, SQUALL, MINT], &[TOKEN]),
        2208,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.card(p, Battlefield, "Test Copper Lynx");
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[
            "Test Copper Mist",
            "Test Copper Lynx",
            "Test Copper Gale",
            "Test Copper Mint",
        ],
    );
    let banner = sc.card(A, Battlefield, "Test Copper Banner");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(banner)).join(" ");
    assert!(
        words.contains("face-up") && words.to_lowercase().contains("nontoken"),
        "{words}"
    );
    s.cast("Test Copper Mist")
        .pay()
        .pass_all()
        .cast("Test Copper Mint")
        .pay()
        .pass_all()
        .activate("Test Copper Banner")
        .pay()
        .pass_all()
        .cast("Test Copper Lynx")
        .pay()
        .pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        assert_eq!(g.st.zones.battlefield.len(), 5);
        g.cast("Test Copper Gale")
            .pay()
            .pass_all()
            .keep_graveyard_order();
        assert!(g.st.zones.battlefield.is_empty());
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.zones.battlefield.len(), 1);
        assert!(g.st.object(g.st.zones.battlefield[0]).face_down.is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn cannot_require_both_face_statuses() {
    for bad in ["faceUp+faceDown", "faceDown+faceUp", "faceUp+faceUp"] {
        assert!(!forge_test_blockers(&GRANT.replace("faceUp", bad)).is_empty());
    }
}
