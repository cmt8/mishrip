//! CR 502.3, 614.10a (2026-11-06). Invented cards in Forge's format.
//! See docs/rules-notes/d134-untap.md.

use card_model::{ContinuousEffect, CounterKind};
use engine_core::actions::{GameAction, execute};
use engine_core::events::TapCause;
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
const P2: PlayerId = PlayerId(2);

const SCOUT: &str = "Name:Test Snow Scout\nManaCost:G\nTypes:Creature Soldier\nPT:2/2\nOracle:";
const PHASER: &str =
    "Name:Test Snow Mirage\nManaCost:U\nTypes:Creature Illusion\nPT:2/2\nK:Phasing\nOracle:";
const FROST: &str = "Name:Test Frost\nManaCost:U\nTypes:Instant\n\
    A:SP$ Tap | ValidTgts$ Creature | SubAbility$ DBIce | SpellDescription$ Text.\n\
    SVar:DBIce:DB$ Pump | Defined$ Targeted | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent\n\
    Oracle:Tap target creature. It doesn't untap during its controller's next untap step.";
const SNOW: &str = "Name:Test Snow\nManaCost:U\nTypes:Instant\n\
    A:SP$ Pump | ValidTgts$ Creature | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const THAW: &str = "Name:Test Thaw\nManaCost:U\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SKIP: &str = "Name:Test Hibernation\nManaCost:U\nTypes:Instant\nA:SP$ SkipPhase | Defined$ You | Step$ Untap | SpellDescription$ Text.\nOracle:You skip your next untap step.";
const FADE: &str = "Name:Test Snow Fade\nManaCost:U\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scenario(players: u8, extra: &[&str]) -> Scenario {
    let mut cards = vec![SCOUT, PHASER, FROST, SNOW, THAW, SKIP, FADE];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&cards, &[]),
        134,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 16);
    }
    sc.cards(P0, Zone::Battlefield, &["Island"; 5]);
    sc.turn(P0, Step::PostcombatMain);
    sc
}

fn advance(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..180 {
        if done(s) {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected choice {kind:?}"),
        };
    }
    panic!("couldn't reach step")
}

fn upkeep(s: &mut Script, player: PlayerId) {
    advance(s, |s| {
        s.st.turn.active == player
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
    });
}

fn restricted(s: &Script, id: ObjectId) -> bool {
    player_view(&s.st, P1)
        .lasting
        .iter()
        .any(|e| e.about == Some(id))
}

fn text(s: &Script, name: &str) -> String {
    let cat = &s.st.catalog;
    card_model::describe::rules_text(cat.get(cat.find(name).unwrap())).join(" ")
}

fn frost(s: &mut Script, id: ObjectId) {
    s.cast("Test Frost").target_object(id).pay().pass_all();
    assert!(s.st.object(id).tapped && restricted(s, id));
}

// CR 502.3, 611.2a. A tapped creature is a legal target. Both rules expire
// on its controller's next untap step, including across a save/load.
#[test]
fn two_restrictions_use_one_step() {
    let mut sc = scenario(2, &[]);
    let a = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
    let b = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
    sc.tapped(a);
    sc.tapped(b);
    sc.cards(P0, Zone::Hand, &["Test Frost"; 2]);
    let mut s = Script::new(sc.build());
    frost(&mut s, a);
    frost(&mut s, a);
    assert_eq!(s.st.lasting.len(), 2);
    assert!(
        text(&s, "Test Frost").contains("doesn't untap during its controller's next untap step")
    );
    assert!(!text(&s, "Test Frost").contains("rest of the game"));
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        upkeep(g, P1);
        assert!(g.st.object(a).tapped && !g.st.object(b).tapped);
        assert!(!restricted(g, a));
        upkeep(g, P0);
        upkeep(g, P1);
        assert!(!g.st.object(a).tapped);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

// CR 502.3, 701.26. This isn't a prohibition on other untap actions and
// doesn't wait for a future attempt if already untapped as the step begins.
#[test]
fn other_untaps_still_work_and_the_step_expires_the_rule() {
    for retap in [false, true] {
        let mut sc = scenario(2, &[]);
        let id = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
        sc.cards(P0, Zone::Hand, &["Test Frost", "Test Thaw"]);
        let mut s = Script::new(sc.build());
        frost(&mut s, id);
        s.cast("Test Thaw").target_object(id).pay().pass_all();
        assert!(!s.st.object(id).tapped && restricted(&s, id));
        if retap {
            execute(
                &mut s.st,
                GameAction::Tap {
                    object: id,
                    cause: TapCause::Effect,
                },
            );
        }
        upkeep(&mut s, P1);
        assert_eq!(s.st.object(id).tapped, retap);
        assert!(!restricted(&s, id));
    }
}

// CR 122.1d. It wasn't going to untap, so the stun counter stays.
#[test]
fn the_step_without_an_attempt_leaves_stun_counters() {
    let mut sc = scenario(2, &[]);
    let id = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
    sc.counters(id, CounterKind::STUN, 1);
    sc.card(P0, Zone::Hand, "Test Frost");
    let mut s = Script::new(sc.build());
    frost(&mut s, id);
    for count in [1, 0] {
        upkeep(&mut s, P1);
        assert!(s.st.object(id).tapped);
        assert_eq!(s.st.object(id).counters_of(CounterKind::STUN), count);
        upkeep(&mut s, P0);
    }
    upkeep(&mut s, P1);
    assert!(!s.st.object(id).tapped);
}

// CR 611.2a, 502.3. The current controller matters even if the first
// controller's next untap comes first.
#[test]
fn the_rule_follows_the_object_across_control_changes() {
    let mut sc = scenario(3, &[]);
    let victim = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
    let source = sc.card(P2, Zone::Battlefield, "Test Snow Scout");
    sc.card(P0, Zone::Hand, "Test Frost");
    let mut s = Script::new(sc.build());
    frost(&mut s, victim);
    let card = s.st.object(source).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source,
            controller: P2,
            affected: vec![victim],
            effects: vec![ContinuousEffect::GainControl],
            until_end_of_turn: false,
            card,
        },
    );
    assert_eq!(engine_core::layers::controller_of(&s.st, victim), P2);
    upkeep(&mut s, P1);
    assert!(s.st.object(victim).tapped && restricted(&s, victim));
    upkeep(&mut s, P2);
    assert!(s.st.object(victim).tapped && !restricted(&s, victim));
    upkeep(&mut s, P0);
    upkeep(&mut s, P2);
    assert!(!s.st.object(victim).tapped);
}

// CR 702.26a,d,f. The same object on phasing in, a restriction that
// expired during the preceding untap step on phasing out.
#[test]
fn phasing_in_before_untapping_and_phasing_out_as_the_step_begins() {
    let mut sc = scenario(2, &[]);
    let a = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
    let b = sc.card(P1, Zone::Battlefield, "Test Snow Mirage");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Frost", "Test Frost", "Test Snow Fade"],
    );
    let mut s = Script::new(sc.build());
    frost(&mut s, a);
    frost(&mut s, b);
    s.cast("Test Snow Fade").target_object(a).pay().pass_all();
    assert!(s.st.zones.phased_out.contains(&a));
    upkeep(&mut s, P1);
    assert!(s.st.object(a).tapped && s.st.zones.battlefield.contains(&a));
    assert!(s.st.zones.phased_out.contains(&b));
    assert!(!restricted(&s, a) && !restricted(&s, b));
    upkeep(&mut s, P0);
    upkeep(&mut s, P1);
    assert!(!s.st.object(a).tapped && !s.st.object(b).tapped);
}

// CR 614.10a, 616.1, 702.26m. A skip is a replacement for a whole step.
// Its player chooses which skip, and another skip remains for the next turn.
#[test]
fn skipped_steps_dont_consume_restrictions_or_do_phasing() {
    let mut sc = scenario(2, &[]);
    let a = sc.card(P0, Zone::Battlefield, "Test Snow Scout");
    let b = sc.card(P0, Zone::Battlefield, "Test Snow Mirage");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Frost", "Test Hibernation", "Test Hibernation"],
    );
    let mut s = Script::new(sc.build());
    frost(&mut s, a);
    for _ in 0..2 {
        s.cast("Test Hibernation").pay().pass_all();
    }
    advance(&mut s, |g| g.kind() == ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), P0);
    assert_eq!(s.options().len(), 2);
    assert!(
        s.options()
            .iter()
            .all(|o| matches!(o, OptionDesc::Lasting { .. }))
    );
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for (game, choice) in [(&mut s, 0), (&mut saved, 1)] {
        let OptionDesc::Lasting { id, .. } = game.options()[choice] else {
            panic!()
        };
        game.respond(Response::Pick(vec![choice]));
        assert!(game.st.lasting.iter().all(|e| e.id != id));
        for n in [2, 1] {
            upkeep(game, P0);
            assert_eq!(game.st.lasting.len(), n);
            assert!(game.st.object(a).tapped && restricted(game, a));
            assert!(game.st.zones.battlefield.contains(&b));
            upkeep(game, P1);
        }
        upkeep(game, P0);
        assert!(game.st.object(a).tapped && !restricted(game, a));
        assert!(game.st.zones.phased_out.contains(&b));
        upkeep(game, P1);
        upkeep(game, P0);
        assert!(!game.st.object(a).tapped);
    }
}

// CR 608.2b, 502.3. Every legal target of one target word receives a
// separate restriction, not one for a shared controller.
#[test]
fn up_to_two_targets_can_have_different_controllers_or_turn_illegal() {
    let two = FROST
        .replace("Test Frost", "Test Double Frost")
        .replace(
            "ValidTgts$ Creature",
            "ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 2",
        )
        .replace("Tap target creature.", "Tap up to two target creatures.");
    for illegal in [false, true] {
        let mut sc = scenario(3, &[&two]);
        sc.cards(P0, Zone::Hand, &["Test Double Frost", "Test Snow Fade"]);
        let a = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
        let b = sc.card(P2, Zone::Battlefield, "Test Snow Scout");
        let mut s = Script::new(sc.build());
        assert_eq!(text(&s, "Test Double Frost").matches("target ").count(), 1);
        s.cast("Test Double Frost")
            .target_object(a)
            .target_object(b)
            .pay();
        if illegal {
            s.cast("Test Snow Fade").target_object(a).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(restricted(&s, a), !illegal);
        assert!(restricted(&s, b));
        upkeep(&mut s, P1);
        assert_eq!(s.st.object(a).tapped, !illegal);
        assert!(!restricted(&s, a) && restricted(&s, b));
        upkeep(&mut s, P2);
        assert!(s.st.object(b).tapped && !restricted(&s, b));
    }
}

// CR 608.2c: the preceding target group is the land, even if an earlier
// target word referred to a different permanent.
#[test]
fn parent_target_uses_the_nearest_targeted_link() {
    let pair = "Name:Test Bitter Pair\nManaCost:U\nTypes:Instant\n\
        A:SP$ Tap | ValidTgts$ Creature | SubAbility$ Other | SpellDescription$ Text.\n\
        SVar:Other:DB$ Tap | ValidTgts$ Land | SubAbility$ Ice\n\
        SVar:Ice:DB$ Pump | Defined$ ParentTarget | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent\nOracle:Text.";
    let mut sc = scenario(2, &[pair]);
    sc.card(P0, Zone::Hand, "Test Bitter Pair");
    let a = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
    let b = sc.card(P1, Zone::Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Bitter Pair")
        .target_object(a)
        .target_object(b)
        .pay()
        .pass_all();
    assert!(s.st.object(a).tapped && s.st.object(b).tapped);
    assert!(!restricted(&s, a) && restricted(&s, b));
    upkeep(&mut s, P1);
    assert!(!s.st.object(a).tapped && s.st.object(b).tapped);
    assert!(!forge_test_blockers(&pair.replace("ParentTarget", "Targeted")).is_empty());
}

// CR 608.2b. Choosing no targets still resolves the self instruction.
// Choosing an illegal sole target leaves the entire ability unresolved.
#[test]
fn self_and_an_optional_target() {
    let both = "Name:Test Glacier Drake\nManaCost:U\nTypes:Creature Drake\nPT:3/4\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ First | TriggerDescription$ Text.\n\
        SVar:First:DB$ Tap | Defined$ Self | SubAbility$ Other\n\
        SVar:Other:DB$ Tap | ValidTgts$ Creature.OppCtrl | TargetMin$ 0 | TargetMax$ 1 | SubAbility$ Ice\n\
        SVar:Ice:DB$ Pump | Defined$ Targeted & Self | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent\nOracle:Text.";
    for (target, illegal) in [(true, false), (true, true), (false, false)] {
        let mut sc = scenario(2, &[both]);
        sc.cards(P0, Zone::Hand, &["Test Glacier Drake", "Test Snow Fade"]);
        let a = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
        let mut s = Script::new(sc.build());
        s.cast("Test Glacier Drake").pay().pass_all();
        let me = s.find(P0, Zone::Battlefield, "Test Glacier Drake").unwrap();
        if target {
            s.target_object(a);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        if illegal {
            s.cast("Test Snow Fade").target_object(a).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.object(me).tapped, !illegal);
        assert_eq!(restricted(&s, me), !illegal);
        assert_eq!(restricted(&s, a), target && !illegal);
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(illegal)
        );
    }
}

// CR 611.2a, 608.2c. "Those creatures" includes ones already tapped, but
// nothing entering after the instruction. There is no play permission.
#[test]
fn all_of_the_permanents_the_tap_instruction_was_about() {
    let all = "Name:Test Winter Tide\nManaCost:U\nTypes:Instant\n\
        A:SP$ TapAll | ValidCards$ Creature.nonBlue | SubAbility$ Ice | SpellDescription$ Text.\n\
        SVar:Ice:DB$ PumpAll | ValidCards$ Creature.nonBlue | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent\nOracle:Text.";
    let mut sc = scenario(2, &[all]);
    sc.card(P0, Zone::Battlefield, "Forest");
    sc.cards(P0, Zone::Hand, &["Test Winter Tide", "Test Snow Scout"]);
    let a = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
    let b = sc.card(P0, Zone::Battlefield, "Test Snow Scout");
    let c = sc.card(P1, Zone::Battlefield, "Test Snow Mirage");
    sc.tapped(a);
    let mut s = Script::new(sc.build());
    s.cast("Test Winter Tide").pay().pass_all();
    let words = text(&s, "Test Winter Tide");
    assert!(
        words.contains("Those permanents don't untap") && !words.contains("as long"),
        "{words}"
    );
    assert!(restricted(&s, a) && restricted(&s, b) && !restricted(&s, c));
    assert!(s.st.object(a).tapped && s.st.object(b).tapped && !s.st.object(c).tapped);
    assert_eq!(s.count(|e| matches!(e, Event::MayPlay { .. })), 0);
    s.cast("Test Snow Scout").pay().pass_all();
    assert_eq!(s.st.lasting.len(), 2);
    upkeep(&mut s, P1);
    assert!(!restricted(&s, a) && restricted(&s, b));
    upkeep(&mut s, P0);
    assert!(s.st.object(b).tapped && !restricted(&s, b));
}

// CR 509.3b. "That creature" is the attacker blocked by this particular
// creature. An explicit attacker filter is optional.
#[test]
fn blocking_a_creature_restricts_the_attacker() {
    let wall = "Name:Test Winter Guard\nManaCost:U\nTypes:Creature Wall\nPT:0/5\n\
        T:Mode$ AttackerBlocked | ValidBlocker$ Card.Self | Execute$ Ice | TriggerDescription$ Text.\n\
        SVar:Ice:DB$ Pump | Defined$ TriggeredAttackerLKICopy | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent\nOracle:Text.";
    let mut sc = scenario(2, &[wall]);
    sc.turn(P0, Step::BeginningOfCombat);
    let a = sc.card(P0, Zone::Battlefield, "Test Snow Scout");
    let b = sc.card(P1, Zone::Battlefield, "Test Winter Guard");
    let mut s = Script::new(sc.build());
    s.pass_all();
    s.pick("attack", |_, o| matches!(o, OptionDesc::Attack { .. }));
    advance(&mut s, |g| g.kind() == ChoiceKind::DeclareBlockers);
    s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }));
    s.pass_all();
    assert!(restricted(&s, a) && !restricted(&s, b));
    upkeep(&mut s, P0);
    assert!(s.st.object(a).tapped);
}

// CR 400.7. Return the creature to hand, cast it again and tap the
// new permanent. The next untap step sees no rule about that object.
#[test]
fn a_card_that_leaves_and_returns_is_a_new_object() {
    let bounce = "Name:Test Reprieve\nManaCost:U\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(2, &[bounce]);
    sc.card(P0, Zone::Battlefield, "Forest");
    sc.cards(P0, Zone::Hand, &["Test Frost", "Test Reprieve"]);
    let a = sc.card(P0, Zone::Battlefield, "Test Snow Scout");
    let mut s = Script::new(sc.build());
    frost(&mut s, a);
    s.cast("Test Reprieve").target_object(a).pay().pass_all();
    assert!(!restricted(&s, a));
    s.cast("Test Snow Scout").pay().pass_all();
    let b = s.find(P0, Zone::Battlefield, "Test Snow Scout").unwrap();
    assert_ne!(a, b);
    execute(
        &mut s.st,
        GameAction::Tap {
            object: b,
            cause: TapCause::Effect,
        },
    );
    upkeep(&mut s, P0);
    assert!(!s.st.object(b).tapped);
}

// CR 800.4a. A control effect giving P1 control ends when P1 leaves.
// The restriction follows the permanent back to P2.
#[test]
fn when_the_controller_leaves() {
    let mut sc = scenario(3, &[]);
    sc.card(P0, Zone::Hand, "Test Frost");
    let a = sc.card(P2, Zone::Battlefield, "Test Snow Scout");
    let source = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
    let mut s = Script::new(sc.build());
    let card = s.st.object(source).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source,
            controller: P1,
            affected: vec![a],
            effects: vec![ContinuousEffect::GainControl],
            until_end_of_turn: false,
            card,
        },
    );
    frost(&mut s, a);
    s.st.players[P1.index()].has_lost = true;
    execute(&mut s.st, GameAction::LeaveGame { player: P1 });
    assert_eq!(engine_core::layers::controller_of(&s.st, a), P2);
    upkeep(&mut s, P2);
    assert!(s.st.object(a).tapped && !restricted(&s, a));
}

#[test]
fn different_durations_recipients_and_unsupported_combinations_stay_blocked() {
    for input in [
        SNOW.replace("Duration$ Permanent", "Duration$ UntilYourNextTurn"),
        SNOW.replace("Duration$ Permanent | ", ""),
        SNOW.replace("HIDDEN ", ""),
        SNOW.replace("Duration$ Permanent", "Duration$ Permanent | NumAtt$ +2"),
        SNOW.replace("step. | Duration", "step. & Flying | Duration"),
        SNOW.replace("ValidTgts$ Creature", "ValidTgts$ Player"),
        SNOW.replace(
            "Oracle:Text.",
            "Oracle:Target creature doesn't untap during your next untap step.",
        ),
        SNOW.replace(
            "Oracle:Text.",
            "Oracle:Target creature doesn't untap during its controller's next two untap steps.",
        ),
        SNOW.replace(
            "Pump | ValidTgts$ Creature",
            "PumpAll | ValidCards$ Creature",
        ),
        FROST
            .replace("Defined$ Targeted", "Defined$ Targeted | SubAbility$ Other")
            .replace("Oracle:", "SVar:Other:DB$ Tap | ValidTgts$ Land\nOracle:"),
        SKIP.replace("Step$ Untap", "Step$ Draw"),
        SKIP.replace("Defined$ You", "Defined$ Opponent"),
        SKIP.replace("Step$ Untap", "Step$ Untap | Num$ 2"),
    ] {
        assert!(!forge_test_blockers(&input).is_empty(), "{input}");
    }
}

// D-1350. The second chapter binds one opponent and all of
// that player's matching objects, even already tapped artifacts.
const CHAPTER: &str = "Name:Test Winter Chapter\nManaCost:3 U\nTypes:Enchantment Saga\n\
    K:Chapter:3:Read,Wave,Read\n\
    SVar:Read:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\n\
    SVar:Wave:DB$ TapAll | ValidTgts$ Opponent | ValidCards$ Permanent.nonLand | SubAbility$ Ice | SpellDescription$ Text.\n\
    SVar:Ice:DB$ PumpAll | Defined$ Targeted | ValidCards$ Permanent.nonLand | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent\nOracle:Text.";

#[test]
fn second_chapter_restricts_nonlands_through_their_own_controllers_steps() {
    let rock = "Name:Test Snow Rock\nManaCost:0\nTypes:Artifact\nOracle:Text.";
    let mut sc = scenario(3, &[CHAPTER, rock]);
    sc.turn(P0, Step::Draw);
    let saga = sc.card(P0, Zone::Battlefield, "Test Winter Chapter");
    sc.counters(saga, CounterKind::LORE, 1);
    let old = sc.card(P1, Zone::Battlefield, "Test Snow Rock");
    sc.tapped(old);
    let scout = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
    let forest = sc.card(P1, Zone::Battlefield, "Forest");
    let other = sc.card(P2, Zone::Battlefield, "Test Snow Scout");
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    s.target_player(P1).pass_all();
    let words = text(&s, "Test Winter Chapter");
    assert!(
        words.contains("nonland permanents target opponent controls")
            && words.contains("Those permanents don't untap"),
        "{words}"
    );
    for id in [old, scout] {
        assert!(s.st.object(id).tapped && restricted(&s, id));
    }
    for id in [forest, other] {
        assert!(!s.st.object(id).tapped && !restricted(&s, id));
    }
    let card = s.st.object(other).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source: other,
            controller: P2,
            affected: vec![old],
            effects: vec![ContinuousEffect::GainControl],
            until_end_of_turn: false,
            card,
        },
    );
    assert_eq!(engine_core::layers::controller_of(&s.st, old), P2);
    upkeep(&mut s, P1);
    assert!(s.st.object(scout).tapped && !restricted(&s, scout));
    assert!(s.st.object(old).tapped && restricted(&s, old));
    upkeep(&mut s, P2);
    assert!(s.st.object(old).tapped && !restricted(&s, old));
    upkeep(&mut s, P1);
    assert!(!s.st.object(scout).tapped);
    upkeep(&mut s, P2);
    assert!(!s.st.object(old).tapped);
}

#[test]
fn a_narrowed_group_or_different_player_duration_is_not_the_same_instruction() {
    for bad in [
        CHAPTER.replace(
            "Targeted | ValidCards$ Permanent.nonLand",
            "Targeted | ValidCards$ Creature",
        ),
        CHAPTER.replace("Defined$ Targeted", "Defined$ You"),
        CHAPTER.replace(
            "Oracle:Text.",
            "Oracle:Those permanents don't untap during your next untap step.",
        ),
        CHAPTER.replace("Defined$ Targeted | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1487. See docs/rules-notes/d1487-combatant-untap.md.
const MIST: &str = "Name:Test Winter Mist\nManaCost:0\nTypes:Instant\n\
A:SP$ Fog | SubAbility$ Frost | SpellDescription$ Text.\n\
SVar:Frost:DB$ PumpAll | ValidCards$ Creature.attacking | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent\nOracle:Text.";
const VIGIL: &str =
    "Name:Test Winter Owl\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nK:Vigilance\nOracle:Text.";

fn mist_scene(spell: &str, life: i32, vigilant: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = scenario(2, &[spell, VIGIL]);
    sc.turn(P0, Step::BeginningOfCombat);
    sc.life(P0, life);
    let attacker = sc.card(
        P0,
        Zone::Battlefield,
        if vigilant {
            "Test Winter Owl"
        } else {
            "Test Snow Scout"
        },
    );
    let blocker = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
    sc.card(P0, Zone::Hand, "Test Winter Mist");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .pick("attack", |_, o| matches!(o, OptionDesc::Attack { .. }));
    advance(&mut s, |g| g.kind() == ChoiceKind::DeclareBlockers);
    s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }));
    s.cast("Test Winter Mist").pay().pass_all();
    (s, attacker, blocker)
}

#[test]
fn freezing_the_attacking_group_never_taps_a_vigilant_attacker() {
    for vigilant in [true, false] {
        let (mut s, a, b) = mist_scene(MIST, 40, vigilant);
        let words = text(&s, "Test Winter Mist");
        assert!(
            words.contains("attacking creature") && words.contains("next untap"),
            "{words}"
        );
        assert!(restricted(&s, a) && !restricted(&s, b));
        assert_eq!(s.st.object(a).tapped, !vigilant);
        let mut copy = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            upkeep(g, P1);
            assert!(restricted(g, a));
            assert!(g.st.zones.battlefield.contains(&a) && g.st.zones.battlefield.contains(&b));
            upkeep(g, P0);
            assert!(!restricted(g, a));
            assert_eq!(g.st.object(a).tapped, !vigilant);
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}

#[test]
fn only_the_blocker_is_tapped_but_both_controllers_have_their_own_restriction() {
    let both=MIST.replace("SubAbility$ Frost","SubAbility$ Chill")
        .replace("SVar:Frost:", "SVar:Chill:DB$ TapAll | ValidCards$ Creature.blocking | SubAbility$ Frost\nSVar:Frost:")
        .replace("Creature.attacking |","Creature.attacking,Creature.blocking |")
        .replace("Oracle:Text.","Oracle:Tap all blocking creatures. Prevent all combat damage for the rest of this turn.");
    let (mut s, a, b) = mist_scene(&both, 40, true);
    assert!(!s.st.object(a).tapped && s.st.object(b).tapped);
    assert!(restricted(&s, a) && restricted(&s, b));
    upkeep(&mut s, P1);
    assert!(s.st.object(b).tapped);
    assert!(restricted(&s, a) && !restricted(&s, b));
    upkeep(&mut s, P0);
    assert!(!restricted(&s, a));
}

#[test]
fn one_life_check_governs_the_tap_and_the_group_it_prevents_from_untapping() {
    let check = " | ConditionCheckSVar$ Limit | ConditionSVarCompare$ LE5";
    let low=MIST.replace("SubAbility$ Frost","SubAbility$ Chill")
        .replace("SVar:Frost:", &format!("SVar:Chill:DB$ TapAll | ValidCards$ Creature.attacking | SubAbility$ Frost{check}\nSVar:Frost:"))
        .replace("Duration$ Permanent",&format!("Duration$ Permanent{check}\nSVar:Limit:Count$YourLifeTotal"));
    for life in [5, 6] {
        let (mut s, a, b) = mist_scene(&low, life, true);
        assert_eq!(s.st.object(a).tapped, life == 5);
        assert_eq!(restricted(&s, a), life == 5);
        assert!(!restricted(&s, b));
        upkeep(&mut s, P0);
        assert_eq!(s.st.object(a).tapped, life == 5);
    }
    assert!(!forge_test_blockers(&low.replacen("LE5", "LE4", 1)).is_empty());
}
// D-2024. This restriction names the player, so it expires during
// that step even if the permanent has a different controller.
const SNARE:&str="Name:Test Frost Net
ManaCost:0
Types:Sorcery
A:SP$ TapAll | ValidTgts$ Player | ValidCards$ Creature | SubAbility$ Still | SpellDescription$ Text.
SVar:Still:DB$ PumpAll | Defined$ Targeted | ValidCards$ Creature | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent
Oracle:These creatures stay frozen during that player's next untap step.";
const BELL: &str = "Name:Test Evening Bell\nManaCost:2\nTypes:Artifact\nS:Mode$ UntapOtherPlayer | ValidCard$ Creature.YouCtrl | Description$ Text.\nOracle:Text.";
#[test]
fn target_step_waits_for_the_target_and_blocks_even_an_extra_untap() {
    for before in [true, false] {
        let (target, next) = if before { (P2, P1) } else { (P1, P2) };
        let mut sc = scenario(3, &[SNARE, BELL]);
        let bell = sc.card(next, Zone::Battlefield, "Test Evening Bell");
        let moved = sc.card(target, Zone::Battlefield, "Test Snow Scout");
        sc.tapped(moved);
        let fixed = sc.card(target, Zone::Battlefield, "Test Snow Scout");
        let other = sc.card(next, Zone::Battlefield, "Test Snow Scout");
        sc.card(P0, Zone::Hand, "Test Frost Net");
        let mut s = Script::new(sc.build());
        s.cast("Test Frost Net").target_player(target).pass_all();
        assert!(text(&s, "Test Frost Net").contains("during that player's next untap step"));
        for card in [fixed, moved] {
            assert!(s.st.object(card).tapped && restricted(&s, card));
        }
        assert!(!s.st.object(other).tapped && !restricted(&s, other));
        let card = s.st.object(bell).card;
        execute(
            &mut s.st,
            GameAction::AddContinuous {
                source: bell,
                controller: next,
                affected: vec![moved],
                effects: vec![ContinuousEffect::GainControl],
                until_end_of_turn: false,
                card,
            },
        );
        let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            upkeep(g, P1);
            assert_eq!(g.st.object(moved).tapped, !before);
            assert_eq!(restricted(g, moved), before);
            upkeep(g, P2);
            assert!(!restricted(g, moved) && !restricted(g, fixed));
            assert!(!g.st.object(moved).tapped && g.st.object(fixed).tapped);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn target_duration_ignores_skipped_steps_and_expires_with_phasing() {
    let mut sc = scenario(2, &[SNARE]);
    sc.cards(P0, Zone::Hand, &["Test Frost Net", "Test Hibernation"]);
    let id = sc.card(P0, Zone::Battlefield, "Test Snow Mirage");
    let mut s = Script::new(sc.build());
    s.cast("Test Frost Net").target_player(P0).pass_all();
    s.cast("Test Hibernation").pay().pass_all();
    upkeep(&mut s, P0);
    assert!(restricted(&s, id) && s.st.zones.battlefield.contains(&id));
    upkeep(&mut s, P1);
    upkeep(&mut s, P0);
    assert!(!restricted(&s, id) && s.st.zones.phased_out.contains(&id));
}
#[test]
fn player_step_requires_a_matching_group_and_one_player_target() {
    let chapter = CHAPTER.replace(
        "Oracle:Text.",
        "Oracle:The restriction applies during that player's next untap step.",
    );
    assert!(
        forge_test_blockers(&chapter).is_empty(),
        "{:?}",
        forge_test_blockers(&chapter)
    );
    for bad in [
        SNARE.replace(
            "Defined$ Targeted | ValidCards$ Creature",
            "Defined$ Targeted | ValidCards$ Land",
        ),
        SNARE.replace("ValidTgts$ Player | ", ""),
        SNARE.replace("Defined$ Targeted", "Defined$ You"),
        SNARE.replace("that player's", "your"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2623. A rule applying to a player's step, independent of the
// permanents or their controllers at the time of resolution.
const WIND:&str="Name:Test Rime Fox
ManaCost:3
Types:Snow Creature Fox
PT:2/3
K:Affinity:Land.Snow:snow land
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gust
A:AB$ ChangeZone | Cost$ Return<3/Land.Snow> | Origin$ Battlefield | Destination$ Hand
SVar:Gust:DB$ Effect | StaticAbilities$ Chilled | Triggers$ End | Duration$ Permanent | ValidTgts$ Opponent | RememberObjects$ Targeted
SVar:Chilled:Mode$ Continuous | AffectedZone$ Battlefield | Affected$ Artifact.RememberedPlayerCtrl,Creature.RememberedPlayerCtrl | AddHiddenKeyword$ This card doesn't untap during your next untap step.
SVar:End:Mode$ Phase | Phase$ Untap | ValidPlayer$ Player.IsRemembered | TriggerZones$ Command | Static$ True | Execute$ Finish
SVar:Finish:DB$ ChangeZone | Defined$ Self | Origin$ Command | Destination$ Exile
Oracle:When this creature enters, creatures and artifacts target opponent controls don't untap during that player's next untap step.";
const FIELD: &str = "Name:Test Rime Field\nManaCost:no cost\nTypes:Snow Land\nA:AB$ Mana | Cost$ T | Produced$ U\nOracle:Text.";
const LAMP: &str = "Name:Test Rime Lamp\nManaCost:0\nTypes:Artifact\nK:Flash\nOracle:Text.";
fn wind(n: u8) -> Scenario {
    let mut sc = scenario(n, &[WIND, FIELD, LAMP, BELL]);
    sc.cards(P0, Zone::Battlefield, &["Test Rime Field"; 3]);
    sc.card(P0, Zone::Hand, "Test Rime Fox");
    sc
}
fn gust(s: &mut Script, player: PlayerId) {
    s.cast("Test Rime Fox").pay().pass_all();
    assert_eq!(s.options().len(), s.st.num_players() - 1);
    s.target_player(player).pass_all();
    let label = text(s, "Test Rime Fox").to_lowercase();
    assert!(
        label.contains("artifacts and creatures target opponent controls")
            && label.contains("during that player's next untap step"),
        "{label}"
    );
    assert!(
        s.st.lasting
            .iter()
            .any(|r| r.affected_player == Some(player))
    );
    s.activate("Test Rime Fox").pay();
    assert_eq!(s.options().len(), 3);
    s.respond(Response::Pick(vec![0, 1, 2])).pass_all();
    assert!(s.find(P0, Zone::Hand, "Test Rime Fox").is_some());
}
#[test]
fn check_control_and_types_only_at_the_opponents_next_step() {
    let mut sc = wind(3);
    let during = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
    let incoming = sc.card(P2, Zone::Battlefield, "Test Snow Scout");
    let outgoing = sc.card(P1, Zone::Battlefield, "Test Snow Scout");
    let land = sc.card(P1, Zone::Battlefield, "Island");
    sc.counters(during, CounterKind::STUN, 1);
    sc.card(P1, Zone::Hand, "Test Rime Lamp");
    let bells = [P1, P2].map(|p| sc.card(p, Zone::Battlefield, "Test Evening Bell"));
    let mut s = Script::new(sc.build());
    gust(&mut s, P1);
    assert!(!s.st.object(during).tapped);
    s.pass().cast("Test Rime Lamp").pass_all();
    let lamp = s.find(P1, Zone::Battlefield, "Test Rime Lamp").unwrap();
    for (source, controller, id) in [(bells[0], P1, incoming), (bells[1], P2, outgoing)] {
        let card = s.st.object(source).card;
        execute(
            &mut s.st,
            GameAction::AddContinuous {
                source,
                controller,
                affected: vec![id],
                effects: vec![ContinuousEffect::GainControl],
                until_end_of_turn: false,
                card,
            },
        );
    }
    for object in [land, during, incoming, outgoing, lamp] {
        execute(
            &mut s.st,
            GameAction::Tap {
                object,
                cause: TapCause::Effect,
            },
        );
    }
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        upkeep(g, P1);
        for id in [during, incoming, lamp] {
            assert!(g.st.object(id).tapped);
        }
        assert_eq!(g.st.object(during).counters_of(CounterKind::STUN), 1);
        assert!(!g.st.object(land).tapped);
        assert!(!g.st.object(outgoing).tapped);
        assert!(!g.st.lasting.iter().any(|r| r.affected_player == Some(P1)));
        upkeep(g, P2);
        upkeep(g, P1);
        assert!(!g.st.object(lamp).tapped);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_skipped_step_waits_and_an_empty_step_consumes_the_rule() {
    let mut sc = wind(2);
    sc.card(P1, Zone::Hand, "Test Hibernation");
    sc.card(P1, Zone::Battlefield, "Island");
    let mut s = Script::new(sc.build());
    gust(&mut s, P1);
    s.pass().cast("Test Hibernation").pay().pass_all();
    upkeep(&mut s, P1);
    assert!(s.st.lasting.iter().any(|r| r.affected_player == Some(P1)));
    upkeep(&mut s, P0);
    upkeep(&mut s, P1);
    assert!(!s.st.lasting.iter().any(|r| r.affected_player == Some(P1)));
}
#[test]
fn delayed_expiration_and_both_controller_filters_must_match() {
    assert!(
        forge_test_blockers(WIND).is_empty(),
        "{:?}",
        forge_test_blockers(WIND)
    );
    for bad in [
        WIND.replace("Artifact.RememberedPlayerCtrl", "Artifact.YouCtrl"),
        WIND.replace("Phase$ Untap", "Phase$ Upkeep"),
        WIND.replace("ValidPlayer$ Player.IsRemembered", "ValidPlayer$ You"),
        WIND.replace("Destination$ Exile", "Destination$ Graveyard"),
        WIND.replace("Opponent", "Player"),
        WIND.replace("that player's next", "your next"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
