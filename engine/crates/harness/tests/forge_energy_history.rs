//! D-1625. Use actual energy removals, independent of the remaining balance.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId,
    actions::{GameAction, execute},
    mana::ManaType::Blue,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BOOK: &str = "Name:Test Current Book\nManaCost:0\nTypes:Artifact\n\
A:AB$ Draw | Cost$ T | CheckSVar$ Count$CountersRemovedThisTurn ENERGY You | SVarCompare$ GE3 | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CABLE: &str = "Name:Test Blue Cable\nManaCost:1\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T PayEnergy<1> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const COIL: &str = "Name:Test Green Coil\nManaCost:1\nTypes:Artifact\n\
A:AB$ GainLife | Cost$ PayEnergy<2> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CHARGE: &str = "Name:Test Recharge\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 4 | SpellDescription$ Text.\nOracle:Text.";
const BEAST: &str = "Name:Test Copper Crab\nManaCost:3 U\nTypes:Creature Crab\nPT:1/4\n\
S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ Count$CountersRemovedThisTurn ENERGY You | EffectZone$ All | Description$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BOOK, CABLE, COIL, CHARGE, BEAST], &[]),
        1625,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
        sc.st.players[p.index()].counters.insert(K::ENERGY, 3);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn can(s: &Script, book: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==book))
}
#[test]
fn both_payments_count_even_before_the_book_enters_or_after_regaining_energy() {
    let mut sc = setup();
    sc.cards(A, Battlefield, &["Test Green Coil", "Test Blue Cable"]);
    sc.cards(
        A,
        Hand,
        &["Test Current Book", "Test Recharge", "Test Copper Crab"],
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Green Coil").pay().pass_all();
    assert_eq!(s.st.player(A).energy_removed_this_turn, 2);
    s.cast("Test Current Book").pay().pass_all();
    let book = s.find(A, Battlefield, "Test Current Book").unwrap();
    let text = rules_text(s.st.card_def(book)).join(" ");
    assert!(text.contains("paid or lost three or more {E}"), "{text}");
    assert!(!can(&s, book));
    assert!(!s.can_cast("Test Copper Crab"));
    s.tap("Test Blue Cable", Blue);
    assert_eq!(s.st.player(A).counters_of(K::ENERGY), 0);
    assert_eq!(s.st.player(A).energy_removed_this_turn, 3);
    assert_eq!(
        player_view(&s.st, B).players[A.index()].energy_removed_this_turn,
        3
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.cast("Test Recharge").pay().pass_all();
        assert_eq!(game.st.player(A).counters_of(K::ENERGY), 4);
        assert!(can(game, book));
        game.activate("Test Current Book").pay().pass_all();
        assert!(game.find(A, Hand, "Forest").is_some());
        game.cast("Test Copper Crab").pay().pass_all();
        assert!(game.find(A, Battlefield, "Test Copper Crab").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn losing_only_available_energy_counts_for_that_player_until_turn_end() {
    let mut sc = setup();
    sc.turn(A, Step::End);
    let book = sc.card(A, Battlefield, "Test Current Book");
    sc.st.players[A.index()].counters.insert(K::POISON, 4);
    for (player, kind, n) in [(A, K::POISON, 3), (B, K::ENERGY, 5), (A, K::ENERGY, 1)] {
        execute(
            &mut sc.st,
            GameAction::RemovePlayerCounters { player, kind, n },
        );
    }
    let mut s = Script::new(sc.build());
    assert_eq!(s.st.player(A).energy_removed_this_turn, 1);
    assert_eq!(s.st.player(B).energy_removed_this_turn, 3);
    assert!(!can(&s, book));
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.st.player(A).energy_removed_this_turn, 0);
    assert_eq!(s.st.player(B).energy_removed_this_turn, 0);
}
#[test]
fn reject_other_players_kinds_and_periods() {
    for bad in [
        BOOK.replace("ENERGY You", "ENERGY Opponent"),
        BOOK.replace("ENERGY You", "POISON You"),
        BEAST.replace("RemovedThisTurn", "RemovedLastTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
