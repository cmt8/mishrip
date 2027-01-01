//! D-2171. See docs/rules-notes/d2171-attackers-enchanted-by-aura.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const WATCH: &str = "Name:Test Fine Cloth\nManaCost:1\nTypes:Artifact\n\
T:Mode$ AttackersDeclared | ValidAttackers$ Creature.EnchantedBy Aura.YouCtrl | Execute$ Study | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Study:DB$ Draw\nOracle:Text.";
const AURA: &str = "Name:Test Fine Veil\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
const FOX: &str = "Name:Test Fine Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const EQUIP: &str =
    "Name:Test Fine Hat\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Equip {1}";
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

#[test]
fn cr_303_4e_and_508_3c_the_auras_controller_matters_and_each_attacker_counts_once() {
    for (who, second, amount, passes) in [
        (B, false, 1, true),
        (A, true, 1, false),
        (B, true, 1, true),
        (B, false, 2, false),
        (B, true, 2, true),
    ] {
        let card = WATCH.replace(
            "Execute$ Study",
            &format!("ValidAttackersAmount$ GE{amount} | Execute$ Study"),
        );
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[&card, AURA, FOX, EQUIP], &[]),
            2171,
        );
        for p in [A, B, C] {
            sc.library(p, "Forest", 9);
        }
        sc.turn(A, Step::BeginningOfCombat);
        let watch = sc.card(B, Battlefield, "Test Fine Cloth");
        let attackers = sc.cards(A, Battlefield, &["Test Fine Fox"; 2]);
        for host in [attackers[0], attackers[0], attackers[1]] {
            let item = if host == attackers[1] && !second {
                sc.card(B, Battlefield, "Test Fine Hat")
            } else {
                sc.card(who, Battlefield, "Test Fine Veil")
            };
            sc.attach(item, host);
        }
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(watch)).join(" ");
        assert!(words.contains("Aura you control"), "{words}");
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: attackers[0],
                defender: B,
            }
        });
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: attackers[1],
                    defender: C,
                }
            });
            assert_eq!(
                g.st.stack.len(),
                usize::from(passes),
                "{who:?} {second} {amount}"
            );
            if passes {
                g.pass_all();
            }
            assert_eq!(g.st.zones.hands[B.index()].len(), usize::from(passes));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn do_not_drop_other_aura_requirements() {
    for bad in [
        WATCH.replace("Aura.YouCtrl", "Aura.YouCtrl+Other"),
        WATCH.replace("Aura.YouCtrl", "Equipment.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
