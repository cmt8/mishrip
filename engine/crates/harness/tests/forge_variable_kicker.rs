//! D-1028. See docs/rules-notes/d1028-variable-kicker.md.
use card_model::{OptionalCostKind::Kicker, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ROC:&str="Name:Test Harbor Roc
ManaCost:U
Types:Creature Bird
PT:1/3
K:Kicker:XMin1 X
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+kicked | Execute$ Take | TriggerDescription$ Text.
SVar:Take:DB$ GainControl | ValidTgts$ Artifact.cmcLEX | SubAbility$ Wear
SVar:Wear:DB$ Attach | Object$ ParentTarget | Defined$ TriggeredCardLKICopy | ConditionDefined$ ParentTarget | ConditionPresent$ Card.Equipment | ConditionCompare$ GE1
SVar:X:Count$xPaid
Oracle:Text.";
const HOUND:&str="Name:Test Harbor Hound
ManaCost:U
Types:Creature Dog
PT:1/2
K:Kicker:X 1
T:Mode$ ChangesZone | ValidCard$ Card.Self+kicked | Origin$ Any | Destination$ Battlefield | Execute$ Gain | TriggerDescription$ Text.
SVar:Gain:DB$ GainLife | LifeAmount$ X
SVar:X:Count$xPaid
Oracle:Text.";
const PIN: &str =
    "Name:Test Brass Pin\nManaCost:2\nTypes:Artifact Equipment\nK:Equip:3\nOracle:Text.";
const KEY: &str = "Name:Test Brass Key\nManaCost:1\nTypes:Artifact\nOracle:";
const RETURN: &str = "Name:Test Quick Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Quick Delivery\nManaCost:0\nTypes:Instant\n\
    A:SP$ Draw | NumCards$ 1 | SubAbility$ Free | SpellDescription$ Text.\n\
    SVar:Free:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\nOracle:Text.";

const COPY: &str = "Name:Test Harbor Twin\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";

fn scene(mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ROC, HOUND, PIN, KEY, RETURN, FREE, COPY], &[]),
        1028,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.cards(A, Battlefield, &vec!["Island"; mana]);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn kick(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Kicker));
    s.pick("kick", |_, o| matches!(o, OptionDesc::PayCost { .. }));
}

#[test]
fn preview_and_actual_payment_agree_on_the_positive_minimum() {
    for n in 1..=3 {
        let mut sc = scene(n);
        let card = sc.card(A, Hand, "Test Harbor Roc");
        sc.card(B, Battlefield, "Test Brass Key");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(card)).join(" ");
        assert!(text.contains("Kicker {X}. X can't be 0."), "{text}");
        s.cast("Test Harbor Roc");
        if n == 1 {
            s.pay().pass_all();
            assert!(s.st.stack.is_empty());
        } else if n == 2 {
            s.pick("decline", |_, o| *o == OptionDesc::Decline)
                .pay()
                .pass_all();
            assert!(s.st.stack.is_empty());
        } else {
            kick(&mut s);
            assert_eq!(s.decision().prim, Primitive::PickNumber { min: 1, max: 2 });
            let before = s.st.state_hash();
            assert!(engine_core::step(&mut s.st, Response::Number(0)).is_err());
            assert_eq!(before, s.st.state_hash());
            s.x(1).pay().pass_all().target("Test Brass Key").pass_all();
            assert_eq!(s.count(|e| matches!(e, Event::Tapped { .. })), 2);
        }
    }
}

#[test]
fn own_and_opposing_equipment_attach_only_if_the_source_is_still_present() {
    for (holder, leave) in [(A, false), (B, false), (B, true)] {
        let mut sc = scene(3);
        sc.cards(A, Hand, &["Test Harbor Roc", "Test Quick Recall"]);
        let pin = sc.card(holder, Battlefield, "Test Brass Pin");
        let old = sc.card(B, Battlefield, "Test Harbor Hound");
        sc.attach(pin, old);
        let mut s = Script::new(sc.build());
        s.cast("Test Harbor Roc");
        kick(&mut s);
        s.x(2).pay().pass_all().target_object(pin);
        let roc = s.find(A, Battlefield, "Test Harbor Roc").unwrap();
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        if leave {
            s.cast("Test Quick Recall")
                .target_object(roc)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(chars(&s.st, pin).controller, A);
        assert_eq!(
            s.st.object(pin).attached_to,
            Some(if leave { old } else { roc })
        );
        if !leave {
            s.cast("Test Quick Recall")
                .target_object(roc)
                .pay()
                .pass_all();
            assert_eq!(chars(&s.st, pin).controller, A);
        }
    }
}

#[test]
fn the_ceiling_filters_targets_and_the_mandatory_trigger_can_have_none() {
    for (key, leave) in [(false, false), (true, false), (true, true)] {
        let mut sc = scene(2);
        sc.cards(A, Hand, &["Test Harbor Roc", "Test Quick Recall"]);
        let pin = sc.card(B, Battlefield, "Test Brass Pin");
        let cheap = key.then(|| sc.card(B, Battlefield, "Test Brass Key"));
        let mut s = Script::new(sc.build());
        s.cast("Test Harbor Roc");
        kick(&mut s);
        s.x(1).pay().pass_all();
        assert!(
            !s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(id)} if *id==pin))
        );
        if let Some(id) = cheap {
            s.target_object(id);
            if leave {
                s.cast("Test Quick Recall")
                    .target_object(id)
                    .pay()
                    .pass_all();
            }
            s.pass_all();
            if leave {
                assert!(s.find(B, Hand, "Test Brass Key").is_some());
            } else {
                assert_eq!(chars(&s.st, id).controller, A);
                assert!(s.st.object(id).attached_to.is_none());
            }
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(chars(&s.st, pin).controller, B);
    }
}

#[test]
fn a_free_cast_keeps_variable_and_fixed_parts_of_the_kicker_only() {
    for x in [0, 2] {
        let mut sc = scene(3);
        sc.cards(A, Hand, &["Test Harbor Hound", "Test Quick Delivery"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Quick Delivery")
            .pay()
            .pass_all()
            .pick("free", |_, o| matches!(o, OptionDesc::Card { .. }));
        kick(&mut s);
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
        s.x(x).pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Tapped { .. })),
            1 + x as usize
        );
        assert_eq!(s.st.player(A).life, 40 + x as i32);
    }
}

#[test]
fn a_spell_copy_inherits_the_kicker_and_its_x() {
    let mut sc = scene(5);
    sc.cards(A, Hand, &["Test Harbor Hound", "Test Harbor Twin"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Harbor Hound");
    kick(&mut s);
    s.x(3)
        .pay()
        .cast("Test Harbor Twin")
        .target("Test Harbor Hound")
        .pay()
        .pass_all();
    for expected in [43, 46] {
        s.pass_all().pass_all();
        assert_eq!(s.st.player(A).life, expected);
    }
}

#[test]
fn a_hidden_entry_description_still_creates_x_tokens() {
    let breed = HOUND.replace("Kicker:X 1", "Kicker:X").replace(
        "GainLife | LifeAmount$ X",
        "Token | TokenAmount$ X | TokenScript$ test_pup | TokenOwner$ You | Secondary$ True",
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[&breed],
            &[(
                "test_pup",
                "Name:Test Pup\nManaCost:no cost\nTypes:Creature Dog\nPT:1/1\nOracle:",
            )],
        ),
        1028,
    );
    for p in [A, B] {
        sc.library(p, "Island", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.card(A, Hand, "Test Harbor Hound");
    let mut s = Script::new(sc.build());
    s.cast("Test Harbor Hound");
    kick(&mut s);
    s.x(3).pay().pass_all().pass_all();
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Test Pup")
            .count(),
        3
    );
}

#[test]
fn reject_multiple_prices_unrelated_triggers_and_unlinked_x() {
    for bad in [
        ROC.replace("ManaCost:U", "ManaCost:X U"),
        ROC.replace("XMin1 X", "X Sac<1/Land>"),
        ROC.replace("XMin1 X", "XMin1 XMin1 X"),
        ROC.replace("Count$xPaid", "Count$Valid Land.YouCtrl"),
        ROC.replace("Card.Self+kicked", "Creature.Other"),
        HOUND.replace("Kicker:", "Multikicker:"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
