//! D-369. Invented games. See docs/rules-notes/d369-entry-mana.md.
use card_model::CounterKind::PlusOne;
use engine_core::mana::ManaType::{Blue, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Command, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PALACE: &str = "Name:Test Garden Stone\nManaCost:no cost\nTypes:Land\n\
    A:AB$ Mana | Cost$ 1 T | Produced$ Combo ColorIdentity | AddsCounters$ Card.YouOwn+IsCommander_P1P1_N | SpellDescription$ Text.\n\
    SVar:N:Count$CommanderCastFromCommandZone\nOracle:Text.";
const LAB: &str = "Name:Test Garden Lab\nManaCost:1\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ T | Produced$ Any | AddsCounters$ Card.Creature_P1P1_1 | SpellDescription$ Text.\nOracle:Text.";
const RAT: &str =
    "Name:Test Rodent\nManaCost:G\nTypes:Legendary Creature Rat\nPT:1/2\nOracle:Text.";
const WIZ: &str =
    "Name:Test Scribe\nManaCost:U G\nTypes:Legendary Creature Human Wizard\nPT:1/1\nOracle:Text.";
const KILL: &str = "Name:Test Garden Curse\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const RECALL: &str = "Name:Test Garden Wind\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Garden Sun\nManaCost:1\nTypes:Enchantment\n\
    R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\n\
    SVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\nSVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const MIRROR: &str = "Name:Test Garden Echo\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";

fn setup(lab: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PALACE, lab, RAT, WIZ, KILL, RECALL, DOUBLE, MIRROR], &[]),
        369,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn counters(s: &Script, name: &str) -> u32 {
    s.st.object(s.find(A, Battlefield, name).unwrap())
        .counters_of(PlusOne)
}

#[test]
fn cr_903_8_counts_this_cast_and_each_commanders_own_previous_casts() {
    let mut sc = setup(LAB);
    sc.commander(A, Command, "Test Rodent");
    sc.commander(A, Command, "Test Scribe");
    sc.cards(A, Battlefield, &["Forest"; 7]);
    sc.cards(A, Battlefield, &["Test Garden Stone"; 3]);
    sc.card(A, Hand, "Test Garden Curse");
    let mut s = Script::new(sc.build());
    for n in 1..=2 {
        s.tap("Forest", Green)
            .tap("Test Garden Stone", Green)
            .pay()
            .cast("Test Rodent")
            .pay()
            .pass_all();
        assert_eq!(counters(&s, "Test Rodent"), n);
        if n == 1 {
            s.cast("Test Garden Curse").target("Test Rodent").pass_all();
            assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
            s.pick("return", |_, o| *o == OptionDesc::Accept);
        }
    }
    s.tap("Forest", Green)
        .tap("Test Garden Stone", Blue)
        .pay()
        .cast("Test Scribe")
        .pay()
        .pass_all();
    assert_eq!(counters(&s, "Test Scribe"), 1);
}

#[test]
fn cr_903_3_casting_a_commander_from_hand_keeps_the_count() {
    for command in [false, true] {
        let mut sc = setup(LAB);
        sc.commander(A, if command { Command } else { Hand }, "Test Rodent");
        sc.cards(A, Battlefield, &["Forest", "Forest", "Test Garden Stone"]);
        sc.card(A, Hand, "Test Garden Wind");
        let mut s = Script::new(sc.build());
        if command {
            s.cast("Test Rodent").tap("Forest", Green).pass_all();
            s.cast("Test Garden Wind").target("Test Rodent").pass_all();
            s.pick("keep in hand", |_, o| *o == OptionDesc::Decline);
        }
        s.tap("Forest", Green)
            .tap("Test Garden Stone", Green)
            .pay()
            .cast("Test Rodent")
            .pay()
            .pass_all();
        assert_eq!(counters(&s, "Test Rodent"), u32::from(command));
    }
}

#[test]
fn cr_106_6_spending_only_one_of_two_units_is_a_public_choice_of_sources() {
    for lab in [false, true] {
        let mut sc = setup(LAB);
        sc.cards(A, Battlefield, &["Test Garden Lab", "Forest"]);
        sc.card(A, Hand, "Test Rodent");
        let mut s = Script::new(sc.build());
        s.tap("Test Garden Lab", Green)
            .tap("Forest", Green)
            .cast("Test Rodent");
        assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Green });
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Allocate(if lab {
                vec![0, 1]
            } else {
                vec![1, 0]
            }));
            assert_eq!(player_view(&g.st, B).lasting.len(), usize::from(lab));
            g.pass_all();
            assert_eq!(counters(g, "Test Rodent"), u32::from(lab));
            assert!(player_view(&g.st, B).lasting.is_empty());
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}

#[test]
fn cr_616_1_can_double_between_two_mana_replacements() {
    for early in [true, false] {
        let mut sc = setup(LAB);
        sc.cards(
            A,
            Battlefield,
            &["Test Garden Lab", "Test Garden Lab", "Test Garden Sun"],
        );
        sc.card(A, Hand, "Test Scribe");
        let mut s = Script::new(sc.build());
        s.cast("Test Scribe")
            .tap("Test Garden Lab", Blue)
            .tap("Test Garden Lab", Green)
            .pass_all();
        s.pick("first", |_, o| matches!(o, OptionDesc::Lasting { .. }));
        s.pick("next", |_, o| {
            if early {
                matches!(o, OptionDesc::Replacement { .. })
            } else {
                matches!(o, OptionDesc::Lasting { .. })
            }
        });
        assert_eq!(counters(&s, "Test Scribe"), if early { 3 } else { 4 });
    }
}

#[test]
fn cr_707_10_copy_has_no_entry_effect_and_removing_the_source_changes_nothing() {
    let mut sc = setup(LAB);
    sc.card(A, Battlefield, "Test Garden Lab");
    sc.cards(
        A,
        Hand,
        &["Test Rodent", "Test Garden Curse", "Test Garden Echo"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Rodent")
        .pay()
        .cast("Test Garden Curse")
        .target("Test Garden Lab")
        .pass_all();
    s.cast("Test Garden Echo")
        .target("Test Rodent")
        .pass_all()
        .pass_all()
        .pass_all();
    let mut rats = 0;
    for id in &s.st.zones.battlefield {
        if s.name(*id) == "Test Rodent" {
            let o = s.st.object(*id);
            assert_eq!(o.counters_of(PlusOne), u32::from(!o.is_token));
            rats += 1;
        }
    }
    assert_eq!(rats, 2);
}

#[test]
fn cr_106_6_match_the_spell_at_payment() {
    for (filter, rat) in [
        ("Creature.nonHuman", true),
        ("Card.Creature+MultiColor", false),
    ] {
        for name in ["Test Rodent", "Test Scribe"] {
            let mut sc = setup(&LAB.replace("Card.Creature", filter));
            sc.cards(A, Battlefield, &["Test Garden Lab", "Island"]);
            sc.card(A, Hand, name);
            let mut s = Script::new(sc.build());
            s.cast(name).tap("Test Garden Lab", Green).pay().pass_all();
            assert_eq!(
                counters(&s, name),
                u32::from((name == "Test Rodent") == rat)
            );
        }
    }
}

#[test]
fn reject_unknown_counts_or_filters() {
    for bad in [
        LAB.replace("_P1P1_1", "_P1P1_X"),
        LAB.replace("_P1P1_1", "_M1M1_1"),
        LAB.replace("Card.Creature", "Card"),
        PALACE.replace("YouOwn+", ""),
        PALACE.replace("Count$CommanderCastFromCommandZone", "Count$CommanderCast"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
