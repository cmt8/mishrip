//! D-1155. The damage source and the attacking creature can be different.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const ALARM: &str = "Name:Test Copper Alarm\nManaCost:2\nTypes:Enchantment\n\
T:Mode$ Attacks | ValidCard$ Creature.powerLE3+YouCtrl | TriggerZones$ Battlefield | Execute$ Shout | TriggerDescription$ Text.\n\
SVar:Shout:DB$ DealDamage | Defined$ TriggeredDefender.Opponent & Valid Planeswalker.TriggeredDefender | NumDmg$ 2\nOracle:Text.";
const BELL: &str = "Name:Test Copper Bell\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:2\n\
T:Mode$ Attacks | ValidCard$ Card.AttachedBy | Execute$ Strike | TriggerDescription$ Text.\n\
SVar:Strike:DB$ DealDamage | Defined$ TriggeredDefender.Opponent & Valid Planeswalker.TriggeredDefender | DamageSource$ TriggeredAttackerLKICopy | NumDmg$ X\n\
SVar:X:TriggeredAttacker$CardPower\n\
S:Mode$ Continuous | AffectedDefined$ AttachedBy Self | Affected$ Creature | AddSVar$ Hint\n\
SVar:Hint:SVar:HasAttackEffect:TRUE\nOracle:Text.";
const FOX: &str =
    "Name:Test Copper Fox\nManaCost:2\nTypes:Creature Fox\nPT:3/2\nK:Lifelink\nOracle:Lifelink";
const WALKER: &str = "Name:Test Copper Guard\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:6\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Copper Siege\nManaCost:2\nTypes:Battle Siege\nDefense:5\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Copper Reward\nManaCost:no cost\nColors:red\nTypes:Creature Fox\nPT:4/4\nOracle:Text.";
const KILL: &str = "Name:Test Tarnish\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BUFF: &str = "Name:Test Shine\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +2 | NumDef$ +2 | SpellDescription$ Text.\nOracle:Text.";
const OUT: &str = "Name:Test Rest\nManaCost:0\nTypes:Instant\nA:SP$ RemoveFromCombat | ValidTgts$ Creature.attacking,Creature.blocking | SpellDescription$ Text.\nOracle:Text.";
fn attack(
    equipment: bool,
    dest: &str,
    big: bool,
) -> (Script, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[ALARM, BELL, FOX, WALKER, SIEGE, KILL, BUFF, OUT], &[]),
        1155,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Hand, &["Test Tarnish", "Test Shine", "Test Rest"]);
    let id = sc.card(
        A,
        Battlefield,
        if equipment {
            "Test Copper Bell"
        } else {
            "Test Copper Alarm"
        },
    );
    let fox = sc.card(A, Battlefield, "Test Copper Fox");
    if equipment {
        sc.attach(id, fox);
    }
    if big {
        sc.counters(fox, CounterKind::PlusOne, 1);
    }
    let pw = sc.card(B, Battlefield, "Test Copper Guard");
    sc.counters(pw, CounterKind::LOYALTY, 6);
    let siege = sc.card(C, Battlefield, "Test Copper Siege");
    sc.counters(siege, CounterKind::DEFENSE, 5);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("the player or planeswalker"), "{text}");
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
    s.pass_all().pick("attack", |_, o| match o {
        OptionDesc::Attack { defender, .. } => dest == "player" && *defender == C,
        OptionDesc::AttackPlaneswalker { planeswalker, .. } => {
            dest == "walker" && *planeswalker == pw
        }
        OptionDesc::AttackBattle { battle, .. } => dest == "battle" && *battle == siege,
        _ => false,
    });
    assert_eq!(s.st.stack.len(), usize::from(equipment || !big));
    (s, id, fox, pw, siege)
}
#[test]
fn checks_power_on_declaration_and_uses_the_correct_source_at_resolution() {
    for equip in [true, false] {
        let (mut s, _, fox, _, _) = attack(equip, "player", false);
        s.cast("Test Shine").target_object(fox).pay().pass_all();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut replay] {
            t.pass_all();
            assert_eq!(t.st.player(C).life, if equip { 35 } else { 38 });
            assert_eq!(t.st.player(A).life, if equip { 45 } else { 40 });
            assert_eq!(t.st.player(B).life, 40);
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
    attack(false, "player", true);
}
#[test]
fn departed_equipment_or_attacker_does_not_counter_the_trigger() {
    for equip in [true, false] {
        for remove_attacker in [true, false] {
            let (mut s, id, fox, pw, _) = attack(equip, "walker", false);
            s.cast("Test Tarnish")
                .target_object(if remove_attacker { fox } else { id })
                .pay()
                .pass_all()
                .pass_all();
            assert_eq!(
                s.st.object(pw).counters_of(CounterKind::LOYALTY),
                if equip { 3 } else { 4 }
            );
            assert_eq!(s.st.player(A).life, if equip { 43 } else { 40 });
            assert_eq!(s.st.player(B).life, 40);
        }
    }
}
#[test]
fn battle_and_protector_both_outside_the_recipient() {
    for remove in [true, false] {
        let (mut s, _, fox, _, siege) = attack(true, "battle", false);
        if remove {
            s.cast("Test Tarnish").target_object(fox).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.object(siege).counters_of(CounterKind::DEFENSE), 5);
        for p in [A, B, C] {
            assert_eq!(s.st.player(p).life, 40);
        }
    }
}
#[test]
fn attacker_removed_from_combat_loses_destination_even_if_destroyed_later() {
    for kill in [true, false] {
        let (mut s, _, fox, _, _) = attack(false, "player", false);
        s.cast("Test Rest").target_object(fox).pay().pass_all();
        if kill {
            s.cast("Test Tarnish").target_object(fox).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(C).life, 40);
    }
}
#[test]
fn unrelated_event_unknown_recipient_and_unrecognized_equipment_grants_fail_closed() {
    for bad in [
        ALARM.replace("Mode$ Attacks", "Mode$ Blocks"),
        ALARM.replace("Planeswalker.TriggeredDefender", "Battle.TriggeredDefender"),
        BELL.replace("SVar:HasAttackEffect", "SVar:Unrecognized"),
        BELL.replace("Card.AttachedBy", "Creature.YouCtrl"),
        BELL.replace("TriggeredAttackerLKICopy", "TriggeredBlockerLKICopy"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
