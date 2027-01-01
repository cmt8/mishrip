//! D-112: triggers on batches of zone changes ("whenever one or more …", Forge's
//! `ChangesZoneAll`), "this ability triggers only once each turn" (`ActivationLimit$ 1`), and
//! one printed ability written as several trigger lines (`Secondary$`). Invented cards in
//! Forge's script format, compiled the way real ones are, then played.
//! Rules text: docs/rules-notes/d112-zone-change-triggers.md.

use engine_core::events::Event;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const TOKENS: [(&str, &str); 1] = [(
    "g_1_1_test_squirrel",
    "Name:Test Squirrel Token\nManaCost:no cost\nTypes:Creature Squirrel\nPT:1/1\nOracle:Text.",
)];

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    // (The Oracle guard compares "whenever one or more … die/enter/leave" with the card's
    // text: a card with such a trigger says so.)
    let oracle = if body.contains("T:Mode$ ChangesZoneAll") {
        "Whenever one or more things enter or leave, do it."
    } else {
        "Text."
    };
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

fn bear() -> String {
    card("Test Grizzly", "1 G", "Creature Bear", "PT:2/2")
}

fn sorcery(name: &str, body: &str) -> String {
    card(
        name,
        "W",
        "Sorcery",
        &format!("A:SP$ {body} | SpellDescription$ Text."),
    )
}

/// "Destroy all creatures."
fn wreck() -> String {
    sorcery("Test Wreck", "DestroyAll | ValidCards$ Creature")
}

/// "Destroy target creature. Destroy all creatures you control." —
/// two instructions, two events (CR 608.2e).
fn double_doom() -> String {
    card(
        "Test Double Doom",
        "W",
        "Sorcery",
        "A:SP$ Destroy | ValidTgts$ Creature | TgtPrompt$ Text | SubAbility$ DBAll | SpellDescription$ Text.\n\
         SVar:DBAll:DB$ DestroyAll | ValidCards$ Creature.YouCtrl",
    )
}

/// "All creatures get -3/-3 until end of turn." — they die together to a state-based action.
fn wither() -> String {
    sorcery(
        "Test Withering",
        "PumpAll | ValidCards$ Creature | NumAtt$ -3 | NumDef$ -3",
    )
}

/// An enchantment: "Whenever <when>, you gain 1 life."
fn watcher(name: &str, when: &str) -> String {
    card(
        name,
        "W",
        "Enchantment",
        &format!(
            "T:Mode$ {when} | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
             SVar:TrigGain:DB$ GainLife | LifeAmount$ 1"
        ),
    )
}

/// "Whenever one or more creatures die, you gain 1 life."
fn vigil() -> String {
    watcher(
        "Test Vigil",
        "ChangesZoneAll | ValidCards$ Creature | Origin$ Battlefield | Destination$ Graveyard",
    )
}

/// "Whenever a creature dies, you gain 1 life."
fn mourning() -> String {
    watcher(
        "Test Mourning",
        "ChangesZone | ValidCard$ Creature | Origin$ Battlefield | Destination$ Graveyard",
    )
}

fn scenario(cards: &[String]) -> Scenario {
    let all: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&all, &TOKENS),
        112,
    );
    for p in [P0, P1] {
        sc.library(p, "Plains", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Plains"; 8]);
    sc
}

fn settle(s: &mut Script) {
    for _ in 0..40 {
        while let Primitive::Allocate { total, per_max, .. } = s.decision().prim.clone() {
            let mut left = total;
            let mut v = vec![0; per_max.len()];
            for (i, m) in per_max.iter().enumerate() {
                v[i] = left.min(*m);
                left -= v[i];
            }
            s.respond(Response::Allocate(v));
        }
        if s.decision().kind != engine_core::ChoiceKind::Priority {
            let r = match s.decision().prim.clone() {
                Primitive::PickN { min, .. } => Response::Pick((0..min.max(1)).collect()),
                Primitive::PickNumber { min, .. } => Response::Number(min),
                Primitive::Allocate { per_min, .. } => Response::Allocate(per_min),
                Primitive::Order => Response::Order((0..s.options().len()).collect()),
            };
            s.respond(r);
            continue;
        }
        if s.st.stack.is_empty() {
            return;
        }
        s.pass_all();
    }
    panic!("the stack did not empty: {:?}", s.decision());
}

fn life(s: &Script, p: PlayerId) -> i32 {
    s.st.players[p.0 as usize].life
}

fn named(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| chars(&s.st, id).name == name)
        .collect()
}

/// How many times an ability of a permanent named `name` triggered so far.
fn triggered(s: &Script, name: &str) -> usize {
    s.events
        .iter()
        .filter(|e| {
            matches!(e, Event::Triggered { ability, .. }
            if s.st.catalog.get(ability.card).name == name)
        })
        .count()
}

// CR 603.2c (2026-11-06): "whenever one or more creatures die" has one trigger event for
// the event that destroys them all; "whenever a creature dies" triggers once for each
// creature (603.2c's example).
#[test]
fn one_or_more_triggers_once_for_one_event_and_a_per_object_trigger_once_for_each() {
    let mut sc = scenario(&[wreck(), vigil(), mourning(), bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Vigil", "Test Mourning"]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    sc.cards(P1, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Wreck"]);
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Wreck").pay();
    settle(&mut s);
    assert!(named(&s, "Test Grizzly").is_empty());
    assert_eq!(triggered(&s, "Test Vigil"), 1, "one event");
    assert_eq!(triggered(&s, "Test Mourning"), 3, "three creatures");
    assert_eq!(life(&s, P0), before + 4);
}

// CR 608.2e: two instructions of one resolution are two actions, processed one after the
// other — two events, so "one or more" triggers twice.
#[test]
fn two_instructions_of_one_spell_are_two_events() {
    let mut sc = scenario(&[double_doom(), vigil(), bear()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Vigil", "Test Grizzly", "Test Grizzly"],
    );
    sc.cards(P1, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Double Doom"]);
    let mut s = Script::new(sc.build());
    let theirs = named(&s, "Test Grizzly")
        .into_iter()
        .find(|&id| s.st.object(id).controller == P1)
        .unwrap();
    s.cast("Test Double Doom").target_object(theirs).pay();
    settle(&mut s);
    assert!(named(&s, "Test Grizzly").is_empty());
    assert_eq!(
        triggered(&s, "Test Vigil"),
        2,
        "the targeted creature, then my two together"
    );
}

// CR 704.3: all state-based actions of one check are performed "simultaneously as a single
// event": creatures that die of having 0 toughness together trigger "one or more" once.
#[test]
fn creatures_dying_to_one_state_based_check_are_one_event() {
    let mut sc = scenario(&[wither(), vigil(), mourning(), bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Vigil", "Test Mourning"]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    sc.cards(P1, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Withering"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Withering").pay();
    settle(&mut s);
    assert!(named(&s, "Test Grizzly").is_empty());
    assert_eq!(triggered(&s, "Test Vigil"), 1);
    assert_eq!(triggered(&s, "Test Mourning"), 3);
}

// CR 510.2, 704.3: creatures dealt lethal combat damage at the same time die in the same
// state-based check: one event.
#[test]
fn creatures_killed_by_combat_damage_die_together() {
    let mut sc = scenario(&[vigil(), bear()]);
    sc.cards(P1, Zone::Battlefield, &["Test Vigil"]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    sc.cards(P1, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    sc.turn(P0, Step::BeginningOfCombat);
    let mut s = Script::new(sc.build());
    let attackers: Vec<ObjectId> = named(&s, "Test Grizzly")
        .into_iter()
        .filter(|&id| s.st.object(id).controller == P0)
        .collect();
    let blockers: Vec<ObjectId> = named(&s, "Test Grizzly")
        .into_iter()
        .filter(|&id| s.st.object(id).controller == P1)
        .collect();
    // To the declaration of attackers; attack with both; block each with one.
    for _ in 0..50 {
        match s.decision().kind {
            engine_core::ChoiceKind::DeclareAttackers => break,
            _ => {
                s.pass();
            }
        }
    }
    for _ in 0..2 {
        let a = s.st.turn.active;
        assert_eq!(a, P0);
        let pick = s
            .options()
            .iter()
            .position(|o| matches!(o, engine_core::OptionDesc::Attack { defender, .. } if *defender == P1))
            .expect("attack the opponent");
        s.respond(Response::Pick(vec![pick]));
        if !matches!(s.decision().kind, engine_core::ChoiceKind::DeclareAttackers) {
            break;
        }
    }
    for _ in 0..50 {
        if matches!(s.decision().kind, engine_core::ChoiceKind::DeclareBlockers) {
            break;
        }
        s.pass();
    }
    for (i, &b) in blockers.iter().enumerate() {
        assert!(matches!(
            s.decision().kind,
            engine_core::ChoiceKind::DeclareBlockers
        ));
        let pick = s
            .options()
            .iter()
            .position(|o| {
                matches!(o, engine_core::OptionDesc::Block { blocker, attacker }
                if *blocker == b && *attacker == attackers[i])
            })
            .expect("block one attacker each");
        s.respond(Response::Pick(vec![pick]));
    }
    for _ in 0..80 {
        if named(&s, "Test Grizzly").is_empty() && s.st.stack.is_empty() {
            break;
        }
        settle(&mut s);
        if s.decision().kind == engine_core::ChoiceKind::Priority {
            s.pass();
        }
    }
    assert!(named(&s, "Test Grizzly").is_empty(), "all four traded");
    assert_eq!(triggered(&s, "Test Vigil"), 1, "four creatures, one event");
}

// CR 603.10a: leaving the battlefield looks back in time — a creature with "whenever one or
// more other creatures die" that dies with them sees them die.
#[test]
fn a_source_that_dies_with_the_others_still_triggers() {
    let seer = card(
        "Test Seer",
        "1 W",
        "Creature Human",
        "PT:1/1\n\
         T:Mode$ ChangesZoneAll | ValidCards$ Creature.Other | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 2",
    );
    let mut sc = scenario(&[wreck(), seer, bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Seer", "Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Wreck"]);
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Wreck").pay();
    settle(&mut s);
    assert!(named(&s, "Test Seer").is_empty());
    assert_eq!(life(&s, P0), before + 2);
    // Alone, nothing "other" died.
    let seer = card(
        "Test Seer",
        "1 W",
        "Creature Human",
        "PT:1/1\n\
         T:Mode$ ChangesZoneAll | ValidCards$ Creature.Other | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 2",
    );
    let mut sc = scenario(&[wreck(), seer]);
    sc.cards(P0, Zone::Battlefield, &["Test Seer"]);
    sc.cards(P0, Zone::Hand, &["Test Wreck"]);
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Wreck").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before, "only itself died");
    assert_eq!(triggered(&s, "Test Seer"), 0);
}

// CR 603.10a: the objects are judged as they last existed on the battlefield. An artifact
// that is a creature only while an enchantment makes it one is a creature that died.
#[test]
fn leaving_objects_are_judged_as_they_last_existed() {
    let animator = card(
        "Test Animator",
        "W",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Artifact.YouCtrl | AddType$ Creature | SetPower$ 2 | SetToughness$ 2 | Description$ Text.",
    );
    let scrap = sorcery("Test Scrap", "DestroyAll | ValidCards$ Artifact");
    let relic = card("Test Relic", "1", "Artifact", "");
    let mut sc = scenario(&[animator, scrap, relic, vigil()]);
    sc.cards(P0, Zone::Battlefield, &["Test Animator", "Test Vigil"]);
    sc.cards(P0, Zone::Battlefield, &["Test Relic", "Test Relic"]);
    sc.cards(P0, Zone::Hand, &["Test Scrap"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Scrap").pay();
    settle(&mut s);
    assert!(named(&s, "Test Relic").is_empty());
    assert_eq!(
        triggered(&s, "Test Vigil"),
        1,
        "creatures as they last existed (no creature cards in the graveyard)"
    );
}

/// "Whenever one or more tokens you control enter, put that many +1/+1 counters on this
/// creature."
fn champion() -> String {
    card(
        "Test Champion",
        "1 G",
        "Creature Elf",
        "PT:2/2\n\
         T:Mode$ ChangesZoneAll | ValidCards$ Card.token+YouCtrl | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ TrigPut | TriggerDescription$ Text.\n\
         SVar:TrigPut:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ X\n\
         SVar:X:TriggerCount$Amount",
    )
}

// CR 603.2c, 603.6a: "one or more tokens enter" triggers once for the event that creates
// three; "that many" is how many matched — fixed from the event.
#[test]
fn that_many_is_how_many_the_event_moved() {
    let three = sorcery(
        "Test Three Squirrels",
        "Token | TokenScript$ g_1_1_test_squirrel | TokenAmount$ 3",
    );
    let two_by_two = card(
        "Test Two Calls",
        "W",
        "Sorcery",
        "A:SP$ Token | TokenScript$ g_1_1_test_squirrel | SubAbility$ DBToken | SpellDescription$ Text.\n\
         SVar:DBToken:DB$ Token | TokenScript$ g_1_1_test_squirrel",
    );
    let mut sc = scenario(&[champion(), three, two_by_two]);
    sc.cards(P0, Zone::Battlefield, &["Test Champion"]);
    sc.cards(P0, Zone::Hand, &["Test Three Squirrels", "Test Two Calls"]);
    let mut s = Script::new(sc.build());
    let champ = named(&s, "Test Champion")[0];
    s.cast("Test Three Squirrels").pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Champion"), 1);
    assert_eq!(
        s.st.object(champ)
            .counters_of(card_model::CounterKind::PlusOne),
        3
    );
    s.cast("Test Two Calls").pay();
    settle(&mut s);
    assert_eq!(
        triggered(&s, "Test Champion"),
        3,
        "two instructions, two events"
    );
    assert_eq!(
        s.st.object(champ)
            .counters_of(card_model::CounterKind::PlusOne),
        5
    );
}

// CR 603.6a: every permanent on the battlefield, the newcomers included, is checked — a
// "one or more other creatures enter" permanent entering with others sees them.
#[test]
fn a_newcomer_sees_the_others_that_entered_with_it() {
    let host = card(
        "Test Host",
        "1 W",
        "Creature Vampire",
        "PT:2/3\n\
         T:Mode$ ChangesZoneAll | ValidCards$ Creature.Other+YouCtrl | Destination$ Battlefield | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
    );
    let rise = sorcery(
        "Test Rise",
        "ChangeZoneAll | ChangeType$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield",
    );
    let mut sc = scenario(&[host, rise, bear()]);
    sc.cards(
        P0,
        Zone::Graveyard,
        &["Test Host", "Test Grizzly", "Test Grizzly"],
    );
    sc.cards(P0, Zone::Hand, &["Test Rise"]);
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Rise").pay();
    settle(&mut s);
    assert_eq!(named(&s, "Test Grizzly").len(), 2);
    assert_eq!(triggered(&s, "Test Host"), 1);
    assert_eq!(life(&s, P0), before + 1);
}

// CR 702.26d: phasing is no zone change — "one or more creatures leave the battlefield"
// triggers neither as they phase out nor as they phase in.
#[test]
fn phasing_triggers_no_zone_change_trigger() {
    let leave_watch = watcher(
        "Test Leave Watch",
        "ChangesZoneAll | ValidCards$ Creature | Origin$ Battlefield",
    );
    let enter_watch = watcher(
        "Test Enter Watch",
        "ChangesZoneAll | ValidCards$ Creature | Destination$ Battlefield",
    );
    let fade = sorcery("Test Mass Fade", "Phases | AllValid$ Creature");
    let mut sc = scenario(&[leave_watch, enter_watch, fade, bear()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Leave Watch", "Test Enter Watch"],
    );
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Mass Fade"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Mass Fade").pay();
    settle(&mut s);
    assert_eq!(s.st.zones.phased_out.len(), 2, "both phased out");
    // To the next turn of P0: they phase in during its untap step.
    for _ in 0..400 {
        if s.st.zones.phased_out.is_empty() && s.st.turn.active == P0 {
            break;
        }
        match s.decision().prim.clone() {
            Primitive::PickN { min, .. } => {
                if matches!(s.decision().kind, engine_core::ChoiceKind::Priority) {
                    s.pass();
                } else {
                    s.respond(Response::Pick((0..min).collect()));
                }
            }
            Primitive::PickNumber { min, .. } => {
                s.respond(Response::Number(min));
            }
            Primitive::Allocate { per_min, .. } => {
                s.respond(Response::Allocate(per_min));
            }
            Primitive::Order => {
                let n = s.options().len();
                s.respond(Response::Order((0..n).collect()));
            }
        }
    }
    assert!(s.st.zones.phased_out.is_empty(), "they phased in");
    assert_eq!(named(&s, "Test Grizzly").len(), 2);
    assert_eq!(triggered(&s, "Test Leave Watch"), 0);
    assert_eq!(triggered(&s, "Test Enter Watch"), 0);
}

// CR 603.2d: "that ability triggers an additional time" — once more for the one event, not
// once more for each creature (the effect doesn't invoke itself repeatedly).
#[test]
fn an_additional_trigger_is_one_more_for_the_event() {
    let mourner = card(
        "Test Mourner",
        "W",
        "Enchantment",
        "S:Mode$ Panharmonicon | ValidMode$ ChangesZone,ChangesZoneAll | ValidCard$ Permanent.YouCtrl | ValidCause$ Creature | Origin$ Battlefield | Destination$ Graveyard | Description$ Text.",
    );
    let mut sc = scenario(&[wreck(), vigil(), mourning(), mourner, bear()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Vigil", "Test Mourning", "Test Mourner"],
    );
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Wreck"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Wreck").pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Vigil"), 2, "once, and once more");
    assert_eq!(triggered(&s, "Test Mourning"), 4, "twice for each creature");
}

// Shapes not built stay blocked by name.
#[test]
fn shapes_not_built_are_blocked() {
    let blocked = |trigger: &str, blocker: &str| {
        let text = watcher("Test Blocked", trigger);
        let b = forge_test_blockers(&text);
        assert!(b.iter().any(|x| x == blocker), "{trigger}: {b:?}");
    };
    blocked(
        "ChangesZoneAll | ValidCards$ Creature | Origin$ Graveyard | Destination$ Battlefield",
        "trig:ChangesZoneAll Graveyard->Battlefield",
    );
    blocked(
        "ChangesZoneAll | ValidCards$ Creature | Origin$ Battlefield | Destination$ Graveyard | ValidCause$ Card.Self",
        "param:trig ChangesZoneAll.ValidCause",
    );
    blocked(
        "ChangesZoneAll | ValidCards$ Creature | Origin$ Battlefield | Destination$ Graveyard | PlayerTurn$ Maybe",
        "param:trig ChangesZoneAll.turn limit",
    );
}

// D-173, CR 603.2c. A turn restriction filters the entire event.
#[test]
fn a_batch_of_deaths_triggers_once_only_on_the_watchers_turn() {
    let watch = watcher(
        "Test Day Watch",
        "ChangesZoneAll | ValidCards$ Creature | Origin$ Battlefield | Destination$ Graveyard | PlayerTurn$ True",
    );
    for active in [P0, P1] {
        let mut sc = scenario(&[wreck(), watch.clone(), bear()]);
        sc.turn(active, Step::PrecombatMain);
        sc.card(P0, Zone::Battlefield, "Test Day Watch");
        for p in [P0, P1] {
            sc.card(p, Zone::Battlefield, "Test Grizzly");
        }
        sc.card(P1, Zone::Battlefield, "Plains");
        sc.card(active, Zone::Hand, "Test Wreck");
        let mut s = Script::new(sc.build());
        let before = life(&s, P0);
        s.cast("Test Wreck").pay();
        settle(&mut s);
        assert!(named(&s, "Test Grizzly").is_empty());
        assert_eq!(triggered(&s, "Test Day Watch"), usize::from(active == P0));
        assert_eq!(life(&s, P0), before + i32::from(active == P0));
    }
}

// ---------------------------------------------------------------------------------------
// Part 2: "This ability triggers only once each turn" (Forge's `ActivationLimit$ 1`).
// No rule of this edition defines it (603.2h is "Do this only once each turn", another
// thing): read as part of the trigger condition (603.2), counted per object (400.7).

/// A creature: "Whenever another creature dies, you gain 1 life. This ability triggers only
/// once each turn." (`extra`: more parameters of the trigger line).
fn scavenger(extra: &str) -> String {
    card(
        "Test Scavenger",
        "W",
        "Creature Human",
        &format!(
            "PT:1/4\n\
             T:Mode$ ChangesZone | ValidCard$ Creature.Other | Origin$ Battlefield | Destination$ Graveyard | ActivationLimit$ 1 | TriggerZones$ Battlefield{extra} | Execute$ TrigGain | TriggerDescription$ Text.\n\
             SVar:TrigGain:DB$ GainLife | LifeAmount$ 1"
        ),
    )
}

fn kill() -> String {
    card(
        "Test Kill",
        "W",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Creature | TgtPrompt$ Text | SpellDescription$ Text.",
    )
}

fn grizzlies(s: &Script) -> Vec<ObjectId> {
    named(s, "Test Grizzly")
}

/// To the first main phase of P0's next turn.
fn next_turn_of_p0(s: &mut Script) {
    let turn = s.st.turn.turn_number;
    for _ in 0..2_000 {
        if s.st.turn.turn_number > turn
            && s.st.turn.active == P0
            && s.st.turn.step == Step::PrecombatMain
            && s.decision().kind == engine_core::ChoiceKind::Priority
        {
            return;
        }
        let r = match s.decision().prim.clone() {
            Primitive::PickN { min, .. } => Response::Pick((0..min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("P0's next turn did not come");
}

// One event with three occurrences triggers it once; a second event of the same turn
// doesn't; the next turn it triggers again ("each turn").
#[test]
fn once_each_turn_triggers_once_in_a_turn_and_again_the_next() {
    let mut sc = scenario(&[scavenger(""), kill(), bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Scavenger"]);
    sc.cards(P1, Zone::Battlefield, &["Test Grizzly"; 4]);
    sc.cards(P0, Zone::Hand, &["Test Kill", "Test Kill", "Test Kill"]);
    let mut s = Script::new(sc.build());
    let g = grizzlies(&s);
    s.cast("Test Kill").target_object(g[0]).pay();
    settle(&mut s);
    s.cast("Test Kill").target_object(g[1]).pay();
    settle(&mut s);
    assert_eq!(grizzlies(&s).len(), 2);
    assert_eq!(triggered(&s, "Test Scavenger"), 1, "only once this turn");
    next_turn_of_p0(&mut s);
    s.cast("Test Kill").target_object(g[2]).pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Scavenger"), 2, "a new turn");
}

// One event, several occurrences: once.
#[test]
fn once_each_turn_triggers_once_for_one_event_with_several_creatures() {
    let mut sc = scenario(&[scavenger(""), wither(), bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Scavenger"]);
    sc.cards(P1, Zone::Battlefield, &["Test Grizzly"; 3]);
    sc.cards(P0, Zone::Hand, &["Test Withering"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Withering").pay();
    settle(&mut s);
    assert!(grizzlies(&s).is_empty());
    assert_eq!(triggered(&s, "Test Scavenger"), 1);
}

// It is counted as it triggers: an event its intervening "if" (CR 603.4) kept from
// triggering it doesn't use it up.
#[test]
fn once_each_turn_is_used_only_by_a_trigger() {
    let relic = card("Test Relic", "W", "Artifact", "");
    let mut sc = scenario(&[
        scavenger(" | IsPresent$ Artifact.YouCtrl"),
        kill(),
        bear(),
        relic,
    ]);
    sc.cards(P0, Zone::Battlefield, &["Test Scavenger"]);
    sc.cards(P1, Zone::Battlefield, &["Test Grizzly"; 2]);
    sc.cards(P0, Zone::Hand, &["Test Kill", "Test Kill", "Test Relic"]);
    let mut s = Script::new(sc.build());
    let g = grizzlies(&s);
    s.cast("Test Kill").target_object(g[0]).pay();
    settle(&mut s);
    assert_eq!(
        triggered(&s, "Test Scavenger"),
        0,
        "no artifact: no trigger"
    );
    s.cast("Test Relic").pay();
    settle(&mut s);
    s.cast("Test Kill").target_object(g[1]).pay();
    settle(&mut s);
    assert_eq!(
        triggered(&s, "Test Scavenger"),
        1,
        "its first trigger this turn"
    );
}

// CR 400.7: an object that changed zones is a new object; its ability hasn't triggered
// this turn.
#[test]
fn once_each_turn_starts_again_for_a_new_object() {
    let bounce = card(
        "Test Bounce",
        "W",
        "Instant",
        "A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[scavenger(""), kill(), bear(), bounce]);
    sc.cards(P0, Zone::Battlefield, &["Test Scavenger"]);
    sc.cards(P1, Zone::Battlefield, &["Test Grizzly"; 2]);
    sc.cards(P0, Zone::Hand, &["Test Kill", "Test Kill", "Test Bounce"]);
    let mut s = Script::new(sc.build());
    let g = grizzlies(&s);
    s.cast("Test Kill").target_object(g[0]).pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Scavenger"), 1);
    s.cast("Test Bounce").target("Test Scavenger").pay();
    settle(&mut s);
    s.cast("Test Scavenger").pay();
    settle(&mut s);
    assert_eq!(named(&s, "Test Scavenger").len(), 1);
    s.cast("Test Kill").target_object(g[1]).pay();
    settle(&mut s);
    assert_eq!(
        triggered(&s, "Test Scavenger"),
        2,
        "the new object's first time"
    );
}

// CR 603.2d with "only once each turn": its own limit wins (CR 101.2; Forge's reading) — an
// effect that makes it trigger an additional time doesn't make it trigger twice.
#[test]
fn once_each_turn_caps_additional_triggers() {
    let mourner = card(
        "Test Mourner",
        "W",
        "Enchantment",
        "S:Mode$ Panharmonicon | ValidMode$ ChangesZone,ChangesZoneAll | ValidCard$ Permanent.YouCtrl | ValidCause$ Creature | Origin$ Battlefield | Destination$ Graveyard | Description$ Text.",
    );
    let mut sc = scenario(&[scavenger(""), kill(), bear(), mourner]);
    sc.cards(P0, Zone::Battlefield, &["Test Scavenger", "Test Mourner"]);
    sc.cards(P1, Zone::Battlefield, &["Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Kill"]);
    let mut s = Script::new(sc.build());
    let g = grizzlies(&s);
    let before = life(&s, P0);
    s.cast("Test Kill").target_object(g[0]).pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Scavenger"), 1);
    assert_eq!(life(&s, P0), before + 1);
}

#[test]
fn once_each_turn_shapes_not_built_are_blocked() {
    let b = forge_test_blockers(&scavenger("").replace("ActivationLimit$ 1", "ActivationLimit$ 2"));
    assert!(b.iter().any(|x| x == "trig:ActivationLimit 2"), "{b:?}");
    // A permanent donor now supplies a distinct ability (D-492).
    let given = card(
        "Test Banner",
        "W",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddTrigger$ TrigDie | Description$ Text.\n\
         SVar:TrigDie:Mode$ ChangesZone | ValidCard$ Creature.Other | Origin$ Battlefield | Destination$ Graveyard | ActivationLimit$ 1 | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
    );
    assert!(forge_test_blockers(&given).is_empty());
    let twice = given.replace("ActivationLimit$ 1", "ActivationLimit$ 2");
    assert!(!forge_test_blockers(&twice).is_empty());
}

// ---------------------------------------------------------------------------------------
// Part 3: one printed ability, several trigger lines (Forge's `Secondary$`).

/// The triggered abilities of the compiled card `name` (its own, not given ones).
fn triggered_abilities(text: &str, name: &str) -> Vec<card_model::AbilityDef> {
    let catalog = forge_test_catalog(&[text], &TOKENS);
    let def = catalog
        .defs
        .iter()
        .find(|d| d.name == name)
        .expect("compiled");
    def.abilities
        .iter()
        .filter(|a| matches!(a, card_model::AbilityDef::Triggered { .. }))
        .cloned()
        .collect()
}

// CR 603.1b, 113.2c: "whenever a creature attacks or blocks, …" is one ability with two
// trigger conditions. Forge's two lines run scripts of their own (one says "the attacker",
// the other "the blocker"): compiled under each line's own event, they do the same thing —
// one ability.
#[test]
fn two_lines_doing_the_same_thing_are_one_ability() {
    let mine = card(
        "Test Minefield",
        "R",
        "Enchantment",
        "T:Mode$ Attacks | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ TrigA | TriggerDescription$ Text.\n\
         T:Mode$ Blocks | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ TrigB | Secondary$ True | TriggerDescription$ Text.\n\
         SVar:TrigA:DB$ DealDamage | Defined$ TriggeredAttackerLKICopy | NumDmg$ 2\n\
         SVar:TrigB:DB$ DealDamage | Defined$ TriggeredBlockerLKICopy | NumDmg$ 2",
    );
    let t = triggered_abilities(&mine, "Test Minefield");
    assert_eq!(t.len(), 1, "{t:?}");
    let card_model::AbilityDef::Triggered { when, .. } = &t[0] else {
        unreachable!()
    };
    assert!(
        matches!(when, card_model::Trigger::Any(v) if v.len() == 2),
        "{when:?}"
    );
    // Doing different things, they would be two abilities, which the card isn't.
    let two = card(
        "Test Two Things",
        "R",
        "Enchantment",
        "T:Mode$ Attacks | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ TrigA | TriggerDescription$ Text.\n\
         T:Mode$ Blocks | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ TrigB | Secondary$ True | TriggerDescription$ Text.\n\
         SVar:TrigA:DB$ DealDamage | Defined$ TriggeredAttackerLKICopy | NumDmg$ 2\n\
         SVar:TrigB:DB$ DealDamage | Defined$ TriggeredBlockerLKICopy | NumDmg$ 3",
    );
    let b = forge_test_blockers(&two);
    assert!(b.iter().any(|x| x == "trig:Secondary-alone"), "{b:?}");
}

// CR 603.2c: one event that matches two of an ability's trigger conditions triggers it
// once — an artifact creature entering, for "whenever a creature or an artifact enters".
#[test]
fn an_event_matching_two_conditions_of_one_ability_triggers_it_once() {
    let greeter = card(
        "Test Greeter",
        "W",
        "Enchantment",
        "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Artifact | TriggerZones$ Battlefield | Execute$ TrigGain | Secondary$ True | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
    );
    let golem = card("Test Brass Golem", "W", "Artifact Creature Golem", "PT:2/2");
    let relic = card("Test Relic", "W", "Artifact", "");
    let mut sc = scenario(&[greeter, golem, relic]);
    sc.cards(P0, Zone::Battlefield, &["Test Greeter"]);
    sc.cards(P0, Zone::Hand, &["Test Brass Golem", "Test Relic"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Brass Golem").pay();
    settle(&mut s);
    assert_eq!(
        triggered(&s, "Test Greeter"),
        1,
        "an artifact creature: once"
    );
    s.cast("Test Relic").pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Greeter"), 2);
}

// The same for events the other detectors watch ("whenever you or a player gains life"):
// one life gain, once.
#[test]
fn a_gain_matching_two_conditions_triggers_once() {
    let fountain = card(
        "Test Fountain",
        "W",
        "Enchantment",
        "T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ TrigDraw | TriggerDescription$ Text.\n\
         T:Mode$ LifeGained | ValidPlayer$ Player | TriggerZones$ Battlefield | Execute$ TrigDraw | Secondary$ True | TriggerDescription$ Text.\n\
         SVar:TrigDraw:DB$ Draw",
    );
    let salve = sorcery("Test Salve", "GainLife | LifeAmount$ 2");
    let mut sc = scenario(&[fountain, salve]);
    sc.cards(P0, Zone::Battlefield, &["Test Fountain"]);
    sc.cards(P0, Zone::Hand, &["Test Salve"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Salve").pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Fountain"), 1);
}

// A given ability alone in its grant: `Secondary$` only hides its text in Forge.
#[test]
fn a_lone_given_trigger_marked_secondary_compiles() {
    let crypt = card(
        "Test Crypt Bat",
        "B",
        "Creature Bat",
        "PT:1/1\n\
         S:Mode$ Continuous | Affected$ Card.Self | AddTrigger$ TrigEnd | Description$ Text.\n\
         SVar:TrigEnd:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ TrigGain | Secondary$ True | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
    );
    assert_eq!(forge_test_blockers(&crypt), Vec::<String>::new());
}

// ---------------------------------------------------------------------------------------
// Part 5: "whenever you create a token / one or more tokens" (Forge's `TokenCreated`,
// `TokenCreatedOnce`).

const MORE_TOKENS: [(&str, &str); 2] = [
    (
        "g_1_1_test_squirrel",
        "Name:Test Squirrel Token\nManaCost:no cost\nTypes:Creature Squirrel\nPT:1/1\nOracle:Text.",
    ),
    (
        "c_a_test_trinket",
        "Name:Test Trinket Token\nManaCost:no cost\nTypes:Artifact Trinket\nOracle:Text.",
    ),
];

fn token_scenario(cards: &[String]) -> Scenario {
    let all: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&all, &MORE_TOKENS),
        1125,
    );
    for p in [P0, P1] {
        sc.library(p, "Plains", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Plains"; 8]);
    sc
}

// CR 111.2, 603.2c: "whenever you create a token" triggers for each token created; "one or
// more creature tokens" once for the instruction that makes them, and not for other tokens.
#[test]
fn token_creation_triggers_per_token_or_once() {
    let each = watcher(
        "Test Each Token",
        "TokenCreated | ValidPlayer$ You | ValidToken$ Card.token+YouCtrl",
    );
    let once = watcher(
        "Test Once Tokens",
        "TokenCreatedOnce | ValidToken$ Creature.YouOwn",
    );
    let three = sorcery(
        "Test Three Squirrels",
        "Token | TokenScript$ g_1_1_test_squirrel | TokenAmount$ 3",
    );
    let trinket = sorcery("Test Trinket", "Token | TokenScript$ c_a_test_trinket");
    let theirs = sorcery(
        "Test Their Squirrel",
        "Token | TokenScript$ g_1_1_test_squirrel | TokenOwner$ Opponent",
    );
    let mut sc = token_scenario(&[each, once, three, trinket, theirs]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Each Token", "Test Once Tokens"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Three Squirrels",
            "Test Trinket",
            "Test Their Squirrel",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Three Squirrels").pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Each Token"), 3, "one for each token");
    assert_eq!(triggered(&s, "Test Once Tokens"), 1, "once for the event");
    s.cast("Test Trinket").pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Each Token"), 4);
    assert_eq!(triggered(&s, "Test Once Tokens"), 1, "no creature token");
    s.cast("Test Their Squirrel").pay();
    settle(&mut s);
    assert_eq!(
        triggered(&s, "Test Each Token"),
        4,
        "the opponent created it (CR 111.2)"
    );
    assert_eq!(triggered(&s, "Test Once Tokens"), 1);
}

// CR 111.13, 608.3f: a copy of a permanent spell that becomes a token is not "created".
#[test]
fn a_copied_permanent_spell_is_no_token_created() {
    let each = watcher(
        "Test Each Token",
        "TokenCreated | ValidPlayer$ You | ValidToken$ Card.token+YouCtrl",
    );
    let lens = card(
        "Test Mirror Lens",
        "4",
        "Artifact",
        "A:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Permanent | TargetType$ Spell | SpellDescription$ Text.",
    );
    let bear = card("Test Grizzly", "W", "Creature Bear", "PT:2/2");
    let mut sc = token_scenario(&[each, lens, bear]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Each Token", "Test Mirror Lens"],
    );
    sc.cards(P0, Zone::Hand, &["Test Grizzly"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Grizzly").pay();
    s.activate("Test Mirror Lens").target("Test Grizzly");
    settle(&mut s);
    let bears = named(&s, "Test Grizzly");
    assert_eq!(bears.len(), 2);
    assert!(bears.iter().any(|&id| s.st.object(id).is_token));
    assert_eq!(triggered(&s, "Test Each Token"), 0);
}

// CR 603.2c: two different events of one batch that look alike — a life loss and a life gain
// of the same amount, for the same player (lifelink damage to its own controller) — are two
// events for "whenever you gain or lose life".
#[test]
fn a_gain_and_a_loss_of_the_same_amount_are_two_events() {
    let swing = card(
        "Test Swing",
        "W",
        "Enchantment",
        "T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ TrigDraw | TriggerDescription$ Text.\n\
         T:Mode$ LifeLost | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ TrigDraw | Secondary$ True | TriggerDescription$ Text.\n\
         SVar:TrigDraw:DB$ Draw",
    );
    let leech = card(
        "Test Leech",
        "W",
        "Creature Leech",
        "PT:1/1\nK:Lifelink\n\
         A:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[swing, leech]);
    sc.cards(P0, Zone::Battlefield, &["Test Swing", "Test Leech"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Leech").target_player(P0).pay();
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Swing"), 2, "a loss and a gain");
}

// D-492. Each donor gives each bearer its own once-per-turn ability.
fn banner(trigger: &str) -> String {
    card(
        "Test Rune Flag",
        "W",
        "Enchantment",
        &format!(
            "S:Mode$ Continuous | Affected$ Bear.YouCtrl | AddTrigger$ Reward | Description$ Text.\n\
   SVar:Reward:Mode$ {trigger} | ActivationLimit$ 1 | TriggerZones$ Battlefield | Execute$ Rise | TriggerDescription$ Text.\n\
   SVar:Rise:DB$ GainLife | LifeAmount$ 1"
        ),
    )
}

#[test]
fn cr_113_2c_grants_have_independent_donors_bearers_and_turns() {
    let flag = banner(
        "ChangesZone | ValidCard$ Creature.Other | Origin$ Battlefield | Destination$ Graveyard",
    );
    let mut sc = scenario(&[flag, bear(), kill()]);
    sc.cards(P0, Zone::Battlefield, &["Test Rune Flag"; 2]);
    sc.cards(P0, Zone::Battlefield, &["Test Grizzly"; 2]);
    let victims = sc.cards(P1, Zone::Battlefield, &["Test Grizzly"; 3]);
    sc.cards(P0, Zone::Hand, &["Test Kill"; 3]);
    let mut s = Script::new(sc.build());
    let start = life(&s, P0);
    for (i, victim) in victims.into_iter().enumerate() {
        if i == 2 {
            next_turn_of_p0(&mut s);
        }
        s.cast("Test Kill").target_object(victim).pay();
        settle(&mut s);
        assert_eq!(life(&s, P0), start + if i < 2 { 4 } else { 8 });
        assert_eq!(s.st.triggered_this_turn.len(), 4);
        s.st = harness::load_json(&harness::save_json(&s.st)).unwrap();
    }
}
#[test]
fn cr_601_2i_share_a_creature_type_with_the_actual_bearer() {
    let flag =
        banner("SpellCast | ValidCard$ Card.sharesCreatureTypeWith | ValidActivatingPlayer$ You");
    let mouse = card("Test Little Mouse", "0", "Creature Mouse", "PT:1/1");
    let cub = card("Test Silver Cub", "0", "Creature Bear", "PT:1/1");
    let mut sc = scenario(&[flag, mouse, cub, bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Rune Flag", "Test Grizzly"]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Little Mouse", "Test Silver Cub", "Test Silver Cub"],
    );
    let mut s = Script::new(sc.build());
    let start = life(&s, P0);
    for (name, n) in [
        ("Test Little Mouse", 0),
        ("Test Silver Cub", 1),
        ("Test Silver Cub", 2),
    ] {
        s.cast(name).pay();
        settle(&mut s);
        // The second cub sees a new grant on the first cub.
        assert_eq!(life(&s, P0), start + n);
    }
}
#[test]
fn cr_603_2c_count_any_counter_kind_but_trigger_once() {
    let flag = banner("CounterAdded | ValidCard$ Card.Self");
    let first = sorcery(
        "Test Mark",
        "PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 3",
    );
    let second = sorcery(
        "Test Wings",
        "PutCounter | ValidTgts$ Creature | CounterType$ Flying | CounterNum$ 1",
    );
    let mut sc = scenario(&[flag, first, second, bear()]);
    sc.card(P0, Zone::Battlefield, "Test Rune Flag");
    let bears = sc.cards(P0, Zone::Battlefield, &["Test Grizzly"; 2]);
    sc.cards(P0, Zone::Hand, &["Test Mark", "Test Wings", "Test Wings"]);
    let mut s = Script::new(sc.build());
    let start = life(&s, P0);
    for (name, index, n) in [
        ("Test Mark", 0, 1),
        ("Test Wings", 0, 1),
        ("Test Wings", 1, 2),
    ] {
        s.cast(name).target_object(bears[index]).pay();
        settle(&mut s);
        assert_eq!(life(&s, P0), start + n);
    }
    let unsupported = banner("CounterAdded | ValidCard$ Card.Self | CounterAmount$ EQ2");
    assert!(!forge_test_blockers(&unsupported).is_empty());
}
