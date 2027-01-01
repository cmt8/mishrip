//! D-305. See docs/rules-notes/d305-greatest-power.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Summit Watch\nManaCost:3\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ Check | TriggerDescription$ Whenever another creature enters, its controller may draw a card if its power is greater than each other creature's power.\n\
 SVar:Check:DB$ Draw | NumCards$ 1 | Defined$ TriggeredCardController | OptionalDecider$ TriggeredCardController | ConditionCheckSVar$ Tall | ConditionSVarCompare$ EQPeers\n\
 SVar:Tall:TriggeredCard$Valid Card.greatestPower\nSVar:Peers:Count$Valid Card.greatestPower\n\
 Oracle:Whenever another creature enters, its controller may draw a card if its power is greater than each other creature's power.";
const END: &str = "Name:Test Summit Reward\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 2 | ConditionPresent$ Creature.greatestPower+YouCtrl\nOracle:Text.";
const BOOST: &str = "Name:Test Summit Lift\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ 1 | NumDef$ 0 | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Summit Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CONTROL: &str = "Name:Test Summit Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const NEW: &str = "Test Summit Fox";
const OLD: &str = "Test Summit Lynx";

fn setup(watch: &str, new: i32, peer: i32) -> Scenario {
    let fox = format!("Name:{NEW}\nManaCost:0\nTypes:Creature Fox\nPT:{new}/4\nOracle:");
    let lynx = format!("Name:{OLD}\nManaCost:0\nTypes:Creature Cat\nPT:{peer}/4\nOracle:");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch, &fox, &lynx, BOOST, REMOVE, CONTROL], &[]),
        305,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Hand, &[NEW, "Test Summit Lift", "Test Summit Fall"]);
    sc.card(B, Hand, "Test Summit Theft");
    sc
}
fn trigger(new: i32, peer: i32) -> Script {
    let mut sc = setup(WATCH, new, peer);
    sc.cards(B, Battlefield, &["Test Summit Watch", OLD]);
    let mut s = Script::new(sc.build());
    s.cast(NEW).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s
}
#[test]
fn strict_comparison_is_only_at_resolution_and_before_the_draw_choice() {
    for (power, peer, lift, eligible) in [
        (3, 3, None, false),
        (3, 3, Some(NEW), true),
        (3, 2, Some(OLD), false),
        (-1, -2, None, true),
        (-2, -1, None, false),
    ] {
        let mut s = trigger(power, peer);
        if let Some(target) = lift {
            s.cast("Test Summit Lift").target(target).pass_all();
        }
        s.pass_all();
        if eligible {
            assert_eq!(s.kind(), ChoiceKind::MayAbility);
            assert_eq!(s.who(), A);
            let n = s.st.zones.hands[0].len();
            s.pick("no", |_, o| *o == OptionDesc::Decline);
            assert_eq!(s.st.zones.hands[0].len(), n);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn departed_entrant_compares_its_final_power_to_current_creatures() {
    for boost in [false, true] {
        let mut s = trigger(2, 2);
        if boost {
            s.cast("Test Summit Lift").target(NEW).pass_all();
        }
        s.cast("Test Summit Fall").target(NEW).pass_all();
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        if boost {
            assert_eq!(s.kind(), ChoiceKind::MayAbility);
            assert_eq!(s.who(), A);
            let n = s.st.zones.hands[0].len();
            s.pick("yes", |_, o| *o == OptionDesc::Accept);
            assert_eq!(s.st.zones.hands[0].len(), n + 1);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}

#[test]
fn new_controller_decides_and_draws_even_if_the_creature_dies() {
    for dies in [false, true] {
        let mut s = trigger(3, 2);
        s.pass().cast("Test Summit Theft").target(NEW).pass_all();
        if dies {
            s.cast("Test Summit Fall").target(NEW).pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        assert_eq!(s.who(), B);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        let n = s.st.zones.hands[1].len();
        s.pick("yes", |_, o| *o == OptionDesc::Accept);
        assert_eq!(s.st.zones.hands[1].len(), n + 1);
    }
}

#[test]
fn controlling_a_creature_tied_for_greatest_counts_even_below_zero() {
    for (ours, theirs, eligible) in [
        (None, None, false),
        (None, Some(1), false),
        (Some(-1), Some(-1), true),
        (Some(2), Some(3), false),
        (Some(4), Some(2), true),
    ] {
        let mut sc = setup(END, ours.unwrap_or(0), theirs.unwrap_or(0));
        if ours.is_some() {
            sc.card(A, Battlefield, NEW);
        }
        if theirs.is_some() {
            sc.card(B, Battlefield, OLD);
        }
        sc.card(A, Battlefield, "Test Summit Reward");
        sc.turn(A, Step::PostcombatMain);
        let mut s = Script::new(sc.build());
        let before = s.st.player(A).life;
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).life, before + if eligible { 2 } else { 0 });
    }
}
#[test]
fn intervening_checks_both_on_trigger_and_resolution() {
    let watch = END
        .replace(
            " | Execute$ Heal",
            " | IsPresent$ Creature.greatestPower+YouCtrl | Execute$ Heal",
        )
        .replace(" | ConditionPresent$ Creature.greatestPower+YouCtrl", "");
    for power in [1, 2, 3] {
        let mut sc = setup(&watch, power, 2);
        sc.cards(A, Battlefield, &[NEW, "Test Summit Reward"]);
        sc.card(B, Battlefield, OLD);
        sc.turn(A, Step::PostcombatMain);
        let mut s = Script::new(sc.build());
        let before = s.st.player(A).life;
        s.pass_all();
        assert_eq!(s.st.stack.len(), usize::from(power >= 2));
        if power >= 2 {
            s.cast("Test Summit Lift").target(OLD).pass_all().pass_all();
        }
        assert_eq!(s.st.player(A).life, before + if power == 3 { 2 } else { 0 });
    }
}
#[test]
fn block_unrelated_filters_contexts_thresholds_and_missing_strict_wording() {
    for bad in [
        WATCH.replace("EQPeers", "GEPeers"),
        WATCH.replace("Count$Valid Card.", "Count$Valid Creature."),
        WATCH.replace("TriggeredCard$Valid", "TriggeredAttacker$Valid"),
        WATCH.replace("greater than", "equal to"),
        WATCH.replace("Destination$ Battlefield", "Destination$ Hand"),
        END.replace("YouCtrl", "YouDontCtrl"),
        END.replace("YouCtrl", "YouCtrl | ConditionCompare$ EQ2"),
        END.replace("YouCtrl", "YouCtrl | ConditionDefined$ Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn generated_conditions_follow_the_instruction() {
    let cat = forge_test_catalog(&[WATCH, END], &[]);
    for (name, phrase) in [
        ("Test Summit Watch", "may draw a card if its power"),
        ("Test Summit Reward", "gain 2 life if you control"),
    ] {
        let text = card_model::describe::rules_text(cat.get(cat.find(name).unwrap())).join(" ");
        assert!(text.contains(phrase), "{text}");
    }
}

const CLIMB: &str = "Name:Test Summit Climb\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Creature.greatestPower | Origin$ Battlefield | Destination$ Exile | SpellDescription$ Text.\n\
 Oracle:Exile target creature with the greatest power among creatures on the battlefield.";
const CHECK: &str = "Name:Test Summit Check\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Creature | ConditionDefined$ Targeted | ConditionPresent$ Creature.greatestPower | SpellDescription$ Text.\n\
 Oracle:Destroy target creature if no other creature has greater power.";
const ROLL: &str = "Name:Test Summit Flag\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:0\n\
 T:Mode$ Attacks | ValidCard$ Card.EquippedBy | Execute$ Toss | TriggerDescription$ Text.\n\
 SVar:Toss:DB$ RollDice | ResultSVar$ N | SubAbility$ Grow\n\
 SVar:Grow:DB$ Pump | Defined$ TriggeredAttackerLKICopy | NumAtt$ +N | SubAbility$ See\n\
 SVar:See:DB$ Draw | ConditionDefined$ TriggeredAttackerLKICopy | ConditionPresent$ Creature.greatestPower\n\
 Oracle:Whenever equipped creature attacks, roll a six-sided die. That creature gets +X/+0 until end of turn, where X is the result. Then if it has the greatest power or is tied for greatest power among creatures on the battlefield, draw a card.\\nEquip {0}";
#[test]
fn signed_maximum_includes_ties_but_is_rechecked_when_the_spell_resolves() {
    for lift in [false, true] {
        let mut sc = setup(CLIMB, -1, -1);
        let spell = sc.card(A, Hand, "Test Summit Climb");
        let first = sc.card(A, Battlefield, NEW);
        let peer = sc.card(B, Battlefield, OLD);
        sc.card(B, Battlefield, "Forest");
        let mut s = Script::new(sc.build());
        let words = card_model::describe::rules_text(s.st.card_def(spell)).join(" ");
        assert!(words.contains("greatest power among creatures"), "{words}");
        s.cast("Test Summit Climb");
        assert_eq!(s.options().len(), 2);
        s.target_object(first).pay();
        if lift {
            s.cast("Test Summit Lift")
                .target_object(peer)
                .pay()
                .pass_all();
        }
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.pass_all();
            assert_eq!(g.st.still_there(first), lift);
            assert_eq!(g.find(A, Exile, NEW).is_some(), !lift);
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}

#[test]
fn compare_only_your_own_creatures_when_restricted_to_yours() {
    let own = CLIMB
        .replace(".greatestPower", ".greatestPowerControlledByYou")
        .replace(
            "target creature with the greatest power among creatures on the battlefield",
            "target creature you control with the greatest power",
        );
    let mut sc = setup(&own, 2, 4);
    sc.card(A, Hand, "Test Summit Climb");
    sc.card(A, Battlefield, NEW);
    let ours = sc.card(A, Battlefield, OLD);
    let enemy = sc.card(B, Battlefield, NEW);
    sc.counters(enemy, card_model::CounterKind::PlusOne, 9);
    let mut s = Script::new(sc.build());
    s.cast("Test Summit Climb");
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: engine_core::stack::Target::Object(ours)
        }]
    );
    s.target_object(ours).pay().pass_all();
    assert!(!s.st.still_there(ours));
}

#[test]
fn an_instruction_can_target_the_weaker_creature_and_wait_for_a_tie() {
    for lift in [true, false] {
        let mut sc = setup(CHECK, 2, 3);
        let id = sc.card(A, Hand, "Test Summit Check");
        let first = sc.card(A, Battlefield, NEW);
        sc.card(B, Battlefield, OLD);
        let mut s = Script::new(sc.build());
        let words = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("if no other creature has greater power"),
            "{words}"
        );
        s.cast("Test Summit Check");
        assert_eq!(s.options().len(), 2);
        s.target_object(first).pay();
        if lift {
            s.cast("Test Summit Lift")
                .target_object(first)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.still_there(first), !lift);
    }
}

#[test]
fn attacking_subject_is_compared_after_the_die_bonus_or_by_its_last_power() {
    for (peer, remove, draw) in [(3, false, 1), (9, false, 0), (3, true, 0), (2, true, 1)] {
        let mut sc = setup(ROLL, 2, peer);
        sc.turn(A, Step::BeginningOfCombat);
        let tool = sc.card(A, Battlefield, "Test Summit Flag");
        let fox = sc.card(A, Battlefield, NEW);
        sc.attach(tool, fox);
        sc.card(B, Battlefield, OLD);
        let mut s = Script::new(sc.build());
        s.pass_all().pick(
            "attack",
            |_, o| matches!(o,OptionDesc::Attack{attacker,..}if *attacker==fox),
        );
        if remove {
            s.cast("Test Summit Fall")
                .target_object(fox)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.st.player(A).drawn_this_turn,
            draw,
            "peer {peer} removed {remove}"
        );
    }
}
