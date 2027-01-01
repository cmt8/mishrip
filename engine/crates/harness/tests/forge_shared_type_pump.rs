//! D-1428. See docs/rules-notes/d1428-shared-type-pump.md.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GIFT: &str = "Name:Test Reed Gift\nManaCost:1\nTypes:Legendary Enchantment Background\n\
 S:Mode$ Continuous | Affected$ Creature.IsCommander+YouOwn | AddTrigger$ Rouse | Description$ Text.\n\
 SVar:Rouse:Mode$ Taps | ValidCard$ Card.Self | Execute$ Join | TriggerDescription$ Text.\n\
 SVar:Join:DB$ PumpAll | ValidCards$ Card.Self,Creature.sharesCreatureTypeWith+Other+YouCtrl | KW$ Undying | NumAtt$ +3\nOracle:Text.";
const GUIDE: &str =
    "Name:Test Reed Guide\nManaCost:1\nTypes:Legendary Creature Elf Wizard\nPT:2/2\nOracle:";
const ELF: &str = "Name:Test Reed Elf\nManaCost:0\nTypes:Creature Elf\nPT:1/1\nOracle:";
const CAT: &str = "Name:Test Reed Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/1\nOracle:";
const SHIFT: &str = "Name:Test Reed Mimic\nManaCost:1\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const SONG: &str = "Name:Test Reed Song\nManaCost:2\nTypes:Kindred Enchantment Elf\nOracle:Text.";
const TAP: &str = "Name:Test Reed Hush\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Reed Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Reed Burn\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene(typeless: bool) -> (Scenario, ObjectId) {
    let guide = if typeless {
        GUIDE.replace(" Elf Wizard", "")
    } else {
        GUIDE.to_owned()
    };
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GIFT, &guide, ELF, CAT, SHIFT, SONG, TAP, TAKE, KILL], &[]),
        1428,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Reed Gift");
    let id = sc.commander(A, Battlefield, "Test Reed Guide");
    sc.cards(
        A,
        Hand,
        &["Test Reed Hush", "Test Reed Burn", "Test Reed Burn"],
    );
    sc.card(B, Hand, "Test Reed Borrow");
    (sc, id)
}

fn start(sc: Scenario, guide: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    let gift = s.find(A, Battlefield, "Test Reed Gift").unwrap();
    let text = rules_text(s.st.card_def(gift)).join(" ");
    assert!(
        text.contains("share a creature type with it") && text.contains("+3/+0"),
        "{text}"
    );
    s.cast("Test Reed Hush")
        .target_object(guide)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s
}

#[test]
fn locks_group_then_grants_a_real_dies_trigger() {
    let (mut sc, guide) = scene(false);
    let elf = sc.card(A, Battlefield, "Test Reed Elf");
    let cat = sc.card(A, Battlefield, "Test Reed Cat");
    let foe = sc.card(B, Battlefield, "Test Reed Elf");
    let song = sc.card(A, Battlefield, "Test Reed Song");
    let mimic = sc.card(A, Battlefield, "Test Reed Mimic");
    sc.counters(mimic, PlusOne, 1);
    let mut s = start(sc, guide);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        for (id, p) in [(guide, 5), (elf, 4), (mimic, 5), (foe, 1), (cat, 1)] {
            assert_eq!(chars(&g.st, id).power, Some(p));
        }
        g.cast("Test Reed Burn")
            .target_object(song)
            .pay()
            .pass_all();
        assert!(g.st.stack.is_empty(), "kindred noncreature");
        g.cast("Test Reed Burn").target_object(elf).pay().pass_all();
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        let new = g.find(A, Battlefield, "Test Reed Elf").unwrap();
        assert_ne!(new, elf);
        assert_eq!(g.st.object(new).counters_of(PlusOne), 1);
        assert_eq!(chars(&g.st, new).power, Some(2));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_typeless_source_includes_itself_but_not_even_a_changeling() {
    let (mut sc, guide) = scene(true);
    let mimic = sc.card(A, Battlefield, "Test Reed Mimic");
    let mut s = start(sc, guide);
    s.pass_all();
    assert_eq!(chars(&s.st, guide).power, Some(5));
    assert_eq!(chars(&s.st, mimic).power, Some(1));
}

#[test]
fn keep_the_trigger_controller_and_include_the_source_after_theft_or_use_its_last_types() {
    for stolen in [false, true] {
        let (mut sc, guide) = scene(false);
        let elf = sc.card(A, Battlefield, "Test Reed Elf");
        let foe = sc.card(B, Battlefield, "Test Reed Elf");
        sc.counters(elf, PlusOne, 1);
        let mut s = start(sc, guide);
        if stolen {
            s.pass()
                .cast("Test Reed Borrow")
                .target_object(guide)
                .pay()
                .pass_all();
            assert_eq!(chars(&s.st, guide).controller, B);
        } else {
            s.cast("Test Reed Burn")
                .target_object(guide)
                .pay()
                .pass_all();
            assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
            s.pick("command", |_, o| *o == OptionDesc::Accept);
        }
        s.pass_all();
        if stolen {
            assert_eq!(chars(&s.st, guide).power, Some(5));
        }
        assert_eq!(chars(&s.st, elf).power, Some(5));
        assert_eq!(chars(&s.st, foe).power, Some(1));
        s.cast("Test Reed Burn").target_object(elf).pay().pass_all();
        assert!(s.st.stack.is_empty(), "preexisting +1/+1 counter");
    }
}

#[test]
fn a_different_filter_or_unsupported_rule_does_not_gain_this_behavior() {
    for bad in [
        GIFT.replace(
            "Card.Self,Creature.sharesCreatureTypeWith+Other",
            "Card.sharesCreatureTypeWith",
        ),
        GIFT.replace("YouCtrl", "OppCtrl"),
        GIFT.replace("Undying", "HIDDEN CARDNAME can't block."),
        GIFT.replace("NumAtt$ +3", "NumAtt$ +3 | Duration$ Permanent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
