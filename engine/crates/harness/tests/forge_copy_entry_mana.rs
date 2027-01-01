//! D-545. See docs/rules-notes/d545-copy-entry-mana.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Glass Bird";
const CLONE:&str="Name:Test Glass Bird
ManaCost:X G
Types:Creature Bird
PT:1/1
K:Flying
K:ETBReplacement:Copy:Borrow:Optional
SVar:Borrow:DB$ Clone | Choices$ Creature.Other+cmcLEY | AddTypes$ Bird | AddKeywords$ Flying | SpellDescription$ Text.
SVar:X:Count$xPaid
SVar:Y:Count$CastTotalManaSpent
Oracle:Flying\\nYou may have Test Glass Bird enter as a copy of a creature with mana value up to the amount of mana spent to cast it.";
const CHEAP: &str = "Name:Test Pale Dog\nManaCost:0\nTypes:Creature Dog\nPT:1/1\nOracle:";
const TWO: &str = "Name:Test Green Dog\nManaCost:2\nTypes:Creature Dog\nPT:2/2\nOracle:";
const THREE: &str =
    "Name:Test Blue Dog\nManaCost:3\nTypes:Creature Dog\nPT:3/3\nK:Shroud\nOracle:Shroud";
const FOUR: &str = "Name:Test Red Dog\nManaCost:4\nTypes:Creature Dog\nPT:4/4\nOracle:";
const REDUCE: &str = "Name:Test Cheap Hatch\nManaCost:2\nTypes:Enchantment\nS:Mode$ ReduceCost | Type$ Spell | ValidCard$ Creature | Activator$ You | Amount$ 2\nOracle:Text.";
const BRING: &str = "Name:Test Hatch\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CLONE, CHEAP, TWO, THREE, FOUR, REDUCE, BRING], &[]),
        545,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 3]);
    sc
}
#[test]
fn cr_601_2h_both_fixed_and_variable_mana_and_a_discounted_payment() {
    for (discount, x) in [(false, 2), (true, 4)] {
        let mut sc = setup();
        if discount {
            sc.card(A, Battlefield, "Test Cheap Hatch");
        }
        let two = sc.card(A, Battlefield, "Test Green Dog");
        let three = sc.card(B, Battlefield, "Test Blue Dog");
        sc.card(B, Battlefield, "Test Red Dog");
        let hand = sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(hand)).join(" ");
        assert!(text.contains("mana spent"), "{text}");
        s.cast(NAME).x(x).pay().pass_all();
        assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
        assert_eq!(
            s.options(),
            [
                OptionDesc::Card { card: two },
                OptionDesc::Card { card: three },
                OptionDesc::Decline
            ]
        );
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pick("copy", |_, o| *o == OptionDesc::Card { card: three });
            let id = g.find(A, Battlefield, NAME).unwrap();
            let c = chars(&g.st, id);
            assert_eq!(c.power, Some(3));
            assert!(c.has_subtype("Bird") && c.has_subtype("Dog"));
            assert!(c.keywords.contains(&Keyword::Flying) && c.keywords.contains(&Keyword::Shroud));
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn cr_400_7d_uncast_copy_has_zero_spent_but_may_still_decline() {
    let mut sc = setup();
    let dog = sc.card(B, Battlefield, "Test Pale Dog");
    sc.card(B, Battlefield, "Test Green Dog");
    sc.card(A, Graveyard, NAME);
    sc.card(A, Hand, "Test Hatch");
    let mut s = Script::new(sc.build());
    s.cast("Test Hatch").target(NAME).pay().pass_all();
    assert_eq!(
        s.options(),
        [OptionDesc::Card { card: dog }, OptionDesc::Decline]
    );
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(s.find(A, Battlefield, NAME).is_some());
}
#[test]
fn other_variables_and_comparisons_remain_unavailable() {
    for bad in [
        CLONE.replace("CastTotalManaSpent", "CardPower"),
        CLONE.replace("cmcLEY", "cmcEQY"),
        CLONE.replace("cmcLEY", "cmcGE1+cmcLEY"),
        CLONE.replace("cmcLEY", "cmcLEX"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
