//! D-2534. Sticker identity, layer-three timestamps and component changes.
use card_model::NameStickerSheet;
use engine_core::{
    ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute, move_object},
    layers::chars,
    player_view,
    stickers::{NameStickerId, available},
    testing::Scenario,
    zones::{LibraryPosition, Zone::*},
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const OWL: &str = "Test _____ Snow-Owl";
const RAIN: NameStickerId = NameStickerId { sheet: 0, slot: 0 };
const EMBER: NameStickerId = NameStickerId { sheet: 0, slot: 1 };
fn scene() -> Scenario {
    let mut cfg = GameConfig::commander(3);
    cfg.name_sticker_sheets.insert(
        A,
        (0..10)
            .map(|i| NameStickerSheet {
                names: ["Star Rain".into(), "Ember".into(), format!("Test{i}")],
            })
            .collect(),
    );
    let mut sc = Scenario::new(
        cfg,
        forge_test_catalog(
            &[
                "Name:Test _____ Snow-Owl\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nOracle:",
                "Name:Test Crest\nManaCost:1\nTypes:Creature Elk\nPT:4/4\nK:Mutate:1\nOracle:",
                "Name:Test Shatter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Test.",
                "Name:Test Mask\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | SetName$ Stag | Description$ Text.\nOracle:Text.",
                "Name:Test Stargate\nManaCost:2 W\nTypes:Creature Angel\nPT:2/3\nT:Mode$ Phase | Phase$ End of Turn | IsPresent$ Card.Self+YouCtrl+YouOwn | IsPresent2$ Creature.YouCtrl+YouOwn+namedTest Skyherald | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Pair | TriggerDescription$ Text.\nSVar:Pair:DB$ Meld | Primary$ Test Stargate | Secondary$ Test Skyherald | Name$ Test Joint\nMeldPair:Test Skyherald\nAlternateMode:Meld\nOracle:Text.\nALTERNATE\nName:Test Joint\nManaCost:no cost\nTypes:Creature Angel\nPT:9/9\nOracle:Text.",
                "Name:Test Skyherald\nManaCost:1 W\nTypes:Creature Angel\nPT:2/2\nMeldPair:Test Stargate\nAlternateMode:Meld\nOracle:Text.",
                "Name:Test Toll\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ Opponent | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.",
                "Name:Test Copy\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.",
            ],
            &[],
        ),
        2534,
    );
    for p in [A, B, PlayerId(2)] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Forest");
    sc
}

fn place(st: &mut GameState, object: ObjectId, id: NameStickerId, after: u32) {
    execute(
        st,
        GameAction::PlaceNameSticker {
            player: A,
            object,
            id,
            after,
        },
    );
}

#[test]
fn cr_123_3_slots_belong_to_the_owner_and_count_words_in_order() {
    let mut sc = scene();
    let owl = sc.card(A, Battlefield, OWL);
    sc.st.objects.get_mut(&owl).unwrap().controller = B;
    let wrong = sc.card(B, Battlefield, OWL);
    let mut st = sc.build();
    assert_eq!(available(&st, A).len(), 9);
    assert!(available(&st, B).is_empty());
    place(&mut st, wrong, RAIN, 0);
    place(&mut st, owl, RAIN, 3);
    place(&mut st, owl, NameStickerId { sheet: 3, slot: 1 }, 0);
    assert_eq!(available(&st, A).len(), 9);
    place(&mut st, owl, RAIN, 1);
    place(&mut st, owl, RAIN, 0);
    place(&mut st, owl, EMBER, 2);
    assert_eq!(chars(&st, owl).name, "Test Star Ember Rain Snow-Owl");
    let duplicate = NameStickerId { sheet: 2, slot: 0 };
    assert!(available(&st, A).contains(&duplicate));
    assert_eq!(available(&st, A).len(), 7);
    assert_eq!(st.object(owl).name_stickers.len(), 2);
    let saved = load_json(&save_json(&st)).unwrap();
    assert_eq!(saved.state_hash(), st.state_hash());
    let view = player_view(&saved, B);
    let shown = view.battlefield.iter().find(|o| o.id == owl).unwrap();
    assert_eq!(shown.controller, B);
    assert_eq!(shown.name, "Test Star Ember Rain Snow-Owl");
    assert_eq!(shown.name_stickers, st.object(owl).name_stickers);
}

#[test]
fn cr_123_5_only_hidden_zones_release_the_slot() {
    for hidden in [Hand, Library] {
        let mut sc = scene();
        let owl = sc.card(A, Battlefield, OWL);
        let mut st = sc.build();
        place(&mut st, owl, RAIN, 2);
        let grave = move_object(&mut st, owl, Graveyard, LibraryPosition::Top, None);
        assert_eq!(chars(&st, grave).name, "Test Snow-Owl Star Rain");
        assert_eq!(
            player_view(&st, B).players[0].graveyard[0].name,
            "Test Snow-Owl Star Rain"
        );
        let exiled = move_object(&mut st, grave, Exile, LibraryPosition::Top, None);
        assert_eq!(player_view(&st, B).exile[0].name, "Test Snow-Owl Star Rain");
        assert!(!available(&st, A).contains(&RAIN));
        let moved = move_object(&mut st, exiled, hidden, LibraryPosition::Top, None);
        assert!(available(&st, A).contains(&RAIN));
        assert!(st.object(moved).name_stickers.is_empty());
        assert_eq!(chars(&st, moved).name, OWL);
    }
}

#[test]
fn cr_123_6c_a_later_name_change_overwrites_but_does_not_remove_stickers() {
    let mut sc = scene();
    let owl = sc.card(A, Battlefield, OWL);
    sc.card(A, Hand, "Test Mask");
    let mut s = Script::new(sc.build());
    place(&mut s.st, owl, RAIN, 2);
    s.cast("Test Mask").target_object(owl).pay().pass_all();
    let mask = s.find(A, Battlefield, "Test Mask").unwrap();
    assert_eq!(chars(&s.st, owl).name, "Stag");
    place(&mut s.st, owl, EMBER, 1);
    assert_eq!(chars(&s.st, owl).name, "Stag Ember");
    execute(&mut s.st, GameAction::NewTimestamp { object: mask });
    assert_eq!(chars(&s.st, owl).name, "Stag");
    move_object(&mut s.st, mask, Graveyard, LibraryPosition::Top, None);
    assert_eq!(chars(&s.st, owl).name, "Test Ember Snow-Owl Star Rain");
}

#[test]
fn cr_707_copies_do_not_acquire_stickers() {
    let mut sc = scene();
    let owl = sc.card(A, Battlefield, OWL);
    sc.card(A, Hand, "Test Copy");
    let mut s = Script::new(sc.build());
    place(&mut s.st, owl, RAIN, 2);
    s.cast("Test Copy").target_object(owl).pay().pass_all();
    let copy =
        s.st.objects
            .values()
            .find(|o| o.is_token && o.zone == Battlefield)
            .unwrap();
    assert!(copy.name_stickers.is_empty());
    assert_eq!(chars(&s.st, copy.id).name, OWL);
    assert_eq!(available(&s.st, A).len(), 8);
}

#[test]
fn cr_123_5c_merged_cards_stay_together_for_the_choice_then_separate() {
    for above in [false, true] {
        let mut sc = scene();
        let owl = sc.card(A, Battlefield, OWL);
        sc.cards(A, Hand, &["Test Crest", "Test Shatter"]);
        let mut s = Script::new(sc.build());
        place(&mut s.st, owl, RAIN, 1);
        s.cast_with("Test Crest")
            .target_object(owl)
            .pay()
            .pass_all();
        s.pick("place mutation", |_, o| *o == OptionDesc::Mutate { above });
        place(&mut s.st, owl, EMBER, 0);
        s.cast("Test Shatter").target_object(owl).pay().pass_all();
        s.respond(Response::Order(vec![1, 0]));
        assert_eq!(s.kind(), ChoiceKind::ChooseStickerComponent { object: owl });
        assert_eq!(s.who(), A);
        assert_eq!(s.options().len(), 2);
        assert_eq!(s.st.object(owl).zone, Battlefield);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.respond(Response::Pick(vec![1]));
        let bottom = if above { OWL } else { "Test Crest" };
        let top = if above { "Test Crest" } else { OWL };
        let received = s.find(A, Graveyard, bottom).unwrap();
        let plain = s.find(A, Graveyard, top).unwrap();
        assert_eq!(s.st.object(received).name_stickers.len(), 2);
        assert_eq!(s.st.object(plain).name_stickers.len(), 0);
        assert_eq!(chars(&s.st, plain).name, top);
        assert!(
            chars(&s.st, received)
                .name
                .starts_with("Ember Test Star Rain ")
        );
        assert_eq!(available(&s.st, A).len(), 7);
    }
}
#[test]
fn cr_800_4a_default_controller_leaving_uses_the_same_recipient_choice() {
    let mut sc = scene();
    let owl = sc.card(A, Battlefield, OWL);
    sc.st.objects.get_mut(&owl).unwrap().controller = B;
    sc.life(B, 1);
    sc.cards(A, Hand, &["Test Crest", "Test Toll"]);
    let mut s = Script::new(sc.build());
    place(&mut s.st, owl, RAIN, 1);
    s.cast_with("Test Crest")
        .target_object(owl)
        .pay()
        .pass_all();
    s.pick("place mutation", |_, o| {
        *o == OptionDesc::Mutate { above: false }
    });
    assert_eq!(chars(&s.st, owl).controller, B);
    s.cast("Test Toll").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseStickerComponent { object: owl });
    assert_eq!(s.who(), A);
    assert!(!s.st.player(B).has_lost);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Pick(vec![1]));
    assert!(s.st.player(B).has_lost);
    let crest = s.find(A, Exile, "Test Crest").unwrap();
    let plain = s.find(A, Exile, OWL).unwrap();
    assert_eq!(chars(&s.st, crest).name, "Test Star Rain Crest");
    assert_eq!(chars(&s.st, plain).name, OWL);
    assert_eq!(available(&s.st, A).len(), 8);
    assert_eq!(
        s.count(|e| matches!(e,engine_core::Event::PlayerLeftGame{player} if *player == B)),
        1
    );
}
#[test]
fn cr_123_5a_meld_sorts_stickers_from_both_cards_by_original_timestamp() {
    let mut sc = scene();
    let first = sc.card(A, Battlefield, "Test Stargate");
    let other = sc.card(A, Battlefield, "Test Skyherald");
    sc.card(A, Hand, "Test Shatter");
    let mut st = sc.build();
    place(&mut st, first, RAIN, 1);
    place(&mut st, other, EMBER, 1);
    let first = move_object(&mut st, first, Exile, LibraryPosition::Top, None);
    let other = move_object(&mut st, other, Exile, LibraryPosition::Top, None);
    let engine_core::actions::ActionResult::Moved(joined) = execute(
        &mut st,
        GameAction::MoveZone {
            object: first,
            to: Battlefield,
            position: LibraryPosition::Top,
            controller: Some(A),
            tapped: false,
            counters: Vec::new(),
            face: 1,
            copy: None,
            entering: None,
            meld: Some(engine_core::meld::MeldMove::Join(other)),
        },
    ) else {
        panic!("expected meld")
    };
    assert_eq!(chars(&st, joined).name, "Test Ember Star Rain Joint");
    assert_eq!(available(&st, A).len(), 7);
    let mut s = Script::new(st);
    s.cast("Test Shatter")
        .target_object(joined)
        .pay()
        .pass_all();
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseStickerComponent { object: joined }
    );
    s.respond(Response::Pick(vec![1]));
    let gate = s.find(A, Graveyard, "Test Stargate").unwrap();
    let herald = s.find(A, Graveyard, "Test Skyherald").unwrap();
    assert_eq!(chars(&s.st, gate).name, "Test Stargate");
    assert_eq!(chars(&s.st, herald).name, "Test Ember Star Rain Skyherald");
    assert_eq!(available(&s.st, A).len(), 7);
}

#[test]
fn cr_702_26_a_phased_out_card_retains_its_slot() {
    let mut sc = scene();
    let owl = sc.card(A, Battlefield, OWL);
    let mut st = sc.build();
    place(&mut st, owl, RAIN, 0);
    execute(&mut st, GameAction::PhaseOut { objects: vec![owl] });
    assert!(!available(&st, A).contains(&RAIN));
    assert!(!player_view(&st, B).battlefield.iter().any(|o| o.id == owl));
    execute(&mut st, GameAction::PhaseIn { objects: vec![owl] });
    assert_eq!(chars(&st, owl).name, "Star Rain Test Snow-Owl");
    assert_eq!(available(&st, A).len(), 8);
}
