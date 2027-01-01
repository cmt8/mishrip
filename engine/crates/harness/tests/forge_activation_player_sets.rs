//! D-1637. See docs/rules-notes/d1637-activation-player-sets.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const DRAIN: &str = "Name:Test Sunset Herald\nManaCost:1\nTypes:Creature Cleric\nPT:1/2\n\
A:AB$ LoseLife | Cost$ 1 | Defined$ Player.Opponent+HasCardsInHand_Card_EQ0 | LifeAmount$ 7 | SpellDescription$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test Sunset Parcel\nManaCost:0\nTypes:Instant\nA:SP$ Draw | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Sunset Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Sunset Wagon\nManaCost:3\nTypes:Artifact\n\
A:AB$ Draw | Cost$ 1 T | NumCards$ 1 | SubAbility$ Put | SpellDescription$ Text.\n\
SVar:Put:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1 | SubAbility$ DrawAgain\n\
SVar:DrawAgain:DB$ Draw | Defined$ CardOwner | NumCards$ 1 | SubAbility$ PutAgain\n\
SVar:PutAgain:DB$ ChangeZone | DefinedPlayer$ CardOwner | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land | ChangeNum$ 1\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[DRAIN, DRAW, BREAK, GIFT], &[]),
        1637,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Island");
    sc
}
#[test]
fn only_opponents_with_no_cards_as_the_ability_resolves_lose_life() {
    let mut sc = setup();
    let herald = sc.card(A, Battlefield, "Test Sunset Herald");
    sc.card(C, Hand, "Test Sunset Parcel");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(herald)).join(" ");
    assert!(
        words.contains("Each opponent with no cards in hand loses 7 life"),
        "{words}"
    );
    s.activate("Test Sunset Herald")
        .pay()
        .pass()
        .pass()
        .cast("Test Sunset Parcel")
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.zones.hands[B.index()].len(), 1);
    assert!(s.st.zones.hands[C.index()].is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        for p in [A, B] {
            assert_eq!(g.st.player(p).life, 40);
        }
        for p in [C, D] {
            assert_eq!(g.st.player(p).life, 33);
        }
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_owner_and_controller_get_separate_private_choices_even_after_destruction() {
    for owner in [A, B] {
        let mut sc = setup();
        let wagon = sc.card(owner, Battlefield, "Test Sunset Wagon");
        sc.st.objects.get_mut(&wagon).unwrap().controller = A;
        sc.card(A, Hand, "Test Sunset Fall");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(wagon)).join(" ");
        assert!(
            words.contains("owner draws a card") && words.contains("land card from their hand"),
            "{words}"
        );
        s.activate("Test Sunset Wagon")
            .pay()
            .cast("Test Sunset Fall")
            .target_object(wagon)
            .pass_all()
            .pass_all();
        assert!(!s.st.still_there(wagon));
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseCards));
        assert_eq!(s.options().len(), 1);
        assert!(player_view(&s.st, B).decision.is_none());
        assert!(s.st.zones.hands[B.index()].is_empty());
        s.respond(Response::Pick(vec![]));
        assert_eq!((s.who(), s.kind()), (owner, ChoiceKind::ChooseCards));
        assert_eq!(s.options().len(), if owner == A { 2 } else { 1 });
        for p in [A, B, C, D] {
            assert_eq!(player_view(&s.st, p).decision.is_some(), p == owner);
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![0]));
            let land = g.find(owner, Battlefield, "Forest").unwrap();
            assert_eq!(g.st.object(land).controller, owner);
            assert_eq!(g.st.player(owner).lands_played_this_turn, 0);
            assert_eq!(g.st.zones.hands[A.index()].len(), 1);
            assert!(g.st.zones.hands[B.index()].is_empty());
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(&s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn reject_other_predicates_and_unpaired_owners() {
    for bad in [
        DRAIN.replace("Card_EQ0", "Card_EQ1"),
        DRAIN.replace("Player.Opponent", "Player"),
        DRAIN.replace("Card_EQ0", "Land_EQ0"),
        GIFT.replace("Defined$ CardOwner", "Defined$ You"),
        GIFT.replace("DefinedPlayer$ CardOwner | ", ""),
        GIFT.replace("ChangeType$ Land", "ChangeType$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
