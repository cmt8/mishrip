//! D-238. CR 702.46a,b, 603.5, 603.10a. Invented scripts.
//! See docs/rules-notes/d238-soulshift.md.

use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Mist Guide\nManaCost:2 U\nTypes:Creature Spirit\nPT:1/2\nK:Soulshift:2\nOracle:Soulshift 2";
const TWIN: &str = "Name:Test Mist Twins\nManaCost:4 U\nTypes:Creature Spirit\nPT:3/3\nK:Soulshift:2\nK:Soulshift:2\nOracle:Soulshift 2, soulshift 2";
const SHRINE: &str = "Name:Test Mist Site\nManaCost:1 U\nTypes:Kindred Enchantment Spirit\nOracle:";
const MOTH: &str = "Name:Test Mist Moth\nManaCost:U\nTypes:Creature Spirit\nPT:1/1\nOracle:";
const FOX: &str = "Name:Test Mist Fox\nManaCost:U\nTypes:Creature Fox\nPT:1/1\nOracle:";
const KILL: &str = "Name:Test Mist Break\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![GUIDE, TWIN, SHRINE, MOTH, FOX, KILL];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        238,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Zone::Hand, "Test Mist Break");
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn kill(s: &mut Script, id: ObjectId) {
    s.cast("Test Mist Break").target_object(id).pay().pass_all();
}

fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| {
        *o == OptionDesc::Target {
            target: Target::Object(id),
        }
    })
}

fn answer(s: &mut Script, choice: OptionDesc) {
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("return Spirit", |_, o| *o == choice);
}

#[test]
fn target_a_spirit_card_then_decide_on_resolution() {
    let changeling = "Name:Test Mist Mask\nManaCost:1 U\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
    for accept in [true, false] {
        let mut sc = scenario(&[changeling]);
        let guide = sc.card(A, Zone::Battlefield, "Test Mist Guide");
        let shrine = sc.card(A, Zone::Graveyard, "Test Mist Site");
        let shape = sc.card(A, Zone::Graveyard, "Test Mist Mask");
        let other = sc.card(B, Zone::Graveyard, "Test Mist Site");
        let fox = sc.card(A, Zone::Graveyard, "Test Mist Fox");
        let mut s = Script::new(sc.build());
        kill(&mut s, guide);
        let costly = s.find(A, Zone::Graveyard, "Test Mist Guide").unwrap();
        assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
        assert!(offered(&s, shrine) && offered(&s, shape));
        assert!(!offered(&s, fox) && !offered(&s, other) && !offered(&s, costly));
        s.target_object(shrine);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        answer(
            &mut s,
            if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            },
        );
        assert_eq!(s.find(A, Zone::Hand, "Test Mist Site").is_some(), accept);
        assert_eq!(s.st.objects.contains_key(&shrine), !accept);
    }
}

#[test]
fn each_instance_can_target_the_same_card_or_a_different_one() {
    for same in [true, false] {
        let mut sc = scenario(&[]);
        let twins = sc.card(A, Zone::Battlefield, "Test Mist Twins");
        let shrine = sc.card(A, Zone::Graveyard, "Test Mist Site");
        let moth = sc.card(A, Zone::Graveyard, "Test Mist Moth");
        let mut s = Script::new(sc.build());
        kill(&mut s, twins);
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(Response::Order(vec![0, 1]));
        s.target_object(if same { moth } else { shrine })
            .target_object(moth);
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        answer(&mut s, OptionDesc::Accept);
        s.pass_all();
        if !same {
            answer(&mut s, OptionDesc::Accept);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Zone::Hand, "Test Mist Moth").is_some());
        assert_eq!(s.find(A, Zone::Hand, "Test Mist Site").is_some(), !same);
    }
}

#[test]
fn simultaneous_deaths_use_the_granted_ability_and_can_return_the_dead_recipient() {
    let grant = "Name:Test Mist Oak\nManaCost:2 U\nTypes:Creature Treefolk\nPT:1/3\n\
        S:Mode$ Continuous | AffectedZone$ Battlefield | Affected$ Creature.Other+YouCtrl | AddKeyword$ Soulshift:2 | Description$ Text.\nOracle:Text.";
    let wipe = "Name:Test Mist Storm\nManaCost:0\nTypes:Instant\n\
        A:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[grant, wipe]);
    sc.card(A, Zone::Battlefield, "Test Mist Oak");
    let old = sc.card(A, Zone::Battlefield, "Test Mist Moth");
    sc.card(A, Zone::Hand, "Test Mist Storm");
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Storm")
        .pay()
        .pass_all()
        .keep_graveyard_order();
    let new = s.find(A, Zone::Graveyard, "Test Mist Moth").unwrap();
    assert_ne!(old, new);
    s.target_object(new).pass_all();
    answer(&mut s, OptionDesc::Accept);
    assert!(s.find(A, Zone::Hand, "Test Mist Moth").is_some());
}

#[test]
fn stolen_source_targets_its_last_controllers_graveyard() {
    let steal = "Name:Test Mist Theft\nManaCost:0\nTypes:Instant\n\
        A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[steal]);
    let guide = sc.card(B, Zone::Battlefield, "Test Mist Guide");
    let own = sc.card(A, Zone::Graveyard, "Test Mist Site");
    let theirs = sc.card(B, Zone::Graveyard, "Test Mist Site");
    sc.card(A, Zone::Hand, "Test Mist Theft");
    let mut s = Script::new(sc.build());
    s.cast("Test Mist Theft")
        .target_object(guide)
        .pay()
        .pass_all();
    kill(&mut s, guide);
    assert!(offered(&s, own) && !offered(&s, theirs));
    s.target_object(own).pass_all();
    answer(&mut s, OptionDesc::Accept);
    assert!(s.find(A, Zone::Hand, "Test Mist Site").is_some());
    assert!(s.find(B, Zone::Graveyard, "Test Mist Guide").is_some());
}

#[test]
fn no_legal_targets_means_no_return_and_exile_does_not_trigger() {
    let exile = "Name:Test Mist Void\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    for exiled in [true, false] {
        let mut sc = scenario(&[exile]);
        let guide = sc.card(A, Zone::Battlefield, "Test Mist Guide");
        sc.card(A, Zone::Hand, "Test Mist Void");
        let mut s = Script::new(sc.build());
        if exiled {
            s.cast("Test Mist Void")
                .target_object(guide)
                .pay()
                .pass_all();
        } else {
            kill(&mut s, guide);
        }
        assert_eq!(
            s.count(|e| matches!(e, Event::Triggered{source,..} if *source==guide)),
            usize::from(!exiled)
        );
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn unsupported_values_stay_blocked() {
    for value in [
        "Soulshift",
        "Soulshift:",
        "Soulshift:N",
        "Soulshift:+2",
        "Soulshift:-1",
        "Soulshift:4294967296",
        "Soulshift:2:3",
    ] {
        assert!(
            !forge_test_blockers(&GUIDE.replace("Soulshift:2", value)).is_empty(),
            "{value}"
        );
    }
}
