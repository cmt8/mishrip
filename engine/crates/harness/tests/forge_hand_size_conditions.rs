//! D-344. See docs/rules-notes/d344-hand-size-conditions.md.
use engine_core::{
    GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WIN: &str = "Name:Test Shelf\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | IsPresent$ Card.YouCtrl | PresentZone$ Hand | PresentCompare$ EQ3 | TriggerZones$ Battlefield | Execute$ Prize | TriggerDescription$ Text.\n\
 SVar:Prize:DB$ WinsGame | Defined$ You\nOracle:At the beginning of your upkeep, if you have exactly three cards in your hand, you win the game.";
const DRAW: &str = "Name:Test Bookend\nManaCost:2\nTypes:Artifact\n\
 A:AB$ Draw | Cost$ T | PresentZone$ Hand | IsPresent$ Card.YouOwn | PresentCompare$ GE3 | SpellDescription$ Text.\nOracle:Draw a card. Activate only if you have three or more cards in your hand.";
const DROP: &str = "Name:Test Slim Volume\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn setup(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WIN, DRAW, DROP], &[]),
        344,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Test Slim Volume");
    sc.cards(A, Hand, &vec!["Forest"; n - 1]);
    sc.cards(B, Hand, &["Forest"; 3]);
    sc
}

#[test]
fn upkeep_checks_exactly_before_triggering_and_again_before_winning() {
    for (n, respond) in [(2, false), (3, false), (4, false), (3, true)] {
        let mut sc = setup(n);
        sc.card(A, Battlefield, "Test Shelf");
        sc.turn(B, Step::End);
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(s.st.stack.len(), usize::from(n == 3));
        let v = player_view(&s.st, B);
        assert!(v.players[0].hand.is_none() && v.revealed.is_empty());
        if n == 3 {
            if respond {
                s.cast("Test Slim Volume").pay().pass_all();
            }
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            let first = s.events.len();
            s.pass_all();
            saved.pass_all();
            assert_eq!(s.events[first..], saved.events);
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
        assert_eq!(
            s.st.result.as_ref().map(|r| r.winner),
            (n == 3 && !respond).then_some(Some(A))
        );
    }
}

#[test]
fn a_hand_size_activation_does_not_recheck_on_resolution() {
    for n in [2, 3, 4] {
        let mut sc = setup(n);
        let id = sc.card(A, Battlefield, "Test Bookend");
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)),
            n >= 3
        );
        if n < 3 {
            continue;
        }
        s.activate("Test Bookend")
            .pay()
            .cast("Test Slim Volume")
            .pay()
            .pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), n - 1);
        s.pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), n);
    }
}
#[test]
fn a_count_of_every_card_does_not_accept_other_owners_or_subsets() {
    for bad in [
        DRAW.replace("Card.YouOwn", "Card.OppOwn"),
        WIN.replace("Card.YouCtrl", "Creature.YouCtrl"),
        WIN.replace("Card.YouCtrl", "Card.OppCtrl"),
        WIN.replace("EQ3", "EQX"),
        WIN.replace("EQ3", "EQ3 | Metalcraft$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
