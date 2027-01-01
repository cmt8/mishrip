//! D-297. CR 110.4a, 122.1, 205.2b. Invented scripts.
use card_model::CounterKind;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CLAIM: &str = "Name:Test Valley Claim\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Hand | ChangeType$ Card.YouOwn+Permanent | SpellDescription$ Text.\nOracle:Return all permanent cards from your graveyard to your hand.";
const ANVIL: &str = "Name:Test Valley Anvil\nManaCost:0\nTypes:Artifact\nOracle:";
const SHIP: &str = "Name:Test Valley Skiff\nManaCost:0\nTypes:Artifact Vehicle\nPT:1/2\nOracle:";
const CROSS: &str = "Name:Test Valley Coach\nManaCost:0\nTypes:Artifact Creature Vehicle Construct\nPT:1/2\nOracle:";
const DOLL: &str =
    "Name:Test Valley Dummy\nManaCost:0\nTypes:Artifact Creature Construct\nPT:1/2\nOracle:";
const STRENGTH: &str = "Name:Test Valley Forge\nManaCost:0\nTypes:Instant\n\
    A:SP$ PutCounterAll | ValidCards$ Artifact.Creature+YouCtrl,Vehicle.YouCtrl | ValidCardsDesc$ vehicle or artifact creature | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn setup(claim: &str, strength: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[claim, strength, ANVIL, SHIP, CROSS, DOLL], &[]),
        297,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}

#[test]
fn the_filter_controls_counter_placement_even_if_the_label_is_broader() {
    let card = STRENGTH.replace("vehicle or artifact creature", "any artifact");
    let mut sc = setup(CLAIM, &card);
    sc.card(A, Zone::Hand, "Test Valley Forge");
    let ids = [
        "Test Valley Coach",
        "Test Valley Dummy",
        "Test Valley Skiff",
        "Test Valley Anvil",
    ]
    .map(|n| sc.card(A, Zone::Battlefield, n));
    let theirs = sc.card(B, Zone::Battlefield, "Test Valley Coach");
    let mut s = Script::new(sc.build());
    s.cast("Test Valley Forge").pass_all();
    for (id, count) in ids.into_iter().chain([theirs]).zip([1, 1, 1, 0, 0]) {
        assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), count);
    }
}

#[test]
fn permanent_restriction_keeps_ownership_and_other_properties() {
    for filter in [
        "Card.YouOwn+Permanent",
        "Card.Permanent+YouOwn+nonLand",
        "Permanent.YouOwn",
    ] {
        let spell = CLAIM.replace("Card.YouOwn+Permanent", filter);
        let mut sc = setup(&spell, STRENGTH);
        sc.card(A, Zone::Hand, "Test Valley Claim");
        for p in [A, B] {
            for name in [
                "Forest",
                "Test Valley Anvil",
                "Test Valley Dummy",
                "Test Valley Forge",
                "Test Valley Claim",
            ] {
                sc.card(p, Zone::Graveyard, name);
            }
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Valley Claim").pass_all();
        for name in ["Test Valley Anvil", "Test Valley Dummy"] {
            assert!(s.find(A, Zone::Hand, name).is_some(), "{filter}");
            assert!(s.find(B, Zone::Graveyard, name).is_some(), "{filter}");
        }
        assert_eq!(
            s.find(A, Zone::Hand, "Forest").is_some(),
            !filter.contains("nonLand")
        );
        assert!(s.find(A, Zone::Graveyard, "Test Valley Forge").is_some());
        assert!(s.find(A, Zone::Hand, "Test Valley Claim").is_none());
    }
}

#[test]
fn a_description_cannot_substitute_for_a_filter_or_a_second_counter_instruction() {
    for bad in [
        STRENGTH.replace(
            "ValidCards$ Artifact.Creature+YouCtrl,Vehicle.YouCtrl | ",
            "",
        ),
        STRENGTH.replace("Artifact.Creature", "Artifact.UnknownProperty"),
        STRENGTH.replace("CounterType$", "ValidCards2$ Artifact | CounterType$"),
        CLAIM.replace("YouOwn+Permanent", "YouOwn+Permanent+UnknownProperty"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
