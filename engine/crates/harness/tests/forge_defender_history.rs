//! D-1072. A permission to ignore defender can name only some players.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WALL: &str = "Name:Test Cliff Wall\nManaCost:2\nTypes:Artifact Creature Wall\nPT:2/5\nK:Defender\nK:Vigilance\n\
S:Mode$ CanAttackDefender | ValidCard$ Card.Self | ValidAttacked$ Player.attackedYouTheirLastTurn | Description$ Text.\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Enhance | TriggerDescription$ Text.\n\
SVar:Enhance:DB$ Pump | Defined$ Self | NumAtt$ +3 | NumDef$ +3 | KW$ Indestructible\nOracle:Text.";
const RAIDER: &str =
    "Name:Test Cliff Raider\nManaCost:1\nTypes:Creature Scout\nPT:1/1\nOracle:Text.";
const WALKER: &str = "Name:Test Cliff Guard\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:6\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PASS: &str = "Name:Test Hidden Path\nManaCost:2\nTypes:Enchantment\nS:Mode$ CanAttackDefender | ValidCard$ Creature.YouCtrl+withDefender\nOracle:Text.";
const LOCK: &str = "Name:Test Cliff Lock\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantAttack | ValidCard$ Creature | Target$ You | Description$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Cliff Time\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Cliff Siege\nManaCost:2\nTypes:Battle Siege\nDefense:5\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Cliff Reward\nManaCost:no cost\nColors:red\nTypes:Creature Fox\nPT:4/4\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WALL, RAIDER, WALKER, PASS, LOCK, EXTRA, SIEGE], &[]),
        1072,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Plains", 10);
        let pw = sc.card(p, Battlefield, "Test Cliff Guard");
        sc.counters(pw, CounterKind::LOYALTY, 6);
    }
    sc.card(A, Battlefield, "Test Cliff Raider");
    sc.card(C, Battlefield, "Test Cliff Wall");
    sc
}
fn to_combat(s: &mut Script, player: PlayerId) {
    for _ in 0..180 {
        if s.kind() == ChoiceKind::Priority
            && s.st.turn.active == player
            && s.st.turn.step == Step::BeginningOfCombat
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("no combat");
}
fn attack(attacker: ObjectId, defender: PlayerId) -> OptionDesc {
    OptionDesc::Attack { attacker, defender }
}
#[test]
fn only_the_previous_direct_attacker_is_a_legal_destination_after_an_intervening_turn() {
    let mut s = Script::new(board().build());
    let wall = s.find(C, Battlefield, "Test Cliff Wall").unwrap();
    let text = rules_text(s.st.card_def(wall)).join(" ");
    assert!(
        text.contains("players who attacked you during their last turn"),
        "{text}"
    );
    s.pass_all().pick("attack C", |_, o| {
        matches!(o, OptionDesc::Attack { defender: C, .. })
    });
    to_combat(&mut s, C);
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    g.pass_all();
    assert_eq!(g.options(), [attack(wall, A)]);
    g.respond(Response::Pick(vec![0])).pass_all();
    let c = chars(&g.st, wall);
    assert!(c.has(Keyword::Defender) && c.has(Keyword::Indestructible));
    assert_eq!(c.power, Some(5));
    assert!(!g.st.object(wall).tapped);
}
#[test]
fn attacking_a_walker_skipping_the_next_combat_or_an_independent_ban_prevents_retaliation() {
    for case in ["walker", "extra", "lock"] {
        let mut sc = board();
        if case == "lock" {
            sc.card(A, Battlefield, "Test Cliff Lock");
        }
        if case == "extra" {
            sc.card(A, Hand, "Test Cliff Time");
        }
        let mut s = Script::new(sc.build());
        let pw = s.find(C, Battlefield, "Test Cliff Guard").unwrap();
        if case == "extra" {
            s.cast("Test Cliff Time").pass_all();
        }
        s.pass_all().pick("initial attack", |_, o| {
            if case == "walker" {
                matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==pw)
            } else {
                matches!(o, OptionDesc::Attack { defender: C, .. })
            }
        });
        to_combat(&mut s, C);
        assert_eq!(
            s.st.player(A).players_attacked_last_turn.contains(&C),
            case == "lock"
        );
        s.pass_all();
        assert_ne!(s.kind(), ChoiceKind::DeclareAttackers);
    }
}
#[test]
fn a_battle_is_separate_from_its_protector_on_both_turns() {
    for protector in [A, C] {
        let mut sc = board();
        let siege = sc.card(B, Battlefield, "Test Cliff Siege");
        sc.counters(siege, CounterKind::DEFENSE, 5);
        let mut s = Script::new(sc.build());
        s.pick("protector", |_, o| {
            *o == OptionDesc::Player { player: protector }
        });
        let wall = s.find(C, Battlefield, "Test Cliff Wall").unwrap();
        s.pass_all().pick("attack", |_, o| {
            if protector == C {
                matches!(o,OptionDesc::AttackBattle{battle,..} if *battle==siege)
            } else {
                matches!(o, OptionDesc::Attack { defender: C, .. })
            }
        });
        to_combat(&mut s, C);
        s.pass_all();
        if protector == C {
            assert_ne!(s.kind(), ChoiceKind::DeclareAttackers);
        } else {
            assert_eq!(s.options(), [attack(wall, A)]);
        }
    }
}
#[test]
fn a_second_permission_allows_an_unrelated_player_or_walker() {
    let mut sc = board();
    sc.card(C, Battlefield, "Test Hidden Path");
    let mut s = Script::new(sc.build());
    to_combat(&mut s, C);
    s.pass_all();
    assert!(s.has(|_, o| matches!(o, OptionDesc::Attack { defender: B, .. })));
    assert!(s.has(|_, o| matches!(o, OptionDesc::AttackPlaneswalker { .. })));
}
#[test]
fn reject_other_destinations_or_scopes() {
    for bad in [
        WALL.replace("attackedYouTheirLastTurn", "attackedYouThisTurn"),
        WALL.replace(
            "ValidCard$ Card.Self | ValidAttacked",
            "ValidCard$ Creature | ValidAttacked",
        ),
        WALL.replace("Player.attacked", "Planeswalker.attacked"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
