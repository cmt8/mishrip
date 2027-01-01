//! CR 115.7. The controller chooses which occurrence changes to the source.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const COIL: &str = "Name:Test Coil\nManaCost:0\nTypes:Creature Rat\nPT:1/9\n\
    A:AB$ ChangeTargets | Cost$ T | TargetType$ Spell,Activated,Triggered | ValidTgts$ Card,Emblem | DefinedMagnet$ Self | ChangeSingleTarget$ True | SpellDescription$ Text.\nOracle:Change a target of target spell or ability to Test Coil.";
const PULL: &str = "Name:Test Pull\nManaCost:0\nTypes:Creature Rat\nPT:1/9\nK:Flash\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Shift | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Shift:DB$ ChangeTargets | TargetType$ Spell.numTargets EQ1 | TargetValidTargeting$ Creature.inRealZoneBattlefield | ValidTgts$ Card | DefinedMagnet$ Self\nOracle:Flash";
const WAVE: &str = "Name:Test Wave\nManaCost:0\nTypes:Creature Merfolk\nPT:1/9\nK:Flash\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Shift | OptionalDecider$ You | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Shift:DB$ ChangeTargets | TargetType$ Instant.singleTarget,Sorcery.singleTarget | ValidTgts$ Card | DefinedMagnet$ Self | ChangeSingleTarget$ True\nOracle:Flash";
const PAIR: &str = "Name:Test Pair\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SubAbility$ More | SpellDescription$ Text.\n\
    SVar:More:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 2\nOracle:Text.";
const SINGLE: &str = "Name:Test Point\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BLANK: &str = "Name:Test Mist\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WIPE: &str = "Name:Test Wipe\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ARROW: &str = "Name:Test Dart\nManaCost:0\nTypes:Creature Elf\nPT:1/9\n\
    A:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BOTH: &str = "Name:Test Net\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene(coil: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[coil, PULL, WAVE, PAIR, SINGLE, BLANK, WIPE, ARROW, BOTH],
            &[],
        ),
        378,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn targets(s: &Script) -> Vec<Target> {
    s.st.stack[0].all_targets().copied().collect()
}
fn top(s: &Script) -> ObjectId {
    s.st.stack.last().unwrap().id
}
#[test]
fn changing_one_of_two_occurrences_preserves_the_other_and_survives_saving() {
    let mut sc = scene(COIL);
    let coil = sc.card(A, Battlefield, "Test Coil");
    sc.card(A, Hand, "Test Pair");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(coil)).join(" ");
    assert!(
        words.contains("Change a target of target spell or ability to this creature"),
        "{words}"
    );
    s.cast("Test Pair").target_player(B).target_player(B);
    let id = top(&s);
    s.activate("Test Coil").target_object(id).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Redirect { object: id });
    assert_eq!(s.options().len(), 2);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick("second target", |_, o| {
        matches!(o, OptionDesc::RedirectSlot { slot: 1, .. })
    });
    assert_eq!(targets(&s), [Target::Player(B), Target::Object(coil)]);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 19);
}
#[test]
fn ability_can_be_redirected_unless_the_original_controller_faces_hexproof() {
    for hex in [false, true] {
        let text = if hex {
            COIL.replace("PT:1/9", "PT:1/9\nK:Hexproof")
                .replace("Oracle:Change", "Oracle:Hexproof. Change")
        } else {
            COIL.into()
        };
        let mut sc = scene(&text);
        let coil = sc.card(A, Battlefield, "Test Coil");
        sc.card(B, Battlefield, "Test Dart");
        let mut s = Script::new(sc.build());
        s.pass().activate("Test Dart").target_player(A).pass();
        let id = top(&s);
        s.activate("Test Coil").target_object(id).pass_all();
        assert_eq!(
            targets(&s),
            [if hex {
                Target::Player(A)
            } else {
                Target::Object(coil)
            }]
        );
    }
}
#[test]
fn any_spell_can_be_chosen_even_without_a_target_but_a_departure_stops_the_change() {
    for empty in [false, true] {
        let mut sc = scene(COIL);
        let coil = sc.card(A, Battlefield, "Test Coil");
        sc.cards(A, Hand, &["Test Wipe", "Test Point", "Test Mist"]);
        let mut s = Script::new(sc.build());
        if empty {
            s.cast("Test Mist");
        } else {
            s.cast("Test Point").target_player(B);
        }
        let id = top(&s);
        let old = targets(&s);
        s.activate("Test Coil").target_object(id);
        if !empty {
            s.cast("Test Wipe").target_object(coil).pass_all();
            assert!(s.find(A, Graveyard, "Test Coil").is_some());
        }
        s.pass_all();
        assert_eq!(targets(&s), old);
    }
}
#[test]
fn one_instance_of_target_cannot_select_the_same_object_twice() {
    let mut sc = scene(COIL);
    let coil = sc.card(A, Battlefield, "Test Coil");
    let dart = sc.card(A, Battlefield, "Test Dart");
    sc.card(A, Hand, "Test Net");
    let mut s = Script::new(sc.build());
    s.cast("Test Net").target_object(coil).target_object(dart);
    let id = top(&s);
    s.activate("Test Coil").target_object(id).pass_all();
    assert_eq!(targets(&s), [Target::Object(coil), Target::Object(dart)]);
}
#[test]
fn repeated_creature_is_one_distinct_target_but_two_target_choices() {
    for name in ["Test Pull", "Test Wave"] {
        let mut sc = scene(COIL);
        let dart = sc.card(A, Battlefield, "Test Dart");
        sc.cards(A, Hand, &["Test Pair", name]);
        let mut s = Script::new(sc.build());
        s.cast("Test Pair").target_object(dart).target_object(dart);
        let id = top(&s);
        s.cast(name).pass_all();
        let source = s.find(A, Battlefield, name).unwrap();
        if name == "Test Pull" {
            s.target_object(id).pass_all();
            assert_eq!(targets(&s), [Target::Object(source); 2]);
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.stack.len(), 1);
            assert_eq!(targets(&s), [Target::Object(dart); 2]);
        }
    }
}
#[test]
fn optional_change_of_the_one_instant_target_can_be_declined() {
    for change in [true, false] {
        let mut sc = scene(COIL);
        sc.cards(A, Hand, &["Test Point", "Test Wave"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Point").target_player(B);
        let id = top(&s);
        s.cast("Test Wave").pass_all().target_object(id).pass_all();
        let wave = s.find(A, Battlefield, "Test Wave").unwrap();
        let text = rules_text(s.st.card_def(wave)).join(" ");
        assert!(
            text.contains(
                "change the target of target instant or sorcery spell with a single target"
            ),
            "{text}"
        );
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        s.pick("whether to change", |_, o| {
            *o == if change {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        assert_eq!(
            targets(&s),
            [if change {
                Target::Object(wave)
            } else {
                Target::Player(B)
            }]
        );
    }
}
#[test]
fn unsupported_magnets_costs_and_restrictions_fail_closed() {
    for text in [
        COIL.replace("DefinedMagnet$ Self", "DefinedMagnet$ Enchanted"),
        WAVE.replace("ChangeSingleTarget$ True", "ChangeSingleTarget$ False"),
        PULL.replace("Creature.inRealZoneBattlefield", "Permanent"),
        COIL.replace(
            "DefinedMagnet$ Self",
            "DefinedMagnet$ Self | Optional$ True",
        ),
        WAVE.replace("Instant.singleTarget", "Activated.singleTarget"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
