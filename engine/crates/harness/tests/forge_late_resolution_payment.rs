//! D-1395. See docs/rules-notes/d1395-late-resolution-payment.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FORGE: &str = "Name:Test Mint\nManaCost:2\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+Other | TriggerZones$ Battlefield | Execute$ Early | TriggerDescription$ Text.\n\
SVar:Early:DB$ Token | TokenScript$ test_coin | SubAbility$ Pick | ConditionCheckSVar$ Times | ConditionSVarCompare$ LE2\n\
SVar:Pick:DB$ ChooseNumber | ChooseAnyNumber$ True | ConditionCheckSVar$ Times | ConditionSVarCompare$ GT2 | SubAbility$ Pay\n\
SVar:Pay:DB$ ImmediateTrigger | UnlessCost$ X | UnlessPayer$ You | UnlessSwitched$ True | ConditionCheckSVar$ Times | ConditionSVarCompare$ GT2 | Execute$ Burn | RememberSVarAmount$ X | TriggerDescription$ Text.\n\
SVar:Burn:DB$ DealDamage | ValidTgts$ Any | NumDmg$ Paid\n\
SVar:Times:Count$ResolvedThisTurn\nSVar:X:Count$ChosenNumber\nSVar:Paid:Count$TriggerRememberAmount\nOracle:Text.";
const BODY: &str = "Name:Test Courier\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nOracle:Text.";
const KILL: &str = "Name:Test Smash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Destroy target artifact.";
const STOP: &str = "Name:Test Quiet\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Counter target triggered ability.";
const COPY: &str = "Name:Test Lens\nManaCost:0\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target triggered ability.";
const GROUP: &str = "Name:Test Parade\nManaCost:0\nTypes:Sorcery\nA:SP$ Token | TokenAmount$ 4 | TokenScript$ test_cat | SpellDescription$ Text.\nOracle:Text.";

fn scene(mint: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[mint, BODY, KILL, STOP, COPY, GROUP],
            &[
                (
                    "test_coin",
                    "Name:Test Coin\nManaCost:no cost\nTypes:Artifact\nColors:colorless\nOracle:",
                ),
                (
                    "test_cat",
                    "Name:Test Cat\nManaCost:no cost\nTypes:Creature Cat\nColors:white\nPT:1/1\nOracle:",
                ),
            ],
        ),
        1395,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Mint");
    sc
}
fn coins(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.name(id) == "Test Coin")
        .count()
}
fn courier(s: &mut Script) {
    s.cast("Test Courier").pay().pass_all();
    assert!(s.st.stack.last().unwrap().targets.iter().all(Vec::is_empty));
}

#[test]
fn countered_triggers_do_not_count_but_copies_resolve_for_the_same_source() {
    let mut sc = scene(FORGE);
    sc.cards(
        A,
        Hand,
        &[
            "Test Courier",
            "Test Courier",
            "Test Courier",
            "Test Quiet",
            "Test Smash",
        ],
    );
    sc.cards(A, Battlefield, &["Test Lens", "Island", "Forest"]);
    let mut s = Script::new(sc.build());
    courier(&mut s);
    let first = s.st.stack[0].id;
    s.cast("Test Quiet").target_object(first).pay().pass_all();
    assert!(s.st.stack.is_empty());
    courier(&mut s);
    let second = s.st.stack[0].id;
    s.activate("Test Lens")
        .target_object(second)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(coins(&s), 2);
    courier(&mut s);
    s.cast("Test Smash")
        .target("Test Mint")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("pay", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
    s.respond(Response::Number(2)).pay().target_player(B);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(B).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(coins(&s), 2);
}

#[test]
fn simultaneous_arrivals_count_as_their_triggers_resolve_and_zero_is_a_payment() {
    let mut sc = scene(FORGE);
    sc.card(A, Hand, "Test Parade");
    let mut s = Script::new(sc.build());
    s.cast("Test Parade").pay().pass_all();
    if s.decision().prim == Primitive::Order {
        s.respond(Response::Order((0..4).collect()));
    }
    assert_eq!(s.st.stack.len(), 4);
    assert_eq!(coins(&s), 0);
    s.pass_all().pass_all();
    assert_eq!(coins(&s), 2);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pick("pay", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 0 });
    s.respond(Response::Number(0)).target_player(B);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(coins(&s), 2);
}

#[test]
fn a_different_cutoff_is_measured_by_the_same_rule() {
    let mut sc = scene(&FORGE.replace("LE2", "LE1").replace("GT2", "GT1"));
    sc.cards(A, Hand, &["Test Courier"; 2]);
    let mut s = Script::new(sc.build());
    courier(&mut s);
    s.pass_all();
    assert_eq!(coins(&s), 1);
    courier(&mut s);
    s.pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(coins(&s), 1);
}

#[test]
fn the_three_guards_payer_and_remembered_quantity_must_match() {
    for bad in [
        FORGE.replacen("GT2", "GT1", 1),
        FORGE.replace("LE2", "LE3"),
        FORGE.replace("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        FORGE.replace("UnlessSwitched$ True", "UnlessSwitched$ False"),
        FORGE.replace("UnlessCost$ X", "UnlessCost$ 2"),
        FORGE.replace("Count$ChosenNumber", "Count$xPaid"),
        FORGE.replace("Count$TriggerRememberAmount", "Count$YourLifeTotal"),
    ] {
        assert!(
            forge_test_blockers(&bad)
                .iter()
                .any(|b| b.starts_with("ChooseNumber:")),
            "{bad}"
        );
    }
}
