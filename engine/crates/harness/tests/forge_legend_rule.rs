//! D-393. See docs/rules-notes/d393-legend.md.
use card_model::{AbilityDef, CommanderRule, Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    layers::{abilities, chars},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LORD: &str =
    "Name:Test Marchlord\nManaCost:0\nTypes:Legendary Creature Human\nPT:2/2\nOracle:";
const NAME: &str = "Test Marchlord";
const HALL: &str = "Name:Test Great Hall\nManaCost:0\nTypes:Artifact\nS:Mode$ IgnoreLegendRule | ValidCard$ Permanent.YouCtrl | Description$ Text.\nOracle:Text.";
const SEND: &str = "Name:Test Relocate\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const REPLICA: &str = "Name:Test Court Mirror\nManaCost:0\nTypes:Legendary Creature Shapeshifter\nPT:1/1\nK:Partner\nK:ETBReplacement:Copy:Imitate:Optional\nSVar:Imitate:DB$ Clone | Choices$ Creature.YouCtrl+Other | AddKeywords$ Partner | AddStaticAbilities$ Permit | SpellDescription$ Text.\nSVar:Permit:Mode$ IgnoreLegendRule | ValidCard$ Permanent.YouCtrl | Description$ Text.\nS:Mode$ IgnoreLegendRule | ValidCard$ Permanent.YouCtrl | Description$ Text.\nOracle:Text.";
const SECOND: &str = "Name:Test Ordinary Mirror\nManaCost:0\nTypes:Creature Shapeshifter\nPT:0/0\nK:ETBReplacement:Copy:Imitate:Optional\nSVar:Imitate:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";

fn scene(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LORD, SEND, extra], &[]),
        393,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Relocate");
    sc
}
#[test]
fn the_exception_leaves_legendary_in_place_until_it_leaves_the_battlefield() {
    let hall=HALL.replace("Oracle:", "S:Mode$ Continuous | Affected$ Creature.Legendary+YouCtrl | AddPower$ 1 | AddToughness$ 1 | Description$ Text.\nS:Mode$ Continuous | Affected$ Creature.!token+YouCtrl | AddPower$ AffectedX | AddToughness$ AffectedX | Description$ Text.\nSVar:AffectedX:Count$Valid Creature.Other+sharesNameWith+YouCtrl\nOracle:");
    let mut sc = scene(&hall);
    let source = sc.card(A, Battlefield, "Test Great Hall");
    let older = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(source))[0]
            .contains("legend rule doesn't apply to permanents you control")
    );
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let c = chars(&s.st, older);
    assert!(c.supertypes.contains(&Supertype::Legendary));
    assert_eq!(c.power, Some(4));
    s.cast("Test Relocate")
        .target_object(source)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::LegendRule);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pick("keep the older one", |_, o| {
            *o == OptionDesc::Card { card: older }
        });
        assert_eq!(chars(&game.st, older).power, Some(2));
        assert!(game.find(A, Graveyard, NAME).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn one_controller_or_everyone() {
    for all in [false, true] {
        let hall = if all {
            HALL.replace(" | ValidCard$ Permanent.YouCtrl", "")
        } else {
            HALL.into()
        };
        let mut sc = scene(&hall);
        sc.card(A, Battlefield, "Test Great Hall");
        sc.cards(A, Battlefield, &[NAME, NAME]);
        sc.cards(B, Battlefield, &[NAME, NAME]);
        let s = Script::new(sc.build());
        if all {
            assert_eq!(s.kind(), ChoiceKind::Priority);
        } else {
            assert_eq!((s.kind(), s.who()), (ChoiceKind::LegendRule, B));
        }
    }
}

#[test]
fn cr_704_5j_exempt_only_qualifying_members_of_a_group() {
    let mut sc = scene(&HALL.replace("Permanent.YouCtrl", "Creature.YouCtrl+tapped"));
    sc.card(A, Battlefield, "Test Great Hall");
    let exempt = sc.card(A, Battlefield, NAME);
    sc.tapped(exempt);
    let other = sc.cards(A, Battlefield, &[NAME, NAME]);
    let mut s = Script::new(sc.build());
    assert_eq!(s.kind(), ChoiceKind::LegendRule);
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Card { card: exempt }));
    s.pick("first", |_, o| *o == OptionDesc::Card { card: other[0] });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.objects.contains_key(&exempt));
}
#[test]
fn cr_704_3_the_exception_applies_during_the_batch_in_which_its_source_dies() {
    let mut sc = scene(&HALL.replace("Types:Artifact", "Types:Creature Human\nPT:1/0"));
    sc.card(A, Battlefield, "Test Great Hall");
    sc.cards(A, Battlefield, &[NAME, NAME]);
    let s = Script::new(sc.build());
    assert_eq!(s.kind(), ChoiceKind::LegendRule);
    assert!(s.find(A, Graveyard, "Test Great Hall").is_some());
}
#[test]
fn cr_613_1f_removing_the_ability_removes_the_exception() {
    let mute = "Name:Test Hushed Gallery\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Artifact | RemoveAllAbilities$ True | Description$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LORD, HALL, mute], &[]),
        393,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Great Hall");
    sc.cards(A, Battlefield, &[NAME, NAME]);
    sc.card(A, Hand, "Test Hushed Gallery");
    let mut s = Script::new(sc.build());
    s.cast("Test Hushed Gallery").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::LegendRule);
}

fn copy(s: &mut Script, name: &str, of: ObjectId) -> ObjectId {
    s.cast(name).pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: of });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let id = s.find(A, Battlefield, name).unwrap();
    let c = chars(&s.st, id);
    assert_eq!(c.name, NAME);
    assert!(!c.is_commander);
    let list = abilities(&s.st, id);
    assert!(
        list.iter()
            .any(|(_, a)| matches!(a, AbilityDef::Commander(CommanderRule::Partner)))
    );
    assert!(
        list.iter()
            .any(|(_, a)| matches!(a, AbilityDef::IgnoreLegendRule(_)))
    );
    id
}
#[test]
fn cr_707_9a_copied_partner_and_rule_survive_a_second_copy() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LORD, REPLICA, SECOND, SEND], &[]),
        393,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    let original = sc.card(A, Battlefield, NAME);
    sc.cards(
        A,
        Hand,
        &["Test Court Mirror", "Test Ordinary Mirror", "Test Relocate"],
    );
    let mut s = Script::new(sc.build());
    let first = copy(&mut s, "Test Court Mirror", original);
    let second = copy(&mut s, "Test Ordinary Mirror", first);
    s.cast("Test Relocate")
        .target_object(first)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    for id in [original, second] {
        assert!(s.st.objects.contains_key(&id));
    }
}
#[test]
fn conditional_and_unknown_exceptions_remain_blocked() {
    for bad in [
        HALL.replace(
            "Permanent.YouCtrl",
            "Permanent.YouCtrl | IsPresent$ Creature.YouCtrl",
        ),
        HALL.replace("Permanent.YouCtrl", "Creature.Unknown"),
        REPLICA.replace("AddKeywords$ Partner", "AddKeywords$ Partner:Unlisted"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const HOLLOW: &str = "Name:Test Unwritten Hollow\nManaCost:no cost\nTypes:Land\n\
 A:AB$ Clone | Cost$ 0 | ValidTgts$ Creature.YouCtrl | Duration$ UntilEndOfTurn | SubAbility$ Permit | SpellDescription$ Text.\n\
 SVar:Permit:DB$ Effect | StaticAbilities$ Exemption\nSVar:Exemption:Mode$ IgnoreLegendRule | ValidCard$ Permanent.YouCtrl | Description$ Text.\nOracle:This land becomes a copy of target creature you control until end of turn. This turn the legend rule doesn't apply to permanents you control.";
const LAND: &str = "Test Unwritten Hollow";
#[test]
fn a_copy_and_its_permission_expire_together_but_later_legendary_duplicates_do_not() {
    for leave in [false, true] {
        let mut sc = scene(HOLLOW);
        sc.turn(A, Step::PostcombatMain);
        let source = sc.card(A, Battlefield, LAND);
        let lord = sc.card(A, Battlefield, NAME);
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("legend rule doesn't apply to permanents you control this turn"),
            "{text}"
        );
        s.activate(LAND).target_object(lord).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(chars(&s.st, source).name, NAME);
        if leave {
            s.cast("Test Relocate")
                .target_object(source)
                .pay()
                .pass_all();
            assert!(s.find(A, Hand, LAND).is_some());
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.cast(NAME).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::LegendRule);
        assert_eq!(s.options().len(), 2);
        if !leave {
            assert_eq!(chars(&s.st, source).name, LAND);
            assert!(!s.options().contains(&OptionDesc::Card { card: source }));
        }
        s.pick("first", |_, o| *o == OptionDesc::Card { card: lord });
        assert!(s.find(A, Graveyard, NAME).is_some());
    }
}
#[test]
fn an_illegal_copy_target_also_cancels_the_permission() {
    let mut sc = scene(HOLLOW);
    let source = sc.card(A, Battlefield, LAND);
    let lord = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.activate(LAND).target_object(lord).pay();
    s.cast("Test Relocate")
        .target_object(lord)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(chars(&s.st, source).name, LAND);
    s.cast(NAME).pay().pass_all().cast(NAME).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::LegendRule);
}
#[test]
fn limited_legend_permission_has_no_remembered_object_or_other_controller() {
    for (old, new) in [
        ("Permanent.YouCtrl", "Permanent.OppCtrl"),
        ("Permanent.YouCtrl", "Permanent"),
        ("DB$ Effect", "DB$ Effect | RememberObjects$ Targeted"),
        ("DB$ Effect", "DB$ Effect | Duration$ Permanent"),
    ] {
        assert!(
            !forge_test_blockers(&HOLLOW.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
