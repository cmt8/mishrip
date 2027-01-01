//! D-1643. See docs/rules-notes/d1643-paid-graveyard-target.md.
use card_model::{ManaSymbol, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mist Caller";
const CALLER: &str = "Name:Test Mist Caller\nManaCost:U\nTypes:Creature Spirit\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | OptionalDecider$ You | Execute$ Lift | TriggerDescription$ Text.\n\
 SVar:Lift:AB$ ChangeZone | Cost$ X | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.Spirit+Other | TargetsWithDefinedController$ TriggeredCardController\n\
 SVar:X:Targeted$CardManaCost\nOracle:When this creature dies, you may pay {X}. If you do, return another target Spirit creature card with mana value X from your graveyard to the battlefield.";
const SPIRIT: &str = "Name:Test Mist Guard\nManaCost:1 U\nTypes:Creature Spirit\nPT:2/3\nOracle:";
const FREE: &str = "Name:Test Mist Wall\nManaCost:X\nTypes:Creature Spirit\nPT:0/3\nOracle:";
const WOLF: &str = "Name:Test Small Wolf\nManaCost:1\nTypes:Creature Wolf\nPT:1/3\nOracle:";
const KILL: &str = "Name:Test Fade\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Seal\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const STORE: &str = "Name:Test Fog Store\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | Amount$ 2 | RestrictValid$ CostContainsX | SpellDescription$ Text.\nOracle:Text.";
const BOTH: &str = "T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Graveyard | Execute$ LiftSelf | TriggerDescription$ Text.\n\
 SVar:LiftSelf:AB$ ChangeZone | Cost$ U | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Hand\n";

fn scene(card: &str, mana: usize) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, SPIRIT, FREE, WOLF, KILL, EXILE, STORE], &[]),
        1643,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    for _ in 0..mana {
        sc.card(A, Battlefield, "Island");
    }
    sc.card(A, Hand, "Test Fade");
    sc.card(B, Hand, "Test Seal");
    sc.card(B, Graveyard, "Test Mist Guard");
    sc.card(A, Graveyard, "Test Small Wolf");
    let id = sc.card(A, Battlefield, NAME);
    (sc, id)
}
fn die(sc: Scenario, id: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("you may pay {X}")
            && text.contains(
                "another target Spirit creature card with mana value X from your graveyard"
            ),
        "{text}"
    );
    s.cast("Test Fade").target_object(id).pass_all();
    s
}
fn price(s: &Script, n: u32) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::PayUnlessCost, A));
    assert!(
        matches!(&s.options()[0],OptionDesc::PayCost{cost} if cost.mana.as_ref().is_some_and(|m|m.symbols==[ManaSymbol::Generic(n)]))
    );
}
#[test]
fn the_target_is_known_before_the_single_payment_choice() {
    for mana in [1, 2] {
        let (mut sc, id) = scene(CALLER, mana);
        let target = sc.card(A, Graveyard, "Test Mist Guard");
        let mut s = die(sc, id);
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(target)
            }]
        );
        s.target_object(target).pass_all();
        if mana == 1 {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.find(A, Graveyard, "Test Mist Guard").is_some());
            continue;
        }
        price(&s, 2);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let n = s.events.len();
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![0])).pay();
            assert!(g.find(A, Battlefield, "Test Mist Guard").is_some());
            assert!(g.find(A, Graveyard, NAME).is_some());
            assert!(
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| g.name(id) == "Island")
                    .all(|&id| g.st.object(id).tapped)
            );
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn zero_can_be_declined_and_the_dying_card_is_never_its_own_target() {
    let (sc, id) = scene(CALLER, 2);
    let s = die(sc, id);
    assert!(s.st.stack.is_empty());
    for accept in [true, false] {
        let (mut sc, id) = scene(CALLER, 0);
        let zero = sc.card(A, Graveyard, "Test Mist Wall");
        let mut s = die(sc, id);
        s.target_object(zero).pass_all();
        price(&s, 0);
        s.respond(Response::Pick(vec![usize::from(!accept)])).pay();
        assert_eq!(s.find(A, Battlefield, "Test Mist Wall").is_some(), accept);
    }
}

#[test]
fn a_different_copy_is_legal_but_removing_it_stops_payment() {
    let (mut sc, id) = scene(CALLER, 2);
    let earlier = sc.card(A, Graveyard, NAME);
    let mut s = die(sc, id);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(earlier)
        }]
    );
    s.target_object(earlier)
        .pass()
        .cast("Test Seal")
        .target_object(earlier)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Exile, NAME).is_some());
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::UnlessPaid { .. })), 0);
}

#[test]
fn the_cost_keeps_its_x_symbol_and_a_sibling_return_is_independent() {
    for order in [vec![0, 1], vec![1, 0]] {
        let (mut sc, id) = scene(&CALLER.replace("Oracle:", &format!("{BOTH}Oracle:")), 1);
        let spirit = sc.card(A, Graveyard, "Test Mist Guard");
        let store = sc.card(A, Battlefield, "Test Fog Store");
        let mut s = die(sc, id);
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order(order)).target_object(spirit);
        for _ in 0..2 {
            s.pass_all();
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            if matches!(&s.options()[0], OptionDesc::PayCost { .. }) {
                price(&s, 2);
                s.respond(Response::Pick(vec![0]))
                    .tap("Test Fog Store", engine_core::mana::ManaType::Colorless)
                    .pay();
            } else {
                s.respond(Response::Pick(vec![0])).pay();
            }
        }
        assert!(s.st.object(store).tapped);
        assert!(s.find(A, Hand, NAME).is_some());
        assert!(s.find(A, Battlefield, "Test Mist Guard").is_some());
    }
}

#[test]
fn other_payers_variables_zones_and_filters_stay_blocked() {
    for bad in [
        CALLER.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        CALLER.replace("Targeted$CardManaCost", "Count$xPaid"),
        CALLER.replace("TriggeredCardController", "Opponent"),
        CALLER.replace("Spirit+Other", "Spirit"),
        CALLER.replace("Spirit+Other", "Spirit+Other+YouOwn"),
        CALLER.replace("Destination$ Battlefield", "Destination$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
