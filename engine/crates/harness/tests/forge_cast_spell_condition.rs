//! D-925. CR 205.3, 608.2b–c, 608.2h and 701.66.
use card_model::{CardType, CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ridge Trainer";
const TRAINER: &str = "Name:Test Ridge Trainer\nManaCost:0\nTypes:Creature Wizard\nPT:2/3\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Fetch | TriggerDescription$ Text.\n\
 SVar:Fetch:AB$ ChangeZone | Cost$ Discard<1/Card> | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Instant.YouOwn,Sorcery.YouOwn\n\
 T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | Execute$ Bend | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Bend:DB$ Earthbend | Num$ 1 | SubAbility$ More\n\
 SVar:More:DB$ PutCounter | Defined$ Targeted | CounterType$ P1P1 | ConditionDefined$ TriggeredCardLKICopy | ConditionPresent$ Lesson | CounterNum$ 1\nOracle:Text.";
const LESSON: &str = "Name:Test Ridge Study\nManaCost:0\nTypes:Sorcery Lesson\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test Ridge Ride\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Ridge Pause\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Ridge Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BONUS: &str = "Name:Test Ridge Boost\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ValidCounterType$ P1P1 | ReplaceWith$ Bonus | Description$ Text.\n\
 SVar:Bonus:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
 SVar:X:ReplaceCount$CounterNum/Plus.1\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TRAINER, LESSON, OTHER, STOP, TAKE, BONUS], &[]),
        925,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.card(p, Battlefield, "Forest");
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Ridge Study", "Test Ridge Ride"]);
    sc.cards(B, Hand, &["Test Ridge Pause", "Test Ridge Theft"]);
    sc
}
#[test]
fn a_single_land_target_and_a_separate_conditional_counter() {
    for (name, n) in [("Test Ridge Study", 2), ("Test Ridge Ride", 1)] {
        for bonus in [false, true] {
            let mut sc = scene();
            if bonus {
                sc.card(A, Battlefield, "Test Ridge Boost");
            }
            let mut s = Script::new(sc.build());
            let land = s.find(A, Battlefield, "Forest").unwrap();
            let mage = s.find(A, Battlefield, NAME).unwrap();
            let text = rules_text(s.st.card_def(mage)).join(" ");
            assert!(text.contains("Lesson"), "{text}");
            s.cast(name).pay();
            assert_eq!(
                s.options(),
                &[OptionDesc::Target {
                    target: Target::Object(land)
                }]
            );
            s.target_object(land).pass_all();
            assert!(chars(&s.st, land).is(CardType::Creature));
            assert_eq!(
                s.st.object(land).counters_of(CounterKind::PlusOne),
                if bonus { 2 * n } else { n }
            );
            assert_eq!(s.st.player(A).life, 40);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}
#[test]
fn a_countered_spell_still_supplies_its_type_after_saving() {
    for (name, n) in [("Test Ridge Study", 2), ("Test Ridge Ride", 1)] {
        let mut s = Script::new(scene().build());
        let land = s.find(A, Battlefield, "Forest").unwrap();
        s.cast(name).pay().target_object(land);
        let spell = s.st.stack[0].id;
        s.pass()
            .cast("Test Ridge Pause")
            .target_object(spell)
            .pay()
            .pass_all();
        assert!(s.find(A, Graveyard, name).is_some());
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            assert_eq!(g.st.player(A).life, 40);
            assert_eq!(g.st.object(land).counters_of(CounterKind::PlusOne), n);
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn illegal_land_prevents_both_instructions() {
    let mut s = Script::new(scene().build());
    let land = s.find(A, Battlefield, "Forest").unwrap();
    s.cast("Test Ridge Study")
        .pay()
        .target_object(land)
        .pass()
        .cast("Test Ridge Theft")
        .target_object(land)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(s.st.object(land).counters_of(CounterKind::PlusOne), 0);
    assert!(!chars(&s.st, land).is(CardType::Creature));
}
#[test]
fn reject_unprovided_or_unsupported_spell_information() {
    for card in [
        TRAINER.replace("TriggeredCardLKICopy", "TriggeredCard"),
        TRAINER.replace("TriggeredCardLKICopy", "TriggeredCardController"),
        TRAINER.replace("ConditionPresent$ Lesson", "ConditionPresent$ Card.YouCtrl"),
        TRAINER.replace("ConditionPresent$ Lesson", "ConditionPresent$ Card.cmcGE3"),
        TRAINER.replace("Defined$ Targeted", "Defined$ TriggeredCardLKICopy"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
