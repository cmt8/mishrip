//! D-1277. CR 701.61a, 601.2g–i, 603.2c and 603.10a.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Gatherer";
const GATHERER: &str = "Name:Test Gatherer\nManaCost:3\nTypes:Creature Squirrel\nPT:2/2\n\
T:Mode$ SacrificedOnce | ValidCard$ Food | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Make | TriggerDescription$ Text.\n\
SVar:Make:DB$ Token | TokenScript$ test_tail\n\
A:AB$ PutCounterAll | Cost$ 2 Forage | ValidCards$ Squirrel.StrictlyOther+YouCtrl | CounterType$ P1P1 | SpellDescription$ Text.\nOracle:Text.";
const COLLECTOR: &str = "Name:Test Collector\nManaCost:2\nTypes:Creature Rat\nPT:1/1\n\
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Offer | TriggerDescription$ Text.\n\
SVar:Offer:AB$ Pump | Cost$ Forage\n\
T:Mode$ Forage | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\nOracle:Text.";
const CANDY: &str = "Name:Test Candy\nManaCost:1\nTypes:Artifact Food\nOracle:";
const FRUIT: &str = "Name:Test Fruit\nManaCost:1\nTypes:Artifact Food\nA:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const FEAST: &str = "Name:Test Feast\nManaCost:0\nTypes:Instant\nA:SP$ SacrificeAll | ValidCards$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const TAIL: &str =
    "Name:Test Tail\nManaCost:no cost\nColors:green\nTypes:Creature Squirrel\nPT:1/1\nOracle:";

fn scene(lands: usize, yard: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[GATHERER, COLLECTOR, CANDY, FRUIT, FEAST],
            &[("test_tail", TAIL)],
        ),
        1277,
    );
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    for _ in 0..lands {
        sc.card(A, Battlefield, "Forest");
    }
    for _ in 0..yard {
        sc.card(A, Graveyard, "Island");
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn offered(s: &Script) -> bool {
    s.has(|s, o| matches!(o, OptionDesc::ActivateAbility{source,..} if s.name(*source)==NAME))
}
fn count(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Foraged { player: A }))
}
#[test]
fn paid_activation_waits_below_the_new_squirrel_and_excludes_itself() {
    for food in [true, false] {
        let mut sc = scene(2, 4);
        let source = sc.card(A, Battlefield, NAME);
        sc.card(A, Battlefield, "Test Candy");
        sc.card(B, Battlefield, "Test Candy");
        let mut s = Script::new(sc.build());
        s.activate(NAME).pay();
        assert_eq!(s.kind(), ChoiceKind::ChooseAdditionalCost);
        assert_eq!(count(&s), 0);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick(
            "forage price",
            |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.sacrifice.is_some()==food),
        );
        if food {
            assert_eq!(s.kind(), ChoiceKind::Sacrifice);
            assert_eq!(s.options().len(), 1);
            s.respond(Response::Pick(vec![0]));
            assert_eq!(s.st.stack.len(), 2);
            s.pass_all();
            assert_eq!(s.st.zones.list(Graveyard, A).len(), 5);
        } else {
            assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
            assert_eq!(s.options().len(), 4);
            s.respond(Response::Pick(vec![0, 2, 3]));
            assert_eq!(s.st.zones.list(Graveyard, A).len(), 1);
            assert_eq!(s.st.zones.list(Exile, A).len(), 3);
        }
        assert_eq!(count(&s), 1);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.object(source).counters_of(CounterKind::PlusOne), 0);
        let token = s.find(A, Battlefield, "Test Tail");
        assert_eq!(token.is_some(), food);
        if let Some(id) = token {
            assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
        }
        assert!(s.find(B, Battlefield, "Test Candy").is_some());
    }
}

#[test]
fn reserve_a_food_or_enough_actual_cards_after_paying_for_mana() {
    for (yard, token, ok) in [
        (0, false, false),
        (2, true, false),
        (2, false, true),
        (3, true, true),
    ] {
        let mut sc = scene(1, yard);
        sc.card(A, Battlefield, NAME);
        let id = sc.card(A, Battlefield, "Test Fruit");
        sc.st.objects.get_mut(&id).unwrap().is_token = token;
        sc.card(B, Battlefield, "Test Candy");
        sc.cards(B, Graveyard, &["Island"; 3]);
        let mut s = Script::new(sc.build());
        assert_eq!(offered(&s), ok, "yard {yard} token {token}");
        if ok {
            s.activate(NAME).pay();
            assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
            s.respond(Response::Pick(vec![0, 1, 2]));
            assert_eq!(count(&s), 1);
            assert_eq!(s.st.zones.list(Graveyard, A).len(), 0);
            assert_eq!(s.st.stack.len(), 2);
        }
    }
}
#[test]
fn one_sacrifice_event_counts_only_your_foods_and_fires_once() {
    for foods in [0, 2] {
        let mut sc = scene(0, 0);
        sc.card(A, Battlefield, NAME);
        for _ in 0..foods {
            sc.card(A, Battlefield, "Test Candy");
        }
        sc.card(B, Battlefield, "Test Candy");
        sc.card(A, Hand, "Test Feast");
        let mut s = Script::new(sc.build());
        s.cast("Test Feast").pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(foods > 0));
        assert_eq!(
            s.count(|e| matches!(e, Event::Sacrificed { .. })),
            foods + 1
        );
        assert_eq!(count(&s), 0);
    }
}
#[test]
fn optional_payment_triggers_only_on_completion() {
    for accept in [false, true] {
        let mut sc = scene(0, 3);
        let rat = sc.card(A, Battlefield, "Test Collector");
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        assert_eq!(count(&s), 0);
        s.pick("optional forage", |_, o| {
            if accept {
                matches!(o, OptionDesc::Accept)
            } else {
                matches!(o, OptionDesc::Decline)
            }
        });
        if accept {
            s.respond(Response::Pick(vec![0, 1, 2]));
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
        }
        assert_eq!(count(&s), usize::from(accept));
        assert_eq!(
            s.st.object(rat).counters_of(CounterKind::PlusOne),
            u32::from(accept)
        );
    }
}
#[test]
fn reject_combined_nonmana_and_variable_costs_and_unhandled_conditions() {
    for price in ["T Forage", "X Forage", "2 Forage Discard<1/Card>"] {
        assert!(!forge_test_blockers(&GATHERER.replace("2 Forage", price)).is_empty());
    }
    assert!(
        !forge_test_blockers(&COLLECTOR.replace(
            "Forage | ValidPlayer$ You",
            "Forage | ValidPlayer$ Opponent"
        ))
        .is_empty()
    );
}
