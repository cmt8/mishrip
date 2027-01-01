//! Reflexive triggered abilities (D-106, Forge's `ImmediateTrigger`): "you may pay {1}. When
//! you do, …", "[do X]. When you do, …", "when [something happens] this way". Invented cards
//! in Forge's format, compiled the way real ones are, then played. Rules text:
//! docs/rules-notes/d106-reflexive-and-lasting-triggers.md (CR 603.12, 603.12a, 603.3,
//! 603.3d, 603.7c, 117.3b).

use card_model::CounterKind;
use engine_core::client::{EventView, Seat};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 41);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn text(cards: &[&str], name: &str) -> String {
    let cat = forge_test_catalog(cards, &[]);
    card_model::describe::rules_text(cat.get(cat.find(name).unwrap())).join(" / ")
}

fn plus_ones(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::PlusOne)
}

/// "When this creature enters, you may pay {1}. When you do, put a +1/+1 counter on target
/// creature."
fn hound() -> String {
    card(
        "Test Spark Hound",
        "1 R",
        "Creature Hound",
        "PT:2/2\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigImm | TriggerDescription$ Text.\n\
         SVar:TrigImm:AB$ ImmediateTrigger | Cost$ 1 | Execute$ TrigCounter | TriggerDescription$ Text.\n\
         SVar:TrigCounter:DB$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1",
        "When this creature enters, you may pay {1}. When you do, put a +1/+1 counter on target creature.",
    )
}

/// The pay question of the hound's trigger: answer it.
fn answer_pay(s: &mut Script, pay: bool) {
    for _ in 0..20 {
        if s.kind() == ChoiceKind::PayUnlessCost {
            break;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority, "{:?}", s.kind());
        s.pass();
    }
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    if pay {
        s.pick("pay", |_, o| *o == OptionDesc::Accept);
        s.pay();
    } else {
        s.pick("don't", |_, o| *o == OptionDesc::Decline);
    }
}

// CR 603.12 (2026-11-06): "These reflexive triggered abilities follow the rules for delayed
// triggered abilities (see rule 603.7), except that they're checked immediately after being
// created and trigger based on whether the trigger event or events occurred earlier during
// the resolution". CR 603.3: it goes on the stack the next time a player would receive
// priority — after the resolution that made it — and (603.3d, 601.2c) its target is chosen
// then; CR 117.3b: every player gets priority before it resolves.
#[test]
fn cr_603_12_when_you_do_triggers_after_the_payment() {
    assert_eq!(
        text(&[&hound()], "Test Spark Hound"),
        "When this creature enters, you may pay {1}. When you do, put a +1/+1 counter on \
         target creature."
    );
    let mut sc = scenario(&[&hound()]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test Spark Hound");
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    s.cast("Test Spark Hound").pay().pass_all();
    let hound = s.find(P0, Zone::Battlefield, "Test Spark Hound").unwrap();
    // The enters trigger resolves: pay {1}.
    answer_pay(&mut s, true);
    // The trigger has finished resolving; the reflexive one is put on the stack now, and its
    // target is chosen as it goes there.
    assert!(
        s.has(|_, o| matches!(o, OptionDesc::Target { .. })),
        "{:?}",
        s.kind()
    );
    s.target_object(hound);
    assert_eq!(s.st.stack.len(), 1, "the reflexive ability, on the stack");
    let top = player_view(&s.st, P1).stack.last().cloned().unwrap();
    assert_eq!(top.controller, P0);
    assert_eq!(
        top.ability_of,
        Some(hound),
        "its source is the hound (603.7e)"
    );
    // Every player gets priority with it on the stack (117.3b).
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Priority, P0));
    s.pass();
    assert_eq!(
        (s.kind(), s.who()),
        (ChoiceKind::Priority, P1),
        "the opponent may respond"
    );
    s.pass();
    assert_eq!(plus_ones(&s, hound), 1);
    // The opponent is told it triggered and was put on the stack, as a triggered ability.
    let seen = EventView::new(&st0, Seat::Player(P1)).redact(&s.events);
    let reflexive = seen.iter().rev().find_map(|e| match e {
        Event::AbilityActivated {
            source,
            triggered: true,
            text,
            ..
        } if *source == hound => Some(*text),
        _ => None,
    });
    let text_id = reflexive.expect("the opponent sees the reflexive ability put on the stack");
    assert!(
        text_id.granted,
        "the ability the trigger made, not a printed one"
    );
    assert!(seen.iter().any(|e| matches!(
        e,
        Event::Triggered { ability, .. } if *ability == text_id
    )));
}

// CR 603.12: it triggers only if what it waits for happened — not when the payment is
// declined, nor when it can't be made (the player isn't asked).
#[test]
fn cr_603_12_no_payment_no_trigger() {
    let mut sc = scenario(&[&hound()]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test Spark Hound");
    let mut s = Script::new(sc.build());
    s.cast("Test Spark Hound").pay().pass_all();
    answer_pay(&mut s, false);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty(), "nothing triggered");
    assert!(s.st.pending_triggers.is_empty());
    // Can't pay: not asked, nothing triggers.
    let mut sc = scenario(&[&hound()]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test Spark Hound");
    let mut s = Script::new(sc.build());
    s.cast("Test Spark Hound").pay().pass_all();
    s.pass_all();
    assert_ne!(s.kind(), ChoiceKind::PayUnlessCost);
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::Triggered { ability, .. } if ability.granted)),
        0
    );
}

// CR 603.3d / 601.2c: the target is chosen as the reflexive ability goes on the stack, after
// the spell that made it has done everything else — so it may be something only that made
// legal: here the creature the spell has just returned to the battlefield. CR 603.12: "[do
// X]. When you do, …" triggers only if X happened.
#[test]
fn cr_603_3d_its_target_can_be_what_the_resolution_made_legal() {
    let wind = card(
        "Test Second Wind",
        "1 B",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | TgtPrompt$ Select target creature card in your graveyard | SubAbility$ DBImm | SpellDescription$ Text.\n\
         SVar:DBImm:DB$ ImmediateTrigger | Execute$ DBCounter | TriggerDescription$ Text.\n\
         SVar:DBCounter:DB$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1",
        "Return target creature card from your graveyard to the battlefield. When you do, put a +1/+1 counter on target creature.",
    );
    let bear = card("Test Reflex Bear", "1 G", "Creature Bear", "PT:2/2", "");
    assert_eq!(
        text(&[&wind], "Test Second Wind"),
        "Return target creature card from your graveyard to the battlefield. When you do, put \
         a +1/+1 counter on target creature."
    );
    let mut sc = scenario(&[&wind, &bear]);
    sc.cards(P0, Zone::Battlefield, &["Swamp", "Swamp"]);
    sc.card(P0, Zone::Graveyard, "Test Reflex Bear");
    sc.card(P0, Zone::Hand, "Test Second Wind");
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    let in_yard = s.find(P0, Zone::Graveyard, "Test Reflex Bear").unwrap();
    s.cast("Test Second Wind")
        .target_object(in_yard)
        .pay()
        .pass_all();
    // The spell is gone; the bear is a new object on the battlefield, and the reflexive
    // ability asks for its target now.
    let bear = s
        .find(P0, Zone::Battlefield, "Test Reflex Bear")
        .expect("returned");
    assert!(
        s.has(|_, o| matches!(o, OptionDesc::Target { target: engine_core::stack::Target::Object(t) } if *t == bear)),
        "the returned creature is a legal target"
    );
    s.target_object(bear);
    s.pass_all();
    assert_eq!(plus_ones(&s, bear), 1);
}

// "Whenever a creature attacks, you may pay {1}. When you do, put a +1/+1 counter on that
// creature": what the reflexive ability refers to is fixed as it is created (CR 603.7c).
#[test]
fn cr_603_7c_that_creature_is_the_attacker() {
    let anointer = card(
        "Test Anointer",
        "3 W",
        "Creature Angel",
        "PT:2/2\n\
         T:Mode$ Attacks | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ TrigImm | TriggerDescription$ Text.\n\
         SVar:TrigImm:AB$ ImmediateTrigger | Cost$ 1 | Execute$ TrigCounter | RememberObjects$ TriggeredAttackerLKICopy | TriggerDescription$ Text.\n\
         SVar:TrigCounter:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ 1 | Defined$ DelayTriggerRememberedLKI",
        "Whenever a creature attacks, you may pay {1}. When you do, put a +1/+1 counter on that creature.",
    );
    let bear = card("Test Reflex Bear", "1 G", "Creature Bear", "PT:2/2", "");
    let mut sc = scenario(&[&anointer, &bear]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Plains", "Test Anointer", "Test Reflex Bear"],
    );
    sc.turn(P0, Step::BeginningOfCombat);
    let mut s = Script::new(sc.build());
    let bear = s.find(P0, Zone::Battlefield, "Test Reflex Bear").unwrap();
    // Declare the bear alone as an attacker.
    for _ in 0..50 {
        if s.kind() == ChoiceKind::DeclareAttackers {
            break;
        }
        s.pass();
    }
    while s.next.is_some() && s.kind() == ChoiceKind::DeclareAttackers {
        let pick = if s
            .options()
            .iter()
            .any(|o| matches!(o, OptionDesc::Attack { attacker: a, .. } if *a == bear))
        {
            vec![0]
        } else {
            vec![]
        };
        s.respond(Response::Pick(pick));
    }
    answer_pay(&mut s, true);
    s.pass_all();
    assert_eq!(plus_ones(&s, bear), 1, "that creature: the attacker");
}

// "When you discard a nonland card this way": checked as the instruction is reached (CR
// 603.12), on what was just done.
#[test]
fn cr_603_12_when_it_happens_this_way() {
    let teo = card(
        "Test Rummager",
        "2 U",
        "Sorcery",
        "A:SP$ Draw | NumCards$ 1 | SubAbility$ DBDiscard | SpellDescription$ Text.\n\
         SVar:DBDiscard:DB$ Discard | Defined$ You | NumCards$ 1 | Mode$ TgtChoose | RememberDiscarded$ True | SubAbility$ DBImm\n\
         SVar:DBImm:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Card.nonLand | ConditionCompare$ GE1 | Execute$ TrigDraw | SubAbility$ DBCleanup | TriggerDescription$ Text.\n\
         SVar:TrigDraw:DB$ Draw | ValidTgts$ Player | NumCards$ 1\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "Draw a card, then discard a card. When you discard a nonland card this way, target player draws a card.",
    );
    let bear = card("Test Reflex Bear", "1 G", "Creature Bear", "PT:2/2", "");
    let run = |discard: &str| -> bool {
        let mut sc = scenario(&[&teo, &bear]);
        sc.cards(P0, Zone::Battlefield, &["Island", "Island", "Island"]);
        sc.card(P0, Zone::Hand, "Test Rummager");
        sc.card(P0, Zone::Hand, discard);
        let mut s = Script::new(sc.build());
        s.cast("Test Rummager").pay().pass_all();
        let id = s.find(P0, Zone::Hand, discard).unwrap();
        s.pick(
            "discard",
            |_, o| matches!(o, OptionDesc::Card { card } if *card == id),
        );
        s.has(|_, o| matches!(o, OptionDesc::Target { .. }))
    };
    assert!(
        run("Test Reflex Bear"),
        "a nonland card: it triggers, a target is asked"
    );
    assert!(!run("Mountain"), "a land: nothing");
}

// CR 603.12: "Sacrifice a creature. When you do, …" — with nothing to sacrifice, nothing was
// done and nothing triggers (the reflexive ability waits for that action, not for the
// instruction being reached).
#[test]
fn cr_603_12_nothing_done_nothing_triggers() {
    let offering = card(
        "Test Offering",
        "B",
        "Sorcery",
        "A:SP$ Sacrifice | SacValid$ Creature | Defined$ You | SubAbility$ DBImm | SpellDescription$ Text.\n\
         SVar:DBImm:DB$ ImmediateTrigger | Execute$ TrigDraw | TriggerDescription$ Text.\n\
         SVar:TrigDraw:DB$ Draw | ValidTgts$ Player | NumCards$ 2",
        "Sacrifice a creature. When you do, target player draws two cards.",
    );
    let bear = card("Test Reflex Bear", "1 G", "Creature Bear", "PT:2/2", "");
    assert_eq!(
        text(&[&offering], "Test Offering"),
        "Sacrifice a creature. When you do, target player draws two cards."
    );
    let run = |with_bear: bool| -> bool {
        let mut sc = scenario(&[&offering, &bear]);
        sc.cards(P0, Zone::Battlefield, &["Swamp"]);
        if with_bear {
            sc.card(P0, Zone::Battlefield, "Test Reflex Bear");
        }
        sc.card(P0, Zone::Hand, "Test Offering");
        let mut s = Script::new(sc.build());
        s.cast("Test Offering").pay().pass_all();
        if s.kind() != ChoiceKind::Priority && !s.has(|_, o| matches!(o, OptionDesc::Target { .. }))
        {
            s.respond(Response::Pick(vec![0]));
        }
        s.has(|_, o| matches!(o, OptionDesc::Target { .. }))
    };
    assert!(run(true), "a creature was sacrificed: it triggers");
    assert!(!run(false), "nothing to sacrifice: nothing");
}

// Invariant 15: what stays blocked, by name.
#[test]
fn reflexive_shapes_left_blocked() {
    let many = card(
        "Test Many Times",
        "R",
        "Sorcery",
        "A:SP$ Mill | NumCards$ 3 | Defined$ You | RememberMilled$ True | SubAbility$ DBImm | SpellDescription$ Text.\n\
         SVar:DBImm:DB$ ImmediateTrigger | TriggerAmount$ Remembered$Amount | Execute$ TrigDmg | SubAbility$ DBCleanup | TriggerDescription$ Text.\n\
         SVar:TrigDmg:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 1\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "Mill three cards. For each card milled this way, when you do, this spell deals 1 damage to any target.",
    );
    let b = forge_test_blockers(&many);
    assert!(
        b.iter()
            .any(|x| x.starts_with("ImmediateTrigger:TriggerAmount")),
        "{b:?}"
    );
}

// CR 603.12 with 603.7e and 113.7a: "When this land enters, sacrifice it. When you do, …" —
// the reflexive ability's source is the land, gone before the ability is even made; it is
// made because the sacrifice happened (Forge: the sacrificed card is remembered), it goes on
// the stack after the trigger that made it, and works without its source.
#[test]
fn cr_603_12_its_source_is_gone_before_it_is_made() {
    let overlook = card(
        "Test Overlook",
        "no cost",
        "Land",
        "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ DBSacrifice | TriggerDescription$ Text.\n\
         SVar:DBSacrifice:DB$ Sacrifice | RememberSacrificed$ True | SubAbility$ DBImm\n\
         SVar:DBImm:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Card | Execute$ DBGain | SubAbility$ DBCleanup | TriggerDescription$ Text.\n\
         SVar:DBGain:DB$ GainLife | Defined$ You | LifeAmount$ 1 | SubAbility$ DBDraw\n\
         SVar:DBDraw:DB$ Draw | Defined$ You | NumCards$ 1\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "When this land enters, it is sacrificed. When it is, you gain 1 life and draw a card.",
    );
    assert_eq!(
        text(&[&overlook], "Test Overlook"),
        "When this land enters, sacrifice this land. When you do, you gain 1 life. Then draw a \
         card."
    );
    let mut sc = scenario(&[&overlook]);
    sc.card(P0, Zone::Hand, "Test Overlook");
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    let land = s.find(P0, Zone::Hand, "Test Overlook").unwrap();
    s.pick(
        "play it",
        |_, o| matches!(o, OptionDesc::PlayLand { card, .. } if *card == land),
    );
    let hand = s.st.zones.list(Zone::Hand, P0).len();
    // The enters trigger resolves: the land is sacrificed, the reflexive one is made.
    s.pass_all();
    assert!(
        s.find(P0, Zone::Graveyard, "Test Overlook").is_some(),
        "sacrificed"
    );
    assert_eq!(s.st.stack.len(), 1, "the reflexive ability, on the stack");
    let top = player_view(&s.st, P1).stack.last().cloned().unwrap();
    assert_eq!(top.controller, P0);
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 41);
    assert_eq!(s.st.zones.list(Zone::Hand, P0).len(), hand + 1);
    let seen = EventView::new(&st0, Seat::Player(P1)).redact(&s.events);
    assert!(seen.iter().any(|e| matches!(
        e,
        Event::AbilityActivated { triggered: true, text, .. } if text.granted
    )));
}

// CR 603.12: "You may search your library for a land card … When you do, …" — declining is
// not doing: nothing triggers (the "may" answer is an event, but no action was taken).
#[test]
fn cr_603_12_a_declined_may_is_no_doing() {
    let scout = card(
        "Test Path Scout",
        "1 G",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Land | ChangeNum$ 1 | Optional$ True | SubAbility$ DBImm | SpellDescription$ Text.\n\
         SVar:DBImm:DB$ ImmediateTrigger | Execute$ DBDraw | TriggerDescription$ Text.\n\
         SVar:DBDraw:DB$ Draw | ValidTgts$ Player | NumCards$ 1",
        "You may search your library for a land card, put it into your hand, then shuffle. When you do, target player draws a card.",
    );
    let run = |accept: bool| -> bool {
        let mut sc = scenario(&[&scout]);
        sc.cards(P0, Zone::Battlefield, &["Forest", "Forest"]);
        sc.card(P0, Zone::Hand, "Test Path Scout");
        let mut s = Script::new(sc.build());
        s.cast("Test Path Scout").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        let want = if accept {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        };
        s.pick("may", |_, o| *o == want);
        for _ in 0..10 {
            if s.next.is_none() || s.has(|_, o| matches!(o, OptionDesc::Target { .. })) {
                break;
            }
            if s.kind() == ChoiceKind::Priority {
                if s.st.stack.is_empty() {
                    break;
                }
                s.pass();
            } else {
                s.respond(Response::Pick(vec![0]));
            }
        }
        s.has(|_, o| matches!(o, OptionDesc::Target { .. }))
    };
    assert!(run(true), "searched: it triggers, a target is asked");
    assert!(!run(false), "declined: nothing");
}

// CR 603.7d: a reflexive ability a spell makes has that spell as its source; by the time it
// resolves the spell is gone (a new object in the graveyard), and "this spell deals 3
// damage" is still dealt (CR 113.7a: the source can still perform the action).
#[test]
fn cr_603_7d_a_spell_s_reflexive_ability_deals_its_damage() {
    let fizz = card(
        "Test Hypothesis",
        "1 R",
        "Instant",
        "A:SP$ Draw | NumCards$ 1 | SubAbility$ DBImm | SpellDescription$ Text.\n\
         SVar:DBImm:DB$ ImmediateTrigger | UnlessCost$ 1 | UnlessPayer$ You | UnlessSwitched$ True | Execute$ DBDamage | TriggerDescription$ Text.\n\
         SVar:DBDamage:DB$ DealDamage | ValidTgts$ Creature | NumDmg$ 3",
        "Draw a card. Then you may pay {1}. When you do, this spell deals 3 damage to target creature.",
    );
    let bear = card("Test Reflex Bear", "1 G", "Creature Bear", "PT:2/2", "");
    let mut sc = scenario(&[&fizz, &bear]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test Hypothesis");
    sc.card(P1, Zone::Battlefield, "Test Reflex Bear");
    let mut s = Script::new(sc.build());
    let bear = s.find(P1, Zone::Battlefield, "Test Reflex Bear").unwrap();
    s.cast("Test Hypothesis").pay().pass_all();
    answer_pay(&mut s, true);
    s.target_object(bear);
    s.pass_all();
    assert!(
        s.find(P1, Zone::Graveyard, "Test Reflex Bear").is_some(),
        "3 damage: the bear died"
    );
}
