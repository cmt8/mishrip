//! D-1636. See docs/rules-notes/d1636-permanent-excess.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Far Bell\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | CheckSVar$ Check | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
SVar:Reward:DB$ GainLife | LifeAmount$ 3\n\
SVar:Check:Count$NumDamageThisTurn Card Creature.OppCtrl+wasDealtExcessDamageThisTurn,Planeswalker.OppCtrl+wasDealtExcessDamageThisTurn\nOracle:Text.";
const BOLT: &str = "Name:Test Far Burst\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 4 | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Far Call\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Name:Test Far Bear\nManaCost:2\nTypes:Creature Bear\nPT:6/2\nOracle:";
const WALL: &str = "Name:Test Far Wall\nManaCost:2\nTypes:Creature Wall\nPT:0/2\nK:Indestructible\nOracle:Indestructible";
const WALKER: &str = "Name:Test Far Walker\nManaCost:2\nTypes:Legendary Planeswalker Toy\nLoyalty:2\nA:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BATTLE: &str = "Name:Test Far Siege\nManaCost:1\nTypes:Battle Siege\nDefense:3\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Far Wisp\nManaCost:no cost\nColors:red\nTypes:Creature Spirit\nPT:1/1\nOracle:";
fn setup(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, BOLT, BEAR, WALL, WALKER, BATTLE, GAIN], &[]),
        1636,
    );
    sc.turn(A, step);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &["Test Far Burst", "Test Far Bell", "Test Far Call"],
    );
    sc
}
#[test]
fn count_excess_even_before_the_watcher_arrives_and_after_the_victim_leaves() {
    for (kind, owner, n, trigger) in [
        ("Test Far Bear", B, 0, true),
        ("Test Far Bear", A, 0, false),
        ("Test Far Bear", B, 1, false),
        ("Test Far Walker", C, 2, true),
        ("Test Far Walker", C, 4, false),
    ] {
        let mut sc = setup(Step::PostcombatMain);
        let victim = sc.card(owner, Battlefield, kind);
        if n > 0 {
            sc.counters(
                victim,
                if n == 1 {
                    CounterKind::SHIELD
                } else {
                    CounterKind::LOYALTY
                },
                n,
            );
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Far Burst").target_object(victim).pass_all();
        assert_eq!(s.st.still_there(victim), n == 1);
        assert_eq!(
            player_view(&s.st, C).players[owner.index()].creature_or_walker_dealt_excess_this_turn,
            n < 4 && n != 1
        );
        s.cast("Test Far Bell").pass_all();
        let bell = s.find(A, Battlefield, "Test Far Bell").unwrap();
        let text = rules_text(s.st.card_def(bell)).join(" ");
        assert!(
            text.contains("an opponent controlled was dealt excess damage this turn"),
            "{text}"
        );
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(g.st.stack.len(), usize::from(trigger));
            if trigger {
                g.pass_all();
            }
            assert_eq!(g.st.player(A).life, if trigger { 43 } else { 40 });
            g.pass_all();
            assert!(!g.st.player(owner).creature_or_walker_dealt_excess_this_turn);
        }
        assert_eq!(&s.events[mark..], replay.events);
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn combat_counts_and_a_control_change_does_not_reassign_the_history() {
    let mut sc = setup(Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Far Bear");
    let blocker = sc.card(B, Battlefield, "Test Far Wall");
    sc.card(A, Battlefield, "Test Far Bell");
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all().pick("block", |_, o| {
        *o == OptionDesc::Block { attacker, blocker }
    });
    s.pass_all();
    assert!(s.st.player(B).creature_or_walker_dealt_excess_this_turn);
    s.cast("Test Far Call").target_object(blocker).pass_all();
    while s.st.turn.step != Step::End {
        s.pass_all();
    }
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
}
#[test]
fn a_battle_alone_never_counts() {
    let mut sc = setup(Step::PostcombatMain);
    let siege = sc.card(B, Battlefield, "Test Far Siege");
    sc.counters(siege, CounterKind::DEFENSE, 3);
    let mut s = Script::new(sc.build());
    if s.kind() != ChoiceKind::Priority {
        s.respond(Response::Pick(vec![0]));
    }
    s.cast("Test Far Burst").target_object(siege).pass_all();
    assert!(!s.st.player(B).creature_or_walker_dealt_excess_this_turn);
    assert!(!s.st.stack.is_empty());
}
#[test]
fn reject_other_histories_and_arbitrary_counts() {
    for bad in [
        WATCH.replace("Creature.OppCtrl", "Creature.YouCtrl"),
        WATCH.replace("CheckSVar$ Check", "CheckSVar$ Check | SVarCompare$ GE2"),
        WATCH.replace("wasDealtExcessDamageThisTurn", "wasDealtDamageThisTurn"),
        WATCH.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
