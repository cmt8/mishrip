//! D-1760. See docs/rules-notes/d1760-becomes-crewed.md.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Reed Raft";
const RAFT: &str = "Name:Test Reed Raft\nManaCost:2\nTypes:Artifact Vehicle\nPT:4/6\n\
T:Mode$ BecomesCrewed | ValidCard$ Card.Self | Execute$ Sail | TriggerDescription$ Text.\n\
SVar:Sail:DB$ Animate | ValidTgts$ Vehicle.YouCtrl+Other | TargetMin$ 0 | TargetMax$ 1 | Types$ Creature,Artifact\n\
K:Crew:2\nOracle:Up to one other target Vehicle you control becomes a creature.";
const BOAT: &str =
    "Name:Test Reed Boat\nManaCost:1\nTypes:Artifact Vehicle\nPT:3/4\nK:Crew:1\nOracle:Crew 1";
const ELF: &str = "Name:Test Reed Elf\nManaCost:1\nTypes:Creature Elf\nPT:2/2\nOracle:";
const DENY: &str = "Name:Test Reed Squall\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Reed Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Copy target activated ability.";
const STOP: &str = "Name:Test Reed Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Script, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RAFT, BOAT, ELF, DENY, COPY, STOP], &[]),
        1760,
    );
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.turn(A, Step::PostcombatMain);
    let raft = sc.card(A, Battlefield, NAME);
    let boat = sc.card(A, Battlefield, "Test Reed Boat");
    sc.card(B, Battlefield, "Test Reed Boat");
    sc.cards(
        A,
        Hand,
        &["Test Reed Break", "Test Reed Squall", "Test Reed Echo"],
    );
    let elf = sc.card(A, Battlefield, "Test Reed Elf");
    (Script::new(sc.build()), raft, boat, elf)
}
fn crew(s: &mut Script, elf: ObjectId) {
    s.activate(NAME)
        .pick("tap", |_, o| *o == OptionDesc::Card { card: elf });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.object(elf).tapped);
}
fn creature(s: &Script, id: ObjectId) -> bool {
    chars(&s.st, id).is(CardType::Creature)
}
#[test]
fn only_after_crew_resolves_choose_another_controlled_vehicle() {
    let (mut s, raft, boat, elf) = scene();
    let words = rules_text(s.st.card_def(raft)).join(" ");
    assert!(
        words.contains("becomes crewed")
            && words.contains("up to one other target Vehicle you control"),
        "{words}"
    );
    crew(&mut s, elf);
    assert!(!creature(&s, raft));
    s.pass_all();
    assert!(creature(&s, raft));
    assert!(!creature(&s, boat));
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    let targets: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::Target { target } = o {
                Some(*target)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(targets, [Target::Object(boat)]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(boat).pass_all();
        let c = chars(&g.st, boat);
        assert!(c.is(CardType::Creature) && c.is(CardType::Artifact) && c.has_subtype("Vehicle"));
        assert_eq!((c.power, c.toughness), (Some(3), Some(4)));
        g.pass_all().pass_all();
        assert_eq!(g.st.turn.active, B);
        assert!(!creature(g, raft) && !creature(g, boat));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_copy_and_original_each_trigger_even_when_already_a_creature() {
    let (mut s, raft, boat, elf) = scene();
    crew(&mut s, elf);
    let original = s.st.stack[0].id;
    s.cast("Test Reed Echo")
        .target_object(original)
        .pass_all()
        .pass_all();
    assert!(creature(&s, raft));
    assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
    s.respond(Response::Pick(vec![])).pass_all();
    assert!(!creature(&s, boat));
    s.pass_all().target_object(boat).pass_all();
    assert!(creature(&s, boat));
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_counter_or_departure_before_resolution_prevents_the_trigger() {
    for counter in [true, false] {
        let (mut s, raft, boat, elf) = scene();
        crew(&mut s, elf);
        if counter {
            let id = s.st.stack[0].id;
            s.cast("Test Reed Squall").target_object(id).pass_all();
            assert!(!creature(&s, raft));
        } else {
            s.cast("Test Reed Break")
                .target_object(raft)
                .pass_all()
                .pass_all();
            assert!(s.find(A, Graveyard, NAME).is_some());
        }
        assert!(s.st.stack.is_empty());
        assert!(!creature(&s, boat));
    }
}
#[test]
fn an_illegal_target_does_not_get_replaced() {
    let (mut s, raft, boat, elf) = scene();
    crew(&mut s, elf);
    s.pass_all().target_object(boat);
    s.cast("Test Reed Break")
        .target_object(boat)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(creature(&s, raft));
    assert!(s.find(A, Graveyard, "Test Reed Boat").is_some());
}
#[test]
fn unsupported_crew_filters_stay_blocked() {
    for field in [
        "ValidCard$ Vehicle",
        "ValidCard$ Card.Self | FirstTimeCrewed$ True",
        "ValidCard$ Card.Self | ValidCrewAmount$ GE3",
        "ValidCard$ Card.Self | TriggerZones$ Graveyard",
    ] {
        assert!(
            !forge_test_blockers(&RAFT.replace("ValidCard$ Card.Self", field)).is_empty(),
            "{field}"
        );
    }
}

// D-2212. Include a wrong first payment and a copied correct one.
const REGATTA:&str="Name:Test Reed Raft
ManaCost:2
Types:Artifact Vehicle
PT:4/6
T:Mode$ BecomesCrewed | ValidCard$ Card.Self | FirstTimeCrewed$ True | ValidCrewAmount$ 2 | Execute$ Sail
SVar:Sail:DB$ Animate | Defined$ Self | Duration$ UntilEndOfTurn | Triggers$ Prize
SVar:Prize:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | TriggerZones$ Battlefield | Execute$ Draw | TriggerDescription$ Text.
SVar:Draw:DB$ Draw | NumCards$ 1
K:Crew:2
Oracle:Text.";
#[test]
fn cr_702_122e_the_first_resolution_tracks_only_that_activations_crew() {
    for (counter_first, copy_second, success) in [
        (false, false, false),
        (true, false, true),
        (true, true, true),
    ] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[REGATTA, ELF, DENY, COPY], &[]),
            2212,
        );
        for p in [A, B] {
            sc.library(p, "Island", 10);
        }
        sc.turn(A, Step::PrecombatMain);
        let raft = sc.card(A, Battlefield, NAME);
        let first = sc.card(A, Battlefield, "Test Reed Elf");
        let second = sc.card(A, Battlefield, "Test Reed Elf");
        let third = sc.card(A, Battlefield, "Test Reed Elf");
        sc.cards(A, Hand, &["Test Reed Echo", "Test Reed Squall"]);
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(raft)).join(" ");
        assert!(
            words.contains("first time each turn") && words.contains("exactly 2 creatures"),
            "{words}"
        );
        s.activate(NAME)
            .pick("first", |_, o| *o == OptionDesc::Card { card: first })
            .pick("stop", |_, o| *o == OptionDesc::Decline);
        if counter_first {
            let id = s.st.stack[0].id;
            s.cast("Test Reed Squall").target_object(id);
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        s.activate(NAME)
            .pick("second", |_, o| *o == OptionDesc::Card { card: second })
            .pick("third", |_, o| *o == OptionDesc::Card { card: third });
        if copy_second {
            let id = s.st.stack[0].id;
            s.cast("Test Reed Echo").target_object(id).pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert!(creature(g, raft));
            assert_eq!(
                g.st.stack.len(),
                usize::from(success) + usize::from(copy_second)
            );
            if success {
                g.pass_all();
            }
            if copy_second {
                g.pass_all();
            }
            assert!(g.st.stack.is_empty());
            let before = g.st.zones.list(Hand, A).len();
            g.pass_all().pass_all().pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: raft,
                    defender: B,
                }
            });
            for _ in 0..8 {
                if g.st.player(B).life < 40 {
                    break;
                }
                g.pass_all();
            }
            assert_eq!(g.st.player(B).life, 36);
            assert_eq!(g.st.stack.len(), usize::from(success));
            if success {
                g.pass_all();
            }
            assert_eq!(
                g.st.zones.list(Hand, A).len(),
                before + usize::from(success)
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
    for bad in [
        REGATTA.replace("ValidCrewAmount$ 2", "ValidCrewAmount$ GE2"),
        REGATTA.replace("FirstTimeCrewed$ True", "FirstTimeCrewed$ False"),
        REGATTA.replace(
            "ValidCrewAmount$ 2",
            "ValidCrewAmount$ 2 | ValidCrew$ Creature.Elf",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
