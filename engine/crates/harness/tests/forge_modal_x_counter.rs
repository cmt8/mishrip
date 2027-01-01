//! D-2384. CR 107.3i, 118.12a, 601.2b and 608.2g.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Broken Mirror";
const SPELL: &str = "Name:Test Broken Mirror\nManaCost:X U\nTypes:Instant\n\
 A:SP$ Charm | Choices$ Read,Stop\n\
 SVar:Read:DB$ Dig | DigNum$ X | ChangeNum$ 2 | DestinationZone$ Hand | LibraryPosition$ 0 | RestRandomOrder$ True | Optional$ True | SpellDescription$ Text.\n\
 SVar:Stop:DB$ Counter | TargetType$ Spell | ValidTgts$ Card | UnlessCost$ Price | UnlessPayer$ TargetedController | SpellDescription$ Text.\n\
 SVar:X:Count$xPaid\nSVar:Price:SVar$X/Twice\nOracle:Choose one —\\n• Look at the top X cards. Put the rest on the bottom in a random order.\\n• Counter target spell unless its controller pays twice {X}.";
const MEND: &str = "Name:Test Mirror Mend\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";

fn scene(lands: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[SPELL, MEND], &[]),
        2384,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Island"; 5]);
    for _ in 0..lands {
        sc.card(B, Battlefield, "Forest");
    }
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Test Mirror Mend");
    sc.cards(
        A,
        Library,
        &["Swamp", "Plains", "Island", "Forest", "Mountain"],
    );
    sc.library(B, "Forest", 8);
    Script::new(sc.build())
}
#[test]
fn the_private_mode_takes_up_to_two_without_drawing_or_revealing() {
    for picks in [vec![], vec![0], vec![0, 2]] {
        let mut s = scene(0);
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("up to two") && text.contains("twice {X}"),
            "{text}"
        );
        s.cast(NAME).mode(0).x(4).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
        assert_eq!(s.options().len(), 4);
        assert!(player_view(&s.st, B).decision.is_none());
        assert!(
            s.decision()
                .validate(&Response::Pick(vec![0, 1, 2]))
                .is_err()
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(picks.clone()));
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(g.st.zones.hands[A.index()].len(), picks.len());
            assert_eq!(g.st.player(A).drawn_this_turn, 0);
            assert_eq!(g.count(|e| matches!(e, Event::Revealed { .. })), 0);
            let library = &g.st.zones.libraries[A.index()];
            assert_eq!(library.len(), 5 - picks.len());
            assert_eq!(g.name(*library.last().unwrap()), "Swamp");
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
fn counter(lands: usize, x: u32) -> Script {
    let mut s = scene(lands);
    s.pass()
        .cast("Test Mirror Mend")
        .pay()
        .pass()
        .cast(NAME)
        .mode(1)
        .x(x)
        .target("Test Mirror Mend")
        .pay()
        .pass_all();
    s
}
#[test]
fn only_the_target_controller_can_pay_the_entire_double_price() {
    let mut s = counter(4, 2);
    assert_eq!(s.who(), B);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| g.name(id) == "Forest" && g.st.object(id).tapped)
                .count(),
            4
        );
        g.pass_all();
        assert_eq!(g.st.player(B).life, 23);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    let s = counter(3, 2);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(B).life, 20);
}
#[test]
fn even_zero_can_be_declined() {
    for allow in [true, false] {
        let mut s = counter(0, 0);
        assert_eq!(s.who(), B);
        s.pick("zero", |_, o| {
            *o == if allow {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        })
        .pay();
        assert_eq!(s.st.stack.len(), usize::from(allow));
    }
}
#[test]
fn reject_a_different_price_payer_or_arithmetic() {
    for bad in [
        SPELL.replace("/Twice", "/Plus.2"),
        SPELL.replace("Count$xPaid", "Count$xPaid/Twice"),
        SPELL.replace("TargetedController", "You"),
        SPELL.replace("pays twice", "pays"),
        SPELL.replace("LibraryPosition$ 0", "LibraryPosition$ 1"),
        SPELL.replace("RestRandomOrder$ True", "RestRandomOrder$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
