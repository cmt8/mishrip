//! D-1031. See docs/rules-notes/d1031-power-survivors.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Hollow Truce";
const TRUCE:&str="Name:Test Hollow Truce
ManaCost:0
Types:Sorcery
A:SP$ ChooseCard | Defined$ Player | WithTotalPower$ 2 | SubAbility$ Cull | Reveal$ True | SpellDescription$ Text.
SVar:Cull:DB$ SacrificeAll | ValidCards$ Creature.!ChosenCard
Oracle:Text.";
const BAT: &str = "Name:Test Pale Bat\nManaCost:0\nTypes:Creature Bat\nPT:1/3\nK:Hexproof\nK:Indestructible\nOracle:Text.";
const LARGE: &str = "Name:Test Pale Giant\nManaCost:0\nTypes:Creature Giant\nPT:5/3\nOracle:";
const ZERO: &str = "Name:Test Pale Wall\nManaCost:0\nTypes:Creature Wall\nPT:0/4\nOracle:";
const MINUS: &str = "Name:Test Pale Toad\nManaCost:0\nTypes:Creature Frog\nPT:-2/4\nOracle:";
const DRAG: &str = "Name:Test Pale Cat\nManaCost:0\nTypes:Creature Cat\nPT:-1/2\nOracle:";
const PIN: &str = "Name:Test Pale Shield\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\nS:Mode$ CantSacrifice | ValidCard$ Creature.EquippedBy | Description$ Text.\nOracle:Text.";
fn scene(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                &TRUCE.replace("Power$ 2", &format!("Power$ {n}")),
                BAT,
                LARGE,
                ZERO,
                MINUS,
                DRAG,
                PIN,
            ],
            &[],
        ),
        1031,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
fn keep(s: &mut Script, id: ObjectId) {
    s.pick("keep", |_, option| *option == OptionDesc::Card { card: id });
}
#[test]
fn choose_the_same_legal_set_in_any_order_then_sacrifice_simultaneously() {
    for larger_first in [true, false] {
        let mut sc = scene(2);
        let giant = sc.card(A, Battlefield, "Test Pale Giant");
        let high = sc.card(A, Battlefield, "Test Pale Giant");
        sc.counters(high, CounterKind::PlusOne, 1);
        let toad = sc.card(A, Battlefield, "Test Pale Toad");
        let cat = sc.card(A, Battlefield, "Test Pale Cat");
        let wall = sc.card(A, Battlefield, "Test Pale Wall");
        let bat = sc.card(B, Battlefield, "Test Pale Bat");
        let other = sc.card(C, Battlefield, "Test Pale Giant");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(text.contains("total power 2 or less"), "{text}");
        s.cast(NAME).pass_all();
        assert_eq!(s.who(), A);
        assert_eq!(s.kind(), ChoiceKind::KeepByPower { remaining: 2 });
        assert_eq!(
            s.options(),
            [giant, toad, cat, wall].map(|card| OptionDesc::Card { card })
        );
        let order = if larger_first {
            [giant, cat, toad]
        } else {
            [cat, toad, giant]
        };
        keep(&mut s, order[0]);
        if larger_first {
            assert_eq!(s.kind(), ChoiceKind::KeepByPower { remaining: -3 });
            assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
            let before = s.st.state_hash();
            assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
            assert_eq!(s.st.state_hash(), before);
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            keep(g, order[1]);
            keep(g, order[2]);
            assert_eq!(g.kind(), ChoiceKind::KeepByPower { remaining: 0 });
            assert_eq!(g.options(), [OptionDesc::Card { card: wall }]);
            g.respond(Response::Pick(vec![]));
            assert_eq!(g.who(), B);
            assert_eq!(player_view(&g.st, B).public_choices, [(A, order.to_vec())]);
            assert_eq!(g.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
            assert_eq!(g.options(), [OptionDesc::Card { card: bat }]);
            g.respond(Response::Pick(vec![]));
            assert_eq!(g.count(|e| matches!(e, Event::Sacrificed { .. })), 4);
            for id in [bat, high, other, wall] {
                assert!(!g.st.objects.contains_key(&id));
            }
            for id in order {
                assert!(g.st.zones.battlefield.contains(&id));
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_zero_power_limit_allows_more_than_zero_creatures() {
    let mut sc = scene(0);
    sc.cards(B, Battlefield, &["Test Pale Wall"; 6]);
    sc.card(C, Battlefield, "Test Pale Bat");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    for remaining in (1..=6).rev() {
        assert_eq!(s.who(), B);
        assert_eq!(s.kind(), ChoiceKind::KeepByPower { remaining: 0 });
        assert_eq!(s.options().len(), remaining);
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(s.st.zones.battlefield.len(), 6);
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
}
#[test]
fn an_unselected_creature_that_cannot_be_sacrificed_stays() {
    let mut sc = scene(1);
    let giant = sc.card(B, Battlefield, "Test Pale Giant");
    let shield = sc.card(B, Battlefield, "Test Pale Shield");
    sc.attach(shield, giant);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert!(s.st.zones.battlefield.contains(&giant));
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
}
#[test]
fn only_public_per_player_creature_choices_with_a_fixed_limit() {
    for bad in [
        TRUCE.replace("Power$ 2", "Power$ X"),
        TRUCE.replace("Defined$ Player", "Defined$ You"),
        TRUCE.replace("Reveal$ True", "Reveal$ False"),
        TRUCE.replace("Creature.!ChosenCard", "Land.!ChosenCard"),
        TRUCE.replace("SacrificeAll", "DestroyAll"),
        TRUCE.replace("Power$ 2", "Power$ 2 | Amount$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
