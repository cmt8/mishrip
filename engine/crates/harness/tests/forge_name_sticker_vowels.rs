//! CR 123.3, 123.6. Position and reward belong to different decisions.
use card_model::{CounterKind, ManaType, NameStickerSheet};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    layers::chars,
    stickers::{NameStickerId, available},
    testing::Scenario,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test _____ Owl";
const ACT: &str = "Name:Test _____ Owl\nManaCost:0\nTypes:Creature Bird\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | OptionalDecider$ You | Execute$ Words | TriggerDescription$ Text.\n\
SVar:Words:DB$ PutSticker | Defined$ Self | Kind$ Name | SubAbility$ Prize\nSVar:Prize:";
const MANA: &str = "DB$ Mana | Produced$ R | Amount$ StickerUniqueVowels";
const LIFE: &str = "DB$ GainLife | Defined$ You | LifeAmount$ StickerUniqueVowels";
const GROW: &str =
    "DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ StickerUniqueVowels";
const LOOK: &str = "DB$ Dig | DigNum$ StickerUniqueVowels | ChangeNum$ 1 | DestinationZone2$ Library | LibraryPosition2$ -1";
const SWITCH: &str = "Name:Test Owl Switch\nManaCost:0\nTypes:Instant\nA:SP$ ControlSpell | Mode$ Gain | TargetType$ Spell | ValidTgts$ Card | SubAbility$ Shift\nSVar:Shift:DB$ ChangeTargets | Optional$ True | Defined$ Targeted\nOracle:Text.";
const CLAIM: &str = "Name:Test Owl Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Owl Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Owl Mirror\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";

fn text(reward: &str) -> String {
    format!("{ACT}{reward}\nOracle:Text.")
}
fn scene(reward: &str, registered: bool) -> Scenario {
    let mut cfg = GameConfig::commander(2);
    if registered {
        cfg.name_sticker_sheets.insert(
            A,
            (0..10)
                .map(|i| NameStickerSheet {
                    names: ["Aei oUyYA".into(), "Yellow".into(), format!("Pst{i}")],
                })
                .collect(),
        );
        cfg.name_sticker_sheets
            .insert(B, cfg.name_sticker_sheets[&A].clone());
    }
    let mut sc = Scenario::new(
        cfg,
        forge_test_catalog(&[&text(reward), CLAIM, BOUNCE, COPY, SWITCH], &[]),
        2535,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn enters(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    s
}
#[test]
fn cr_123_6e_unique_vowels_use_only_the_sticker_that_was_placed() {
    for (slot, vowels) in [(0, 6), (1, 3), (2, 0)] {
        let mut s = enters(scene(MANA, true));
        let object = s.find(A, Battlefield, NAME).unwrap();
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseNameSticker { object });
        assert_eq!(s.options().len(), 9);
        let id = NameStickerId { sheet: 0, slot };
        assert!(matches!(&s.options()[slot as usize],OptionDesc::NameSticker{id:i,..} if *i==id));
        let word = id.word(&s.st, A).unwrap().to_owned();
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.respond(Response::Pick(vec![slot as usize]));
        assert_eq!(s.kind(), ChoiceKind::ChooseStickerPosition { object, id });
        assert_eq!(s.options().len(), 3);
        let name = format!("Test {word} Owl");
        assert_eq!(s.options()[1], OptionDesc::CardName { name: name.clone() });
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.respond(Response::Pick(vec![1]));
        assert_eq!(chars(&s.st, object).name, name);
        assert_eq!(s.count(|e|matches!(e,Event::NameStickerPlaced{player,sticker,..} if *player==A && sticker.id==id)),1);
        assert_eq!(
            s.st.player(A).mana_pool.amounts[ManaType::Red.index()],
            vowels
        );
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(available(&s.st, A).len(), 8);
        s.st.check_invariants().unwrap();
    }
}
#[test]
fn cr_123_6b_current_controller_places_the_owners_sticker() {
    let mut sc = scene(MANA, true);
    sc.card(B, Hand, "Test Owl Loan");
    let mut s = enters(sc);
    let object = s.find(A, Battlefield, NAME).unwrap();
    s.pass()
        .cast("Test Owl Loan")
        .target_object(object)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.who(), A);
    assert_eq!(s.kind(), ChoiceKind::ChooseNameSticker { object });
    s.respond(Response::Pick(vec![1]));
    assert_eq!(s.who(), B);
    s.respond(Response::Pick(vec![2]));
    assert_eq!(chars(&s.st, object).name, "Test Owl Yellow");
    assert_eq!(s.st.player(A).mana_pool.total(), 3);
    assert_eq!(s.st.player(B).mana_pool.total(), 0);
}
#[test]
fn cr_608_2i_no_slot_decline_or_departure_earns_nothing() {
    for (registered, bounce) in [(false, false), (true, false), (true, true)] {
        let mut sc = scene(LIFE, registered);
        sc.card(A, Hand, "Test Owl Retreat");
        let mut s = enters(sc);
        if bounce {
            let object = s.find(A, Battlefield, NAME).unwrap();
            s.cast("Test Owl Retreat")
                .target_object(object)
                .pay()
                .pass_all();
        }
        s.pass_all();
        if registered && !bounce {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).life, 40);
        assert_eq!(s.count(|e| matches!(e, Event::NameStickerPlaced { .. })), 0);
    }
}
#[test]
fn cr_707_10_copied_trigger_has_a_separate_choice_and_cannot_reuse_a_slot() {
    let mut sc = scene(LIFE, true);
    sc.card(A, Battlefield, "Test Owl Mirror");
    let mut s = enters(sc);
    let trigger = s.st.stack[0].id;
    s.activate("Test Owl Mirror")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all();
    s.respond(Response::Pick(vec![0]))
        .respond(Response::Pick(vec![0]));
    assert_eq!(s.st.player(A).life, 46);
    s.pass_all();
    assert_eq!(s.options().len(), 8);
    assert!(matches!(
        s.options()[0],
        OptionDesc::NameSticker {
            id: NameStickerId { sheet: 0, slot: 1 },
            ..
        }
    ));
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.options().len(), 5);
    s.respond(Response::Pick(vec![3]));
    assert_eq!(s.st.player(A).life, 49);
}
#[test]
fn counts_follow_the_normal_counter_and_private_library_paths() {
    let mut s = enters(scene(GROW, true));
    let object = s.find(A, Battlefield, NAME).unwrap();
    s.pass_all()
        .respond(Response::Pick(vec![0]))
        .respond(Response::Pick(vec![0]));
    assert_eq!(s.st.object(object).counters_of(CounterKind::PlusOne), 6);
    let mut s = enters(scene(LOOK, true));
    s.pass_all()
        .respond(Response::Pick(vec![1]))
        .respond(Response::Pick(vec![0]));
    assert_eq!(s.options().len(), 3);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::OrderBottom);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.zones.hands[0].len(), 1);
    assert_eq!(s.st.zones.libraries[0].len(), 9);
}
#[test]
fn unsupported_shapes_fail_closed() {
    for (from, to) in [
        ("Name | SubAbility", "Art | SubAbility"),
        ("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        ("Defined$ Self", "Defined$ Targeted"),
        ("Amount$ StickerUniqueVowels", "Amount$ 4"),
        ("Produced$ R", "Produced$ R U"),
        ("Origin$ Any", "Origin$ Hand"),
        ("Kind$ Name", "Kind$ Name | Optional$ True"),
    ] {
        let card = text(MANA).replace(from, to);
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
#[test]
fn cr_123_3b_controlling_the_trigger_does_not_let_you_sticker_a_borrowed_permanent() {
    let mut sc = scene(MANA, true);
    sc.card(B, Hand, "Test Owl Switch");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay();
    let spell = s.st.stack[0].id;
    s.pass()
        .cast("Test Owl Switch")
        .target_object(spell)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, B);
    let owl = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(chars(&s.st, owl).controller, B);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(available(&s.st, B).len(), 9);
    assert_eq!(s.st.player(B).mana_pool.total(), 0);
    assert!(s.st.object(owl).name_stickers.is_empty());
}

#[test]
fn cr_123_3_no_choice_when_all_nine_slots_are_occupied() {
    let mut sc = scene(MANA, true);
    let host = sc.card(A, Battlefield, "Island");
    for id in available(&sc.st, A) {
        engine_core::actions::execute(
            &mut sc.st,
            engine_core::actions::GameAction::PlaceNameSticker {
                player: A,
                object: host,
                id,
                after: 0,
            },
        );
    }
    let mut game = enters(sc);
    assert!(available(&game.st, A).is_empty());
    game.pass_all();
    assert_eq!(game.kind(), ChoiceKind::Priority);
    assert_eq!(game.st.player(A).mana_pool.total(), 0);
}
