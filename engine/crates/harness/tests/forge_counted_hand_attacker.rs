//! D-2253. See docs/rules-notes/d2253-counted-hand-attacker.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Hill Scout";
const SCOUT: &str = "Name:Test Hill Scout\nManaCost:2\nTypes:Creature Scout\nPT:2/2\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Bring | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Bring:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature.cmcLEN | ChangeNum$ 1 | Optional$ True | Tapped$ True | Attacking$ True\n\
SVar:N:Count$Valid Creature.YouCtrl+attacking\nOracle:You may put a test creature from your hand onto the battlefield tapped and attacking, where X is the number of attacking creatures you control.";
const WOLF: &str = "Name:Test Hill Wolf\nManaCost:X\nTypes:Creature Wolf\nPT:1/2\nOracle:";
const DOG: &str = "Name:Test Hill Dog\nManaCost:1\nTypes:Creature Dog\nPT:1/1\nOracle:";
const OWL: &str = "Name:Test Hill Owl\nManaCost:3\nTypes:Creature Bird\nPT:3/3\nOracle:";
const KILL: &str = "Name:Test Hill Ash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCOUT, WOLF, DOG, OWL, KILL], &[]),
        2253,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.card(B, Hand, "Test Hill Ash");
    sc
}

fn attack(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack { attacker, defender }
    });
}

#[test]
fn cr_608_2h_recheck_attackers_across_defenders_after_responses_and_count_x_as_zero() {
    for remove in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, NAME);
        let ally = sc.card(A, Battlefield, "Test Hill Dog");
        let wolf = sc.card(A, Hand, "Test Hill Wolf");
        let dog = sc.card(A, Hand, "Test Hill Dog");
        let scout = sc.card(A, Hand, NAME);
        sc.card(A, Hand, "Test Hill Owl");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("the number of attacking creatures you control")
                && text.contains("tapped and attacking"),
            "{text}"
        );
        s.pass_all();
        attack(&mut s, source, B);
        attack(&mut s, ally, C);
        assert_eq!(s.st.stack.len(), 1);
        if remove {
            s.pass()
                .cast("Test Hill Ash")
                .target_object(source)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert!(
            player_view(&s.st, B).decision.is_none() && player_view(&s.st, C).decision.is_none()
        );
        let allowed = if remove {
            vec![wolf, dog]
        } else {
            vec![wolf, dog, scout]
        };
        assert_eq!(
            s.options(),
            allowed
                .into_iter()
                .map(|card| OptionDesc::Card { card })
                .collect::<Vec<_>>()
        );
        s.respond(Response::Pick(vec![]));
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn cr_508_4_entering_attacking_counts_for_the_next_trigger_without_creating_another_one() {
    let mut sc = scene();
    let one = sc.card(A, Battlefield, NAME);
    let two = sc.card(A, Battlefield, NAME);
    let extra = sc.card(A, Hand, NAME);
    let owl = sc.card(A, Hand, "Test Hill Owl");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, one, B);
    attack(&mut s, two, B);
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: extra }]);
    s.respond(Response::Pick(vec![0]));
    let ChoiceKind::ChooseDefender { attacker } = s.kind() else {
        panic!("{:?}", s.kind())
    };
    assert!(s.st.object(attacker).tapped);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        attack(g, attacker, C);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(
            g.count(
                |e| matches!(e,Event::EnteredAttacking{attacker:id,defender:C,..} if *id==attacker)
            ),
            1
        );
        g.pass_all();
        assert_eq!(g.options(), [OptionDesc::Card { card: owl }]);
        g.respond(Response::Pick(vec![]));
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn cr_202_3e_zero_attackers_can_still_admit_an_x_cost_creature() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, NAME);
    let wolf = sc.card(A, Hand, "Test Hill Wolf");
    sc.card(A, Hand, "Test Hill Dog");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, source, B);
    s.pass()
        .cast("Test Hill Ash")
        .target_object(source)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: wolf }]);
    s.respond(Response::Pick(vec![0]));
    let attacker = s.find(A, Battlefield, "Test Hill Wolf").unwrap();
    attack(&mut s, attacker, C);
    assert!(s.st.object(attacker).tapped);
}

#[test]
fn reject_other_thresholds_and_destination_or_timing_conflicts() {
    for (a, b) in [
        ("Creature.YouCtrl+attacking", "Creature.OppCtrl+attacking"),
        ("Creature.YouCtrl+attacking", "Creature.YouCtrl"),
        ("cmcLEN", "cmcEQN"),
        ("Optional$ True", "Optional$ False"),
        ("Tapped$ True", "Tapped$ False"),
        ("Attacking$ True", "Attacking$ TriggeredDefender"),
        ("Attacking$ True", "Attacking$ True | AtEOT$ Hand"),
        ("ChangeNum$ 1", "ChangeNum$ 2"),
        (
            "X is the number of attacking creatures",
            "X is the number of lands",
        ),
    ] {
        let bad = SCOUT.replace(a, b);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2296. The draw is mandatory. Mana value uses the attacker's
// current or last power, independently of the declaration count.
const GUIDE: &str = "Name:Test Hill Guide
ManaCost:3
Types:Creature Scout
PT:2/5
T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | IsPresent$ Creature.attacking+Other | NoResolvingCheck$ True | PresentCompare$ GE2 | Execute$ Draw | TriggerDescription$ Text.
SVar:Draw:DB$ Draw | SubAbility$ Bring
SVar:Bring:DB$ ChangeZone | ChangeType$ Creature.YouCtrl+cmcLEX | Origin$ Hand | Tapped$ True | Attacking$ True | Destination$ Battlefield
SVar:X:Count$CardPower
Oracle:Draw a card, then you may put a test creature from your hand onto the battlefield tapped and attacking, where X is Test Hill Guide's power.";
const GROW: &str = "Name:Test Hill Rain\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +1\nOracle:Text.";

fn guide(support: usize, minus: u32) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GUIDE, WOLF, DOG, OWL, KILL, GROW], &[]),
        2296,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.library(A, "Test Hill Owl", 6);
    for p in [B, C] {
        sc.library(p, "Mountain", 6);
    }
    sc.cards(B, Hand, &["Test Hill Ash", "Test Hill Rain"]);
    let leader = sc.card(A, Battlefield, "Test Hill Guide");
    if minus > 0 {
        sc.counters(leader, card_model::CounterKind::MinusOne, minus);
    }
    let wolf = sc.card(A, Hand, "Test Hill Wolf");
    let dogs: Vec<_> = (0..support)
        .map(|_| sc.card(A, Battlefield, "Test Hill Dog"))
        .collect();
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, leader, B);
    for dog in dogs {
        attack(&mut s, dog, C);
    }
    (s, leader, wolf)
}

#[test]
fn resolve_draw_then_choose_a_newly_drawn_creature_using_final_or_last_power() {
    for remove in [false, true] {
        let (mut s, leader, wolf) = guide(2, 0);
        assert_eq!(s.st.stack.len(), 1);
        let text = rules_text(s.st.card_def(leader)).join(" ");
        assert!(
            text.contains("less than or equal to this creature's power"),
            "{text}"
        );
        s.pass()
            .cast("Test Hill Rain")
            .target_object(leader)
            .pass_all();
        if remove {
            s.pass()
                .cast("Test Hill Ash")
                .target_object(leader)
                .pass_all();
        }
        s.pass_all();
        let owl = s.find(A, Hand, "Test Hill Owl").unwrap();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(
            s.options(),
            [
                OptionDesc::Card { card: wolf },
                OptionDesc::Card { card: owl }
            ]
        );
        for player in [B, C] {
            assert!(player_view(&s.st, player).decision.is_none());
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("new draw", |_, o| *o == OptionDesc::Card { card: owl });
            let ChoiceKind::ChooseDefender { attacker } = g.kind() else {
                panic!("{:?}", g.kind())
            };
            attack(g, attacker, C);
            assert!(g.st.object(attacker).tapped);
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn compare_signed_power_after_another_attacker_leaves_without_rechecking_the_threshold() {
    let (s, _, _) = guide(1, 0);
    assert!(s.st.stack.is_empty());
    for minus in [0, 2, 3] {
        let (mut s, _, wolf) = guide(2, minus);
        let other = s.find(A, Battlefield, "Test Hill Dog").unwrap();
        s.pass()
            .cast("Test Hill Ash")
            .target_object(other)
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        if minus == 3 {
            assert!(s.options().is_empty());
        } else {
            assert_eq!(s.options(), [OptionDesc::Card { card: wolf }]);
        }
        s.respond(Response::Pick(vec![]));
        assert!(s.find(A, Hand, "Test Hill Owl").is_some());
    }
}

#[test]
fn draw_and_entry_reject_different_quantity_and_wrong_optional_scope() {
    assert!(
        forge_test_blockers(GUIDE).is_empty(),
        "{:?}",
        forge_test_blockers(GUIDE)
    );
    for bad in [
        GUIDE.replace("DB$ Draw", "DB$ Draw | NumCards$ 2"),
        GUIDE.replace("Count$CardPower", "Count$CardToughness"),
        GUIDE.replace("Attacking$ True", "Attacking$ TriggeredDefender"),
        GUIDE.replace("Execute$ Draw", "OptionalDecider$ You | Execute$ Draw"),
        GUIDE.replace(
            "Test Hill Guide's power",
            "the defending player's life total",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
