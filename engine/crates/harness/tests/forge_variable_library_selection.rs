//! The number of cards to take from the library is calculated during resolution.

use card_model::{OptionalCostKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KICK: &str = "Name:Test Tall Mast\nManaCost:0\nTypes:Instant\nK:Kicker:1\n\
 A:SP$ Dig | DigNum$ Size | ChangeNum$ Keep | NoReveal$ True | RestRandomOrder$ True\n\
 SVar:Size:Count$Valid Land.YouCtrl\nSVar:Keep:Count$Kicked.3.1\nOracle:Look at the top cards. Put the rest on the bottom in a random order.";
const PAIR: &str = "Name:Test Two Whistles\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Dig | DigNum$ 4 | ChangeNum$ Number | NoReveal$ True\n\
 SVar:Number:Count$Compare Both GE2.3.1\nSVar:Both:SVar$One/Plus.Two\n\
 SVar:One:Count$ValidGraveyard Instant.YouOwn/LimitMax.1\nSVar:Two:Count$ValidGraveyard Sorcery.YouOwn/LimitMax.1\nOracle:Look at the top cards.";
const PAID: &str = "Name:Test High Dive\nManaCost:X\nTypes:Sorcery\n\
 A:SP$ Dig | DigNum$ Size | ChangeNum$ X | DestinationZone2$ Graveyard | SubAbility$ Risk\n\
 SVar:X:Count$xPaid\nSVar:Size:Count$xPaid/Thrice\nSVar:Risk:DB$ LoseLife | LifeAmount$ X\nOracle:Text.";
const LIMIT: &str = "Name:Test Crowd Surf\nManaCost:X\nTypes:Sorcery\n\
 A:SP$ Dig | DigNum$ 4 | ChangeNum$ X | ChangeValid$ Artifact | Optional$ True | DestinationZone$ Battlefield | RestRandomOrder$ True\n\
 SVar:X:Count$xPaid\nOracle:Look at the top cards. Put the others on the bottom in a random order.";
const GEAR: &str = "Name:Test Bicycle Tube\nManaCost:1\nTypes:Artifact\nOracle:";

fn scene(name: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KICK, PAIR, PAID, LIMIT, GEAR], &[]),
        1207,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, name);
    sc.cards(A, Battlefield, &["Forest"; 4]);
    sc.library(B, "Forest", 7);
    sc
}

#[test]
fn cr_702_33a_kicker_sizes_only_the_selection_not_the_look() {
    for paid in [false, true] {
        let mut sc = scene("Test Tall Mast");
        sc.library(A, "Forest", 8);
        sc.cards(B, Battlefield, &["Forest"; 2]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Tall Mast").unwrap())).join(" ");
        assert!(
            text.contains("if this spell was kicked") && text.contains("random order"),
            "{text}"
        );
        s.cast("Test Tall Mast");
        assert_eq!(
            s.kind(),
            ChoiceKind::PayOptionalCost(OptionalCostKind::Kicker)
        );
        s.pick("kicker", |_, o| {
            if paid {
                matches!(o, OptionDesc::PayCost { .. })
            } else {
                *o == OptionDesc::Decline
            }
        })
        .pay()
        .pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 4);
        let n = if paid { 3 } else { 1 };
        assert_eq!(s.decision().prim, Primitive::PickN { min: n, max: n });
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Pick((0..n).collect()));
            assert_eq!(g.st.zones.hands[0].len(), n);
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    }
}

#[test]
fn cr_608_2h_each_graveyard_category_must_be_represented_on_resolution() {
    for present in [false, true] {
        let mut sc = scene("Test Two Whistles");
        sc.library(A, "Forest", 6);
        sc.cards(A, Graveyard, &["Test High Dive"; 2]);
        sc.card(B, Graveyard, "Test Tall Mast");
        if present {
            sc.card(A, Graveyard, "Test Tall Mast");
        }
        let mut s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(A, Hand, "Test Two Whistles").unwrap())).join(" ");
        assert!(
            text.contains("an instant card and a sorcery card in your graveyard"),
            "{text}"
        );
        s.cast("Test Two Whistles").pass_all();
        let n = if present { 3 } else { 1 };
        assert_eq!(s.decision().prim, Primitive::PickN { min: n, max: n });
        s.respond(Response::Pick((0..n).collect()));
        if !present {
            assert_eq!(s.kind(), ChoiceKind::OrderBottom);
            s.respond(Response::Order(vec![2, 0, 1]));
        }
        assert_eq!(s.st.zones.hands[0].len(), n);
    }
}

#[test]
fn cr_609_3_the_actual_look_size_does_not_change_x_or_the_later_loss() {
    for (cards, x) in [(7, 2), (1, 2), (0, 2), (6, 0)] {
        let mut sc = scene("Test High Dive");
        sc.library(A, "Forest", cards);
        let mut s = Script::new(sc.build());
        s.cast("Test High Dive").x(x).pay().pass_all();
        if cards == 7 {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
            assert_eq!(s.options().len(), 6);
            s.respond(Response::Pick(vec![1, 5]));
            assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
            s.respond(Response::Order(vec![2, 0, 1, 3]));
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(A).life, 40 - x as i32);
        assert_eq!(s.st.zones.hands[0].len(), (x as usize).min(cards));
        assert_eq!(
            s.st.zones.graveyards[0].len(),
            if cards == 7 { 5 } else { 1 }
        );
    }
}

#[test]
fn cr_701_20_no_candidate_and_several_candidates_produce_the_same_spectator_prompt() {
    let mut histories = vec![];
    for top in ["Forest", "Test Bicycle Tube"] {
        let mut sc = scene("Test Crowd Surf");
        sc.cards(A, Library, &[top; 4]);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast("Test Crowd Surf").x(2).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        histories.push(EventView::new(&start, Seat::Spectator).redact(&s.events));
        if top == "Forest" {
            assert!(s.options().is_empty());
            s.respond(Response::Pick(vec![]));
        } else {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
            s.respond(Response::Pick(vec![1]));
            assert!(s.find(A, Battlefield, top).is_some());
        }
    }
    assert_eq!(histories[0], histories[1]);
}

#[test]
fn reject_unbound_price_wrong_cap_and_unsupported_variable_source() {
    for bad in [
        KICK.replace("K:Kicker:1\n", ""),
        KICK.replace("Count$Kicked.3.1", "Count$Kicked.3.1.2"),
        PAIR.replace("LimitMax.1", "LimitMax.2"),
        PAIR.replace("Plus.Two", "Plus.Nothing"),
        PAID.replace("ManaCost:X", "ManaCost:2"),
        PAID.replace("ChangeNum$ X", "ChangeNum$ Size"),
        LIMIT.replace("Optional$ True", "Optional$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn cr_608_2h_revealed_threshold_uses_one_combined_count_and_limits_a_filtered_pick() {
    const SURF: &str = "Name:Test Late Swim\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Dig | DigNum$ 4 | ChangeNum$ Keep | ChangeValid$ Artifact | Optional$ True | Reveal$ True | DestinationZone2$ Graveyard\n\
 SVar:Keep:Count$Compare Nights GE2.2.1\nSVar:Nights:Count$ValidGraveyard Instant.YouOwn,Sorcery.YouOwn\nOracle:Reveal the top cards.";
    for can_take_two in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[KICK, GEAR, SURF], &[]),
            1207,
        );
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, "Test Late Swim");
        sc.cards(
            A,
            Library,
            &[
                "Forest",
                "Test Bicycle Tube",
                "Test Bicycle Tube",
                "Test Bicycle Tube",
            ],
        );
        sc.card(A, Graveyard, "Test Tall Mast");
        sc.card(
            if can_take_two { A } else { B },
            Graveyard,
            "Test Tall Mast",
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Late Swim").pass_all();
        assert_eq!(s.options().len(), 3);
        let n = 1 + usize::from(can_take_two);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: n });
        assert_eq!(
            s.count(|e| matches!(e,Event::Revealed{cards,..} if cards.len()==4)),
            1
        );
        s.respond(Response::Pick((0..n).collect()));
        assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
        assert_eq!(s.options().len(), 4 - n);
        s.respond(Response::Order((0..4 - n).rev().collect()));
        assert_eq!(s.st.zones.hands[0].len(), n);
        assert_eq!(s.st.zones.graveyards[0].len(), 5);
    }
}
