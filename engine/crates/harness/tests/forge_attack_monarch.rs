//! D-1408. Attack declaration and hand size are evaluated at different times.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Royal Toll\nManaCost:2 R\nTypes:Enchantment\n\
T:Mode$ AttackersDeclared | AttackedTarget$ You | AttackingPlayer$ Player.Opponent | TriggerZones$ Battlefield | CheckDefinedPlayer$ You.isMonarch | NoResolvingCheck$ True | Execute$ Bill | TriggerDescription$ Text.\n\
SVar:Bill:DB$ DealDamage | Defined$ TriggeredAttackingPlayer | NumDmg$ Price\n\
SVar:Price:Count$ValidHand Card.OwnedBy TriggeredAttackingPlayer\nOracle:Text.";
const CROWN: &str = "Name:Test Coronation\nManaCost:0\nTypes:Instant\nA:SP$ BecomeMonarch | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const OWL: &str = "Name:Test Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const WALKER: &str = "Name:Test Friend\nManaCost:4\nTypes:Legendary Planeswalker Toy\nLoyalty:4\nA:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn setup(watch: &str, monarch: PlayerId, n: usize) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, CROWN, OWL, WALKER], &[]),
        1408,
    );
    for p in [A, B, C] {
        sc.library(p, "Island", 10);
    }
    sc.turn(B, Step::BeginningOfCombat);
    sc.st.monarch = Some(monarch);
    let id = sc.card(A, Battlefield, "Test Royal Toll");
    let walker = sc.card(A, Battlefield, "Test Friend");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    sc.cards(B, Battlefield, &vec!["Test Owl"; n]);
    sc.cards(B, Hand, &["Test Coronation", "Forest", "Plains"]);
    sc.card(C, Hand, "Swamp");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    if watch == WATCH {
        assert!(
            text.contains("an opponent attacks you while you're the monarch")
                && text.contains("hand"),
            "{text}"
        );
    }
    s.pass_all();
    (s, walker)
}
fn attack(s: &mut Script, defender: PlayerId) {
    s.pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{defender:p,..} if *p==defender),
    );
}
#[test]
fn one_trigger_survives_a_change_of_monarch_and_uses_the_current_hand() {
    let (mut s, _) = setup(WATCH, A, 2);
    attack(&mut s, A);
    attack(&mut s, A);
    assert_eq!(s.st.stack.len(), 1);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.cast("Test Coronation").target_player(C).pass_all();
        assert_eq!(g.st.monarch, Some(C));
        assert_eq!(g.st.zones.hands[1].len(), 2);
        g.pass_all();
        assert_eq!(g.st.player(B).life, 38);
        assert_eq!(g.st.player(A).life, 40);
        assert_eq!(g.st.player(C).life, 40);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn the_monarch_must_be_attacked_directly() {
    let (mut s, _) = setup(WATCH, C, 1);
    attack(&mut s, A);
    assert!(s.st.stack.is_empty());
    let (mut s, _) = setup(WATCH, A, 1);
    attack(&mut s, C);
    assert!(s.st.stack.is_empty());
    let (mut s, walker) = setup(WATCH, A, 1);
    s.pick(
        "walker",
        |_, o| matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==walker),
    );
    assert!(s.st.stack.is_empty());
}
#[test]
fn intervening_if_checks_the_designation_again() {
    let (mut s, _) = setup(&WATCH.replace("NoResolvingCheck$ True | ", ""), A, 1);
    attack(&mut s, A);
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Coronation")
        .target_player(C)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 40);
}
#[test]
fn unsupported_event_filters_do_not_escape_the_resolving_check() {
    for bad in [
        WATCH.replace("You.isMonarch", "Opponent.isMonarch"),
        WATCH.replace(
            "AttackedTarget$ You",
            "AttackedTarget$ You,Planeswalker.YouCtrl",
        ),
        WATCH.replace(
            "OwnedBy TriggeredAttackingPlayer",
            "OwnedBy TriggeredDefendingPlayer",
        ),
        WATCH.replace("NoResolvingCheck$ True", "NoResolvingCheck$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
