//! D-538. See docs/rules-notes/d538-reveal-additional.md.
mod knowledge;
use engine_core::client::Seat;
use engine_core::mana::ManaType::Black;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, player_view, seat_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BOLT: &str = "Name:Test Wind Lance\nManaCost:1\nTypes:Instant\n\
A:SP$ ChangeZone | Cost$ 1 Reveal<1/Creature.Colorless> | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | ConditionCheckSVar$ M | ConditionSVarCompare$ LEN | SpellDescription$ Text.\n\
SVar:N:Revealed$CardPower\nSVar:M:Targeted$CardPower\nOracle:Reveal a colorless creature card. Text.";
const DUST: &str = "Name:Test Blank Slate\nManaCost:1\nTypes:Sorcery\n\
A:SP$ ChangeZoneAll | Cost$ 1 Reveal<1/Creature.Colorless/colorless creature> | ChangeType$ Creature.cmcLTX,Planeswalker.cmcLTX | Origin$ Battlefield | Destination$ Exile | SpellDescription$ Text.\n\
SVar:X:Revealed$CardManaCost\nOracle:Reveal a colorless creature card. Text.";
const CAT: &str = "Name:Test Bench Cat\nManaCost:3\nTypes:Creature Cat\nPT:2/2\nOracle:";
const FOX: &str = "Name:Test Small Fox\nManaCost:2\nTypes:Creature Fox\nPT:3/1\nOracle:";
const SILK: &str = "Name:Test Silk\nManaCost:U\nTypes:Creature Insect\nPT:1/1\nOracle:";
const ROCK: &str = "Name:Test Granite\nManaCost:0\nTypes:Artifact\nOracle:";
const QUILL: &str = "Name:Test Quill\nManaCost:1\nTypes:Creature Imp\nPT:2/2\nA:AB$ Mana | Cost$ Discard<1/Card> | Produced$ B | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn scene(mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[BOLT, DUST, CAT, FOX, SILK, ROCK, QUILL, COPY], &[]),
        538,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &vec!["Forest"; mana]);
    sc
}
fn reveal(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::RevealCost);
    s.pick("reveal", |_, o| *o == OptionDesc::Card { card: id });
}
fn public(s: &Script, id: ObjectId) -> bool {
    seat_view(&s.st, Seat::Spectator)
        .revealed
        .iter()
        .any(|o| o.id == id)
}
#[test]
fn cr_701_20a_only_the_selected_card_becomes_public_for_the_cast() {
    for name in ["Test Bench Cat", "Test Small Fox"] {
        let mut sc = scene(1);
        sc.cards(
            A,
            Hand,
            &[
                "Test Wind Lance",
                "Test Bench Cat",
                "Test Small Fox",
                "Test Silk",
                "Test Granite",
            ],
        );
        sc.card(B, Battlefield, "Test Small Fox");
        let mut s = Script::new(sc.build());
        let shown = s.find(A, Hand, name).unwrap();
        s.cast("Test Wind Lance");
        assert_eq!(s.options().len(), 2);
        assert!(player_view(&s.st, B).decision.is_none());
        assert!(!public(&s, shown));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            reveal(g, shown);
            assert!(public(g, shown));
            assert_eq!(player_view(&g.st, B).revealed.len(), 1);
            g.target("Test Small Fox").pay();
            assert!(public(g, shown));
            *g = Script::new(load_json(&save_json(&g.st)).unwrap());
            g.pass_all();
            assert!(!public(g, shown));
            assert_eq!(
                g.find(B, Exile, "Test Small Fox").is_some(),
                name == "Test Small Fox"
            );
            assert_eq!(g.st.object(shown).zone, Hand);
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn cr_601_2g_reserve_the_revealed_card_through_mana_production() {
    for extra in [false, true] {
        let mut sc = scene(0);
        sc.card(A, Battlefield, "Test Quill");
        sc.card(A, Hand, "Test Blank Slate");
        let shown = sc.card(A, Hand, "Test Bench Cat");
        if extra {
            sc.card(A, Hand, "Test Granite");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Blank Slate"), extra);
        if extra {
            s.cast("Test Blank Slate");
            reveal(&mut s, shown);
            s.tap("Test Quill", Black);
            assert_eq!(s.options().len(), 1);
            s.pick(
                "discard another",
                |_, o| matches!(o,OptionDesc::Card{card}if *card!=shown),
            )
            .pay()
            .pass_all();
            assert_eq!(s.st.object(shown).zone, Hand);
            assert!(s.find(A, Graveyard, "Test Granite").is_some());
        }
    }
}
#[test]
fn cr_608_2h_use_last_information_after_departure_and_current_mana_values() {
    let mut sc = scene(1);
    sc.card(A, Battlefield, "Test Quill");
    sc.card(A, Hand, "Test Blank Slate");
    let cat = sc.card(A, Hand, "Test Bench Cat");
    sc.cards(
        B,
        Battlefield,
        &["Test Granite", "Test Bench Cat", "Test Small Fox"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Blank Slate");
    reveal(&mut s, cat);
    s.tap("Forest", engine_core::mana::ManaType::Green)
        .pay()
        .tap("Test Quill", Black);
    s.pick("discard", |_, o| *o == OptionDesc::Card { card: cat });
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Bench Cat").is_some());
    assert!(s.find(B, Battlefield, "Test Bench Cat").is_some());
    assert!(s.find(B, Battlefield, "Test Granite").is_some());
    assert!(s.find(B, Exile, "Test Small Fox").is_some());
    assert!(s.find(A, Exile, "Test Quill").is_some());
}
#[test]
fn cr_707_10_a_copy_inherits_the_payment_without_a_new_reveal() {
    let mut sc = scene(1);
    sc.cards(A, Hand, &["Test Blank Slate", "Test Mirror"]);
    let cat = sc.card(A, Hand, "Test Bench Cat");
    sc.card(B, Battlefield, "Test Small Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Blank Slate");
    reveal(&mut s, cat);
    s.pay()
        .cast("Test Mirror")
        .target("Test Blank Slate")
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert!(s.find(B, Exile, "Test Small Fox").is_some());
    assert!(public(&s, cat));
    s.pass_all();
    assert!(!public(&s, cat));
}
#[test]
fn reject_unsupported_prices_comparisons_and_effects() {
    for text in [
        BOLT.replace("Reveal<1", "Reveal<2"),
        BOLT.replace("Creature.Colorless", "Creature"),
        BOLT.replace("Revealed$CardPower", "Revealed$CardToughness"),
        BOLT.replace("LEN", "LTN"),
        DUST.replace("cmcLTX", "cmcLEX"),
        DUST.replace("SpellDescription$", "SubAbility$ More | SpellDescription$"),
        DUST.replace("Cost$ 1", "Cost$ 2"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}

// An additional cost is publicly revealed before target selection.
// Check that every observer learned the identity from an actual event.
#[test]
fn each_seat_can_account_for_the_payment_during_target_selection() {
    let mut sc = scene(1);
    sc.cards(
        A,
        Hand,
        &["Test Wind Lance", "Test Bench Cat", "Test Small Fox"],
    );
    sc.card(B, Battlefield, "Test Small Fox");
    let start = sc.build();
    let mut s = Script::new(start.clone());
    let card = s.find(A, Hand, "Test Bench Cat").unwrap();
    s.cast("Test Wind Lance");
    reveal(&mut s, card);
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    for seat in [Seat::Spectator, Seat::Player(B)] {
        let mut model = knowledge::Model::new(&start, seat);
        let mut client = engine_core::client::EventView::new(&start, seat);
        for event in &s.events {
            model.check(event, &client.redact(std::slice::from_ref(event)));
        }
        let view = seat_view(&s.st, seat);
        model.check_view(&s.st, &view);
        assert_eq!(view.revealed.len(), 1);
        assert_eq!(view.revealed[0].id, card);
    }
}
