//! D-1104. Identity and current control of Auras at two different checks.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, layers::chars, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CROWN: &str = "Name:Test Twin Crown\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature.EnchantedBy Aura.Other:creature with another Aura attached to it\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddPower$ 2 | AddToughness$ 1 | Description$ Text.\nOracle:Text.";
const THREAD: &str = "Name:Test Supporting Thread\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const CHAIN: &str =
    "Name:Test Supporting Chain\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:2\nOracle:Text.";
const CUT: &str = "Name:Test Cut Thread\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Borrow Thread\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Twin Fox\nManaCost:R\nTypes:Creature Fox\nPT:2/2\nOracle:";
const RULE: &str = "Name:Test Peace Keeper\nManaCost:3\nTypes:Creature Human\nPT:2/3\n\
S:Mode$ CantAttack | ValidCard$ Creature.EnchantedBy Aura.YouCtrl | Target$ You,Planeswalker.YouCtrl | Description$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Twin Guard\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CROWN, THREAD, CHAIN, CUT, TAKE, FOX, RULE, WALKER], &[]),
        1104,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, step);
    sc
}

#[test]
fn another_aura_is_required_at_announcement_resolution_and_after_entry() {
    for early in [false, true] {
        let mut sc = scene(Step::PrecombatMain);
        let host = sc.card(B, Battlefield, "Test Twin Fox");
        let other = sc.card(A, Battlefield, "Test Twin Fox");
        let chain = sc.card(A, Battlefield, "Test Supporting Chain");
        let aura = sc.card(C, Battlefield, "Test Supporting Thread");
        sc.attach(aura, host);
        sc.attach(chain, other);
        let spell = sc.card(A, Hand, "Test Twin Crown");
        sc.card(A, Hand, "Test Cut Thread");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("Enchant creature with another Aura attached to it"),
            "{text}"
        );
        s.cast("Test Twin Crown");
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(host)
            }]
        );
        s.target_object(host);
        if !early {
            s.pass_all();
            assert_eq!(chars(&s.st, host).power, Some(4));
            let crown = s.find(A, Battlefield, "Test Twin Crown").unwrap();
            assert_eq!(s.st.object(crown).attached_to, Some(host));
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.cast("Test Cut Thread").target_object(aura).pass_all();
        if early {
            s.pass_all();
        }
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(early)
        );
        assert!(s.find(A, Graveyard, "Test Twin Crown").is_some());
        assert_eq!(chars(&s.st, host).power, Some(2));
    }
}

#[test]
fn two_copies_can_satisfy_each_other_but_a_lone_one_cannot() {
    let mut sc = scene(Step::PrecombatMain);
    let host = sc.card(B, Battlefield, "Test Twin Fox");
    let a = sc.card(A, Battlefield, "Test Twin Crown");
    let c = sc.card(C, Battlefield, "Test Twin Crown");
    sc.attach(a, host);
    sc.attach(c, host);
    sc.cards(A, Hand, &["Test Twin Crown", "Test Cut Thread"]);
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, host).power, Some(6));
    s.cast("Test Cut Thread").target_object(a).pass_all();
    assert_eq!(chars(&s.st, host).power, Some(2));
    assert!(s.find(C, Graveyard, "Test Twin Crown").is_some());
    assert!(!s.can_cast("Test Twin Crown"));
}

#[test]
fn an_attack_restriction_uses_the_auras_current_controller_independently_of_its_owner() {
    for (p, take) in [(B, false), (B, true), (C, false)] {
        let mut sc = scene(Step::BeginningOfCombat);
        let attacker = sc.card(A, Battlefield, "Test Twin Fox");
        let aura = sc.card(p, Battlefield, "Test Supporting Thread");
        sc.attach(aura, attacker);
        let keeper = sc.card(B, Battlefield, "Test Peace Keeper");
        let walker = sc.card(B, Battlefield, "Test Twin Guard");
        sc.counters(walker, CounterKind::LOYALTY, 4);
        sc.card(A, Hand, "Test Borrow Thread");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(keeper)).join(" ");
        assert!(
            text.contains("an Aura you control")
                && text.contains("can't attack you or planeswalkers you control"),
            "{text}"
        );
        if take {
            s.cast("Test Borrow Thread").target_object(aura).pass_all();
        }
        s.pass_all();
        let allowed = p != B || take;
        assert_eq!(
            s.options().contains(&OptionDesc::Attack {
                attacker,
                defender: B
            }),
            allowed
        );
        assert_eq!(
            s.options().contains(&OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker: walker
            }),
            allowed
        );
        assert!(s.options().contains(&OptionDesc::Attack {
            attacker,
            defender: C
        }));
    }
}

#[test]
fn unknown_qualifiers_are_not_dropped() {
    for bad in [
        CROWN.replace("Aura.Other", "Aura.Other+Blue"),
        CROWN.replace("Aura.Other", "Equipment.Other"),
        RULE.replace("Aura.YouCtrl", "Aura.YouCtrl+Blue"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
