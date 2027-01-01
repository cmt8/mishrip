//! D-1632. See docs/rules-notes/d1632-remembered-damage-dealer.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, events::DamageTarget, player_view, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GEAR: &str = "Name:Test Mirror Thorn\nManaCost:2\nTypes:Artifact Equipment\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ 2 | Description$ Text.\n\
T:Mode$ DamageDoneOnce | Execute$ Mark | ValidTarget$ Creature.EquippedBy | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Mark:DB$ Pump | RememberObjects$ TriggeredTargetLKICopy | SubAbility$ Strike\n\
SVar:Strike:DB$ DealDamage | ValidTgts$ Player,Planeswalker | DamageSource$ TriggeredTargetLKICopy | NumDmg$ X | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:X:RememberedLKI$CardPower\nK:Equip:1\n\
Oracle:Equipped creature gets +2/+0.\\nWhenever equipped creature is dealt damage, it deals damage equal to its power to target player or planeswalker.\\nEquip {1}";
const ECHO: &str = "Name:Test Mirror Thorn\nManaCost:2\nTypes:Artifact Equipment\n\
T:Mode$ DamageDoneOnce | Execute$ Strike | ValidTarget$ Creature.EquippedBy | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Strike:DB$ DealDamage | ValidTgts$ Any | DamageSource$ TriggeredTargetLKICopy | NumDmg$ X\n\
SVar:X:TriggerCount$DamageAmount\nK:Equip:1\nOracle:Whenever equipped creature is dealt damage, it deals that much damage to any target.\\nEquip {1}";
const FOX: &str =
    "Name:Test Thorn Fox\nManaCost:3\nTypes:Creature Fox\nPT:3/2\nK:Lifelink\nOracle:Lifelink";
const BOLT: &str = "Name:Test Thorn Shot\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Thorn Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BOOST: &str = "Name:Test Thorn Boost\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene(text: &str, lethal: bool) -> Script {
    let bolt = BOLT.replace("NumDmg$ 1", if lethal { "NumDmg$ 2" } else { "NumDmg$ 1" });
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[text, FOX, &bolt, KILL, BOOST], &[]),
        1632,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let fox = sc.card(B, Battlefield, "Test Thorn Fox");
    let gear = sc.card(A, Battlefield, "Test Mirror Thorn");
    sc.attach(gear, fox);
    sc.cards(
        A,
        Hand,
        &["Test Thorn Shot", "Test Thorn Break", "Test Thorn Boost"],
    );
    let s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(gear)).join(" ");
    assert!(
        words.contains("equipped creature is dealt damage")
            && words.contains(if text == GEAR {
                "its power"
            } else {
                "that much damage"
            }),
        "{words}"
    );
    s
}
#[test]
fn the_equipment_selects_a_target_and_the_original_creature_deals_damage() {
    for (spelling, lethal, answer, n) in [
        (GEAR, false, Some("Test Thorn Boost"), 7),
        (GEAR, false, Some("Test Thorn Break"), 3),
        (GEAR, true, None, 5),
        (ECHO, false, Some("Test Thorn Boost"), 1),
        (ECHO, true, None, 2),
    ] {
        let mut s = scene(spelling, lethal);
        let dealer = s.find(B, Battlefield, "Test Thorn Fox").unwrap();
        s.cast("Test Thorn Shot")
            .target_object(dealer)
            .pay()
            .pass_all();
        assert_eq!(s.who(), A);
        if !lethal {
            assert_eq!(
                s.options().contains(&OptionDesc::Target {
                    target: Target::Object(dealer)
                }),
                spelling == ECHO
            );
        }
        s.target_player(A);
        if let Some(spell) = answer {
            s.cast(spell)
                .target(if spell == "Test Thorn Break" {
                    "Test Mirror Thorn"
                } else {
                    "Test Thorn Fox"
                })
                .pay()
                .pass_all();
        }
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(g.st.player(A).life, 40 - n as i32);
            assert_eq!(g.st.player(B).life, 40 + n as i32);
            assert_eq!(g.count(|e|matches!(e,Event::DamageDealt{source,target:DamageTarget::Player(A),amount,combat:false} if *source==dealer && *amount==n)),1);
        }
        assert_eq!(s.events[mark..], replay.events);
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        assert_eq!(player_view(&s.st, B), player_view(&replay.st, B));
    }
}
#[test]
fn damage_after_the_equipment_leaves_does_not_qualify() {
    let mut s = scene(GEAR, false);
    let fox = s.find(B, Battlefield, "Test Thorn Fox").unwrap();
    s.cast("Test Thorn Break")
        .target("Test Mirror Thorn")
        .pay()
        .pass_all();
    s.cast("Test Thorn Shot")
        .target_object(fox)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_other_dealers_memory_or_amounts() {
    for bad in [
        GEAR.replace("RememberedLKI$CardPower", "RememberedLKI$CardToughness"),
        GEAR.replace("DB$ Pump", "DB$ Pump | NumAtt$ 1"),
        GEAR.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        GEAR.replace(
            "DamageSource$ TriggeredTargetLKICopy",
            "DamageSource$ TriggeredSourceLKICopy",
        ),
        ECHO.replace("ValidTarget$ Creature.EquippedBy", "ValidTarget$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
