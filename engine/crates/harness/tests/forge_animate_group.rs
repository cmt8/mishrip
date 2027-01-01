//! D-1561. See docs/rules-notes/d1561-animate-group.md.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Foundry Singer";
const ENTER: &str = "Name:Test Foundry Singer\nManaCost:0\nTypes:Creature Wizard\nPT:1/1\n\
    T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ March | TriggerDescription$ Text.\n\
    SVar:March:DB$ Animate | ValidTgts$ Artifact.nonCreature+YouCtrl | TargetMin$ 0 | TargetMax$ Limit | Power$ 4 | Toughness$ 2 | Types$ Creature | AtEOT$ Sacrifice\n\
    SVar:Limit:Count$Valid Artifact.nonCreature+YouCtrl\n\
    Oracle:When this creature enters, any number of target noncreature artifacts you control become 4/2 artifact creatures. Sacrifice them at the beginning of the next end step.";
const STONE: &str = "Name:Test Foundry Stone\nManaCost:0\nTypes:Artifact\nOracle:";
const BOT: &str =
    "Name:Test Foundry Bot\nManaCost:1\nTypes:Artifact Creature Golem\nPT:1/1\nOracle:";
const WAKE: &str = "Name:Test Foundry Wake\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Artifact | Types$ Creature | Power$ 2 | Toughness$ 5 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Foundry Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Foundry Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Foundry Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";

fn scene() -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ENTER, STONE, BOT, WAKE, KILL, STOP, STEAL], &[]),
        1561,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PostcombatMain);
    let ids = (0..4)
        .map(|_| sc.card(A, Battlefield, "Test Foundry Stone"))
        .collect::<Vec<_>>();
    sc.card(B, Battlefield, "Test Foundry Stone");
    sc.card(A, Battlefield, "Test Foundry Bot");
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test Foundry Wake",
            "Test Foundry Fall",
            "Test Foundry Hush",
        ],
    );
    sc.card(B, Hand, "Test Foundry Theft");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("any number of target noncreature artifacts you control")
            && text.contains("4/2")
            && !text.contains("until end of turn")
            && text.contains("next end step, sacrifice them"),
        "{text}"
    );
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 4 });
    for (o, id) in s.options().iter().zip(&ids) {
        assert_eq!(
            o,
            &OptionDesc::Target {
                target: Target::Object(*id)
            }
        );
    }
    (s, ids)
}

#[test]
fn only_legal_targets_are_animated_and_one_delayed_trigger_remembers_the_group() {
    let (mut s, ids) = scene();
    s.respond(Response::Pick(vec![0, 1, 2]));
    s.cast("Test Foundry Wake")
        .target_object(ids[1])
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects, [ids[0], ids[2]]);
    for i in [0, 2] {
        let c = chars(&s.st, ids[i]);
        assert!(c.is(CardType::Creature) && c.is(CardType::Artifact));
        assert_eq!((c.power, c.toughness), (Some(4), Some(2)));
    }
    assert_eq!(chars(&s.st, ids[1]).power, Some(2));
    assert!(!chars(&s.st, ids[3]).is(CardType::Creature));
    s.cast("Test Foundry Fall").target(NAME).pay().pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        let lost = g.st.zones.graveyards[A.index()]
            .iter()
            .filter(|&&id| g.name(id) == "Test Foundry Stone")
            .count();
        assert_eq!(lost, 2);
        assert!(g.find(A, Graveyard, NAME).is_some());
        assert_eq!(g.st.object(ids[1]).zone, Battlefield);
        assert_eq!(g.st.object(ids[3]).zone, Battlefield);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn countering_the_delayed_trigger_or_losing_control_leaves_the_animation_in_place() {
    for counter in [true, false] {
        let (mut s, ids) = scene();
        s.respond(Response::Pick(vec![0, 1])).pass_all();
        if !counter {
            s.pass()
                .cast("Test Foundry Theft")
                .target_object(ids[0])
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        if counter {
            let trigger = s.st.stack.last().unwrap().id;
            s.cast("Test Foundry Hush").target_object(trigger).pay();
        }
        s.pass_all();
        let turn = s.st.turn.turn_number;
        for _ in 0..8 {
            if s.st.turn.turn_number != turn {
                break;
            }
            assert_eq!(s.kind(), ChoiceKind::Priority);
            s.pass_all();
        }
        assert_ne!(s.st.turn.turn_number, turn);
        assert_eq!(chars(&s.st, ids[0]).power, Some(4));
        assert_eq!(s.st.object(ids[0]).zone, Battlefield);
        assert_eq!(s.st.zones.battlefield.contains(&ids[1]), counter);
        assert!(s.st.delayed.is_empty());
    }
}

#[test]
fn empty_or_all_illegal_groups_do_not_sacrifice_unselected_artifacts() {
    for empty in [true, false] {
        let (mut s, ids) = scene();
        if empty {
            s.respond(Response::Pick(vec![]));
        } else {
            s.respond(Response::Pick(vec![0]))
                .cast("Test Foundry Wake")
                .target_object(ids[0])
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert!(ids.iter().all(|&id| chars(&s.st, id).power != Some(4)));
        assert!(s.st.delayed.iter().all(|d| d.objects.is_empty()));
    }
}
#[test]
fn reject_an_unconfirmed_duration_different_group_or_changed_rider() {
    for bad in [
        ENTER.replace(
            "4/2 artifact creatures.",
            "4/2 artifact creatures until end of turn.",
        ),
        ENTER.replace(
            "Count$Valid Artifact.nonCreature+YouCtrl",
            "Count$Valid Artifact.YouCtrl",
        ),
        ENTER.replace("AtEOT$ Sacrifice", "AtEOT$ Destroy"),
        ENTER.replace("TargetMin$ 0", "TargetMin$ 1"),
        ENTER.replace("Power$ 4", "Power$ 3"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
