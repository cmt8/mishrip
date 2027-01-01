//! D-107 part 3: countering activated and triggered abilities (Forge `Counter` with
//! `TargetType$ Activated` / `Triggered`), and "counter that spell" of a trigger on a spell
//! being cast (`Defined$ TriggeredSpellAbility`). Invented cards in Forge's script format,
//! compiled the way real ones are, then played.
//! Rules text: docs/rules-notes/d107-counter-ability.md.

use engine_core::client::{EventView, Seat};
use engine_core::events::{Event, StackExit};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

/// "Counter target activated ability."
fn stifle() -> String {
    card(
        "Test Stifle",
        "U",
        "Instant",
        "A:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | TgtPrompt$ Select target activated ability | SpellDescription$ Counter target activated ability.",
    )
}

/// "Counter target triggered ability."
fn trigger_stopper() -> String {
    card(
        "Test Trigger Stopper",
        "U",
        "Instant",
        "A:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | TgtPrompt$ Select target triggered ability | SpellDescription$ Counter target triggered ability.",
    )
}

/// "Counter target spell, activated ability, or triggered ability."
fn disallow() -> String {
    card(
        "Test Disallow",
        "1 U U",
        "Instant",
        "A:SP$ Counter | TargetType$ Spell,Activated,Triggered | ValidTgts$ Card,Emblem | TgtPrompt$ Select target spell or ability | SpellDescription$ Counter target spell, activated ability, or triggered ability.",
    )
}

/// "{1}: You gain 3 life."
fn gizmo() -> String {
    card(
        "Test Gizmo",
        "1",
        "Artifact",
        "A:AB$ GainLife | Cost$ 1 | LifeAmount$ 3 | SpellDescription$ You gain 3 life.",
    )
}

/// "{T}: Add {C}." (a mana ability: never on the stack)
fn rock() -> String {
    card(
        "Test Mana Rock",
        "1",
        "Artifact",
        "A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Add {C}.",
    )
}

/// "When this creature enters, you gain 2 life."
fn healer() -> String {
    card(
        "Test Healer",
        "1 W",
        "Creature Cleric",
        "PT:2/2\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigGain | TriggerDescription$ When this enters, you gain 2 life.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 2",
    )
}

/// "When a player casts a spell, counter that spell and sacrifice this artifact." (In the
/// order of the script; the real cards of this shape say "sacrifice … and counter …" and are
/// in `SCRIPT_DIFFERS`.)
fn idol() -> String {
    card(
        "Test Hesitant Idol",
        "1",
        "Artifact",
        "T:Mode$ SpellCast | ValidCard$ Card | Execute$ TrigCounter | TriggerZones$ Battlefield | TriggerDescription$ When a player casts a spell, counter that spell and sacrifice this artifact.\n\
         SVar:TrigCounter:DB$ Counter | Defined$ TriggeredSpellAbility | SubAbility$ DBSac\n\
         SVar:DBSac:DB$ Sacrifice | SacValid$ Self",
    )
}

fn scenario(cards: &[String]) -> Scenario {
    let all: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 31);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Island", "Island", "Plains", "Plains"],
    );
    sc
}

fn settle(s: &mut Script) {
    for _ in 0..20 {
        s.pass_all();
        while matches!(s.decision().prim, Primitive::Order) {
            let n = s.options().len();
            s.respond(Response::Order((0..n).collect()));
        }
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty: {:?}", s.decision());
}

fn life(s: &Script, p: PlayerId) -> i32 {
    s.st.players[p.0 as usize].life
}

fn top(s: &Script) -> ObjectId {
    s.st.stack.last().expect("something on the stack").id
}

// CR 701.6a, 701.6b (2026-11-06): to counter an ability is to remove it from the stack: it
// doesn't resolve and none of its effects occur; the cost stays paid.
#[test]
fn a_countered_activated_ability_does_nothing_and_its_cost_stays_paid() {
    let mut sc = scenario(&[stifle(), gizmo()]);
    sc.card(P0, Zone::Battlefield, "Test Gizmo");
    sc.card(P0, Zone::Hand, "Test Stifle");
    let start = sc.build();
    let mut s = Script::new(start.clone());
    let before = life(&s, P0);
    s.activate("Test Gizmo").pay();
    assert_eq!(s.st.stack.len(), 1, "the ability is on the stack");
    let ability = top(&s);
    let untapped =
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Island" || s.name(id) == "Plains")
            .filter(|&&id| !s.st.object(id).tapped)
            .count();
    s.cast("Test Stifle").target_object(ability).pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before, "it never resolved");
    assert!(
        s.count(|e| matches!(
            e,
            Event::AbilityRemoved { ability: a, reason: StackExit::Countered } if *a == ability
        )) == 1
    );
    assert!(s.count(|e| matches!(e, Event::Countered { object } if *object == ability)) == 1);
    // The cost of the ability ({1}) and of the Stifle ({U}) were paid, and stay paid.
    let now =
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Island" || s.name(id) == "Plains")
            .filter(|&&id| !s.st.object(id).tapped)
            .count();
    assert_eq!(
        untapped - now,
        1,
        "the Stifle's mana; the ability's was already spent"
    );
    assert!(now <= 3);
}

// A triggered ability can be countered by a card that says "triggered": it just goes away.
#[test]
fn a_countered_triggered_ability_just_goes_away() {
    let mut sc = scenario(&[trigger_stopper(), healer()]);
    sc.card(P0, Zone::Hand, "Test Healer");
    sc.card(P0, Zone::Hand, "Test Trigger Stopper");
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Healer").pay().pass_all();
    // The Healer is on the battlefield; its trigger is on the stack.
    assert_eq!(s.st.stack.len(), 1);
    let trigger = top(&s);
    s.cast("Test Trigger Stopper").target_object(trigger).pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before, "no 2 life");
    assert!(
        s.count(|e| matches!(
            e,
            Event::AbilityRemoved {
                reason: StackExit::Countered,
                ..
            }
        )) == 1
    );
    // The Healer is still there.
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .any(|&id| s.name(id) == "Test Healer")
    );
}

// "Counter target activated ability" is not offered a triggered one, nor a spell.
#[test]
fn only_the_kind_it_says_is_a_target() {
    let mut sc = scenario(&[stifle(), healer(), gizmo()]);
    sc.card(P0, Zone::Hand, "Test Healer");
    sc.card(P0, Zone::Hand, "Test Stifle");
    let mut s = Script::new(sc.build());
    s.cast("Test Healer").pay().pass_all();
    // Only the Healer's trigger is on the stack: nothing for the Stifle to target.
    assert!(!s.can_cast("Test Stifle"));
}

// CR 113.4, 605.3b: a mana ability never uses the stack, so it can't be countered: nothing
// to target, even right after one was activated.
#[test]
fn a_mana_ability_is_never_a_target() {
    let mut sc = scenario(&[stifle(), rock()]);
    sc.card(P0, Zone::Battlefield, "Test Mana Rock");
    sc.card(P0, Zone::Hand, "Test Stifle");
    let mut s = Script::new(sc.build());
    s.tap("Test Mana Rock", engine_core::mana::ManaType::Colorless);
    assert!(s.st.stack.is_empty(), "mana abilities resolve immediately");
    assert!(!s.can_cast("Test Stifle"));
}

// "Counter target spell, activated ability, or triggered ability": all three kinds.
#[test]
fn a_spell_an_activated_and_a_triggered_ability_can_all_be_targets() {
    let mut sc = scenario(&[disallow(), gizmo(), healer()]);
    sc.cards(P0, Zone::Battlefield, &["Island"; 4]);
    sc.card(P0, Zone::Battlefield, "Test Gizmo");
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Healer",
            "Test Disallow",
            "Test Disallow",
            "Test Disallow",
        ],
    );
    let mut s = Script::new(sc.build());
    // The spell: the Healer on the stack.
    s.cast("Test Healer").pay();
    let spell = top(&s);
    s.cast("Test Disallow").target_object(spell).pay();
    settle(&mut s);
    assert!(
        !s.st
            .zones
            .battlefield
            .iter()
            .any(|&id| s.name(id) == "Test Healer")
    );
    // The activated ability.
    let before = life(&s, P0);
    s.activate("Test Gizmo").pay();
    let ability = top(&s);
    s.cast("Test Disallow").target_object(ability).pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before);
}

// CR 701.6a (2026-11-06): "When a player casts a spell, counter that spell" (`Defined$
// TriggeredSpellAbility`): the cast spell goes to its owner's graveyard.
#[test]
fn counter_that_spell_of_a_cast_trigger() {
    let mut sc = scenario(&[idol(), healer()]);
    sc.card(P0, Zone::Battlefield, "Test Hesitant Idol");
    sc.card(P0, Zone::Hand, "Test Healer");
    let mut s = Script::new(sc.build());
    s.cast("Test Healer").pay();
    settle(&mut s);
    assert!(
        !s.st
            .zones
            .battlefield
            .iter()
            .any(|&id| s.name(id) == "Test Healer"),
        "countered"
    );
    assert!(
        s.st.zones.graveyards[0]
            .iter()
            .any(|&id| s.name(id) == "Test Healer"),
        "in its owner's graveyard"
    );
    assert!(
        !s.st
            .zones
            .battlefield
            .iter()
            .any(|&id| s.name(id) == "Test Hesitant Idol"),
        "sacrificed"
    );
}

// What the opponent sees: that the ability was countered (public objects on the stack).
#[test]
fn the_opponent_is_told_an_ability_was_countered() {
    let mut sc = scenario(&[stifle(), gizmo()]);
    sc.card(P0, Zone::Battlefield, "Test Gizmo");
    sc.card(P0, Zone::Hand, "Test Stifle");
    let start = sc.build();
    let mut s = Script::new(start.clone());
    s.activate("Test Gizmo").pay();
    let ability = top(&s);
    s.cast("Test Stifle").target_object(ability).pay();
    settle(&mut s);
    let theirs = EventView::new(&start, Seat::Player(P1)).redact(&s.events);
    assert!(
        theirs
            .iter()
            .any(|e| matches!(e, Event::Countered { object } if *object == ability))
    );
    assert!(theirs.iter().any(|e| matches!(
        e,
        Event::AbilityRemoved { ability: a, reason: StackExit::Countered } if *a == ability
    )));
    let _ = (ChoiceKind::Priority, P1);
}

// The text.
#[test]
fn the_text_of_countering_abilities() {
    for (c, name, expect) in [
        (stifle(), "Test Stifle", "counter target activated ability"),
        (
            trigger_stopper(),
            "Test Trigger Stopper",
            "counter target triggered ability",
        ),
        (
            disallow(),
            "Test Disallow",
            "counter target spell or ability",
        ),
    ] {
        let cat = forge_test_catalog(&[&c], &[]);
        let id = cat.find(name).unwrap();
        let text =
            card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
                .join(" ")
                .to_lowercase();
        assert!(text.contains(expect), "{text}");
    }
}

// Not built: a source type ("from an artifact source"), a condition on the ability's targets.
#[test]
fn a_source_restriction_stays_blocked() {
    let c = card(
        "Test Ouphe",
        "1",
        "Creature Ouphe",
        "PT:1/1\nA:AB$ Counter | Cost$ 1 G T | TargetType$ Activated | TgtPrompt$ Select target activated ability from an artifact source | ValidTgts$ Artifact | SpellDescription$ Counter target activated ability from an artifact source.",
    );
    let b = forge_test_blockers(&c);
    assert!(
        b.iter().any(|b| b.contains("Counter:ability target")),
        "{b:?}"
    );
}

// The text: what a cast trigger counters is a spell, also inside an emblem's quoted ability.
#[test]
fn a_cast_trigger_counters_that_spell_in_its_text() {
    let emblem = card(
        "Test Silence Emblem",
        "U",
        "Sorcery",
        "A:SP$ Effect | Name$ Emblem — Test Silence | Triggers$ TrigCast | Duration$ Permanent | SpellDescription$ You get an emblem.\n\
         SVar:TrigCast:Mode$ SpellCast | ValidActivatingPlayer$ Opponent | TriggerZones$ Command | Execute$ DBCounter | TriggerDescription$ Whenever an opponent casts a spell, counter that spell.\n\
         SVar:DBCounter:DB$ Counter | Defined$ TriggeredSpellAbility",
    );
    for (c, name) in [
        (idol(), "Test Hesitant Idol"),
        (emblem, "Test Silence Emblem"),
    ] {
        let cat = forge_test_catalog(&[&c], &[]);
        let id = cat.find(name).unwrap();
        let text =
            card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
                .join(" ");
        assert!(text.contains("counter that spell"), "{text}");
        assert!(!text.contains("spell or ability"), "{text}");
    }
}

// "Counter target spell or activated ability" (a spell and only one kind of ability) has no
// target filter here: it stays blocked by name rather than taking every ability.
#[test]
fn a_spell_and_one_kind_of_ability_stays_blocked() {
    for kinds in ["Spell,Activated", "Spell,Triggered"] {
        let c = card(
            "Test Half Disallow",
            "1 U U",
            "Instant",
            &format!(
                "A:SP$ Counter | TargetType$ {kinds} | ValidTgts$ Card,Emblem | SpellDescription$ Text."
            ),
        );
        let b = forge_test_blockers(&c);
        assert!(
            b.iter().any(|b| b == "Counter:TargetType"),
            "{kinds}: {b:?}"
        );
    }
}

/// "You get an emblem with "Whenever you cast a spell, you gain 1 life.""
fn chime() -> String {
    card(
        "Test Chime Emblem",
        "W",
        "Sorcery",
        "A:SP$ Effect | Name$ Emblem — Test Chime | Triggers$ TrigCast | Duration$ Permanent | SpellDescription$ You get an emblem.\n\
         SVar:TrigCast:Mode$ SpellCast | ValidActivatingPlayer$ You | TriggerZones$ Command | Execute$ DBGain | TriggerDescription$ Whenever you cast a spell, you gain 1 life.\n\
         SVar:DBGain:DB$ GainLife | LifeAmount$ 1",
    )
}

/// "Counter target activated or triggered ability" of any source (`Card,Emblem`).
fn trickbind() -> String {
    card(
        "Test Trickbind",
        "U",
        "Instant",
        "A:SP$ Counter | TargetType$ Activated,Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.",
    )
}

// Forge's `ValidTgts$ Card` against an ability is about its source, and an emblem is no card
// (`Card.isValid`: "Card" fails for immutable objects; CR 114.5 (2026-11-06): "An emblem is
// neither a card nor a permanent"): `Card` can't target an emblem's triggered ability (CR
// 113.1c, 114.4: an ability of an emblem is an object on the stack like any other),
// `Card,Emblem` can.
#[test]
fn an_emblems_trigger_is_a_target_only_if_emblems_are_named() {
    let mut sc = scenario(&[chime(), healer(), trigger_stopper(), trickbind()]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Plains", "Plains"]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Chime Emblem",
            "Test Healer",
            "Test Trigger Stopper",
            "Test Trickbind",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Chime Emblem").pay();
    settle(&mut s);
    let before = life(&s, P0);
    s.cast("Test Healer").pay();
    // The emblem's trigger is on the stack above the Healer.
    assert_eq!(s.st.stack.len(), 2);
    let trigger = top(&s);
    let source = match &s.st.stack.last().unwrap().kind {
        engine_core::stack::StackKind::Ability { source, .. } => *source,
        k => panic!("{k:?}"),
    };
    assert!(s.st.object(source).emblem.is_some(), "the emblem's");
    assert!(!s.can_cast("Test Trigger Stopper"), "`Card`: no target");
    s.cast("Test Trickbind").target_object(trigger).pay();
    settle(&mut s);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::AbilityRemoved { ability, reason: StackExit::Countered } if *ability == trigger
        )),
        1
    );
    // Casting the Trickbind triggered the emblem again (1 life), the Healer's own trigger
    // gave 2; the countered trigger gave nothing.
    assert_eq!(life(&s, P0), before + 1 + 2);
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .any(|&id| s.name(id) == "Test Healer")
    );
}

// CR 101.2, 701.6a (2026-11-06): "counter target spell, activated ability, or triggered
// ability" aimed at a spell that can't be countered does nothing to it; aimed at a triggered
// ability, the ability is removed.
#[test]
fn disallow_against_an_uncounterable_spell_and_a_trigger() {
    let word = card(
        "Test Unstoppable Word",
        "W",
        "Instant",
        "R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\n\
         A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[disallow(), healer(), word]);
    sc.cards(P0, Zone::Battlefield, &["Island"; 4]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Unstoppable Word",
            "Test Healer",
            "Test Disallow",
            "Test Disallow",
        ],
    );
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Unstoppable Word").pay();
    let word = top(&s);
    s.cast("Test Disallow").target_object(word).pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 3, "the Word resolved");
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
    // The Healer's trigger.
    s.cast("Test Healer").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let trigger = top(&s);
    s.cast("Test Disallow").target_object(trigger).pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 3, "no 2 life");
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::AbilityRemoved { ability, reason: StackExit::Countered } if *ability == trigger
        )),
        1
    );
}

// CR 115.5 (2026-11-06): "A spell or ability on the stack is an illegal target for itself."
// With nothing else on the stack, neither "counter target spell, activated ability, or
// triggered ability" nor an activated "counter target activated ability" has a target; with
// one other activated ability there, that one is the only target.
#[test]
fn a_counter_is_never_its_own_target() {
    let snuffer = card(
        "Test Snuffer",
        "1",
        "Artifact",
        "A:AB$ Counter | Cost$ 1 | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Counter target activated ability.",
    );
    let mut sc = scenario(&[disallow(), gizmo(), snuffer]);
    sc.cards(P0, Zone::Battlefield, &["Test Gizmo", "Test Snuffer"]);
    sc.card(P0, Zone::Hand, "Test Disallow");
    let mut s = Script::new(sc.build());
    let snuffer_offered = |s: &Script| {
        s.has(|s, o| {
            matches!(o, engine_core::OptionDesc::ActivateAbility { source, .. } if s.name(*source) == "Test Snuffer")
        })
    };
    assert!(s.st.stack.is_empty());
    assert!(!s.can_cast("Test Disallow"), "no target but itself");
    assert!(!snuffer_offered(&s), "no target but itself");
    s.activate("Test Gizmo").pay();
    let gizmo = top(&s);
    assert!(snuffer_offered(&s));
    s.activate("Test Snuffer");
    let targets: Vec<&engine_core::OptionDesc> = s
        .options()
        .iter()
        .filter(|o| matches!(o, engine_core::OptionDesc::Target { .. }))
        .collect();
    assert_eq!(
        targets,
        [&engine_core::OptionDesc::Target {
            target: engine_core::stack::Target::Object(gizmo)
        }]
    );
}
