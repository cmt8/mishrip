//! D-2036. Check each attacker's requirements before it pays to attack.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test War Drum\nManaCost:3\nTypes:Artifact\n\
T:Mode$ DamageDone | ValidSource$ Creature.hadToAttackThisCombat | ValidTarget$ Opponent | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Ring | TriggerDescription$ Text.\n\
SVar:Ring:DB$ PutCounter | CounterType$ CHARGE | SubAbility$ Listen\nSVar:Listen:DB$ Draw\nOracle:Text.";
const HOUND: &str = "Name:Test Furious Hound\nManaCost:1\nTypes:Creature Dog\nPT:2/2\nK:Double Strike\n\
S:Mode$ MustAttack | ValidCreature$ Card.Self | Description$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Quiet Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const LONE: &str = "Name:Test Lone Cub\nManaCost:1\nTypes:Creature Bear\nPT:1/1\nK:CARDNAME can only attack alone.\nOracle:This creature can only attack alone.";
const SOUND: &str = "Name:Test Sound the Call\nManaCost:0\nTypes:Instant\nA:SP$ Goad | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RULE: &str = "Name:Test Duel Banner\nManaCost:2\nTypes:Enchantment\nS:Mode$ MustAttack | ValidCreature$ Creature.OppCtrl | MustAttack$ You | Description$ Text.\nOracle:Text.";
const HORN: &str = "Name:Test Bronze Horn\nManaCost:2\nTypes:Artifact\nS:Mode$ MustAttack | ValidCreature$ Creature.YouCtrl | Description$ Text.\nA:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const TOLL: &str = "Name:Test Tidal Toll\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 1 | Description$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Ready Guard\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_drum_scout | TokenTapped$ True | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";
const SCOUT: &str = "Name:Test Drum Scout\nManaCost:no cost\nTypes:Creature Scout\nPT:1/1\nOracle:";

fn scene(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(
            &[WATCH, HOUND, FOX, LONE, SOUND, RULE, HORN, TOLL, EXTRA],
            &[("test_drum_scout", SCOUT)],
        ),
        2036,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for i in 0..n {
        sc.library(PlayerId(i), "Island", 8);
    }
    sc
}

fn attack(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack { attacker, defender }
    });
}

#[test]
fn each_hit_by_a_required_attacker_counts_even_when_another_creature_also_attacks() {
    let mut sc = scene(3);
    let drum = sc.card(C, Battlefield, "Test War Drum");
    let hound = sc.card(A, Battlefield, "Test Furious Hound");
    let fox = sc.card(A, Battlefield, "Test Quiet Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(drum)).join(" ");
    assert!(
        text.contains("had to attack this combat") && text.contains("combat damage to an opponent"),
        "{text}"
    );
    s.pass_all();
    attack(&mut s, hound, B);
    attack(&mut s, fox, B);
    assert_eq!(s.st.combat.as_ref().unwrap().required_attackers, [hound]);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    for hits in 1..=2 {
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.object(drum).counters_of(CounterKind::CHARGE), hits);
        assert_eq!(s.st.zones.hands[C.index()].len(), hits as usize);
    }
    assert_eq!(s.st.player(B).life, 35);
}

#[test]
fn goad_must_already_apply_at_declaration() {
    for before in [true, false] {
        let mut sc = scene(3);
        sc.card(B, Battlefield, "Test War Drum");
        let fox = sc.card(A, Battlefield, "Test Quiet Fox");
        sc.card(B, Hand, "Test Sound the Call");
        let mut s = Script::new(sc.build());
        let goad = |s: &mut Script| {
            s.pass()
                .cast("Test Sound the Call")
                .target_object(fox)
                .pass_all();
        };
        if before {
            goad(&mut s);
        }
        s.pass_all();
        attack(&mut s, fox, C);
        if !before {
            goad(&mut s);
        }
        s.pass_all().pass_all();
        assert_eq!(s.st.player(C).life, 39);
        assert_eq!(s.st.stack.len(), usize::from(before));
    }
}

#[test]
fn attack_cost_can_remove_the_requirement_source() {
    let mut sc = scene(2);
    sc.card(A, Battlefield, "Test War Drum");
    let fox = sc.card(A, Battlefield, "Test Quiet Fox");
    sc.card(A, Battlefield, "Test Bronze Horn");
    sc.card(B, Battlefield, "Test Tidal Toll");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, fox, B);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pay().pass_all().pass_all();
    assert!(s.find(A, Graveyard, "Test Bronze Horn").is_some());
    assert_eq!(s.st.player(B).life, 39);
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn attack_restrictions_are_not_requirements() {
    let mut sc = scene(2);
    sc.card(A, Battlefield, "Test War Drum");
    let cub = sc.card(A, Battlefield, "Test Lone Cub");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, cub, B);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 39);
    assert!(s.st.stack.is_empty());
}

#[test]
fn a_new_attacking_creature_was_not_declared_even_under_a_destination_requirement() {
    let mut sc = scene(3);
    let drum = sc.card(C, Battlefield, "Test War Drum");
    sc.card(B, Battlefield, "Test Duel Banner");
    let fox = sc.card(A, Battlefield, "Test Quiet Fox");
    sc.card(A, Hand, "Test Ready Guard");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, fox, B);
    s.cast("Test Ready Guard")
        .pass_all()
        .pick("attacking token", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        });
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.object(drum).counters_of(CounterKind::CHARGE), 1);
}

#[test]
fn unsupported_damage_shapes_fail_closed() {
    for bad in [
        WATCH.replace(
            "Creature.hadToAttackThisCombat",
            "Creature.hadToAttackThisTurn",
        ),
        WATCH.replace("CombatDamage$ True", "CombatDamage$ False"),
        WATCH.replace(
            "Creature.hadToAttackThisCombat",
            "Creature.YouCtrl+hadToAttackThisCombat",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
