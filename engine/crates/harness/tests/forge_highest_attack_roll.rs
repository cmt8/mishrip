//! D-2270. Distinguish the live attack count from the source's defender.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HOUND:&str="Name:Test Copper Hound
ManaCost:3
Types:Creature Dog
PT:3/3
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Throw | TriggerDescription$ Text.
SVar:Throw:DB$ RollDice | Amount$ Crowd | Sides$ 20 | UseHighestRoll$ True | ResultSubAbilities$ 1-9:Low,10-19:Mid,20:High
SVar:Crowd:PlayerCountOpponents$HasPropertyDefending
SVar:Low:DB$ DealDamage | NumDmg$ Strength | Defined$ You
SVar:Mid:DB$ DealDamage | NumDmg$ Strength | Defined$ Player.attackedBySourceThisCombat
SVar:High:DB$ DealDamage | NumDmg$ Strength | Defined$ Player.Opponent
SVar:Strength:Count$CardPower
Oracle:Count each player being attacked and ignore all but the highest roll. Middle band deals damage to defending player.";
const FOX: &str =
    "Name:Test Copper Fox\nManaCost:2\nTypes:Creature Fox\nPT:3/2\nK:Lifelink\nOracle:Lifelink";
const WALKER: &str = "Name:Test Copper Guard\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:6\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Copper Siege\nManaCost:2\nTypes:Battle Siege\nDefense:5\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Copper Reward\nManaCost:no cost\nColors:red\nTypes:Creature Fox\nPT:4/4\nOracle:Text.";
const KILL: &str = "Name:Test Tarnish\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BUFF: &str = "Name:Test Shine\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +2 | NumDef$ +2 | SpellDescription$ Text.\nOracle:Text.";
const OUT: &str = "Name:Test Rest\nManaCost:0\nTypes:Instant\nA:SP$ RemoveFromCombat | ValidTgts$ Creature.attacking,Creature.blocking | SpellDescription$ Text.\nOracle:Text.";
const GUIDE: &str = "Name:Test Bright Charm\nManaCost:1\nTypes:Artifact\n\
 R:Event$ RollDice | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceEffect | VarName$ Number | VarValue$ ReplaceCount$Number/Plus.1 | SubAbility$ Less\n\
 SVar:Less:DB$ ReplaceEffect | VarName$ Ignore | VarValue$ ReplaceCount$Ignore/Plus.1\nOracle:Text.";
const EACH: &str = "Name:Test Bright Glass\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ RolledDie | ValidPlayer$ You | ValidResult$ GE1 | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";

#[derive(Clone, Copy)]
enum Destination {
    Player,
    Walker,
    Battle,
}

fn attack(
    seed: u64,
    dest: Destination,
    others: &[PlayerId],
    extra: bool,
) -> (Script, ObjectId, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[HOUND, FOX, WALKER, SIEGE, KILL, BUFF, OUT, GUIDE, EACH],
            &[],
        ),
        seed,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Hand, &["Test Tarnish", "Test Shine", "Test Rest"]);
    let hound = sc.card(A, Battlefield, "Test Copper Hound");
    let companions: Vec<_> = others
        .iter()
        .map(|_| sc.card(A, Battlefield, "Test Copper Fox"))
        .collect();
    let pw = sc.card(B, Battlefield, "Test Copper Guard");
    sc.counters(pw, CounterKind::LOYALTY, 6);
    let siege = sc.card(C, Battlefield, "Test Copper Siege");
    sc.counters(siege, CounterKind::DEFENSE, 5);
    sc.card(B, Battlefield, "Test Copper Fox");
    sc.card(A, Battlefield, "Test Bright Glass");
    if extra {
        sc.card(A, Battlefield, "Test Bright Charm");
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(hound)).join(" ");
    assert!(
        text.contains("highest roll") && text.contains("defending player"),
        "{text}"
    );
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: B })
        .pass_all();
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.pick("attack", |_, o| match o {
            OptionDesc::Attack { attacker, defender } if *attacker == hound => {
                matches!(dest, Destination::Player) && *defender == B
            }
            OptionDesc::Attack { attacker, defender } => companions
                .iter()
                .position(|id| id == attacker)
                .is_some_and(|i| others[i] == *defender),
            OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker,
            } => *attacker == hound && matches!(dest, Destination::Walker) && *planeswalker == pw,
            OptionDesc::AttackBattle { attacker, battle } => {
                *attacker == hound && matches!(dest, Destination::Battle) && *battle == siege
            }
            _ => false,
        });
    }
    assert_eq!(s.st.stack.len(), 1);
    (s, hound, companions)
}

fn result(s: &Script, ignored: usize, power: i32) -> u32 {
    let mut kept = Vec::new();
    let mut skipped = Vec::new();
    for e in &s.events {
        match e {
            Event::DiceRolled {
                player: A,
                sides: 20,
                natural,
                ..
            } => kept.extend_from_slice(natural),
            Event::DieIgnored {
                player: A, face, ..
            } => skipped.push(*face),
            _ => (),
        }
    }
    assert_eq!(kept.len(), 1);
    let n = kept[0];
    assert_eq!(skipped.len(), ignored);
    assert!(skipped.iter().all(|m| *m <= n));
    assert_eq!(s.st.stack.len(), 1, "one roll trigger");
    let lost = |p| 40 - s.st.player(p).life;
    assert_eq!(
        [lost(A), lost(B), lost(C)],
        match n {
            1..=9 => [power, 0, 0],
            10..=19 => [0, power, 0],
            20 => [0, power, power],
            _ => unreachable!(),
        }
    );
    n
}
#[test]
fn cr_508_6_count_each_player_once_and_retain_only_one_die() {
    // Include equal highest faces and each result interval.
    for (seed, expected) in [(1, 4), (2, 13), (5, 20), (39, 11)] {
        let (mut s, _, _) = attack(seed, Destination::Player, &[B, C, C], false);
        s.pass_all();
        assert_eq!(result(&s, 1, 3), expected);
    }
}

#[test]
fn cr_508_5_walkers_and_battles_supply_defenders_but_no_dice() {
    for dest in [Destination::Walker, Destination::Battle] {
        let (mut s, _, _) = attack(2270, dest, &[], true);
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert!(
            !s.events
                .iter()
                .any(|e| matches!(e, Event::DiceRolled { .. } | Event::DieIgnored { .. }))
        );
        let (mut s, _, _) = attack(2, dest, &[C], false);
        s.pass_all();
        assert!((10..=19).contains(&result(&s, 0, 3)));
    }
}
#[test]
fn cr_506_4_remove_one_attacker_and_use_current_or_last_known_power() {
    for remove_source in [false, true] {
        let (mut s, hound, companions) = attack(2, Destination::Player, &[C], false);
        s.cast("Test Shine").target_object(hound).pay().pass_all();
        if remove_source {
            s.cast("Test Tarnish").target_object(hound).pay().pass_all();
        } else {
            s.cast("Test Rest")
                .target_object(companions[0])
                .pay()
                .pass_all();
        }
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut replay] {
            t.pass_all();
            assert!((10..=19).contains(&result(t, 0, 5)));
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}

#[test]
fn cr_509_1_declaring_then_removing_a_blocker_never_repeats_the_roll() {
    let (mut s, hound, _) = attack(2, Destination::Player, &[], false);
    s.pass_all();
    assert_eq!(result(&s, 0, 3), 13);
    s.pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
    let blocker = s
        .options()
        .iter()
        .find_map(|o| match o {
            OptionDesc::Block { attacker, blocker } if *attacker == hound => Some(*blocker),
            _ => None,
        })
        .unwrap();
    s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }));
    s.cast("Test Rest").target_object(blocker).pay().pass_all();
    assert!(s.st.combat.as_ref().unwrap().attackers[0].blocked);
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(
        s.events
            .iter()
            .filter(|e| matches!(e, Event::DiceRolled { .. }))
            .count(),
        1
    );
}

#[test]
fn cr_706_6_extra_die_chooses_tied_lowest_then_keeps_one_highest_after_reload() {
    let (mut s, _, _) = attack(20, Destination::Player, &[C], true);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::IgnoreLowest);
    let mut other = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut other] {
        game.respond(Response::Pick(vec![1]));
        assert_eq!(result(game, 2, 3), 12);
        assert!(game.events.iter().any(|e| matches!(
            e,
            Event::DieIgnored {
                player: A,
                position: 3,
                face: 10
            }
        )));
    }
    assert_eq!(save_json(&s.st), save_json(&other.st));
}

#[test]
fn reject_other_counts_trigger_contexts_rows_and_damage_sources() {
    for (from, to) in [
        ("HasPropertyDefending", "HasPropertyAttacking"),
        ("UseHighestRoll$ True", "UseHighestRoll$ False"),
        ("| ValidCard$ Card.Self", "| ValidCard$ Creature.YouCtrl"),
        ("Attacks", "Blocks"),
        ("1-9:Low", "1-10:Low"),
        ("1-9:Low", "2-9:Low"),
        ("Count$CardPower", "Count$CardToughness"),
        (
            "Defined$ You",
            "Defined$ You | DamageSource$ TriggeredAttacker",
        ),
        ("to defending player", "to target player"),
        ("each player being attacked", "each defending player"),
    ] {
        assert!(
            !forge_test_blockers(&HOUND.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
