//! D-1427. See docs/rules-notes/d1427-damage-counter-branch.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const RAD: CounterKind = CounterKind::RAD;
const BAT: &str = "Name:Test Cave Bat\nManaCost:2\nTypes:Creature Bat\nPT:2/2\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Check | TriggerDescription$ Text.\n\
 SVar:Check:DB$ Branch | Defined$ TriggeredTarget | BranchConditionSVar$ N | BranchConditionSVarCompare$ EQ0 | TrueSubAbility$ Expose | FalseSubAbility$ Grow\n\
 SVar:N:TriggeredTarget$Counters.RAD\n\
 SVar:Expose:DB$ Radiation | Defined$ TriggeredTarget | Num$ 3\n\
 SVar:Grow:DB$ Proliferate\nOracle:Text.";
const RAY: &str = "Name:Test Cave Beam\nManaCost:0\nTypes:Instant\nA:SP$ Radiation | ValidTgts$ Player | Num$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CLEAN: &str = "Name:Test Cave Wash\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | Defined$ You | CounterType$ RAD | CounterNum$ All | SpellDescription$ Text.\nOracle:Text.";
fn board() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BAT, RAY, CLEAN], &[]),
        1427,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let id = sc.card(A, Battlefield, "Test Cave Bat");
    sc.card(A, Hand, "Test Cave Beam");
    sc.card(B, Hand, "Test Cave Wash");
    (sc, id)
}
fn hit(s: &mut Script, id: ObjectId) {
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    for _ in 0..4 {
        if !s.st.stack.is_empty() {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].facts.player, Some(B));
}
#[test]
fn cr_608_2h_the_damaged_player_and_the_named_kind_are_both_required() {
    for remove in [false, true] {
        let (sc, id) = board();
        let mut st = sc.build();
        st.players[B.index()]
            .counters
            .insert(CounterKind::POISON, 2);
        st.players[C.index()].counters.insert(RAD, 2);
        if remove {
            st.players[B.index()].counters.insert(RAD, 2);
        }
        let mut s = Script::new(st);
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("gets three rad counters if that player has no rad counters")
                && words.contains("proliferate"),
            "{words}"
        );
        hit(&mut s, id);
        if remove {
            s.pass().cast("Test Cave Wash").pass_all();
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(B).counters_of(RAD), 3);
        assert_eq!(s.st.player(B).counters_of(CounterKind::POISON), 2);
        assert_eq!(s.st.player(C).counters_of(RAD), 2);
    }
}
#[test]
fn cr_701_34a_a_counter_added_in_response_changes_the_instruction() {
    let (mut sc, id) = board();
    sc.counters(id, CounterKind::PlusOne, 1);
    let mut st = sc.build();
    st.players[B.index()]
        .counters
        .insert(CounterKind::POISON, 1);
    let mut s = Script::new(st);
    hit(&mut s, id);
    s.cast("Test Cave Beam")
        .target_player(B)
        .pass_all()
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Proliferate, A));
    assert_eq!(s.options().len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0, 1]));
        assert_eq!(g.st.player(B).counters_of(RAD), 2);
        assert_eq!(g.st.player(B).counters_of(CounterKind::POISON), 2);
        assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_800_4i_use_the_last_counter_count_if_the_damaged_player_loses() {
    for was_exposed in [true, false] {
        let (mut sc, id) = board();
        sc.counters(id, CounterKind::PlusOne, 1);
        sc.life(B, 2);
        let mut st = sc.build();
        if was_exposed {
            st.players[B.index()].counters.insert(RAD, 1);
        }
        let mut s = Script::new(st);
        hit(&mut s, id);
        assert!(!s.st.in_game(B));
        s.pass_all();
        if was_exposed {
            assert_eq!(s.kind(), ChoiceKind::Proliferate);
            assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(C).counters_of(RAD), 0);
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
    }
}
#[test]
fn other_defined_subjects_counts_and_invalid_filters_remain_blocked() {
    for bad in [
        BAT.replace("Branch | Defined$ TriggeredTarget", "Branch | Defined$ You"),
        BAT.replace("Counters.RAD", "Counters.P1P1"),
        BAT.replace("TriggeredTarget$Counters", "TriggeredPlayer$Counters"),
        BAT.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
        BAT.replace("Branch | Defined", "Branch | ValidTgts$ Player | Defined"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
