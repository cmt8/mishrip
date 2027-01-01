//! D-1733. See docs/rules-notes/d1733-attacked-players.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Bridge Bell";
const GROUP:&str="Name:Test Bridge Bell
ManaCost:3
Types:Artifact
T:Mode$ AttackersDeclared | AttackedTarget$ Player | TriggerZones$ Battlefield | ValidAttackers$ Fox.YouCtrl | Execute$ Share
SVar:Share:DB$ Draw | NumCards$ 1 | Defined$ TriggeredAttackedTarget & You | SubAbility$ Lose
SVar:Lose:DB$ Discard | Mode$ Random | NumCards$ 1 | Defined$ TriggeredAttackedTarget & You
Oracle:Choose at random.";
const FIRST:&str="Name:Test River Watch
ManaCost:1
Types:Enchantment
T:Mode$ Drawn | Number$ 1 | ValidPlayer$ Player.Opponent+!Active | TriggerZones$ Battlefield | Execute$ Signal
SVar:Signal:DB$ GainLife | Defined$ You | LifeAmount$ 2
Oracle:Whenever an opponent draws their first card each turn, if it's not their turn, you gain 2 life.";
const PAIR: &str = "Name:Test Fleet Pen\nManaCost:0\nTypes:Instant\nA:SP$ Draw | ValidTgts$ Player | NumCards$ 2\nOracle:Text.";
const FOX: &str = "Name:Test River Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/1\nOracle:";
const DOG: &str = "Name:Test River Dog\nManaCost:2\nTypes:Creature Dog\nPT:1/2\nOracle:";
const CUT: &str = "Name:Test Narrow Footbridge\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const WALKER: &str = "Name:Test Town Guard\nManaCost:3\nTypes:Legendary Planeswalker Nissa\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[GROUP, FIRST, PAIR, FOX, DOG, CUT, WALKER], &[]),
        1733,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 10);
        sc.cards(p, Hand, &["Plains", "Island"]);
    }
    sc
}
fn attack(mut sc: Scenario, targets: &[(bool, Option<PlayerId>)]) -> Script {
    let walker = sc.card(D, Battlefield, "Test Town Guard");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    let units: Vec<_> = targets
        .iter()
        .map(|&(fox, p)| {
            let attacker = sc.card(
                A,
                Battlefield,
                if fox {
                    "Test River Fox"
                } else {
                    "Test River Dog"
                },
            );
            if let Some(defender) = p {
                OptionDesc::Attack { attacker, defender }
            } else {
                OptionDesc::AttackPlaneswalker {
                    attacker,
                    planeswalker: walker,
                }
            }
        })
        .collect();
    let mut s = Script::new(sc.build());
    s.pass_all();
    for attack in units {
        s.pick("attack", |_, o| *o == attack);
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s
}
#[test]
fn cr_508_3e_one_declaration_remembers_the_distinct_direct_defenders() {
    let mut sc = setup();
    let source = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test River Watch");
    let mut s = attack(
        sc,
        &[
            (true, Some(C)),
            (true, Some(B)),
            (true, Some(B)),
            (true, None),
            (false, Some(D)),
        ],
    );
    assert_eq!(s.st.stack.len(), 1);
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        words.contains("Foxes")
            && words.contains("one or more players")
            && words.contains("at random"),
        "{words}"
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        let sequence: Vec<_> = g
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Drew { player, .. } => Some((true, *player)),
                Event::Discarded { player, .. } => Some((false, *player)),
                _ => None,
            })
            .collect();
        assert_eq!(
            sequence,
            [
                (true, A),
                (true, B),
                (true, C),
                (false, A),
                (false, B),
                (false, C)
            ]
        );
        assert_eq!(g.kind(), ChoiceKind::OrderTriggers);
        assert_eq!(g.options().len(), 2);
        g.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 44);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn no_group_for_a_planeswalker_other_creature_types_or_another_players_attack() {
    for controller in [A, B] {
        let mut sc = setup();
        sc.card(controller, Battlefield, NAME);
        let s = attack(sc, &[(true, None), (controller == B, Some(B))]);
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn leaving_combat_cannot_change_the_declaration() {
    let mut sc = setup();
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Narrow Footbridge");
    let mut s = attack(sc, &[(true, Some(C))]);
    s.cast("Test Narrow Footbridge")
        .target("Test River Fox")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: C, .. })), 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::Discarded { player: C, .. })),
        1
    );
}
#[test]
fn an_opponents_first_draw_only_counts_outside_their_own_turn() {
    let mut sc = setup();
    let watch = sc.card(B, Battlefield, "Test River Watch");
    sc.cards(A, Hand, &["Test Fleet Pen"; 4]);
    let mut s = Script::new(sc.build());
    for (p, n) in [(A, 0), (B, 0), (C, 1), (C, 0)] {
        s.cast("Test Fleet Pen").target_player(p).pay().pass_all();
        assert_eq!(s.st.stack.len(), n);
        if n == 1 {
            s.pass_all();
        }
    }
    assert_eq!(
        s.count(|e| matches!(e,Event::Triggered{source,..}if *source==watch)),
        1
    );
    assert_eq!(s.st.player(B).life, 42);
}
#[test]
fn reject_mixed_groups_missing_randomness_and_wrong_draw_predicates() {
    for bad in [
        GROUP.replace("Fox.YouCtrl", "Fox.OppCtrl"),
        GROUP.replace("TriggeredAttackedTarget & You", "TriggeredAttackedTarget"),
        GROUP.replace("at random", "a card"),
        GROUP.replace("Mode$ Random", "Mode$ TgtChoose"),
        FIRST.replace("Number$ 1", "Number$ 2"),
        FIRST.replace("if it's not their turn, ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
