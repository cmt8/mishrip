//! D-601. See docs/rules-notes/d601-opponent-history.md.
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Ledger House";
const HOUSE: &str = "Name:Test Ledger House\nManaCost:3\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.\n\
 SVar:Read:DB$ Draw | NumCards$ X | SubAbility$ Goods\n\
 SVar:Goods:DB$ Token | TokenAmount$ Y | TokenScript$ test_coin\n\
 SVar:X:PlayerCountOpponents$ConditionGE2 CardsDrawn\n\
 SVar:Y:PlayerCountOpponents$ConditionGE2 ThisTurnEntered_Battlefield_Land.YouCtrl\nOracle:Text.";
const BOAT: &str = "Name:Test Long Boat\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 3 | SubAbility$ Isles | SpellDescription$ Text.\nSVar:Isles:DB$ Token | TokenAmount$ 3 | TokenScript$ test_isle\nOracle:Text.";
const READ: &str = "Name:Test Short Story\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LANDS: &str = "Name:Test Raise Fields\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenAmount$ 2 | TokenScript$ test_isle | SpellDescription$ Text.\nOracle:Text.";
const WIPE: &str = "Name:Test Great Tide\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Land | SpellDescription$ Text.\nOracle:Text.";
const LIMIT: &str = "Name:Test Draw Dam\nManaCost:1\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
fn scene(n: usize) -> Scenario {
    let tokens = [
        (
            "test_coin",
            "Name:Test Ledger Coin\nManaCost:no cost\nTypes:Artifact\nOracle:Text.",
        ),
        (
            "test_isle",
            "Name:Test Ledger Isle\nManaCost:no cost\nTypes:Land\nOracle:Text.",
        ),
    ];
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[HOUSE, BOAT, READ, LANDS, WIPE, LIMIT], &tokens),
        601,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", if p == B { n } else { 10 });
        sc.cards(
            p,
            Hand,
            &["Test Short Story", "Test Raise Fields", "Test Long Boat"],
        );
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Great Tide");
    sc
}
fn result(s: &Script) -> (u32, usize) {
    (
        s.st.player(A).drawn_this_turn,
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&o| s.name(o) == "Test Ledger Coin")
            .count(),
    )
}
#[test]
fn count_each_qualifying_opponent_once_using_entries_even_after_departure() {
    let mut s = Script::new(scene(10).build());
    s.cast("Test Long Boat").pay().pass_all();
    s.pass().cast("Test Long Boat").pay().pass_all();
    s.pass().pass().cast("Test Raise Fields").pay().pass_all();
    s.cast("Test Great Tide").pay().pass_all();
    assert!(s.find(B, Battlefield, "Test Ledger Isle").is_none());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(result(&s), (3, 0));
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(result(g), (4, 2));
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn draw_and_land_counts_are_independent_and_include_responses() {
    let mut s = Script::new(scene(10).build());
    s.pass().cast("Test Short Story").pay().pass_all();
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    s.pass().pass().cast("Test Short Story").pay().pass_all();
    s.pass()
        .pass()
        .pass()
        .cast("Test Raise Fields")
        .pay()
        .pass_all();
    s.pass_all();
    assert_eq!(result(&s), (2, 1));
}
#[test]
fn only_draws_that_happened_and_current_opponents_count() {
    for limit in [true, false] {
        let mut sc = scene(if limit { 10 } else { 2 });
        if limit {
            sc.card(A, Battlefield, "Test Draw Dam");
        }
        let mut s = Script::new(sc.build());
        s.pass().cast("Test Long Boat").pay().pass_all();
        assert_eq!(s.st.player(B).has_lost, !limit);
        s.pass_all().pass_all();
        assert_eq!(result(&s), (0, usize::from(limit)));
    }
}
#[test]
fn reject_different_player_sets_and_discarded_control_filters() {
    let card = HOUSE.replace(
        "Token | TokenAmount$ Y | TokenScript$ test_coin",
        "GainLife | LifeAmount$ Y",
    );
    assert!(forge_test_blockers(&card).is_empty());
    for bad in [
        card.replace("PlayerCountOpponents", "PlayerCountPlayers"),
        card.replace("GE2", "GT2"),
        card.replace("GE2", "GE0"),
        card.replace("Land.YouCtrl", "Land"),
        card.replace("Land.YouCtrl", "Land.OppCtrl"),
        card.replace("CardsDrawn", "CardsDiscardedThisTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
