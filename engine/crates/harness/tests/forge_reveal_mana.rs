//! D-1141. CR 601.2a, 605.3b, 701.20. Reveal any number for mana.
mod knowledge;
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    mana::ManaType::Colorless,
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOUNDRY: &str = "Name:Test Open Foundry\nManaCost:3\nTypes:Artifact Creature Construct\nPT:1/3\n\
A:AB$ Reveal | Cost$ T | RevealValid$ Card.Artifact+YouCtrl | AnyNumber$ True | RememberRevealed$ True | SubAbility$ Supply | SpellDescription$ Text.\n\
SVar:Supply:DB$ Mana | Produced$ C | Amount$ N | SubAbility$ End\n\
SVar:N:Remembered$Amount/Twice\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:{T}: Reveal any number of artifact cards in your hand. Add {C}{C} for each card revealed this way.";
const SLATE: &str = "Name:Test Foundry Slate\nManaCost:0\nTypes:Artifact\nOracle:";
const STAR: &str = "Name:Test Foundry Star\nManaCost:4\nTypes:Artifact\nOracle:";
const LEAF: &str = "Name:Test Foundry Leaf\nManaCost:1\nTypes:Creature Plant\nPT:2/1\nOracle:";
const DOUBLE: &str = "Name:Test Foundry Mirror\nManaCost:4\nTypes:Enchantment\n\
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Permanent | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceMana | ReplaceAmount$ 2\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[FOUNDRY, SLATE, STAR, LEAF, DOUBLE], &[]),
        1141,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn pool(s: &Script) -> u32 {
    s.st.player(A).mana_pool.amounts[Colorless.index()]
}
#[test]
fn privately_pick_any_subset_then_reveal_only_those_cards() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, "Test Open Foundry");
    let cards = sc.cards(
        A,
        Hand,
        &[
            "Test Foundry Slate",
            "Test Foundry Star",
            "Test Foundry Leaf",
        ],
    );
    sc.card(B, Hand, "Test Foundry Slate");
    let st = sc.build();
    let words = rules_text(st.card_def(source)).join(" ");
    assert!(words.contains("Reveal any number of artifact cards in your hand. Add {C}{C} for each card revealed this way."),"{words}");
    let mut s = Script::new(st.clone());
    s.tap("Test Open Foundry", Colorless);
    assert!(s.st.object(source).tapped);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::RevealForMana);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Card { card: cards[0] },
            OptionDesc::Card { card: cards[1] }
        ]
    );
    for seat in [Seat::Spectator, Seat::Player(B)] {
        let model = knowledge::Model::new(&st, seat);
        model.check_view(&s.st, &seat_view(&s.st, seat));
    }
    for picks in [vec![], vec![1], vec![0, 1]] {
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        let selected: Vec<_> = picks.iter().map(|&i| cards[i]).collect();
        replay.respond(Response::Pick(picks));
        assert_eq!(pool(&replay), 2 * selected.len() as u32);
        assert_eq!(
            replay.count(|e| matches!(e, Event::Revealed { .. })),
            usize::from(!selected.is_empty())
        );
        if !selected.is_empty() {
            assert_eq!(
                replay.count(|e| matches!(e,Event::Revealed{player:A,cards}if *cards==selected)),
                1
            );
        }
        assert!(cards.iter().all(|&id| replay.st.object(id).zone == Hand));
        for seat in [Seat::Spectator, Seat::Player(B)] {
            let mut model = knowledge::Model::new(&st, seat);
            let mut client = EventView::new(&st, seat);
            for e in s.events.iter().chain(&replay.events) {
                model.check(e, &client.redact(std::slice::from_ref(e)));
            }
            model.check_view(&replay.st, &seat_view(&replay.st, seat));
        }
    }
}
#[test]
fn a_spell_cannot_be_revealed_to_pay_for_itself_and_a_multiplier_changes_the_minimum() {
    for double in [false, true] {
        for n in 0..=3 {
            let mut sc = scene();
            sc.card(A, Battlefield, "Test Open Foundry");
            if double {
                sc.card(A, Battlefield, "Test Foundry Mirror");
            }
            let spell = sc.card(A, Hand, "Test Foundry Star");
            sc.cards(A, Hand, &vec!["Test Foundry Slate"; n]);
            let mut s = Script::new(sc.build());
            let min = if double { 1 } else { 2 };
            assert_eq!(s.can_cast("Test Foundry Star"), n >= min);
            if n < min {
                continue;
            }
            s.cast("Test Foundry Star")
                .tap("Test Open Foundry", Colorless);
            assert_eq!(s.kind(), ChoiceKind::RevealForMana);
            assert_eq!(s.decision().prim, Primitive::PickN { min, max: n });
            assert!(!s.options().contains(&OptionDesc::Card { card: spell }));
            s.respond(Response::Pick((0..min).collect())).pay();
            assert_eq!(pool(&s), 0);
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert!(s.find(A, Battlefield, "Test Foundry Star").is_some());
        }
    }
}
#[test]
fn a_second_source_can_reveal_the_same_card() {
    let mut sc = scene();
    let ids = sc.cards(A, Battlefield, &["Test Open Foundry"; 2]);
    let card = sc.card(A, Hand, "Test Foundry Slate");
    sc.card(A, Hand, "Test Foundry Star");
    let mut s = Script::new(sc.build());
    s.cast("Test Foundry Star");
    for id in ids {
        s.pick(
            "activate",
            |_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id),
        );
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        s.pick(
            "reveal",
            |_, o| matches!(o,OptionDesc::Card{card:id} if *id==card),
        );
    }
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{cards,..} if *cards==[card])),
        2
    );
    assert_eq!(s.st.object(card).zone, Hand);
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn a_dry_activation_costs_the_tap_and_makes_no_mana() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, "Test Open Foundry");
    sc.card(A, Hand, "Test Foundry Leaf");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Foundry Leaf"));
    s.activate("Test Open Foundry");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(s.st.object(id).tapped);
    assert_eq!(pool(&s), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
}
#[test]
fn reject_other_reveal_costs_filters_and_unmatched_cleanup() {
    for bad in [
        FOUNDRY.replace("Cost$ T", "Cost$ 1 T"),
        FOUNDRY.replace("AnyNumber$ True", "AnyNumber$ False"),
        FOUNDRY.replace("RememberRevealed$ True", "RememberRevealed$ False"),
        FOUNDRY.replace("Card.Artifact+YouCtrl", "Card.Artifact+OppCtrl"),
        FOUNDRY.replace("Remembered$Amount/Twice", "Remembered$Amount/Plus.2"),
        FOUNDRY.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        FOUNDRY.replace("Produced$ C", "Produced$ Any"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
