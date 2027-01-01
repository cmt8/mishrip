//! D-1459. Search for an artifact and check a subtype after shuffling.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Clockworker";
const SEEK: &str = "Name:Test Clockworker\nManaCost:0\nTypes:Creature Human Artificer\nPT:1/2\n\
T:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Card.Self | OptionalDecider$ You | Execute$ Seek | TriggerDescription$ Text.\n\
SVar:Seek:DB$ ChangeZone | Origin$ Library | Destination$ Library | ChangeType$ Artifact | ChangeNum$ 1 | Reveal$ True | RememberChanged$ True | SubAbility$ Deliver\n\
SVar:Deliver:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Hand | ConditionCheckSVar$ Check | SubAbility$ Leave\n\
SVar:Leave:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | ConditionCheckSVar$ Check | ConditionSVarCompare$ LE0 | Destination$ Library | LibraryPosition$ 0 | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:Check:Count$Valid Card.Assassin+YouCtrl\nOracle:When Test Clockworker enters, you may search your library for an artifact card, reveal it, then shuffle. Put that card into your hand if you control an Assassin. Otherwise, put that card on top of your library.";
const TOOL: &str = "Name:Test Spindle\nManaCost:2\nTypes:Artifact\nOracle:";
const FRIEND: &str = "Name:Test Ally\nManaCost:1\nTypes:Creature Assassin\nPT:2/1\nOracle:";
const CLAN: &str = "Name:Test Family\nManaCost:1\nTypes:Kindred Enchantment Assassin\nOracle:";
const KILL: &str = "Name:Test Removal\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn setup(ally: Option<&str>) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SEEK, TOOL, FRIEND, CLAN, KILL], &[]),
        1459,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Library, "Test Spindle");
    sc.library(A, "Island", 3);
    sc.card(B, Battlefield, "Test Ally");
    if let Some(name) = ally {
        sc.card(A, Battlefield, name);
    }
    sc.card(A, Hand, "Test Removal");
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("an Assassin") && text.contains("artifact card") && text.contains("on top"),
        "{text}"
    );
    s.cast(NAME).pay().pass_all();
    s
}
#[test]
fn use_the_current_battlefield_and_the_original_found_card() {
    for (ally, kill) in [
        (Some("Test Ally"), false),
        (Some("Test Family"), false),
        (Some("Test Ally"), true),
        (None, false),
    ] {
        let mut s = setup(ally);
        let id = s.find(A, Library, "Test Spindle").unwrap();
        if kill {
            let a = s.find(A, Battlefield, "Test Ally").unwrap();
            s.cast("Test Removal").target_object(a).pay().pass_all();
        }
        s.pass_all().pick("accept", |_, o| *o == OptionDesc::Accept);
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut g] {
            t.pick("artifact", |_, o| *o == OptionDesc::Card { card: id });
            assert_eq!(t.kind(), ChoiceKind::Priority);
            assert_eq!(
                t.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards==&[id])),
                1
            );
            let reveal = t
                .events
                .iter()
                .position(|e| matches!(e, Event::Revealed { .. }))
                .unwrap();
            let shuffle = t
                .events
                .iter()
                .position(|e| matches!(e, Event::Shuffled { player: A }))
                .unwrap();
            assert!(reveal < shuffle);
            if ally.is_some() && !kill {
                assert!(t.find(A, Hand, "Test Spindle").is_some());
                assert_eq!(t.st.zones.libraries[0].len(), 11);
            } else {
                assert_eq!(t.st.zones.libraries[0].last(), Some(&id));
                assert_eq!(t.st.zones.libraries[0].len(), 12);
            }
        }
        assert_eq!(g.st.state_hash(), s.st.state_hash());
    }
}
#[test]
fn declining_and_failing_to_find_differ() {
    for decline in [true, false] {
        let mut s = setup(None);
        s.pass_all().pick("search", |_, o| {
            *o == if decline {
                OptionDesc::Decline
            } else {
                OptionDesc::Accept
            }
        });
        if !decline {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { player: A })),
            usize::from(!decline)
        );
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        assert_eq!(s.st.zones.libraries[0].len(), 12);
    }
}
#[test]
fn reject_unpaired_conditions_and_other_destinations() {
    for bad in [
        SEEK.replace("ConditionSVarCompare$ LE0", "ConditionSVarCompare$ GE0"),
        SEEK.replace("Card.Assassin+YouCtrl", "Card.Assassin+OppCtrl"),
        SEEK.replace("LibraryPosition$ 0", "LibraryPosition$ 1"),
        SEEK.replace("Reveal$ True", "Reveal$ False"),
        SEEK.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        SEEK.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
