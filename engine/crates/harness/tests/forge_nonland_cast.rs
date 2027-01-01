//! D-1228. Stop at a nonland card, test the proposed spell, keep an uncast match.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, step, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ribbon Hunt";
const HUNT: &str = "Name:Test Ribbon Hunt
ManaCost:0
Types:Artifact
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Find | TriggerDescription$ Text.
SVar:Find:DB$ DigUntil | Valid$ Card.nonLand | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | SubAbility$ Try
SVar:Try:DB$ Play | Defined$ Remembered | ValidSA$ Spell.cmcLE3 | WithoutManaCost$ True | Optional$ True | ForgetPlayed$ True | SubAbility$ Keep
SVar:Keep:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Hand | ForgetChanged$ True | ConditionDescription$ Otherwise
Oracle:Text.";
const GIFT: &str = "Name:Test Pearl Ribbon\nManaCost:2 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5\nOracle:Text.";
const HEAVY: &str = "Name:Test Stone Ribbon\nManaCost:4\nTypes:Artifact\nOracle:";
const TWIN: &str = "Name:Test Jade Ribbon\nManaCost:5\nTypes:Artifact\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Ivory Ribbon\nManaCost:2 W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const PRICE: &str = "Name:Test Brass Ribbon\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | Cost$ 2 Sac<1/Creature> | LifeAmount$ 6\nOracle:Text.";
const GAIN: &str = "Name:Test Warm Ribbon\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";

fn pending(script: &str, library: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[script, GIFT, HEAVY, TWIN, PRICE, GAIN], &[]),
        1228,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 8);
    sc.cards(A, Hand, &[NAME, "Test Warm Ribbon"]);
    sc.cards(A, Library, library);
    sc.card(A, Exile, "Test Pearl Ribbon");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s
}

#[test]
fn only_the_first_match_can_be_cast_or_kept_and_lands_stay_in_exile() {
    for cast in [true, false] {
        let mut s = pending(
            HUNT,
            &["Test Stone Ribbon", "Test Pearl Ribbon", "Forest", "Forest"],
        );
        let host = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(host)).join(" ");
        for phrase in [
            "nonland card",
            "without paying",
            "mana value is 3 or less",
            "your hand",
        ] {
            assert!(text.contains(phrase), "{text}");
        }
        let old = s.find(A, Exile, "Test Pearl Ribbon").unwrap();
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        let [OptionDesc::Card { card }] = s.options() else {
            panic!("{:?}", s.options())
        };
        assert_ne!(*card, old);
        assert_eq!(s.st.zones.libraries[0].len(), 1);
        let before = s.st.state_hash();
        assert!(step(&mut s.st, Response::Pick(vec![1])).is_err());
        assert_eq!(s.st.state_hash(), before);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            if cast {
                g.respond(Response::Pick(vec![0])).pass_all();
                assert_eq!(g.st.player(A).life, 45);
                assert!(g.find(A, Graveyard, "Test Pearl Ribbon").is_some());
            } else {
                g.respond(Response::Pick(vec![]));
                assert!(g.find(A, Hand, "Test Pearl Ribbon").is_some());
                assert!(g.st.stack.is_empty());
            }
            assert_eq!(g.find(A, Exile, "Test Pearl Ribbon"), Some(old));
            assert_eq!(g.st.zones.exile.len(), 3);
            assert!(g.find(A, Library, "Test Stone Ribbon").is_some());
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 0);
        }
        assert_eq!(&s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn a_cheap_other_face_is_eligible_despite_the_expensive_front() {
    let mut s = pending(HUNT, &["Test Jade Ribbon"]);
    s.pass_all();
    assert_eq!(s.options().len(), 1);
    s.cast_face("Test Ivory Ribbon").pass_all();
    assert_eq!(s.st.player(A).life, 44);
    assert!(s.find(A, Graveyard, "Test Jade Ribbon").is_some());
}

#[test]
fn high_value_or_an_unpayable_additional_cost_sends_the_card_to_hand() {
    for name in ["Test Stone Ribbon", "Test Brass Ribbon"] {
        let mut s = pending(HUNT, &["Test Pearl Ribbon", name, "Forest"]);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Hand, name).is_some());
        assert!(s.find(A, Library, "Test Pearl Ribbon").is_some());
        assert!(s.find(A, Exile, "Forest").is_some());
    }
}

#[test]
fn the_life_gained_bound_reads_changes_before_resolution() {
    let script = HUNT
        .replace("cmcLE3", "cmcLEValue")
        .replace("Oracle:", "SVar:Value:Count$LifeYouGainedThisTurn\nOracle:");
    for gain in [false, true] {
        let mut s = pending(&script, &["Test Pearl Ribbon"]);
        if gain {
            s.cast("Test Warm Ribbon").pay().pass_all();
        }
        s.pass_all();
        if gain {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { .. }));
            s.respond(Response::Pick(vec![0])).pass_all();
            assert_eq!(s.st.player(A).life, 48);
        } else {
            assert!(s.find(A, Hand, "Test Pearl Ribbon").is_some());
        }
    }
}

#[test]
fn lands_only_exhaust_the_library_without_adding_a_card_to_hand() {
    let mut s = pending(HUNT, &["Forest", "Forest"]);
    s.pass_all();
    assert!(s.st.zones.libraries[0].is_empty());
    assert_eq!(s.st.zones.exile.len(), 3);
    assert_eq!(s.st.zones.hands[0].len(), 1);
    assert!(s.st.stack.is_empty());
}

#[test]
fn other_permissions_and_rest_destinations_stay_blocked() {
    for bad in [
        HUNT.replace("cmcLE3", "cmcLT4"),
        HUNT.replace("cmcLE3", "cmcLEX"),
        HUNT.replace("ForgetPlayed$ True", "ForgetPlayed$ False"),
        HUNT.replace("Optional$ True", "Optional$ False"),
        HUNT.replace(
            "RevealedDestination$ Exile",
            "RevealedDestination$ Graveyard",
        ),
        HUNT.replace("Destination$ Hand", "Destination$ Graveyard"),
        HUNT.replace(
            "ForgetChanged$ True",
            "ForgetChanged$ True | Condition$ Bargain",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2240. The bound is strict and applies to the spell only after
// exiling the first nonland. No land skipped on the way is eligible.
const COASTAL: &str = "Name:Test Ribbon Crossing
ManaCost:0
Types:Instant
A:SP$ DigUntil | Valid$ Card.nonLand | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | NoPutDesc$ True | SubAbility$ Try
SVar:Try:DB$ Play | Defined$ Remembered | ValidSA$ Spell.cmcLTSize | WithoutManaCost$ True | Optional$ True | SubAbility$ ToHand
SVar:ToHand:DB$ ChangeZone | Origin$ Exile | Destination$ Hand | Defined$ Remembered | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
SVar:Size:Count$Valid Island.YouCtrl
K:Flashback:U
Oracle:Text.";
const STRAIT: &str =
    "Name:Test Ribbon Strait\nManaCost:no cost\nTypes:Land Island Mountain\nOracle:";
const DRY: &str = "Name:Test Ribbon Drought\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Land\nOracle:Text.";
const CROSSING: &str = "Test Ribbon Crossing";

fn crossing(library: &[&str], lands: &[&str], flashback: bool) -> Script {
    assert_eq!(forge_test_blockers(COASTAL), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[COASTAL, STRAIT, DRY, GIFT, GAIN, TWIN], &[]),
        2240,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 8);
    sc.cards(B, Battlefield, &["Island"; 4]);
    sc.cards(A, Battlefield, lands);
    sc.card(A, Hand, "Test Ribbon Drought");
    let source = sc.card(A, if flashback { Graveyard } else { Hand }, CROSSING);
    sc.cards(A, Library, library);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("less than the number of Islands you control"),
        "{text}"
    );
    if flashback {
        s.cast_with(CROSSING);
    } else {
        s.cast(CROSSING);
    }
    s.pay();
    s
}

#[test]
fn land_bound_checks_current_control_and_never_rounds_zero_up() {
    for (card, lands, remove) in [
        ("Test Warm Ribbon", vec!["Forest"], false),
        ("Test Pearl Ribbon", vec!["Island"; 3], false),
        (
            "Test Pearl Ribbon",
            vec!["Island", "Island", "Island", "Test Ribbon Strait"],
            true,
        ),
    ] {
        let mut s = crossing(&["Test Jade Ribbon", card, "Island"], &lands, false);
        if remove {
            s.cast("Test Ribbon Drought")
                .target("Test Ribbon Strait")
                .pay()
                .pass_all();
            assert!(s.find(A, Graveyard, "Test Ribbon Strait").is_some());
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Exile, "Island").is_some());
        assert!(s.find(A, Hand, card).is_some());
        assert!(s.find(A, Library, "Test Jade Ribbon").is_some());
    }
}

#[test]
fn land_bound_uses_a_nonbasic_subtype_then_checks_the_cast_face_during_flashback() {
    for cast in [false, true] {
        let mut s = crossing(
            &["Test Warm Ribbon", "Test Jade Ribbon", "Mountain"],
            &["Island", "Island", "Island", "Test Ribbon Strait"],
            true,
        );
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.options().len(), 1);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for game in [&mut s, &mut saved] {
            if cast {
                game.cast_face("Test Ivory Ribbon").pass_all();
                assert_eq!(game.st.player(A).life, 44);
                assert!(game.find(A, Graveyard, "Test Jade Ribbon").is_some());
            } else {
                game.respond(Response::Pick(vec![]));
                assert!(game.find(A, Hand, "Test Jade Ribbon").is_some());
            }
            assert!(game.find(A, Exile, CROSSING).is_some());
            assert!(game.find(A, Exile, "Mountain").is_some());
            assert!(game.find(A, Library, "Test Warm Ribbon").is_some());
        }
        assert_eq!(&s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn land_bound_does_not_reinterpret_an_inclusive_limit_or_incomplete_cleanup() {
    for bad in [
        COASTAL.replace("cmcLTSize", "cmcLESize"),
        COASTAL.replace("cmcLTSize", "cmcLT3"),
        COASTAL.replace("Island.YouCtrl", "Island.OppCtrl"),
        COASTAL.replace("Island.YouCtrl", "Land.YouCtrl"),
        COASTAL.replace("Optional$ True", "Optional$ False"),
        COASTAL.replace("Destination$ Hand", "Destination$ Graveyard"),
        COASTAL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
