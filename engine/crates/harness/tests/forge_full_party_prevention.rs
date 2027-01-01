//! D-2455. CR 301.5d, 615.1a, 615.12, 616.1, 700.8–700.8c.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Ribbon";
const RIBBON: &str = "Name:Trial Ribbon
ManaCost:1
Types:Artifact Equipment
K:Equip:1
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ Flying | IsPresent$ Wizard.YouCtrl | Description$ Text.
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ Lifelink | IsPresent$ Cleric.YouCtrl | Description$ Text.
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ Haste | IsPresent$ Warrior.YouCtrl | Description$ Text.
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ Deathtouch | IsPresent$ Rogue.YouCtrl | Description$ Text.
R:Event$ DamageDone | ActiveZones$ Battlefield | Prevent$ True | ValidTarget$ Creature.EquippedBy | CheckSVar$ Team | SVarCompare$ EQ4 | Description$ Text.
SVar:Team:Count$Party
Oracle:Equipped creature gets bonuses for each role you control. A full party prevents damage to it.\\nEquip {1}";
const SHIFTER: &str = "Name:Trial Mimic\nManaCost:0\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Changeling";
const TWIN: &str = "Name:Trial Spy\nManaCost:0\nTypes:Creature Cleric Rogue\nPT:1/2\nOracle:Text.";
const SAGE: &str = "Name:Trial Sage\nManaCost:0\nTypes:Creature Wizard\nPT:1/2\nOracle:Text.";
const GUARD: &str =
    "Name:Trial Page\nManaCost:0\nTypes:Creature Warrior\nPT:1/2\nK:Flash\nOracle:Flash";
const FOX: &str = "Name:Trial Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/9\nOracle:Text.";
const RETURN: &str = "Name:Trial Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOLT: &str = "Name:Trial Beam\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BAN: &str = "Name:Trial Law\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantPreventDamage | Description$ Text.\nOracle:Text.";
const TEAM: [&str; 4] = ["Trial Mimic", "Trial Spy", "Trial Sage", "Trial Page"];
fn scene() -> (Scenario, ObjectId, ObjectId) {
    assert_eq!(forge_test_blockers(RIBBON), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[RIBBON, SHIFTER, TWIN, SAGE, GUARD, FOX, RETURN, BOLT, BAN],
            &[],
        ),
        2455,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    let gear = sc.card(A, Battlefield, NAME);
    let fox = sc.card(B, Battlefield, "Trial Fox");
    sc.attach(gear, fox);
    (sc, gear, fox)
}
#[test]
fn a_single_changeling_unlocks_every_keyword_but_cannot_fill_more_than_one_slot() {
    for count in 1..=4 {
        let (mut sc, gear, fox) = scene();
        sc.cards(A, Battlefield, &TEAM[..count]);
        sc.card(A, Hand, "Trial Beam");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(gear)).join(" ").to_lowercase();
        assert!(
            text.contains("full party") && text.contains("prevent all damage"),
            "{text}"
        );
        let shown = chars(&s.st, fox);
        for kw in [
            Keyword::Flying,
            Keyword::Lifelink,
            Keyword::Haste,
            Keyword::Deathtouch,
        ] {
            assert!(shown.has(kw));
        }
        s.cast("Trial Beam").target_object(fox).pay().pass_all();
        assert_eq!(
            s.st.object(fox).damage_marked,
            if count == 4 { 0 } else { 3 }
        );
    }
}
#[test]
fn check_the_equipment_controller_at_damage_time_when_a_member_enters_or_leaves() {
    let (mut sc, _, fox) = scene();
    sc.cards(A, Battlefield, &TEAM[..3]);
    sc.cards(
        A,
        Hand,
        &["Trial Beam", "Trial Beam", "Trial Page", "Trial Retreat"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Trial Beam")
        .target_object(fox)
        .pay()
        .cast("Trial Page")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(fox).damage_marked, 0);
    let page = s.find(A, Battlefield, "Trial Page").unwrap();
    s.cast("Trial Beam")
        .target_object(fox)
        .pay()
        .cast("Trial Retreat")
        .target_object(page)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(fox).damage_marked, 3);
}
#[test]
fn the_hosts_party_and_unpreventable_damage_do_not_enable_prevention() {
    for ban in [false, true] {
        let (mut sc, _, fox) = scene();
        sc.cards(if ban { A } else { B }, Battlefield, &TEAM);
        if ban {
            sc.card(B, Battlefield, "Trial Law");
        }
        sc.card(A, Hand, "Trial Beam");
        let mut s = Script::new(sc.build());
        s.cast("Trial Beam").target_object(fox).pay().pass_all();
        assert_eq!(s.st.object(fox).damage_marked, 3);
    }
}
#[test]
fn the_host_controller_orders_prevention_with_the_shield_only_for_a_full_party() {
    for full in [false, true] {
        let (mut sc, gear, fox) = scene();
        sc.cards(A, Battlefield, &TEAM[..if full { 4 } else { 3 }]);
        sc.counters(fox, CounterKind::SHIELD, 1);
        sc.card(A, Hand, "Trial Beam");
        let mut s = Script::new(sc.build());
        s.cast("Trial Beam").target_object(fox).pay().pass_all();
        if full {
            assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, B));
            for first in [false, true] {
                let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
                g.pick("prevent", |_, o| {
                    matches!(o,OptionDesc::Replacement{source,..}if *source==gear) == first
                });
                assert_eq!(g.st.object(fox).damage_marked, 0);
                assert_eq!(
                    g.st.object(fox).counters_of(CounterKind::SHIELD),
                    u32::from(first)
                );
            }
        } else {
            assert_eq!(s.st.object(fox).damage_marked, 0);
            assert_eq!(s.st.object(fox).counters_of(CounterKind::SHIELD), 0);
        }
    }
}
#[test]
fn combat_damage_is_prevented_on_the_host_but_other_creatures_are_still_vulnerable() {
    let (mut sc, _, fox) = scene();
    for id in sc.cards(A, Battlefield, &TEAM) {
        sc.tapped(id);
    }
    let attacker = sc.card(A, Battlefield, "Trial Fox");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }));
    for _ in 0..22 {
        if s.st.turn.step == Step::EndOfCombat {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.step, Step::EndOfCombat);
    assert_eq!(s.st.object(fox).damage_marked, 0);
    assert_eq!(
        s.count(|e| matches!(e, Event::DamagePrevented { amount: 2, .. })),
        1
    );
    assert!(s.find(A, Graveyard, "Trial Fox").is_some());
}
#[test]
fn unrelated_conditions_and_recipients_remain_blocked() {
    for bad in [
        RIBBON.replace("Count$Party", "Count$Domain"),
        RIBBON.replace("SVarCompare$ EQ4", "SVarCompare$ GE3"),
        RIBBON.replace("Creature.EquippedBy", "Creature"),
        RIBBON.replace(" | CheckSVar$ Team", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
