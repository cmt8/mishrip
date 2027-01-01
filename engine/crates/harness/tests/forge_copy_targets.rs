//! D-376. Distinct kinds of stack objects and ability source types.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MIRROR: &str = "Name:Test Mixed Glass\nManaCost:0\nTypes:Instant\nK:Spree\n\
 A:SP$ Charm | Choices$ Copy,Change | MinCharmNum$ 1 | CharmNum$ 2\n\
 SVar:Copy:DB$ CopySpellAbility | ModeCost$ 1 | TargetType$ Activated,Triggered,Instant,Sorcery | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\n\
 SVar:Change:DB$ ChangeTargets | ModeCost$ 1 | TargetType$ SpellAbility.singleTarget | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy the target spell or ability. You may choose new targets for the copy.";
const FORK: &str = "Name:Test Narrow Glass\nManaCost:0\nTypes:Artifact\n\
 A:AB$ CopySpellAbility | Cost$ T | TargetType$ Activated.YouCtrl,Triggered.YouCtrl | ValidTgts$ Enchantment | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target ability you control from an enchantment source. You may choose new targets for the copy.";
const QUIET: &str = "Name:Test Quiet Glass\nManaCost:0\nTypes:Artifact\n\
 A:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Instant.YouCtrl,Sorcery.YouCtrl | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell you control. You may choose new targets for the copy.";
const DAWN: &str = "Name:Test Early Dawn\nManaCost:0\nTypes:Enchantment\n\
 A:AB$ GainLife | Cost$ T | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DUSK: &str = "Name:Test Late Dusk\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const STONE: &str = "Name:Test Wet Stone\nManaCost:0\nTypes:Artifact\n\
 A:AB$ GainLife | Cost$ T | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CHILL: &str = "Name:Test Chill\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 2 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const GLOW: &str = "Name:Test Glow\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WASH: &str = "Name:Test Wash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[MIRROR, FORK, QUIET, DAWN, DUSK, STONE, CHILL, GLOW, WASH],
            &[],
        ),
        376,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Island");
    sc.card(A, Hand, "Test Mixed Glass");
    sc
}
fn copy(s: &mut Script, id: ObjectId) {
    s.cast("Test Mixed Glass");
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    s.pick(
        "copy only",
        |_, o| matches!(o,OptionDesc::Spree{modes,..} if modes.as_slice()==[0]),
    )
    .target_object(id)
    .pay()
    .pass_all();
}
fn can_echo(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id))
}
#[test]
fn an_instant_copy_can_change_its_target_without_changing_the_original() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Chill");
    let mut s = Script::new(sc.build());
    let copy_card = s.find(A, Hand, "Test Mixed Glass").unwrap();
    let text = rules_text(s.st.card_def(copy_card)).join(" ");
    assert!(
        text.contains("instant spell, sorcery spell, activated ability, or triggered ability"),
        "{text}"
    );
    s.cast("Test Chill").target_player(A);
    let original = s.st.stack.last().unwrap().id;
    copy(&mut s, original);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.target_player(B).pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (20, 18));
    s.pass_all();
    assert_eq!(s.st.player(A).life, 18);
}
#[test]
fn both_kinds_of_ability_and_a_sorcery_are_eligible_but_a_permanent_spell_is_not() {
    for name in ["Test Early Dawn", "Test Late Dusk", "Test Glow"] {
        let mut sc = scene();
        sc.card(A, Hand, name);
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast("Test Mixed Glass"));
        s.cast(name);
        if name != "Test Glow" {
            assert!(!s.can_cast("Test Mixed Glass"));
            s.pass_all();
            if name == "Test Early Dawn" {
                s.activate(name);
            }
        }
        let original = s.st.stack.last().unwrap().id;
        copy(&mut s, original);
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all().pass_all();
        assert_eq!(s.st.player(A).life, 24);
    }
}
#[test]
fn a_source_type_and_ability_controller_are_independent_requirements() {
    for (owner, name) in [
        (A, "Test Early Dawn"),
        (B, "Test Early Dawn"),
        (A, "Test Wet Stone"),
    ] {
        let mut sc = scene();
        let echo = sc.card(A, Battlefield, "Test Narrow Glass");
        sc.card(owner, Battlefield, name);
        let mut s = Script::new(sc.build());
        if owner == B {
            s.pass();
        }
        s.activate(name);
        if owner == B {
            s.pass();
        }
        assert_eq!(s.who(), A);
        assert_eq!(can_echo(&s, echo), owner == A && name == "Test Early Dawn");
    }
}
#[test]
fn a_departed_enchantment_supplies_its_last_known_type_for_both_checks() {
    for before in [false, true] {
        let mut sc = scene();
        let echo = sc.card(A, Battlefield, "Test Narrow Glass");
        let source = sc.card(A, Battlefield, "Test Early Dawn");
        sc.card(A, Hand, "Test Wash");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(echo)).join(" ");
        assert!(
            text.contains("you control from an enchantment source"),
            "{text}"
        );
        s.activate("Test Early Dawn");
        let ability = s.st.stack.last().unwrap().id;
        if before {
            s.cast("Test Wash").target_object(source).pass_all();
        }
        assert!(can_echo(&s, echo));
        s.activate("Test Narrow Glass").target_object(ability);
        if !before {
            s.cast("Test Wash").target_object(source).pass_all();
        }
        assert!(s.find(A, Graveyard, "Test Early Dawn").is_some());
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all().pass_all().pass_all();
        assert_eq!(s.st.player(A).life, 24);
    }
}
#[test]
fn only_the_listed_stack_target_forms_are_accepted() {
    for (src, from, to) in [
        (
            MIRROR,
            "Triggered,Instant,Sorcery",
            "Triggered,Creature,Sorcery",
        ),
        (
            MIRROR,
            "Activated,Triggered,Instant",
            "Activated.YouCtrl,Triggered,Instant",
        ),
        (FORK, "Activated.YouCtrl", "Activated"),
        (FORK, "ValidTgts$ Enchantment", "ValidTgts$ Artifact.Other"),
        (
            FORK,
            "ValidTgts$ Enchantment",
            "ValidTgts$ Enchantment | TargetValidTargeting$ You",
        ),
    ] {
        assert!(
            !forge_test_blockers(&src.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

#[test]
fn spell_only_targets_without_an_explicit_type_keep_the_controller_restriction() {
    for owner in [A, B] {
        let mut sc = scene();
        let echo = sc.card(A, Battlefield, "Test Quiet Glass");
        sc.card(owner, Hand, "Test Chill");
        let mut s = Script::new(sc.build());
        if owner == B {
            s.pass();
        }
        s.cast("Test Chill").target_player(A);
        if owner == B {
            s.pass();
        }
        assert_eq!(can_echo(&s, echo), owner == A);
    }
}
#[test]
fn mixed_target_accepts_an_opponents_ability_but_the_spell_filter_does_not() {
    let mut sc = scene();
    let echo = sc.card(A, Battlefield, "Test Quiet Glass");
    sc.card(B, Battlefield, "Test Early Dawn");
    let mut s = Script::new(sc.build());
    s.pass().activate("Test Early Dawn").pass();
    let id = s.st.stack.last().unwrap().id;
    assert!(!can_echo(&s, echo));
    copy(&mut s, id);
    s.pass_all().pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (22, 22));
}

// D-625. One copy-producing event can make several copies. Changing
// targets on the additional ones is an independent permission.
const PRISM:&str="Name:Test Faceted Prism
ManaCost:2
Types:Artifact
R:Event$ CopySpell | ValidPlayer$ You | ActiveZones$ Battlefield | ValidSpell$ Spell | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceEffect | VarName$ Amount | VarValue$ PlusOne
SVar:PlusOne:ReplaceCount$Amount/Plus.1
A:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Instant.YouCtrl,Sorcery.YouCtrl | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.
Oracle:If you would copy a spell one or more times, instead copy it that many times plus an additional time. You may choose new targets for the additional copy.\\n{T}: Copy target instant or sorcery spell you control. You may choose new targets for the copy.";
const REPEAT: &str = "Name:Test Twin Glass\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | Amount$ 2 | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell twice.";
const SILENCE: &str = "Name:Test Dim Glass\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Permanent | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
fn prism_scene(n: usize, effect: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[PRISM, effect, SILENCE, STONE, CHILL, GLOW, MIRROR], &[]),
        625,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Island");
    for _ in 0..n {
        sc.card(A, Battlefield, "Test Faceted Prism");
    }
    sc.card(B, Battlefield, "Test Faceted Prism");
    sc.cards(
        A,
        Hand,
        &[
            "Test Twin Glass",
            "Test Mixed Glass",
            "Test Chill",
            "Test Glow",
            "Test Dim Glass",
        ],
    );
    sc
}
#[test]
fn each_live_replacement_adds_one_per_event_for_the_player_making_copies() {
    for n in 0..=2 {
        let mut s = Script::new(prism_scene(n, REPEAT).build());
        s.cast("Test Glow");
        let original = s.st.stack.last().unwrap().id;
        s.cast("Test Twin Glass").target_object(original).pass_all();
        assert_eq!(s.st.stack.len(), 3 + n);
        assert_eq!(
            s.count(|e| matches!(e, engine_core::Event::CopiedOnStack { controller: A, .. })),
            2 + n
        );
        for _ in 0..3 + n {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, 20 + (3 + n as i32) * 2);
    }
}
#[test]
fn each_copy_can_change_targets_when_both_instructions_allow_it() {
    let mut s = Script::new(prism_scene(1, REPEAT).build());
    let prism = s.find(A, Battlefield, "Test Faceted Prism").unwrap();
    assert!(
        rules_text(s.st.card_def(prism))
            .join(" ")
            .contains("additional copy")
    );
    s.cast("Test Chill").target_player(A);
    let original = s.st.stack.last().unwrap().id;
    s.activate("Test Faceted Prism")
        .target_object(original)
        .pass_all();
    s.target_player(B).target_player(A);
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (18, 20));
    s.pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (18, 18));
}
#[test]
fn an_extra_copy_can_go_between_two_fixed_target_copies() {
    let mut s = Script::new(prism_scene(1, REPEAT).build());
    s.cast("Test Chill").target_player(A);
    let original = s.st.stack.last().unwrap().id;
    s.cast("Test Twin Glass").target_object(original).pass_all();
    assert_eq!(s.kind(), ChoiceKind::AdditionalCopyFirst);
    s.pick("fixed first", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.kind(), ChoiceKind::AdditionalCopyFirst);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("extra next", |_, o| *o == OptionDesc::Accept)
            .target_player(B);
        assert_eq!(g.st.stack.len(), 4);
        for expected in [(18, 20), (18, 18), (16, 18), (14, 18)] {
            g.pass_all();
            assert_eq!((g.st.player(A).life, g.st.player(B).life), expected);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn no_extra_copy_of_an_ability_or_from_an_absent_event_or_lost_ability() {
    let mut sc = prism_scene(1, REPEAT);
    let stone = sc.card(A, Battlefield, "Test Wet Stone");
    let mut s = Script::new(sc.build());
    s.activate("Test Wet Stone");
    let ability = s.st.stack.last().unwrap().id;
    assert_ne!(ability, stone);
    copy(&mut s, ability);
    assert_eq!(s.st.stack.len(), 2);

    for zero in [true, false] {
        let mut s = Script::new(
            prism_scene(
                1,
                &REPEAT.replace("Amount$ 2", if zero { "Amount$ 0" } else { "Amount$ 2" }),
            )
            .build(),
        );
        s.cast("Test Glow");
        let original = s.st.stack.last().unwrap().id;
        s.cast("Test Twin Glass").target_object(original);
        if !zero {
            let prism = s.find(A, Battlefield, "Test Faceted Prism").unwrap();
            s.cast("Test Dim Glass").target_object(prism).pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.stack.len(), if zero { 1 } else { 3 });
    }
}
#[test]
fn only_exact_additive_copy_replacements_compile() {
    for bad in [
        PRISM.replace("ValidSpell$ Spell", "ValidSpell$ Instant"),
        PRISM.replace("ValidPlayer$ You", "ValidPlayer$ Player"),
        PRISM.replace("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
        PRISM.replace("Plus.1", "Plus.2"),
        PRISM.replace("VarName$ Amount", "VarName$ Targets"),
        PRISM.replace("VarValue$ PlusOne", "VarValue$ PlusOne | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
