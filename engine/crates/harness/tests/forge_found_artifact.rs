//! D-1454. The private find continues to a private destination decision.
mod knowledge;
use card_model::{CardDest, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, GameState, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    rng::GameRng,
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Orchard Box";
const BOX: &str = "Name:Test Orchard Box\nManaCost:0\nTypes:Artifact\n\
A:AB$ RollDice | Cost$ Sac<1/CARDNAME> | Sides$ 20 | ResultSubAbilities$ 1-19:Life,20:Search | SpellDescription$ Roll a d20.\n\
SVar:Life:DB$ GainLife | Defined$ You | LifeAmount$ 1\n\
SVar:Search:DB$ ChangeZone | Origin$ Library | Destination$ Library | ChangeType$ Card | ChangeNum$ 1 | Shuffle$ False | RememberChanged$ True | SubAbility$ Offer\n\
SVar:Offer:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Battlefield | ConditionDefined$ Remembered | ConditionPresent$ Artifact | Optional$ True | ForgetChanged$ True | SubAbility$ Rest\n\
SVar:Rest:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand | SubAbility$ Mix\n\
SVar:Mix:DB$ Shuffle | Defined$ You | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const GEM: &str =
    "Name:Test Orchard Gem\nManaCost:1\nTypes:Artifact Creature Golem\nPT:2/2\nOracle:";
const SEAL: &str = "Name:Test Orchard Gate\nManaCost:1\nTypes:Artifact\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen | Description$ Text.\n\
S:Mode$ CantBeCast | Origin$ Graveyard,Library | Description$ Text.\nOracle:Text.";
fn scene(win: bool, block: bool, empty: bool) -> GameState {
    let seed = (0..1000)
        .find(|&n| (GameRng::from_seed_u64(n).below(20) == 19) == win)
        .unwrap();
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[BOX, GEM, SEAL], &[]),
        seed,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 7);
    if !empty {
        sc.library(A, "Forest", 6);
        sc.card(A, Library, "Test Orchard Gem");
    }
    if block {
        sc.card(B, Battlefield, "Test Orchard Gate");
    }
    let id = sc.card(A, Battlefield, NAME);
    let st = sc.build();
    let words = rules_text(st.card_def(id)).join(" ");
    assert!(
        words.contains("artifact card") && words.contains("your hand") && words.contains("shuffle"),
        "{words}"
    );
    st
}
#[test]
fn only_a_legal_artifact_may_enter_and_it_can_still_go_to_hand() {
    for (name, blocked, enter) in [
        ("Test Orchard Gem", false, true),
        ("Test Orchard Gem", false, false),
        ("Forest", false, false),
        ("Test Orchard Gem", true, false),
    ] {
        let start = scene(true, blocked, false);
        let mut s = Script::new(start.clone());
        s.activate(NAME).pass_all();
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        let id = s.find(A, Library, name).unwrap();
        s.pick("find", |_, o| *o == OptionDesc::Card { card: id });
        assert_eq!(s.kind(), ChoiceKind::ChooseTopDestination);
        assert_eq!(
            s.options().len(),
            if name == "Forest" || blocked { 1 } else { 2 }
        );
        assert_eq!(seat_view(&s.st, Seat::Player(A)).revealed.len(), 1);
        for seat in [Seat::Player(B), Seat::Spectator] {
            let view = seat_view(&s.st, seat);
            assert!(view.revealed.is_empty() && view.decision.is_none());
        }
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let to = if enter {
            CardDest::Battlefield { tapped: false }
        } else {
            CardDest::Hand
        };
        for g in [&mut s, &mut saved] {
            g.pick("choose", |_, o| {
                *o == OptionDesc::LibraryCard {
                    card: id,
                    to,
                    reveal: false,
                }
            });
            assert!(
                g.find(A, if enter { Battlefield } else { Hand }, name)
                    .is_some()
            );
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        for seat in [Seat::Player(B), Seat::Spectator] {
            let mut view = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            for e in &s.events {
                let seen = view.redact(std::slice::from_ref(e));
                model.check(e, &seen);
            }
            model.check_view(&s.st, &seat_view(&s.st, seat));
        }
    }
}
#[test]
fn no_search_on_a_lower_roll_and_no_destination_on_a_miss() {
    for win in [false, true] {
        let mut s = Script::new(scene(win, false, win));
        s.activate(NAME).pass_all();
        if win {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 0 });
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).life, if win { 20 } else { 21 });
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { player: A })),
            usize::from(win)
        );
        assert_ne!(s.kind(), ChoiceKind::ChooseTopDestination);
    }
}
#[test]
fn reject_unrelated_chains_and_different_find_semantics() {
    for bad in [
        BOX.replace("ConditionPresent$ Artifact", "ConditionPresent$ Creature"),
        BOX.replace("ConditionDefined$ Remembered", "ConditionDefined$ Self"),
        BOX.replace("Optional$ True", "Optional$ False"),
        BOX.replace("ForgetChanged$ True", "ForgetChanged$ False"),
        BOX.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        BOX.replace("Destination$ Hand", "Destination$ Exile"),
        BOX.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        BOX.replace("Shuffle$ False", "Shuffle$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
