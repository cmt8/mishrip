//! D-1217. See docs/rules-notes/d1217-shared-cast-limit.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Test Two Bells";
const RING: &str = "Test Clear Note";
const SMALL: &str = "Test High Note";
const BELL: &str = "Name:Test Two Bells\nManaCost:0\nTypes:Instant\n\
 A:SP$ Play | Valid$ Card.YouOwn | ValidZone$ Graveyard,Hand | ValidSA$ Instant,Sorcery | Amount$ 2 | WithTotalCMC$ 5 | Optional$ True | WithoutManaCost$ True | ReplaceGraveyard$ Exile | SubAbility$ Close | SpellDescription$ Text.\n\
 SVar:Close:DB$ ChangeZone | Origin$ Stack | Destination$ Exile\nOracle:Text.";
const NOTE: &str = "Name:Test Clear Note\nManaCost:2 U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const HIGH: &str = "Name:Test High Note\nManaCost:1 W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const DEEP: &str = "Name:Test Deep Note\nManaCost:4 B\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5\nOracle:Text.";
const STOP: &str = "Name:Test Mute\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Instant\nOracle:Text.";
const ECHO: &str = "Name:Test Echo Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nAlternateMode:Adventure\nOracle:\n\nALTERNATE\n\nName:Test Bird Song\nManaCost:6\nTypes:Sorcery Adventure\nA:SP$ GainLife | LifeAmount$ 6\nOracle:Text.";
const TWO: &str = "Name:Test Small Lake\nManaCost:no cost\nTypes:Land\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Lake Song\nManaCost:W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const COSTLY: &str = "Name:Test Soft Note\nManaCost:1 R\nTypes:Instant\nA:SP$ GainLife | Cost$ 1 R Discard<1/Card> | LifeAmount$ 4\nOracle:As an additional cost to cast this spell, discard a card.\\nGain 4 life.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[BELL, NOTE, HIGH, DEEP, STOP, ECHO, TWO, COSTLY], &[]),
        1217,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, HOST);
    sc
}
fn begin(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, HOST).unwrap())).join(" ");
    assert!(
        text.contains("total mana value 5 or less") && text.contains("exile them instead"),
        "{text}"
    );
    s.cast(HOST).pass_all();
    s
}
fn cast(s: &mut Script, id: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.pick("cast one", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn cr_608_2g_each_cast_reduces_the_shared_limit_in_either_order() {
    for reverse in [false, true] {
        let mut sc = scene();
        let a = sc.card(A, Hand, RING);
        let b = sc.card(A, Graveyard, SMALL);
        let big = sc.card(A, Graveyard, "Test Deep Note");
        let other = sc.card(B, Graveyard, SMALL);
        sc.card(A, Exile, SMALL);
        let mut s = begin(sc);
        assert_eq!(s.options().len(), 3);
        assert!(s.options().contains(&OptionDesc::Card { card: big }));
        let (first, last) = if reverse { (b, a) } else { (a, b) };
        cast(&mut s, first);
        assert_eq!(s.options(), [OptionDesc::Card { card: last }]);
        let h = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![8])).is_err());
        assert_eq!(s.st.state_hash(), h);
        s.st = load_json(&save_json(&s.st)).unwrap();
        cast(&mut s, last);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(
            s.count(|e| matches!(e, Event::CastWhileResolving { free: true, .. })),
            2
        );
        assert!(s.find(A, Exile, HOST).is_some());
        s.pass_all().pass_all();
        assert_eq!(s.st.player(A).life, 25);
        assert!(s.find(A, Exile, RING).is_some());
        assert_eq!(s.st.zones.exile.len(), 4);
        assert_eq!(s.find(B, Graveyard, SMALL), Some(other));
        assert_eq!(s.find(A, Graveyard, "Test Deep Note"), Some(big));
    }
}

#[test]
fn cr_601_2h_an_additional_discard_creates_a_new_graveyard_candidate() {
    let mut sc = scene();
    let paid = sc.card(A, Graveyard, "Test Soft Note");
    let old = sc.card(A, Hand, RING);
    let mut s = begin(sc);
    cast(&mut s, paid);
    s.pay().respond(Response::Pick(vec![0]));
    let new = s.find(A, Graveyard, RING).unwrap();
    assert_ne!(old, new);
    cast(&mut s, new);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 27);
    assert_eq!(s.st.zones.exile.len(), 3);
}

#[test]
fn cr_601_3e_offer_only_the_spell_face_and_use_its_mana_value() {
    let mut sc = scene();
    let modal = sc.card(A, Graveyard, "Test Small Lake");
    sc.card(A, Graveyard, "Test Echo Bird");
    sc.card(A, Graveyard, "Test Soft Note");
    let mut s = begin(sc);
    assert_eq!(
        s.options(),
        [OptionDesc::CastFace {
            card: modal,
            face: 1
        }]
    );
    s.pick("sorcery", |_, _| true).pass_all();
    assert_eq!(s.st.player(A).life, 21);
    assert_eq!(s.st.zones.exile.len(), 2);
}

#[test]
fn cr_614_1a_a_later_spell_can_counter_the_first_and_both_are_exiled() {
    let mut sc = scene();
    let one = sc.card(A, Graveyard, RING);
    let two = sc.card(A, Hand, "Test Mute");
    let mut s = begin(sc);
    cast(&mut s, one);
    cast(&mut s, two);
    s.target(RING).pass_all();
    assert_eq!(s.st.player(A).life, 20);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.exile.len(), 3);
}

#[test]
fn cr_202_3_zero_remaining_still_allows_a_zero_value_spell() {
    let mut sc = scene();
    let big = sc.card(A, Graveyard, "Test Deep Note");
    let stop = sc.card(A, Hand, "Test Mute");
    sc.card(A, Hand, SMALL);
    let mut s = begin(sc);
    cast(&mut s, big);
    assert_eq!(s.options(), [OptionDesc::Card { card: stop }]);
    s.respond(Response::Pick(vec![])).pass_all();
    assert_eq!(s.st.player(A).life, 25);
    assert_eq!(s.st.zones.exile.len(), 2);
}

#[test]
fn an_unplayable_hand_and_a_declined_cast_are_private() {
    let mut previous = None;
    for miss in [false, true] {
        let mut sc = scene();
        sc.card(A, Hand, if miss { "Forest" } else { SMALL });
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast(HOST).pass_all();
        assert_eq!(
            s.decision().prim,
            Primitive::PickN {
                min: 0,
                max: usize::from(!miss)
            }
        );
        let report = (
            seat_view(&s.st, Seat::Player(B)),
            EventView::new(&start, Seat::Player(B)).redact(&s.events),
        );
        if let Some(last) = previous {
            assert_eq!(last, report);
        }
        previous = Some(report);
        s.respond(Response::Pick(vec![]));
        assert!(s.find(A, Exile, HOST).is_some());
        assert_eq!(s.st.zones.exile.len(), 1);
    }
}

#[test]
fn reject_other_zones_filters_prices_replacements_and_finish() {
    for bad in [
        BELL.replace("Graveyard,Hand", "Graveyard,Exile"),
        BELL.replace("Instant,Sorcery", "Creature"),
        BELL.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        BELL.replace("WithTotalCMC$ 5", "WithTotalCMC$ X"),
        BELL.replace("Amount$ 2", "Amount$ All"),
        BELL.replace("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Hand"),
        BELL.replace("Origin$ Stack", "Origin$ Exile"),
        BELL.replace("Optional$ True", "Optional$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
