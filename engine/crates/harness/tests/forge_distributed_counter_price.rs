//! CR 122.1, 601.2b–h, 602.2b. See docs/rules-notes/d2404-distributed-counter-price.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    player_view, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BELL: &str = "Test Flint Bell";
const PRICE: &str = "Name:Test Flint Bell\nManaCost:B\nTypes:Enchantment\n\
 A:AB$ Pump | Cost$ B RemoveAnyCounter<X/P1P1/Creature> | ValidTgts$ Creature | NumAtt$ -X | NumDef$ -X | IsCurse$ True | SpellDescription$ Text.\n\
 SVar:X:Count$xPaid\nOracle:Text.";
const FOX: &str = "Name:Test Flint Fox\nManaCost:1\nTypes:Artifact Creature Fox\nPT:4/4\nOracle:";
const NAME: &str = "Test Flint Fox";
const CUB: &str = "Name:Test Flint Cub\nManaCost:1\nTypes:Creature Bear\nPT:0/0\nOracle:";
const SHARD: &str = "Name:Test Flint Shard\nManaCost:1\nTypes:Creature Golem\nPT:1/1\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ B | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Flint Fog\nManaCost:1\nTypes:Enchantment\nR:Event$ RemoveCounter | ValidCounterType$ STUN | ValidCard$ Permanent.OppCtrl | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Text.\nOracle:Text.";
fn scene(price: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[price, FOX, CUB, SHARD, STOP], &[]),
        2404,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let source = sc.card(A, Battlefield, BELL);
    (sc, source)
}
fn announce(s: &mut Script, max: u32, x: u32) {
    s.activate(BELL);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
    assert!(engine_core::step(&mut s.st, Response::Number(max + 1)).is_err());
    s.respond(Response::Number(x));
}
#[test]
fn announce_before_targeting_and_allocate_among_your_eligible_creatures_after_mana() {
    let (mut sc, source) = scene(PRICE);
    sc.card(A, Battlefield, "Swamp");
    let first = sc.card(A, Battlefield, NAME);
    let second = sc.card(A, Battlefield, NAME);
    let enemy = sc.card(B, Battlefield, NAME);
    let target = sc.card(B, Battlefield, NAME);
    for id in [first, second] {
        sc.counters(id, C::PlusOne, 2);
    }
    sc.counters(source, C::PlusOne, 3);
    sc.counters(first, C::CHARGE, 7);
    sc.counters(enemy, C::PlusOne, 5);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("Remove X +1/+1 counters from among creatures you control"),
        "{text}"
    );
    announce(&mut s, 4, 3);
    s.target_object(target).pay();
    assert_eq!(s.kind(), ChoiceKind::RemoveCounters);
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(
        s.options(),
        [first, second].map(|id| OptionDesc::CounterShare {
            from: Target::Object(id),
            kind: Some(C::PlusOne)
        })
    );
    let hash = s.st.state_hash();
    for shares in [vec![0, 3], vec![1, 1], vec![1, 1, 1]] {
        assert!(engine_core::step(&mut s.st, Response::Allocate(shares)).is_err());
    }
    assert_eq!(s.st.state_hash(), hash);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.respond(Response::Allocate(vec![2, 1]));
        assert_eq!(game.st.object(first).counters_of(C::PlusOne), 0);
        assert_eq!(game.st.object(second).counters_of(C::PlusOne), 1);
        assert_eq!(game.st.object(first).counters_of(C::CHARGE), 7);
        assert_eq!(game.st.object(enemy).counters_of(C::PlusOne), 5);
        assert_eq!(chars(&game.st, target).toughness, Some(4));
        game.pass_all();
        assert_eq!(chars(&game.st, target).toughness, Some(1));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn a_target_can_pay_the_cost_then_die_to_state_based_actions() {
    let (mut sc, _) = scene(PRICE);
    sc.card(A, Battlefield, "Swamp");
    let cub = sc.card(A, Battlefield, "Test Flint Cub");
    sc.counters(cub, C::PlusOne, 1);
    let mut s = Script::new(sc.build());
    announce(&mut s, 1, 1);
    s.target_object(cub).pay();
    assert!(s.find(A, Graveyard, "Test Flint Cub").is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn bound_x_by_the_pool_that_survives_mana_production() {
    let (mut sc, _) = scene(PRICE);
    let shard = sc.card(A, Battlefield, "Test Flint Shard");
    let left = sc.card(A, Battlefield, NAME);
    let right = sc.card(A, Battlefield, NAME);
    sc.counters(shard, C::PlusOne, 4);
    sc.counters(left, C::PlusOne, 1);
    sc.counters(right, C::PlusOne, 1);
    let mut s = Script::new(sc.build());
    announce(&mut s, 2, 2);
    s.target_object(left).pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Flint Shard").is_some());
    assert_eq!(chars(&s.st, left).power, Some(2));
    assert_eq!(s.st.object(right).counters_of(C::PlusOne), 0);
}
#[test]
fn zero_is_legal_even_when_removal_is_prohibited() {
    let (mut sc, _) = scene(&PRICE.replace("/P1P1/", "/STUN/"));
    sc.card(A, Battlefield, "Swamp");
    sc.card(B, Battlefield, "Test Flint Fog");
    let fox = sc.card(A, Battlefield, NAME);
    sc.counters(fox, C::STUN, 3);
    let mut s = Script::new(sc.build());
    announce(&mut s, 0, 0);
    s.target_object(fox).pay().pass_all();
    assert_eq!(s.st.object(fox).counters_of(C::STUN), 3);
    assert_eq!(chars(&s.st, fox).power, Some(4));
}
#[test]
fn a_permanent_matching_two_filters_only_counts_once() {
    let (mut sc, _) = scene(&PRICE.replace("/Creature>", "/Creature;Artifact>"));
    sc.card(A, Battlefield, "Swamp");
    let fox = sc.card(A, Battlefield, NAME);
    sc.counters(fox, C::PlusOne, 2);
    let mut s = Script::new(sc.build());
    announce(&mut s, 2, 2);
    s.target_object(fox).pay().pass_all();
    assert_eq!(chars(&s.st, fox).toughness, Some(2));
}
#[test]
fn unbound_costs_and_unsupported_payment_forms_stay_blocked() {
    for price in [
        PRICE.replace("Count$xPaid", "Count$YourHand"),
        PRICE.replace("/P1P1/", "/Any/"),
        PRICE.replace("/Creature>", "/Creature.OppCtrl>"),
        PRICE.replace("/Creature>", "/CARDNAME>"),
        PRICE.replace("B Remove", "X B Remove"),
        PRICE.replace("B Remove", "B Sac<1/Creature> Remove"),
        PRICE.replace("ValidTgts$ Creature", "ValidTgts$ Creature.cmcEQX"),
    ] {
        assert!(!forge_test_blockers(&price).is_empty(), "{price}");
    }
}
