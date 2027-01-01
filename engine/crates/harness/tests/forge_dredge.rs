//! D-262. Invented scripts. See docs/rules-notes/d262-dredge.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const STILL: &str =
    "Name:Test Silt\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nK:Dredge:2\nOracle:Dredge 2";
const SAND: &str =
    "Name:Test Sand\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nK:Dredge:1\nOracle:Dredge 1";
const ONE: &str = "Name:Test Review\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Draw a card.";
const TWO: &str = "Name:Test Repeat\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Draw two cards.";

fn game(extra: &[&str]) -> Scenario {
    let mut cards = vec![STILL, SAND, ONE, TWO];
    cards.extend_from_slice(extra);
    Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        262,
    )
}
fn dredge(s: &mut Script, card: ObjectId, n: u32) {
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick("mill and return", |_, o| {
        *o == OptionDesc::Dredge { card, n }
    })
    .keep_graveyard_order();
}
fn decline(s: &mut Script) {
    s.pick("draw normally", |_, o| *o == OptionDesc::Decline);
}

#[test]
fn cr_702_52b_check_library_size_and_graveyard_before_the_turn_draw() {
    for n in 1..=2 {
        let mut sc = game(&[]);
        sc.turn(P, Step::Upkeep);
        sc.st.turn.turn_number = 3; // CR 103.8a. The opening draw was skipped.
        sc.library(P, "Forest", n);
        let card = sc.card(P, Graveyard, "Test Silt");
        sc.card(P, Battlefield, "Test Sand");
        sc.card(Q, Graveyard, "Test Sand");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Draw);
        if n == 2 {
            assert_eq!(s.options().len(), 2);
            dredge(&mut s, card, 2);
            assert!(s.find(P, Hand, "Test Silt").is_some());
            assert_eq!(s.st.player(P).drawn_this_turn, 0);
            assert_eq!(s.st.zones.graveyards[0].len(), 2);
            assert!(s.st.zones.libraries[0].is_empty());
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.player(P).drawn_this_turn, 1);
            assert!(s.find(P, Hand, "Forest").is_some());
            assert_eq!(s.st.object(card).zone, Graveyard);
        }
    }
}

#[test]
fn cr_121_6b_the_first_mill_can_enable_dredge_on_the_second_draw() {
    let mut sc = game(&[]);
    sc.card(P, Hand, "Test Repeat");
    let original = sc.card(P, Graveyard, "Test Silt");
    sc.library(P, "Forest", 2);
    sc.card(P, Library, "Test Sand");
    let mut s = Script::new(sc.build());
    s.cast("Test Repeat").pay().pass_all();
    assert_eq!(s.options().len(), 2);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    dredge(&mut s, original, 2);
    let newly_milled = s.find(P, Graveyard, "Test Sand").unwrap();
    assert!(s.find(P, Hand, "Test Silt").is_some());
    assert_eq!(s.st.zones.libraries[0].len(), 1);
    dredge(&mut s, newly_milled, 1);
    assert_eq!(s.st.player(P).drawn_this_turn, 0);
    assert!(s.find(P, Hand, "Test Sand").is_some());
    assert!(s.st.zones.libraries[0].is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn cr_121_2_declining_only_applies_to_one_draw_and_rechecks_the_size() {
    for n in 2..=3 {
        let mut sc = game(&[]);
        sc.card(P, Hand, "Test Repeat");
        let card = sc.card(P, Graveyard, "Test Silt");
        sc.library(P, "Forest", n);
        let mut s = Script::new(sc.build());
        s.cast("Test Repeat").pay().pass_all();
        decline(&mut s);
        if n == 3 {
            dredge(&mut s, card, 2);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(P).drawn_this_turn, if n == 3 { 1 } else { 2 });
        assert_eq!(s.find(P, Hand, "Test Silt").is_some(), n == 3);
        assert!(s.st.zones.libraries[0].is_empty());
    }
}

#[test]
fn cr_121_2c_the_active_player_finishes_all_draws_before_the_next_player() {
    let group = "Name:Test Pair\nManaCost:0\nTypes:Instant\nA:SP$ Draw | Defined$ Player | NumCards$ 2 | SpellDescription$ Text.\nOracle:Each player draws two cards.";
    let mut sc = game(&[group]);
    sc.turn(Q, Step::PrecombatMain);
    sc.card(P, Hand, "Test Pair");
    let mut cards = Vec::new();
    for p in [P, Q] {
        sc.library(p, "Forest", 3);
        cards.push(sc.card(p, Graveyard, "Test Sand"));
    }
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Pair").pay().pass_all();
    assert_eq!(s.who(), Q);
    decline(&mut s);
    assert_eq!(s.who(), Q);
    dredge(&mut s, cards[1], 1);
    assert_eq!(s.who(), P);
    assert_eq!(s.st.player(Q).drawn_this_turn, 1);
    assert_eq!(s.st.player(P).drawn_this_turn, 0);
    dredge(&mut s, cards[0], 1);
    assert_eq!(s.st.player(P).drawn_this_turn, 1);
}

#[test]
fn cr_611_3a_graveyard_grant_only_applies_to_your_matching_cards() {
    let conduit = "Name:Test Channel\nManaCost:0\nTypes:Enchantment\n\
        S:Mode$ Continuous | AffectedZone$ Graveyard | Affected$ Land.YouOwn | AddKeyword$ Dredge:2 | Description$ Text.\nOracle:Land cards in your graveyard have dredge 2.";
    let mut sc = game(&[conduit]);
    sc.card(P, Battlefield, "Test Channel");
    sc.card(P, Hand, "Test Review");
    sc.card(P, Graveyard, "Test Review");
    sc.card(Q, Graveyard, "Mountain");
    let land = sc.card(P, Graveyard, "Island");
    sc.library(P, "Forest", 2);
    let mut s = Script::new(sc.build());
    s.cast("Test Review").pay().pass_all();
    assert_eq!(s.options().len(), 2);
    dredge(&mut s, land, 2);
    assert!(s.find(P, Hand, "Island").is_some());
    assert_eq!(s.st.player(P).drawn_this_turn, 0);
}

#[test]
fn cr_614_6_a_milled_card_can_be_exiled_instead() {
    let ash = "Name:Test Ash\nManaCost:1\nTypes:Artifact\n\
        R:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Exile | Description$ Text.\n\
        SVar:Exile:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:If this artifact would be put into a graveyard from anywhere, exile it instead.";
    let mut sc = game(&[ash]);
    sc.card(P, Library, "Test Ash");
    sc.card(P, Hand, "Test Review");
    let card = sc.card(P, Graveyard, "Test Sand");
    let mut s = Script::new(sc.build());
    s.cast("Test Review").pay().pass_all();
    dredge(&mut s, card, 1);
    assert!(s.find(P, Exile, "Test Ash").is_some());
    assert!(s.find(P, Hand, "Test Sand").is_some());
}

#[test]
fn malformed_dredge_numbers_stay_blocked() {
    for value in ["", "0", "X", "-1", "+2", "1:Extra", "5000000000"] {
        let invalid = STILL.replace("Dredge:2", &format!("Dredge:{value}"));
        assert!(!forge_test_blockers(&invalid).is_empty(), "{value}");
    }
}
