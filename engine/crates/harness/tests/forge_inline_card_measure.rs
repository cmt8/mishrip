//! D-1566. See docs/rules-notes/d1566-inline-card-measure.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, PlayerId, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SOURCE: &str = "Name:Test Clay Circle\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ Count | SVarCompare$ GE2 | Execute$ Recover | TriggerDescription$ Text.\n\
SVar:Recover:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouOwn | RememberChanged$ True | SubAbility$ Drain\n\
SVar:Drain:DB$ LoseLife | Defined$ Player.Opponent | ConditionCheckSVar$ Count | ConditionSVarCompare$ GE3 | LifeAmount$ Remembered$CardPower | SubAbility$ Done\n\
SVar:Done:DB$ Cleanup | ClearRemembered$ True\nSVar:Count:Count$Valid Artifact.YouCtrl\nOracle:Text.";
const FOX: &str = "Name:Test Clay Fox\nManaCost:2\nTypes:Creature Fox\nPT:4/3\nOracle:";
const GEM: &str = "Name:Test Clay Gem\nManaCost:1\nTypes:Artifact\nOracle:";
const BREAK: &str = "Name:Test Clay Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Destroy target artifact.";
const BAN: &str = "Name:Test Clay Seal\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Exile target creature card from a graveyard.";
fn scene(count: u8, source: &str, creature: &str) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[source, creature, GEM, BREAK, BAN], &[]),
        1566,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Clay Circle");
    for _ in 0..count {
        sc.card(A, Battlefield, "Test Clay Gem");
    }
    let fox = sc.card(A, Graveyard, "Test Clay Fox");
    sc.cards(A, Hand, &["Test Clay Crack", "Test Clay Seal"]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    (s, fox)
}

#[test]
fn the_graveyard_value_survives_a_move_to_hand_with_no_public_hand_identity() {
    for (stat, expected) in [("Power", 4), ("Toughness", 3), ("ManaCost", 2)] {
        let (mut s, fox) = scene(3, &SOURCE.replace("CardPower", &format!("Card{stat}")), FOX);
        let words = rules_text(s.st.card_def(s.find(A, Battlefield, "Test Clay Circle").unwrap()))
            .join(" ");
        assert!(words.contains("that card's"), "{words}");
        s.target_object(fox);
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut g] {
            game.pass_all();
            assert_ne!(game.find(A, Hand, "Test Clay Fox").unwrap(), fox);
            for p in [B, C] {
                assert_eq!(game.st.player(p).life, 40 - expected);
                assert!(
                    !serde_json::to_string(&player_view(&game.st, p))
                        .unwrap()
                        .contains("Test Clay Fox")
                );
            }
        }
        assert_eq!(s.st.state_hash(), g.st.state_hash());
    }
}

#[test]
fn the_two_thresholds_have_independent_checks() {
    let (s, _) = scene(1, SOURCE, FOX);
    assert!(s.st.stack.is_empty());
    for initial in [2, 3, 4] {
        let (mut s, fox) = scene(initial, SOURCE, FOX);
        s.target_object(fox)
            .cast("Test Clay Crack")
            .target("Test Clay Gem")
            .pass_all()
            .pass_all();
        assert_eq!(s.find(A, Hand, "Test Clay Fox").is_some(), initial >= 3);
        assert_eq!(s.st.player(B).life, if initial >= 4 { 36 } else { 40 });
    }
}
#[test]
fn a_missing_target_and_negative_power_do_not_change_life() {
    let (mut s, fox) = scene(3, SOURCE, FOX);
    s.target_object(fox)
        .cast("Test Clay Seal")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert!(s.find(A, Exile, "Test Clay Fox").is_some());
    let (mut s, fox) = scene(3, SOURCE, &FOX.replace("PT:4/3", "PT:-1/3"));
    s.target_object(fox).pass_all();
    assert!(s.find(A, Hand, "Test Clay Fox").is_some());
    assert_eq!(s.st.player(C).life, 40);
}
#[test]
fn reject_unbound_memory_or_a_different_expression() {
    for bad in [
        SOURCE.replace(" | RememberChanged$ True", ""),
        SOURCE.replace("CardPower", "CardPower/Times.2"),
        SOURCE.replace("CardPower", "CardCounters.ALL"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
