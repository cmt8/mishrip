//! D-354. CR 105.2c, 205.2a, 608.2d and 702.16.
//! See docs/rules-notes/d354-protection-choices.md.
use card_model::{CardType, Keyword, NontraditionalType, Quality};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BODY: &str = "Name:Test Tiny Hill\nManaCost:0\nTypes:Creature Crab\nPT:1/3\nOracle:";
const MAGE: &str = "Name:Test Hill Walker\nManaCost:0\nTypes:Creature Cleric\nPT:1/2\n\
    A:AB$ Protection | Cost$ T | ValidTgts$ Creature.Other+YouCtrl | Gains$ Choice | Choices$ AnyColor,colorless | SpellDescription$ Text.\nOracle:{T}: Another target creature you control gains protection from colorless or from the color of your choice until end of turn.";
const END: &str = "Name:Test Clear Hills\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GEAR: &str =
    "Name:Test Tiny Pick\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Text.";

fn scene(choice: &str) -> Scenario {
    let quality = match choice {
        "AnyColor" => "the color",
        "CardType" => "the card type",
        _ => "colorless or from the color",
    };
    let mage = MAGE
        .replace("AnyColor,colorless", choice)
        .replace("colorless or from the color", quality);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BODY, &mage, END, GEAR], &[]),
        354,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Hill Walker");
    sc
}

fn choose(s: &mut Script, quality: &str) {
    assert_eq!(s.who(), A);
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    let phrase = format!("protection from {quality} until");
    s.pick(
        quality,
        |_, o| matches!(o,OptionDesc::Instruction{text,..} if text.contains(&phrase)),
    );
}

#[test]
fn cr_105_2c_colorless_is_separate_and_stops_a_colorless_spell() {
    let mut sc = scene("AnyColor,colorless");
    let id = sc.card(A, Battlefield, "Test Tiny Hill");
    sc.card(A, Hand, "Test Clear Hills");
    let mut s = Script::new(sc.build());
    s.cast("Test Clear Hills").target_object(id).pay();
    s.activate("Test Hill Walker");
    assert_eq!(s.options().len(), 1);
    s.target_object(id).pay();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.options().len(), 6);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        choose(game, "colorless");
        game.pass_all();
        assert_eq!(game.find(A, Battlefield, "Test Tiny Hill"), Some(id));
        for p in [A, B] {
            let view = player_view(&game.st, p);
            let crab = view.battlefield.iter().find(|x| x.id == id).unwrap();
            assert_eq!(crab.keywords, [Keyword::Protection(Quality::Colorless)]);
        }
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn cr_205_2a_all_fifteen_types_are_offered_and_artifact_detaches_equipment() {
    let mut sc = scene("CardType");
    let id = sc.card(A, Battlefield, "Test Tiny Hill");
    let gear = sc.card(A, Battlefield, "Test Tiny Pick");
    sc.attach(gear, id);
    let mut s = Script::new(sc.build());
    s.activate("Test Hill Walker")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.options().len(), 15);
    let mut other = Script::new(load_json(&save_json(&s.st)).unwrap());
    choose(&mut other, "phenomena");
    assert!(
        chars(&other.st, id).has(Keyword::Protection(Quality::NontraditionalType(
            NontraditionalType::Phenomenon
        )))
    );
    assert_eq!(other.st.object(gear).attached_to, Some(id));
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![15])).is_err());
    assert_eq!(before, s.st.state_hash());
    choose(&mut s, "artifacts");
    assert!(chars(&s.st, id).has(Keyword::Protection(Quality::CardType(CardType::Artifact))));
    assert!(s.st.object(gear).attached_to.is_none());
}

#[test]
fn cr_608_2b_losing_the_only_target_skips_the_choice() {
    let mut sc = scene("CardType");
    let id = sc.card(A, Battlefield, "Test Tiny Hill");
    sc.card(A, Hand, "Test Clear Hills");
    let mut s = Script::new(sc.build());
    s.activate("Test Hill Walker").target_object(id).pay();
    s.cast("Test Clear Hills")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Graveyard, "Test Tiny Hill").is_some());
}

#[test]
fn ordinary_color_choice_is_unchanged() {
    let mut sc = scene("AnyColor");
    let id = sc.card(A, Battlefield, "Test Tiny Hill");
    let mut s = Script::new(sc.build());
    s.activate("Test Hill Walker")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.options().len(), 5);
    assert!(matches!(s.kind(), ChoiceKind::Choose { .. }));
}

#[test]
fn unsupported_chooser_duration_and_quality_remain_blocked() {
    for bad in [
        MAGE.replace("AnyColor,colorless", "CardType | Choser$ Controller"),
        MAGE.replace(
            "AnyColor,colorless",
            "AnyColor,colorless | Duration$ Permanent",
        ),
        MAGE.replace("AnyColor,colorless", "AnyColor,Artifact"),
        MAGE.replace("Creature.Other+YouCtrl", "Player"),
        MAGE.replace("ValidTgts$ Creature.Other+YouCtrl", "Defined$ Self"),
        MAGE.replace("Creature.Other+YouCtrl", "Creature | TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2487. CR 107.4f, 205.2b, 608.2b-d and 702.16b,d.
const WARD: &str = "Name:Test Hill Mantle\nManaCost:1 WP\nTypes:Instant\n\
A:SP$ Protection | ValidTgts$ Creature.YouCtrl,Artifact.YouCtrl | Gains$ Choice | Choices$ AnyColor,Artifact | SpellDescription$ Text.\nOracle:Give it protection from artifacts or from the color of your choice.";
const SPIRIT: &str = "Name:Test Hill Spirit\nManaCost:2\nTypes:Creature Spirit\nPT:1/2\n\
A:AB$ Protection | Cost$ Sac<2/Land> | Gains$ Choice | Choices$ AnyColor,Artifact | SpellDescription$ Text.\nOracle:Gain protection from artifacts or from the color of your choice.";
fn artifact_scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BODY, GEAR, END, WARD, SPIRIT], &[]),
        2487,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest", "Plains"]);
    sc.card(B, Battlefield, "Test Tiny Pick");
    sc.card(B, Battlefield, "Test Tiny Hill");
    sc
}
#[test]
fn phyrexian_payment_and_target_come_before_the_protection_choice() {
    for life in [0, 2] {
        let mut sc = artifact_scene();
        let id = sc.card(A, Battlefield, "Test Tiny Hill");
        let gear = sc.card(A, Battlefield, "Test Tiny Pick");
        sc.attach(gear, id);
        let spell = sc.card(A, Hand, "Test Hill Mantle");
        let text = card_model::describe::rules_text(sc.st.card_def(spell)).join(" ");
        assert!(
            text.contains("protection from artifacts or from the color of your choice"),
            "{text}"
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Hill Mantle");
        assert_eq!(s.kind(), ChoiceKind::ChoosePhyrexian);
        s.pick(
            "announce payment",
            |_, o| matches!(o,OptionDesc::PhyrexianMana{choice} if choice.life==life),
        );
        assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
        assert_eq!(s.options().len(), 2);
        s.target_object(if life == 2 { gear } else { id }).pay();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).life, 40 - life as i32);
        s.pass_all();
        assert_eq!(s.options().len(), 6);
        for color in ["white", "blue", "black", "red", "green", "artifacts"] {
            assert!(s.options().iter().any(|o|matches!(o,OptionDesc::Instruction{text,..} if text.contains(&format!("from {color} until")))));
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        if life == 2 {
            choose(&mut s, "blue");
            assert!(
                chars(&s.st, gear)
                    .has(Keyword::Protection(Quality::Color(card_model::Color::Blue)))
            );
            assert_eq!(s.st.object(gear).attached_to, Some(id));
        } else {
            choose(&mut s, "artifacts");
            assert!(
                chars(&s.st, id).has(Keyword::Protection(Quality::CardType(CardType::Artifact)))
            );
            assert_eq!(s.st.object(gear).attached_to, None);
        }
    }
}
#[test]
fn an_untargeted_grant_requires_the_original_source() {
    for remove in [true, false] {
        let mut sc = artifact_scene();
        let id = sc.card(A, Battlefield, "Test Hill Spirit");
        sc.card(A, Hand, "Test Clear Hills");
        let mut s = Script::new(sc.build());
        s.activate("Test Hill Spirit");
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
        assert_eq!(s.st.stack[0].sacrifices.len(), 2);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        if remove {
            s.cast("Test Clear Hills")
                .target_object(id)
                .pay()
                .pass_all()
                .pass_all();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.stack.is_empty());
        } else {
            s.pass_all();
            choose(&mut s, "artifacts");
            assert!(
                chars(&s.st, id).has(Keyword::Protection(Quality::CardType(CardType::Artifact)))
            );
        }
    }
}
#[test]
fn unsupported_artifact_choices_do_not_become_color_choices() {
    for bad in [
        WARD.replace("AnyColor,Artifact", "AnyColor,Artifact,colorless"),
        WARD.replace(
            "AnyColor,Artifact",
            "AnyColor,Artifact | Duration$ Permanent",
        ),
        WARD.replace("AnyColor,Artifact", "AnyColor,Artifact | TargetMax$ 2"),
        SPIRIT.replace("Gains$ Choice", "Defined$ Targeted | Gains$ Choice"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
