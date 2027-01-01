//! D-910. CR 702.58, 603.4 and 122.5.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAND: &str = "Name:Test Cedar Ring\nManaCost:no cost\nTypes:Land\nK:Graft:1\n\
 R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Tap | Description$ Text.\n\
 SVar:Tap:DB$ Tap | Defined$ Self | ETB$ True\nOracle:Test Cedar Ring enters tapped.\\nGraft 1";
const DONOR: &str =
    "Name:Test Cedar Hare\nManaCost:0\nTypes:Creature Rabbit\nPT:0/0\nK:Graft:1\nOracle:Graft 1";
const BIRD: &str = "Name:Test Cedar Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Flash\nK:Shroud\nOracle:Flash\\nShroud";
const FOX: &str = "Name:Test Cedar Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const CUT: &str = "Name:Test Cedar Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const DRAIN: &str = "Name:Test Cedar Leak\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WALL: &str = "Name:Test Cedar Fence\nManaCost:0\nTypes:Creature Wall\nPT:0/3\nS:Mode$ CantPutCounter | ValidCard$ Creature.OppCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Cedar Spray\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
fn scene(donor: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LAND, donor, BIRD, FOX, CUT, DRAIN, WALL, DOUBLE], &[]),
        910,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.cards(
        A,
        Hand,
        &["Test Cedar Fox", "Test Cedar Cut", "Test Cedar Leak"],
    );
    sc.card(B, Hand, "Test Cedar Bird");
    sc
}
fn entry(s: &mut Script, name: &str) -> ObjectId {
    if s.kind() == ChoiceKind::ChooseReplacement {
        s.respond(Response::Pick(vec![0]));
    }
    s.find(A, Battlefield, name).unwrap()
}
fn decide(s: &mut Script, yes: bool) {
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, A));
    s.pick("transfer", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn a_noncreature_can_transfer_to_an_opponents_untargetable_creature() {
    for yes in [false, true] {
        let mut sc = scene(DONOR);
        let land = sc.card(A, Hand, "Test Cedar Ring");
        let mut s = Script::new(sc.build());
        s.pick("play land", |_, o| {
            *o == OptionDesc::PlayLand { card: land }
        });
        let source = entry(&mut s, "Test Cedar Ring");
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("Graft 1") && text.contains("This land enters with"),
            "{text}"
        );
        assert!(s.st.object(source).tapped);
        assert_eq!(s.st.object(source).counters_of(PlusOne), 1);
        s.pass().cast("Test Cedar Bird").pass_all();
        assert_eq!(s.st.stack.len(), 1);
        assert!(s.st.stack[0].all_targets().next().is_none());
        let bird = s.find(B, Battlefield, "Test Cedar Bird").unwrap();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            decide(g, yes);
            assert_eq!(g.st.object(source).counters_of(PlusOne), u32::from(!yes));
            assert_eq!(g.st.object(bird).counters_of(PlusOne), u32::from(yes));
            g.cast("Test Cedar Fox").pass_all();
            assert_eq!(g.st.stack.len(), usize::from(!yes));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn a_failed_transfer_cannot_remove_a_counter() {
    for reason in ["blocked", "left", "lost", "drained"] {
        let mut sc = scene(DONOR);
        let id = sc.card(A, Battlefield, "Test Cedar Ring");
        sc.counters(id, PlusOne, 1);
        if reason == "blocked" {
            sc.card(B, Battlefield, "Test Cedar Fence");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Cedar Fox").pass_all();
        let fox = s.find(A, Battlefield, "Test Cedar Fox").unwrap();
        assert_eq!(s.st.stack.len(), 1);
        match reason {
            "left" => {
                s.cast("Test Cedar Cut").target_object(fox).pass_all();
            }
            "lost" => {
                s.cast("Test Cedar Cut").target_object(id).pass_all();
            }
            "drained" => {
                s.cast("Test Cedar Leak").target_object(id).pass_all();
            }
            _ => {}
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        if reason != "lost" {
            assert_eq!(
                s.st.object(id).counters_of(PlusOne),
                u32::from(reason != "drained")
            );
        }
        if reason != "left" {
            assert_eq!(s.st.object(fox).counters_of(PlusOne), 0);
        }
    }
}
#[test]
fn instances_are_separate_and_only_the_placement_is_doubled() {
    for twice in [false, true] {
        let card = if twice {
            DONOR.replace("K:Graft:1", "K:Graft:1\nK:Graft:2")
        } else {
            DONOR.into()
        };
        let mut sc = scene(&card);
        sc.card(A, Hand, "Test Cedar Hare");
        let mut s = Script::new(sc.build());
        s.cast("Test Cedar Hare").pass_all();
        let hare = entry(&mut s, "Test Cedar Hare");
        assert_eq!(
            s.st.object(hare).counters_of(PlusOne),
            if twice { 3 } else { 1 }
        );
        assert!(s.st.stack.is_empty());
        s.cast("Test Cedar Fox").pass_all();
        let fox = s.find(A, Battlefield, "Test Cedar Fox").unwrap();
        if s.kind() == ChoiceKind::OrderTriggers {
            s.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(s.st.stack.len(), 1 + usize::from(twice));
        decide(&mut s, true);
        if twice {
            decide(&mut s, true);
            assert_eq!(s.st.object(hare).counters_of(PlusOne), 1);
        } else {
            assert!(s.find(A, Graveyard, "Test Cedar Hare").is_some());
        }
        assert_eq!(s.st.object(fox).counters_of(PlusOne), 1 + u32::from(twice));
    }
    let mut sc = scene(DONOR);
    sc.card(A, Battlefield, "Test Cedar Spray");
    let source = sc.card(A, Battlefield, "Test Cedar Ring");
    sc.counters(source, PlusOne, 1);
    let mut s = Script::new(sc.build());
    s.cast("Test Cedar Fox").pass_all();
    let fox = s.find(A, Battlefield, "Test Cedar Fox").unwrap();
    decide(&mut s, true);
    assert_eq!(s.st.object(source).counters_of(PlusOne), 0);
    assert_eq!(s.st.object(fox).counters_of(PlusOne), 2);
}
#[test]
fn reject_unsupported_keyword_values_and_nonpermanents() {
    for bad in [
        DONOR.replace("Graft:1", "Graft:X"),
        DONOR.replace("Graft:1", "Graft:1:Other"),
        DONOR.replace("Graft:1", "Graft:0"),
        CUT.replace("Oracle:", "K:Graft:2\nOracle:"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
