//! D-2452. CR 400.7j, 120.4b, 120.8, 208.3, 608.2b,h, 614.6 and 704.4.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    Event, GameConfig, PlayerId, events::DamageTarget, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Quake";
const RISE:&str = "Name:Trial Quake
ManaCost:0
Types:Sorcery
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | ChangeNum$ 1 | SubAbility$ Sweep | SpellDescription$ Text.
SVar:Sweep:DB$ DamageAll | DamageSource$ ParentTarget | ValidCards$ Creature.NotDefinedTargeted | NumDmg$ Power
SVar:Power:ParentTargeted$CardPower
Oracle:Place the selected card onto the battlefield under your control. That creature deals damage.";
const MAGE: &str = "Name:Trial Viper\nManaCost:G\nTypes:Creature Snake\nPT:2/2\nK:Lifelink\nK:Deathtouch\nOracle:Text.";
const GUARD: &str =
    "Name:Trial Ox\nManaCost:1\nTypes:Creature Ox\nPT:1/8\nK:Hexproof\nOracle:Text.";
const PROTECTED: &str = "Name:Trial Wing\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nK:Protection from green\nOracle:Text.";
const BOOST: &str = "Name:Trial Torch\nManaCost:2\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ 1 | Description$ Text.\nOracle:Creatures you control get +1/+0.";
const VINE: &str = "Name:Trial Root\nManaCost:R\nTypes:Enchantment Creature Plant\nPT:5/5\nS:Mode$ Continuous | AffectedDefined$ Self | RemoveType$ Creature | CheckSVar$ X | SVarCompare$ LT3 | Description$ Text.\nSVar:X:Count$Devotion.Red\nOracle:Text.";
const LOCK: &str = "Name:Trial Gate\nManaCost:1\nTypes:Artifact\nR:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen | Description$ Text.\nOracle:Text.";
const HIDE: &str = "Name:Trial Hide\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene(spell: &str, viper: &str) -> Scenario {
    assert_eq!(forge_test_blockers(spell), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[spell, viper, GUARD, PROTECTED, BOOST, VINE, LOCK, HIDE],
            &[],
        ),
        2452,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn the_new_creature_deals_layered_damage_to_every_other_creature_with_its_own_traits() {
    let mut sc = scene(RISE, MAGE);
    let old = sc.card(B, Graveyard, "Trial Viper");
    sc.card(A, Battlefield, "Trial Torch");
    let mine = sc.card(A, Battlefield, "Trial Ox");
    let theirs = sc.card(B, Battlefield, "Trial Ox");
    let bird = sc.card(B, Battlefield, "Trial Wing");
    let mut s = Script::new(sc.build());
    let spell = s.find(A, Hand, NAME).unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ").to_lowercase();
    assert!(
        text.contains("under your control") && text.contains("it deals damage"),
        "{text}"
    );
    s.cast(NAME).target_object(old).pay();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all();
        let from = g.find(B, Battlefield, "Trial Viper").unwrap();
        assert_ne!(old, from);
        assert_eq!(chars(&g.st, from).controller, A);
        assert_eq!(g.count(|e|matches!(e,Event::DamageDealt{source,target:DamageTarget::Object(id),amount:3,combat:false}if *source==from&&[mine,theirs].contains(id))),2);
        assert_eq!(g.count(|e| matches!(e, Event::DamageDealt { .. })), 2);
        assert!(g.st.zones.battlefield.contains(&bird));
        assert_eq!((g.st.player(A).life, g.st.player(B).life), (46, 40));
        for p in [A, B] {
            assert!(g.find(p, Graveyard, "Trial Ox").is_some());
        }
    }
    assert_eq!(copy.st.state_hash(), s.st.state_hash());
}
#[test]
fn a_noncreature_entrant_and_a_blocked_entry_cannot_use_graveyard_power() {
    for ban in [true, false] {
        let mut sc = scene(RISE, MAGE);
        let ox = sc.card(B, Battlefield, "Trial Ox");
        let old = sc.card(B, Graveyard, "Trial Root");
        if ban {
            sc.card(A, Battlefield, "Trial Gate");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_object(old).pay().pass_all();
        if ban {
            assert_eq!(s.find(B, Graveyard, "Trial Root"), Some(old));
        } else {
            let entered = s.find(B, Battlefield, "Trial Root").unwrap();
            assert!(!chars(&s.st, entered).is(CardType::Creature));
        }
        assert_eq!(s.st.object(ox).damage_marked, 0);
        assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
    }
}
#[test]
fn illegal_target_stops_the_spell_and_nonpositive_power_means_no_damage() {
    for (stats, empty) in [("0/2", false), ("-1/2", false), ("2/2", true)] {
        let mut sc = scene(RISE, &MAGE.replace("2/2", stats));
        let old = sc.card(B, Graveyard, "Trial Viper");
        sc.card(B, Battlefield, "Trial Ox");
        sc.card(A, Hand, "Trial Hide");
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_object(old).pay();
        if empty {
            s.cast("Trial Hide").target_object(old).pay().pass_all();
        }
        s.pass_all();
        assert!(
            s.find(B, if empty { Exile } else { Battlefield }, "Trial Viper")
                .is_some()
        );
        assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
    }
}
#[test]
fn state_based_actions_wait_for_the_damage() {
    let mut sc = scene(RISE, &MAGE.replace("2/2", "2/0"));
    let id = sc.card(B, Graveyard, "Trial Viper");
    sc.card(B, Battlefield, "Trial Ox");
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(id).pay().pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert!(s.find(B, Graveyard, "Trial Ox").is_some());
    assert_ne!(s.find(B, Graveyard, "Trial Viper").unwrap(), id);
}
#[test]
fn unrelated_sources_destinations_and_measures_remain_blocked() {
    for bad in [
        RISE.replace("ValidTgts$ Creature", "ValidTgts$ Permanent"),
        RISE.replace(
            "Destination$ Battlefield | GainControl$ True",
            "Destination$ Hand",
        ),
        RISE.replace("DamageSource$ ParentTarget", "DamageSource$ TriggeredCard"),
        RISE.replace("Creature.NotDefinedTargeted", "Creature"),
        RISE.replace("CardPower", "CardToughness"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
