//! D-1156. Resolve a power test after counter changes and replacements.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Orchard Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/3\nOracle:Text.";
const AURA: &str = "Name:Test Orchard Blessing\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Start | TriggerDescription$ Text.\n\
SVar:Start:DB$ PutCounter | Defined$ Enchanted | CounterType$ P1P1 | CounterNum$ 1\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddTrigger$ Harvest | Description$ Text.\n\
SVar:Harvest:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ MultiplyCounter | Defined$ TriggeredAttackerLKICopy | CounterType$ P1P1 | SubAbility$ Prize\n\
SVar:Prize:DB$ Draw | ConditionCheckSVar$ TriggeredAttacker$CardPower | ConditionSVarCompare$ GE7\nOracle:Text.";
const DOUBLE: &str = "Name:Test Orchard Spring\nManaCost:3\nTypes:Enchantment\n\
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const KILL: &str = "Name:Test Bare Branch\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn attack(initial: u32, double: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[AURA, FOX, DOUBLE, KILL], &[]),
        1156,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let fox = sc.card(A, Battlefield, "Test Orchard Fox");
    sc.counters(fox, CounterKind::PlusOne, initial);
    let aura = sc.card(B, Battlefield, "Test Orchard Blessing");
    sc.attach(aura, fox);
    if double {
        sc.card(A, Battlefield, "Test Orchard Spring");
    }
    sc.card(A, Hand, "Test Bare Branch");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(aura)).join(" ");
    assert!(text.contains("its power is 7 or more"), "{text}");
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: fox,
            defender: B,
        }
    });
    assert_eq!(s.st.stack.len(), 1);
    (s, fox, aura)
}
#[test]
fn actual_counters_after_doubling_determine_the_reward() {
    for (initial, double, expected, draw) in [
        (0, false, 0, 0),
        (2, false, 4, 0),
        (3, false, 6, 1),
        (2, true, 6, 1),
    ] {
        let (mut s, fox, _) = attack(initial, double);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut replay] {
            t.pass_all();
            assert_eq!(t.st.object(fox).counters_of(CounterKind::PlusOne), expected);
            assert_eq!(t.st.zones.hands[A.index()].len(), 1 + draw);
            assert!(t.st.zones.hands[B.index()].is_empty());
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn aura_departure_does_not_remove_the_granted_trigger_from_the_stack() {
    let (mut s, fox, aura) = attack(3, false);
    s.cast("Test Bare Branch")
        .target_object(aura)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(fox).counters_of(CounterKind::PlusOne), 6);
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
}
#[test]
fn departed_attacker_uses_last_power_without_adding_counters() {
    for (initial, draw) in [(3, 0), (6, 1)] {
        let (mut s, fox, _) = attack(initial, false);
        s.cast("Test Bare Branch")
            .target_object(fox)
            .pay()
            .pass_all()
            .pass_all();
        assert!(!s.st.objects.contains_key(&fox));
        assert_eq!(s.st.zones.hands[A.index()].len(), draw);
    }
}
#[test]
fn reject_unbound_attackers_and_ambiguous_zero_tests() {
    for invalid in [
        AURA.replace("Attacks", "Blocks"),
        AURA.replace("GE7", "GE0"),
        AURA.replace("GE7", "EQ0"),
        AURA.replace("GE7", "GEN"),
        AURA.replace("TriggeredAttacker$CardPower", "TriggeredBlocker$CardPower"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
