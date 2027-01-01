//! D-2106. Pay a fixed mana price plus the untap symbol.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    events::TapCause,
    mana::ManaType::{Blue, Green, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Reed Bell";
const REED: &str = "Name:Test Reed Bell\nManaCost:1\nTypes:Artifact Creature Plant\nPT:1/2\n\
 A:AB$ Mana | Cost$ 2 Q | Produced$ Any | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Reed Choir\nManaCost:U R\nTypes:Enchantment\nOracle:";
const CUT: &str = "Name:Test Reed Keeper\nManaCost:1\nTypes:Creature Plant\nPT:1/1\n\
 S:Mode$ ReduceCost | Type$ Ability | ValidCard$ Artifact.YouCtrl | AffectedZone$ Battlefield | Amount$ 2 | Description$ Text.\nOracle:Text.";
const CHIME: &str = "Name:Test Chime Listener\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ Untaps | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const STILL: &str = "Name:Test Reed Wax\nManaCost:1\nTypes:Artifact\n\
 A:AB$ GainLife | Cost$ U untapYType<1/Creature.YouCtrl/creature> | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
fn board(reed: &str, n: usize) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[reed, SPELL, CUT, CHIME, STILL], &[]),
        2106,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &vec!["Forest"; n]);
    let id = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Reed Choir");
    (sc, id)
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id))
}
#[test]
fn the_symbol_needs_a_tapped_permanent_and_continuous_control_unless_it_has_haste() {
    for (tapped, sick, haste, ok) in [
        (false, false, false, false),
        (true, true, false, false),
        (true, true, true, true),
        (true, false, false, true),
    ] {
        let reed = if haste {
            REED.replace("Oracle:", "K:Haste\nOracle:")
        } else {
            REED.into()
        };
        let (mut sc, id) = board(&reed, 2);
        if tapped {
            sc.tapped(id);
        }
        if sick {
            sc.sick(id);
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(text.contains("{Q}"), "{text}");
        s.tap("Forest", Green);
        assert!(!offered(&s, id));
        s.tap("Forest", Green);
        assert_eq!(offered(&s, id), ok);
        if ok {
            s.tap(NAME, Red);
            assert!(!s.st.object(id).tapped);
            assert!(s.st.stack.is_empty());
            assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 1);
            assert_eq!(
                s.count(|e| matches!(
                    e,
                    Event::Untapped {
                        cause: TapCause::Cost,
                        ..
                    }
                )),
                1
            );
        }
    }
}
#[test]
fn stun_pays_the_symbol_without_an_untap_then_the_ordinary_trigger_waits_for_priority() {
    let (mut sc, id) = board(REED, 4);
    sc.tapped(id);
    sc.counters(id, CounterKind::STUN, 1);
    sc.card(A, Battlefield, "Test Chime Listener");
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Reed Choir"));
    s.cast("Test Reed Choir")
        .tap("Forest", Green)
        .tap("Forest", Green)
        .tap(NAME, Blue);
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.object(id).counters_of(CounterKind::STUN), 0);
    assert_eq!(s.count(|e| matches!(e, Event::Untapped { .. })), 0);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.tap("Forest", Green).tap("Forest", Green).tap(NAME, Red);
        assert!(!g.st.object(id).tapped);
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 43);
        assert!(g.find(A, Battlefield, "Test Reed Choir").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn a_discount_and_two_abilities_never_double_count_a_single_tapped_status() {
    let reed = REED.replace("Produced$ Any", "Produced$ R").replace(
        "Oracle:",
        "A:AB$ Mana | Cost$ 2 Q | Produced$ U | SpellDescription$ Text.\nOracle:",
    );
    for another in [false, true] {
        let (mut sc, id) = board(&reed, 0);
        sc.card(A, Battlefield, "Test Reed Keeper");
        sc.tapped(id);
        let second = another.then(|| sc.card(A, Battlefield, NAME));
        if let Some(id) = second {
            sc.tapped(id);
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Reed Choir"), another);
        if let Some(other) = second {
            s.cast("Test Reed Choir").pay().pass_all();
            assert!(!s.st.object(id).tapped && !s.st.object(other).tapped);
            assert!(s.find(A, Battlefield, "Test Reed Choir").is_some());
        }
    }
}
#[test]
fn an_outer_untap_payment_retains_a_tapped_creature() {
    for stun in [false, true] {
        let (mut sc, id) = board(REED, 2);
        sc.tapped(id);
        if stun {
            sc.counters(id, CounterKind::STUN, 1);
        }
        let wax = sc.card(A, Battlefield, "Test Reed Wax");
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==wax)),
            stun
        );
        if stun {
            s.activate("Test Reed Wax")
                .pay()
                .pick("creature", |_, o| *o == OptionDesc::Card { card: id })
                .pass_all();
            assert_eq!(s.st.player(A).life, 44);
            assert!(!s.st.object(id).tapped);
        }
    }
}
#[test]
fn unsupported_untap_prices_and_multi_unit_yields_fail_closed() {
    for bad in [
        REED.replace("2 Q", "T Q"),
        REED.replace("2 Q", "X Q"),
        REED.replace("2 Q", "Q"),
        REED.replace("2 Q", "2 Q Q"),
        REED.replace("Produced$ Any", "Produced$ Any | Amount$ 2"),
        REED.replace("2 Q", "2 untapYType<1/Creature.YouCtrl>"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
