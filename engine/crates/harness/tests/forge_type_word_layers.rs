//! D-1688. See docs/rules-notes/d1688-changed-text.md.
use card_model::{AbilityId, CreatureType, Keyword, Quality, TypeWord};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId,
    actions::{GameAction, execute},
    client::Seat,
    layers::chars,
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
use std::sync::Arc;
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ELF: &str = "Name:Test Garden Elf\nManaCost:0\nTypes:Creature Elf\nPT:1/1\nOracle:";
const BAT: &str = "Name:Test Garden Bat\nManaCost:0\nTypes:Creature Vampire\nPT:2/2\nOracle:";
const CAT: &str = "Name:Test Garden Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nOracle:";
const KING: &str = "Name:Test Elf Queen\nManaCost:0\nTypes:Creature Elf Noble\nPT:2/3\nK:Protection:Elf\nS:Mode$ Continuous | Affected$ Creature.Elf+YouCtrl | AddPower$ 1 | Description$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Garden Shield\nManaCost:0\nTypes:Creature Human\nPT:2/2\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Protection:Elf | Description$ Text.\nOracle:Text.";
const FOREST: &str = "Name:Test Garden Dream\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddType$ Elf | Description$ Text.\nOracle:Text.";
const CHANGE: &str = "Name:Test Garden Growth\nManaCost:0\nTypes:Instant\nA:SP$ SetState | ValidTgts$ Permanent | Mode$ Transform | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Garden Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Garden Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const SWAP: &str = "Name:Test Substitute\nManaCost:0\nTypes:Creature Human\nPT:3/3\nK:ETBReplacement:Other:Select:Optional\n\
SVar:Select:DB$ ChooseCard | Choices$ Creature.Other | Defined$ You | ChoiceTitle$ Choose another creature | SubAbility$ Switch\n\
SVar:Switch:DB$ ExchangeTextBox | Defined$ Self & ChosenCard\nK:Protection:Elf\nOracle:Text.";
const TAPPER: &str = "Name:Test Garden Caller\nManaCost:0\nTypes:Creature Human\nPT:2/2\nA:AB$ Tap | ValidTgts$ Creature.Elf | Cost$ 1 | ActivationLimit$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MOON: &str = "Name:Test Afternoon\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nAlternateMode:DoubleFaced\nOracle:\n\nALTERNATE\n\nName:Test Evening\nManaCost:no cost\nColors:blue\nTypes:Creature Elf\nPT:2/2\nS:Mode$ Continuous | Affected$ Creature.Elf+YouCtrl | AddPower$ 2 | Description$ Text.\nOracle:Text.";

fn kind(name: &str) -> CreatureType {
    CreatureType::named(name).unwrap()
}
fn protection(name: &str) -> Keyword {
    Keyword::Protection(Quality::CreatureType(kind(name)))
}
fn scene(extra: &str) -> Scenario {
    let mut catalog = forge_test_catalog(&[ELF, BAT, CAT, KING, CHANGE, COPY, RETURN, extra], &[]);
    Arc::make_mut(&mut catalog)
        .prepare_type_words(&[kind("Vampire")].into())
        .unwrap();
    let mut sc = Scenario::new(GameConfig::commander(2), catalog, 1688);
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn edit(sc: &mut Scenario, object: ObjectId) {
    execute(
        &mut sc.st,
        GameAction::ChangeTypeWord {
            player: A,
            object,
            word: TypeWord {
                from: kind("Elf"),
                to: kind("Vampire"),
            },
        },
    );
}

#[test]
fn edits_precede_static_effects_and_are_not_copiable() {
    let mut sc = scene(SHIELD);
    let source = sc.card(A, Battlefield, "Test Elf Queen");
    let elf = sc.card(A, Battlefield, "Test Garden Elf");
    let bat = sc.card(A, Battlefield, "Test Garden Bat");
    sc.cards(A, Hand, &["Test Garden Echo", "Test Garden Recall"]);
    edit(&mut sc, source);
    let mut s = Script::new(sc.build());
    let c = chars(&s.st, source);
    assert_eq!(c.name, "Test Elf Queen");
    assert_eq!(c.subtypes, ["Vampire", "Noble"]);
    assert!(c.has(protection("Vampire")) && !c.has(protection("Elf")));
    assert_eq!(chars(&s.st, elf).power, Some(1));
    assert_eq!(chars(&s.st, bat).power, Some(3));
    let view = seat_view(&s.st, Seat::Spectator);
    let shown = view.battlefield.iter().find(|o| o.id == source).unwrap();
    assert_eq!(shown.changed_words.len(), 1);
    assert_eq!(shown.changed_text.as_deref(), Some(c.abilities.as_slice()));
    let saved = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), saved.state_hash());
    s.cast("Test Garden Echo")
        .target_object(source)
        .pay()
        .pass_all();
    let copy = *s.st.zones.battlefield.last().unwrap();
    assert!(s.st.object(copy).is_token);
    assert!(chars(&s.st, copy).has_subtype("Elf"));
    assert!(chars(&s.st, copy).has(protection("Elf")));
    assert_eq!(chars(&s.st, elf).power, Some(2));
    assert_eq!(chars(&s.st, bat).power, Some(3));
    s.cast("Test Garden Recall")
        .target_object(source)
        .pay()
        .pass_all();
    let fresh = s.find(A, Hand, "Test Elf Queen").unwrap();
    assert!(chars(&s.st, fresh).has_subtype("Elf"));
    assert!(s.st.object(fresh).text_change.is_none());
    assert_eq!(chars(&s.st, bat).power, Some(2));
}

#[test]
fn a_recipient_cannot_rewrite_a_grant_but_the_donor_can() {
    for giver in [false, true] {
        let mut sc = scene(SHIELD);
        let target = sc.card(A, Battlefield, "Test Garden Elf");
        let donor = sc.card(A, Battlefield, "Test Garden Shield");
        edit(&mut sc, if giver { donor } else { target });
        let st = sc.build();
        let c = chars(&st, target);
        assert_eq!(c.has(protection("Elf")), !giver);
        assert_eq!(c.has(protection("Vampire")), giver);
        assert_eq!(c.has_subtype("Vampire"), !giver);
    }
}

#[test]
fn a_type_added_in_layer_four_is_unchanged() {
    let mut sc = scene(FOREST);
    let cat = sc.card(A, Battlefield, "Test Garden Cat");
    sc.card(A, Battlefield, "Test Garden Dream");
    edit(&mut sc, cat);
    let st = sc.build();
    let c = chars(&st, cat);
    assert!(c.has_subtype("Elf") && !c.has_subtype("Vampire"));
}

#[test]
fn the_edit_follows_a_transformation_even_when_no_word_was_present() {
    let mut sc = scene(MOON);
    let source = sc.card(A, Battlefield, "Test Afternoon");
    sc.card(A, Hand, "Test Garden Growth");
    edit(&mut sc, source);
    let mut s = Script::new(sc.build());
    assert!(chars(&s.st, source).has_subtype("Cat"));
    s.cast("Test Garden Growth")
        .target_object(source)
        .pay()
        .pass_all();
    let c = chars(&s.st, source);
    assert_eq!(c.name, "Test Evening");
    assert_eq!(c.subtypes, ["Vampire"]);
    assert_eq!(c.power, Some(4));
}

#[test]
fn an_exchange_takes_the_new_rules_text_but_the_type_line_stays_with_its_source() {
    let mut sc = scene(SWAP);
    let source = sc.card(A, Battlefield, "Test Elf Queen");
    sc.card(A, Hand, "Test Substitute");
    edit(&mut sc, source);
    let mut s = Script::new(sc.build());
    s.cast("Test Substitute").pay().pass_all();
    s.pick("trade", |_, o| *o == OptionDesc::Card { card: source });
    let other = s.find(A, Battlefield, "Test Substitute").unwrap();
    let c = chars(&s.st, source);
    assert!(c.has_subtype("Vampire") && c.has(protection("Elf")));
    assert_eq!(c.power, Some(3));
    let new = chars(&s.st, other);
    assert!(new.has_subtype("Human") && new.has(protection("Vampire")));
}

#[test]
fn the_edited_ability_keeps_its_used_activation_limit() {
    for used in [false, true] {
        let mut sc = scene(TAPPER);
        let source = sc.card(A, Battlefield, "Test Garden Caller");
        let bat = sc.card(A, Battlefield, "Test Garden Bat");
        sc.card(A, Battlefield, "Forest");
        let ability = AbilityId::printed(sc.st.object(source).card, 0);
        if used {
            execute(&mut sc.st, GameAction::NoteActivated { source, ability });
        }
        edit(&mut sc, source);
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.options()
                .iter()
                .any(|o| matches!(o,OptionDesc::ActivateAbility{source:id,..}if *id==source)),
            !used
        );
        if !used {
            s.activate("Test Garden Caller")
                .target_object(bat)
                .pay()
                .pass_all();
            assert!(s.st.object(bat).tapped);
            assert_eq!(s.st.activated_this_turn[0].ability, ability);
        }
    }
}

// D-2526. Nine independent replacements alone would exceed the per-card
// variant limit. The printed keyword still uses the normal catalog path.
const GUIDE: &str = "Name:Test Garden Guide\nManaCost:0\nTypes:Creature Elf\nPT:1/1\nK:Protection:Elf\n\
S:Mode$ Continuous | Affected$ Elf.Other+YouCtrl,Cat.Other+YouCtrl,Dog.Other+YouCtrl,Bear.Other+YouCtrl,Frog.Other+YouCtrl,Mouse.Other+YouCtrl,Wolf.Other+YouCtrl,Spider.Other+YouCtrl,Boar.Other+YouCtrl,Otter.Other+YouCtrl | AddPower$ 1 | AddToughness$ 1 | Description$ Text.\nOracle:Text.";

#[test]
fn a_long_edited_list_is_one_bonus_and_is_not_copied() {
    use card_model::{AbilityDef, Affected};
    let mut sc = scene(GUIDE);
    let guide = sc.card(A, Battlefield, "Test Garden Guide");
    let elf = sc.card(A, Battlefield, "Test Garden Elf");
    let bat = sc.card(A, Battlefield, "Test Garden Bat");
    let theirs = sc.card(B, Battlefield, "Test Garden Bat");
    let cat = sc.card(A, Battlefield, "Test Garden Cat");
    sc.card(A, Hand, "Test Garden Echo");
    edit(&mut sc, guide);
    execute(
        &mut sc.st,
        GameAction::ChangeTypeWord {
            player: A,
            object: guide,
            word: TypeWord {
                from: kind("Cat"),
                to: kind("Vampire"),
            },
        },
    );
    let mut s = Script::new(sc.build());
    let c = chars(&s.st, guide);
    assert_eq!(c.power, Some(1)); // Other
    assert!(c.has_subtype("Vampire") && c.has(protection("Vampire")));
    assert_eq!(chars(&s.st, elf).power, Some(1));
    assert_eq!(chars(&s.st, bat).power, Some(3));
    assert_eq!(chars(&s.st, theirs).power, Some(2));
    assert_eq!(chars(&s.st, cat).power, Some(2));

    let view = seat_view(&s.st, Seat::Spectator);
    let shown = view.battlefield.iter().find(|o| o.id == guide).unwrap();
    assert_eq!(shown.edited_statics.len(), 1);
    let id = shown.edited_statics[0].0;
    assert!(c.abilities.contains(&id));
    fn list(a: &AbilityDef) -> &[String] {
        let AbilityDef::Static {
            affected: Affected::All(s),
            ..
        } = a
        else {
            panic!("expected a static filter")
        };
        &s.subtypes
    }
    let edited = list(shown.ability(&s.st.catalog, id));
    assert_eq!(edited.len(), 9);
    assert!(edited.iter().any(|t| t == "Vampire"));
    assert!(edited.iter().all(|t| t != "Elf" && t != "Cat"));
    assert_eq!(list(s.st.catalog.ability(id)).len(), 10);
    let saved = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), saved.state_hash());
    assert_eq!(chars(&saved, bat).power, Some(3));
    s.cast("Test Garden Echo")
        .target_object(guide)
        .pay()
        .pass_all();
    let copy = *s.st.zones.battlefield.last().unwrap();
    assert!(s.st.object(copy).is_token && chars(&s.st, copy).has_subtype("Elf"));
    assert!(chars(&s.st, copy).has(protection("Elf")));
    assert_eq!(chars(&s.st, elf).power, Some(2));
    assert_eq!(chars(&s.st, cat).power, Some(3));
    assert_eq!(chars(&s.st, bat).power, Some(3));
}

#[test]
fn a_traded_list_carries_edits_independently_of_the_type_line() {
    let mut catalog = forge_test_catalog(&[ELF, BAT, CAT, GUIDE, SWAP], &[]);
    Arc::make_mut(&mut catalog)
        .prepare_type_words(&[kind("Vampire")].into())
        .unwrap();
    let mut sc = Scenario::new(GameConfig::commander(2), catalog, 2526);
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let guide = sc.card(A, Battlefield, "Test Garden Guide");
    let bat = sc.card(A, Battlefield, "Test Garden Bat");
    let elf = sc.card(A, Battlefield, "Test Garden Elf");
    let cat = sc.card(A, Battlefield, "Test Garden Cat");
    sc.card(A, Hand, "Test Substitute");
    edit(&mut sc, guide);
    let mut s = Script::new(sc.build());
    s.cast("Test Substitute").pay().pass_all();
    s.pick("trade", |_, o| *o == OptionDesc::Card { card: guide });
    let other = s.find(A, Battlefield, "Test Substitute").unwrap();
    let c = chars(&s.st, guide);
    assert!(c.has_subtype("Vampire") && c.has(protection("Elf")));
    assert_eq!(c.power, Some(2));
    assert!(chars(&s.st, other).has_subtype("Human"));
    assert!(chars(&s.st, other).has(protection("Vampire")));
    assert_eq!(chars(&s.st, bat).power, Some(3));
    assert_eq!(chars(&s.st, elf).power, Some(1));
    assert_eq!(chars(&s.st, cat).power, Some(3));
    execute(
        &mut s.st,
        GameAction::ChangeTypeWord {
            player: A,
            object: other,
            word: TypeWord {
                from: kind("Cat"),
                to: kind("Vampire"),
            },
        },
    );
    let saved = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), saved.state_hash());
    assert_eq!(chars(&saved, cat).power, Some(2));
    assert_eq!(chars(&saved, bat).power, Some(3));
    assert_eq!(chars(&saved, elf).power, Some(1));
    let view = seat_view(&saved, Seat::Spectator);
    let shown = view.battlefield.iter().find(|o| o.id == other).unwrap();
    assert_eq!(shown.edited_statics.len(), 1);
}
