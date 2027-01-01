//! D-137: echo (CR 702.30a, 2026-11-06). Invented Forge scripts.
//! Rules in docs/rules-notes/d137-echo.md.

use card_model::ContinuousEffect;
use engine_core::actions::{GameAction, execute};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const ECHO: &str =
    "Name:Test Burrower\nManaCost:G\nTypes:Creature Beast\nPT:2/3\nK:Echo:1 G\nOracle:Echo {1}{G}";
const SKIP: &str = "Name:Test Quiet Bell\nManaCost:1\nTypes:Artifact\n\
    R:Event$ BeginPhase | ActiveZones$ Battlefield | Phase$ Upkeep | Skip$ True | Description$ Players skip their upkeep steps.\nOracle:Players skip their upkeep steps.";
const BREAK: &str = "Name:Test Splinter\nManaCost:G\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const PHASE: &str = "Name:Test Shimmer\nManaCost:G\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn echo(cost: &str) -> String {
    format!("Name:Test Echo Toll\nManaCost:1\nTypes:Artifact\nK:Echo:{cost}\nOracle:Text.")
}

fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![ECHO, SKIP, BREAK, PHASE];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        137,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P1, Step::End);
    sc
}

fn advance(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..120 {
        if done(s) {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("never reached step");
}

fn to_step(s: &mut Script, player: PlayerId, step: Step) {
    advance(s, |g| {
        g.st.turn.active == player && g.st.turn.step == step && g.kind() == ChoiceKind::Priority
    });
}

fn payment(s: &mut Script, id: ObjectId, p: PlayerId) {
    advance(s, |g| matches!(g.kind(), ChoiceKind::PayEcho { .. }));
    assert_eq!(s.kind(), ChoiceKind::PayEcho { source: id });
    assert_eq!(s.who(), p);
    assert!(matches!(
        s.options(),
        [OptionDesc::PayCost { .. }, OptionDesc::Decline]
    ));
}

fn pay(s: &mut Script) {
    s.pick("pay echo", |_, o| matches!(o, OptionDesc::PayCost { .. }))
        .pay();
}

fn decline(s: &mut Script) {
    s.pick("decline echo", |_, o| matches!(o, OptionDesc::Decline));
}

fn acquire(s: &mut Script, id: ObjectId, source: ObjectId) {
    let controller = s.st.object(source).controller;
    let card = s.st.object(source).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source,
            controller,
            affected: vec![id],
            effects: vec![ContinuousEffect::GainControl],
            until_end_of_turn: false,
            card,
        },
    );
    assert_eq!(engine_core::layers::controller_of(&s.st, id), controller);
}

fn triggers(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,..} if *source==id))
}

// CR 702.30a, 603.2b. Cast the card on our turn. No trigger on their
// upkeep. The triggered ability and optional payment use the normal stack.
#[test]
fn entering_starts_the_history_paying_ends_the_debt() {
    let mut sc = scenario(&[]);
    sc.turn(P0, Step::PostcombatMain);
    let lands = sc.cards(P0, Zone::Battlefield, &["Forest"; 2]);
    sc.card(P0, Zone::Hand, "Test Burrower");
    let mut s = Script::new(sc.build());
    s.cast("Test Burrower").pay().pass_all();
    let id = s.find(P0, Zone::Battlefield, "Test Burrower").unwrap();
    let words = card_model::describe::rules_text(s.st.catalog.get(s.st.object(id).card)).join(" ");
    assert!(
        words.contains("Echo {1}{G}") && words.contains("last upkeep"),
        "{words}"
    );
    to_step(&mut s, P1, Step::Upkeep);
    assert_eq!(triggers(&s, id), 0);
    assert!(
        player_view(&s.st, P1)
            .battlefield
            .iter()
            .any(|o| o.id == id && o.new_since_upkeep)
    );
    to_step(&mut s, P0, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    assert!(!s.st.object(id).new_since_upkeep);
    assert_eq!(triggers(&s, id), 1);
    payment(&mut s, id, P0);
    let OptionDesc::PayCost { cost } = &s.options()[0] else {
        unreachable!()
    };
    assert_eq!(card_model::describe::cost_text(cost), "{1}{G}");
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pay(g);
        assert!(lands.iter().all(|id| g.st.object(*id).tapped));
        assert!(g.st.zones.battlefield.contains(&id));
        to_step(g, P1, Step::Upkeep);
        to_step(g, P0, Step::Upkeep);
        assert!(g.st.stack.is_empty());
        assert!(g.st.zones.battlefield.contains(&id));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

// CR 118.3, 118.12a, 701.21a. The same sacrifice for declining or being
// unable to pay in full. A zero cost must be explicitly accepted too.
#[test]
fn declined_zero_or_unpayable_cost_sacrifices_the_permanent() {
    for (cost, n, ask) in [("0", 0, true), ("1 G", 2, true), ("1 G", 1, false)] {
        let mut sc = scenario(&[&echo(cost)]);
        let id = sc.card(P0, Zone::Battlefield, "Test Echo Toll");
        sc.sick(id);
        sc.cards(P0, Zone::Battlefield, &vec!["Forest"; n]);
        let mut s = Script::new(sc.build());
        if ask {
            payment(&mut s, id, P0);
            decline(&mut s);
        }
        to_step(&mut s, P0, Step::Draw);
        assert!(!s.st.objects.contains_key(&id));
        assert_eq!(triggers(&s, id), 1);
        assert_eq!(
            s.count(|e| matches!(e, Event::Sacrificed { player: P0, .. })),
            1
        );
    }
}

// CR 702.30a, 614.10a. A skipped upkeep has no beginning. Untapping,
// starting another turn and missing several upkeeps don't erase history.
#[test]
fn skipped_upkeeps_preserve_history_and_delay_echo() {
    let mut sc = scenario(&[]);
    let bell = sc.card(P1, Zone::Battlefield, "Test Quiet Bell");
    let id = sc.card(P0, Zone::Battlefield, "Test Burrower");
    sc.sick(id);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 2]);
    sc.card(P0, Zone::Hand, "Test Splinter");
    let mut s = Script::new(sc.build());
    to_step(&mut s, P0, Step::Draw);
    assert!(!s.st.object(id).summoning_sick);
    assert!(s.st.object(id).new_since_upkeep);
    to_step(&mut s, P1, Step::Draw);
    to_step(&mut s, P0, Step::Draw);
    assert_eq!(
        s.count(|e| matches!(e, Event::StepBegan { step: Step::Upkeep })),
        0
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::Replaced{source} if *source==bell)),
        3
    );
    assert!(s.st.object(id).new_since_upkeep);
    s.cast("Test Splinter").target_object(bell).pay().pass_all();
    payment(&mut s, id, P0);
    pay(&mut s);
    assert_eq!(triggers(&s, id), 1);
}

// CR 603.3a, 603.4, 701.21a. The trigger still belongs to its original
// controller. They cannot sacrifice the permanent after control changes.
#[test]
fn control_changes_while_the_trigger_waits() {
    let mut sc = scenario(&[]);
    let id = sc.card(P0, Zone::Battlefield, "Test Burrower");
    sc.sick(id);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 2]);
    let owner = sc.card(P1, Zone::Battlefield, "Forest");
    sc.card(P1, Zone::Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    to_step(&mut s, P0, Step::Upkeep);
    assert_eq!(triggers(&s, id), 1);
    acquire(&mut s, id, owner);
    payment(&mut s, id, P0);
    decline(&mut s);
    assert!(s.st.objects.contains_key(&id));
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
    payment(&mut s, id, P1);
    decline(&mut s);
    assert_eq!(triggers(&s, id), 2);
    assert!(s.find(P0, Zone::Graveyard, "Test Burrower").is_some());
}

// CR 702.30a. A creature that left and came back under the same player's
// control since their last upkeep qualifies even if no zone change occurred.
#[test]
fn retaking_control_starts_a_fresh_interval() {
    let mut sc = scenario(&[]);
    let id = sc.card(P0, Zone::Battlefield, "Test Burrower");
    let mine = sc.card(P0, Zone::Battlefield, "Forest");
    sc.card(P0, Zone::Battlefield, "Forest");
    let theirs = sc.card(P1, Zone::Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    acquire(&mut s, id, theirs);
    s.pass();
    acquire(&mut s, id, mine);
    payment(&mut s, id, P0);
    pay(&mut s);
    assert_eq!(triggers(&s, id), 1);
}

// CR 707.2, 702.30a. Acquiring echo by copying doesn't itself restart
// control, but entering as a token copy starts control normally.
#[test]
fn a_new_token_copy_and_an_old_or_new_permanent_becoming_a_copy() {
    let mirror = "Name:Test Echo Mirror\nManaCost:G\nTypes:Artifact\n\
        A:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let copy = "Name:Test Echo Image\nManaCost:G\nTypes:Instant\n\
        A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    for (token, recent) in [(false, false), (false, true), (true, true)] {
        let mut sc = scenario(&[mirror, copy]);
        sc.turn(P0, Step::PostcombatMain);
        let original = sc.card(P1, Zone::Battlefield, "Test Burrower");
        let glass = sc.card(P0, Zone::Battlefield, "Test Echo Mirror");
        if recent && !token {
            sc.sick(glass);
        }
        sc.cards(P0, Zone::Battlefield, &["Forest"; 2]);
        sc.card(P0, Zone::Hand, "Test Echo Image");
        let mut s = Script::new(sc.build());
        let id = if token {
            s.cast("Test Echo Image")
                .target_object(original)
                .pay()
                .pass_all();
            s.st.objects.values().find(|o| o.is_token).unwrap().id
        } else {
            s.activate("Test Echo Mirror")
                .target_object(original)
                .pay()
                .pass_all();
            glass
        };
        to_step(&mut s, P0, Step::Upkeep);
        assert_eq!(triggers(&s, id), usize::from(recent));
        assert_eq!(triggers(&s, original), 0);
        if recent {
            payment(&mut s, id, P0);
            pay(&mut s);
        }
    }
}

// CR 118.12a, 701.9, 701.21. Discarding or sacrificing for echo follows
// the normal cost choices. All required resources must be present first.
#[test]
fn a_discard_or_two_lands_must_be_paid_in_full() {
    for (cost, n, kind) in [
        ("Discard<1/Card>", 1, ChoiceKind::Discard),
        ("Sac<2/Land>", 2, ChoiceKind::Sacrifice),
    ] {
        for affordable in [false, true] {
            let mut sc = scenario(&[&echo(cost)]);
            let id = sc.card(P0, Zone::Battlefield, "Test Echo Toll");
            sc.sick(id);
            let zone = if kind == ChoiceKind::Discard {
                Zone::Hand
            } else {
                Zone::Battlefield
            };
            let resources = sc.cards(
                P0,
                zone,
                &vec!["Forest"; if affordable { n + 1 } else { n - 1 }],
            );
            let mut s = Script::new(sc.build());
            if affordable {
                payment(&mut s, id, P0);
                let prompt = harness::text::decision_prompt(&player_view(&s.st, P0), s.decision());
                assert!(prompt.contains("Pay echo for Test Echo Toll"));
                assert!(
                    prompt.contains(if n == 1 {
                        "Discard a card"
                    } else {
                        "Sacrifice two lands"
                    }),
                    "{prompt}"
                );
                pay(&mut s);
                assert_eq!(s.kind(), kind);
                s.respond(Response::Pick((0..n).collect()))
                    .keep_graveyard_order();
            }
            to_step(&mut s, P0, Step::Draw);
            assert_eq!(s.st.objects.contains_key(&id), affordable);
            assert_eq!(
                resources
                    .iter()
                    .filter(|id| !s.st.objects.contains_key(id))
                    .count(),
                if affordable { n } else { 0 }
            );
        }
    }
}

// CR 702.26a,d. A phased-out permanent cannot trigger. Phasing in the
// next turn is no change of control. The intervening upkeep still counts.
#[test]
fn phasing_out_and_back_does_not_restart_echo() {
    let phaser = ECHO
        .replace("Test Burrower", "Test Echo Mist")
        .replace("K:Echo", "K:Phasing\nK:Echo");
    let mut sc = scenario(&[&phaser]);
    let id = sc.card(P0, Zone::Battlefield, "Test Echo Mist");
    sc.sick(id);
    let mut s = Script::new(sc.build());
    to_step(&mut s, P0, Step::Upkeep);
    assert!(s.st.zones.phased_out.contains(&id));
    assert!(!s.st.object(id).new_since_upkeep);
    to_step(&mut s, P1, Step::Upkeep);
    to_step(&mut s, P0, Step::Upkeep);
    assert!(s.st.zones.battlefield.contains(&id));
    assert_eq!(triggers(&s, id), 0);
}

// CR 702.26a,d. Phasing back in before the first upkeep after entry
// still allows echo to trigger.
#[test]
fn returning_before_upkeep_preserves_the_acquisition() {
    let mut sc = scenario(&[]);
    let id = sc.card(P0, Zone::Battlefield, "Test Burrower");
    sc.sick(id);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 2]);
    sc.card(P0, Zone::Hand, "Test Shimmer");
    let mut s = Script::new(sc.build());
    s.pass()
        .cast("Test Shimmer")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(s.st.zones.phased_out.contains(&id));
    payment(&mut s, id, P0);
    pay(&mut s);
    assert_eq!(triggers(&s, id), 1);
}

// CR 400.7, 603.3a, 701.21a. The old object's trigger remains a
// payment choice but cannot sacrifice anything after the source leaves.
#[test]
fn removing_the_source_before_the_echo_resolves() {
    let mut sc = scenario(&[&echo("1")]);
    let id = sc.card(P0, Zone::Battlefield, "Test Echo Toll");
    sc.sick(id);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 2]);
    sc.card(P0, Zone::Hand, "Test Splinter");
    let mut s = Script::new(sc.build());
    to_step(&mut s, P0, Step::Upkeep);
    s.cast("Test Splinter").target_object(id).pay().pass_all();
    assert!(!s.st.objects.contains_key(&id));
    payment(&mut s, id, P0);
    let prompt = harness::text::decision_prompt(&player_view(&s.st, P0), s.decision());
    assert!(prompt.contains("without sacrificing"));
    decline(&mut s);
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
}

// CR 614.1a, 122.1h. A sacrifice is a normal replaceable move. The
// permanent goes to exile and is still sacrificed.
#[test]
fn the_sacrifice_can_be_modified() {
    let mut sc = scenario(&[]);
    let id = sc.card(P0, Zone::Battlefield, "Test Burrower");
    sc.sick(id);
    sc.counters(id, card_model::CounterKind::FINALITY, 1);
    let mut s = Script::new(sc.build());
    to_step(&mut s, P0, Step::Draw);
    assert!(s.find(P0, Zone::Exile, "Test Burrower").is_some());
    assert_eq!(
        s.count(|e| matches!(e, Event::Sacrificed { player: P0, .. })),
        1
    );
}

// CR 603.2b. Each instance sees the same history and resolves separately.
#[test]
fn two_echo_abilities_on_one_permanent() {
    let two = echo("1").replace("K:Echo:1", "K:Echo:1\nK:Echo:1");
    let mut sc = scenario(&[&two]);
    let id = sc.card(P0, Zone::Battlefield, "Test Echo Toll");
    sc.sick(id);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 2]);
    let mut s = Script::new(sc.build());
    advance(&mut s, |g| g.kind() == ChoiceKind::OrderTriggers);
    assert_eq!(triggers(&s, id), 2);
    s.respond(Response::Order(vec![0, 1]));
    payment(&mut s, id, P0);
    pay(&mut s);
    payment(&mut s, id, P0);
    decline(&mut s);
    assert!(!s.st.objects.contains_key(&id));
}

// CR 614.10, 616.1. More than one skip replacement applies before
// anything belonging to the step, including the history reset.
#[test]
fn two_upkeep_replacements_offer_a_choice_before_any_trigger() {
    let mut sc = scenario(&[]);
    let id = sc.card(P0, Zone::Battlefield, "Test Burrower");
    sc.sick(id);
    sc.cards(P0, Zone::Battlefield, &["Test Quiet Bell"; 2]);
    let mut s = Script::new(sc.build());
    advance(&mut s, |g| g.kind() == ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), P0);
    assert_eq!(s.options().len(), 2);
    assert!(s.st.object(id).new_since_upkeep);
    s.respond(Response::Pick(vec![1]));
    assert_eq!(s.st.turn.step, Step::Draw);
    assert!(s.st.object(id).new_since_upkeep);
    assert_eq!(triggers(&s, id), 0);
}

#[test]
fn unsupported_costs_and_step_replacements_are_blocked() {
    for cost in [
        "",
        "X",
        "S",
        "T",
        "Discard<1/CARDNAME>",
        "Sac<1/CARDNAME>",
        "Sac<0/Land>",
        "Sac<1/Land> Discard<1/Card>",
        "1 U:Unsupported",
        "PayLife<X>",
        "PayEnergy<2>",
    ] {
        assert!(!forge_test_blockers(&echo(cost)).is_empty(), "{cost:?}");
    }
    for alternative in [
        "Skip$ False",
        "Skip$ True | ValidPlayer$ You",
        "Skip$ True | Optional$ True",
        "Skip$ True | Hellbent$ True",
    ] {
        assert!(
            !forge_test_blockers(&SKIP.replace("Skip$ True", alternative)).is_empty(),
            "{alternative}"
        );
    }
}
