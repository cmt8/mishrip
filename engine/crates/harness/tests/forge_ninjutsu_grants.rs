//! D-1551. CR 113.7a, 602.2, 613.1f and 702.49.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat, player_view,
    seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Reed Master\nManaCost:1 U\nTypes:Creature Human\nPT:2/3\n\
    T:Mode$ AbilityCast | ValidActivatingPlayer$ You | ValidSA$ Activated.Ninjutsu | TriggerZones$ Battlefield | ActivationLimit$ 1 | Execute$ Read | TriggerDescription$ Text.\n\
    SVar:Read:DB$ Dig | DigNum$ 3 | ChangeNum$ 1 | NoReveal$ True\n\
    S:Mode$ Continuous | Affected$ Creature.YouOwn | AffectedZone$ Hand | AddKeyword$ Ninjutsu:1 U | Description$ Text.\n\
    Oracle:Whenever you activate a ninjutsu ability, look at the top three cards of your library. Put one into your hand and the rest on the bottom in any order. This ability triggers only once each turn.\\nEach creature card in your hand has ninjutsu {1}{U}.";
const RUN: &str = "Name:Test Reed Hare\nManaCost:3\nTypes:Creature Rabbit\nPT:3/4\nOracle:";
const SPY: &str = "Name:Test Reed Kite\nManaCost:U\nTypes:Legendary Creature Bird\nPT:1/1\nK:Ninjutsu:U:Commander\nOracle:Commander ninjutsu {U}";
const BELL: &str = "Name:Test Reed Bell\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1\nOracle:Text.";

fn scene(mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, RUN, SPY, BELL], &[]),
        1551,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &vec!["Island"; mana]);
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn ready(sc: Scenario, attackers: &[ObjectId]) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareAttackers {
        let pick = s.options().iter().position(|o| matches!(o, OptionDesc::Attack{attacker, defender:B} if attackers.contains(attacker)));
        s.respond(Response::Pick(pick.into_iter().collect()));
    }
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::DeclareBlockers);
    s
}
fn returned(s: &mut Script, attacker: ObjectId) {
    s.pay()
        .pick("return", |_, o| *o == OptionDesc::Card { card: attacker });
}
fn count(s: &Script, id: ObjectId) -> usize {
    s.options()
        .iter()
        .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id))
        .count()
}

#[test]
fn grant_reaches_only_your_hand_and_the_trigger_keeps_the_library_private() {
    let mut sc = scene(2);
    let master = sc.card(A, Battlefield, "Test Reed Master");
    let hare = sc.card(A, Hand, "Test Reed Hare");
    let other = sc.card(B, Hand, "Test Reed Hare");
    let gone = sc.card(A, Graveyard, "Test Reed Hare");
    let relic = sc.card(A, Hand, "Test Reed Bell");
    let runner = sc.card(A, Battlefield, "Test Reed Hare");
    let top = sc.cards(A, Library, &["Mountain", "Island", "Plains"]);
    let mut s = ready(sc, &[runner]);
    let text = rules_text(s.st.card_def(master)).join(" ");
    assert!(
        text.contains("Whenever you activate a ninjutsu ability")
            && text.contains("Ninjutsu {1}{U}"),
        "{text}"
    );
    assert_eq!(count(&s, hare), 1);
    for id in [other, gone, relic] {
        assert_eq!(count(&s, id), 0);
        assert!(
            !engine_core::layers::abilities(&s.st, id)
                .iter()
                .any(|(_, a)| a.is_ninjutsu())
        );
    }
    assert!(seat_view(&s.st, Seat::Spectator).revealed.is_empty());
    s.activate("Test Reed Hare");
    returned(&mut s, runner);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 3);
    assert_eq!(
        player_view(&s.st, C)
            .revealed
            .iter()
            .map(|v| v.id)
            .collect::<Vec<_>>(),
        [hare]
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("take", |_, o| *o == OptionDesc::Card { card: top[1] });
        assert_eq!(g.kind(), ChoiceKind::OrderBottom);
        g.respond(Response::Order(vec![1, 0]));
        assert!(g.find(A, Hand, "Island").is_some());
        g.pass_all();
        let entrant = g.find(A, Battlefield, "Test Reed Hare").unwrap();
        assert!(g.st.object(entrant).tapped);
        assert_eq!(g.st.combat.as_ref().unwrap().attackers[0].defender, B);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn returning_the_granter_as_cost_ends_the_grant_before_triggers_are_checked() {
    let mut sc = scene(4);
    let master = sc.card(A, Battlefield, "Test Reed Master");
    let runner = sc.card(A, Battlefield, "Test Reed Hare");
    let hare = sc.card(A, Hand, "Test Reed Hare");
    let mut s = ready(sc, &[master, runner]);
    s.activate("Test Reed Hare");
    returned(&mut s, master);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(count(&s, hare), 0);
    s.pass_all();
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 2);
}

#[test]
fn printed_and_granted_ninjutsu_share_a_watchers_limit_and_ordinary_abilities_do_not_count() {
    let mut sc = scene(3);
    sc.card(A, Battlefield, "Test Reed Master");
    sc.card(A, Battlefield, "Test Reed Bell");
    let birds = sc.card(A, Hand, "Test Reed Kite");
    let runners = sc.cards(A, Battlefield, &["Test Reed Hare"; 2]);
    let mut s = ready(sc, &runners);
    assert_eq!(count(&s, birds), 2);
    s.activate("Test Reed Bell").pass_all();
    assert!(s.st.stack.is_empty());
    s.activate("Test Reed Kite");
    returned(&mut s, runners[0]);
    assert_eq!(s.st.stack.len(), 2);
    s.activate("Test Reed Hare");
    returned(&mut s, runners[1]);
    assert_eq!(s.st.stack.len(), 3);
}

#[test]
fn the_owner_needs_both_a_live_grant_and_enough_mana() {
    for (owner, mana) in [(A, 1), (B, 2)] {
        let mut sc = scene(mana);
        sc.card(owner, Battlefield, "Test Reed Master");
        let hare = sc.card(A, Hand, "Test Reed Hare");
        let runner = sc.card(A, Battlefield, "Test Reed Hare");
        let s = ready(sc, &[runner]);
        assert_eq!(count(&s, hare), 0);
    }
}
#[test]
fn reject_bad_grants_and_activation_predicates() {
    for (before, after) in [
        ("Ninjutsu:1 U", "Ninjutsu:1 B"),
        ("Ninjutsu:1 U", "Ninjutsu:1 U:Commander"),
        ("Ninjutsu:1 U", "Ninjutsu:X"),
        ("Creature.YouOwn", "Card.YouOwn"),
        ("AffectedZone$ Hand", "AffectedZone$ Graveyard"),
        ("Creature.YouOwn", "Creature.OppOwn"),
        ("Activated.Ninjutsu", "Activated.Ninjutsu+Other"),
        (
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
    ] {
        assert!(
            !forge_test_blockers(&WATCH.replace(before, after)).is_empty(),
            "{after}"
        );
    }
}
