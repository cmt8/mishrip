//! D-2723. See docs/rules-notes/d2723-reflexive-evidence.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BIRD:&str="Name:Test Glass Detective
ManaCost:3 W
Types:Creature Bird
PT:1/4
K:Flying
K:Lifelink
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Test | TriggerDescription$ Text.
SVar:Test:AB$ ImmediateTrigger | Cost$ CollectEvidence<X> | RememberSVarAmount$ X | Execute$ Hit | TriggerDescription$ Text.
SVar:Hit:DB$ DamageAll | NumDmg$ Count$TriggerRememberAmount | ValidCards$ Creature.ControlledBy Spawner>TriggeredTarget,Planeswalker.ControlledBy Spawner>TriggeredTarget
SVar:X:Count$xPaid
Oracle:Text.";
const WALL: &str = "Name:Test Glass Wall\nManaCost:1 W\nTypes:Creature Wall\nPT:0/8\nOracle:";
const WALKER: &str = "Name:Test Glass Sentinel\nManaCost:5\nTypes:Legendary Planeswalker Ajani\nLoyalty:7\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Shatter Wings\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Abscond\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn attack(grave: &[&str]) -> (Script, ObjectId, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BIRD, WALL, WALKER, KILL, STEAL], &[]),
        2723,
    );
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Glass Detective");
    let cards = sc.cards(A, Graveyard, grave);
    sc.cards(A, Hand, &["Test Shatter Wings", "Test Abscond"]);
    for p in [A, B, C] {
        sc.library(p, "Plains", 12);
        sc.card(p, Battlefield, "Test Glass Wall");
        let walker = sc.card(p, Battlefield, "Test Glass Sentinel");
        sc.counters(walker, CounterKind::LOYALTY, 7);
    }
    sc.card(B, Graveyard, "Test Glass Sentinel");
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: C,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all().pass_all();
    assert_eq!(s.st.player(C).life, 39);
    assert_eq!(s.st.player(A).life, 41);
    assert_eq!(s.st.stack.len(), 1);
    (s, attacker, cards)
}

fn collect(s: &mut Script, x: u32, max: u32) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("collect", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
    s.respond(Response::Number(x));
}

fn choose(s: &mut Script, remaining: u32, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::CollectEvidence { remaining });
    s.pick("card", |_, o| *o == OptionDesc::Card { card: id });
}
fn check(s: &Script, player: PlayerId, damage: u32) {
    let wall = s.find(player, Battlefield, "Test Glass Wall").unwrap();
    let walker = s.find(player, Battlefield, "Test Glass Sentinel").unwrap();
    assert_eq!(s.st.object(wall).damage_marked, damage);
    assert_eq!(
        s.st.object(walker).counters_of(CounterKind::LOYALTY),
        7 - damage
    );
}

#[test]
fn excess_evidence_keeps_x_and_the_damaged_player_even_after_source_departure() {
    let (mut s, id, cards) = attack(&["Test Glass Wall", "Test Glass Sentinel", "Plains"]);
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("collect evidence X. When you do"), "{text}");
    collect(&mut s, 3, 7);
    choose(&mut s, 3, cards[0]);
    assert_eq!(s.st.object(cards[0]).zone, Graveyard);
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resumed] {
        choose(g, 1, cards[1]);
        assert_eq!(g.kind(), ChoiceKind::CollectEvidence { remaining: 0 });
        assert_eq!(g.decision().prim, Primitive::PickN { min: 0, max: 1 });
        g.respond(Response::Pick(vec![]));
        assert!(g.find(A, Exile, "Test Glass Wall").is_some());
        assert!(g.find(A, Exile, "Test Glass Sentinel").is_some());
        assert_eq!(g.st.object(cards[2]).zone, Graveyard);
        assert_eq!(g.st.stack.len(), 1);
        check(g, C, 0);
        g.cast("Test Shatter Wings")
            .target_object(id)
            .pay()
            .pass_all()
            .pass_all();
        check(g, A, 0);
        check(g, B, 0);
        check(g, C, 3);
        assert_eq!(g.st.player(A).life, 47);
        assert_eq!(g.st.player(C).life, 39);
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}

#[test]
fn zero_and_decline_are_distinct_even_with_no_graveyard() {
    let (mut s, _, _) = attack(&[]);
    let mut decline = Script::new(s.st.clone());
    decline
        .pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(decline.st.stack.is_empty());
    collect(&mut s, 0, 0);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    check(&s, C, 0);
    assert_eq!(s.st.player(A).life, 41);
}

#[test]
fn real_graveyard_at_payment_and_real_controller_after_the_response() {
    let (mut s, id, _) = attack(&[]);
    s.cast("Test Shatter Wings")
        .target_object(id)
        .pay()
        .pass_all();
    let dead = s.find(A, Graveyard, "Test Glass Detective").unwrap();
    collect(&mut s, 4, 4);
    choose(&mut s, 4, dead);
    let wall = s.find(C, Battlefield, "Test Glass Wall").unwrap();
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Exile, "Test Shatter Wings").is_some());
    s.cast("Test Abscond")
        .target_object(wall)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(wall).damage_marked, 0);
    let walker = s.find(C, Battlefield, "Test Glass Sentinel").unwrap();
    assert_eq!(s.st.object(walker).counters_of(CounterKind::LOYALTY), 3);
    assert_eq!(s.st.player(A).life, 45);
}

#[test]
fn reject_partial_recipient_matches_noncombat_and_unlinked_x() {
    for bad in [
        BIRD.replace("CombatDamage$ True", "CombatDamage$ False"),
        BIRD.replace("Count$xPaid", "Count$CardPower"),
        BIRD.replace("RememberSVarAmount$ X", "RememberSVarAmount$ Y"),
        BIRD.replace("Count$TriggerRememberAmount", "X"),
        BIRD.replace(
            "Creature.ControlledBy Spawner>TriggeredTarget",
            "Creature.YouCtrl",
        ),
        BIRD.replace("DB$ DamageAll", "DB$ DamageAll | ValidPlayers$ You"),
        BIRD.replace("Cost$ CollectEvidence<X>", "Cost$ CollectEvidence<2>"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
