//! D-1858. Read equipped attacker's power at blocker declaration.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TOOL: &str = "Name:Test Fern Cloak\nManaCost:2\nTypes:Artifact Equipment\nK:Equip:1\n\
S:Mode$ CantBlockBy | ValidAttacker$ Creature.EquippedBy+powerLE2 | Description$ Text.\nOracle:Equipped creature can't be blocked as long as its power is 2 or less.\\nEquip {1}";
const FOX: &str = "Name:Test Fern Fox\nManaCost:1 G\nTypes:Creature Fox\nPT:2/2\nOracle:";
const PUMP: &str = "Name:Test Spring Wind\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SpellDescription$ Text.\nOracle:Target creature gets +1/+0 until end of turn.";
const BREAK: &str = "Name:Test Torn Cloth\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Destroy target artifact.";

#[test]
fn cr_509_1b_only_the_current_host_within_the_bound_evades() {
    for (host_attacks, counter, spell) in [
        (true, false, None),
        (false, false, None),
        (true, true, None),
        (true, false, Some("Test Spring Wind")),
        (true, false, Some("Test Torn Cloth")),
    ] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[TOOL, FOX, PUMP, BREAK], &[]),
            1858,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.turn(A, Step::BeginningOfCombat);
        let host = sc.card(A, Battlefield, "Test Fern Fox");
        let other = sc.card(A, Battlefield, "Test Fern Fox");
        let blocker = sc.card(B, Battlefield, "Test Fern Fox");
        let cloak = sc.card(A, Battlefield, "Test Fern Cloak");
        sc.attach(cloak, host);
        if counter {
            sc.counters(host, CounterKind::PlusOne, 1);
        }
        if let Some(name) = spell {
            sc.card(A, Hand, name);
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(cloak)).join(" ");
        assert!(
            text.contains("Equipped creature can't be blocked as long as its power is 2 or less."),
            "{text}"
        );
        let attacker = if host_attacks { host } else { other };
        s.pass_all();
        if !host_attacks {
            s.respond(Response::Pick(vec![]));
        }
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        if host_attacks {
            s.respond(Response::Pick(vec![]));
        }
        if let Some(name) = spell {
            s.cast(name)
                .target_object(if name == "Test Torn Cloth" {
                    cloak
                } else {
                    host
                })
                .pay()
                .pass_all();
        }
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(g.has(|_,o|matches!(o,OptionDesc::Block{blocker:b,attacker:a,..} if *b==blocker && *a==attacker)),!host_attacks||counter||spell.is_some());
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn reject_wrong_relationships_and_unparsed_power_tests() {
    for bad in [
        TOOL.replace("EquippedBy", "EnchantedBy"),
        TOOL.replace("powerLE2", "powerLEX"),
        TOOL.replace("powerLE2", "powerLE2+unknown"),
        TOOL.replace("Artifact Equipment\nK:Equip:1", "Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
