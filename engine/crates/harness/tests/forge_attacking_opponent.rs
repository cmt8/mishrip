//! D-1084. Attack destination is distinct from defending player.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MAKER: &str = "Name:Test Iron Builder\nManaCost:4\nTypes:Creature Advisor\nPT:2/4\n\
S:Mode$ Continuous | Affected$ Creature.attacking Opponent | AddKeyword$ Trample | Description$ Text.\n\
A:AB$ ChangeZone | Cost$ G T | Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature,Vehicle | ChangeNum$ 1 | RememberChanged$ True | SubAbility$ Forge | SpellDescription$ Text.\n\
SVar:Forge:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ 2 | Defined$ Remembered | ConditionDefined$ Remembered | ConditionPresent$ Artifact | ConditionCompare$ GE1 | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const RAIDER: &str =
    "Name:Test Brass Scout\nManaCost:1\nTypes:Creature Scout\nPT:1/1\nOracle:Text.";
const VEHICLE: &str =
    "Name:Test Brass Car\nManaCost:2\nTypes:Artifact Vehicle\nPT:4/4\nK:Crew:1\nOracle:Crew 1";
const WALKER: &str = "Name:Test Brass Guard\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:6\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Brass Siege\nManaCost:2\nTypes:Battle Siege\nDefense:5\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Brass Reward\nManaCost:no cost\nColors:red\nTypes:Creature Fox\nPT:4/4\nOracle:Text.";

fn board(source: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[MAKER, RAIDER, VEHICLE, WALKER, SIEGE], &[]),
        1084,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Plains", 6);
    }
    sc.card(source, Battlefield, "Test Iron Builder");
    sc
}

#[test]
fn only_an_opponent_as_the_attack_destination_grants_the_keyword() {
    for (source, goal, applies) in [
        (A, "B", true),
        (C, "B", true),
        (C, "C", false),
        (C, "walker", false),
        (C, "battle", false),
    ] {
        let mut sc = board(source);
        let scout = sc.card(A, Battlefield, "Test Brass Scout");
        let guard = sc.card(B, Battlefield, "Test Brass Guard");
        sc.counters(guard, CounterKind::LOYALTY, 6);
        let siege = sc.card(C, Battlefield, "Test Brass Siege");
        sc.counters(siege, CounterKind::DEFENSE, 5);
        let mut s = Script::new(sc.build());
        s.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
        let maker = s.find(source, Battlefield, "Test Iron Builder").unwrap();
        let text = rules_text(s.st.card_def(maker)).join(" ");
        assert!(text.contains("attacking one of your opponents"), "{text}");
        assert!(!chars(&s.st, scout).has(Keyword::Trample));
        s.pass_all();
        if source == A {
            s.respond(Response::Pick(vec![])); // The builder stays home.
        }
        s.pick("scout attacks", |_, o| match o {
            OptionDesc::Attack { attacker, defender } => {
                *attacker == scout && matches!((goal, *defender), ("B", B) | ("C", C))
            }
            OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker,
                ..
            } => *attacker == scout && goal == "walker" && *planeswalker == guard,
            OptionDesc::AttackBattle {
                attacker, battle, ..
            } => *attacker == scout && goal == "battle" && *battle == siege,
            _ => false,
        });
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        assert_eq!(chars(&s.st, scout).has(Keyword::Trample), applies, "{goal}");
        assert!(!chars(&s.st, maker).has(Keyword::Trample));
        for _ in 0..12 {
            if s.st.turn.step == Step::PostcombatMain {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass_all(),
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                other => panic!("unexpected {other:?}"),
            };
        }
        assert_eq!(s.st.turn.step, Step::PostcombatMain);
        assert!(!chars(&s.st, scout).has(Keyword::Trample));
    }
}
#[test]
fn a_follow_up_counts_an_artifact_vehicle_but_skips_a_nonartifact_creature() {
    for (name, n) in [("Test Brass Scout", 0), ("Test Brass Car", 2)] {
        let mut sc = board(A);
        sc.card(A, Battlefield, "Forest");
        sc.cards(A, Hand, &[name, "Plains"]);
        let mut s = Script::new(sc.build());
        s.activate("Test Iron Builder").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 1);
        s.respond(Response::Pick(vec![0]));
        let id = s.find(A, Battlefield, name).unwrap();
        assert_eq!(
            s.st.object(id)
                .counters
                .get(&CounterKind::PlusOne)
                .copied()
                .unwrap_or(0),
            n
        );
    }
}

#[test]
fn reject_unknown_destinations_and_nonbattlefield_filters() {
    for bad in [
        "Creature.attacking Ally",
        "Creature.attacking Opponent+YouCtrl",
        "Creature.attacking Opponent | AffectedZone$ Graveyard",
        "Creature.attacking Opponent,Creature.attackingYou",
    ] {
        let card = MAKER.replace("Creature.attacking Opponent", bad);
        assert!(!forge_test_blockers(&card).is_empty(), "{bad}");
    }
}
