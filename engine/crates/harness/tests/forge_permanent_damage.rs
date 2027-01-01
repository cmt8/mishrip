//! D-334. One instruction with a permanent or several permanents as sources.
//! See docs/rules-notes/d334-damage-sources.md. The scripts are invented.

use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, events::DamageTarget,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const STING: &str = "Name:Test Swarm\nManaCost:0\nTypes:Instant\n\
A:SP$ RepeatEach | RepeatCards$ Creature | RepeatSubAbility$ Sting | DamageMap$ True | SpellDescription$ Text.\n\
SVar:Sting:DB$ DealDamage | Defined$ RememberedController | DamageSource$ Remembered | NumDmg$ 1\nOracle:Text.";
const RING: &str = "Name:Test Ripple\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Pulse | SpellDescription$ Text.\n\
SVar:Pulse:DB$ DamageAll | ValidCards$ Creature.NotDefinedTargeted | ValidPlayers$ Player.Opponent | NumDmg$ N | DamageSource$ ParentTarget\n\
SVar:N:ParentTargeted$CardPower\nOracle:Target creature you control deals damage.";
const FANG: &str = "Name:Test Prickle\nManaCost:G\nTypes:Creature Snake\nPT:2/2\nK:Lifelink\nK:Deathtouch\nOracle:Text.";
const OX: &str = "Name:Test Ox\nManaCost:W\nTypes:Creature Ox\nPT:1/7\nK:Hexproof\nOracle:Text.";
const WARD: &str = "Name:Test Wind\nManaCost:W\nTypes:Creature Bird\nPT:1/1\nK:Protection from green\nOracle:Text.";
const PREVENT: &str = "Name:Test Coat\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | Defined$ You | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Tumble\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[spell, FANG, OX, WARD, PREVENT, BOUNCE], &[]),
        334,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn dealt(s: &Script, by: ObjectId, to: DamageTarget, n: u32) -> bool {
    s.count(|e| {
        matches!(e,Event::DamageDealt {source,target,amount,combat:false}
        if (*source,*target,*amount)==(by,to,n))
    }) == 1
}

#[test]
fn the_sources_damage_their_controllers_together_even_when_one_has_lifelink() {
    for stop_lifelink in [true, false] {
        let mut sc = scene(STING);
        let fang = sc.card(A, Battlefield, "Test Prickle");
        let ox = sc.card(A, Battlefield, "Test Ox");
        let bird = sc.card(B, Battlefield, "Test Wind");
        sc.card(A, Battlefield, "Forest");
        sc.cards(A, Hand, &["Test Coat", "Test Swarm"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Coat").pay().pass_all();
        s.cast("Test Swarm").pay().pass_all();
        assert_eq!(s.who(), A);
        assert!(matches!(
            s.kind(),
            ChoiceKind::PreventDamage {
                target: DamageTarget::Player(A),
                shield: Some(_)
            }
        ));
        let stop = if stop_lifelink { fang } else { ox };
        let allocation = s
            .options()
            .iter()
            .map(|o| u32::from(matches!(o,OptionDesc::DamageSource{source,..} if *source==stop)))
            .collect();
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.respond(Response::Allocate(allocation));
        assert!(dealt(
            &s,
            if stop_lifelink { ox } else { fang },
            DamageTarget::Player(A),
            1
        ));
        assert!(dealt(&s, bird, DamageTarget::Player(B), 1));
        assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 2);
        assert_eq!(s.st.player(A).life, if stop_lifelink { 19 } else { 20 });
        assert_eq!(s.st.player(B).life, 19);
        assert_eq!(s.st.player(C).life, 20);
    }
}

#[test]
fn the_creature_supplies_power_color_deathtouch_and_lifelink() {
    let mut sc = scene(RING);
    let id = sc.card(A, Hand, "Test Ripple");
    let fang = sc.card(A, Battlefield, "Test Prickle");
    let ally = sc.card(A, Battlefield, "Test Ox");
    let ox = sc.card(B, Battlefield, "Test Ox");
    let bird = sc.card(C, Battlefield, "Test Wind");
    let mut s = Script::new(sc.build());
    assert_eq!(
        rules_text(s.st.card_def(id)),
        [
            "Target creature you control deals damage equal to its power to each other creature and each opponent."
        ]
    );
    s.cast("Test Ripple").target_object(fang).pay().pass_all();
    for to in [
        DamageTarget::Player(B),
        DamageTarget::Player(C),
        DamageTarget::Object(ox),
        DamageTarget::Object(ally),
    ] {
        assert!(dealt(&s, fang, to, 2));
    }
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 4);
    assert_eq!(s.st.player(A).life, 28);
    for p in [A, B] {
        assert!(s.find(p, Graveyard, "Test Ox").is_some());
    }
    for id in [bird, fang] {
        assert!(s.st.zones.battlefield.contains(&id));
    }
}

#[test]
fn the_damage_sees_counters_added_in_the_previous_instruction() {
    let spell = RING
        .replace(
            "SP$ Pump",
            "SP$ PutCounter | CounterType$ P1P1 | CounterNum$ 2",
        )
        .replace("ValidPlayers$ Player.Opponent | ", "");
    let mut sc = scene(&spell);
    sc.card(A, Hand, "Test Ripple");
    let fang = sc.card(A, Battlefield, "Test Prickle");
    let ox = sc.card(B, Battlefield, "Test Ox");
    let mut s = Script::new(sc.build());
    s.cast("Test Ripple").target_object(fang).pay().pass_all();
    assert!(dealt(&s, fang, DamageTarget::Object(ox), 4));
    assert_eq!(s.st.player(A).life, 24);
    assert_eq!(s.st.player(B).life, 20);
}

#[test]
fn an_illegal_sole_target_stops_the_whole_spell() {
    let mut sc = scene(RING);
    sc.cards(A, Hand, &["Test Ripple", "Test Tumble"]);
    let fang = sc.card(A, Battlefield, "Test Prickle");
    sc.card(B, Battlefield, "Test Ox");
    let mut s = Script::new(sc.build());
    s.cast("Test Ripple").target_object(fang).pay();
    s.cast("Test Tumble")
        .target_object(fang)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
}

#[test]
fn mismatched_sources_targets_and_followups_do_not_compile() {
    for bad in [
        STING.replace("True", "False"),
        STING.replace("RememberedController", "You"),
        STING.replace("Source$ Remembered", "Source$ Self"),
        STING.replace("NumDmg$ 1", "NumDmg$ 1 | SubAbility$ Extra"),
        STING.replace(
            "RepeatCards$ Creature",
            "RepeatCards$ Creature | Zone$ Graveyard",
        ),
        RING.replace("NotDefinedTargeted", "YouCtrl"),
        RING.replace("Player.Opponent", "Player"),
        RING.replace("ParentTargeted$CardPower", "Count$YourLifeTotal"),
        RING.replace("Creature.YouCtrl", "Permanent"),
        RING.replace("ValidTgts$ Creature.YouCtrl | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
