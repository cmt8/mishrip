//! D-204. CR 202.3, 608.2h, 707.10 (2026-11-06). Invented Forge scripts.
//! See docs/rules-notes/d204-spell-mana-value.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const PULSE: &str = "Name:Test Ridge Pulse\nManaCost:X X G\nTypes:Sorcery\n\
    A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const SPELL: &str = "Name:Test Ridge Gift\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BLOCK: &str = "Name:Test Ridge Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Ridge Bell\nManaCost:1\nTypes:Artifact\n\
    T:Mode$ SpellCast | ValidCard$ Sorcery | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
    SVar:Reward:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggeredSpellAbility$CardManaCostLKI\nOracle:Text.";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![PULSE, SPELL, BLOCK];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        204,
    );
    sc.turn(P, Step::PrecombatMain);
    sc.cards(P, Zone::Battlefield, &["Forest"; 7]);
    for p in [P, Q] {
        sc.library(p, "Forest", 12);
    }
    sc
}

#[test]
fn cr_202_3e_a_countered_spells_mana_value_counts_each_x_and_is_independent_of_cast_count() {
    let mut sc = scene(&[WATCH]);
    let src = sc.card(P, Zone::Battlefield, "Test Ridge Bell");
    sc.cards(P, Zone::Hand, &["Test Ridge Gift", "Test Ridge Pulse"]);
    sc.card(Q, Zone::Hand, "Test Ridge Stop");
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(src)).join(" ");
    assert!(text.contains("that spell's mana value"), "{text}");
    s.cast("Test Ridge Gift").pay().pass_all().pass_all();
    assert_eq!(s.st.player(P).life, 41);
    s.cast("Test Ridge Pulse").x(2).pay();
    assert_eq!(s.st.stack[1].facts.spell_mana_value, 5);
    assert_eq!(s.st.stack[1].facts.amount, 1);
    s.pass()
        .cast("Test Ridge Stop")
        .target("Test Ridge Pulse")
        .pay()
        .pass_all();
    assert!(s.find(P, Zone::Graveyard, "Test Ridge Pulse").is_some());
    let mut resumed = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut resumed] {
        game.pass_all();
        assert_eq!(game.st.player(P).life, 46);
        assert!(game.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}

#[test]
fn cr_707_10_spell_copies_keep_x_and_trigger_only_cast_or_copy_abilities() {
    let echo = "Name:Test Ridge Echo\nManaCost:0\nTypes:Instant\n\
        A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell.";
    for copies in [true, false] {
        let bell = WATCH.replace(
            "Mode$ SpellCast |",
            if copies {
                "Mode$ SpellCastOrCopy |"
            } else {
                "Mode$ SpellCast |"
            },
        );
        let mut sc = scene(&[&bell, echo]);
        sc.card(P, Zone::Battlefield, "Test Ridge Bell");
        sc.cards(P, Zone::Hand, &["Test Ridge Pulse", "Test Ridge Echo"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Ridge Pulse")
            .x(1)
            .pay()
            .cast("Test Ridge Echo")
            .target("Test Ridge Pulse")
            .pay()
            .pass_all();
        if copies {
            assert_eq!(s.st.stack.last().unwrap().facts.spell_mana_value, 3);
            s.pass_all();
        }
        s.pass_all().pass_all().pass_all();
        assert_eq!(s.st.player(P).life, if copies { 48 } else { 45 });
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn cr_608_2h_the_ability_itself_can_counter_the_spell_then_read_its_mana_value() {
    let bell=WATCH.replace("DB$ GainLife | LifeAmount$ X","DB$ Counter | Defined$ TriggeredSpellAbility | SubAbility$ Prize\nSVar:Prize:DB$ GainLife | LifeAmount$ TriggeredSpellAbility$CardManaCostLKI").replace("SVar:X:TriggeredSpellAbility$CardManaCostLKI\n","");
    let mut sc = scene(&[&bell]);
    sc.card(P, Zone::Battlefield, "Test Ridge Bell");
    sc.card(P, Zone::Hand, "Test Ridge Pulse");
    let mut s = Script::new(sc.build());
    s.cast("Test Ridge Pulse").x(2).pay().pass_all();
    assert_eq!(s.st.player(P).life, 45);
    assert!(s.st.stack.is_empty());
    assert!(s.find(P, Zone::Graveyard, "Test Ridge Pulse").is_some());
}

#[test]
fn cr_709_3a_a_condition_uses_only_the_half_cast() {
    let bell=WATCH.replace("ValidCard$ Sorcery","ValidCard$ Instant,Sorcery").replace("LifeAmount$ X","LifeAmount$ 6 | ConditionCheckSVar$ TriggeredSpellAbility$CardManaCostLKI | ConditionSVarCompare$ GE3").replace("SVar:X:TriggeredSpellAbility$CardManaCostLKI\n","");
    let split = "Name:Test Ridge East\nManaCost:1\nTypes:Instant\n\
        A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\n\
        Name:Test Ridge West\nManaCost:3\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
    for (face, life) in [("Test Ridge East", 40), ("Test Ridge West", 46)] {
        let mut sc = scene(&[&bell, split]);
        sc.card(P, Zone::Battlefield, "Test Ridge Bell");
        sc.card(P, Zone::Hand, "Test Ridge East // Test Ridge West");
        let mut s = Script::new(sc.build());
        s.cast_face(face).pay().pass_all();
        assert_eq!(s.st.player(P).life, life);
    }
}

const COUNTER: &str = "Name:Test Ridge Rescue\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | RememberCounteredCMC$ True | SubAbility$ Prize | SpellDescription$ Text.\n\
    SVar:Prize:DB$ Discover | Num$ X | SubAbility$ Clear\n\
    SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$RememberedNumber\nOracle:Text.";

#[test]
fn cr_608_2h_discover_after_a_counter_uses_the_spell_as_it_was_on_the_stack() {
    let mut sc = scene(&[COUNTER]);
    sc.cards(P, Zone::Hand, &["Test Ridge Pulse", "Test Ridge Rescue"]);
    sc.card(P, Zone::Library, "Test Ridge Gift");
    let mut s = Script::new(sc.build());
    s.cast("Test Ridge Pulse")
        .x(2)
        .pay()
        .cast("Test Ridge Rescue")
        .target("Test Ridge Pulse")
        .pay()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.respond(Response::Pick(vec![]));
    assert_eq!(
        s.count(|e| matches!(
            e,
            engine_core::Event::Discovered {
                player: P,
                amount: 5
            }
        )),
        1
    );
    assert!(s.find(P, Zone::Hand, "Test Ridge Gift").is_some());
}

#[test]
fn reject_an_undefined_event_and_unrelated_memory() {
    for bad in [
        WATCH.replace(
            "TriggeredSpellAbility$CardManaCostLKI",
            "TriggeredSpellAbility$CardManaCost",
        ),
        WATCH.replace(
            "Mode$ SpellCast | ValidCard$ Sorcery | ValidActivatingPlayer$ You",
            "Mode$ Drawn | ValidCard$ Card.YouOwn",
        ),
        PULSE.replace("Count$xPaid", "TriggeredSpellAbility$CardManaCostLKI"),
        COUNTER.replace("RememberCounteredCMC$ True | ", ""),
        COUNTER.replace("RememberCounteredCMC$ True", "RememberTargets$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

#[test]
fn cr_701_6a_a_spell_that_cannot_be_countered_still_supplies_its_value() {
    let source = "Name:Test Ridge Star\nManaCost:X G\nTypes:Sorcery\n\
        R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\n\
        A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
    let prize = COUNTER.replace("Discover | Num$ X", "Draw | NumCards$ X");
    let mut sc = scene(&[source, &prize]);
    sc.cards(P, Zone::Hand, &["Test Ridge Star", "Test Ridge Rescue"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Ridge Star")
        .x(2)
        .pay()
        .cast("Test Ridge Rescue")
        .target("Test Ridge Star")
        .pay()
        .pass_all();
    assert_eq!(s.st.player(P).drawn_this_turn, 3);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(P).life, 42);
}

#[test]
fn cr_707_10_a_copied_trigger_keeps_the_triggering_spell_when_it_leaves() {
    let mirror = "Name:Test Ridge Mirror\nManaCost:0\nTypes:Artifact\n\
        A:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\n\
        Oracle:Copy target triggered ability you control. You may choose new targets for the copy.";
    let mut sc = scene(&[WATCH, mirror]);
    sc.cards(
        P,
        Zone::Battlefield,
        &["Test Ridge Bell", "Test Ridge Mirror"],
    );
    sc.cards(P, Zone::Hand, &["Test Ridge Pulse", "Test Ridge Stop"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Ridge Pulse").x(1).pay();
    let trigger = s.st.stack[1].id;
    s.activate("Test Ridge Mirror")
        .target_object(trigger)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 3);
    s.cast("Test Ridge Stop")
        .target("Test Ridge Pulse")
        .pay()
        .pass_all();
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P).life, 46);
}

// D-1525. No persistent record is needed to read one target's value.
const CHARGE: &str = "Name:Test Ridge Dynamo\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | RememberCounteredCMC$ True | SubAbility$ Prize | SpellDescription$ Text.\n\
    SVar:Prize:DB$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ Value\n\
    SVar:Value:Count$RememberedNumber\nOracle:Counter target spell. You get an amount of {E} equal to its mana value.";
#[test]
fn cr_608_2h_energy_uses_the_targets_stack_value_even_if_the_counter_fails() {
    for protected in [false, true] {
        let star = if protected {
            PULSE.replace("A:SP$", "R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nA:SP$")
        } else {
            PULSE.to_string()
        };
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&star, CHARGE], &[]),
            1525,
        );
        sc.turn(P, Step::PrecombatMain);
        sc.cards(P, Zone::Battlefield, &["Forest"; 7]);
        for p in [P, Q] {
            sc.library(p, "Forest", 6);
        }
        sc.card(P, Zone::Hand, "Test Ridge Pulse");
        sc.card(Q, Zone::Hand, "Test Ridge Dynamo");
        let mut s = Script::new(sc.build());
        s.cast("Test Ridge Pulse")
            .x(2)
            .pay()
            .pass()
            .cast("Test Ridge Dynamo")
            .target("Test Ridge Pulse")
            .pay();
        let mut r = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut r] {
            g.pass_all();
            assert_eq!(
                g.st.player(Q).counters_of(card_model::CounterKind::ENERGY),
                5
            );
            assert_eq!(
                g.st.player(P).counters_of(card_model::CounterKind::ENERGY),
                0
            );
            assert_eq!(g.st.stack.len(), usize::from(protected));
        }
        assert_eq!(s.st.state_hash(), r.st.state_hash());
    }
}
#[test]
fn a_target_that_left_does_not_grant_energy() {
    let mut sc = scene(&[CHARGE]);
    sc.cards(
        P,
        Zone::Hand,
        &["Test Ridge Pulse", "Test Ridge Dynamo", "Test Ridge Stop"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Ridge Pulse")
        .x(1)
        .pay()
        .cast("Test Ridge Dynamo")
        .target("Test Ridge Pulse")
        .pay()
        .cast("Test Ridge Stop")
        .target("Test Ridge Pulse")
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.st.player(P).counters_of(card_model::CounterKind::ENERGY),
        0
    );
}
#[test]
fn a_different_remembered_value_or_a_later_reader_needs_its_own_support() {
    assert!(
        forge_test_blockers(CHARGE).is_empty(),
        "{:?}",
        forge_test_blockers(CHARGE)
    );
    for bad in [
        CHARGE.replace("RememberCounteredCMC$ True", "RememberCounteredCMC$ False"),
        CHARGE.replace("Count$RememberedNumber", "Count$Remembered"),
        CHARGE.replace(
            "CounterNum$ Value",
            "CounterNum$ Value | SubAbility$ Again\nSVar:Again:DB$ Draw | NumCards$ Value",
        ),
        CHARGE.replace("CounterType$ ENERGY", "CounterType$ POISON"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
