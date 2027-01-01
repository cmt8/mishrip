//! D-1305. Announce forage or a mana payment and then select actual resources.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Picnic";
const SPELL: &str = "Name:Test Picnic
ManaCost:G
Types:Instant
K:AlternateAdditionalCost:Forage:G
A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.
Oracle:Text.";
const FOOD: &str = "Name:Test Roll\nManaCost:0\nTypes:Artifact Food\nOracle:";
const FRUIT: &str = "Name:Test Apple\nManaCost:0\nTypes:Artifact Food\nA:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
fn scene(lands: usize, grave: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, FOOD, FRUIT], &[]),
        1305,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &vec!["Forest"; lands]);
    sc.cards(A, Graveyard, &vec!["Forest"; grave]);
    sc
}
fn foraged(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Foraged { player: A }))
}
#[test]
fn the_mana_option_is_a_payment_and_never_forages() {
    let mut sc = scene(2, 3);
    sc.card(A, Battlefield, "Test Roll");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseAdditionalCost);
    assert_eq!(s.options().len(), 2);
    s.pick(
        "extra mana",
        |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.mana.is_some()),
    )
    .target_player(B)
    .pay()
    .pass_all();
    assert_eq!(s.st.player(B).life, 39);
    assert_eq!(foraged(&s), 0);
    assert!(s.find(A, Battlefield, "Test Roll").is_some());
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).tapped)
            .count(),
        2
    );
}
#[test]
fn announce_before_targets_and_pay_after_producing_mana() {
    for food in [true, false] {
        let mut sc = scene(2, 4);
        let roll = sc.card(A, Battlefield, "Test Roll");
        sc.card(B, Battlefield, "Test Roll");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pick(
            "forage",
            |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.forage),
        );
        assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
        s.target_player(B).pay();
        assert_eq!(s.kind(), ChoiceKind::ChooseAdditionalCost);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick(
                "route",
                |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.sacrifice.is_some()==food),
            );
            if food {
                assert_eq!(g.kind(), ChoiceKind::Sacrifice);
                assert_eq!(g.options(), [OptionDesc::Card { card: roll }]);
                g.respond(Response::Pick(vec![0]));
            } else {
                assert_eq!(g.kind(), ChoiceKind::ExileFromGraveyard);
                g.respond(Response::Pick(vec![1, 2, 3]));
                assert_eq!(g.st.zones.exile.len(), 3);
            }
            assert_eq!(foraged(g), 1);
            g.pass_all();
            assert_eq!(g.st.player(B).life, 39);
            g.st.check_invariants().unwrap();
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn the_food_cannot_be_sacrificed_twice_but_can_supply_the_third_card() {
    for n in 0..=2 {
        let mut sc = scene(0, n);
        sc.card(A, Battlefield, "Test Apple");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), n == 2);
        if n == 2 {
            s.cast(NAME).target_player(B).pay();
            assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
            s.respond(Response::Pick(vec![0, 1, 2]));
            assert_eq!(foraged(&s), 1);
        }
    }
}
#[test]
fn no_decline_wrong_player_or_unsupported_variants() {
    let mut sc = scene(1, 2);
    sc.card(B, Battlefield, "Test Roll");
    sc.cards(B, Graveyard, &["Forest"; 3]);
    assert!(!Script::new(sc.build()).can_cast(NAME));
    for price in [
        "Forage:Forage",
        "Forage:PayLife<2>",
        "Forage:X",
        "Forage:0",
        "Forage:G:U",
        "Forage T:G",
    ] {
        assert!(
            !forge_test_blockers(&SPELL.replace("Forage:G", price)).is_empty(),
            "{price}"
        );
    }
}
