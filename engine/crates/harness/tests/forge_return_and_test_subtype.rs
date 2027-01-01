//! D-1447. See docs/rules-notes/d1447-return-and-test-subtype.md.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RETURN: &str = "Test Snowmelt";
const SPELL:&str="Name:Test Snowmelt
ManaCost:0
Types:Sorcery
A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl | SubAbility$ Thaw | SpellDescription$ Text.
SVar:Thaw:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ 3 | Defined$ Targeted | ConditionDefined$ Targeted | ConditionPresent$ Fox
Oracle:Return a creature. If it's a Fox, put three counters on it.";
const FOX: &str = "Name:Test Frost Pup\nManaCost:1\nTypes:Creature Fox\nPT:0/0\nOracle:";
const RAT: &str = "Name:Test Frost Rat\nManaCost:1\nTypes:Creature Rat\nPT:1/1\nOracle:";
const DOUBLE: &str = "Name:Test Long Summer\nManaCost:2\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Growth | Description$ Text.\nSVar:Growth:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ Twice\nSVar:Twice:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const MIRROR: &str = "Name:Test Echo\nManaCost:3\nTypes:Creature Illusion\nPT:1/1\nK:ETBReplacement:Copy:Face:Optional\nSVar:Face:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const MIRROR_FOX: &str = "Name:Test Winter Echo\nManaCost:3\nTypes:Creature Fox\nPT:1/1\nK:ETBReplacement:Copy:Face:Optional\nSVar:Face:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const MODEL: &str = "Name:Test Snow Fox\nManaCost:3\nTypes:Creature Fox\nPT:3/2\nOracle:";
const WARD: &str = "Name:Test Ice Warden\nManaCost:1\nTypes:Creature Human\nPT:1/3\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Battlefield | ValidCard$ Creature.!token+!wasCast | ReplaceWith$ Out | Description$ Text.\nSVar:Out:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True\nOracle:Text.";
const OUT: &str = "Name:Test Deep Frost\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const TRIBE: &str = "Name:Test Den\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl | SubAbility$ Make | SpellDescription$ Text.\nSVar:Make:DB$ Token | TokenAmount$ 1 | TokenScript$ test_snow_cat | TokenOwner$ You | ConditionDefined$ Targeted | ConditionPresent$ Fox\nOracle:Text.";
const CAT: &str = "Name:Test Snow Cat\nManaCost:no cost\nTypes:Creature Cat\nPT:2/2\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                SPELL, FOX, RAT, DOUBLE, MIRROR, MIRROR_FOX, MODEL, WARD, OUT, TRIBE,
            ],
            &[("test_snow_cat", CAT)],
        ),
        1447,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, RETURN);
    sc
}
#[test]
fn a_zero_toughness_creature_survives_counters_after_entry_before_state_actions() {
    for (name, n) in [("Test Frost Pup", 6), ("Test Frost Rat", 0)] {
        let mut sc = scene();
        let id = sc.card(A, Graveyard, name);
        sc.card(A, Battlefield, "Test Long Summer");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, RETURN).unwrap())).join(" ");
        assert!(
            text.to_lowercase().contains("if it's a fox") && text.contains("on it"),
            "{text}"
        );
        s.cast(RETURN).target_object(id).pass_all();
        let returned = s.find(A, Battlefield, name).unwrap();
        assert_eq!(s.st.object(returned).counters_of(PlusOne), n);
        let entry=s.events.iter().position(|e|matches!(e,Event::ZoneChange{old,new,to:Battlefield,..} if *old==id&&*new==returned)).unwrap();
        let put = s
            .events
            .iter()
            .position(|e| matches!(e,Event::CountersPut{object,..} if *object==returned));
        assert_eq!(put.is_some_and(|i| i > entry), n > 0);
    }
}
#[test]
fn check_copiable_subtype_after_entry_in_both_directions() {
    for (name, model, n) in [
        ("Test Echo", "Test Snow Fox", 3),
        ("Test Winter Echo", "Test Frost Rat", 0),
    ] {
        let mut sc = scene();
        let id = sc.card(A, Graveyard, name);
        let to_copy = sc.card(B, Battlefield, model);
        let mut s = Script::new(sc.build());
        s.cast(RETURN).target_object(id).pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("copy", |_, o| *o == OptionDesc::Card { card: to_copy });
            let returned = g.find(A, Battlefield, name).unwrap();
            assert_eq!(chars(&g.st, returned).name, model);
            assert_eq!(g.st.object(returned).counters_of(PlusOne), n);
            assert_eq!(g.st.object(to_copy).counters_of(PlusOne), 0);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn the_spell_fizzles_for_a_missing_target_and_cannot_put_counters_on_an_exiled_card() {
    for replace in [false, true] {
        let mut sc = scene();
        let id = sc.card(A, Graveyard, "Test Snow Fox");
        if replace {
            sc.card(A, Battlefield, "Test Ice Warden");
        } else {
            sc.card(B, Hand, "Test Deep Frost");
        }
        let mut s = Script::new(sc.build());
        s.cast(RETURN).target_object(id);
        if !replace {
            s.pass()
                .cast("Test Deep Frost")
                .target_object(id)
                .pass_all();
        }
        s.pass_all();
        let out = s.find(A, Exile, "Test Snow Fox").unwrap();
        assert_eq!(s.st.object(out).counters_of(PlusOne), 0);
        assert_eq!(s.count(|e| matches!(e, Event::CountersPut { .. })), 0);
    }
}
#[test]
fn an_independent_follow_up_still_checks_the_permanent_that_entered() {
    for (name, replaced, expected) in [
        ("Test Frost Rat", false, false),
        ("Test Snow Fox", false, true),
        ("Test Snow Fox", true, false),
    ] {
        let mut sc = scene();
        let id = sc.card(A, Graveyard, name);
        if replaced {
            sc.card(B, Battlefield, "Test Ice Warden");
        }
        sc.card(A, Hand, "Test Den");
        let mut s = Script::new(sc.build());
        s.cast("Test Den").target_object(id).pass_all();
        assert_eq!(s.find(A, Battlefield, "Test Snow Cat").is_some(), expected);
    }
}
#[test]
fn reject_hidden_returns_other_references_and_multiple_cards() {
    for (from, to) in [
        ("Destination$ Battlefield", "Destination$ Hand"),
        (
            "ConditionDefined$ Targeted",
            "ConditionDefined$ ParentTarget",
        ),
        ("Creature.YouCtrl", "Creature.YouCtrl | TargetMax$ 2"),
        (
            "ConditionPresent$ Fox",
            "ConditionPresent$ Fox | ConditionCompare$ EQ0",
        ),
    ] {
        assert!(
            !forge_test_blockers(&SPELL.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

#[test]
fn animate_only_the_returned_vehicle() {
    let service = "Name:Test Wheel Works\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Artifact.YouOwn | SubAbility$ Move | SpellDescription$ Text.\nSVar:Move:DB$ Animate | Defined$ Targeted | ConditionDefined$ Targeted | ConditionPresent$ Vehicle | Types$ Artifact,Creature | Duration$ Permanent\nOracle:Text.";
    let cart = "Name:Test Ice Sled\nManaCost:2\nTypes:Artifact Vehicle\nPT:3/4\nOracle:";
    let wheel = "Name:Test Spare Wheel\nManaCost:1\nTypes:Artifact\nOracle:";
    for (name, vehicle) in [("Test Ice Sled", true), ("Test Spare Wheel", false)] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[service, cart, wheel], &[]),
            1447,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Island", 8);
        }
        sc.card(A, Hand, "Test Wheel Works");
        let id = sc.card(A, Graveyard, name);
        let other = sc.card(A, Battlefield, "Test Ice Sled");
        let mut s = Script::new(sc.build());
        s.cast("Test Wheel Works").target_object(id).pass_all();
        let sled = *s
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| id != other)
            .unwrap();
        let c = chars(&s.st, sled);
        assert_eq!(c.is(card_model::CardType::Creature), vehicle);
        assert_eq!(c.power, vehicle.then_some(3));
        assert!(!chars(&s.st, other).is(card_model::CardType::Creature));
    }
}
