//! D-1878. CR 506.5, 509.1b, 611.3b, 701.50 (2026-11-06).
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const AURA: &str = "Name:Test Sky Mark\nManaCost:2\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
S:Mode$ CantBlockBy | ValidAttacker$ Creature.EnchantedBy+attacking | IsPresent$ Creature.attacking+!EnchantedBy | PresentCompare$ EQ0 | Description$ Text.\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddTrigger$ Hit | AddSVar$ Trick | Description$ Text.\n\
SVar:Hit:Mode$ DamageDone | ValidSource$ Card.Self | CombatDamage$ True | ValidTarget$ Player | TriggerZones$ Battlefield | Execute$ Trick | TriggerDescription$ Text.\n\
SVar:Trick:DB$ Connive\nOracle:Text.";
const GEAR: &str = "Name:Test Sky Hood\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:2\n\
S:Mode$ CantBlockBy | ValidAttacker$ Creature.EquippedBy+attacking | IsPresent$ Creature.attacking+!EquippedBy | PresentCompare$ EQ0 | Description$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Sky Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const GUST: &str = "Name:Test Sky Gust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature,Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[AURA, GEAR, FOX, GUST], &[]),
        1878,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}

#[test]
fn other_attackers_count_even_against_a_different_player_but_only_while_attacking() {
    for attachment in ["Test Sky Mark", "Test Sky Hood"] {
        let mut sc = scene();
        let host = sc.card(A, Battlefield, "Test Sky Fox");
        let other = sc.card(A, Battlefield, "Test Sky Fox");
        let blocker = sc.card(B, Battlefield, "Test Sky Fox");
        let mark = sc.card(B, Battlefield, attachment);
        sc.attach(mark, host);
        sc.card(A, Hand, "Test Sky Gust");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(mark)).join(" ");
        assert!(
            text.contains("can't be blocked while it's attacking alone"),
            "{text}"
        );
        s.pass_all();
        s.pick("attack B", |_, o| {
            *o == OptionDesc::Attack {
                attacker: host,
                defender: B,
            }
        });
        s.pick("attack C", |_, o| {
            *o == OptionDesc::Attack {
                attacker: other,
                defender: C,
            }
        });
        let saved = save_json(&s.st);
        for remove in [true, false] {
            let mut g = Script::new(load_json(&saved).unwrap());
            if remove {
                g.cast("Test Sky Gust").target_object(other).pass_all();
            }
            g.pass_all();
            assert_eq!(g.has(|_,o|matches!(o,OptionDesc::Block{attacker,blocker:b,..} if *attacker==host&&*b==blocker)),!remove);
        }
    }
}

#[test]
fn the_host_controller_connives_and_removing_the_aura_before_blocks_ends_both_effects() {
    let mut sc = scene();
    let host = sc.card(A, Battlefield, "Test Sky Fox");
    sc.card(B, Battlefield, "Test Sky Fox");
    let mark = sc.card(B, Battlefield, "Test Sky Mark");
    sc.attach(mark, host);
    sc.card(A, Hand, "Test Sky Gust");
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: host,
            defender: B,
        }
    });
    let saved = save_json(&s.st);
    for remove in [true, false] {
        let mut g = Script::new(load_json(&saved).unwrap());
        if remove {
            g.cast("Test Sky Gust").target_object(mark).pass_all();
        }
        g.pass_all();
        assert_eq!(
            g.has(|_, o| matches!(o,OptionDesc::Block{attacker,..} if *attacker==host)),
            remove
        );
        if g.kind() == ChoiceKind::DeclareBlockers {
            g.respond(Response::Pick(vec![]));
        }
        for _ in 0..6 {
            if g.kind() != ChoiceKind::Priority || g.st.turn.step == Step::EndOfCombat {
                break;
            }
            g.pass_all();
        }
        assert_eq!(g.kind() == ChoiceKind::Discard, !remove);
        if !remove {
            assert_eq!(g.who(), A);
            g.pick(
                "discard",
                |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Sky Gust"),
            );
            assert_eq!(g.st.object(host).counters_of(CounterKind::PlusOne), 1);
        }
    }
}

#[test]
fn the_host_and_exclusion_must_agree() {
    for bad in [
        AURA.replace("!EnchantedBy", "!EquippedBy"),
        AURA.replace("EQ0", "EQ1"),
        AURA.replace(
            "Creature.attacking+!EnchantedBy",
            "Creature.attacking+YouCtrl",
        ),
        GEAR.replace("!EquippedBy", "EquippedBy"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
