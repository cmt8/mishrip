//! D-196, CR 502.3, 122.1d. Invented Forge cards.
//! See docs/rules-notes/d196-untap-others.md.
use card_model::CounterKind;
use engine_core::actions::{GameAction, execute};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const R: PlayerId = PlayerId(2);
const SCOUT: &str = "Name:Test Moss Scout\nManaCost:G\nTypes:Creature Scout\nPT:2/2\nOracle:";
const SAGE: &str = "Name:Test Moss Sage\nManaCost:U G\nTypes:Creature Wizard\nPT:2/2\nOracle:";
const RAIDER: &str = "Name:Test Moss Raider\nManaCost:R\nTypes:Creature Warrior\nPT:2/2\nOracle:";
fn rule(what: &str) -> String {
    format!(
        "Name:Test Moss Flute\nManaCost:1\nTypes:Artifact\nS:Mode$ UntapOtherPlayer | ValidCard$ {what} | Description$ Text.\nOracle:Text."
    )
}
fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![SCOUT, SAGE, RAIDER];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &[]),
        196,
    );
    for p in [P, Q, R] {
        sc.library(p, "Forest", 15);
    }
    sc.turn(P, Step::PostcombatMain);
    sc
}
fn tap(sc: &mut Scenario, p: PlayerId, name: &str) -> ObjectId {
    let object = sc.card(p, Zone::Battlefield, name);
    sc.tapped(object);
    object
}
fn upkeep(s: &mut Script, p: PlayerId) {
    for _ in 0..150 {
        if s.st.turn.active == p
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
    panic!("no upkeep");
}
fn retap(s: &mut Script, object: ObjectId) {
    execute(
        &mut s.st,
        GameAction::Tap {
            object,
            cause: engine_core::events::TapCause::Effect,
        },
    );
}

#[test]
fn cr_502_3_all_eligible_permanents_once_even_with_overlapping_abilities() {
    let bell = rule("Creature.Green+YouCtrl,Creature.Blue+YouCtrl");
    let mut sc = scene(&[&bell]);
    let src = tap(&mut sc, P, "Test Moss Flute");
    sc.card(P, Zone::Battlefield, "Test Moss Flute");
    let green = tap(&mut sc, P, "Test Moss Scout");
    let red = tap(&mut sc, P, "Test Moss Raider");
    let both = tap(&mut sc, P, "Test Moss Sage");
    let stunned = sc.card(P, Zone::Battlefield, "Test Moss Sage");
    let own = tap(&mut sc, Q, "Forest");
    let other = tap(&mut sc, R, "Test Moss Scout");
    sc.counters(both, CounterKind::STUN, 2);
    sc.counters(stunned, CounterKind::STUN, 1);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains("during each other player's untap step"),
        "{text}"
    );
    upkeep(&mut s, Q);
    assert!(!s.st.object(own).tapped);
    assert!(!s.st.object(green).tapped);
    for id in [red, src, both, other] {
        assert!(s.st.object(id).tapped);
    }
    for id in [both, stunned] {
        assert_eq!(s.st.object(id).counters_of(CounterKind::STUN), 1);
    }
    assert_eq!(
        s.count(|e| matches!(e,Event::Untapped{object,..} if *object==green)),
        1
    );
    retap(&mut s, green);
    // D-208. Save the two named stun counters and replay from the
    // middle of the game, including both competing untap abilities.
    let mut resumed = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut resumed] {
        upkeep(game, R);
        assert!(!game.st.object(green).tapped);
        assert!(!game.st.object(other).tapped);
        assert!(game.st.object(both).tapped);
        assert_eq!(game.st.object(both).counters_of(CounterKind::STUN), 0);
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}

#[test]
fn cr_611_3a_a_source_threshold_and_counters_on_each_object() {
    let bell =
        rule("Creature.YouCtrl+counters_GE1_P1P1 | IsPresent$ Card.Self+counters_GE3_CHARGE");
    for n in [2, 3] {
        let mut sc = scene(&[&bell]);
        let src = sc.card(P, Zone::Battlefield, "Test Moss Flute");
        sc.counters(src, CounterKind::CHARGE, n);
        let yes = tap(&mut sc, P, "Test Moss Scout");
        sc.counters(yes, CounterKind::PlusOne, 1);
        let no = tap(&mut sc, P, "Test Moss Scout");
        let mut s = Script::new(sc.build());
        upkeep(&mut s, Q);
        assert_eq!(s.st.object(yes).tapped, n < 3);
        assert!(s.st.object(no).tapped);
    }
}

#[test]
fn cr_502_3_own_step_restrictions_do_not_bar_another_step_or_expire_early() {
    let bell = rule("Permanent.YouCtrl");
    let frozen = "Name:Test Moss Stone\nManaCost:0\nTypes:Artifact\nR:Event$ Untap | ValidCard$ Card.Self | ValidStepTurnToController$ You | Layer$ CantHappen | Description$ Text.\nOracle:Text.";
    let once = "Name:Test Moss Sleep\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[&bell, frozen, once]);
    sc.card(P, Zone::Battlefield, "Test Moss Flute");
    sc.card(P, Zone::Hand, "Test Moss Sleep");
    let static_rule = tap(&mut sc, P, "Test Moss Stone");
    let one_step = tap(&mut sc, P, "Test Moss Scout");
    let mut s = Script::new(sc.build());
    s.cast("Test Moss Sleep")
        .target_object(one_step)
        .pay()
        .pass_all();
    upkeep(&mut s, R);
    for id in [one_step, static_rule] {
        assert!(!s.st.object(id).tapped);
        retap(&mut s, id);
    }
    upkeep(&mut s, P);
    for id in [one_step, static_rule] {
        assert!(s.st.object(id).tapped);
    }
    upkeep(&mut s, R);
    for id in [one_step, static_rule] {
        assert!(!s.st.object(id).tapped);
        retap(&mut s, id);
    }
    upkeep(&mut s, P);
    assert!(!s.st.object(one_step).tapped);
    assert!(s.st.object(static_rule).tapped);
}

#[test]
fn cr_613_the_granted_ability_is_on_the_land() {
    let aura = "Name:Test Moss Spring\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Land\n\
        S:Mode$ Continuous | AffectedDefined$ Enchanted | AddStaticAbility$ Rise | Description$ Text.\n\
        SVar:Rise:Mode$ UntapOtherPlayer | ValidCard$ Card.Self | Description$ Text.\nOracle:Enchant land.";
    let mut sc = scene(&[aura]);
    let src = tap(&mut sc, Q, "Test Moss Spring");
    let land = tap(&mut sc, P, "Forest");
    let other = tap(&mut sc, P, "Forest");
    sc.attach(src, land);
    let mut s = Script::new(sc.build());
    upkeep(&mut s, Q);
    assert!(!s.st.object(land).tapped);
    assert!(s.st.object(other).tapped);
    retap(&mut s, land);
    execute(&mut s.st, GameAction::PhaseOut { objects: vec![src] });
    upkeep(&mut s, R);
    assert!(s.st.object(land).tapped);
}

#[test]
fn cr_614_10_a_skipped_untap_does_nothing() {
    let bell = rule("Card.Self");
    let skip = "Name:Test Moss Delay\nManaCost:0\nTypes:Instant\nA:SP$ SkipPhase | Defined$ You | Step$ Untap | SpellDescription$ Text.\nOracle:You skip your next untap step.";
    let mut sc = scene(&[&bell, skip]);
    let src = tap(&mut sc, P, "Test Moss Flute");
    sc.card(Q, Zone::Hand, "Test Moss Delay");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Moss Delay").pay().pass_all();
    upkeep(&mut s, Q);
    assert!(s.st.object(src).tapped);
    upkeep(&mut s, R);
    assert!(!s.st.object(src).tapped);
}

#[test]
fn reject_unrelated_steps_zones_and_subjects() {
    for filter in [
        "Creature.OppCtrl",
        "Creature.YouCtrl,Land.OppCtrl",
        "Card.Self | EffectZone$ Command",
        "Creature.YouCtrl | ValidPlayer$ You",
        "Card.Self | Optional$ True",
        "Creature.YouCtrl | IsPresent$ Card.Self+Unknown",
    ] {
        assert!(!forge_test_blockers(&rule(filter)).is_empty(), "{filter}");
    }
}
