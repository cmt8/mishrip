//! D-2045. One creature deals its power to itself and another target.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, events::DamageTarget, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Comet Leap";
const LEAP: &str = "Name:Test Comet Leap\nManaCost:0\nTypes:Instant\n\
A:SP$ DealDamage | ValidTgts$ Creature.YouCtrl | DamageMap$ True | NumDmg$ Size | DamageSource$ ThisTargetedCard | SubAbility$ Strike | SpellDescription$ Text.\n\
SVar:Strike:DB$ DealDamage | ValidTgts$ Any | NumDmg$ Remote | DamageSource$ ParentTarget | TargetUnique$ True | SubAbility$ Finish\n\
SVar:Finish:DB$ DamageResolve\n\
SVar:Size:Targeted$CardPower\nSVar:Remote:ParentTargeted$CardPower\nOracle:Target creature you control deals damage to itself and any other target equal to its power.";
const BEAR: &str =
    "Name:Test Sun Bear\nManaCost:2\nTypes:Creature Bear\nPT:2/4\nK:Lifelink\nOracle:Lifelink";
const BAT: &str = "Name:Test Moon Bat\nManaCost:1\nTypes:Creature Bat\nPT:1/3\nOracle:";
const CHILL: &str =
    "Name:Test Dim\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const GROW: &str = "Name:Test Rise\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ 2\nOracle:Text.";
const TWICE: &str = "Name:Test Heat\nManaCost:4\nTypes:Enchantment\n\
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidSource$ Card,Emblem | ValidTarget$ Opponent | ReplaceWith$ Boost | Description$ Text.\n\
SVar:Boost:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ Amount\nSVar:Amount:ReplaceCount$DamageAmount/Twice\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[LEAP, BEAR, BAT, CHILL, GROW, TWICE], &[]),
        2045,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Dim", "Test Rise"]);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}

#[test]
fn two_different_targets_and_both_amounts_use_the_dealers_current_power() {
    let mut sc = scene();
    let bear = sc.card(A, Battlefield, "Test Sun Bear");
    let bat = sc.card(B, Battlefield, "Test Moon Bat");
    let other = sc.card(A, Battlefield, "Test Moon Bat");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(text.contains("Target creature you control deals damage equal to its power to itself and to any other target"),"{text}");
    s.cast(NAME);
    assert!(offered(&s, bear) && offered(&s, other) && !offered(&s, bat));
    s.target_object(bear);
    assert!(offered(&s, bat) && offered(&s, other) && !offered(&s, bear));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(bat)
            .pay()
            .cast("Test Rise")
            .target_object(bear)
            .pay()
            .pass_all()
            .pass_all();
        for id in [bat, bear] {
            assert_eq!(g.count(|e|matches!(e,Event::DamageDealt{source,target:DamageTarget::Object(to),amount:4,combat:false} if *source==bear && *to==id)),1);
        }
        assert!(g.find(A, Graveyard, "Test Sun Bear").is_some());
        assert!(g.find(B, Graveyard, "Test Moon Bat").is_some());
        assert_eq!(g.st.player(A).life, 28);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn losing_the_second_target_does_not_prevent_self_damage() {
    for gone in [Some(A), Some(B), None] {
        let mut sc = scene();
        let bear = sc.card(A, Battlefield, "Test Sun Bear");
        let bat = sc.card(B, Battlefield, "Test Moon Bat");
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_object(bear).target_object(bat).pay();
        if let Some(who) = gone {
            s.cast("Test Dim")
                .target_object(if who == A { bear } else { bat })
                .pay()
                .pass_all();
        }
        s.pass_all();
        let hits = match gone {
            Some(A) => 0,
            Some(_) => 1,
            None => 2,
        };
        assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), hits);
        assert_eq!(s.st.player(A).life, 20 + 2 * hits as i32);
        if gone != Some(A) {
            assert_eq!(s.st.object(bear).damage_marked, 2);
        }
        if gone != Some(B) {
            assert_eq!(
                s.st.object(bat).damage_marked,
                if gone.is_none() { 2 } else { 0 }
            );
        }
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
    }
}
#[test]
fn player_damage_is_replaceable_independently() {
    let mut sc = scene();
    let bear = sc.card(A, Battlefield, "Test Sun Bear");
    sc.card(A, Battlefield, "Test Heat");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .target_object(bear)
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(B).life, 16);
    assert_eq!(s.st.object(bear).damage_marked, 2);
    assert_eq!(s.st.player(A).life, 26);
}
#[test]
fn no_dealer_and_no_swapped_or_partial_maps() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Moon Bat");
    let s = Script::new(sc.build());
    let card = s.find(A, Hand, NAME).unwrap();
    assert!(!s.has(|_, o| *o == OptionDesc::CastSpell { card }));
    for bad in [
        LEAP.replace("ThisTargetedCard", "Self"),
        LEAP.replace("ParentTarget |", "Self |"),
        LEAP.replace("TargetUnique$ True | ", ""),
        LEAP.replace("ParentTargeted$CardPower", "Targeted$CardPower"),
        LEAP.replace("Size:Targeted$CardPower", "Size:Targeted$CardToughness"),
        LEAP.replace("DamageResolve", "Draw"),
        LEAP.replace("DamageResolve", "DamageResolve | SubAbility$ Strike"),
        LEAP.replace("NumDmg$ Remote", "NumDmg$ Remote | FutureCondition$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
