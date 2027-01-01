//! D-2230. See docs/rules-notes/d2230-forage-permission.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Last Harvest";
const HOST: &str = "Name:Test Last Harvest
ManaCost:2
Types:Artifact
A:AB$ Effect | Cost$ T | StaticAbilities$ Permit | Triggers$ Mark
SVar:Permit:Mode$ Continuous | AffectedZone$ Graveyard | Affected$ Creature.nonLand+YouOwn | MayPlay$ True | RaiseCost$ Forage
SVar:Mark:Mode$ SpellCast | TriggerZones$ Command | ValidCard$ Card.CastSa Spell.MayPlaySource | Static$ True | Execute$ Grant
SVar:Grant:DB$ Effect | RememberObjects$ TriggeredCard | ReplacementEffects$ Arrive
SVar:Arrive:Event$ Moved | Destination$ Battlefield | Origin$ Stack | ValidCard$ Card.IsRemembered | ReplacementResult$ Updated | ReplaceWith$ Stamp
SVar:Stamp:DB$ PutCounter | Defined$ ReplacedCard | CounterType$ FINALITY | CounterNum$ 1 | ETB$ True | SubAbility$ Done
SVar:Done:DB$ ChangeZone | Defined$ Self | Origin$ Command | Destination$ Exile
Oracle:Text.";
const FOX: &str = "Name:Test Harvest Fox
ManaCost:1
Types:Creature Fox
PT:2/1
Oracle:";
const HARE: &str = "Name:Test Buried Hare
ManaCost:2
Types:Creature Rabbit
PT:1/2
K:Delve
Oracle:Text.";
const OWL: &str = "Name:Test Harvest Owl
ManaCost:6
Types:Creature Bird
PT:2/2
K:Flash
S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0
Oracle:Text.";
const FOOD: &str = "Name:Test Basket
ManaCost:0
Types:Artifact Food
Oracle:";
const FRUIT: &str = "Name:Test Harvest Pear
ManaCost:0
Types:Artifact Food
A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G
Oracle:Text.";
const BREAK: &str = "Name:Test Harvest Break
ManaCost:0
Types:Instant
A:SP$ Destroy | ValidTgts$ Permanent
Oracle:Text.";

fn scene(grave: usize) -> (Scenario, ObjectId) {
    assert_eq!(forge_test_blockers(HOST), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, FOX, HARE, OWL, FOOD, FRUIT, BREAK], &[]),
        2230,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let source = sc.card(A, Battlefield, NAME);
    sc.cards(A, Graveyard, &vec!["Forest"; grave]);
    (sc, source)
}
fn activate(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.activate(NAME).pass_all();
    s
}
fn offers(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ZoneCast { card, .. } => Some(*card),
            _ => None,
        })
        .collect()
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "forage cast",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..} if *card==id),
    )
    .pay();
}
fn foraged(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Foraged { player: A }))
}
fn finality(s: &Script, name: &str) -> u32 {
    let creature = s.find(A, Battlefield, name).unwrap();
    s.st.object(creature).counters_of(CounterKind::FINALITY)
}

#[test]
fn cr_601_2a_the_spell_and_opposing_cards_do_not_pay_for_forage() {
    for n in [2, 3] {
        let (mut sc, _) = scene(n);
        sc.cards(B, Graveyard, &["Forest"; 3]);
        sc.card(B, Battlefield, "Test Basket");
        sc.card(B, Graveyard, "Test Harvest Owl");
        let owl = sc.card(A, Graveyard, "Test Harvest Owl");
        let mut s = activate(sc);
        if n == 2 {
            assert!(offers(&s).is_empty());
            continue;
        }
        assert_eq!(offers(&s), [owl]);
        cast(&mut s, owl);
        assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
        assert_eq!(s.options().len(), 3);
        s.respond(Response::Pick(vec![0, 1, 2])).pass_all();
        assert_eq!(foraged(&s), 1);
        assert_eq!(finality(&s, "Test Harvest Owl"), 1);
        assert_eq!(s.st.zones.exile.len(), 3);
    }
}

#[test]
fn cr_611_2a_each_cast_gets_its_own_price_and_replacement_after_source_leaves() {
    let (mut sc, source) = scene(2);
    let owl = sc.card(A, Graveyard, "Test Harvest Owl");
    let fox = sc.card(A, Graveyard, "Test Harvest Fox");
    sc.cards(A, Hand, &["Test Harvest Break", "Test Harvest Break"]);
    let basket = sc.card(A, Battlefield, "Test Basket");
    sc.card(A, Battlefield, "Forest");
    let mut s = activate(sc);
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("forag") && text.contains("finality counter"),
        "{text}"
    );
    s.cast("Test Harvest Break")
        .target_object(source)
        .pass_all();
    assert!(offers(&s).contains(&fox));
    cast(&mut s, fox);
    assert_eq!(s.kind(), ChoiceKind::ChooseAdditionalCost);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick(
            "sacrifice food",
            |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.sacrifice.is_some()),
        );
        assert_eq!(g.kind(), ChoiceKind::Sacrifice);
        assert_eq!(g.options(), [OptionDesc::Card { card: basket }]);
        g.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(finality(g, "Test Harvest Fox"), 1);
        assert_eq!(offers(g), [owl]);
        cast(g, owl);
        g.respond(Response::Pick(vec![0, 1, 2])).pass_all();
        assert_eq!(finality(g, "Test Harvest Owl"), 1);
        assert_eq!(foraged(g), 2);
        g.cast("Test Harvest Break")
            .target("Test Harvest Fox")
            .pass_all();
        assert!(g.find(A, Exile, "Test Harvest Fox").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_601_2g_mana_can_supply_the_third_card_but_cannot_spend_the_same_food_twice() {
    for n in [1, 2] {
        let (mut sc, _) = scene(n);
        sc.card(A, Battlefield, "Test Harvest Pear");
        let fox = sc.card(A, Graveyard, "Test Harvest Fox");
        let mut s = activate(sc);
        if n == 1 {
            assert!(offers(&s).is_empty());
        } else {
            assert_eq!(offers(&s), [fox]);
            cast(&mut s, fox);
            assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
            s.respond(Response::Pick(vec![0, 1, 2])).pass_all();
            assert_eq!(finality(&s, "Test Harvest Fox"), 1);
        }
    }
}

#[test]
fn cr_702_66a_delve_and_forage_require_disjoint_payments() {
    for (food, grave, legal) in [(false, 4, false), (false, 5, true), (true, 2, true)] {
        let (mut sc, _) = scene(grave);
        if food {
            sc.card(A, Battlefield, "Test Basket");
        }
        let hare = sc.card(A, Graveyard, "Test Buried Hare");
        let mut s = activate(sc);
        if !legal {
            assert!(offers(&s).is_empty());
            continue;
        }
        assert_eq!(offers(&s), [hare]);
        cast(&mut s, hare);
        assert_eq!(s.kind(), ChoiceKind::Delve);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
        let cards = s.options()[0..2].to_vec();
        s.respond(Response::Pick(vec![0, 1]));
        if food {
            assert_eq!(s.kind(), ChoiceKind::Sacrifice);
            s.respond(Response::Pick(vec![0]));
        } else {
            assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
            assert_eq!(s.options().len(), 3);
            assert!(!s.options().iter().any(|o| cards.contains(o)));
            s.respond(Response::Pick(vec![0, 1, 2]));
        }
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), grave);
        assert_eq!(foraged(&s), 1);
        assert_eq!(finality(&s, "Test Buried Hare"), 1);
    }
}

#[test]
fn finality_and_forage_require_the_matching_permission() {
    let (mut sc, _) = scene(3);
    sc.card(A, Hand, "Test Harvest Fox");
    sc.card(A, Battlefield, "Forest");
    let mut s = activate(sc);
    s.cast("Test Harvest Fox").pay().pass_all();
    assert_eq!(foraged(&s), 0);
    assert_eq!(finality(&s, "Test Harvest Fox"), 0);
}

#[test]
fn ambiguous_prices_and_mismatched_replacements_stay_blocked() {
    for bad in [
        HOST.replace("Forage", "Forage Forage"),
        HOST.replace("Forage", "Forage | MayPlayLimit$ 1"),
        HOST.replace("MayPlaySource", "Self"),
        HOST.replace("FINALITY", "P1P1"),
        HOST.replace("TriggeredCard", "Self"),
        HOST.replace("Creature.nonLand+YouOwn", "Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_601_3_normal_timing_on_an_opponents_turn_and_expiry_at_cleanup() {
    let (mut sc, _) = scene(3);
    sc.turn(B, Step::PostcombatMain);
    sc.card(A, Battlefield, "Forest");
    let owl = sc.card(A, Graveyard, "Test Harvest Owl");
    sc.card(A, Graveyard, "Test Harvest Fox");
    let mut s = Script::new(sc.build());
    s.pass().activate(NAME).pass_all().pass();
    assert_eq!(offers(&s), [owl]);
    for _ in 0..40 {
        if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, A);
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    assert!(offers(&s).is_empty());
}

#[test]
fn delve_cannot_spend_the_three_cards_needed_for_forage() {
    let (mut sc, _) = scene(4);
    sc.card(A, Battlefield, "Forest");
    let hare = sc.card(A, Graveyard, "Test Buried Hare");
    let mut s = activate(sc);
    cast(&mut s, hare);
    assert_eq!(s.kind(), ChoiceKind::Delve);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.respond(Response::Pick(vec![1]));
    assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
    assert_eq!(s.options().len(), 3);
    s.respond(Response::Pick(vec![0, 1, 2])).pass_all();
    assert_eq!(s.st.zones.exile.len(), 4);
    assert_eq!(finality(&s, "Test Buried Hare"), 1);
}
