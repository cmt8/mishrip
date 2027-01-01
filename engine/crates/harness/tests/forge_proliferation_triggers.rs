//! D-1088. A proliferation is distinct from its counter placements.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Growth Scribe";
const WATCH: &str = "Name:Test Growth Scribe\nManaCost:0\nTypes:Creature Wizard\nPT:1/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Grow | TriggerDescription$ Text.\n\
SVar:Grow:AB$ Proliferate | Cost$ 3 | Amount$ 2\n\
T:Mode$ Proliferate | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.\n\
SVar:Read:DB$ Draw\nOracle:When Test Growth Scribe enters, you may pay {3}. If you do, proliferate twice.\\nWhenever you proliferate, draw a card.";
const DOUBLE: &str = "Name:Test Growth Echo\nManaCost:0\nTypes:Enchantment\n\
R:Event$ Proliferate | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
SVar:More:DB$ ReplaceEffect | VarName$ Num | VarValue$ ReplaceCount$Num/Twice\nOracle:If you would proliferate, proliferate twice instead.";
const TWICE: &str = "Name:Test Growth Mirror\nManaCost:0\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ You | ValidObject$ Permanent.inZoneBattlefield,Player | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceCounter | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
const SIGNAL: &str = "Name:Test Growth Signal\nManaCost:0\nTypes:Instant\nA:SP$ Proliferate | SpellDescription$ Text.\nOracle:Proliferate.";
const RIVAL: &str = "Name:Test Growth Rival\nManaCost:0\nTypes:Enchantment\nT:Mode$ Proliferate | ValidPlayer$ Opponent | TriggerZones$ Battlefield | Execute$ Notice | TriggerDescription$ Text.\nSVar:Notice:DB$ GainLife | LifeAmount$ 3 | Defined$ TriggeredPlayer\nOracle:Whenever an opponent proliferates, that player gains 3 life.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, DOUBLE, TWICE, SIGNAL, RIVAL], &[]),
        1088,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Hand, "Test Growth Signal");
    sc
}
fn draws(g: &Script) -> usize {
    g.count(|e| matches!(e, Event::Drew { player: A, .. }))
}
fn two(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Order(vec![1, 0])).pass_all().pass_all();
    assert_eq!(draws(s), 2);
    assert!(s.st.stack.is_empty());
}

#[test]
fn paying_proliferates_twice_even_without_eligible_choices() {
    for accept in [true, false] {
        let mut sc = board();
        sc.cards(A, Battlefield, &["Plains"; 3]);
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        let id = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("Whenever you proliferate, draw a card"),
            "{text}"
        );
        s.pass_all()
            .pick("pay for two", |_, o| {
                *o == if accept {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            })
            .pay();
        if accept {
            two(&mut s);
        } else {
            assert!(s.st.stack.is_empty());
            assert_eq!(draws(&s), 0);
        }
    }
}
#[test]
fn separate_occurrences_for_a_replaced_action_include_choosing_nobody() {
    let mut sc = board();
    let source = sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Test Growth Echo", "Test Growth Mirror"]);
    sc.card(B, Battlefield, NAME);
    sc.counters(source, CounterKind::PlusOne, 1);
    sc.counters(source, CounterKind::STUN, 1);
    let mut st = sc.build();
    st.players[B.index()]
        .counters
        .insert(CounterKind::POISON, 1);
    let mut s = Script::new(st);
    s.cast("Test Growth Signal").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Proliferate);
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.st.object(source).counters_of(CounterKind::PlusOne), 3);
    assert_eq!(s.st.object(source).counters_of(CounterKind::STUN), 3);
    assert_eq!(s.st.player(B).counters_of(CounterKind::POISON), 3);
    assert_eq!(s.kind(), ChoiceKind::Proliferate);
    assert_eq!(s.st.pending_triggers.len(), 1);
    assert_eq!(draws(&s), 0);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    let offset = s.events.len();
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![]));
        two(g);
    }
    assert_eq!(&s.events[offset..], &replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn opponent_listener_refers_to_the_player_performing_the_action() {
    let mut sc = board();
    sc.card(A, Battlefield, "Test Growth Rival");
    sc.card(B, Battlefield, "Test Growth Rival");
    let mut s = Script::new(sc.build());
    s.cast("Test Growth Signal").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, B);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert_eq!(s.st.player(B).life, 40);
}
#[test]
fn unsupported_zones_counts_and_player_filters_stay_blocked() {
    for card in [
        WATCH.replace("ValidPlayer$ You", "ValidPlayer$ You.Other"),
        WATCH.replace("ValidPlayer$ You", "ValidPlayer$ You | FirstTime$ True"),
        WATCH.replace("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
        WATCH.replace("DB$ Draw", "DB$ Draw | NumCards$ TriggerCount$Amount"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
