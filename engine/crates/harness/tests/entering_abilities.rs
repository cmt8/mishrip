//! D-167. CR 614.12. The same setups that change golden
//! events, isolated with the bundled synthetic cards.
use card_model::CounterKind;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, OptionDesc, PlayerId};
use harness::script::Script;

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

fn scene() -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), harness::catalog(), 155);
    for p in [P, Q] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(P, Step::PrecombatMain);
    sc
}

#[test]
fn cr_614_12_prospective_animation_then_ability_loss_prevent_enters_tapped() {
    for animate in [false, true] {
        let mut sc = scene();
        sc.card(Q, Zone::Battlefield, "Test Silence");
        if animate {
            sc.card(P, Zone::Battlefield, "Test Awakening");
        }
        sc.card(P, Zone::Hand, "Test Gate");
        let mut s = Script::new(sc.build());
        s.pick("play land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
        let gate = s.find(P, Zone::Battlefield, "Test Gate").unwrap();
        assert_eq!(s.st.object(gate).tapped, !animate);
    }
}

#[test]
fn cr_614_12_ability_loss_prevents_own_entering_counters() {
    for silence in [false, true] {
        let mut sc = scene();
        sc.cards(P, Zone::Battlefield, &["Forest"; 3]);
        if silence {
            sc.card(Q, Zone::Battlefield, "Test Silence");
        }
        sc.card(P, Zone::Hand, "Test Sprouting");
        let mut s = Script::new(sc.build());
        s.cast("Test Sprouting").pay().pass_all();
        if silence {
            assert!(s.find(P, Zone::Graveyard, "Test Sprouting").is_some());
        } else {
            let id = s.find(P, Zone::Battlefield, "Test Sprouting").unwrap();
            assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
        }
    }
}
