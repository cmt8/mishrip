//! D-1171. The neighboring player is relative to the ability's controller.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const PASS: &str = "Name:Test Grackle\nManaCost:1\nTypes:Artifact\n\
 A:AB$ Draw | Cost$ T | SubAbility$ Pass | SpellDescription$ Text.\n\
 SVar:Pass:DB$ GainControl | Defined$ Self | NewController$ NextPlayerToYourRight\nOracle:Text.";
const ROLL: &str = "Name:Test Grackle\nManaCost:1\nTypes:Artifact\n\
 A:AB$ RollDice | Cost$ 1 T | Defined$ You | Sides$ 4 | ResultSVar$ X | SubAbility$ Birds | SpellDescription$ Text.\n\
 SVar:Birds:DB$ Token | TokenAmount$ X | TokenScript$ test_gull | TokenOwner$ You | SubAbility$ Pass\n\
 SVar:Pass:DB$ GainControl | Defined$ Self | NewController$ NextPlayerToYourRight\nOracle:Text.";
const BIRD: &str =
    "Name:Test Sea Gull\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nOracle:Text.";
const STEAL: &str = "Name:Test Gull Thief\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Gull Wind\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Gull Crash\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 50 | SpellDescription$ Text.\nOracle:Text.";
fn start(pass: &str) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[pass, STEAL, BREAK, LOSE], &[("test_gull", BIRD)]),
        1171,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Battlefield, "Island");
    let id = sc.card(A, Battlefield, "Test Grackle");
    sc.cards(B, Hand, &["Test Gull Wind", "Test Gull Thief"]);
    sc.card(A, Hand, "Test Gull Crash");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains(if pass.contains("Right") {
            "player to your right gains control"
        } else {
            "player to your left gains control"
        }),
        "{text}"
    );
    s.activate("Test Grackle").pay();
    (s, id)
}
#[test]
fn a_roll_creates_tokens_for_the_activator_then_passes_the_tapped_source() {
    let (mut s, id) = start(ROLL);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut replay] {
        t.pass_all();
        let count = t
            .events
            .iter()
            .find_map(|e| match e {
                Event::DiceRolled {
                    player: A,
                    sides: 4,
                    natural,
                    ..
                } => Some(natural[0] as usize),
                _ => None,
            })
            .unwrap();
        let tokens: Vec<_> =
            t.st.zones
                .battlefield
                .iter()
                .filter(|id| t.st.object(**id).is_token)
                .collect();
        assert_eq!(tokens.len(), count);
        assert!(tokens.iter().all(|id| chars(&t.st, **id).controller == A));
        assert_eq!(chars(&t.st, id).controller, C);
        assert!(t.st.object(id).tapped);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn right_and_left_skip_a_player_eliminated_in_response() {
    for (direction, next, other) in [("Right", C, B), ("Left", B, C)] {
        for eliminate in [false, true] {
            let (mut s, id) = start(&PASS.replace("Right", direction));
            if eliminate {
                s.cast("Test Gull Crash").target_player(next).pass_all();
                assert!(s.st.player(next).has_lost);
            }
            s.pass_all();
            assert_eq!(
                chars(&s.st, id).controller,
                if eliminate { other } else { next }
            );
        }
    }
}
#[test]
fn stealing_or_removing_the_source_does_not_change_whose_ability_resolves() {
    for remove in [false, true] {
        let (mut s, id) = start(PASS);
        s.pass()
            .cast(if remove {
                "Test Gull Wind"
            } else {
                "Test Gull Thief"
            })
            .target_object(id)
            .pass_all();
        if !remove {
            assert_eq!(chars(&s.st, id).controller, B);
        }
        s.pass_all();
        assert!(s.find(A, Hand, "Forest").is_some());
        if remove {
            assert!(s.find(A, Graveyard, "Test Grackle").is_some());
        } else {
            assert_eq!(chars(&s.st, id).controller, C);
        }
    }
}
#[test]
fn other_controller_conditions_do_not_vanish() {
    for bad in [
        PASS.replace("ToYourRight", "ToYourFront"),
        PASS.replace("Defined$ Self", "Defined$ Targeted"),
        PASS.replace("Defined$ Self", "Defined$ Self | ValidTgts$ Player"),
        PASS.replace("Defined$ Self", "Defined$ Self | Untap$ True"),
        PASS.replace("Defined$ Self", "Defined$ Self | LoseControl$ EOT"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
