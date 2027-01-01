//! D-2215. See docs/rules-notes/d2215-damage-or-destroy.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const RAM: &str = "Name:Test Copper Ram
ManaCost:2
Types:Creature Ox
PT:3/3
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Impact
SVar:Impact:DB$ Destroy | ValidTgts$ Permanent | UnlessCost$ DamageYou<P>
SVar:P:Count$CardPower
Oracle:Destroy target permanent unless its controller has this creature deal damage to them.";
const SHIELD: &str = "Name:Test Copper Shield\nManaCost:1\nTypes:Artifact\nR:Event$ DamageDone | ValidTarget$ You | Prevent$ True | ActiveZones$ Battlefield | Description$ Text.\nOracle:Text.";
const BOOST: &str = "Name:Test Copper Rush\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +2 | NumDef$ +0\nOracle:Text.";
const KILL: &str = "Name:Test Copper Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";
#[test]
fn cr_118_12a_target_controller_can_accept_damage_even_if_prevented() {
    for action in ["decline", "accept", "prevent", "power", "lki", "illegal"] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[RAM, SHIELD, BOOST, KILL], &[]),
            2215,
        );
        for p in [A, B, C] {
            sc.library(p, "Forest", 10);
        }
        sc.turn(A, Step::BeginningOfCombat);
        let ram = sc.card(A, Battlefield, "Test Copper Ram");
        let land = sc.card(C, Battlefield, "Island");
        sc.cards(A, Hand, &["Test Copper Rush", "Test Copper Crack"]);
        if action == "prevent" {
            sc.card(C, Battlefield, "Test Copper Shield");
        }
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(ram)).join(" ");
        assert!(
            words.contains("destroy target permanent unless its controller"),
            "{words}"
        );
        s.pass_all()
            .pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: ram,
                    defender: B,
                }
            })
            .target_object(land);
        if matches!(action, "power" | "lki") {
            s.cast("Test Copper Rush")
                .target_object(ram)
                .pay()
                .pass_all();
        }
        if matches!(action, "lki" | "illegal") {
            s.cast("Test Copper Crack")
                .target_object(if action == "illegal" { land } else { ram })
                .pay()
                .pass_all();
        }
        s.pass_all();
        if action == "illegal" {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            continue;
        }
        assert_eq!(s.who(), C);
        assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let index = u8::from(action == "decline");
            g.pick(
                "decide",
                |_, o| matches!(o,OptionDesc::Instruction{index:n,..} if *n==index),
            );
            let n = match action {
                "decline" | "prevent" => 0,
                "power" | "lki" => 5,
                _ => 3,
            };
            assert_eq!(g.st.player(C).life, 40 - n);
            assert_eq!(g.st.player(B).life, 40);
            assert_eq!(
                g.find(C, Battlefield, "Island").is_none(),
                action == "decline"
            );
            assert_eq!(
                g.count(|e| matches!(e,Event::DamageDealt{source,combat:false,..}if *source==ram)),
                usize::from(n != 0)
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
    for bad in [
        RAM.replace("CardPower", "CardToughness"),
        RAM.replace("DamageYou<P>", "DamageYou<P> | UnlessPayer$ You"),
        RAM.replace("Attacks", "Blocks"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
