//! D-610. See docs/rules-notes/d610-defending-player.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Coast Warden";
const WATCH: &str = "Name:Test Coast Warden\nManaCost:4\nTypes:Creature Soldier\nPT:4/4\n\
 T:Mode$ Attacks | ValidCard$ Creature.OppCtrl | Attacked$ You,Planeswalker.YouCtrl,Battle.ProtectedBy You | TriggerZones$ Battlefield | Execute$ Guard | TriggerDescription$ Text.\n\
 SVar:Guard:DB$ Token | TokenOwner$ You | TokenScript$ w_3_3_patrol | UnlessCost$ 3 | UnlessPayer$ TriggeredAttackerController\n\
 Oracle:Whenever a creature an opponent controls attacks, if you're the defending player, create a 3/3 white Fox creature token unless that creature's controller pays {3}.";
const TOKEN: (&str, &str) = (
    "w_3_3_patrol",
    "Name:Test Patrol Token\nManaCost:no cost\nColors:white\nTypes:Creature Fox\nPT:3/3\nOracle:",
);
const FOX: &str = "Name:Test Patrol Fox\nManaCost:0\nTypes:Creature Fox\nPT:3/2\nOracle:";
const PW: &str = "Name:Test Patrol Keeper\nManaCost:3 W\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Retreat\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Conversion\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(n: usize) -> (Script, Vec<ObjectId>, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, FOX, PW, KILL, TAKE], &[TOKEN]),
        610,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.cards(p, Battlefield, &["Swamp", "Swamp", "Swamp"]);
    }
    sc.card(A, Hand, "Test Retreat");
    sc.card(C, Hand, "Test Conversion");
    sc.card(B, Battlefield, NAME);
    let pw = sc.card(B, Battlefield, "Test Patrol Keeper");
    sc.counters(pw, CounterKind::LOYALTY, 4);
    let ids = (0..n)
        .map(|_| sc.card(A, Battlefield, "Test Patrol Fox"))
        .collect();
    let mut s = Script::new(sc.build());
    s.pass_all();
    (s, ids, pw)
}
fn attack(s: &mut Script, p: PlayerId) {
    s.pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==p),
    );
}
fn walker(s: &mut Script, id: ObjectId) {
    s.pick(
        "attack walker",
        |_, o| matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==id),
    );
}
fn decide(s: &mut Script, p: PlayerId, yes: bool) {
    assert_eq!((s.who(), s.kind()), (p, ChoiceKind::PayUnlessCost));
    s.pick("pay", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    })
    .pay();
}
#[test]
fn separate_choices_on_the_stack_for_each_creature_attacking_you_or_your_walker() {
    let (mut s, _, pw) = scene(3);
    let text = rules_text(s.st.card_def(s.find(B, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("if you're the defending player")
            && text.contains("unless that creature's controller pays {3}"),
        "{text}"
    );
    attack(&mut s, C);
    walker(&mut s, pw);
    attack(&mut s, B);
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::OrderTriggers));
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert!(player_view(&s.st, B).decision.is_none());
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        decide(g, A, false);
        assert!(g.find(B, Battlefield, "Test Patrol Token").is_some());
        g.pass_all();
        decide(g, A, true);
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| g.name(id) == "Test Patrol Token")
                .count(),
            1
        );
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::DeclareBlockers);
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_last_defender_still_qualifies_after_a_control_change_or_departure() {
    for case in ["gone", "walker", "theft", "then destroyed"] {
        let (mut s, ids, pw) = scene(1);
        walker(&mut s, pw);
        let theft = matches!(case, "theft" | "then destroyed");
        if theft {
            s.pass()
                .pass()
                .cast("Test Conversion")
                .target_object(ids[0])
                .pass_all();
        }
        if case != "theft" {
            s.cast("Test Retreat")
                .target_object(if case == "walker" { pw } else { ids[0] })
                .pass_all();
        }
        s.pass_all();
        decide(&mut s, if theft { C } else { A }, false);
        assert!(s.find(B, Battlefield, "Test Patrol Token").is_some());
    }
}
#[test]
fn reject_partial_destination_lists_and_combined_conditions() {
    let compiles = |card: &str| {
        let lib = card_db::forge::Library::build(
            &[("watch".into(), card.into())],
            &[(TOKEN.0.into(), TOKEN.1.into())],
            None,
        );
        assert_eq!(lib.unreadable, 0);
        lib.blocked.is_empty()
    };
    assert!(compiles(WATCH));
    for bad in [
        WATCH.replace("You,Planeswalker.YouCtrl,", "You,"),
        WATCH.replace("Attacked$ ", "Alone$ True | Attacked$ "),
        WATCH.replace("Creature.OppCtrl", "Creature.YouCtrl"),
        WATCH.replace("if you're the defending player, ", ""),
        WATCH.replace("TriggeredAttackerController", "TriggeredBlockerController"),
    ] {
        assert!(!compiles(&bad), "{bad}");
    }
}
