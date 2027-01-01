//! D-2138. An end-step raid trigger instructs each opponent to pay once.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, client::Seat, seat_view,
    testing::Scenario, turn::Step, view::PublicPayment, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const ASSESSOR: &str = "Name:Test Bog Assessor\nManaCost:1 B\nTypes:Creature Rat\nPT:1/2\n\
    T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ RaidTest | Execute$ Toll | TriggerDescription$ Text.\n\
    SVar:Toll:DB$ GenericChoice | Defined$ Opponent | TempRemember$ Chooser | Choices$ Break,Drop | FallbackAbility$ Loss\n\
    SVar:Drop:DB$ LoseLife | Defined$ Remembered | LifeAmount$ 2 | UnlessCost$ Discard<1/Card> | UnlessPayer$ Remembered\n\
    SVar:Break:DB$ LoseLife | Defined$ Remembered | LifeAmount$ 2 | UnlessCost$ Sac<1/Permanent.nonLand/nonland permanent> | UnlessPayer$ Remembered\n\
    SVar:Loss:DB$ LoseLife | Defined$ Remembered | LifeAmount$ 2\nSVar:RaidTest:Count$AttackersDeclared\nOracle:Text.";
const COIN: &str = "Name:Test Bog Coin\nManaCost:1\nTypes:Artifact\nOracle:";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(4),
        forge_test_catalog(&[ASSESSOR, COIN], &[]),
        2138,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 5);
        sc.life(p, 20);
    }
    sc.cards(A, Battlefield, &["Test Bog Assessor", "Test Bog Assessor"]);
    sc
}
fn end(sc: Scenario, attack: bool) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    if attack {
        s.pick(
            "one attacker",
            |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==B),
        );
    }
    for _ in 0..100 {
        if s.st.turn.step == Step::End && s.kind() == ChoiceKind::Priority {
            return s;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).collect()))
            }
            kind => panic!("unexpected choice {kind:?}"),
        };
    }
    panic!("end step missing");
}

#[test]
fn each_trigger_runs_one_round_with_public_actions_and_private_discards() {
    let mut sc = setup();
    let discard = sc.card(B, Hand, "Test Bog Coin");
    let sacrifice = sc.card(C, Battlefield, "Test Bog Coin");
    let land = sc.card(C, Battlefield, "Forest");
    sc.card(D, Hand, "Forest");
    let mut s = end(sc, true);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(
        s.kind(),
        ChoiceKind::PayOrLose {
            life: 2,
            remaining: 1
        }
    );
    s.pick("discard", |_, o| *o == OptionDesc::Card { card: discard });
    assert_eq!(s.who(), C);
    assert!(!s.options().contains(&OptionDesc::Card { card: land }));
    s.pick("sacrifice", |_, o| {
        *o == OptionDesc::Card { card: sacrifice }
    });
    let v = seat_view(&s.st, Seat::Player(D));
    assert_eq!(
        v.public_payments,
        [
            (B, PublicPayment::Discard),
            (C, PublicPayment::Sacrifice(sacrifice))
        ]
    );
    assert_eq!(s.find(B, Hand, "Test Bog Coin"), Some(discard));
    assert_eq!(s.find(C, Battlefield, "Test Bog Coin"), Some(sacrifice));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        assert_eq!(g.who(), D);
        g.pick("lose life", |_, o| *o == OptionDesc::Decline);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.count(|e| matches!(e, Event::Discarded { .. })), 1);
        assert_eq!(g.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
        assert_eq!([A, B, C, D].map(|p| g.st.player(p).life), [20, 19, 20, 18]);
        g.pass_all();
        assert_eq!(g.who(), D);
        g.pick("lose life", |_, o| *o == OptionDesc::Decline);
        assert_eq!([A, B, C, D].map(|p| g.st.player(p).life), [20, 17, 18, 16]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn no_attack_no_raid() {
    let s = end(setup(), false);
    assert!(s.st.stack.is_empty());
    assert_eq!([A, B, C, D].map(|p| s.st.player(p).life), [20; 4]);
}
#[test]
fn mismatched_fallback_or_wrong_cost_stays_blocked() {
    for (before, after) in [
        (
            "LifeAmount$ 2\nSVar:RaidTest",
            "LifeAmount$ 4\nSVar:RaidTest",
        ),
        ("Discard<1/Card>", "Discard<2/Card>"),
        ("Permanent.nonLand", "Permanent"),
        ("UnlessPayer$ Remembered", "UnlessPayer$ You"),
        (
            "FallbackAbility$ Loss",
            "FallbackAbility$ Loss | Secretly$ True",
        ),
    ] {
        let bad = ASSESSOR.replace(before, after);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
