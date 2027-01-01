//! D-1874. A targeted permanent deals damage to a different target.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Valley Caller";
const CALLER: &str = "Name:Test Valley Caller\nManaCost:0\nTypes:Creature Bear\nPT:3/3\nK:Lifelink\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Pay | TriggerDescription$ Text.\n\
SVar:Pay:AB$ ImmediateTrigger | Cost$ 1 | Execute$ Select | TriggerDescription$ Text.\n\
SVar:Select:DB$ Pump | ValidTgts$ Bear.YouCtrl | SubAbility$ Hit\n\
SVar:Hit:DB$ DealDamage | ValidTgts$ Creature | TargetUnique$ True | NumDmg$ X | DamageSource$ ParentTarget\n\
SVar:X:ParentTargeted$CardPower\nOracle:When this creature enters, you may pay {1}. When you do, target Bear you control deals damage equal to its power to another target creature.";
const PULSE: &str = "Name:Test Valley Pulse\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Hit | SpellDescription$ Text.\n\
SVar:Hit:DB$ DealDamage | ValidTgts$ Player | TargetUnique$ True | NumDmg$ ParentTargeted$CardPower | DamageSource$ ParentTarget\nOracle:Target creature you control deals damage equal to its power to target player.";
const FOX: &str = "Name:Test Valley Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/6\nOracle:";
const REMOVE: &str = "Name:Test Chill\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CALLER, PULSE, FOX, REMOVE], &[]),
        1874,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &[NAME, "Test Chill", "Test Valley Pulse"]);
    sc
}
fn pay(s: &mut Script, yes: bool) -> ObjectId {
    s.cast(NAME).pay().pass_all();
    let source = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("another target creature") && text.contains("When you do"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("decide", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    })
    .pay();
    source
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}
#[test]
fn cr_603_12_targets_after_payment_and_no_damage_if_either_one_is_lost() {
    for gone in [None, Some(A), Some(B)] {
        let mut sc = scene();
        let other = sc.card(B, Battlefield, "Test Valley Fox");
        let ours = sc.card(A, Battlefield, "Test Valley Fox");
        let mut s = Script::new(sc.build());
        let source = pay(&mut s, true);
        assert!(offered(&s, source));
        assert!(!offered(&s, other) && !offered(&s, ours));
        s.target_object(source);
        assert!(!offered(&s, source));
        assert!(offered(&s, other) && offered(&s, ours));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.target_object(other);
            assert_eq!(g.st.stack.len(), 1);
            if let Some(p) = gone {
                g.cast("Test Chill")
                    .target_object(if p == A { source } else { other })
                    .pay()
                    .pass_all();
            }
            g.pass_all();
            assert_eq!(g.st.player(A).life, if gone.is_none() { 43 } else { 40 });
            if gone != Some(B) {
                assert_eq!(
                    g.st.object(other).damage_marked,
                    if gone.is_none() { 3 } else { 0 }
                );
            }
            if gone != Some(A) {
                assert_eq!(g.st.object(source).damage_marked, 0);
            }
            assert_eq!(g.count(|e| matches!(e, Event::Fizzled { .. })), 0);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_declined_payment_or_no_distinct_recipient_leaves_no_ability() {
    for accept in [false, true] {
        let mut sc = scene();
        if !accept {
            sc.card(B, Battlefield, "Test Valley Fox");
        }
        let mut s = Script::new(sc.build());
        pay(&mut s, accept);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn a_player_target_is_always_distinct_from_a_permanent() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, "Test Valley Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Pulse")
        .target_object(fox)
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(B).life, 38);
}
#[test]
fn an_alternative_permanent_type_can_receive_the_damage() {
    let strike = PULSE
        .replace(
            "ValidTgts$ Player",
            "ValidTgts$ Creature,Planeswalker,Battle",
        )
        .replace(
            "target player",
            "another target creature, planeswalker, or battle",
        );
    let walker =
        "Name:Test Valley Keeper\nManaCost:2\nTypes:Legendary Planeswalker\nLoyalty:5\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&strike, FOX, walker], &[]),
        1874,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    let source = sc.card(A, Battlefield, "Test Valley Fox");
    let victim = sc.card(B, Battlefield, "Test Valley Keeper");
    sc.counters(victim, card_model::CounterKind::LOYALTY, 5);
    sc.card(A, Hand, "Test Valley Pulse");
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Pulse").target_object(source);
    assert!(!offered(&s, source) && offered(&s, victim));
    s.target_object(victim).pay().pass_all();
    assert_eq!(
        s.st.object(victim)
            .counters_of(card_model::CounterKind::LOYALTY),
        3
    );
}
#[test]
fn block_unpriced_extra_targets_unsupported_relations_and_mixed_queries() {
    assert!(forge_test_blockers(CALLER).is_empty());
    for bad in [
        CALLER.replace("Unique$ True", "Unique$ False"),
        CALLER.replace("Unique$ True", "Unique$ True | TargetMin$ 0"),
        CALLER.replace("Unique$ True", "Unique$ True | TargetMax$ 2"),
        CALLER.replace(
            "Unique$ True",
            "Unique$ True | TargetsWithDefinedController$ ParentTargetedController",
        ),
        CALLER.replace("ValidTgts$ Creature", "ValidTgts$ Any"),
        CALLER.replace("ParentTarget\n", "Self\n"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
