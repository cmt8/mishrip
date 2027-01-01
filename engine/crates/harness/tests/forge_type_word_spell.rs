//! D-1689. See docs/rules-notes/d1689-replace-type.md.
use card_model::{CreatureType, TypeWord};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat,
    layers::chars, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CHANGE: &str = "Name:Test Garden Revision\nManaCost:1\nTypes:Sorcery\n\
A:SP$ GainControl | Cost$ 1 tapXType<1/Vampire> | ValidTgts$ Creature | SubAbility$ Revise | SpellDescription$ Text.\n\
SVar:Revise:DB$ ChangeText | Defined$ ParentTarget | ChangeTypeWord$ ChooseCreatureType Vampire | Duration$ Permanent\nOracle:Text.";
const MAKER: &str = "Name:Test Elf Gardener\nManaCost:0\nTypes:Creature Elf Wizard\nPT:1/3\n\
A:AB$ Token | Cost$ 1 | TokenScript$ g_1_1_test_gardener | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str = "Name:Elf Token\nManaCost:no cost\nTypes:Creature Elf\nPT:1/1\nOracle:";
const BAT: &str = "Name:Test Garden Bat\nManaCost:0\nTypes:Creature Vampire\nPT:2/2\nOracle:";
const SIGN: &str = "Name:Test Garden Sign\nManaCost:0\nTypes:Kindred Artifact Vampire\nOracle:";
const LORD: &str = "Name:Test Elf Enthusiast\nManaCost:0\nTypes:Creature Human\nPT:1/2\n\
S:Mode$ Continuous | Affected$ Creature.Elf+YouCtrl | AddPower$ 1 | Description$ Text.\nOracle:Text.";
const RECALL: &str = "Name:Test Garden Recall\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn kind(name: &str) -> CreatureType {
    CreatureType::named(name).unwrap()
}
fn scene() -> Scenario {
    let cat = forge_test_catalog(
        &[CHANGE, MAKER, BAT, SIGN, LORD, RECALL],
        &[("g_1_1_test_gardener", TOKEN)],
    );
    let mut sc = Scenario::new(GameConfig::commander(2), cat, 1689);
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    sc.card(A, Hand, "Test Garden Revision");
    sc
}
fn paid(sc: Scenario, object: ObjectId, payer: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Garden Revision").target_object(object).pay();
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    s.pick("tap", |_, o| *o == OptionDesc::Card { card: payer });
    assert!(s.st.object(payer).tapped);
    s
}
fn choose(s: &mut Script, from: &str) {
    s.pick(from, |_, o| {
        *o == OptionDesc::CreatureType { name: kind(from) }
    });
}
#[test]
fn choose_on_resolution_after_control_and_apply_to_token_instruction() {
    let mut sc = scene();
    let object = sc.card(B, Battlefield, "Test Elf Gardener");
    let payer = sc.card(A, Battlefield, "Test Garden Bat");
    sc.sick(payer);
    let mut s = paid(sc, object, payer);
    assert_eq!(chars(&s.st, object).controller, B);
    s.pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::ReplaceCreatureType {
            object,
            to: kind("Vampire")
        }
    );
    assert_eq!(s.who(), A);
    let prompt = harness::text::decision_prompt(&seat_view(&s.st, Seat::Player(A)), s.decision());
    assert!(
        prompt.contains("Test Elf Gardener") && prompt.contains("Vampire"),
        "{prompt}"
    );
    assert_eq!(chars(&s.st, object).controller, A);
    assert_eq!(chars(&s.st, object).subtypes, ["Elf", "Wizard"]);
    assert_eq!(
        s.options(),
        CreatureType::all()
            .map(|name| OptionDesc::CreatureType { name })
            .collect::<Vec<_>>()
    );
    let saved = save_json(&s.st);
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let mut restored = Script::new(load_json(&saved).unwrap());
    for game in [&mut s, &mut restored] {
        choose(game, "Elf");
        let c = chars(&game.st, object);
        assert_eq!(c.name, "Test Elf Gardener");
        assert_eq!(c.subtypes, ["Vampire", "Wizard"]);
        let change = TypeWord {
            from: kind("Elf"),
            to: kind("Vampire"),
        };
        assert!(game.events.contains(&Event::TypeWordChanged {
            player: A,
            object,
            word: change
        }));
        let view = seat_view(&game.st, Seat::Spectator);
        assert_eq!(
            view.battlefield
                .iter()
                .find(|o| o.id == object)
                .unwrap()
                .changed_words,
            [change]
        );
        game.activate("Test Elf Gardener").pay().pass_all();
        let token = *game.st.zones.battlefield.last().unwrap();
        assert!(game.st.object(token).is_token);
        let c = chars(&game.st, token);
        assert_eq!(c.name, "Vampire Token");
        assert_eq!(c.subtypes, ["Vampire"]);
        assert_eq!(c.controller, A);
        assert_eq!(
            game.st.state_hash(),
            load_json(&save_json(&game.st)).unwrap().state_hash()
        );
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn noncreature_payer_and_type_in_rules_text_alone() {
    let mut sc = scene();
    let object = sc.card(B, Battlefield, "Test Elf Enthusiast");
    let payer = sc.card(A, Battlefield, "Test Garden Sign");
    let bat = sc.card(A, Battlefield, "Test Garden Bat");
    let elf = sc.card(A, Battlefield, "Test Elf Gardener");
    let mut s = paid(sc, object, payer);
    s.pass_all();
    assert_eq!(chars(&s.st, elf).power, Some(2));
    assert_eq!(chars(&s.st, bat).power, Some(2));
    choose(&mut s, "Elf");
    assert_eq!(chars(&s.st, object).subtypes, ["Human"]);
    assert_eq!(chars(&s.st, elf).power, Some(1));
    assert_eq!(chars(&s.st, bat).power, Some(3));
}

#[test]
fn cannot_tap_a_tapped_permanent_or_an_opponents_permanent() {
    let mut sc = scene();
    let payer = sc.card(A, Battlefield, "Test Garden Bat");
    sc.tapped(payer);
    sc.card(B, Battlefield, "Test Garden Bat");
    sc.card(A, Battlefield, "Test Elf Gardener");
    assert!(!Script::new(sc.build()).can_cast("Test Garden Revision"));
}

#[test]
fn a_target_that_left_gives_no_choice_or_refund() {
    let mut sc = scene();
    let payer = sc.card(A, Battlefield, "Test Garden Bat");
    let object = sc.card(B, Battlefield, "Test Elf Gardener");
    sc.card(B, Hand, "Test Garden Recall");
    let mut s = paid(sc, object, payer);
    s.pass()
        .cast("Test Garden Recall")
        .target_object(object)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(B, Hand, "Test Elf Gardener").is_some());
    assert!(s.find(A, Graveyard, "Test Garden Revision").is_some());
    assert!(s.st.object(payer).tapped);
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e, Event::TypeWordChanged { .. }))
    );
}

#[test]
fn any_creature_type_in_a_fixed_public_order_even_for_your_own_target() {
    let mut options = None;
    for (hidden, word) in [("Test Elf Gardener", "Cat"), ("Test Garden Bat", "Vampire")] {
        let mut sc = scene();
        let payer = sc.card(A, Battlefield, "Test Garden Bat");
        sc.card(A, Hand, hidden);
        let mut s = paid(sc, payer, payer);
        s.pass_all();
        if let Some(prior) = options {
            assert_eq!(s.options(), prior);
        }
        options = Some(s.options().to_vec());
        choose(&mut s, word);
        assert_eq!(chars(&s.st, payer).subtypes, ["Vampire"]);
        assert!(s.find(A, Graveyard, "Test Garden Revision").is_some());
    }
}

#[test]
fn unknown_words_and_other_changes_fail_closed() {
    // No reference to subtypes from the rest of the catalog.
    let base = CHANGE.replace(" tapXType<1/Vampire>", "");
    assert!(forge_test_blockers(&base).is_empty());
    for bad in [
        base.replace(
            "ChooseCreatureType Vampire",
            "ChooseCreatureType Pebblehead",
        ),
        base.replace("ChooseCreatureType Vampire", "Elf Vampire"),
        base.replace(
            "ChooseCreatureType Vampire",
            "ChooseCreatureType Vampire Elf",
        ),
        base.replace("ParentTarget", "You"),
        base.replace("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        base.replace(" | Duration$ Permanent", ""),
        base.replace(" | ChangeTypeWord$ ChooseCreatureType Vampire", ""),
        base.replace(" | Duration$", " | Optional$ True | Duration$"),
        base.replace("ValidTgts$ Creature", "ValidTgts$ Permanent"),
        base.replace("GainControl", "Tap"),
        base.replace(
            "SubAbility$ Revise",
            "LoseControl$ EOT | SubAbility$ Revise",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn catalogs_without_an_enabled_word_change_are_rejected_when_required() {
    let sc = scene();
    let cat = &sc.st.catalog;
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Garden Revision").unwrap()))
        .join(" ");
    assert!(
        text.contains("tap an untapped Vampire you control")
            && text.contains("replacing all instances of one creature type with Vampire"),
        "{text}"
    );
    let mut saved = serde_json::to_value(cat).unwrap();
    let changes = saved.as_object_mut().unwrap().remove("type_words").unwrap();
    assert_eq!(changes, serde_json::to_value([kind("Vampire")]).unwrap());
    assert!(serde_json::from_value::<card_model::CardCatalog>(saved).is_err());
}
