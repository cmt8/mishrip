//! D-2500. CR 400.7e, 406.3b, 603.10a, 608.2g. Invented scripts.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MARK: &str = "Name:Test Cinder Mark\nManaCost:0\nTypes:Instant\n\
A:SP$ PutCounter | ValidTgts$ Creature.!token | TargetMin$ 0 | TargetMax$ 1 | CounterType$ GHOSTFORM | CounterNum$ 1 | SubAbility$ Change | SpellDescription$ Text.\n\
SVar:Change:DB$ Animate | Defined$ Targeted | Duration$ Permanent | Triggers$ Watch\n\
SVar:Watch:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard,Exile | ValidCard$ Card.Self | Execute$ Lift | TriggerDescription$ Text.\n\
SVar:Lift:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard,Exile | Destination$ Hand | SubAbility$ Flock\n\
SVar:Flock:DB$ Token | TokenScript$ test_swift | TokenOwner$ TriggeredCardController\nOracle:Text.";
const TOKEN: &str =
    "Name:Test Swift Token\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nK:Flying\nOracle:Flying";
const STEAL: &str = "Name:Test Cinder Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
const BREAK: &str = "Name:Test Swift Snuff\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Swift Banish\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const VOID: &str = "Name:Test Sweep Away\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Exile target creature card from a graveyard.";
const BIRD: &str = "Name:Test Storm Swift\nManaCost:6 U\nTypes:Legendary Creature Bird\nPT:2/2\nK:Foretell:U\nOracle:Foretell {U}";
const SEER: &str = "Name:Test Gale Seer\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
A:AB$ Effect | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | Ultimate$ True | Name$ Emblem — Test Gale Seer | Duration$ Permanent | Triggers$ Dawn | SpellDescription$ You get an emblem.\n\
SVar:Dawn:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Command | OptionalDecider$ You | Execute$ Gift | TriggerDescription$ Text.\n\
SVar:Gift:DB$ Play | Valid$ Card.Legendary+YouOwn | ValidSA$ Spell | ValidZone$ Hand,Graveyard,Exile | WithoutManaCost$ True\nOracle:−2: You get an emblem.";
const SHORE: &str = "Name:Test Swift Shore\nManaCost:no cost\nTypes:Legendary Land\nOracle:";

fn scene(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(cards, &[("test_swift", TOKEN)]),
        2500,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}

#[test]
fn the_last_controller_gets_the_token_and_the_owner_gets_the_card() {
    for (spell, zone) in [
        ("Test Swift Snuff", Graveyard),
        ("Test Swift Banish", Exile),
    ] {
        let mut sc = scene(&[MARK, BIRD, STEAL, BREAK, EXILE]);
        let bird = sc.card(A, Battlefield, "Test Storm Swift");
        sc.cards(A, Hand, &["Test Cinder Mark", spell]);
        sc.card(B, Hand, "Test Cinder Theft");
        let mut s = Script::new(sc.build());
        s.cast("Test Cinder Mark")
            .target_object(bird)
            .pay()
            .pass_all();
        s.pass()
            .cast("Test Cinder Theft")
            .target_object(bird)
            .pay()
            .pass_all();
        s.cast(spell).target_object(bird).pay().pass_all();
        assert!(s.find(A, zone, "Test Storm Swift").is_some());
        assert_eq!(s.st.stack.len(), 1);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut copy] {
            game.pass_all();
            assert!(game.find(A, Hand, "Test Storm Swift").is_some());
            assert!(game.find(B, Battlefield, "Test Swift Token").is_some());
        }
        assert_eq!(save_json(&s.st), save_json(&copy.st));
    }
}

#[test]
fn moving_the_dead_card_again_still_leaves_a_token() {
    let mut sc = scene(&[MARK, BIRD, BREAK, VOID]);
    let bird = sc.card(A, Battlefield, "Test Storm Swift");
    sc.cards(
        A,
        Hand,
        &["Test Cinder Mark", "Test Swift Snuff", "Test Sweep Away"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Cinder Mark")
        .target_object(bird)
        .pay()
        .pass_all()
        .cast("Test Swift Snuff")
        .target_object(bird)
        .pay()
        .pass_all()
        .cast("Test Sweep Away")
        .target("Test Storm Swift")
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Test Storm Swift").is_some());
    assert!(s.find(A, Battlefield, "Test Swift Token").is_some());
}

fn dawn(s: &mut Script) {
    s.cast("Test Gale Seer")
        .pay()
        .pass_all()
        .activate("Test Gale Seer")
        .pay()
        .pass_all();
    for _ in 0..48 {
        if matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }) {
            assert_eq!(
                (s.who(), s.st.turn.active, s.st.turn.step),
                (A, A, Step::Upkeep)
            );
            return;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    panic!("missing upkeep offer");
}

#[test]
fn exactly_one_legendary_spell_across_all_three_zones() {
    let mut sc = scene(&[SEER, BIRD, SHORE, BREAK]);
    sc.cards(A, Hand, &["Test Gale Seer", "Test Swift Snuff"]);
    let hand = sc.card(A, Hand, "Test Storm Swift");
    let grave = sc.card(A, Graveyard, "Test Storm Swift");
    let exile = sc.card(A, Exile, "Test Storm Swift");
    sc.card(A, Exile, "Test Swift Shore");
    sc.card(B, Exile, "Test Storm Swift");
    // CR 406.3b. Owning a face-down card does not give permission to look.
    let hidden = sc.card(A, Exile, "Test Storm Swift");
    sc.st.objects.get_mut(&hidden).unwrap().face_down = Some(card_model::FaceDown::Exiled);
    let mut s = Script::new(sc.build());
    dawn(&mut s);
    assert_eq!(s.options().len(), 3, "{:?}", s.options());
    for id in [hand, grave, exile] {
        let mut game = Script::new(load_json(&save_json(&s.st)).unwrap());
        game.pick("one spell", |_, o| *o == OptionDesc::Card { card: id })
            .pay();
        assert_eq!(game.kind(), ChoiceKind::Priority);
        assert_eq!(game.st.stack.len(), 1);
        game.pass_all();
        assert!(game.find(A, Battlefield, "Test Storm Swift").is_some());
    }
    s.respond(Response::Pick(vec![]));
    assert!(s.st.stack.is_empty());
}

#[test]
fn foretelling_does_not_make_the_unselected_spell_public() {
    let mut sc = scene(&[SEER, BIRD]);
    sc.card(A, Hand, "Test Gale Seer");
    sc.cards(A, Battlefield, &["Island", "Island"]);
    let hand = sc.card(A, Hand, "Test Storm Swift");
    let mut s = Script::new(sc.build());
    s.pick("foretell", |_, o| *o == OptionDesc::Foretell { card: hand })
        .pay();
    let card = s.st.zones.exile[0];
    dawn(&mut s);
    assert_eq!(s.options(), &[OptionDesc::Card { card }]);
    let mut game = Script::new(load_json(&save_json(&s.st)).unwrap());
    game.pick("the foretold spell", |_, o| *o == OptionDesc::Card { card })
        .pay()
        .pass_all();
    assert!(game.find(A, Battlefield, "Test Storm Swift").is_some());
    s.respond(Response::Pick(vec![]));
    assert_eq!(
        s.st.object(card).face_down,
        Some(card_model::FaceDown::Foretell)
    );
}

#[test]
fn a_private_hand_gets_an_offer_even_without_an_eligible_spell() {
    let mut sc = scene(&[SEER, BREAK]);
    sc.cards(A, Hand, &["Test Gale Seer", "Test Swift Snuff"]);
    let mut s = Script::new(sc.build());
    dawn(&mut s);
    assert!(s.options().is_empty());
    s.respond(Response::Pick(vec![]));
}

#[test]
fn do_not_broaden_the_permission() {
    for bad in [
        SEER.replace("Card.Legendary+YouOwn", "Card.Legendary+OppOwn"),
        SEER.replace("Hand,Graveyard,Exile", "Hand,Graveyard,Command"),
        SEER.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        SEER.replace("OptionalDecider$ You | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

const FLARE: &str = "Name:Test Cinder Flare\nManaCost:2\nTypes:Creature Elemental\nPT:1/2\nK:Mutate:1\nOracle:Mutate {1}";
#[test]
fn a_merged_permanent_returns_both_cards_and_supplies_one_trigger_per_grant() {
    let mut sc = scene(&[MARK, BIRD, EXILE, FLARE]);
    let bird = sc.card(A, Battlefield, "Test Storm Swift");
    sc.card(A, Battlefield, "Forest");
    sc.cards(
        A,
        Hand,
        &[
            "Test Cinder Mark",
            "Test Cinder Mark",
            "Test Swift Banish",
            "Test Cinder Flare",
        ],
    );
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        s.cast("Test Cinder Mark")
            .target_object(bird)
            .pay()
            .pass_all();
    }
    s.cast_with("Test Cinder Flare")
        .target_object(bird)
        .pay()
        .pass_all()
        .pick("under", |_, o| *o == OptionDesc::Mutate { above: false })
        .cast("Test Swift Banish")
        .target_object(bird)
        .pay()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::OrderMeld { .. }));
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    for name in ["Test Cinder Flare", "Test Storm Swift"] {
        assert!(s.find(A, Hand, name).is_some(), "{name}");
    }
    assert_eq!(s.st.zones.battlefield.len(), 2);
    s.pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 3);
}

const MODAL: &str = "Name:Test Cinder Glass\nManaCost:5\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Storm Lens\nManaCost:6\nTypes:Legendary Artifact\nOracle:";
#[test]
fn the_filter_uses_the_proposed_spell_face() {
    let mut sc = scene(&[SEER, MODAL]);
    sc.card(A, Hand, "Test Gale Seer");
    let card = sc.card(A, Graveyard, "Test Cinder Glass");
    let mut s = Script::new(sc.build());
    dawn(&mut s);
    assert_eq!(s.options(), &[OptionDesc::CastFace { card, face: 1 }]);
    s.respond(Response::Pick(vec![0])).pay().pass_all();
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .any(|&id| s.st.object(id).face == 1)
    );
}
