//! D-780. An ability added by the copy effect is itself copiable.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Fleeting Mask";
const MASK: &str = "Name:Test Fleeting Mask\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\n\
K:ETBReplacement:Copy:Enter:Optional\n\
SVar:Enter:DB$ Clone | Choices$ Creature.Other | AddTypes$ Illusion | AddTriggers$ Break | AddSVars$ Cost,Targeting | SpellDescription$ Text.\n\
SVar:Break:Mode$ BecomesTarget | ValidTarget$ Card.Self | Execute$ Cost | TriggerDescription$ Text.\n\
SVar:Cost:DB$ Sacrifice\nSVar:Targeting:Dies\nOracle:Text.";
const GLASS: &str = "Name:Test Glass\nManaCost:0\nTypes:Creature Illusion\nPT:2/2\n\
K:ETBReplacement:Copy:Enter:Optional\nSVar:Enter:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Lasting Fox\nManaCost:1\nTypes:Creature Fox\nPT:3/4\nOracle:";
const TAP: &str = "Name:Test Sleepy Glow\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scenario() -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MASK, GLASS, FOX, TAP], &[]),
        780,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[NAME, "Test Glass", "Test Sleepy Glow", "Test Sleepy Glow"],
    );
    let fox = sc.card(B, Battlefield, "Test Lasting Fox");
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("Illusion")
            && text.contains("becomes the target")
            && text.contains("sacrifice"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    (s, fox)
}
fn choose(s: &mut Script, id: ObjectId) {
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn the_effect_attaches_to_the_copy_and_a_further_copy() {
    let (mut s, fox) = scenario();
    choose(&mut s, fox);
    let copy = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Glass").pass_all();
    choose(&mut s, copy);
    let further = s.find(A, Battlefield, "Test Glass").unwrap();
    for id in [copy, further] {
        let c = chars(&s.st, id);
        assert!(c.has_subtype("Illusion") && c.has_subtype("Fox"));
        assert_eq!(c.power, Some(3));
    }
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        for id in [copy, further] {
            game.cast("Test Sleepy Glow").target_object(id);
            assert_eq!(game.st.stack.len(), 2);
            game.pass_all();
            assert!(!game.st.still_there(id));
            assert!(game.st.still_there(fox));
            game.pass_all();
        }
        assert_eq!(game.count(|e| matches!(e, Event::Fizzled { .. })), 2);
        assert!(game.find(A, Graveyard, NAME).is_some());
        assert!(game.find(A, Graveyard, "Test Glass").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_declined_copy_never_gets_the_extra_trigger() {
    let (mut s, fox) = scenario();
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    let mask = s.find(A, Battlefield, NAME).unwrap();
    assert!(!chars(&s.st, mask).has_subtype("Illusion"));
    for id in [mask, fox] {
        s.cast("Test Sleepy Glow").target_object(id).pass_all();
        assert!(s.st.object(id).tapped);
    }
}
#[test]
fn unknown_or_inconsistent_support_variables_stay_blocked() {
    let good = MASK.replace("AddTypes$ Illusion | ", "");
    assert!(forge_test_blockers(&good).is_empty());
    for bad in [
        good.replace("Cost,Targeting", "Cost,Missing"),
        good.replace("AddTriggers$ Break", "AddTriggers$ None"),
        good.replace("AddTriggers$ Break | ", ""),
        good.replace("DB$ Sacrifice", "DB$ Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
// D-1266. CR 604.3a, 707.9a. The exception grants a copiable CDA.
const EVERY: &str = "Name:Test Hundred Masks\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\n\
 K:ETBReplacement:Copy:Face:Optional\n\
 SVar:Face:DB$ Clone | Choices$ Creature.Other | AddKeywords$ Changeling | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Sky School\nManaCost:2\nTypes:Enchantment\n\
 K:ETBReplacement:Other:Enroll:Mandatory:Battlefield:Creature.Bird+YouCtrl+Other\n\
 SVar:Enroll:DB$ PutCounter | ETB$ True | Defined$ ReplacedCard | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn changeling_applies_as_the_copy_enters_and_to_a_further_copy() {
    for accept in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[EVERY, WATCH, FOX, GLASS], &[]),
            1266,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 6);
        }
        sc.card(A, Battlefield, "Test Sky School");
        let fox = sc.card(B, Battlefield, "Test Lasting Fox");
        sc.cards(A, Hand, &["Test Hundred Masks", "Test Glass"]);
        let mut s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(A, Hand, "Test Hundred Masks").unwrap())).join(" ");
        assert!(text.contains("it has changeling"), "{text}");
        s.cast("Test Hundred Masks").pass_all();
        if accept {
            choose(&mut s, fox)
        } else {
            s.pick("copy nothing", |_, o| *o == OptionDesc::Decline);
        }
        let mask = s.find(A, Battlefield, "Test Hundred Masks").unwrap();
        s.cast("Test Glass").pass_all();
        choose(&mut s, mask);
        if !accept {
            // The original uncopied Mask still has its own entry choice.
            s.pick("copy nothing", |_, o| *o == OptionDesc::Decline);
        }
        let glass = s.find(A, Battlefield, "Test Glass").unwrap();
        for id in [mask, glass] {
            let c = chars(&s.st, id);
            assert_eq!(c.has(card_model::Keyword::Changeling), accept);
            assert_eq!(c.has_subtype("Bird"), accept);
            assert_eq!(c.has_subtype("Time Lord"), accept);
            assert!(!c.has_subtype("Treasure"));
            assert_eq!(
                s.st.object(id)
                    .counters_of(card_model::CounterKind::PlusOne),
                u32::from(accept)
            );
        }
        assert!(!chars(&s.st, fox).has_subtype("Bird"));
    }
}
#[test]
fn a_copy_exception_must_name_real_keywords() {
    for bad in [
        EVERY.replace("Changeling", "Changeling & Undefined"),
        EVERY.replace("AddKeywords", "PumpKeywords"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
