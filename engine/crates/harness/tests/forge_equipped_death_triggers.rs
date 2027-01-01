//! D-1379. A static ability of the bearer, including its controller's emblems.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GEAR: &str = "Name:Test Hunt Bell\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature.attacking | AddKeyword$ First Strike & MustBeBlockedBy Creature | Description$ Text.\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddStaticAbility$ Echo | Description$ Text.\n\
SVar:Echo:Mode$ Panharmonicon | ValidMode$ ChangesZone,ChangesZoneAll | ValidCard$ Card.Self,Emblem.YouOwn | ValidZone$ Battlefield,Command | ValidCause$ Creature | Origin$ Battlefield | Destination$ Graveyard | Description$ Text.\nOracle:Text.";
const BEARER: &str = "Name:Test Hunt Guide\nManaCost:2\nTypes:Creature Scout\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const SIGIL: &str = "Name:Test Hunt Oath\nManaCost:0\nTypes:Instant\n\
A:SP$ Effect | Name$ Emblem — Test Hunt | Triggers$ Notice | Duration$ Permanent | SpellDescription$ You get an emblem.\n\
SVar:Notice:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature | TriggerZones$ Command | Execute$ Heal | TriggerDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 2\nOracle:You get an emblem with \"Whenever a creature dies, you gain 2 life.\"";
const HARE: &str =
    "Name:Test Clockwork Hare\nManaCost:0\nTypes:Artifact Creature Rabbit\nPT:1/1\nOracle:";
const BREAK: &str = "Name:Test Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SHATTER: &str = "Name:Test Shatter\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const OLD: &str = "Name:Test Mourning Stone\nManaCost:1\nTypes:Artifact\n\
S:Mode$ Panharmonicon | ValidMode$ ChangesZone,ChangesZoneAll | ValidCard$ Permanent.YouCtrl | ValidCause$ Creature | Origin$ Battlefield | Destination$ Graveyard | Description$ Text.\nOracle:Text.";

fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[GEAR, BEARER, HARE, BREAK, SHATTER, SIGIL, OLD], &[]),
        1379,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn hits(s: &Script, source: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source:id,..} if *id==source))
}

#[test]
fn cr_603_10a_the_grant_is_visible_even_when_the_equipment_leaves_in_the_same_event() {
    for together in [false, true] {
        let mut sc = board();
        let host = sc.card(A, Battlefield, "Test Hunt Guide");
        let other = sc.card(A, Battlefield, "Test Hunt Guide");
        let gear = sc.card(B, Battlefield, "Test Hunt Bell");
        sc.attach(gear, host);
        sc.card(B, Battlefield, "Test Clockwork Hare");
        sc.cards(A, Hand, &["Test Crack", "Test Shatter"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(gear)).join(" ");
        assert!(
            text.contains("an emblem you own") && text.contains("must be blocked if able"),
            "{text}"
        );
        if !together {
            s.cast("Test Crack").target_object(gear).pass_all();
        }
        s.cast("Test Shatter").pass_all();
        assert_eq!(hits(&s, other), 1);
        assert_eq!(hits(&s, host), if together { 2 } else { 1 });
    }
}

#[test]
fn cr_603_2d_two_grants_add_independently_on_the_bearers_own_death() {
    let mut sc = board();
    let host = sc.card(A, Battlefield, "Test Hunt Guide");
    for player in [A, B] {
        let gear = sc.card(player, Battlefield, "Test Hunt Bell");
        sc.attach(gear, host);
    }
    sc.card(A, Hand, "Test Crack");
    let mut s = Script::new(sc.build());
    s.cast("Test Crack").target_object(host).pass_all();
    assert_eq!(hits(&s, host), 3);
}

#[test]
fn cr_114_2_only_the_bearers_controller_gets_an_extra_emblem_trigger() {
    let mut sc = board();
    let host = sc.card(A, Battlefield, "Test Hunt Guide");
    let gear = sc.card(B, Battlefield, "Test Hunt Bell");
    sc.attach(gear, host);
    sc.card(A, Battlefield, "Test Mourning Stone");
    let victim = sc.card(B, Battlefield, "Test Clockwork Hare");
    sc.cards(A, Hand, &["Test Crack", "Test Hunt Oath"]);
    sc.card(B, Hand, "Test Hunt Oath");
    let mut s = Script::new(sc.build());
    s.cast("Test Hunt Oath")
        .pass_all()
        .pass()
        .cast("Test Hunt Oath")
        .pass_all();
    let own = s.st.zones.command[0];
    let foe = s.st.zones.command[1];
    assert_eq!(s.st.object(own).owner, A);
    s.cast("Test Crack").target_object(victim).pass_all();
    assert_eq!(hits(&s, host), 3);
    assert_eq!(hits(&s, own), 2);
    assert_eq!(hits(&s, foe), 1);
}

#[test]
fn cr_509_1c_first_strike_and_one_block_required_only_when_attacking() {
    let mut sc = board();
    sc.turn(A, Step::BeginningOfCombat);
    let host = sc.card(A, Battlefield, "Test Hunt Guide");
    let gear = sc.card(A, Battlefield, "Test Hunt Bell");
    sc.attach(gear, host);
    sc.cards(B, Battlefield, &["Test Clockwork Hare"; 2]);
    let mut s = Script::new(sc.build());
    assert!(!chars(&s.st, host).has(Keyword::FirstStrike));
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: host,
                defender: B,
            }
        })
        .pass_all();
    assert!(chars(&s.st, host).has(Keyword::FirstStrike));
    assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
    assert!(matches!(s.decision().prim, Primitive::PickN { min: 0, .. }));
    s.respond(Response::Pick(vec![]));
    assert!(matches!(s.decision().prim, Primitive::PickN { min: 1, .. }));
}

#[test]
fn reject_other_command_zone_sources_and_typed_block_requirements() {
    for bad in [
        GEAR.replace("Emblem.YouOwn", "Emblem.OppOwn"),
        GEAR.replace("Battlefield,Command", "Battlefield,Stack"),
        GEAR.replace("ValidCause$ Creature", "ValidCause$ Artifact"),
        GEAR.replace(
            "MustBeBlockedBy Creature",
            "MustBeBlockedBy Creature.Goblin",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
