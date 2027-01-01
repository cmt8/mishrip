//! D-208. JSON save and replay with named counter map keys.
use card_model::{CounterKind, Keyword};
use engine_core::actions::{GameAction, execute};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, PlayerId};
use harness::script::Script;
use harness::{forge_test_catalog, load_json, save_json};

#[test]
fn replay_named_permanent_and_player_counters_and_keyword_timestamps() {
    let p = PlayerId(0);
    let pilot = "Name:Test Counter Pilot\nManaCost:1\nTypes:Creature Scout\nPT:1/1\n\
        A:AB$ Draw | Cost$ SubCounter<1/CHARGE> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[pilot], &[]),
        208,
    );
    sc.turn(p, Step::PrecombatMain);
    sc.library(p, "Forest", 4);
    let object = sc.card(p, Zone::Battlefield, "Test Counter Pilot");
    sc.counters(object, CounterKind::PlusOne, 2);
    sc.counters(object, CounterKind::CHARGE, 3);
    let mut st = sc.build();
    let wing = CounterKind::of_keyword(Keyword::Flying).unwrap();
    execute(
        &mut st,
        GameAction::PutCounters {
            object,
            kind: wing,
            n: 1,
        },
    );
    execute(
        &mut st,
        GameAction::PutPlayerCounters {
            player: p,
            kind: CounterKind::ENERGY,
            n: 2,
        },
    );
    let mut game = Script::new(st);
    game.activate("Test Counter Pilot").pay();
    let json = save_json(&game.st);
    let restored = load_json(&json).unwrap();
    assert_eq!(restored.state_hash(), game.st.state_hash());
    assert_eq!(restored.object(object).counters_of(CounterKind::CHARGE), 2);
    assert_eq!(restored.object(object).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(restored.player(p).counters[&CounterKind::ENERGY], 2);
    assert_eq!(
        restored.object(object).counter_stamps[&wing],
        game.st.object(object).counter_stamps[&wing]
    );
    let mut resumed = Script::new(restored);
    let start = game.events.len();
    let again = resumed.events.len();
    for s in [&mut game, &mut resumed] {
        s.pass_all().activate("Test Counter Pilot").pay().pass_all();
        assert_eq!(s.st.object(object).counters_of(CounterKind::CHARGE), 1);
        assert_eq!(s.st.player(p).drawn_this_turn, 2);
    }
    assert_eq!(&game.events[start..], &resumed.events[again..]);
    assert_eq!(game.st.state_hash(), resumed.st.state_hash());
}
