//! D-1707. See docs/rules-notes/d1707-combat-payment.md.
use card_model::{CounterKind, ManaSymbol, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FEE: &str = "Name:Test Quiet Throne\nManaCost:1 W\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ BeginCombat | TriggerZones$ Battlefield | ValidPlayer$ Opponent | CheckDefinedPlayer$ You.isMonarch | Execute$ Toll | TriggerDescription$ Text.\n\
SVar:Toll:DB$ Effect | StaticAbilities$ Guard | Duration$ UntilEndOfCombat | UnlessPayer$ TriggeredPlayer | UnlessCost$ X\n\
SVar:Guard:Mode$ CantAttack | ValidCard$ Creature | Target$ You | Description$ Text.\n\
SVar:X:TriggeredPlayer$CardsInHand\nOracle:Text.";
const CROWN: &str = "Name:Test Crown\nManaCost:0\nTypes:Instant\nA:SP$ BecomeMonarch | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const DOG: &str = "Name:Test Guard Dog\nManaCost:1\nTypes:Creature Dog\nPT:1/3\nOracle:Text.";
const WALKER: &str = "Name:Test Stone Singer\nManaCost:2\nTypes:Planeswalker Singer\nLoyalty:3\nA:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Ruin\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";

fn setup(crown: PlayerId, hand: &[&str], lands: usize) -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FEE, CROWN, DOG, WALKER, BREAK], &[]),
        1707,
    );
    sc.turn(B, Step::PrecombatMain);
    sc.st.monarch = Some(crown);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let fee = sc.card(A, Battlefield, "Test Quiet Throne");
    let walker = sc.card(A, Battlefield, "Test Stone Singer");
    sc.counters(walker, CounterKind::LOYALTY, 3);
    let dog = sc.card(B, Battlefield, "Test Guard Dog");
    sc.cards(B, Battlefield, &vec!["Forest"; lands]);
    sc.cards(B, Hand, hand);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
    assert_eq!(s.st.stack.len(), usize::from(crown == A));
    (s, fee, walker, dog)
}

fn payment(s: &Script, n: u32) {
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    assert_eq!(s.decision().player, B);
    assert!(
        matches!(s.options(),[OptionDesc::PayCost{cost},OptionDesc::Decline] if
        cost.mana.as_ref().unwrap().symbols==[ManaSymbol::Generic(n)]),
        "{:?}",
        s.options()
    );
}

fn check(s: &mut Script, dog: ObjectId, walker: ObjectId, allowed: bool) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    for defender in [A, C] {
        assert_eq!(
            s.options().contains(&OptionDesc::Attack {
                attacker: dog,
                defender
            }),
            defender == C || allowed
        );
    }
    assert!(s.options().contains(&OptionDesc::AttackPlaneswalker {
        attacker: dog,
        planeswalker: walker
    }));
}

#[test]
fn price_uses_current_hand_size_after_source_removal_and_declining_blocks_only_one_player() {
    for yes in [true, false] {
        let (mut s, fee, walker, dog) = setup(A, &["Forest", "Forest", "Test Ruin"], 2);
        let text = rules_text(s.st.card_def(fee)).join(" ");
        assert!(
            text.contains("hand") && text.contains("this combat"),
            "{text}"
        );
        s.cast("Test Ruin").target_object(fee).pay().pass_all();
        s.pass_all();
        payment(&s, 2);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.respond(Response::Pick(vec![usize::from(!yes)])).pay();
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|id| s.st.object(**id).tapped)
                .count(),
            if yes { 2 } else { 0 }
        );
        check(&mut s, dog, walker, yes);
        s.respond(Response::Pick(vec![]));
        for _ in 0..12 {
            if s.st.turn.step == Step::PostcombatMain {
                break;
            }
            s.pass_all();
        }
        assert_eq!(s.st.turn.step, Step::PostcombatMain);
        assert!(!s.st.lasting.iter().any(|e| e.until_end_of_combat));
    }
}

#[test]
fn empty_hand_still_allows_a_choice_but_insufficient_mana_does_not() {
    for yes in [true, false] {
        let (mut s, _, walker, dog) = setup(A, &[], 0);
        s.pass_all();
        payment(&s, 0);
        s.respond(Response::Pick(vec![usize::from(!yes)])).pay();
        check(&mut s, dog, walker, yes);
    }
    let (mut s, _, walker, dog) = setup(A, &["Forest"], 0);
    s.pass_all();
    check(&mut s, dog, walker, false);
}

#[test]
fn cr_603_4_monarchy_is_required_at_trigger_and_at_resolution() {
    let (mut s, _, walker, dog) = setup(C, &["Forest"], 1);
    check(&mut s, dog, walker, true);
    let (mut s, _, walker, dog) = setup(A, &["Test Crown", "Forest"], 1);
    s.cast("Test Crown").target_player(C).pay().pass_all();
    s.pass_all();
    check(&mut s, dog, walker, true);
}

#[test]
fn reject_unrelated_payments_durations_and_rules() {
    assert!(forge_test_blockers(FEE).is_empty());
    for (from, to) in [
        ("TriggeredPlayer$CardsInHand", "TriggeredPlayer$LifeTotal"),
        ("BeginCombat", "Upkeep"),
        ("Target$ You", "Target$ You,Planeswalker.YouCtrl"),
        ("UnlessPayer$ TriggeredPlayer", "UnlessPayer$ You"),
        ("ValidCard$ Creature", "ValidCard$ Creature.Red"),
    ] {
        assert!(
            !forge_test_blockers(&FEE.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
