//! D-969. Invented tests for CR 610.3b–d and 726.4.
//! See docs/rules-notes/d969-monarch-exile.md.
use card_model::describe::rules_text;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const ARCH: &str = "Name:Test Arch\nManaCost:0\nTypes:Artifact\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Hide | TriggerDescription$ Text.\n\
    SVar:Hide:DB$ ChangeZone | ValidTgts$ Creature.OppCtrl | Origin$ Battlefield | Destination$ Exile | SubAbility$ Ward\n\
    SVar:Ward:DB$ Effect | Duration$ Permanent | RememberObjects$ You & Targeted | Triggers$ Watch | EffectOwner$ TargetedOwner | ForgetOnMoved$ Exile\n\
    SVar:Watch:Mode$ BecomeMonarch | ValidPlayer$ Player.OpponentOf Remembered | TriggerZones$ Command | Static$ True | Execute$ Unseal\n\
    SVar:Unseal:DB$ ChangeZoneAll | ChangeType$ Card.IsRemembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Finish\n\
    SVar:Finish:DB$ ChangeZone | Defined$ Self | Origin$ Command | Destination$ Exile\nOracle:Text.";
const RULE: &str = "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Claim | TriggerDescription$ Text.\nSVar:Claim:DB$ BecomeMonarch\nOracle:Text.";
const SIGN: &str = "Name:Test Sign\nManaCost:0\nTypes:Instant\nA:SP$ BecomeMonarch | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const MOTH: &str = "Name:Test Moth\nManaCost:1\nTypes:Creature Insect\nPT:1/2\nOracle:";
const CRACK: &str = "Name:Test Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const LEAVE: &str = "Name:Test Leave\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 45 | SpellDescription$ Text.\nOracle:Text.";

fn scene(two_triggers: bool) -> (Script, ObjectId) {
    let arch = if two_triggers {
        ARCH.replace("Oracle:Text.", RULE)
    } else {
        ARCH.to_owned()
    };
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&arch, SIGN, MOTH, CRACK, LEAVE], &[]),
        969,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.cards(
        A,
        Zone::Hand,
        &[
            "Test Arch",
            "Test Arch",
            "Test Sign",
            "Test Sign",
            "Test Sign",
            "Test Crack",
            "Test Leave",
        ],
    );
    let moth = sc.card(B, Zone::Battlefield, "Test Moth");
    sc.card(C, Zone::Battlefield, "Test Moth");
    (Script::new(sc.build()), moth)
}

fn crown(s: &mut Script, who: PlayerId) {
    s.cast("Test Sign").target_player(who).pay().pass_all();
    assert_eq!(s.st.monarch, Some(who));
}

fn trigger(s: &mut Script, id: ObjectId) {
    s.cast("Test Arch").pay().pass_all().target_object(id);
}

#[test]
fn current_holder_and_loss_of_source_do_not_end_the_duration() {
    let (mut s, moth) = scene(false);
    crown(&mut s, B);
    trigger(&mut s, moth);
    let source = s.find(A, Zone::Battlefield, "Test Arch").unwrap();
    assert!(
        rules_text(s.st.card_def(source))
            .join(" ")
            .contains("until an opponent becomes the monarch")
    );
    s.cast("Test Crack").target_object(source).pay().pass_all();
    assert!(!s.st.objects.contains_key(&source));
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    let card = s.st.zones.exile[0];
    s.st = load_json(&save_json(&s.st)).unwrap();
    crown(&mut s, B); // CR 603.2e, no new event.
    assert_eq!(s.st.zones.exile, [card]);
    crown(&mut s, C);
    assert!(s.st.zones.exile.is_empty() && s.st.stack.is_empty());
    let back = s.find(B, Zone::Battlefield, "Test Moth").unwrap();
    assert_ne!(back, moth);
    assert_eq!(s.st.object(back).controller, B);
}

// CR 610.3b. A change to an opponent and back still counts.
#[test]
fn intervening_change_prevents_the_first_zone_change() {
    let (mut s, moth) = scene(false);
    trigger(&mut s, moth);
    crown(&mut s, B);
    crown(&mut s, A);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert!(s.st.objects.contains_key(&moth));
}

#[test]
fn controller_can_become_monarch_in_either_trigger_order() {
    for order in [vec![1, 0], vec![0, 1]] {
        let (mut s, moth) = scene(true);
        s.cast("Test Arch").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order(order)).target_object(moth);
        s.pass_all().pass_all();
        assert_eq!(s.st.monarch, Some(A));
        assert_eq!(s.st.zones.exile.len(), 1);
        crown(&mut s, B);
        assert!(s.st.zones.exile.is_empty());
    }
}

#[test]
fn automatic_succession_releases_all_cards_even_when_controller_leaves() {
    let (mut s, moth) = scene(false);
    // Two different exiles of distinct permanents ending on one event.
    let second = s.find(C, Zone::Battlefield, "Test Moth").unwrap();
    crown(&mut s, A);
    trigger(&mut s, moth);
    s.pass_all();
    trigger(&mut s, second);
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    s.cast("Test Leave").pay().pass_all();
    assert_eq!(s.st.monarch, Some(B));
    assert!(s.st.zones.exile.is_empty() && s.st.stack.is_empty());
    for owner in [B, C] {
        assert!(s.find(owner, Zone::Battlefield, "Test Moth").is_some());
    }
}

#[test]
fn reject_inexact_observer_scope_return_and_cleanup() {
    for (old, new) in [
        ("Creature.OppCtrl", "Creature"),
        ("You & Targeted", "Targeted"),
        ("Duration$ Permanent", "Duration$ UntilYourNextTurn"),
        ("Static$ True", "Static$ False"),
        ("OpponentOf Remembered", "Opponent"),
        ("TriggerZones$ Command", "TriggerZones$ Battlefield"),
        ("ChangeType$ Card.IsRemembered", "ChangeType$ Creature"),
        ("Defined$ Self", "Defined$ You"),
        ("SubAbility$ Ward", "SubAbility$ Ward | Optional$ True"),
    ] {
        assert!(
            !forge_test_blockers(&ARCH.replace(old, new)).is_empty(),
            "{old}"
        );
    }
}
