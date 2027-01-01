//! D-2341. See docs/rules-notes/d2341-target-controller-damage.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, events::DamageTarget,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Bitter Lens";
const LENS: &str = "Name:Test Bitter Lens\nManaCost:2\nTypes:Artifact\n\
 A:AB$ Animate | Cost$ T | Triggers$ Hurt | ValidTgts$ Creature | SubAbility$ Ping | SorcerySpeed$ True | SpellDescription$ Text.\n\
 SVar:Hurt:Mode$ DamageDoneOnce | ValidTarget$ Card.Self | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.\n\
 SVar:Read:DB$ Draw | Defined$ You | NumCards$ N | SubAbility$ Lose\n\
 SVar:Lose:DB$ LoseLife | Defined$ You | LifeAmount$ N\n\
 SVar:Ping:DB$ DealDamage | Defined$ Targeted | NumDmg$ 1 | OptionalDecider$ TargetedController\n\
 SVar:N:TriggerCount$DamageAmount\nOracle:That creature's controller may have the lens deal it 1 damage.";
const BAT: &str = "Name:Test Ink Bat\nManaCost:1\nTypes:Creature Bat\nPT:1/1\nOracle:";
const FISH: &str = "Name:Test Ink Fish\nManaCost:1\nTypes:Creature Fish\nPT:0/2\nOracle:";
const TAKE: &str = "Name:Test Borrow Fin\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BOLT: &str = "Name:Test Ink Strike\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LENS, BAT, FISH, TAKE, BOLT], &[]),
        2341,
    );
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let source = sc.card(A, Battlefield, NAME);
    (sc, source)
}
#[test]
fn the_creatures_controller_accepts_lethal_damage_from_the_artifact() {
    let (mut sc, source) = setup();
    let target = sc.card(B, Battlefield, "Test Ink Bat");
    let mut g = Script::new(sc.build());
    let text = rules_text(g.st.card_def(source)).join(" ");
    assert!(
        text.contains("controller may have") && text.contains("damage to it"),
        "{text}"
    );
    g.activate(NAME).target_object(target).pay().pass_all();
    assert_eq!((g.who(), g.kind()), (B, ChoiceKind::MayAbility));
    assert!(player_view(&g.st, A).decision.is_none());
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    for game in [&mut g, &mut saved] {
        game.pick("ping", |_, o| *o == OptionDesc::Accept);
        assert_eq!(game.count(|e|matches!(e,Event::DamageDealt{source:s,target:DamageTarget::Object(t),amount:1,..} if *s==source && *t==target)),1);
        assert!(game.find(B, Graveyard, "Test Ink Bat").is_some());
        assert_eq!(game.st.stack.len(), 1);
        assert_eq!(game.st.stack[0].controller, B);
        game.pass_all();
        assert_eq!(game.st.zones.hands[B.index()].len(), 1);
        assert_eq!(game.st.player(B).life, 39);
        assert_eq!(game.st.player(A).life, 40);
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
}
#[test]
fn declining_keeps_the_grant_for_one_simultaneous_damage_event() {
    let (mut sc, _) = setup();
    let attacker = sc.card(A, Battlefield, "Test Ink Fish");
    let blockers = sc.cards(B, Battlefield, &["Test Ink Bat"; 2]);
    let mut g = Script::new(sc.build());
    g.activate(NAME).target_object(attacker).pay().pass_all();
    assert_eq!((g.who(), g.kind()), (A, ChoiceKind::MayAbility));
    g.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(g.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
    g.pass_all().pass_all();
    g.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    })
    .pass_all();
    for blocker in blockers {
        g.pick("block", |_, o| {
            *o == OptionDesc::Block { blocker, attacker }
        });
    }
    g.pass_all();
    assert!(g.find(A, Graveyard, "Test Ink Fish").is_some());
    assert_eq!(g.st.stack.len(), 1);
    assert_eq!(g.st.stack[0].facts.amount, 2);
    g.pass_all();
    assert_eq!(g.st.zones.hands[A.index()].len(), 2);
    assert_eq!(g.st.player(A).life, 38);
}
#[test]
fn a_change_of_control_before_resolution_changes_the_decider() {
    let (mut sc, _) = setup();
    let target = sc.card(A, Battlefield, "Test Ink Fish");
    sc.card(B, Hand, "Test Borrow Fin");
    let mut g = Script::new(sc.build());
    g.activate(NAME)
        .target_object(target)
        .pay()
        .pass()
        .cast("Test Borrow Fin")
        .target_object(target)
        .pass_all()
        .pass_all();
    assert_eq!((g.who(), g.kind()), (B, ChoiceKind::MayAbility));
    g.pick("accept", |_, o| *o == OptionDesc::Accept).pass_all();
    assert_eq!(g.st.player(B).life, 39);
}
#[test]
fn a_missing_sole_target_skips_the_grant_and_the_choice() {
    let (mut sc, _) = setup();
    let target = sc.card(B, Battlefield, "Test Ink Bat");
    sc.card(A, Hand, "Test Ink Strike");
    let mut g = Script::new(sc.build());
    g.activate(NAME)
        .target_object(target)
        .pay()
        .cast("Test Ink Strike")
        .target_object(target)
        .pass_all()
        .pass_all();
    assert!(g.st.stack.is_empty());
    assert_eq!(g.kind(), ChoiceKind::Priority);
    assert_eq!(g.st.player(B).life, 40);
}
#[test]
fn block_incompatible_damage_sources_recipients_and_deciders() {
    for bad in [
        LENS.replace("TargetedController", "TargetedOwner"),
        LENS.replace("Defined$ Targeted", "Defined$ You"),
        LENS.replace("NumDmg$ 1", "NumDmg$ 1 | DamageSource$ Targeted"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
