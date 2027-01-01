//! D-1827. As though haste applied only to a legal declaration.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const ELF: &str = "Name:Test River Elf\nManaCost:0\nTypes:Creature Elf\nPT:1/2\n\
 A:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\n\
 A:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const AURA: &str = "Name:Test Swift Stream\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 A:AB$ Untap | Cost$ 0 | PlayerTurn$ True | ActivationLimit$ 1 | Defined$ Enchanted | SpellDescription$ Text.\n\
 S:Mode$ CanAttackIfHaste | ValidCard$ Creature.EnchantedBy | Description$ Text.\nOracle:Text.";
const WAR: &str = "Name:Test Wild Hunt\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ CanAttackIfHaste | ValidTarget$ Opponent,Planeswalker.OppCtrl | Description$ Text.\nOracle:Text.";
const WALL: &str =
    "Name:Test Wall\nManaCost:0\nTypes:Creature Wall\nPT:2/3\nK:Defender\nOracle:Text.";
const WALKER: &str =
    "Name:Test Clouds\nManaCost:3\nTypes:Planeswalker Jace\nLoyalty:3\nOracle:Text.";
const BATTLE: &str = "Name:Test Dark Valley\nManaCost:1\nTypes:Battle Siege\nDefense:3\n\
 AlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\n\
 Name:Test Flock\nManaCost:no cost\nColors:red\nTypes:Creature Bird\nPT:2/3\nOracle:Text.";
const REMOVE: &str = "Name:Test Evening\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[ELF, AURA, WAR, WALL, WALKER, BATTLE, REMOVE], &[]),
        1827,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc
}
fn attacks(s: &mut Script) {
    s.pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
}
fn check_abilities(s: &Script, id: ObjectId) {
    assert!(!chars(&s.st, id).has(Keyword::Haste));
    assert!(!s.has(|_,o|matches!(o,OptionDesc::TapForMana{source,..}|OptionDesc::ActivateAbility{source,..} if *source==id)));
}
#[test]
fn aura_ignores_only_summoning_sickness_for_attacking() {
    for remove in [false, true] {
        let mut sc = scene();
        let elf = sc.card(A, Battlefield, "Test River Elf");
        sc.sick(elf);
        sc.tapped(elf);
        let other = sc.card(A, Battlefield, "Test River Elf");
        sc.sick(other);
        sc.card(A, Battlefield, "Test River Elf");
        let aura = sc.card(B, Battlefield, "Test Swift Stream");
        sc.attach(aura, other);
        sc.card(A, Hand, "Test Swift Stream");
        sc.card(A, Hand, "Test Evening");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(aura)).join(" ");
        assert!(
            text.contains("Enchanted creature can attack as though it had haste"),
            "{text}"
        );
        s.cast("Test Swift Stream").target_object(elf).pass_all();
        let yours = s.find(A, Battlefield, "Test Swift Stream").unwrap();
        s.activate("Test Swift Stream").pass_all();
        assert!(!s.st.object(elf).tapped);
        check_abilities(&s, elf);
        assert!(
            !s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==yours))
        );
        if remove {
            s.cast("Test Evening").target_object(yours).pass_all();
        }
        attacks(&mut s);
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==elf)),
            !remove
        );
        if !remove {
            s.respond(engine_core::Response::Pick(vec![]));
        }
        assert!(s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==other)));
    }
}
#[test]
fn restricted_permission_is_relative_to_its_controller_and_never_includes_battles() {
    for extra in [None, Some(A), Some(C)] {
        let mut sc = scene();
        let elf = sc.card(A, Battlefield, "Test River Elf");
        sc.sick(elf);
        let wall = sc.card(A, Battlefield, "Test Wall");
        sc.sick(wall);
        sc.card(B, Battlefield, "Test Wild Hunt");
        if let Some(p) = extra {
            if p == A {
                let aura = sc.card(A, Battlefield, "Test Swift Stream");
                sc.attach(aura, elf);
            } else {
                sc.card(p, Battlefield, "Test Wild Hunt");
            }
        }
        let battle = sc.card(A, Battlefield, "Test Dark Valley");
        sc.counters(battle, CounterKind::DEFENSE, 3);
        let walkers = [B, C].map(|p| {
            let id = sc.card(p, Battlefield, "Test Clouds");
            sc.counters(id, CounterKind::LOYALTY, 3);
            id
        });
        let mut s = Script::new(sc.build());
        s.pick("protect", |_, o| *o == OptionDesc::Player { player: C });
        check_abilities(&s, elf);
        attacks(&mut s);
        let mut alt = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut alt] {
            for (defender, planeswalker) in [B, C].into_iter().zip(walkers) {
                let ok = defender == C || extra.is_some();
                assert_eq!(
                    g.has(|_, o| *o
                        == OptionDesc::Attack {
                            attacker: elf,
                            defender
                        }),
                    ok
                );
                assert_eq!(
                    g.has(|_, o| *o
                        == OptionDesc::AttackPlaneswalker {
                            attacker: elf,
                            planeswalker
                        }),
                    ok
                );
            }
            assert_eq!(
                g.has(|_, o| *o
                    == OptionDesc::AttackBattle {
                        attacker: elf,
                        battle
                    }),
                extra == Some(A)
            );
            assert!(!g.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==wall)));
            g.pick("attack C", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: elf,
                    defender: C,
                }
            });
            assert!(g.st.object(elf).tapped);
        }
        assert_eq!(s.st.state_hash(), alt.st.state_hash());
    }
}
#[test]
fn unsupported_limits_cannot_widen_the_permission() {
    for bad in [
        AURA.replace("Creature.EnchantedBy", "Creature.EquippedBy"),
        AURA.replace(
            "Creature.EnchantedBy",
            "Creature.EnchantedBy | ValidTarget$ Opponent,Planeswalker.OppCtrl",
        ),
        WAR.replace("Opponent,Planeswalker.OppCtrl", "Opponent"),
        WAR.replace("Opponent,Planeswalker.OppCtrl", "Player,Planeswalker"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
