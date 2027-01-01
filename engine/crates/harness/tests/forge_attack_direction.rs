//! D-1820. A common direction, read from each attacker's own seat.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const ROUTE:&str="Name:Test Crossroads
ManaCost:2
Types:Planeswalker Teyo
Loyalty:3
A:AB$ ChooseDirection | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | SubAbility$ Lock | SpellDescription$ Text.
SVar:Lock:DB$ Effect | Duration$ UntilYourNextTurn | StaticAbilities$ Ban
SVar:Ban:Mode$ CantAttack | DefenderNotNearestToYouInChosenDirection$ True | Description$ Text.
Oracle:[−2]: Choose left or right. Until your next turn, each player may attack only the nearest opponent in the last chosen direction and planeswalkers controlled by that opponent.";
const FOX: &str = "Name:Test Wild Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:Text.";
const BATTLE: &str = "Name:Test Dawn Front\nManaCost:1\nTypes:Battle Siege\nDefense:3\n\
AlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\n\
Name:Test Moth\nManaCost:no cost\nColors:red\nTypes:Creature Insect\nPT:2/3\nOracle:Text.";
fn scene(n: u8) -> Scenario {
    const TWICE: &str = "Name:Test Marsh Charm\nManaCost:0\nTypes:Enchantment\nS:Mode$ NumLoyaltyAct | ValidCard$ Planeswalker.YouCtrl | Twice$ True | Description$ Text.\nOracle:Text.";
    const REMOVE: &str = "Name:Test Final Storm\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 40\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[ROUTE, FOX, BATTLE, TWICE, REMOVE], &[]),
        1820,
    );
    sc.turn(A, Step::PrecombatMain);
    for i in 0..n {
        sc.library(PlayerId(i), "Forest", 9);
        sc.card(PlayerId(i), Battlefield, "Test Wild Fox");
    }
    sc
}
fn source(sc: &mut Scenario, p: PlayerId, loyalty: u32) -> ObjectId {
    let id = sc.card(p, Battlefield, "Test Crossroads");
    sc.counters(id, CounterKind::LOYALTY, loyalty);
    id
}
fn choose(s: &mut Script, right: bool) {
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    let index = u8::from(right);
    let word = if right { "right" } else { "left" };
    s.pick("direction",|_,o|matches!(o,OptionDesc::Instruction{index:i,text} if *i==index && text.contains(word)));
}
fn attacks(s: &mut Script, active: PlayerId) {
    for _ in 0..120 {
        if s.kind() == ChoiceKind::DeclareAttackers {
            assert_eq!(s.st.turn.active, active);
            return;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass();
    }
    panic!("no attack step")
}

#[test]
fn cr_508_1b_only_nearest_in_the_chosen_direction_or_their_walker() {
    for right in [false, true] {
        let mut sc = scene(3);
        let id = source(&mut sc, A, 2);
        let b = source(&mut sc, B, 3);
        let c = source(&mut sc, C, 3);
        let battle = sc.card(A, Battlefield, "Test Dawn Front");
        sc.counters(battle, CounterKind::DEFENSE, 3);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("left")
                && text.contains("right")
                && text.contains("until your next turn"),
            "{text}"
        );
        let (defender, walker) = if right { (C, c) } else { (B, b) };
        s.pick("protector", |_, o| {
            *o == OptionDesc::Player { player: defender }
        });
        s.activate("Test Crossroads").pay().pass_all();
        assert!(!s.st.objects.contains_key(&id));
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            choose(g, right);
            attacks(g, A);
            assert_eq!(g.options().len(), 2, "{:?}", g.options());
            assert!(g.has(|_, o| matches!(o, OptionDesc::Attack{defender:p,..} if *p==defender)));
            assert!(g.has(|_,o|matches!(o, OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==walker)));
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn cr_611_2a_recompute_from_each_seat_and_expire_at_start_of_creators_turn() {
    let mut sc = scene(3);
    source(&mut sc, A, 2);
    let mut s = Script::new(sc.build());
    s.activate("Test Crossroads").pay().pass_all();
    choose(&mut s, false);
    for (active, defender) in [(A, B), (B, C), (C, A)] {
        attacks(&mut s, active);
        assert_eq!(s.options().len(), 1);
        assert!(s.has(|_, o| matches!(o, OptionDesc::Attack{defender:p,..} if *p==defender)));
        s.respond(Response::Pick(vec![]));
    }
    attacks(&mut s, A);
    assert_eq!(s.options().len(), 2);
}

#[test]
fn cr_508_1c_independent_opposite_choices_conflict_only_with_multiple_opponents() {
    for seats in [2, 3] {
        let mut sc = scene(seats);
        source(&mut sc, A, 2);
        source(&mut sc, A, 2);
        let mut s = Script::new(sc.build());
        for right in [false, true] {
            s.activate("Test Crossroads").pay().pass_all();
            choose(&mut s, right);
        }
        s.pass_all().pass_all();
        assert_eq!(s.kind() == ChoiceKind::DeclareAttackers, seats == 2);
    }
}

#[test]
fn cr_611_2a_only_the_most_recent_direction_from_a_single_source_applies() {
    let mut sc = scene(3);
    source(&mut sc, A, 4);
    sc.card(A, Battlefield, "Test Marsh Charm");
    let mut s = Script::new(sc.build());
    for right in [false, true] {
        s.activate("Test Crossroads").pay().pass_all();
        choose(&mut s, right);
    }
    attacks(&mut s, A);
    assert_eq!(s.options().len(), 1);
    assert!(s.has(|_, o| matches!(o, OptionDesc::Attack { defender: C, .. })));
}

#[test]
fn cr_800_4_the_next_opponent_becomes_nearest_if_a_seat_is_eliminated() {
    let mut sc = scene(3);
    source(&mut sc, A, 2);
    sc.card(A, Hand, "Test Final Storm");
    let mut s = Script::new(sc.build());
    s.activate("Test Crossroads").pay().pass_all();
    choose(&mut s, false);
    s.cast("Test Final Storm").target_player(B).pass_all();
    attacks(&mut s, A);
    assert_eq!(s.options().len(), 1);
    assert!(s.has(|_, o| matches!(o, OptionDesc::Attack { defender: C, .. })));
}

#[test]
fn refuse_other_durations_and_partial_filters() {
    for (a, b) in [
        ("UntilYourNextTurn", "Permanent"),
        ("Direction$ True", "Direction$ False"),
        (
            "Mode$ CantAttack",
            "Mode$ CantAttack | ValidCard$ Creature.Red",
        ),
        (
            "StaticAbilities$ Ban",
            "StaticAbilities$ Ban | RememberObjects$ Self",
        ),
    ] {
        assert!(!forge_test_blockers(&ROUTE.replace(a, b)).is_empty(), "{b}");
    }
}
