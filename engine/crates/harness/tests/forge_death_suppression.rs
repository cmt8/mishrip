//! D-1186. See docs/rules-notes/d1186-death-suppression.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WARD:&str="Name:Test Dusk Keeper
ManaCost:1
Types:Creature Fox
PT:2/2
S:Mode$ DisableTriggers | ValidCause$ Creature | ValidMode$ ChangesZone,ChangesZoneAll | Destination$ Battlefield | Description$ Text.
S:Mode$ DisableTriggers | ValidCause$ Creature | ValidMode$ ChangesZone,ChangesZoneAll | Origin$ Battlefield | Destination$ Graveyard | Secondary$ True | Description$ Text.
Oracle:Text.";
const LAMP:&str="Name:Test Wake Lamp
ManaCost:1
Types:Artifact Creature Golem
PT:1/1
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Graveyard | Execute$ Glow | TriggerDescription$ Text.
SVar:Glow:DB$ GainLife | LifeAmount$ 4
Oracle:Text.";
const BIRD:&str="Name:Test Lonely Dove
ManaCost:1
Types:Creature Bird
PT:1/1
T:Mode$ ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Escape | TriggerDescription$ Text.
SVar:Escape:DB$ ChangeZone | Origin$ Graveyard | Destination$ Library | Shuffle$ True | Defined$ TriggeredCardLKICopy
Oracle:When Test Lonely Dove is put into a graveyard from anywhere, shuffle it into its owner's library.";
const AWAY:&str="Name:Test Silent Sky
ManaCost:2
Types:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Artifact | ReplaceWith$ Gone | Description$ Text.
SVar:Gone:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
Oracle:Text.";
const LATER:&str="Name:Test Call Home
ManaCost:0
Types:Instant
A:SP$ DelayedTrigger | ValidTgts$ Creature | Mode$ ChangesZone | RememberObjects$ Targeted | ValidCard$ Card.IsTriggerRemembered | Origin$ Battlefield | Destination$ Graveyard | ThisTurn$ True | Execute$ Rise | SpellDescription$ Text.
SVar:Rise:DB$ ChangeZone | Defined$ DelayTriggerRemembered | Origin$ Graveyard | Destination$ Battlefield
Oracle:Text.";
const MAKE:&str="Name:Test Moving Gears
ManaCost:0
Types:Instant
A:SP$ Animate | ValidTgts$ Artifact | Types$ Creature | Power$ 1 | Toughness$ 1 | SpellDescription$ Text.
Oracle:Text.";
const FOIL: &str = "Name:Test Tin Penny\nManaCost:1\nTypes:Artifact\nOracle:";
fn watch(name: &str, when: &str) -> String {
    let text = if when.contains("ChangesZoneAll") {
        "Whenever one or more permanents die, gain 1 life."
    } else {
        "Text."
    };
    format!(
        "Name:Test {name}\nManaCost:1\nTypes:Enchantment\nT:Mode$ {when} | TriggerZones$ Battlefield | Execute$ Glow | TriggerDescription$ Text.\nSVar:Glow:DB$ GainLife | LifeAmount$ 1\nOracle:{text}"
    )
}
fn scene(extra: &[&str], spell: &str) -> Scenario {
    let cast = format!(
        "Name:Test Clear\nManaCost:0\nTypes:Instant\nA:SP$ {spell} | SpellDescription$ Text.\nOracle:Text."
    );
    let mut all = vec![WARD, LAMP, BIRD, AWAY, LATER, MAKE, FOIL, &cast];
    all.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&all, &[]),
        1186,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, "Test Clear");
    sc
}
fn resolve(s: &mut Script) {
    for _ in 0..25 {
        if s.decision().prim == Primitive::Order {
            s.respond(Response::Order((0..s.options().len()).collect()));
        } else if s.kind() == ChoiceKind::Priority {
            if s.st.stack.is_empty() {
                return;
            }
            s.pass_all();
        } else {
            panic!("{:?}", s.kind())
        }
    }
    panic!("stuck");
}
fn triggered(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Triggered { .. }))
}
#[test]
fn leaves_and_dies_look_back_but_from_anywhere_rechecks_the_surviving_rule() {
    let leaves = watch(
        "Leave",
        "ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Creature",
    );
    let group = watch(
        "Group",
        "ChangesZoneAll | Origin$ Battlefield | Destination$ Graveyard | ValidCards$ Creature",
    );
    let grave = watch(
        "Arrival",
        "ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Creature.!token+YouOwn",
    );
    for (wipe, expected) in [(false, 0), (true, 2)] {
        let spell = if wipe {
            "DestroyAll | ValidCards$ Creature"
        } else {
            "Destroy | ValidTgts$ Creature"
        };
        let mut sc = scene(&[&leaves, &group, &grave], spell);
        let guard = sc.card(A, Battlefield, "Test Dusk Keeper");
        let lamp = sc.card(A, Battlefield, "Test Wake Lamp");
        sc.cards(
            A,
            Battlefield,
            &["Test Leave", "Test Group", "Test Arrival"],
        );
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(guard)).join(" ");
        assert!(
            text.contains("Creatures dying don't cause abilities to trigger"),
            "{text}"
        );
        s.cast("Test Clear");
        if !wipe {
            s.target_object(lamp);
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        resolve(&mut s);
        assert_eq!(triggered(&s), expected);
        assert_eq!(s.st.player(A).life, 40 + expected as i32);
        assert!(s.find(A, Graveyard, "Test Wake Lamp").is_some());
    }
}
#[test]
fn sacrifice_still_triggers_and_exile_is_an_ordinary_departure() {
    let leaves = watch(
        "Leave",
        "ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Creature",
    );
    let offer = watch("Offer", "Sacrificed | ValidCard$ Creature");
    for (exile, expected) in [(false, 1), (true, 2)] {
        let mut sc = scene(&[&leaves, &offer], "SacrificeAll | ValidCards$ Artifact");
        sc.card(B, Battlefield, "Test Dusk Keeper");
        sc.cards(
            A,
            Battlefield,
            &["Test Wake Lamp", "Test Leave", "Test Offer"],
        );
        if exile {
            sc.card(A, Battlefield, "Test Silent Sky");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Clear");
        resolve(&mut s);
        assert_eq!(triggered(&s), expected);
        assert!(
            s.find(A, if exile { Exile } else { Graveyard }, "Test Wake Lamp")
                .is_some()
        );
    }
}
#[test]
fn an_own_arrival_trigger_still_works_but_a_delayed_death_does_not() {
    let grave = watch(
        "Arrival",
        "ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Creature.!token+YouOwn",
    );
    let mut sc = scene(&[&grave], "Destroy | ValidTgts$ Creature");
    sc.card(B, Battlefield, "Test Dusk Keeper");
    sc.card(A, Battlefield, "Test Arrival");
    let bird = sc.card(A, Battlefield, "Test Lonely Dove");
    sc.card(A, Hand, "Test Call Home");
    let mut s = Script::new(sc.build());
    s.cast("Test Call Home").target_object(bird).pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    s.cast("Test Clear").target_object(bird);
    resolve(&mut s);
    assert_eq!(triggered(&s), 1);
    assert!(s.find(A, Library, "Test Lonely Dove").is_some());
    assert!(s.st.delayed.is_empty());
}
#[test]
fn a_group_with_a_noncreature_cause_survives_but_animated_artifacts_are_suppressed() {
    let group = watch(
        "Metal",
        "ChangesZoneAll | Origin$ Battlefield | Destination$ Graveyard | ValidCards$ Artifact",
    );
    for animate in [false, true] {
        let mut sc = scene(&[&group], "DestroyAll | ValidCards$ Artifact");
        sc.card(B, Battlefield, "Test Dusk Keeper");
        sc.cards(A, Battlefield, &["Test Metal", "Test Wake Lamp"]);
        let coin = sc.card(A, Battlefield, "Test Tin Penny");
        sc.card(A, Hand, "Test Moving Gears");
        let mut s = Script::new(sc.build());
        if animate {
            s.cast("Test Moving Gears").target_object(coin).pass_all();
        }
        s.cast("Test Clear");
        resolve(&mut s);
        assert_eq!(triggered(&s), usize::from(!animate));
    }
}
#[test]
fn a_graveyard_departure_caused_by_a_creature_entry_is_suppressed() {
    let watch = watch(
        "Echo",
        "ChangesZone | Origin$ Graveyard | Destination$ Any | ValidCard$ Card.YouOwn",
    );
    for (guard, target, count) in [
        (false, "Battlefield", 1),
        (true, "Battlefield", 0),
        (true, "Hand", 1),
    ] {
        let mut sc = scene(
            &[&watch],
            &format!(
                "ChangeZoneAll | ChangeType$ Creature.YouOwn | Origin$ Graveyard | Destination$ {target}"
            ),
        );
        if guard {
            sc.card(B, Battlefield, "Test Dusk Keeper");
        }
        sc.card(A, Battlefield, "Test Echo");
        sc.card(A, Graveyard, "Test Wake Lamp");
        let mut s = Script::new(sc.build());
        s.cast("Test Clear");
        resolve(&mut s);
        assert_eq!(triggered(&s), count);
    }
}
#[test]
fn a_land_dying_as_a_creature_counts_toward_first_time_but_cannot_trigger_it() {
    let watch=watch("Land Echo","ChangesZoneAll | ValidCards$ Land.YouOwn+!token | Origin$ Any | Destination$ Graveyard | FirstTime$ True")
        .replace("one or more permanents die", "one or more land cards are put into your graveyard from anywhere for the first time each turn");
    let coast = "Name:Test Silver Coast\nManaCost:no cost\nTypes:Land\nOracle:";
    let wood = "Name:Test Silver Woods\nManaCost:no cost\nTypes:Land Creature Forest Treefolk\nPT:1/1\nOracle:";
    let kill = "Name:Test Breaking Wave\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
    for together in [false, true] {
        let mut sc = scene(
            &[&watch, coast, wood, kill],
            "DestroyAll | ValidCards$ Land",
        );
        sc.card(B, Battlefield, "Test Dusk Keeper");
        sc.card(A, Battlefield, "Test Land Echo");
        let land = sc.card(A, Battlefield, "Test Silver Woods");
        sc.card(A, Battlefield, "Test Silver Coast");
        sc.card(A, Hand, "Test Breaking Wave");
        let mut s = Script::new(sc.build());
        if !together {
            s.cast("Test Breaking Wave").target_object(land).pass_all();
            assert_eq!(triggered(&s), 0);
        }
        s.cast("Test Clear");
        resolve(&mut s);
        assert_eq!(triggered(&s), usize::from(together));
    }
}
#[test]
fn unsupported_prohibitions_stay_blocked() {
    assert!(
        forge_test_blockers(WARD).is_empty(),
        "{:?}",
        forge_test_blockers(WARD)
    );
    for (from, to) in [
        ("Origin$ Battlefield", "Origin$ Any"),
        ("Destination$ Graveyard", "Destination$ Exile"),
        (
            "Secondary$ True",
            "Secondary$ True | ValidCard$ Creature.YouCtrl",
        ),
        ("ValidCause$ Creature", "ValidCause$ Artifact"),
        ("ChangesZone,ChangesZoneAll", "ChangesZone"),
    ] {
        assert!(
            !forge_test_blockers(&WARD.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
