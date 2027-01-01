//! D-153. CR 122.6, 603.2, 603.10 (2026-11-06). Invented scripts.
//! See docs/rules-notes/d153-counter-triggers.md.

use card_model::CounterKind;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const HARE: &str = "Name:Test Glyph Hare\nManaCost:0\nTypes:Creature Rabbit\nPT:3/3\nOracle:";
const GROW: &str = "Name:Test Glyph Grow\nManaCost:0\nTypes:Instant\n\
    A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SHRINK: &str = "Name:Test Glyph Shrink\nManaCost:0\nTypes:Instant\n\
    A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ M1M1 | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Glyph Smash\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Glyph Twin Sun\nManaCost:1\nTypes:Enchantment\n\
    R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Repl | Description$ Text.\n\
    SVar:Repl:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
    SVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const FIRST: &str = "Name:Test Glyph Bell\nManaCost:0\nTypes:Artifact\n\
    T:Mode$ CounterAddedOnce | ValidCard$ Permanent.Other+YouCtrl+inZoneBattlefield | CounterType$ P1P1 | TriggerZones$ Battlefield | FirstTime$ True | Execute$ DBLook | TriggerDescription$ Text.\n\
    SVar:DBLook:DB$ Draw\nOracle:Text.";
const NUMBER: &str = "Name:Test Glyph Ledger\nManaCost:0\nTypes:Artifact\n\
    T:Mode$ CounterAddedOnce | ValidCard$ Creature | CounterType$ P1P1 | ValidSource$ You | TriggerZones$ Battlefield | Execute$ DBGain | TriggerDescription$ Text.\n\
    SVar:DBGain:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggerCount$Amount\nOracle:Text.";

fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![HARE, GROW, SHRINK, KILL, DOUBLE];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        153,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 14);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn until_next_turn(s: &mut Script) {
    for _ in 0..100 {
        if s.st.turn.active == P1
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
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
    panic!("never reached upkeep");
}

fn hits(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,..} if *source==id))
}

fn text(s: &Script, id: ObjectId) -> String {
    card_model::describe::rules_text(s.st.card_def(id)).join(" ")
}

// CR 122.6, 603.2d. "You put" looks at the placer, and "this ability
// triggers only once" at the individual ability. A life gain can start it.
#[test]
fn placement_by_you_on_self_and_once_each_turn() {
    let angel = "Name:Test Glyph Angel\nManaCost:0\nTypes:Creature Angel\nPT:3/3\n\
        T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ DBGrow | TriggerDescription$ Text.\n\
        SVar:DBGrow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\n\
        T:Mode$ CounterAddedOnce | CounterType$ P1P1 | ValidSource$ You | ValidCard$ Card.Self | TriggerZones$ Battlefield | ActivationLimit$ 1 | Execute$ DBDraw | TriggerDescription$ Text.\n\
        SVar:DBDraw:DB$ Draw\nOracle:Text.";
    let gain = "Name:Test Glyph Sip\nManaCost:0\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[angel, gain]);
    let id = sc.card(P0, Zone::Battlefield, "Test Glyph Angel");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Glyph Sip", "Test Glyph Grow", "Test Glyph Grow"],
    );
    sc.card(P1, Zone::Hand, "Test Glyph Grow");
    let mut s = Script::new(sc.build());
    let words = text(&s, id);
    assert!(
        words.contains("you put one or more +1/+1 counters on this creature"),
        "{words}"
    );
    s.pass()
        .cast("Test Glyph Grow")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(hits(&s, id), 0);
    s.cast("Test Glyph Sip").pay().pass_all().pass_all();
    assert_eq!(hits(&s, id), 2);
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 3);
    s.pass_all()
        .cast("Test Glyph Grow")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(hits(&s, id), 2);
    until_next_turn(&mut s);
    s.pass()
        .cast("Test Glyph Grow")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(hits(&s, id), 3);
}

// CR 122.6, 707.10. A replacement changes the amount, then the recipient
// and the source leave while the trigger and a copy are on the stack.
#[test]
fn post_replacement_amount_survives_copy_and_departures() {
    let prism = "Name:Test Glyph Prism\nManaCost:1\nTypes:Artifact\n\
        A:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
    let mut sc = scenario(&[NUMBER, prism]);
    let id = sc.card(P0, Zone::Battlefield, "Test Glyph Hare");
    let source = sc.card(P0, Zone::Battlefield, "Test Glyph Ledger");
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Glyph Twin Sun", "Test Glyph Prism"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Glyph Grow", "Test Glyph Smash", "Test Glyph Smash"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Glyph Grow").target_object(id).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].facts.amount, 4);
    let view = player_view(&s.st, P1);
    assert_eq!(view.stack[0].about, Some(id));
    s.activate("Test Glyph Prism")
        .target_object(view.stack[0].id)
        .pass_all();
    s.cast("Test Glyph Smash")
        .target_object(id)
        .pay()
        .pass_all();
    s.cast("Test Glyph Smash")
        .target_object(source)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all().pass_all();
        assert_eq!(g.st.player(P0).life, 48);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

// CR 603.2c. Two counters apiece on three creatures. One event for
// the group of rabbits, one per recipient, and one per counter.
#[test]
fn per_counter_per_recipient_and_one_per_group() {
    let group = "Name:Test Glyph Group\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ CounterAddedAll | CounterType$ P1P1 | Valid$ Rabbit.Other+YouCtrl | ValidSource$ You | TriggerZones$ Battlefield | Execute$ DBLook | TriggerDescription$ Text.\n\
        SVar:DBLook:DB$ Draw\nOracle:Text.";
    let each = "Name:Test Glyph Each\nManaCost:1\nTypes:Artifact\n\
        T:Mode$ CounterAdded | CounterType$ P1P1 | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ DBLook | TriggerDescription$ Text.\n\
        SVar:DBLook:DB$ Draw\nOracle:Text.";
    let grow = "Name:Test Glyph Rally\nManaCost:0\nTypes:Instant\n\
        A:SP$ PutCounterAll | ValidCards$ Creature | CounterType$ P1P1 | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[group, each, NUMBER, grow]);
    sc.cards(P0, Zone::Battlefield, &["Test Glyph Hare"; 2]);
    sc.card(P1, Zone::Battlefield, "Test Glyph Hare");
    let sources = sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Glyph Group", "Test Glyph Ledger", "Test Glyph Each"],
    );
    sc.card(P0, Zone::Hand, "Test Glyph Rally");
    let mut s = Script::new(sc.build());
    let words = text(&s, sources[0]);
    assert!(
        words.contains("one or more other Rabbits you control"),
        "{words}"
    );
    s.cast("Test Glyph Rally").pay().pass_all();
    assert_eq!(hits(&s, sources[0]), 1);
    assert_eq!(hits(&s, sources[1]), 3);
    assert_eq!(hits(&s, sources[2]), 6);
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order((0..10).collect()));
    for _ in 0..10 {
        s.pass_all();
    }
    assert_eq!(s.st.player(P0).life, 46);
}

// CR 122.6, 603.10. Two permanents enter together and watch each other.
// The entering permanent's controller places its counters, even where
// someone else controlled the spell returning it from the graveyard.
#[test]
fn simultaneous_entries_and_their_first_placements() {
    let watcher = "Name:Test Glyph Watcher\nManaCost:1\nTypes:Creature Scout\nPT:0/0\nK:etbCounter:P1P1:2\n\
        T:Mode$ CounterAddedOnce | CounterType$ P1P1 | ValidCard$ Creature.YouCtrl | ValidSource$ You | TriggerZones$ Battlefield | Execute$ DBLook | TriggerDescription$ Text.\n\
        SVar:DBLook:DB$ Draw\nOracle:Text.";
    let wake = "Name:Test Glyph Wake\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ ChangeZoneAll | ChangeType$ Creature | Origin$ Graveyard | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Return all creature cards from all graveyards to the battlefield under their owners' control.";
    let mut sc = scenario(&[watcher, wake, NUMBER]);
    sc.cards(P1, Zone::Graveyard, &["Test Glyph Watcher"; 2]);
    let source = sc.card(P0, Zone::Battlefield, "Test Glyph Ledger");
    sc.card(P0, Zone::Hand, "Test Glyph Wake");
    let mut s = Script::new(sc.build());
    s.cast("Test Glyph Wake").pay().pass_all();
    assert_eq!(hits(&s, source), 0);
    let view = player_view(&s.st, P0);
    assert_eq!(view.battlefield.len(), 3);
    for o in view.battlefield.iter().filter(|o| o.id != source) {
        assert_eq!(o.controller, P1);
        assert_eq!(o.counters_placed_this_turn, [CounterKind::PlusOne]);
        assert_eq!(hits(&s, o.id), 2);
    }
}

// CR 122.6. The first event is recorded even if the observer arrives
// later. Removing every counter does not undo it. The turn boundary does.
#[test]
fn first_time_survives_canceling_counters_and_a_save() {
    let mut sc = scenario(&[FIRST]);
    let ids = sc.cards(P0, Zone::Battlefield, &["Test Glyph Hare"; 2]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Glyph Grow",
            "Test Glyph Shrink",
            "Test Glyph Bell",
            "Test Glyph Grow",
            "Test Glyph Grow",
        ],
    );
    sc.card(P1, Zone::Hand, "Test Glyph Grow");
    let mut s = Script::new(sc.build());
    s.cast("Test Glyph Grow")
        .target_object(ids[0])
        .pay()
        .pass_all();
    s.cast("Test Glyph Shrink")
        .target_object(ids[0])
        .pay()
        .pass_all();
    assert_eq!(s.st.object(ids[0]).counters_of(CounterKind::PlusOne), 0);
    s.cast("Test Glyph Bell").pay().pass_all();
    let bell = s.find(P0, Zone::Battlefield, "Test Glyph Bell").unwrap();
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Glyph Grow")
            .target_object(ids[0])
            .pay()
            .pass_all();
        assert_eq!(hits(g, bell), 0);
        g.cast("Test Glyph Grow")
            .target_object(ids[1])
            .pay()
            .pass_all();
        assert_eq!(hits(g, bell), 1);
        g.pass_all();
        until_next_turn(g);
        assert!(g.st.counters_placed_this_turn.is_empty());
        g.cast("Test Glyph Grow")
            .target_object(ids[0])
            .pay()
            .pass_all();
        assert_eq!(hits(g, bell), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn ordinal_crossed_even_if_a_larger_batch_goes_past_it() {
    let watcher = "Name:Test Glyph Clock\nManaCost:0\nTypes:Creature Construct\nPT:1/1\nK:etbCounter:P1P1:2\n\
        T:Mode$ CounterAdded | CounterType$ P1P1 | CounterAmount$ EQ3 | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ DBLook | TriggerDescription$ Text.\n\
        SVar:DBLook:DB$ Draw\nOracle:Text.";
    let mut sc = scenario(&[watcher]);
    sc.card(P0, Zone::Battlefield, "Test Glyph Twin Sun");
    sc.cards(P0, Zone::Hand, &["Test Glyph Clock", "Test Glyph Grow"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Glyph Clock").pay().pass_all();
    let id = s.find(P0, Zone::Battlefield, "Test Glyph Clock").unwrap();
    let words = text(&s, id);
    assert!(words.contains("the third +1/+1 counter"), "{words}");
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 4);
    assert_eq!(hits(&s, id), 1);
    s.pass_all()
        .cast("Test Glyph Grow")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(hits(&s, id), 1);
}

// CR 120.3d. The recipient, the player who controlled the departed
// ability source, and the opposing observer are deliberately different.
#[test]
fn wither_damage_from_a_departed_source_uses_its_controller() {
    let source = "Name:Test Glyph Spitter\nManaCost:0\nTypes:Creature Snake\nPT:1/1\nK:Wither\n\
        A:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let ledger = NUMBER.replace("P1P1", "M1M1");
    let mut sc = scenario(&[source, &ledger]);
    let hare = sc.card(P1, Zone::Battlefield, "Test Glyph Hare");
    let mine = sc.card(P0, Zone::Battlefield, "Test Glyph Ledger");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Glyph Ledger");
    sc.card(P0, Zone::Battlefield, "Test Glyph Spitter");
    let mut s = Script::new(sc.build());
    s.activate("Test Glyph Spitter")
        .target_object(hare)
        .pay()
        .pass_all();
    assert_eq!(s.st.object(hare).counters_of(CounterKind::MinusOne), 2);
    assert_eq!(hits(&s, mine), 1);
    assert_eq!(hits(&s, theirs), 0);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 42);
}

// CR 614.16. Even though the original placement is a cost, a counter
// replacement makes the modified placement subject to an effect-only
// doubler. The ability paid for is still waiting to resolve.
#[test]
fn a_cost_modified_by_another_replacement_can_then_be_doubled() {
    let source = "Name:Test Glyph Seed\nManaCost:1\nTypes:Creature Plant\nPT:1/1\n\
        A:AB$ Draw | Cost$ AddCounter<1/P1P1> | SpellDescription$ Text.\nOracle:Text.";
    let any = DOUBLE
        .replace("Twin Sun", "Twin Moon")
        .replace("EffectOnly$ True | ", "");
    for (other, n) in [(false, 1), (true, 4)] {
        let mut sc = scenario(&[source, NUMBER, &any]);
        let id = sc.card(P0, Zone::Battlefield, "Test Glyph Seed");
        sc.cards(
            P0,
            Zone::Battlefield,
            &["Test Glyph Twin Sun", "Test Glyph Ledger"],
        );
        if other {
            sc.card(P0, Zone::Battlefield, "Test Glyph Twin Moon");
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Glyph Seed");
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), n);
        assert_eq!(s.st.stack.last().unwrap().facts.amount, n);
        s.pass_all();
        assert_eq!(s.st.player(P0).life, 40 + n as i32);
    }
}

const ENERGY: &str = "Name:Test Glyph Charge\nManaCost:1\nTypes:Artifact\n\
    T:Mode$ CounterAddedOnce | ValidPlayer$ You | PlayerTurn$ True | CounterType$ ENERGY | TriggerZones$ Battlefield | Execute$ DBGain | TriggerDescription$ Text.\n\
    SVar:DBGain:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggerCount$Amount\nOracle:Text.";

#[test]
fn player_counter_amount_after_replacement_on_your_turn() {
    let twice = "Name:Test Glyph Coil\nManaCost:1\nTypes:Artifact\n\
        R:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ You | ValidCounterType$ ENERGY | ReplaceWith$ Twice | Description$ Text.\n\
        SVar:Twice:DB$ ReplaceCounter | ValidCounterType$ ENERGY | ChooseCounter$ True | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
    let gain = "Name:Test Glyph Spark\nManaCost:0\nTypes:Instant\n\
        A:SP$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[ENERGY, gain, twice]);
    let id = sc.card(P0, Zone::Battlefield, "Test Glyph Charge");
    sc.card(P0, Zone::Battlefield, "Test Glyph Coil");
    sc.cards(P0, Zone::Hand, &["Test Glyph Spark"; 2]);
    sc.card(P1, Zone::Hand, "Test Glyph Spark");
    let mut s = Script::new(sc.build());
    assert!(text(&s, id).contains("you get one or more {E} during your turn"));
    assert_eq!(text(&s, id).matches("during ").count(), 1);
    s.cast("Test Glyph Spark").pay().pass_all();
    assert_eq!(s.st.stack[0].facts.player, Some(P0));
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 44);
    s.pass().cast("Test Glyph Spark").pay().pass_all();
    assert_eq!(hits(&s, id), 1);
    until_next_turn(&mut s);
    s.pass().cast("Test Glyph Spark").pay().pass_all();
    assert_eq!(hits(&s, id), 1);
    assert_eq!(s.st.player(P0).counters_of(CounterKind::ENERGY), 8);
}

#[test]
fn unknown_source_kind_count_scope_and_limits_remain_blocked() {
    for bad in [
        FIRST.replace("FirstTime$ True", "FirstTime$ False"),
        FIRST.replace("FirstTime$ True", "FirstTime$ True | ValidSource$ You"),
        FIRST.replace("FirstTime$ True", "ResolvedLimit$ 1"),
        FIRST.replace("FirstTime$ True", "CounterAmount$ GE1"),
        FIRST.replace("FirstTime$ True", "ValidSource$ Creature"),
        FIRST.replace("CounterType$ P1P1 | ", ""),
        FIRST.replace("P1P1", "ANY"),
        FIRST.replace("inZoneBattlefield", "inZoneGraveyard"),
        FIRST.replace("CounterAddedOnce", "CounterAdded"),
        FIRST.replace("CounterAddedOnce", "CounterAddedAll"),
        FIRST
            .replace("CounterAddedOnce", "CounterAdded")
            .replace("FirstTime$ True", "CounterAmount$ EQ0"),
        NUMBER.replace("ValidSource$ You", "ActivationLimit$ 1"),
        NUMBER.replace("CounterAddedOnce", "CounterAdded"),
        NUMBER.replace("ValidCard$ Creature", "ValidPlayer$ You"),
        ENERGY.replace("PlayerTurn$ True", "PlayerTurn$ False"),
        ENERGY.replace("PlayerTurn$ True", "ValidSource$ You"),
        ENERGY.replace("ENERGY", "P1P1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1903. A single public subject supplies both controller references.
const WATCH: &str = "Name:Test Glyph Witness\nManaCost:0\nTypes:Creature Warlock\nPT:4/4\nT:Mode$ CounterAddedOnce | ValidCard$ Creature.inRealZoneBattlefield | TriggerZones$ Battlefield | CounterType$ M1M1 | Execute$ Check | TriggerDescription$ Text.\nSVar:Check:DB$ Draw | Defined$ You | NumCards$ 1 | ConditionDefined$ TriggeredCardLKICopy | ConditionPresent$ Card.YouCtrl | SubAbility$ Loss\nSVar:Loss:DB$ LoseLife | LifeAmount$ 1 | Defined$ TriggeredCardController | ConditionDefined$ TriggeredCardLKICopy | ConditionPresent$ Card.YouDontCtrl\nOracle:Whenever one or more -1/-1 counters are put on a creature, if you control it, draw a card. Otherwise, its controller loses 1 life.";
const STEAL: &str = "Name:Test Glyph Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn recipient_control_is_checked_once_at_resolution_even_after_a_departure() {
    for (owner, take, kill) in [
        (P0, false, false),
        (P0, false, true),
        (P1, false, false),
        (P1, false, true),
        (P1, true, false),
        (P1, true, true),
    ] {
        let mut sc = scenario(&[WATCH, STEAL]);
        let observer = sc.card(P0, Zone::Battlefield, "Test Glyph Witness");
        let id = sc.card(owner, Zone::Battlefield, "Test Glyph Hare");
        sc.cards(
            P0,
            Zone::Hand,
            &["Test Glyph Shrink", "Test Glyph Borrow", "Test Glyph Smash"],
        );
        let mut s = Script::new(sc.build());
        let rules = text(&s, observer);
        assert!(
            rules.contains("if you control that permanent")
                && rules.contains("its controller loses 1 life"),
            "{rules}"
        );
        s.cast("Test Glyph Shrink").target_object(id).pass_all();
        assert_eq!(hits(&s, observer), 1);
        if take {
            s.cast("Test Glyph Borrow").target_object(id).pass_all();
        }
        if kill {
            s.cast("Test Glyph Smash").target_object(id).pass_all();
        }
        assert_eq!(s.st.stack.len(), 1);
        let mine = owner == P0 || take;
        let hand = s.st.zones.hands[0].len();
        let mut resumed = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut resumed] {
            g.pass_all();
            assert_eq!(g.st.zones.hands[0].len(), hand + usize::from(mine));
            assert_eq!(g.st.player(P1).life, if mine { 40 } else { 39 });
            assert_eq!(g.st.player(P0).life, 40);
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), resumed.st.state_hash());
    }
}
#[test]
fn recipient_can_die_before_the_ability_is_stacked() {
    let mut sc = scenario(&[WATCH]);
    let observer = sc.card(P0, Zone::Battlefield, "Test Glyph Witness");
    let victim = sc.card(P1, Zone::Battlefield, "Test Glyph Hare");
    sc.cards(P0, Zone::Hand, &["Test Glyph Shrink"; 2]);
    let mut s = Script::new(sc.build());
    for _ in 0..2 {
        s.cast("Test Glyph Shrink").target_object(victim).pass_all();
    }
    assert_eq!(hits(&s, observer), 2);
    assert!(!s.st.zones.battlefield.contains(&victim));
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P1).life, 38);
}
#[test]
fn reject_other_recipient_or_branch_tests() {
    for bad in [
        WATCH.replace("inRealZoneBattlefield", "inRealZoneExile"),
        WATCH.replace("Card.YouDontCtrl", "Card.YouCtrl"),
        WATCH.replace("TriggeredCardController", "You"),
        WATCH
            .replace("CounterAddedOnce", "CounterAddedAll")
            .replace("ValidCard$", "Valid$"),
        WATCH.replace(
            "TriggeredCardLKICopy | ConditionPresent$ Card.YouDontCtrl",
            "Self | ConditionPresent$ Card.YouDontCtrl",
        ),
        WATCH.replace("LifeAmount$ 1", "LifeAmount$ 1 | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_check_on_the_source_stays_distinct_from_the_counter_recipient() {
    let other = WATCH
        .replace(
            "ConditionDefined$ TriggeredCardLKICopy",
            "ConditionDefined$ Self",
        )
        .replace("if you control it", "if you control this permanent");
    let mut sc = scenario(&[&other]);
    sc.card(P0, Zone::Battlefield, "Test Glyph Witness");
    let victim = sc.card(P1, Zone::Battlefield, "Test Glyph Hare");
    sc.card(P0, Zone::Hand, "Test Glyph Shrink");
    let mut s = Script::new(sc.build());
    s.cast("Test Glyph Shrink")
        .target_object(victim)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(P1).life, 40);
    assert_eq!(s.st.zones.hands[0].len(), 1);
}
