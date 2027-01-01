//! D-1631. See docs/rules-notes/d1631-triggered-airbend.md.
use card_model::{AbilityId, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, objects::SpecialExile, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Name:Test Breeze Owl\nManaCost:3\nTypes:Creature Bird\nPT:1/3\n\
T:Mode$ BecomesTarget | ValidTarget$ Creature.Other+YouCtrl+inZoneBattlefield | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Lift | TriggerDescription$ Text.\n\
SVar:Lift:DB$ Airbend | Defined$ TriggeredTarget\nOracle:Whenever another creature you control becomes the target of a spell or ability, you may airbend it.";
const MOUSE: &str =
    "Name:Test Breeze Mouse\nManaCost:5\nTypes:Creature Mouse\nPT:1/3\nK:Flash\nOracle:Flash";
const SHOT: &str = "Name:Test Breeze Bolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WAND: &str = "Name:Test Breeze Wand\nManaCost:1\nTypes:Artifact\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(active: PlayerId) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, MOUSE, SHOT, WAND], &[]),
        1631,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
        sc.cards(
            p,
            Battlefield,
            &["Test Breeze Mouse", "Test Breeze Wand", "Forest", "Forest"],
        );
        sc.card(p, Hand, "Test Breeze Bolt");
    }
    let host = sc.card(A, Battlefield, "Test Breeze Owl");
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        text.contains("another creature you control becomes the target")
            && text.contains("you may airbend"),
        "{text}"
    );
    s
}
#[test]
fn an_optional_effect_rescues_the_original_target_without_targeting_again() {
    for active in [A, B] {
        for accept in [false, true] {
            let mut s = scene(active);
            let mouse = s.find(A, Battlefield, "Test Breeze Mouse").unwrap();
            if active == B {
                s.cast("Test Breeze Bolt");
            } else {
                s.activate("Test Breeze Wand");
            }
            s.target_object(mouse).pay();
            assert_eq!(s.st.stack.len(), 2);
            assert_eq!(s.st.stack.last().unwrap().subject, Some(mouse));
            s.pass_all();
            assert_eq!(s.who(), A);
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            let mark = s.events.len();
            for g in [&mut s, &mut replay] {
                let decision = if accept {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                };
                g.pick("airbend", |_, o| *o == decision).pass_all();
                if accept {
                    let exiled = g.find(A, Exile, "Test Breeze Mouse").unwrap();
                    assert_eq!(
                        g.st.object(exiled).special_exile,
                        Some(SpecialExile::Airbent)
                    );
                    if active == B {
                        assert!(!g.can_cast_with("Test Breeze Mouse"));
                        g.pass();
                    }
                    g.cast_with("Test Breeze Mouse").pay();
                    assert_eq!(g.st.stack[0].alt, Some(AbilityId::AIRBEND));
                    g.pass_all();
                    assert_ne!(g.find(A, Battlefield, "Test Breeze Mouse"), Some(mouse));
                } else {
                    assert_eq!(g.st.object(mouse).damage_marked, 1);
                }
            }
            assert_eq!(s.events[mark..], replay.events);
            assert_eq!(s.st.state_hash(), replay.st.state_hash());
            assert_eq!(player_view(&s.st, B), player_view(&replay.st, B));
        }
    }
}
#[test]
fn self_and_other_controllers_are_excluded() {
    for (p, name) in [(A, "Test Breeze Owl"), (B, "Test Breeze Mouse")] {
        let mut s = scene(B);
        let victim = s.find(p, Battlefield, name).unwrap();
        s.cast("Test Breeze Bolt").target_object(victim).pay();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.object(victim).damage_marked, 1);
    }
}
#[test]
fn reject_missing_ambiguous_and_player_subjects() {
    for bad in [
        HOST.replace("Defined$ TriggeredTarget", "Defined$ TriggeredSource"),
        HOST.replace(
            "Defined$ TriggeredTarget",
            "Defined$ TriggeredTarget | ValidTgts$ Creature",
        ),
        HOST.replace(
            "BecomesTarget | ValidTarget$ Creature.Other+YouCtrl+inZoneBattlefield",
            "DamageDone | ValidTarget$ Player",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
