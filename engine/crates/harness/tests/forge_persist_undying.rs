//! D-160. CR 702.79, 702.93, 603.10a, 704.8 (2026-11-06). Invented scripts.
//! See docs/rules-notes/d160-persist-undying.md.

use card_model::CounterKind::{MinusOne, PlusOne};
use engine_core::layers::controller_of;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const BEAR: &str =
    "Name:Test Moss Bear\nManaCost:0\nTypes:Creature Bear\nPT:3/3\nK:Persist\nOracle:Persist";
const FOX: &str =
    "Name:Test Moss Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nK:Undying\nOracle:Undying";
const KILL: &str = "Name:Test Moss Smash\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Moss Storm\nManaCost:0\nTypes:Instant\n\
    A:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SHRINK: &str = "Name:Test Moss Frost\nManaCost:0\nTypes:Instant\n\
    A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ M1M1 | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Moss Bloom\nManaCost:0\nTypes:Instant\n\
    A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GRANT: &str = "Name:Test Moss Decay\nManaCost:0\nTypes:Instant\n\
    A:SP$ Pump | ValidTgts$ Creature | KW$ Persist | SpellDescription$ Text.\nOracle:Text.";

fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![BEAR, FOX, KILL, SWEEP, SHRINK, GROW, GRANT];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        160,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 14);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn hits(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,..} if *source==id))
}

fn kill(s: &mut Script, id: ObjectId) {
    s.cast("Test Moss Smash").target_object(id).pay().pass_all();
}

#[test]
fn returns_with_the_right_counter_then_stays_dead() {
    for (name, kind, label) in [
        ("Test Moss Bear", MinusOne, "-1/-1"),
        ("Test Moss Fox", PlusOne, "+1/+1"),
    ] {
        let mut sc = scenario(&[]);
        let old = sc.card(P0, Zone::Battlefield, name);
        sc.cards(P0, Zone::Hand, &["Test Moss Smash"; 2]);
        let mut s = Script::new(sc.build());
        let words = card_model::describe::rules_text(s.st.card_def(old)).join(" ");
        assert!(
            words.contains(&format!("dies, if it had no {label} counters on it")),
            "{words}"
        );
        assert!(
            words.contains(&format!(
                "under its owner's control with a {label} counter on it"
            )),
            "{words}"
        );
        kill(&mut s, old);
        assert_eq!(hits(&s, old), 1);
        let grave = s.find(P0, Zone::Graveyard, name).unwrap();
        assert_eq!(s.st.stack[0].facts.moved, Some(grave));
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            let new = g.find(P0, Zone::Battlefield, name).unwrap();
            assert_ne!(old, new);
            assert_eq!(g.st.object(new).counters_of(kind), 1);
            assert!(g.st.object(new).summoning_sick);
            kill(g, new);
            assert_eq!(hits(g, new), 0);
            assert!(g.st.stack.is_empty());
            assert!(g.find(P0, Zone::Graveyard, name).is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

// CR 704.5q, 704.8. A 1/1 with a +1/+1 counter gets two -1/-1 counters.
// The simultaneous death and cancellation use the snapshot with both.
#[test]
fn lethal_opposite_counters_do_not_erase_last_known_information() {
    let mut sc = scenario(&[]);
    let fox = sc.card(P0, Zone::Battlefield, "Test Moss Fox");
    sc.counters(fox, PlusOne, 1);
    sc.cards(P0, Zone::Hand, &["Test Moss Decay", "Test Moss Frost"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Moss Decay")
        .target_object(fox)
        .pay()
        .pass_all();
    s.cast("Test Moss Frost")
        .target_object(fox)
        .pay()
        .pass_all();
    assert_eq!(hits(&s, fox), 0);
    assert!(s.st.stack.is_empty());
    assert!(s.find(P0, Zone::Graveyard, "Test Moss Fox").is_some());
}

// CR 704.5q. Counters that already canceled are absent on a later death.
#[test]
fn a_survivor_can_trigger_again_after_cancellation() {
    let mut sc = scenario(&[]);
    let id = sc.card(P0, Zone::Battlefield, "Test Moss Bear");
    sc.counters(id, MinusOne, 1);
    sc.cards(P0, Zone::Hand, &["Test Moss Bloom", "Test Moss Smash"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Moss Bloom").target_object(id).pay().pass_all();
    for kind in [PlusOne, MinusOne] {
        assert_eq!(s.st.object(id).counters_of(kind), 0);
    }
    kill(&mut s, id);
    assert_eq!(hits(&s, id), 1);
    s.pass_all();
    let new = s.find(P0, Zone::Battlefield, "Test Moss Bear").unwrap();
    assert_eq!(s.st.object(new).counters_of(MinusOne), 1);
}

// CR 113.2c, 400.7e. A temporary grant and a printed instance
// are separate abilities. Only the first to resolve can use the card.
#[test]
fn both_keywords_trigger_and_the_player_can_choose_either_return() {
    let grant = GRANT
        .replace("Moss Decay", "Moss Surge")
        .replace("Persist", "Undying");
    let mut returns = Vec::new();
    for order in [vec![0, 1], vec![1, 0]] {
        let mut sc = scenario(&[&grant]);
        let old = sc.card(P0, Zone::Battlefield, "Test Moss Bear");
        sc.cards(P0, Zone::Hand, &["Test Moss Surge", "Test Moss Smash"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Moss Surge")
            .target_object(old)
            .pay()
            .pass_all();
        kill(&mut s, old);
        assert_eq!(hits(&s, old), 2);
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order(order));
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        let new = s.find(P0, Zone::Battlefield, "Test Moss Bear").unwrap();
        let o = s.st.object(new);
        assert_eq!(o.counters_of(PlusOne) + o.counters_of(MinusOne), 1);
        returns.push(o.counters_of(PlusOne));
        s.pass_all();
        assert_eq!(s.find(P0, Zone::Battlefield, "Test Moss Bear"), Some(new));
        assert_eq!(
            s.st.object(new).counters_of(PlusOne),
            *returns.last().unwrap()
        );
    }
    returns.sort();
    assert_eq!(returns, [0, 1]);
}

// CR 603.10a. Both creatures die in one batch. The grant still existed
// at that time and is gone after the recipient returns.
#[test]
fn simultaneous_loss_of_the_static_grant_and_the_recipient() {
    let lord = "Name:Test Moss Oak\nManaCost:0\nTypes:Creature Treefolk\nPT:3/3\n\
        S:Mode$ Continuous | AffectedZone$ Battlefield | Affected$ Creature.nonHuman+Other+YouCtrl | AddPower$ 1 | AddToughness$ 1 | AddKeyword$ Undying | Description$ Text.\nOracle:Text.";
    let elf = "Name:Test Moss Elf\nManaCost:0\nTypes:Creature Elf\nPT:2/2\nOracle:";
    let mut sc = scenario(&[lord, elf]);
    let source = sc.card(P0, Zone::Battlefield, "Test Moss Oak");
    let bearer = sc.card(P0, Zone::Battlefield, "Test Moss Elf");
    let foe = sc.card(P1, Zone::Battlefield, "Test Moss Elf");
    sc.card(P0, Zone::Hand, "Test Moss Storm");
    let mut s = Script::new(sc.build());
    s.cast("Test Moss Storm")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    assert_eq!(hits(&s, source), 0);
    assert_eq!(hits(&s, bearer), 1);
    assert_eq!(hits(&s, foe), 0);
    s.pass_all();
    let new = s.find(P0, Zone::Battlefield, "Test Moss Elf").unwrap();
    assert_eq!(s.st.object(new).counters_of(PlusOne), 1);
    assert!(s.find(P1, Zone::Graveyard, "Test Moss Elf").is_some());
}

// CR 603.3a, 702.93a, 122.6a. The controller of the triggered ability
// differs from the controller of the returned permanent. An entry
// replacement and a counter trigger belong to the latter player.
#[test]
fn stolen_cards_return_under_their_owners_control() {
    let steal = "Name:Test Moss Theft\nManaCost:0\nTypes:Instant\n\
        A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let double = "Name:Test Moss Mirror\nManaCost:1\nTypes:Enchantment\n\
        R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Repl | Description$ Text.\n\
        SVar:Repl:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
        SVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
    let watch = "Name:Test Moss Teller\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ CounterAddedOnce | CounterType$ P1P1 | ValidCard$ Creature.YouCtrl | ValidSource$ You | TriggerZones$ Battlefield | Execute$ DBLook | TriggerDescription$ Text.\n\
        SVar:DBLook:DB$ Draw\nOracle:Text.";
    let mut sc = scenario(&[steal, double, watch]);
    let old = sc.card(P1, Zone::Battlefield, "Test Moss Fox");
    let source = sc.card(P1, Zone::Battlefield, "Test Moss Teller");
    sc.card(P1, Zone::Battlefield, "Test Moss Mirror");
    sc.cards(P0, Zone::Hand, &["Test Moss Theft", "Test Moss Smash"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Moss Theft")
        .target_object(old)
        .pay()
        .pass_all();
    assert_eq!(controller_of(&s.st, old), P0);
    kill(&mut s, old);
    assert_eq!(s.st.stack[0].controller, P0);
    s.pass_all();
    let new = s.find(P1, Zone::Battlefield, "Test Moss Fox").unwrap();
    assert_eq!(controller_of(&s.st, new), P1);
    assert_eq!(s.st.object(new).counters_of(PlusOne), 2);
    assert_eq!(hits(&s, source), 1);
    assert_eq!(s.st.stack[0].facts.amount, 2);
}

// CR 400.7, 707.10. Copy the trigger. Its copy returns the card,
// which dies again before the original resolves. The new graveyard
// object has the same owner and name but is not the original object.
#[test]
fn copied_trigger_cannot_return_the_same_card_a_second_time() {
    let prism = "Name:Test Moss Prism\nManaCost:1\nTypes:Artifact\n\
        A:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
    let mut sc = scenario(&[prism]);
    let old = sc.card(P0, Zone::Battlefield, "Test Moss Fox");
    sc.card(P0, Zone::Battlefield, "Test Moss Prism");
    sc.cards(P0, Zone::Hand, &["Test Moss Smash"; 2]);
    let mut s = Script::new(sc.build());
    kill(&mut s, old);
    let first = s.st.stack[0].facts.moved.unwrap();
    let trigger = s.st.stack[0].id;
    s.activate("Test Moss Prism")
        .target_object(trigger)
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack[1].facts.moved, Some(first));
    s.pass_all();
    let new = s.find(P0, Zone::Battlefield, "Test Moss Fox").unwrap();
    kill(&mut s, new);
    let second = s.find(P0, Zone::Graveyard, "Test Moss Fox").unwrap();
    assert_ne!(first, second);
    s.pass_all();
    assert_eq!(s.find(P0, Zone::Graveyard, "Test Moss Fox"), Some(second));
}

#[test]
fn the_command_zone_is_not_the_original_graveyard() {
    let mut sc = scenario(&[]);
    let old = sc.commander(P0, Zone::Battlefield, "Test Moss Bear");
    sc.card(P0, Zone::Hand, "Test Moss Smash");
    let mut s = Script::new(sc.build());
    kill(&mut s, old);
    assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
    s.pick("return", |_, o| *o == OptionDesc::Accept);
    assert_eq!(hits(&s, old), 1);
    s.pass_all();
    assert!(s.find(P0, Zone::Command, "Test Moss Bear").is_some());
    assert!(s.find(P0, Zone::Battlefield, "Test Moss Bear").is_none());
}

const CHECK: &str = "Name:Test Moss Guide\nManaCost:1\nTypes:Creature Elf\nPT:2/2\n\
    T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self+counters_GE1_P1P1,Creature.Other+YouCtrl+counters_GE1_P1P1 | Execute$ DBGain | TriggerDescription$ Text.\n\
    SVar:DBGain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";

#[test]
fn explicit_shared_test_uses_the_counters_each_creature_had() {
    let plain = "Name:Test Moss Paw\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";
    let mut sc = scenario(&[CHECK, plain]);
    let guide = sc.card(P0, Zone::Battlefield, "Test Moss Guide");
    let mine = sc.card(P0, Zone::Battlefield, "Test Moss Paw");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Moss Paw");
    sc.card(P0, Zone::Battlefield, "Test Moss Paw");
    for id in [guide, mine, theirs] {
        sc.counters(id, PlusOne, 1);
    }
    sc.card(P0, Zone::Hand, "Test Moss Storm");
    let mut s = Script::new(sc.build());
    s.cast("Test Moss Storm")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    while s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    assert_eq!(hits(&s, guide), 2);
    for id in [guide, mine] {
        assert!(s.st.stack.iter().any(|a| a.subject == Some(id)));
    }
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P0).life, 44);
}

#[test]
fn tokens_trigger_but_cannot_return() {
    let make = "Name:Test Moss Kit\nManaCost:0\nTypes:Instant\n\
        A:SP$ Token | TokenScript$ g_2_2_test_kit | SpellDescription$ Text.\nOracle:Text.";
    let token = (
        "g_2_2_test_kit",
        "Name:Test Kit Token\nManaCost:no cost\nColors:green\nTypes:Creature Cat\nPT:2/2\nOracle:Text.",
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KILL, GRANT, make], &[token]),
        160,
    );
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Moss Kit", "Test Moss Decay", "Test Moss Smash"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Moss Kit").pay().pass_all();
    let kit = s.st.zones.battlefield[0];
    s.cast("Test Moss Decay")
        .target_object(kit)
        .pay()
        .pass_all();
    kill(&mut s, kit);
    assert_eq!(hits(&s, kit), 1);
    s.pass_all();
    assert!(s.st.zones.battlefield.is_empty());
}

#[test]
fn unsupported_death_conditions_and_keyword_variants_are_rejected() {
    for bad in [
        BEAR.replace("K:Persist", "K:Persist:2"),
        GRANT.replace("KW$ Persist", "KW$ Undying:1"),
        CHECK.replace("Self+counters_GE1_P1P1", "Self+counters_EQ0_M1M1"),
        CHECK.replace("Other+YouCtrl+counters_GE1_P1P1", "Other+YouCtrl"),
        CHECK.replace("counters_GE1_P1P1", "counters_NE1_P1P1"),
        CHECK.replace("counters_GE1_P1P1", "counters_GE1_P1P1+tapped"),
        CHECK.replace("Destination$ Graveyard", "Destination$ Exile"),
        CHECK.replace("Origin$ Battlefield", "Origin$ Any"),
        CHECK.replace("Execute$ DBGain", "Secondary$ True | Execute$ DBGain"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
