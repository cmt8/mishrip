//! D-161. Invented games. See docs/rules-notes/d161-spell-x-in-enters.md.

use card_model::CounterKind;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const REMOVE: &str = "Name:Test Erase\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RAISE: &str = "Name:Test Recovery\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "GainLife | LifeAmount$ X";

fn creature(cost: &str, body: &str) -> String {
    format!(
        "Name:Test Surveyor\nManaCost:{cost}\nTypes:Creature Human\nPT:2/2\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Entry | TriggerDescription$ Text.\n\
        SVar:Entry:DB$ {body}\nSVar:X:Count$xPaid\nOracle:Text."
    )
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(cards, &[]),
        161,
    );
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 8]);
    sc.card(P0, Zone::Hand, "Test Surveyor");
    sc
}

#[test]
fn the_announced_number_is_not_the_total_mana_or_the_permanents_mana_value() {
    for cost in ["X 1", "X X 1"] {
        for x in [0, 1, 3] {
            let sc = scenario(&[&creature(cost, GAIN)]);
            let mut s = Script::new(sc.build());
            let life = s.st.player(P0).life;
            s.cast("Test Surveyor").x(x).pay().pass_all();
            let id = s.find(P0, Zone::Battlefield, "Test Surveyor").unwrap();
            assert_eq!(chars(&s.st, id).mana_value(), 1);
            assert_eq!(s.st.stack.last().unwrap().x, x);
            assert_eq!(s.count(|e| matches!(e, Event::XChosen { .. })), 1);
            s.pass_all();
            assert_eq!(s.st.player(P0).life, life + x as i32);
        }
    }
}

// CR 603.3d. Suspend for the target after the original spell is gone.
// State serialization preserves X. Reanimation is a new entry with X = 0.
#[test]
fn save_on_target_choice_remove_the_source_then_reanimate_it() {
    let mut sc = scenario(&[
        &creature("X", "DealDamage | ValidTgts$ Any | NumDmg$ X"),
        REMOVE,
        RAISE,
    ]);
    sc.cards(P0, Zone::Hand, &["Test Erase", "Test Recovery"]);
    let mut s = Script::new(sc.build());
    let life = s.st.player(P1).life;
    s.cast("Test Surveyor").x(4).pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    let mut copy = Script {
        st: load_json(&save_json(&s.st)).unwrap(),
        next: s.next.clone(),
        events: s.events.clone(),
        answered: s.answered.clone(),
    };
    for game in [&mut s, &mut copy] {
        game.target_player(P1);
        assert_eq!(game.st.stack.last().unwrap().x, 4);
        game.cast("Test Erase")
            .target("Test Surveyor")
            .pass_all()
            .pass_all();
        assert_eq!(game.st.player(P1).life, life - 4);
        game.cast("Test Recovery")
            .target("Test Surveyor")
            .pass_all()
            .target_player(P1);
        assert_eq!(game.st.stack.last().unwrap().x, 0);
        game.pass_all();
        assert_eq!(game.st.player(P1).life, life - 4);
    }
    assert_eq!(s.events, copy.events);
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn the_trigger_keeps_x_when_state_based_actions_remove_its_source() {
    let sc = scenario(&[&creature("X", GAIN).replace("PT:2/2", "PT:0/0")]);
    let mut s = Script::new(sc.build());
    let life = s.st.player(P0).life;
    s.cast("Test Surveyor").x(3).pay().pass_all();
    assert!(s.find(P0, Zone::Graveyard, "Test Surveyor").is_some());
    assert_eq!(s.st.stack.last().unwrap().x, 3);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, life + 3);
}

#[test]
fn copying_the_spell_or_the_trigger_keeps_the_same_choice() {
    for spell in [true, false] {
        let target = if spell {
            "ValidTgts$ Permanent.YouCtrl | TargetType$ Spell"
        } else {
            "TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem"
        };
        let echo = format!(
            "Name:Test Echo\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | {target} | SpellDescription$ Text.\nOracle:Copy it if you control it."
        );
        let mut sc = scenario(&[&creature("X", GAIN), &echo]);
        sc.card(P0, Zone::Battlefield, "Test Echo");
        let mut s = Script::new(sc.build());
        let life = s.st.player(P0).life;
        s.cast("Test Surveyor").x(3).pay();
        if !spell {
            s.pass_all();
        }
        let target = s.st.stack.last().unwrap().id;
        s.activate("Test Echo").target_object(target).pass_all();
        for _ in 0..if spell { 4 } else { 2 } {
            assert_eq!(s.st.stack.last().unwrap().x, 3);
            s.pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(P0).life, life + 6);
        assert_eq!(s.count(|e| matches!(e, Event::XChosen { .. })), 1);
    }
}

#[test]
fn x_in_repeated_exploration_and_a_derived_count() {
    for (ability, expected) in [
        ("Explore | Num$ X", 3),
        (
            "PutCounter | CounterType$ P1P1 | CounterNum$ Half\nSVar:Half:Count$xPaid/HalfUp",
            2,
        ),
    ] {
        let sc = scenario(&[&creature("X", ability)]);
        let mut s = Script::new(sc.build());
        s.cast("Test Surveyor").x(3).pay().pass_all().pass_all();
        let id = s.find(P0, Zone::Battlefield, "Test Surveyor").unwrap();
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), expected);
    }
}

#[test]
fn unrelated_triggers_do_not_get_a_spell_x() {
    let body = creature("X", GAIN);
    for invalid in [
        body.replace("Destination$ Battlefield", "Destination$ Graveyard")
            .replace("Origin$ Any", "Origin$ Battlefield"),
        body.replace("Card.Self", "Creature.Other+YouCtrl"),
        body.replace(
            "ChangesZone | Origin$ Any | Destination$ Battlefield",
            "Attacks",
        ),
        body.replace(
            "ChangesZone | Origin$ Any | Destination$ Battlefield",
            "Taps",
        ),
        body.replace("ManaCost:X", "ManaCost:1"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}

#[test]
fn a_derived_count_does_not_replace_the_announced_x() {
    let text = creature(
        "X",
        "GainLife | LifeAmount$ Half | SubAbility$ Mark\n\
        SVar:Mark:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ X\n\
        SVar:Half:Count$xPaid/HalfUp",
    );
    let sc = scenario(&[&text]);
    let mut s = Script::new(sc.build());
    let life = s.st.player(P0).life;
    s.cast("Test Surveyor").x(3).pay().pass_all().pass_all();
    let id = s.find(P0, Zone::Battlefield, "Test Surveyor").unwrap();
    assert_eq!(s.st.player(P0).life, life + 2);
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 3);
}
