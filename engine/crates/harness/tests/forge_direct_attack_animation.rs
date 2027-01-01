//! D-2116. See docs/rules-notes/d2116-direct-attack-animation.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BANNER: &str = "Name:Test Otter Banner\nManaCost:2\nTypes:Enchantment\n\
 S:Mode$ CantBlockBy | ValidAttacker$ Creature.Otter | ValidBlocker$ Creature.Bear | Description$ Text.\n\
 T:Mode$ AttackersDeclaredOneTarget | AttackedTarget$ Player | ValidAttackers$ Creature.Otter+YouCtrl | TriggerZones$ Battlefield | Execute$ Shift | TriggerDescription$ Text.\n\
 SVar:Shift:DB$ Animate | ValidTgts$ Creature | TargetsWithDefinedController$ TriggeredAttackedTarget | Types$ Bear | RemoveCreatureTypes$ True | Duration$ Permanent\n\
 S:Mode$ Continuous | Affected$ Creature.Otter+attacking+YouCtrl | AddPower$ X | Description$ Text.\n\
 SVar:X:Count$Valid Bear.OppCtrl\nOracle:Text.";
const OTTER: &str = "Name:Test Dawn Otter\nManaCost:R\nTypes:Creature Otter\nPT:2/2\nOracle:";
const FOX: &str = "Name:Test Glass Fox\nManaCost:3\nTypes:Artifact Creature Fox Wizard\nPT:2/3\nK:Vigilance\nOracle:Vigilance";
const WALKER: &str = "Name:Test River Walker\nManaCost:3\nTypes:Legendary Planeswalker Nissa\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2\nOracle:Text.";
const TAKE: &str = "Name:Test Capture\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BANNER, OTTER, FOX, WALKER, TAKE], &[]),
        2116,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Test Otter Banner");
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc
}
#[test]
fn each_directly_attacked_player_supplies_one_target_and_the_bonus_updates() {
    let mut sc = scene();
    let attackers = sc.cards(A, Battlefield, &["Test Dawn Otter"; 3]);
    let b = sc.card(B, Battlefield, "Test Glass Fox");
    let c = sc.card(C, Battlefield, "Test Glass Fox");
    let mut s = Script::new(sc.build());
    let text =
        rules_text(s.st.card_def(s.find(A, Battlefield, "Test Otter Banner").unwrap())).join(" ");
    assert!(
        text.contains("target creature that player controls"),
        "{text}"
    );
    s.pass_all();
    for (&attacker, defender) in attackers.iter().zip([B, B, C]) {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let target = |id| OptionDesc::Target {
            target: Target::Object(id),
        };
        let pair = if g.options() == [target(b)] {
            [b, c]
        } else {
            [c, b]
        };
        for id in pair {
            assert_eq!(g.options(), [target(id)]);
            g.target_object(id);
        }
        assert_eq!(g.st.stack.len(), 2);
        for power in [3, 4] {
            g.pass_all();
            for &id in &attackers {
                assert_eq!(chars(&g.st, id).power, Some(power));
            }
        }
        for id in [b, c] {
            let card = chars(&g.st, id);
            assert!(
                card.has_subtype("Bear") && !card.has_subtype("Fox") && !card.has_subtype("Wizard")
            );
            assert!(
                card.is(card_model::CardType::Artifact) && card.has(card_model::Keyword::Vigilance)
            );
        }
        g.pass_all();
        assert_ne!(g.kind(), ChoiceKind::DeclareBlockers);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn control_is_rechecked_and_a_walker_attack_does_not_trigger() {
    for direct in [true, false] {
        let mut sc = scene();
        let attacker = sc.card(A, Battlefield, "Test Dawn Otter");
        let walker = sc.card(B, Battlefield, "Test River Walker");
        sc.counters(walker, CounterKind::LOYALTY, 4);
        let fox = sc.card(B, Battlefield, "Test Glass Fox");
        sc.card(A, Hand, "Test Capture");
        let mut s = Script::new(sc.build());
        s.pass_all();
        let option = if direct {
            OptionDesc::Attack {
                attacker,
                defender: B,
            }
        } else {
            OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker: walker,
            }
        };
        s.pick("declare", |_, o| *o == option);
        if direct {
            s.target_object(fox)
                .cast("Test Capture")
                .target_object(fox)
                .pay()
                .pass_all()
                .pass_all();
            assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
        }
        assert!(s.st.stack.is_empty());
        assert!(chars(&s.st, fox).has_subtype("Fox"));
        assert_eq!(chars(&s.st, attacker).power, Some(2));
    }
}
#[test]
fn no_unbound_or_multiple_controller_targets() {
    for bad in [
        BANNER.replace("TriggeredAttackedTarget", "TriggeredAttackingPlayer"),
        BANNER.replace("ValidTgts$ Creature", "ValidTgts$ Player"),
        BANNER.replace("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
