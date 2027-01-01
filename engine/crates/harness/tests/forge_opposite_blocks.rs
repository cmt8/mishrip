//! D-1737. See docs/rules-notes/d1737-opposite-blocks.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const COAT: &str = "Name:Test Briar Coat\nManaCost:1\nTypes:Artifact Equipment\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | AddKeyword$ Vigilance | AddTrigger$ Hunt & Defend | Description$ Text.\n\
SVar:Hunt:Mode$ AttackerBlockedByCreature | ValidCard$ Card.Self | ValidBlocker$ Creature.withDeathtouch | Execute$ Clear | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Defend:Mode$ AttackerBlockedByCreature | ValidCard$ Creature.withDeathtouch | ValidBlocker$ Card.Self | Execute$ Slash | TriggerZones$ Battlefield | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Clear:DB$ Destroy | Defined$ TriggeredBlockerLKICopy\nSVar:Slash:DB$ Destroy | Defined$ TriggeredAttackerLKICopy\nK:Equip:1\n\
Oracle:Vigilance. Whenever a beast blocks or becomes blocked by this creature, destroy it.";
const WEARER: &str = "Name:Test Rose Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/3\nOracle:";
const SNAKE: &str = "Name:Test Lost Snake\nManaCost:1\nTypes:Creature Snake\nPT:1/1\nK:Deathtouch\nK:Hexproof\nOracle:Text.";
const NEST: &str = "Name:Test Snake Nest\nManaCost:2\nTypes:Creature Snake\nPT:1/3\n\
T:Mode$ AttackerBlocked | ValidCard$ Creature | ValidBlocker$ Card.Self | Execute$ Hatch | TriggerDescription$ Text.\n\
SVar:Hatch:DB$ Token | TokenScript$ b_1_1_test_hatchling | TokenOwner$ You | TokenBlocking$ TriggeredAttacker\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "b_1_1_test_hatchling",
    "Name:Test Hatchling\nManaCost:no cost\nColors:black\nTypes:Creature Snake\nPT:1/1\nK:Deathtouch\nOracle:Text.",
);
const CUT: &str = "Name:Test Snip\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene(who: PlayerId) -> (Scenario, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[COAT, WEARER, SNAKE, NEST, CUT], &[TOKEN]),
        1737,
    );
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let fox = sc.card(who, Battlefield, "Test Rose Fox");
    let coat = sc.card(who, Battlefield, "Test Briar Coat");
    sc.attach(coat, fox);
    (sc, fox, coat)
}
fn fight(sc: Scenario, attacker: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.pick(
            "block",
            |_, o| matches!(o,OptionDesc::Block{attacker:a,..} if *a==attacker),
        );
    }
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    s
}
#[test]
fn one_trigger_for_each_qualifying_blocker_is_independent_of_the_grant() {
    let (mut sc, fox, coat) = scene(A);
    sc.cards(
        B,
        Battlefield,
        &["Test Lost Snake", "Test Rose Fox", "Test Lost Snake"],
    );
    sc.card(A, Hand, "Test Snip");
    let mut s = fight(sc, fox);
    let text = rules_text(s.st.card_def(coat)).join(" ");
    assert_eq!(
        text.matches("blocks or becomes blocked by this creature")
            .count(),
        1,
        "{text}"
    );
    assert_eq!(s.st.stack.len(), 2);
    assert!(
        s.st.stack
            .iter()
            .all(|t| t.targets.iter().all(Vec::is_empty))
    );
    s.cast("Test Snip").target_object(coat).pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Briar Coat").is_some());
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all().pass_all();
        assert_eq!(g.st.zones.list(Graveyard, B).len(), 2);
        assert!(g.find(B, Battlefield, "Test Rose Fox").is_some());
        assert!(g.st.still_there(fox));
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn blocking_the_attacker_uses_the_other_event_and_the_same_body() {
    let (mut sc, fox, _) = scene(B);
    let snake = sc.card(A, Battlefield, "Test Lost Snake");
    let mut s = fight(sc, snake);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.still_there(fox));
    assert!(s.find(A, Graveyard, "Test Lost Snake").is_some());
}
#[test]
fn entering_blocking_is_not_itself_a_block_event_for_the_token() {
    let (mut sc, fox, _) = scene(A);
    sc.card(B, Battlefield, "Test Snake Nest");
    let mut s = fight(sc, fox);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.combat.as_ref().unwrap().attackers[0].blockers.len(), 2);
}
#[test]
fn mismatched_combatants_bodies_and_subjects_fail_closed() {
    for bad in [
        COAT.replace(
            "ValidCard$ Creature.withDeathtouch",
            "ValidCard$ Creature.withFlying",
        ),
        COAT.replace("TriggeredAttackerLKICopy", "TriggeredBlockerLKICopy"),
        COAT.replace("Slash:DB$ Destroy", "Slash:DB$ Tap"),
        COAT.replace(
            "blocks or becomes blocked by this creature",
            "becomes blocked",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
