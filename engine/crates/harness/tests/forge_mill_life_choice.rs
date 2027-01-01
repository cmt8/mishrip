//! D-824. CR 603.3d, 608.2h. A draw choice after a private scry.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const ORB: &str = "Name:Test Hollow Orb\nManaCost:2\nTypes:Artifact\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Begin | TriggerDescription$ Text.\n\
SVar:Begin:DB$ PutCounter | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1 | SubAbility$ Look\n\
SVar:Look:DB$ Scry | ScryNum$ 2 | SubAbility$ Offer\n\
SVar:Offer:DB$ GenericChoice | ValidTgts$ Opponent | Choices$ Yes,No\n\
SVar:Yes:DB$ Draw | Defined$ You | NumCards$ 1 | SpellDescription$ Text.\n\
SVar:No:DB$ Mill | Defined$ You | NumCards$ X | RememberMilled$ True | SubAbility$ Loss | SpellDescription$ Text.\n\
SVar:Loss:DB$ LoseLife | Defined$ ParentTarget | LifeAmount$ Y | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$CardCounters.CHARGE\nSVar:Y:Remembered$CardManaCost\n\
Oracle:At the beginning of your end step, put a charge counter on this artifact and scry 2. Then target opponent may have you draw a card. If that player doesn't, you mill X cards, where X is the number of charge counters on this artifact, then that player loses life equal to the total mana value of the milled cards.";
const BREAK: &str = "Name:Test Crush Orb\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const BOOK: &str = "Name:Test Thick Book\nManaCost:4\nTypes:Artifact\nOracle:";
const PAPER: &str = "Name:Test Thin Book\nManaCost:1\nTypes:Artifact\nOracle:";
fn offer(remove: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[ORB, BREAK, BOOK, PAPER], &[]),
        824,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.cards(A, Library, &["Forest", "Test Thin Book", "Test Thick Book"]);
    for p in [B, C] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(A, Battlefield, "Test Hollow Orb");
    sc.counters(id, CounterKind::CHARGE, 1);
    sc.card(A, Graveyard, "Test Thick Book");
    sc.card(C, Hand, "Test Crush Orb");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("loses life") && text.contains("total mana value"),
        "{text}"
    );
    s.pass_all().target_player(B);
    if remove {
        s.pass()
            .pass()
            .cast("Test Crush Orb")
            .target_object(id)
            .pay()
            .pass_all();
    }
    s.pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ScryBottom));
    assert!(player_view(&s.st, B).decision.is_none());
    s.respond(Response::Pick(vec![]))
        .respond(Response::Order(vec![0, 1]));
    assert_eq!(s.who(), B);
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    s
}
#[test]
fn the_opponent_can_allow_a_draw_instead() {
    let mut s = offer(false);
    s.pick("let them draw", |_, o| {
        matches!(o, OptionDesc::Instruction { index: 0, .. })
    });
    assert_eq!(s.st.zones.hands[0].len(), 1);
    assert_eq!(s.st.player(B).life, 40);
}
#[test]
fn mill_uses_the_counter_count_or_its_last_known_value() {
    for remove in [false, true] {
        let mut s = offer(remove);
        let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut replay] {
            g.pick("decline", |_, o| {
                matches!(o, OptionDesc::Instruction { index: 1, .. })
            });
            if g.decision().prim == engine_core::Primitive::Order {
                g.respond(Response::Order(vec![0, 1]));
            }
            assert_eq!(g.st.player(B).life, if remove { 36 } else { 35 });
            assert_eq!(g.st.player(C).life, 40);
        }
        assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
        assert_eq!(&s.events[mark..], &replay.events);
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn reject_unrelated_counter_totals_and_unbounded_notes() {
    for bad in [
        ORB.replace("CardCounters.CHARGE", "CardCounters.TIME"),
        ORB.replace("Defined$ ParentTarget", "Defined$ You"),
        ORB.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        ORB.replace("Remembered$CardManaCost", "Remembered$CardPower"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
