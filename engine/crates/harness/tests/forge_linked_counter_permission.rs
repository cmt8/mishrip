//! D-2229. See docs/rules-notes/d2229-linked-counter-payment.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Winter Attendant";
const HOST: &str = "Name:Test Winter Attendant
ManaCost:2
Types:Creature Fox
PT:2/4
A:AB$ ChangeZone | Cost$ 0 | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card
S:Mode$ Continuous | Affected$ Creature.YouOwn+ExiledWithSource | Condition$ PlayerTurn | MayPlay$ True | EffectZone$ Battlefield | AffectedZone$ Exile | RaiseCost$ RemoveAnyCounter<3/Any/Creature>
Oracle:Text.";
const FOX: &str = "Name:Test Snow Fox
ManaCost:1
Types:Creature Fox
PT:2/1
Oracle:";
const QUICK: &str = "Name:Test Slate Fox
ManaCost:6
Types:Creature Fox
PT:2/2
K:Flash
S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0
Oracle:Text.";
const STONE: &str = "Name:Test Slate
ManaCost:0
Types:Artifact
Oracle:";

fn scene() -> (Scenario, ObjectId) {
    assert_eq!(forge_test_blockers(HOST), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, FOX, QUICK, STONE], &[]),
        2229,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let source = sc.card(A, Battlefield, NAME);
    (sc, source)
}
fn exile(s: &mut Script, source: ObjectId, card: ObjectId) -> ObjectId {
    s.pick(
        "exile",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..}if *id==source),
    )
    .target_object(card)
    .pay()
    .pass_all();
    *s.st.zones.exile.last().unwrap()
}
fn offers(s: &Script) -> Vec<(ObjectId, ObjectId, bool)> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ZoneCast {
                source, card, alt, ..
            } => Some((*source, *card, alt.is_some())),
            _ => None,
        })
        .collect()
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "linked cast",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..} if *card==id),
    )
    .pay();
}

#[test]
fn cr_607_2a_each_source_grants_only_its_own_link_and_the_caster_must_own_the_card() {
    let (mut sc, source) = scene();
    let other = sc.card(A, Battlefield, NAME);
    sc.counters(source, C::PlusOne, 3);
    sc.card(A, Exile, "Test Slate Fox");
    let foreign = sc.card(B, Graveyard, "Test Slate Fox");
    let rock = sc.card(A, Graveyard, "Test Slate");
    let expensive = sc.card(A, Graveyard, "Test Snow Fox");
    let quick = sc.card(A, Graveyard, "Test Slate Fox");
    let mut s = Script::new(sc.build());
    exile(&mut s, source, foreign);
    exile(&mut s, other, rock);
    exile(&mut s, other, expensive);
    assert!(offers(&s).is_empty());
    let card = exile(&mut s, other, quick);
    assert_eq!(offers(&s), [(other, card, true)]);
    cast(&mut s, card);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Slate Fox").is_some());
    assert_eq!(s.st.object(source).counters_of(C::PlusOne), 0);
}

#[test]
fn cr_601_2h_split_and_repeat_the_payment_even_with_an_alternative_cost() {
    let (mut sc, source) = scene();
    let ally = sc.card(A, Battlefield, "Test Snow Fox");
    sc.counters(source, C::PlusOne, 4);
    sc.counters(ally, C::STUN, 2);
    sc.card(A, Battlefield, "Forest");
    let fox = sc.card(A, Graveyard, "Test Snow Fox");
    let quick = sc.card(A, Graveyard, "Test Slate Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("three counters from among creatures you control"),
        "{text}"
    );
    let first = exile(&mut s, source, fox);
    let second = exile(&mut s, source, quick);
    cast(&mut s, first);
    assert_eq!(s.kind(), ChoiceKind::RemoveCounters);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Allocate(vec![1, 2])).pass_all();
        assert_eq!(g.st.object(source).counters_of(C::PlusOne), 3);
        assert_eq!(g.st.object(ally).counters_of(C::STUN), 0);
        assert_eq!(offers(g), [(source, second, true)]);
        cast(g, second);
        g.pass_all();
        assert_eq!(g.st.object(source).counters_of(C::PlusOne), 0);
        assert!(g.find(A, Battlefield, "Test Slate Fox").is_some());
        assert_eq!(
            g.count(|e| matches!(e, engine_core::Event::SpellCast { .. })),
            2
        );
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}

#[test]
fn cr_118_3_only_your_creatures_can_supply_the_payment() {
    let (mut sc, source) = scene();
    let rock = sc.card(A, Battlefield, "Test Slate");
    let foreign = sc.card(B, Battlefield, "Test Snow Fox");
    sc.counters(source, C::PlusOne, 2);
    sc.counters(rock, C::PlusOne, 3);
    sc.counters(foreign, C::PlusOne, 3);
    let quick = sc.card(A, Graveyard, "Test Slate Fox");
    let mut s = Script::new(sc.build());
    exile(&mut s, source, quick);
    assert!(offers(&s).is_empty());
}

#[test]
fn flash_does_not_bypass_the_turn_restriction() {
    let (mut sc, source) = scene();
    sc.turn(B, Step::PrecombatMain);
    sc.counters(source, C::PlusOne, 3);
    let quick = sc.card(A, Graveyard, "Test Slate Fox");
    let mut s = Script::new(sc.build());
    s.pass();
    exile(&mut s, source, quick);
    s.pass();
    assert!(offers(&s).is_empty());
}

#[test]
fn ambiguous_links_and_different_prices_stay_blocked() {
    for bad in [
        HOST.replace("3/Any/Creature","0/Any/Creature"),
        HOST.replace("3/Any/Creature","3/Any/Permanent"),
        HOST.replace("3/Any/Creature","3/P1P1/Creature"),
        HOST.replace("PlayerTurn","OpponentTurn"),
        HOST.replace("YouOwn+",""),
        HOST.replace("S:Mode", "A:AB$ ChangeZone | Cost$ 1 | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card\nS:Mode"),
    ]{
        assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");
    }
}

#[test]
fn cr_601_3_another_exile_permission_needs_no_counters() {
    let fox=FOX.replace("Oracle:","S:Mode$ Continuous | Affected$ Card.Self | AffectedZone$ Exile | EffectZone$ Exile | MayPlay$ True\nOracle:Text.");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, &fox], &[]),
        2230,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let source = sc.card(A, Battlefield, NAME);
    sc.counters(source, C::PlusOne, 3);
    sc.card(A, Battlefield, "Forest");
    let fox = sc.card(A, Graveyard, "Test Snow Fox");
    let mut s = Script::new(sc.build());
    let card = exile(&mut s, source, fox);
    assert_eq!(offers(&s), [(source, card, false)]);
    assert!(s.can_cast("Test Snow Fox"));
    s.cast("Test Snow Fox").pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Snow Fox").is_some());
    assert_eq!(s.st.object(source).counters_of(C::PlusOne), 3);
}
