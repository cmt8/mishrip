//! D-678. Radiation. See docs/rules-notes/d678-radiation.md.
use card_model::{AbilityId, CardDefId, CounterKind};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response, events::StackExit, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RAD: CounterKind = CounterKind::RAD;
const CLOUD: &str = "Name:Test Distant Cloud\nManaCost:0\nTypes:Instant\nA:SP$ Radiation | Defined$ Player | Num$ 2 | SpellDescription$ Text.\nOracle:Each player gets two rad counters.";
const RAY: &str = "Name:Test Distant Ray\nManaCost:0\nTypes:Instant\nA:SP$ Radiation | ValidTgts$ Player | Num$ 1 | SpellDescription$ Text.\nOracle:Target player gets a rad counter.";
const CURE: &str = "Name:Test Distant Cure\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | Defined$ You | CounterType$ RAD | CounterNum$ All | SpellDescription$ Text.\nOracle:Remove all rad counters from yourself.";
const ASH: &str = "Name:Test Vanishing Dust\nManaCost:1\nTypes:Artifact\nR:Event$ Moved | Destination$ Graveyard | ValidCard$ Card.Self | ReplaceWith$ Instead | Description$ Text.\nSVar:Instead:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:If this artifact would be put into a graveyard from anywhere, exile it instead.";
const MORE: &str = "Name:Test Bad Weather\nManaCost:1\nTypes:Enchantment\nR:Event$ Mill | ActiveZones$ Battlefield | ValidPlayer$ Player.Opponent | ReplaceWith$ Extra | Description$ Text.\nSVar:Extra:DB$ ReplaceEffect | VarName$ Number | VarValue$ X\nSVar:X:ReplaceCount$Number/Twice\nOracle:Text.";
const DOUBLE: &str = "Name:Test Distant Beacon\nManaCost:1\nTypes:Artifact\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ValidCounterType$ RAD | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceCounter | ValidCounterType$ RAD | Amount$ ReplaceCount$CounterNum/Twice\nOracle:If an opponent would get one or more rad counters, they get twice that many instead.";
fn setup(top: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CLOUD, RAY, CURE, ASH, MORE, DOUBLE], &[]),
        678,
    );
    sc.turn(A, Step::Draw);
    sc.library(B, "Island", 5);
    sc.cards(A, Library, top);
    sc.cards(
        A,
        Hand,
        &[
            "Test Distant Cloud",
            "Test Distant Ray",
            "Test Distant Cure",
        ],
    );
    sc
}
fn start(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast("Test Distant Cloud").pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(B).counters_of(RAD), 2);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
    let v = player_view(&s.st, B);
    assert_eq!(v.stack[0].ability, Some(AbilityId::RADIATION));
    assert_eq!(v.stack[0].card, CardDefId::RADIATION);
    assert_eq!(v.stack[0].ability_of, None);
    assert!(!s.st.objects.contains_key(&ObjectId::NO_SOURCE));
    s
}
fn finish(s: &mut Script) {
    s.pass_all();
    if s.kind() == ChoiceKind::OrderGraveyard {
        assert_eq!(s.who(), A);
        s.respond(Response::Order((0..s.options().len()).rev().collect()));
    }
    assert!(s.st.stack.is_empty());
}
#[test]
fn one_sourceless_trigger_only_for_the_active_player_counts_nonlands_and_replays() {
    let mut s = start(setup(&["Forest", "Test Distant Cloud", "Island"]));
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        finish(g);
        assert_eq!(g.st.zones.libraries[0].len(), 1);
        assert_eq!(g.st.player(A).counters_of(RAD), 1);
        assert_eq!(g.st.player(A).life, 39);
        assert_eq!(g.st.player(B).counters_of(RAD), 2);
        assert_eq!(g.st.player(B).life, 40);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn resolution_rereads_rad_and_checks_the_intervening_condition() {
    for clear in [true, false] {
        let mut s = start(setup(&["Test Distant Ray", "Forest", "Island"]));
        if clear {
            s.cast("Test Distant Cure");
        } else {
            s.cast("Test Distant Ray").target_player(A);
        }
        s.pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        finish(&mut s);
        assert_eq!(s.st.zones.libraries[0].len(), if clear { 3 } else { 0 });
        assert_eq!(s.st.player(A).counters_of(RAD), if clear { 0 } else { 2 });
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::AbilityRemoved {
                    reason: StackExit::ConditionFalse,
                    ..
                }
            )),
            usize::from(clear)
        );
    }
}
#[test]
fn a_replacement_can_exile_a_milled_card_and_a_short_library_does_not_lose() {
    let mut s = start(setup(&["Test Vanishing Dust"]));
    finish(&mut s);
    assert!(s.find(A, Exile, "Test Vanishing Dust").is_some());
    assert_eq!(s.st.player(A).life, 39);
    assert_eq!(s.st.player(A).counters_of(RAD), 1);
    assert!(s.st.in_game(A));
}
#[test]
fn mill_and_counter_doubling_apply_independently() {
    for counters in [false, true] {
        let mut sc = setup(&["Test Distant Ray"; 5]);
        sc.card(
            B,
            Battlefield,
            if counters {
                "Test Distant Beacon"
            } else {
                "Test Bad Weather"
            },
        );
        let mut s = start(sc);
        assert_eq!(
            s.st.player(A).counters_of(RAD),
            if counters { 4 } else { 2 }
        );
        finish(&mut s);
        assert_eq!(s.st.zones.libraries[0].len(), 1);
        assert_eq!(s.st.player(A).life, 36);
        assert_eq!(s.st.player(A).counters_of(RAD), 0);
    }
}
#[test]
fn gaining_rad_during_the_main_phase_is_too_late_and_the_wrong_recipient_is_rejected() {
    let mut s = Script::new(setup(&["Forest"; 3]).build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    assert!(s.st.stack.is_empty());
    s.cast("Test Distant Ray").target_player(A).pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).counters_of(RAD), 1);
    for bad in [
        RAY.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        RAY.replace("Num$ 1", "Num$ BadAmount"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn doubling_a_stat_reduction_does_not_double_the_paid_x_for_rad() {
    let pulse = "Name:Test Distant Pulse\nManaCost:X B\nTypes:Sorcery\n\
     A:SP$ PumpAll | ValidCards$ Creature | NumAtt$ -Y | NumDef$ -Y | SubAbility$ Emit | SpellDescription$ Text.\n\
     SVar:Emit:DB$ Radiation | Defined$ Player | Num$ X\n\
     SVar:X:Count$xPaid\nSVar:Y:SVar$X/Twice\nOracle:Text.";
    let kite = "Name:Test Distant Kite\nManaCost:5\nTypes:Creature Bird\nPT:4/5\nOracle:";
    for x in [0, 1, 2] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[pulse, kite], &[]),
            678,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 3);
        }
        sc.cards(A, Battlefield, &["Swamp"; 3]);
        let id = sc.card(B, Battlefield, "Test Distant Kite");
        sc.card(A, Hand, "Test Distant Pulse");
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(
            s.st.card_def(s.find(A, Hand, "Test Distant Pulse").unwrap()),
        )
        .join(" ");
        assert!(
            text.contains("twice -X/-X until end of turn")
                && text.contains("each player gets X rad counters"),
            "{text}"
        );
        s.cast("Test Distant Pulse").x(x).pay().pass_all();
        let c = engine_core::layers::chars(&s.st, id);
        assert_eq!(
            (c.power, c.toughness),
            (Some(4 - 2 * x as i32), Some(5 - 2 * x as i32))
        );
        for p in [A, B] {
            assert_eq!(s.st.player(p).counters_of(RAD), x);
        }
    }
}
