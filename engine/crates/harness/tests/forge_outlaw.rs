//! D-1188. See docs/rules-notes/d1188-outlaw.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const AIM: &str = "Name:Test Honest Hunt\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature.!Outlaw | SpellDescription$ Text.\nOracle:Destroy target non-outlaw creature.";
const SCARF: &str = "Name:Test Black Scarf\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | Types$ Pirate | SpellDescription$ Text.\nOracle:Text.";
const ASCEND: &str = "Name:Test Old Ledger\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$Valid Permanent.Outlaw+YouCtrl\nOracle:Text.";
const CUT: &str = "Name:Test Camp Gear\nManaCost:4\nTypes:Artifact\nK:Affinity:Outlaw\nOracle:Affinity for outlaws";
const RETURN: &str = "Name:Test Bail\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouOwn+Outlaw | SpellDescription$ Text.\nOracle:Return target outlaw creature card from your graveyard to your hand.";
const SIGIL: &str = "Name:Test Old Sigil\nManaCost:1\nTypes:Kindred Artifact Mercenary\nOracle:";
const DOUBLE: &str =
    "Name:Test Wharf Raider\nManaCost:1\nTypes:Creature Pirate Rogue\nPT:1/1\nOracle:";
const MIMIC: &str = "Name:Test Veiled Vendor\nManaCost:1\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const CAT: &str = "Name:Test Alley Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";
fn scene() -> Scenario {
    let types = ["Assassin", "Mercenary", "Pirate", "Rogue", "Warlock"];
    let creatures = types.map(|kind| {
        format!("Name:Test Roving {kind}\nManaCost:1\nTypes:Creature {kind}\nPT:1/1\nOracle:")
    });
    let mut all = vec![AIM, SCARF, ASCEND, CUT, RETURN, SIGIL, DOUBLE, MIMIC, CAT];
    all.extend(creatures.iter().map(String::as_str));
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&all, &[]),
        1188,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
#[test]
fn all_five_creature_types_and_changeling_are_excluded_and_a_type_gain_saves_a_target() {
    for respond in [false, true] {
        let mut sc = scene();
        sc.cards(
            B,
            Battlefield,
            &[
                "Test Roving Assassin",
                "Test Roving Mercenary",
                "Test Roving Pirate",
                "Test Roving Rogue",
                "Test Roving Warlock",
                "Test Veiled Vendor",
            ],
        );
        let cat = sc.card(B, Battlefield, "Test Alley Cat");
        let card = sc.card(A, Hand, "Test Honest Hunt");
        sc.card(B, Hand, "Test Black Scarf");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(card)).join(" ");
        assert!(text.contains("target non-outlaw creature"), "{text}");
        s.cast("Test Honest Hunt");
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(cat)
            }]
        );
        s.target_object(cat);
        if respond {
            s.pass()
                .cast("Test Black Scarf")
                .target_object(cat)
                .pass_all();
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(s.st.still_there(cat), respond);
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn affinity_and_count_include_kindred_permanents_and_count_multiple_types_only_once() {
    for land in [false, true] {
        let mut sc = scene();
        sc.cards(
            A,
            Battlefield,
            &[
                "Test Wharf Raider",
                "Test Veiled Vendor",
                "Test Old Sigil",
                "Test Alley Cat",
            ],
        );
        sc.card(B, Battlefield, "Test Roving Warlock");
        if land {
            sc.card(A, Battlefield, "Forest");
        }
        sc.card(A, Hand, "Test Camp Gear");
        let count = sc.card(A, Hand, "Test Old Ledger");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(count)).join(" ");
        assert!(text.contains("outlaws you control"), "{text}");
        s.cast("Test Old Ledger").pass_all();
        assert_eq!(s.st.player(A).life, 43);
        assert_eq!(s.can_cast("Test Camp Gear"), land);
        if land {
            s.cast("Test Camp Gear").pay().pass_all();
        }
    }
}
#[test]
fn a_creature_card_restriction_still_applies_in_the_graveyard() {
    let mut sc = scene();
    sc.cards(A, Graveyard, &["Test Alley Cat", "Test Old Sigil"]);
    sc.card(B, Graveyard, "Test Roving Warlock");
    let pirate = sc.card(A, Graveyard, "Test Wharf Raider");
    sc.card(A, Hand, "Test Bail");
    let mut s = Script::new(sc.build());
    s.cast("Test Bail");
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(pirate)
        }]
    );
    s.target_object(pirate).pass_all();
    assert!(s.find(A, Hand, "Test Wharf Raider").is_some());
}
#[test]
fn unsupported_or_conflicting_filters_stay_blocked() {
    assert!(forge_test_blockers(AIM).is_empty());
    for prop in [
        "!Outlaws",
        "Outlaw+!Outlaw",
        "Outlaw+ChosenType",
        "Outlaw+Outlaw",
        "Outlaw+hasABasicLandType",
    ] {
        assert!(
            !forge_test_blockers(&AIM.replace("!Outlaw", prop)).is_empty(),
            "{prop}"
        );
    }
}
