//! D-1013. Creature power limits use X before and after payment.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const KEEPER: &str = "Test Brine Keeper";
const RETURN:&str="Name:Test Brine Keeper
ManaCost:0
Types:Creature Wizard
PT:1/3
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Trade | TriggerDescription$ Text.
SVar:Trade:AB$ Token | Cost$ Sac<1/Creature.Other/another creature> | TokenScript$ test_bead | TokenAmount$ N
SVar:N:Sacrificed$CardPower
A:AB$ ChangeZone | Cost$ XMin1 1 Sac<X/Artifact> | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.powerLEX+YouOwn | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Text.";
const BEAD: &str = "Name:Test Salt Bead\nManaCost:no cost\nTypes:Artifact\nOracle:";
const GEM: &str = "Name:Test Rust Gem\nManaCost:0\nTypes:Artifact Creature Rat\nPT:1/1\nOracle:";
const TWO: &str = "Name:Test Copper Fish\nManaCost:6\nTypes:Creature Fish\nPT:2/2\nOracle:";
const THREE: &str = "Name:Test Copper Drake\nManaCost:1\nTypes:Creature Drake\nPT:3/3\nOracle:";
const NEG: &str = "Name:Test Timid Rat\nManaCost:2\nTypes:Creature Rat\nPT:-1/2\nOracle:";
const CLAIM:&str="Name:Test Horn
ManaCost:1
Types:Artifact
A:AB$ GainControl | Cost$ XMin1 T SubCounter<X/CHARGE> | ValidTgts$ Creature.powerLEX | SpellDescription$ Text.
SVar:X:Count$xPaid
Oracle:Text.";
const BOOST: &str = "Name:Test Surge\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +3 | SpellDescription$ Text.\nOracle:Text.";
const ECHO:&str="Name:Test Silver Horn
ManaCost:0
Types:Artifact
A:AB$ CopySpellAbility | Cost$ T | TargetType$ Activated.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.
Oracle:Copy target activated ability you control. You may choose new targets for the copy.";
fn scene(claim: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[RETURN, GEM, TWO, THREE, NEG, claim, BOOST, ECHO],
            &[("test_bead", BEAD)],
        ),
        1013,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Battlefield, "Forest");
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==id))
}
fn can(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
#[test]
fn the_entry_trade_can_supply_both_a_future_target_and_the_payment() {
    for accept in [false, true] {
        let mut sc = scene(CLAIM);
        sc.card(A, Hand, KEEPER);
        sc.card(A, Battlefield, "Test Copper Fish");
        let mut s = Script::new(sc.build());
        s.cast(KEEPER).pay().pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        let keeper = s.find(A, Battlefield, KEEPER).unwrap();
        let text = rules_text(s.st.card_def(keeper)).join(" ");
        assert!(
            text.contains("power X or less") && text.contains("X can't be 0"),
            "{text}"
        );
        if !accept {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
            assert!(!can(&s, keeper));
            continue;
        }
        s.pick("accept", |_, o| *o == OptionDesc::Accept);
        assert_eq!(s.options().len(), 1);
        s.respond(Response::Pick(vec![0]));
        let fish = s.find(A, Graveyard, "Test Copper Fish").unwrap();
        s.activate(KEEPER);
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 2, max: 2 });
        s.x(2).target_object(fish).pay();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        assert_eq!(s.options().len(), 2);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![0, 1])).pass_all();
            assert!(g.find(A, Battlefield, "Test Copper Fish").is_some());
            assert!(g.find(A, Battlefield, "Test Salt Bead").is_none());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn only_own_graveyard_before_payment_and_current_power_determine_eligible_targets() {
    for n in 0..=3 {
        let mut sc = scene(CLAIM);
        let source = sc.card(A, Battlefield, KEEPER);
        sc.cards(A, Battlefield, &vec!["Test Rust Gem"; n]);
        let fish = sc.card(A, Graveyard, "Test Copper Fish");
        let drake = sc.card(A, Graveyard, "Test Copper Drake");
        let theirs = sc.card(B, Graveyard, "Test Timid Rat");
        let mut s = Script::new(sc.build());
        assert_eq!(can(&s, source), n >= 2);
        if n < 2 {
            continue;
        }
        s.activate(KEEPER);
        assert_eq!(
            s.decision().prim,
            Primitive::PickNumber {
                min: 2,
                max: n as u32
            }
        );
        s.x(2);
        assert!(offered(&s, fish) && !offered(&s, drake) && !offered(&s, theirs));
        assert_eq!(s.options().len(), 1);
        s.target_object(fish)
            .pay()
            .respond(Response::Pick(vec![0, 1]))
            .keep_graveyard_order()
            .pass_all();
        assert!(s.find(A, Battlefield, "Test Copper Fish").is_some());
    }
}
#[test]
fn counters_cover_the_announced_x_and_a_changed_target_fails() {
    for n in 0..=3 {
        let mut sc = scene(CLAIM);
        let horn = sc.card(A, Battlefield, "Test Horn");
        sc.counters(horn, CounterKind::CHARGE, n);
        let fish = sc.card(B, Battlefield, "Test Copper Fish");
        sc.card(A, Hand, "Test Surge");
        let mut s = Script::new(sc.build());
        assert_eq!(can(&s, horn), n >= 2);
        if n < 2 {
            continue;
        }
        s.activate("Test Horn");
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 2, max: n });
        s.x(2).target_object(fish).pay();
        assert_eq!(s.st.object(horn).counters_of(CounterKind::CHARGE), n - 2);
        s.cast("Test Surge")
            .target_object(fish)
            .pay()
            .pass_all()
            .pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(chars(&s.st, fish).controller, B);
    }
}
#[test]
fn negative_power_qualifies_and_copies_cannot_exceed_the_original_x() {
    let mut sc = scene(CLAIM);
    let horn = sc.card(A, Battlefield, "Test Horn");
    sc.card(A, Battlefield, "Test Silver Horn");
    sc.counters(horn, CounterKind::CHARGE, 3);
    let fish = sc.card(B, Battlefield, "Test Copper Fish");
    let rat = sc.card(B, Battlefield, "Test Timid Rat");
    let drake = sc.card(B, Battlefield, "Test Copper Drake");
    let mut s = Script::new(sc.build());
    s.activate("Test Horn");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 1, max: 3 });
    s.x(2).target_object(fish).pay();
    let ability = s.st.stack[0].id;
    s.activate("Test Silver Horn")
        .target_object(ability)
        .pay()
        .pass_all();
    assert!(offered(&s, rat) && !offered(&s, drake));
    s.target_object(rat).pass_all().pass_all();
    assert_eq!(chars(&s.st, rat).controller, A);
    assert_eq!(chars(&s.st, fish).controller, A);
    assert_eq!(s.st.object(horn).counters_of(CounterKind::CHARGE), 1);
}
#[test]
fn without_a_positive_restriction_zero_is_legal_for_negative_power() {
    let mut sc = scene(&CLAIM.replace("XMin1 ", ""));
    sc.card(A, Battlefield, "Test Horn");
    let rat = sc.card(B, Battlefield, "Test Timid Rat");
    let mut s = Script::new(sc.build());
    s.activate("Test Horn")
        .x(0)
        .target_object(rat)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, rat).controller, A);
}
#[test]
fn tapping_x_others_cannot_count_the_sources_own_tap() {
    let card = CLAIM.replace("XMin1 T SubCounter<X/CHARGE>", "T tapXType<X/Artifact>");
    for n in 1..=2 {
        let mut sc = scene(&card);
        let horn = sc.card(A, Battlefield, "Test Horn");
        let gems = sc.cards(A, Battlefield, &vec!["Test Rust Gem"; n]);
        let fish = sc.card(B, Battlefield, "Test Copper Fish");
        let mut s = Script::new(sc.build());
        s.activate("Test Horn");
        assert_eq!(
            s.decision().prim,
            Primitive::PickNumber {
                min: 1,
                max: n as u32
            }
        );
        s.x(n as u32);
        assert_eq!(offered(&s, fish), n == 2);
        s.target_object(gems[0])
            .respond(Response::Pick((0..n).collect()))
            .pass_all();
        assert!(s.st.object(horn).tapped);
        assert!(gems.iter().all(|id| s.st.object(*id).tapped));
    }
}
#[test]
fn mismatched_zone_binding_and_variable_groups_stay_blocked() {
    for bad in [
        CLAIM.replace("Creature.powerLEX", "Creature.powerLEX+YouOwn"),
        CLAIM.replace("Count$xPaid", "Count$CardPower"),
        CLAIM.replace("Creature.powerLEX", "Creature.powerLEX | TargetMax$ 2"),
        CLAIM.replace("XMin1 T SubCounter<X/CHARGE>", "T"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
