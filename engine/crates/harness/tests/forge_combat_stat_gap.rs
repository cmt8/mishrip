//! D-1692. See docs/rules-notes/d1692-combat-stat-gap.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Balance Bell";
const BELL: &str = "Name:Test Balance Bell\nManaCost:1\nTypes:Artifact\n\
S:Mode$ ReduceCost | ValidCard$ Creature.powerLTtoughness | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\n\
T:Mode$ Attacks | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Rise | TriggerDescription$ Text.\n\
SVar:Rise:DB$ Pump | Defined$ TriggeredAttackerLKICopy | NumAtt$ +Gap | NumDef$ +Gap\n\
T:Mode$ Blocks | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Stand | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Stand:DB$ Pump | Defined$ TriggeredBlockerLKICopy | NumAtt$ +Other | NumDef$ +Other\n\
SVar:Gap:SVar$Difference/Abs\nSVar:Difference:TriggeredAttacker$CardPower/Minus.Defense\nSVar:Defense:TriggeredAttacker$CardToughness\n\
SVar:Other:SVar$Compare/Abs\nSVar:Compare:TriggeredBlocker$CardPower/Minus.Endurance\nSVar:Endurance:TriggeredBlocker$CardToughness\nOracle:Text.";
const FOX: &str = "Name:Test Balance Fox\nManaCost:1 G\nTypes:Creature Fox\nPT:1/3\nOracle:";
const BEAR: &str = "Name:Test Balance Bear\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nOracle:";
const LYNX: &str = "Name:Test Balance Lynx\nManaCost:1 G\nTypes:Creature Cat\nPT:5/1\nOracle:";
const AID: &str = "Name:Test Balance Pad\nManaCost:1\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddToughness$ 1 | Description$ Text.\nOracle:Text.";
const WEAK: &str = "Name:Test Tilting Ground\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | ValidTgts$ Creature | NumAtt$ -4 | NumDef$ 0 | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Tilting Air\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[BELL, FOX, BEAR, LYNX, AID, WEAK, LIFT], &[]),
        1692,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
fn stats(s: &Script, id: ObjectId) -> (i32, i32) {
    let c = chars(&s.st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}
#[test]
fn compare_the_spell_on_the_stack_and_preserve_colored_costs() {
    for (owner, land, can_pay) in [
        (A, "Forest", true),
        (A, "Plains", false),
        (B, "Forest", false),
    ] {
        let mut sc = scene(Step::PrecombatMain);
        let bell = sc.card(owner, Battlefield, NAME);
        sc.card(A, Battlefield, land);
        sc.card(A, Battlefield, "Test Balance Pad");
        sc.cards(
            A,
            Hand,
            &["Test Balance Fox", "Test Balance Bear", "Test Balance Lynx"],
        );
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(bell)).join(" ");
        assert!(
            words.contains("toughness greater than")
                && words.contains("until end of turn, where X is the difference between")
                && words.contains("attacks or blocks"),
            "{words}"
        );
        assert!(!s.can_cast("Test Balance Bear"));
        assert!(!s.can_cast("Test Balance Lynx"));
        assert_eq!(s.can_cast("Test Balance Fox"), can_pay);
        if can_pay {
            s.cast("Test Balance Fox").pay().pass_all();
            let fox = s.find(A, Battlefield, "Test Balance Fox").unwrap();
            assert_eq!(stats(&s, fox), (1, 4));
        }
    }
}
fn declare(s: &mut Script, id: ObjectId) {
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
}
#[test]
fn either_sign_and_a_tie_are_resolved_on_the_attacking_creature() {
    for (name, expected) in [
        ("Test Balance Fox", (3, 5)),
        ("Test Balance Bear", (2, 2)),
        ("Test Balance Lynx", (9, 5)),
    ] {
        let mut sc = scene(Step::BeginningOfCombat);
        sc.card(A, Battlefield, NAME);
        let id = sc.card(A, Battlefield, name);
        let other = sc.card(A, Battlefield, "Test Balance Fox");
        let mut s = Script::new(sc.build());
        declare(&mut s, id);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(stats(&s, id), expected);
        assert_eq!(stats(&s, other), (1, 3));
    }
}
#[test]
fn blocking_uses_signed_current_stats_after_a_response() {
    let mut sc = scene(Step::BeginningOfCombat);
    sc.card(B, Battlefield, NAME);
    let attacker = sc.card(A, Battlefield, "Test Balance Bear");
    let blocker = sc.card(B, Battlefield, "Test Balance Fox");
    sc.card(A, Hand, "Test Tilting Ground");
    let mut s = Script::new(sc.build());
    declare(&mut s, attacker);
    assert!(s.st.stack.is_empty());
    s.pass_all().pick("block", |_, o| {
        *o == OptionDesc::Block { attacker, blocker }
    });
    if s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Tilting Ground")
        .target_object(blocker)
        .pay()
        .pass_all();
    assert_eq!(stats(&s, blocker), (-3, 3));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        assert_eq!(stats(game, blocker), (3, 9));
        assert_eq!(stats(game, attacker), (2, 2));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_bonus_does_not_follow_a_departing_attacker() {
    let mut sc = scene(Step::BeginningOfCombat);
    sc.card(A, Battlefield, NAME);
    let attacker = sc.card(A, Battlefield, "Test Balance Fox");
    sc.card(A, Hand, "Test Tilting Air");
    let mut s = Script::new(sc.build());
    declare(&mut s, attacker);
    s.cast("Test Tilting Air")
        .target_object(attacker)
        .pay()
        .pass_all()
        .pass_all();
    let back = s.find(A, Hand, "Test Balance Fox").unwrap();
    assert_eq!(stats(&s, back), (1, 3));
}
#[test]
fn unsupported_comparisons_and_mismatched_statistics_fail_closed() {
    let blockers = forge_test_blockers(BELL);
    assert!(blockers.is_empty(), "{blockers:?}");
    for bad in [
        BELL.replace("Creature.powerLTtoughness", "Creature.powerLEtoughness"),
        BELL.replace("Creature.powerLTtoughness", "Card.powerLTtoughness"),
        BELL.replace(
            "TriggeredAttacker$CardToughness",
            "TriggeredBlocker$CardToughness",
        ),
        BELL.replace("TriggeredBlocker$CardPower", "TriggeredAttacker$CardPower"),
        BELL.replace("Minus.Endurance", "Plus.Endurance"),
        BELL.replace("/Abs", ""),
        BELL.replace("TriggeredAttackerLKICopy", "TriggeredBlockerLKICopy"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
