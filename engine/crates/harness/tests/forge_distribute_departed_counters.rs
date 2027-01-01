//! D-2101. A division on resolution, using last known information.
use ai::{HeuristicAgent, RandomAgent};
use card_model::{CounterKind as C, DivisionKind};
use engine_core::{
    Agent, ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BIRD: &str = "Name:Test Wind Gourmand\nManaCost:1\nTypes:Creature Bird\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | OptionalDecider$ TriggeredCardController | Execute$ Share | TriggerDescription$ Text.\n\
 SVar:Share:DB$ PutCounter | Choices$ Creature.YouCtrl | ChoiceTitle$ Share the gift | CounterType$ P1P1 | CounterNum$ Portion | ChoiceAmount$ Portion | MinChoiceAmount$ 1 | DividedAsYouChoose$ Portion\n\
 SVar:Portion:TriggeredCard$CardCounters.P1P1\nOracle:Text.";
const SWEEP: &str = "Name:Test Wind Sweep\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHRINK: &str = "Name:Test Wind Chill\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Creature | CounterType$ M1M1 | CounterNum$ 3 | SpellDescription$ Text.\nOracle:Text.";
const OWL: &str =
    "Name:Test Wind Owl\nManaCost:1\nTypes:Creature Bird\nPT:2/3\nK:Shroud\nOracle:Shroud";
const SNAKE: &str =
    "Name:Test Wind Snake\nManaCost:0\nTypes:Creature Snake\nPT:1/2\nK:Flash\nOracle:Flash";
const WOLF: &str = "Name:Test Wind Wolf\nManaCost:2\nTypes:Creature Wolf\nPT:3/3\n\
 S:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Wind Buds\nManaCost:4\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn start(n: u32, owls: usize, double: bool, kill: &str) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BIRD, SWEEP, SHRINK, OWL, SNAKE, WOLF, DOUBLE], &[]),
        2101,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    let bird = sc.card(A, Battlefield, "Test Wind Gourmand");
    if n > 0 {
        sc.counters(bird, C::PlusOne, n);
    }
    sc.counters(bird, C::CHARGE, 4);
    sc.card(B, Battlefield, "Test Wind Snake");
    sc.card(A, Battlefield, "Test Wind Wolf");
    if double {
        sc.card(A, Battlefield, "Test Wind Buds");
    }
    let ids = (0..owls)
        .map(|_| sc.card(A, Battlefield, "Test Wind Owl"))
        .collect();
    sc.cards(A, Hand, &[kill, "Test Wind Snake"]);
    let mut s = Script::new(sc.build());
    s.cast(kill).target_object(bird).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(player_view(&s.st, A).stack[0].targets.is_empty());
    (s, ids)
}
fn accept(s: &mut Script) {
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
}
fn count(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(C::PlusOne)
}
#[test]
fn late_arrivals_shroud_and_replacements_share_a_single_saved_allocation() {
    let (mut s, mut ids) = start(3, 2, true, "Test Wind Sweep");
    s.cast("Test Wind Snake").pass_all();
    ids.push(s.find(A, Battlefield, "Test Wind Snake").unwrap());
    s.pass_all();
    accept(&mut s);
    assert_eq!(
        s.kind(),
        ChoiceKind::Divide {
            kind: DivisionKind::Counters(C::PlusOne)
        }
    );
    assert_eq!(
        s.options(),
        ids.iter()
            .map(|&card| OptionDesc::Card { card })
            .collect::<Vec<_>>()
    );
    assert_eq!(
        s.decision().prim,
        Primitive::Allocate {
            total: 3,
            per_min: vec![0; 3],
            per_max: vec![3; 3]
        }
    );
    for split in [vec![1, 1, 0], vec![1, 2, 2], vec![3]] {
        assert!(s.decision().validate(&Response::Allocate(split)).is_err());
    }
    let view = player_view(&s.st, A);
    let bot = HeuristicAgent::new(1, s.st.catalog.clone()).decide(&view, s.decision());
    assert!(s.decision().validate(&bot).is_ok());
    let random = RandomAgent::new(8).decide(&view, s.decision());
    assert!(s.decision().validate(&random).is_ok());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Allocate(vec![1, 0, 2]));
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(
            ids.iter().map(|&id| count(g, id)).collect::<Vec<_>>(),
            [2, 0, 4]
        );
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn opposing_counter_cancellation_uses_the_count_before_simultaneous_death() {
    let (mut s, ids) = start(2, 1, false, "Test Wind Chill");
    s.pass_all();
    accept(&mut s);
    assert_eq!(count(&s, ids[0]), 2);
}
#[test]
fn declining_no_counters_or_no_eligible_creatures_skips_distribution() {
    for (n, owls) in [(4, 1), (0, 2), (2, 0)] {
        let (mut s, ids) = start(n, owls, false, "Test Wind Sweep");
        s.pass_all();
        if n != 0 && owls != 0 {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(ids.into_iter().all(|id| count(&s, id) == 0));
    }
}
#[test]
fn a_different_amount_counter_kind_recipient_or_source_is_not_this_division() {
    for bad in [
        BIRD.replace("CounterNum$ Portion", "CounterNum$ 2"),
        BIRD.replace("CardCounters.P1P1", "CardCounters.CHARGE"),
        BIRD.replace("Creature.YouCtrl", "Creature"),
        BIRD.replace("Card.Self", "Creature.Other"),
        BIRD.replace("MinChoiceAmount$ 1", "MinChoiceAmount$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
