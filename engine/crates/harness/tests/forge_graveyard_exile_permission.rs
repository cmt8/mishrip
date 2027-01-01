//! D-2286. See docs/rules-notes/d2286-graveyard-exile-permission.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Mire Guide\nManaCost:1\nTypes:Creature Druid\nPT:2/2\n\
S:Mode$ Continuous | Affected$ Creature.YouOwn | Condition$ PlayerTurn | MayPlay$ True | MayPlayLimit$ 1 | RaiseCost$ ExileFromGrave<2/Card/other cards> | EffectZone$ Battlefield | AffectedZone$ Graveyard | Description$ Text.\n\
T:Mode$ ChangesZoneAll | ValidCards$ Creature.YouCtrl+ThisTurnEnteredFrom_Graveyard,Creature.YouCtrl+wasCastFromGraveyard | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\nOracle:Whenever one or more creatures you control enter, text.";
const FOX: &str =
    "Name:Test Mire Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/2\nK:Flash\nOracle:Flash";
const ELK: &str =
    "Name:Test Mire Elk\nManaCost:2\nTypes:Creature Elk\nPT:2/3\nK:Delve\nOracle:Delve";
const WOLF: &str = "Name:Test Mire Wolf\nManaCost:G\nTypes:Creature Wolf\nPT:3/3\n\
A:SP$ PermanentCreature | Cost$ G ExileFromGrave<1/Creature>\nOracle:Text.";
const BIRD: &str = "Name:Test Mire Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nK:Escape:G ExileFromGrave<1/Card.Other/other>\nOracle:Text.";
const RISE: &str = "Name:Test Mire Dawn\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Mire Fog\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(spare: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, FOX, ELK, WOLF, BIRD, RISE, CUT], &[]),
        2286,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Graveyard, &vec!["Forest"; spare]);
    sc
}
fn offers(s: &Script, spell: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ZoneCast{card,..} if *card==spell))
}
fn cast(s: &mut Script, spell: ObjectId) {
    s.pick(
        "graveyard permission",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..} if *card==spell),
    )
    .pay();
}
fn pay_two(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    s.respond(Response::Pick(vec![0, 1]));
}
fn marks(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::PlusOne)
}

#[test]
fn only_other_cards_in_your_graveyard_can_pay_on_your_turn() {
    for (active, spare) in [(A, 1), (A, 2), (B, 2)] {
        let mut sc = scene(spare);
        sc.turn(active, Step::PrecombatMain);
        let guide = sc.card(A, Battlefield, "Test Mire Guide");
        let fox = sc.card(A, Graveyard, "Test Mire Fox");
        let other = sc.card(B, Graveyard, "Test Mire Fox");
        let mut s = Script::new(sc.build());
        if active == B {
            s.pass();
        }
        assert_eq!(s.who(), A);
        let words = rules_text(s.st.card_def(guide)).join(" ");
        assert!(
            words.starts_with("During each of your turns, you may cast one creature spell")
                && words.contains("exiling two other cards")
                && words.contains("if one or more"),
            "{words}"
        );
        assert!(!offers(&s, other));
        assert_eq!(offers(&s, fox), active == A && spare == 2);
        if offers(&s, fox) {
            cast(&mut s, fox);
            assert_eq!(s.options().len(), 2);
            assert!(!s.options().contains(&OptionDesc::Card { card: fox }));
            pay_two(&mut s);
            s.pass_all().pass_all();
            assert_eq!(marks(&s, guide), 1);
        }
    }
}

#[test]
fn permission_and_printed_graveyard_cost_reserve_disjoint_cards() {
    for spare in [1, 2] {
        let mut sc = scene(spare);
        sc.card(A, Battlefield, "Test Mire Guide");
        sc.card(A, Battlefield, "Forest");
        let wolf = sc.card(A, Graveyard, "Test Mire Wolf");
        let fox = sc.card(A, Graveyard, "Test Mire Fox");
        let mut s = Script::new(sc.build());
        assert_eq!(offers(&s, wolf), spare == 2);
        if spare == 2 {
            cast(&mut s, wolf);
            assert_eq!(s.options(), [OptionDesc::Card { card: fox }]);
            s.respond(Response::Pick(vec![0]));
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                assert!(!g.options().contains(&OptionDesc::Card { card: fox }));
                pay_two(g);
                g.pass_all().pass_all();
                assert_eq!(g.st.zones.exile.len(), 3);
                assert!(g.find(A, Battlefield, "Test Mire Wolf").is_some());
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}

#[test]
fn delve_cannot_spend_the_cards_reserved_for_the_permission() {
    for spare in [3, 4] {
        let mut sc = scene(spare);
        sc.card(A, Battlefield, "Test Mire Guide");
        let elk = sc.card(A, Graveyard, "Test Mire Elk");
        let mut s = Script::new(sc.build());
        assert_eq!(offers(&s, elk), spare == 4);
        if spare == 4 {
            cast(&mut s, elk);
            assert_eq!(s.kind(), ChoiceKind::Delve);
            s.respond(Response::Pick(vec![0, 1]));
            pay_two(&mut s);
            s.pass_all().pass_all();
            assert_eq!(s.st.zones.exile.len(), 4);
        }
    }
}

#[test]
fn casting_by_escape_does_not_consume_the_once_per_turn_permission() {
    let mut sc = scene(6);
    let guide = sc.card(A, Battlefield, "Test Mire Guide");
    sc.card(A, Battlefield, "Forest");
    let bird = sc.card(A, Graveyard, "Test Mire Bird");
    let fox = sc.card(A, Graveyard, "Test Mire Fox");
    let another = sc.card(A, Graveyard, "Test Mire Fox");
    let mut s = Script::new(sc.build());
    assert!(offers(&s, bird));
    s.cast_with("Test Mire Bird")
        .pay()
        .pick(
            "exile a land",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Forest"),
        )
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    assert_eq!(marks(&s, guide), 1);
    cast(&mut s, fox);
    pay_two(&mut s);
    s.pass_all().pass_all();
    assert_eq!(marks(&s, guide), 2);
    assert_eq!(s.st.object(another).zone, Graveyard);
    assert!(!offers(&s, another));
}

#[test]
fn returning_the_source_in_the_group_triggers_only_once() {
    let mut sc = scene(0);
    sc.cards(
        A,
        Graveyard,
        &["Test Mire Guide", "Test Mire Fox", "Test Mire Elk"],
    );
    sc.cards(
        A,
        Hand,
        &["Test Mire Dawn", "Test Mire Fog", "Test Mire Fox"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Mire Dawn").pass_all();
    let guide = s.find(A, Battlefield, "Test Mire Guide").unwrap();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Mire Fog")
        .target("Test Mire Elk")
        .pass_all()
        .pass_all();
    assert_eq!(marks(&s, guide), 1);
    s.cast("Test Mire Fox").pass_all();
    assert!(s.st.stack.is_empty());
}

#[test]
fn reject_ambiguous_graveyard_permissions_and_events() {
    assert!(forge_test_blockers(GUIDE).is_empty());
    for (was, now) in [
        ("MayPlayLimit$ 1", "MayPlayLimit$ 2"),
        ("PlayerTurn", "OpponentTurn"),
        ("2/Card/other cards", "2/Creature/other cards"),
        ("2/Card/other cards", "0/Card/other cards"),
        ("Creature.YouOwn", "Creature.OppOwn"),
        ("YouCtrl+wasCast", "OppCtrl+wasCast"),
        ("EnteredFrom_Graveyard", "EnteredFrom_Exile"),
        ("Defined$ Self", "Defined$ TriggeredCard"),
    ] {
        assert!(
            !forge_test_blockers(&GUIDE.replace(was, now)).is_empty(),
            "{now}"
        );
    }
}
