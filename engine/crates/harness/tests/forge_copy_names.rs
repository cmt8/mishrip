//! D-496. Copy exceptions survive a second copy and a saved game.
use card_model::{AbilityDef, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MASK:&str="Name:Test Mask
ManaCost:0
Types:Creature Shapeshifter
PT:1/1
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Copy | TriggerDescription$ Text.
SVar:Copy:DB$ Clone | ValidTgts$ Creature.Other+YouCtrl | TargetMin$ 0 | TargetMax$ 1 | NewName$ Test Mask | GainThisAbility$ True | AddSVars$ Copy,Put | SubAbility$ Put
SVar:Put:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1
Oracle:Copy up to one other target creature you control.";
const GLASS:&str="Name:Test Glass
ManaCost:0
Types:Creature Shapeshifter
PT:1/1
K:ETBReplacement:Copy:Pick:Optional
SVar:Pick:DB$ Clone | Choices$ Creature.Other | NewName$ Test Glass | AddAbilities$ Blink | AddSVars$ Go | SpellDescription$ Text.
SVar:Blink:AB$ DelayedTrigger | Cost$ 0 | Mode$ Phase | Phase$ End of Turn | Execute$ Go | SpellDescription$ Text.
SVar:Go:DB$ ChangeZone | Defined$ Self | Origin$ Battlefield | Destination$ Hand
Oracle:Text.";
const FOX: &str = "Name:Test Fox\nManaCost:0\nTypes:Creature Fox\nPT:3/4\nOracle:";
const TWICE: &str = "Name:Test Twice\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test Other\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | NewName$ Test Alias | SpellDescription$ Text.\nOracle:Create a copy named Test Alias.";
const END: &str = "Name:Test Removal\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MASK, GLASS, FOX, TWICE, OTHER, END], &[]),
        496,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Glass", "Test Twice", "Test Other", "Test Removal"],
    );
    let fox = sc.card(A, Battlefield, "Test Fox");
    (sc, fox)
}
fn token(s: &Script) -> ObjectId {
    *s.st
        .zones
        .battlefield
        .iter()
        .rev()
        .find(|&&id| s.st.object(id).is_token)
        .unwrap()
}
#[test]
fn named_entry_grants_a_copiable_ability_with_its_own_references() {
    let (sc, fox) = scene();
    let mut s = Script::new(sc.build());
    s.cast("Test Glass")
        .pass_all()
        .pick("as fox", |_, o| *o == OptionDesc::Card { card: fox });
    let glass = s.find(A, Battlefield, "Test Glass").unwrap();
    s.cast("Test Twice").target_object(glass).pass_all();
    let twice = token(&s);
    for id in [glass, twice] {
        let c = chars(&s.st, id);
        assert_eq!(c.name, "Test Glass");
        assert!(c.has_subtype("Fox"));
        assert!(
            c.abilities
                .iter()
                .any(|a| matches!(s.st.catalog.ability(*a), AbilityDef::Activated { .. }))
        );
    }
    s.cast("Test Other").target_object(twice).pass_all();
    assert_eq!(chars(&s.st, token(&s)).name, "Test Alias");
    assert_eq!(chars(&s.st, fox).name, "Test Fox");
}
fn combat() -> (Script, ObjectId, ObjectId) {
    let (mut sc, fox) = scene();
    let mask = sc.card(A, Battlefield, "Test Mask");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(mask)).join(" ");
    assert!(
        text.contains("its name is Test Mask") && text.contains("it has this ability"),
        "{text}"
    );
    s.pass_all();
    (s, mask, fox)
}
#[test]
fn retained_trigger_and_name_copy_but_the_counter_does_not() {
    let (mut s, mask, fox) = combat();
    s.target_object(fox);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        g.cast("Test Twice").target_object(mask).pass_all();
        for (id, power) in [(mask, 4), (token(g), 3)] {
            let c = chars(&g.st, id);
            assert!(c.has_subtype("Fox"));
            assert_eq!(c.name, "Test Mask");
            assert_eq!(c.power, Some(power));
            assert_eq!(c.abilities.len(), 1);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn zero_targets_differs_from_one_illegal_target() {
    let (mut s, mask, _) = combat();
    s.respond(engine_core::Response::Pick(vec![])).pass_all();
    assert_eq!(chars(&s.st, mask).power, Some(2));
    let (mut s, mask, fox) = combat();
    s.target_object(fox)
        .cast("Test Removal")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert_eq!(chars(&s.st, mask).power, Some(1));
}
#[test]
fn dynamic_names_unbound_references_and_redirected_copies_stay_blocked() {
    for bad in [
        MASK.replace("NewName$ Test Mask", "NewName$ ChosenName"),
        MASK.replace("Copy,Put", "Copy,Other"),
        MASK.replace("NewName$", "CloneTarget$ Targeted | NewName$"),
        GLASS.replace("AddSVars$ Go", "AddSVars$ Missing"),
        OTHER.replace("NewName$ Test Alias", "NewName$ Test"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const OPTIONAL:&str="Name:Test Summer Glass
ManaCost:0
Types:Creature Shapeshifter
PT:1/1
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other | TriggerZones$ Battlefield | Execute$ Mirror | TriggerDescription$ Whenever another creature enters, you may copy it until end of turn.
SVar:Mirror:DB$ Clone | Defined$ TriggeredCardLKICopy | NewName$ Test Summer Glass | Duration$ UntilEndOfTurn | Optional$ True
Oracle:Text.";
#[test]
fn a_temporary_copy_is_chosen_on_resolution_even_if_the_entrant_left() {
    for accept in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[OPTIONAL, FOX, END], &[]),
            620,
        );
        sc.turn(A, Step::PostcombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 6);
        }
        let source = sc.card(A, Battlefield, "Test Summer Glass");
        sc.cards(A, Hand, &["Test Fox", "Test Removal"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Fox").pass_all();
        let fox = s.find(A, Battlefield, "Test Fox").unwrap();
        s.cast("Test Removal")
            .target_object(fox)
            .pass_all()
            .pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick("copy?", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        assert_eq!(chars(&s.st, source).name, "Test Summer Glass");
        assert_eq!(chars(&s.st, source).has_subtype("Fox"), accept);
        let turn = s.st.turn.turn_number;
        s.pass_all().pass_all();
        assert_ne!(s.st.turn.turn_number, turn);
        assert_eq!(chars(&s.st, source).power, Some(1));
    }
    for bad in [
        OPTIONAL.replace("Optional$ True", "Optional$ Unknown"),
        OPTIONAL.replace("Optional$ True", "Optional$ True | CloneTarget$ Targeted"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1353. Which optional copy instruction applies is a resolution choice.
const DUNE:&str="Name:Test Dune Mirror
ManaCost:1
Types:Artifact
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Reflect | TriggerDescription$ Text.
SVar:Reflect:DB$ Clone | Optional$ True | GainThisAbility$ True | AddSVars$ Reflect | ValidTgts$ Artifact.Other,Enchantment.Other | TargetMin$ 0 | TargetMax$ 1 | ConditionCheckSVar$ Crowned | ConditionSVarCompare$ LT1 | SubAbility$ Reward
SVar:Reward:DB$ CopyPermanent | Optional$ True | Defined$ Targeted | ConditionCheckSVar$ Crowned | ConditionSVarCompare$ GE1
SVar:Crowned:Count$Monarch.1.0
Oracle:Choose up to one other target artifact or enchantment to copy.";
const CLAIM: &str = "Name:Test Dune Claim\nManaCost:0\nTypes:Instant\nA:SP$ BecomeMonarch | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const DUST: &str = "Name:Test Dune Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Dune Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const CLOUD: &str = "Name:Test Dune Cloud\nManaCost:3\nTypes:Enchantment\nOracle:";
fn dunes() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DUNE, CLOUD, CLAIM, DUST, ECHO, FOX], &[]),
        1353,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let source = sc.card(A, Battlefield, "Test Dune Mirror");
    let other = sc.card(B, Battlefield, "Test Dune Cloud");
    sc.card(B, Battlefield, "Test Fox");
    sc.cards(
        A,
        Hand,
        &["Test Dune Claim", "Test Dune Dust", "Test Dune Echo"],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("up to one other target artifact or enchantment")
            && text.contains("you are the monarch")
            && text.contains("except it has this ability"),
        "{text}"
    );
    s.pass_all();
    assert_eq!(s.options().len(), 1);
    (s, source, other)
}
#[test]
fn the_crown_is_checked_on_resolution_and_only_a_source_copy_retains_the_trigger() {
    for crowned in [false, true] {
        let (mut s, source, other) = dunes();
        s.target_object(other);
        if crowned {
            s.cast("Test Dune Claim").target_player(A).pass_all();
        }
        s.pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("copy", |_, o| *o == OptionDesc::Accept);
            if crowned {
                assert_eq!(chars(&g.st, source).name, "Test Dune Mirror");
            } else {
                assert_eq!(chars(&g.st, source).name, "Test Dune Cloud");
                assert_eq!(chars(&g.st, source).abilities.len(), 1);
                g.cast("Test Dune Echo").target_object(source).pass_all();
            }
            let copied = chars(&g.st, token(g));
            assert_eq!(copied.name, "Test Dune Cloud");
            assert_eq!(copied.controller, A);
            assert_eq!(copied.abilities.len(), usize::from(!crowned));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn only_the_token_instruction_works_without_the_source() {
    for crowned in [false, true] {
        let (mut s, source, other) = dunes();
        s.target_object(other);
        if crowned {
            s.cast("Test Dune Claim").target_player(A).pass_all();
        }
        s.cast("Test Dune Dust")
            .target_object(source)
            .pass_all()
            .pass_all();
        if crowned {
            s.pick("token", |_, o| *o == OptionDesc::Accept);
            assert_eq!(chars(&s.st, token(&s)).name, "Test Dune Cloud");
        }
        assert_eq!(s.kind(), engine_core::ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn skipping_the_target_does_not_offer_an_impossible_copy_and_an_illegal_target_fizzles() {
    let (mut s, _, _) = dunes();
    s.respond(engine_core::Response::Pick(vec![])).pass_all();
    assert_eq!(s.kind(), engine_core::ChoiceKind::Priority);
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 0);
    let (mut s, source, other) = dunes();
    s.target_object(other)
        .cast("Test Dune Dust")
        .target_object(other)
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert_eq!(chars(&s.st, source).name, "Test Dune Mirror");
    let (mut s, source, other) = dunes();
    s.target_object(other)
        .pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(chars(&s.st, source).name, "Test Dune Mirror");
    assert_eq!(s.st.zones.battlefield.len(), 3);
}
#[test]
fn require_complementary_tests_and_the_same_target() {
    for (old, new) in [
        ("GE1", "GT1"),
        ("LT1", "GE1"),
        ("Defined$ Targeted", "Defined$ Self"),
        ("AddSVars$ Reflect", "AddSVars$ Reward"),
        ("TargetMax$ 1", "TargetMax$ 2"),
        ("Monarch.1.0", "Monarch.0.1"),
    ] {
        let bad = DUNE.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
