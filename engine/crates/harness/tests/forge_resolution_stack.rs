//! D-2321. Exercise the entire resolution path on a small gameplay thread.
use engine_core::{ChoiceKind, GameConfig, GameState, PlayerId, testing::Scenario, zones::Zone};
use harness::{forge_test_catalog, script::Script};
use std::thread;

const SWEEP: &str = "Name:Test Stack Sweep\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Stack Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const FOXES: usize = 12;

fn battlefield() -> GameState {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[SWEEP, FOX], &[]),
        2321,
    );
    for seat in 0..4 {
        let p = PlayerId(seat);
        sc.library(p, "Forest", 12);
        for _ in 0..FOXES {
            sc.card(p, Zone::Battlefield, "Test Stack Fox");
        }
        for _ in 0..4 {
            sc.card(p, Zone::Battlefield, "Forest");
        }
    }
    sc.card(PlayerId(0), Zone::Hand, "Test Stack Sweep");
    sc.build()
}

#[test]
fn four_player_sweep_resolves_on_a_two_mib_thread_stack() {
    // Keep card compilation on its own stack. The engine runs from start
    // through the final pass on the smaller thread even under RUST_MIN_STACK.
    let state = thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(battlefield)
        .unwrap()
        .join()
        .unwrap();
    thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(move || {
            let mut game = Script::new(state);
            game.cast("Test Stack Sweep")
                .pass_all()
                .keep_graveyard_order();
            assert_eq!(game.kind(), ChoiceKind::Priority);
            assert!(game.st.stack.is_empty());
            let zones = &game.st.zones;
            assert_eq!(zones.battlefield.len(), 16);
            assert!(
                zones
                    .battlefield
                    .iter()
                    .all(|&id| game.name(id) == "Forest")
            );
            for (seat, grave) in zones.graveyards.iter().enumerate() {
                assert_eq!(grave.len(), FOXES + usize::from(seat == 0));
            }
        })
        .unwrap()
        .join()
        .unwrap();
}
