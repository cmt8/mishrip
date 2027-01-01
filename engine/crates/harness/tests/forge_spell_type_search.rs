//! D-1440. The cast-trigger exile and library search are distinct.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{self, *},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH:&str="Name:Test Mirror Tunnel
ManaCost:2 R
Types:Artifact
T:Mode$ SpellCast | ValidCard$ Card.wasCastFromTheirHand | Execute$ Start | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Start:DB$ ChangeZone | Origin$ Stack | Destination$ Exile | Defined$ TriggeredCardLKICopy | Imprint$ True | SubAbility$ Seek
SVar:Seek:DB$ DigUntil | Defined$ TriggeredCardController | Valid$ Card.sharesCardTypeWith TriggeredCardLKICopy | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | ImprintRevealed$ True | SubAbility$ Offer
SVar:Offer:DB$ Play | Defined$ Remembered | Controller$ TriggeredCardController | WithoutManaCost$ True | ValidSA$ Spell | Optional$ True | SubAbility$ Back
SVar:Back:DB$ ChangeZoneAll | Origin$ Exile | Destination$ Library | LibraryPosition$ -1 | RandomOrder$ True | ChangeType$ Card.IsRemembered,Card.IsImprinted | SubAbility$ End
SVar:End:DB$ Cleanup | ClearImprinted$ True | ClearRemembered$ True
Oracle:Whenever a player casts a spell from their hand, exile it. Search for a card of the same type. They may cast it without paying its mana cost.";
const SPARK: &str = "Name:Test Tunnel Spark\nManaCost:0\nTypes:Instant\nK:Flashback:0\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WELL: &str = "Name:Test Well\nManaCost:8 W\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 7 | SpellDescription$ Text.\nOracle:Text.";
const GIANT: &str = "Name:Test Tunnel Giant\nManaCost:6\nTypes:Creature Giant\nPT:4/6\nOracle:";
const ROBOT: &str =
    "Name:Test Toy\nManaCost:0\nTypes:Legendary Artifact Creature Golem\nPT:1/2\nOracle:";
const SHOP: &str = "Name:Test Shop\nManaCost:no cost\nTypes:Artifact Land\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const GATE: &str = "Name:Test Closed Gate\nManaCost:2\nTypes:Artifact\nA:AB$ Counter | Cost$ T | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const HIKER: &str = "Name:Test Hiker\nManaCost:3\nTypes:Creature Human Scout\nPT:2/1\n\
AlternateMode:Adventure\nOracle:\n\nALTERNATE\n\nName:Test Climb\nManaCost:0\nTypes:Instant Adventure\n\
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SPLIT: &str = "Name:Test Wind\nManaCost:3\nTypes:Sorcery\nK:Fuse\nA:SP$ GainLife | LifeAmount$ 9 | SpellDescription$ Text.\n\
AlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test Ice\nManaCost:2\nTypes:Instant\n\
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn setup(library: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[WATCH, SPARK, WELL, GIANT, ROBOT, SHOP, GATE, HIKER, SPLIT],
            &[],
        ),
        1440,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Island", 6);
    sc.card(B, Battlefield, "Test Mirror Tunnel");
    sc.cards(A, Library, library);
    sc
}
fn names(s: &Script, zone: Zone) -> Vec<String> {
    s.st.zones
        .list(zone, A)
        .iter()
        .map(|&id| s.name(id))
        .collect()
}
fn offer(s: &Script) {
    assert_eq!(s.who(), A);
    assert!(
        matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }),
        "{:?}",
        s.kind()
    );
}

#[test]
fn cr_608_2g_caster_chooses_and_only_leftovers_join_the_original_on_the_bottom() {
    for accept in [true, false] {
        let mut sc = setup(&["Plains", "Test Well", "Test Tunnel Giant", "Island"]);
        sc.card(A, Hand, "Test Tunnel Spark");
        let mut s = Script::new(sc.build());
        let def =
            s.st.card_def(s.find(B, Battlefield, "Test Mirror Tunnel").unwrap());
        let text = rules_text(def).join(" ");
        assert!(
            text.contains("their hand") && text.contains("shares a card type"),
            "{text}"
        );
        s.cast("Test Tunnel Spark").pass_all();
        offer(&s);
        assert_eq!(
            names(&s, Exile),
            [
                "Test Tunnel Spark",
                "Island",
                "Test Tunnel Giant",
                "Test Well"
            ]
        );
        assert_eq!(names(&s, Library), ["Plains"]);
        let mut expected = names(&s, Exile);
        if accept {
            expected.pop();
        }
        expected.reverse();
        s.st.rng.clone().shuffle(&mut expected);
        expected.reverse();
        expected.push("Plains".into());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(if accept { vec![0] } else { vec![] }));
            assert_eq!(names(g, Library), expected);
            assert!(g.st.zones.exile.is_empty());
            assert_eq!(g.st.stack.len(), usize::from(accept));
            if accept {
                g.pass_all();
            }
            assert_eq!(g.st.player(A).life, if accept { 47 } else { 40 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_608_2h_adventure_spell_types_even_if_countered_and_combined_split_match() {
    for countered in [false, true] {
        let mut sc = setup(&["Plains", "Test Wind // Test Ice", "Test Tunnel Giant"]);
        sc.card(A, Hand, "Test Hiker");
        sc.card(B, Battlefield, "Test Closed Gate");
        let mut s = Script::new(sc.build());
        s.cast_face("Test Climb");
        let original = s.st.stack[0].id;
        if countered {
            s.pass()
                .activate("Test Closed Gate")
                .target_object(original)
                .pay()
                .pass_all();
            assert!(s.find(A, Graveyard, "Test Hiker").is_some());
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        offer(&s);
        assert_eq!(s.options().len(), 2, "either half but never fuse");
        assert_eq!(names(&s, Library), ["Plains"]);
        // The sorcery half is legal although only the instant half matched.
        s.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(s.st.player(A).life, 49);
        assert_eq!(
            names(&s, Library).contains(&"Test Hiker".to_string()),
            !countered
        );
    }
}

#[test]
fn test_the_regular_characteristics_in_exile_then_allow_either_spell() {
    let mut sc = setup(&["Plains", "Test Well", "Test Hiker"]);
    sc.card(A, Hand, "Test Tunnel Spark");
    let mut s = Script::new(sc.build());
    s.cast("Test Tunnel Spark").pass_all();
    offer(&s);
    assert_eq!(
        names(&s, Exile),
        ["Test Tunnel Spark", "Test Hiker", "Test Well"]
    );
    assert_eq!(s.options().len(), 1);

    let mut sc = setup(&["Plains", "Test Hiker"]);
    sc.card(A, Hand, "Test Toy");
    let mut s = Script::new(sc.build());
    s.cast("Test Toy").pass_all();
    offer(&s);
    assert_eq!(s.options().len(), 2);
    s.cast_face("Test Climb").pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert!(s.find(A, Exile, "Test Hiker").is_some());
}

#[test]
fn artifact_land_stops_the_search_without_offering_a_land_play() {
    let mut sc = setup(&["Test Tunnel Giant", "Test Shop"]);
    sc.card(A, Hand, "Test Toy");
    let mut s = Script::new(sc.build());
    s.cast("Test Toy").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(names(&s, Library).len(), 3);
    assert_eq!(names(&s, Library).last().unwrap(), "Test Tunnel Giant");
}

#[test]
fn cr_903_9b_no_match_replaces_only_the_commander_return() {
    let mut sc = setup(&["Test Well", "Plains"]);
    sc.commander(A, Hand, "Test Toy");
    let mut s = Script::new(sc.build());
    s.cast("Test Toy").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick("command", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(A, Command, "Test Toy").is_some());
    assert_eq!(names(&s, Library).len(), 2);
    assert!(s.st.zones.exile.is_empty());
}

#[test]
fn flashback_cast_does_not_trigger_and_empty_library_keeps_the_original() {
    for from_hand in [false, true] {
        let mut sc = setup(&[]);
        sc.card(
            A,
            if from_hand { Hand } else { Graveyard },
            "Test Tunnel Spark",
        );
        let mut s = Script::new(sc.build());
        if from_hand {
            s.cast("Test Tunnel Spark").pass_all();
            assert_eq!(names(&s, Library), ["Test Tunnel Spark"]);
        } else {
            s.cast_with("Test Tunnel Spark").pass_all();
            assert!(names(&s, Library).is_empty());
            assert_eq!(s.st.player(A).life, 41);
        }
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn require_the_complete_trigger_chain() {
    for bad in [
        WATCH.replace("Imprint$ True", "Imprint$ False"),
        WATCH.replace("TriggeredCardController", "You"),
        WATCH.replace("Optional$ True", "Optional$ False"),
        WATCH.replace("Card.IsRemembered,", ""),
        WATCH.replace("RandomOrder$ True", "RandomOrder$ False"),
        WATCH.replace("sharesCardTypeWith", "sharesColorWith"),
        WATCH.replace(" | ClearRemembered$ True", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
