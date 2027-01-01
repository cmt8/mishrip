//! D-112 meeting D-111 and D-113: trigger zones and "if you cast it" against zone-change
//! triggers by zones and several trigger lines; cumulative upkeep's sacrifice and a batch
//! trigger; "only once each turn" with a choice made as the ability resolves. Invented cards
//! in Forge's format. Rules text: docs/rules-notes/d112-zone-change-triggers.md.

use card_model::{AbilityDef, ObjFilter, Trigger};
use engine_core::events::Event;
use engine_core::objects::CastBy;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

fn least(s: &mut Script) {
    let r = match s.decision().prim.clone() {
        Primitive::PickN { min, .. } => Response::Pick((0..min).collect()),
        Primitive::PickNumber { min, .. } => Response::Number(min),
        Primitive::Allocate { per_min, .. } => Response::Allocate(per_min),
        Primitive::Order => Response::Order((0..s.options().len()).collect()),
    };
    s.respond(r);
}

fn settle(s: &mut Script) {
    for _ in 0..60 {
        if s.kind() != ChoiceKind::Priority {
            least(s);
            continue;
        }
        if s.st.stack.is_empty() {
            return;
        }
        s.pass_all();
    }
    panic!("the stack did not empty");
}

fn triggered(s: &Script, name: &str) -> usize {
    s.events
        .iter()
        .filter(|e| {
            matches!(e, Event::Triggered { ability, .. }
            if s.st.catalog.get(ability.card).name == name)
        })
        .count()
}

fn compiled(text: &str, name: &str) -> card_model::CardDef {
    let cat = forge_test_catalog(&[text], &[]);
    cat.get(cat.find(name).unwrap()).clone()
}

// (a) D-111: "when this enters, if you cast it" (`Card.wasCastByYou+Self`) compiles to the
// entering of this object with what it asks (`ObjFilter::ThisMatching`), through the
// rewritten zone-change arm.
#[test]
fn this_card_entering_if_cast_still_compiles_as_d111_made_it() {
    let text = card(
        "Test Cast Herald",
        "W",
        "Creature Human",
        "PT:1/1\n\
         T:Mode$ ChangesZone | ValidCard$ Card.wasCastByYou+Self | Destination$ Battlefield | Execute$ TrigGain | TriggerDescription$ When CARDNAME enters, if you cast it, you gain 3 life.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 3",
        "When Test Cast Herald enters, if you cast it, you gain 3 life.",
    );
    let def = compiled(&text, "Test Cast Herald");
    let when = def
        .abilities
        .iter()
        .find_map(|a| match a {
            AbilityDef::Triggered { when, .. } => Some(when.clone()),
            _ => None,
        })
        .unwrap();
    assert!(
        matches!(&when, Trigger::Enters(ObjFilter::ThisMatching(s)) if s.cast.is_some()),
        "{when:?}"
    );
}

// (a) D-111's zone names survive a second trigger line joined by what it does: a second line
// about a step, with no zone stated, is still blocked by its D-111 name.
#[test]
fn a_second_line_keeps_d111_zone_names() {
    let text = card(
        "Test Twin Bell",
        "W",
        "Creature Human",
        "PT:1/1\n\
         T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ TrigA | TriggerDescription$ Text.\n\
         T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ TrigB | Secondary$ True | TriggerDescription$ Text.\n\
         SVar:TrigA:DB$ GainLife | LifeAmount$ 1\n\
         SVar:TrigB:DB$ GainLife | LifeAmount$ 1",
        "Text.",
    );
    let b = forge_test_blockers(&text);
    assert!(
        b.iter().any(|x| x == "trig:zone unstated (a step or turn)"),
        "{b:?}"
    );
    // With its zone stated, the two lines are one ability.
    let text = text.replace(
        "ValidPlayer$ You | Execute$ TrigB",
        "ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ TrigB",
    );
    let def = compiled(&text, "Test Twin Bell");
    let triggers: Vec<_> = def
        .abilities
        .iter()
        .filter(|a| matches!(a, AbilityDef::Triggered { .. }))
        .collect();
    assert_eq!(triggers.len(), 1, "{triggers:?}");
}

// (b) CR 601.2a, 603.10a, 400.7d: a card cast from a graveyard leaves it ("whenever a card
// leaves your graveyard" triggers) and is a spell cast from a graveyard (D-111's record).
#[test]
fn a_flashback_cast_leaves_the_graveyard_and_is_cast_from_it() {
    let watch = card(
        "Test Exodus Watch",
        "W",
        "Enchantment",
        "T:Mode$ ChangesZone | Origin$ Graveyard | Destination$ Any | ValidCard$ Card.YouOwn | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
        "Text.",
    );
    let echo = card(
        "Test Echo",
        "W",
        "Instant",
        "A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nK:Flashback:W",
        "Text.",
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&watch, &echo], &[]),
        7,
    );
    for p in [P0, P1] {
        sc.library(p, "Plains", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Plains", "Plains", "Test Exodus Watch"],
    );
    sc.cards(P0, Zone::Graveyard, &["Test Echo"]);
    let mut s = Script::new(sc.build());
    s.cast_with("Test Echo").pay();
    let spell =
        s.st.stack
            .iter()
            .find(|so| so.kind == engine_core::stack::StackKind::Spell)
            .expect("on the stack")
            .id;
    assert_eq!(
        s.st.object(spell).arrived.cast,
        Some(CastBy {
            spell: Some(spell),
            first_treasure: false,
            first_exile: false,
            foretold: false,
            jump_started: false,
            by: P0,
            from: Zone::Graveyard,
            card_copy: false,
        })
    );
    settle(&mut s);
    assert_eq!(triggered(&s, "Test Exodus Watch"), 1);
}

// (c) CR 702.24a, 603.2c: a permanent sacrificed for cumulative upkeep is one event — "one or
// more permanents you control are put into a graveyard from the battlefield" triggers once,
// and "whenever you sacrifice a permanent" once.
#[test]
fn a_cumulative_upkeep_sacrifice_is_one_event() {
    let remora = card(
        "Test Remora",
        "U",
        "Enchantment",
        "K:Cumulative upkeep:1",
        "Cumulative upkeep {1} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)",
    );
    let batch = card(
        "Test Wake",
        "W",
        "Enchantment",
        "T:Mode$ ChangesZoneAll | ValidCards$ Permanent.YouCtrl | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
        "Whenever one or more permanents you control are put into a graveyard from the battlefield, you gain 1 life.",
    );
    let sac = card(
        "Test Offering Watch",
        "W",
        "Enchantment",
        "T:Mode$ Sacrificed | ValidPlayer$ You | ValidCard$ Permanent | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
        "Text.",
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&remora, &batch, &sac], &[]),
        3,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P1, Step::End);
    let r = sc.card(P0, Zone::Battlefield, "Test Remora");
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Wake", "Test Offering Watch", "Island", "Island"],
    );
    let mut s = Script::new(sc.build());
    for _ in 0..500 {
        if s.kind() == ChoiceKind::PayUnlessCost {
            break;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
        } else {
            least(&mut s);
        }
    }
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    let i = s
        .options()
        .iter()
        .position(|o| *o == OptionDesc::Decline)
        .unwrap();
    s.respond(Response::Pick(vec![i]));
    settle(&mut s);
    assert!(!s.st.zones.battlefield.contains(&r), "sacrificed");
    assert_eq!(triggered(&s, "Test Wake"), 1);
    assert_eq!(triggered(&s, "Test Offering Watch"), 1);
}

// (d) "This ability triggers only once each turn" whose effect is a choice made as it
// resolves (D-113): it triggers once in a turn, and the choice is asked once.
#[test]
fn once_each_turn_with_a_choice_as_it_resolves() {
    let host = card(
        "Test Crossroads",
        "W",
        "Creature Human",
        "PT:1/4\n\
         T:Mode$ ChangesZone | ValidCard$ Creature.Other | Origin$ Battlefield | Destination$ Graveyard | ActivationLimit$ 1 | TriggerZones$ Battlefield | Execute$ TrigChoose | TriggerDescription$ Text.\n\
         SVar:TrigChoose:DB$ GenericChoice | Choices$ DBDraw,DBGain\n\
         SVar:DBDraw:DB$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.\n\
         SVar:DBGain:DB$ GainLife | LifeAmount$ 3 | SpellDescription$ You gain 3 life.",
        "Whenever another creature dies, choose one: draw a card or gain 3 life. This ability triggers only once each turn.",
    );
    let kill = card(
        "Test Kill",
        "W",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Creature | TgtPrompt$ Text | SpellDescription$ Text.",
        "Text.",
    );
    let bear = card("Test Grizzly", "1 G", "Creature Bear", "PT:2/2", "Text.");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&host, &kill, &bear], &[]),
        9,
    );
    for p in [P0, P1] {
        sc.library(p, "Plains", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Plains", "Plains", "Test Crossroads"],
    );
    sc.cards(P1, Zone::Battlefield, &["Test Grizzly", "Test Grizzly"]);
    sc.cards(P0, Zone::Hand, &["Test Kill", "Test Kill"]);
    let mut s = Script::new(sc.build());
    let bears: Vec<ObjectId> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| s.name(id) == "Test Grizzly")
            .collect();
    let mut asked = 0;
    for &b in &bears {
        s.cast("Test Kill").target_object(b).pay();
        for _ in 0..60 {
            if matches!(s.kind(), ChoiceKind::ChooseOne { .. }) {
                asked += 1;
                least(&mut s);
                continue;
            }
            if s.kind() != ChoiceKind::Priority {
                least(&mut s);
                continue;
            }
            if s.st.stack.is_empty() {
                break;
            }
            s.pass_all();
        }
    }
    assert_eq!(triggered(&s, "Test Crossroads"), 1);
    assert_eq!(asked, 1);
}

// CR 603.10, 603.10a: leaves-the-battlefield abilities "look back in time", "using the
// existence of those abilities … immediately prior to the event". A permanent that one event
// puts onto the battlefield while another creature dies didn't exist before it: its "whenever
// another creature dies" doesn't trigger; one that was there does. (No card makes such an
// event yet: the batch is performed directly.)
#[test]
fn cr_603_10a_a_permanent_arriving_with_the_death_does_not_see_it() {
    use engine_core::replacement::{MoveCause, Proposed};
    let mourner = card(
        "Test Arriving Mourner",
        "W",
        "Creature Spirit",
        "PT:1/1\n\
         T:Mode$ ChangesZone | ValidCard$ Creature.Other | Origin$ Battlefield | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
        "Text.",
    );
    let bear = card("Test Grizzly", "1 G", "Creature Bear", "PT:2/2", "Text.");
    let build = || {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&mourner, &bear], &[]),
            11,
        );
        for p in [P0, P1] {
            sc.library(p, "Plains", 20);
        }
        sc.turn(P0, Step::PrecombatMain);
        let bear = sc.card(P0, Zone::Battlefield, "Test Grizzly");
        (sc, bear)
    };
    // Arriving with the death: no trigger.
    let (mut sc, bear_id) = build();
    let m = sc.card(P0, Zone::Graveyard, "Test Arriving Mourner");
    let mut st = sc.build();
    engine_core::testing::perform_batch(
        &mut st,
        vec![
            Proposed::moving(bear_id, Zone::Graveyard, MoveCause::Destroy),
            Proposed::moving(m, Zone::Battlefield, MoveCause::Rule),
        ],
    );
    assert!(st.pending_triggers.is_empty(), "{:?}", st.pending_triggers);
    // Already there: it triggers.
    let (mut sc, bear_id) = build();
    sc.card(P0, Zone::Battlefield, "Test Arriving Mourner");
    let mut st = sc.build();
    engine_core::testing::perform_batch(
        &mut st,
        vec![Proposed::moving(
            bear_id,
            Zone::Graveyard,
            MoveCause::Destroy,
        )],
    );
    assert_eq!(st.pending_triggers.len(), 1);
}
