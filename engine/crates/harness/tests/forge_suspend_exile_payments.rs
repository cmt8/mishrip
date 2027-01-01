//! D-2184. See docs/rules-notes/d2184-suspend-exile-payment.md.
use card_model::{CardDefId, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WAIT: &str = "Name:Test Bronze Clock\nManaCost:0\nTypes:Artifact\n\
 A:AB$ PutCounter | Cost$ 1 ExileFromHand<1/Card.nonLand/nonland card> | CostDesc$ Text. | Defined$ ExiledCards | CounterType$ TIME | CounterNum$ 1 | SubAbility$ Give | SpellDescription$ Text.\n\
 SVar:Give:DB$ Pump | Defined$ ExiledCards.withoutSuspend | KW$ Suspend | PumpZone$ Exile | Duration$ Permanent\nOracle:Text.";
const FOX: &str = "Name:Test Bronze Fox\nManaCost:7\nTypes:Creature Fox\nPT:2/1\nOracle:";
const ECHO: &str = "Name:Test Bronze Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target activated ability.";
fn activated(printed: bool) -> Script {
    let fox = if printed {
        FOX.replace("Oracle:", "K:Suspend:4:3\nOracle:")
    } else {
        FOX.into()
    };
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[WAIT, ECHO, &fox], &[]),
        2184,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let clock = sc.card(A, Battlefield, "Test Bronze Clock");
    sc.card(A, Battlefield, "Forest");
    let land = sc.card(A, Hand, "Forest");
    let old = sc.card(A, Hand, "Test Bronze Fox");
    sc.card(A, Hand, "Test Bronze Echo");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(clock)).join(" ");
    assert!(
        text.contains("time counter") && text.contains("gains suspend"),
        "{text}"
    );
    s.activate("Test Bronze Clock").pay();
    assert_eq!(s.kind(), ChoiceKind::ExileFromHand);
    assert!(!s.options().contains(&OptionDesc::Card { card: land }));
    s.pick("exile the fox", |_, o| *o == OptionDesc::Card { card: old })
        .pay();
    let id = s.find(A, Exile, "Test Bronze Fox").unwrap();
    assert_ne!(id, old);
    assert_eq!(s.st.object(id).counters_of(CounterKind::TIME), 0);
    assert!(player_view(&s.st, B).exile[0].granted.is_empty());
    Script::new(load_json(&save_json(&s.st)).unwrap())
}
fn upkeep(s: &mut Script, player: PlayerId) {
    for _ in 0..100 {
        if s.st.turn.active == player
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("missing upkeep")
}
#[test]
fn cr_400_7j_separate_payment_and_resolution_with_or_without_printed_suspend() {
    for printed in [false, true] {
        let mut s = activated(printed);
        let id = s.find(A, Exile, "Test Bronze Fox").unwrap();
        s.pass_all();
        assert_eq!(s.st.object(id).counters_of(CounterKind::TIME), 1);
        assert_eq!(
            player_view(&s.st, B).exile[0]
                .granted
                .iter()
                .filter(|a| a.card == CardDefId::SUSPEND)
                .count(),
            if printed { 0 } else { 2 }
        );
        upkeep(&mut s, B);
        assert!(s.st.stack.is_empty());
        upkeep(&mut s, A);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all().pass_all();
        assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
        s.respond(Response::Pick(vec![0])).pass_all();
        assert!(s.find(A, Battlefield, "Test Bronze Fox").is_some());
    }
}
#[test]
fn cr_707_10_the_copy_uses_the_same_card_and_does_not_double_grant() {
    let mut s = activated(false);
    let id = s.find(A, Exile, "Test Bronze Fox").unwrap();
    let ability = s.st.stack[0].id;
    s.cast("Test Bronze Echo")
        .target_object(ability)
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::TIME), 2);
    assert_eq!(
        player_view(&s.st, B).exile[0]
            .granted
            .iter()
            .filter(|a| a.card == CardDefId::SUSPEND)
            .count(),
        2
    );
}
#[test]
fn ambiguous_payments_and_unconditional_grants_remain_blocked() {
    for card in [
        WAIT.replace("Hand<1", "Hand<2"),
        WAIT.replace("Card.nonLand", "Card"),
        WAIT.replace(".withoutSuspend", ""),
        WAIT.replace("Duration$ Permanent", "Duration$ EndOfTurn"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
