//! D-1690. See docs/rules-notes/d1690-targeted-strongest.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Amber Bargain";
const SPELL: &str = "Name:Test Amber Bargain\nManaCost:0\nTypes:Instant\nK:Gift\n\
SVar:GiftAbility:DB$ Draw | Defined$ Promised | GiftDescription$ a card\n\
A:SP$ Sacrifice | ValidTgts$ Opponent | SacValid$ Creature.greatestPowerControlledByTargeted | SacMessage$ Choose one | SubAbility$ Recover | SpellDescription$ Text.\n\
SVar:Recover:DB$ ChangeZone | Origin$ Graveyard | Destination$ Hand | TgtPrompt$ Recover one | TargetMin$ Count | TargetMax$ Count | ValidTgts$ Creature.YouOwn\n\
SVar:Count:Count$PromisedGift.1.0\nOracle:Text.";
const BIG: &str =
    "Name:Test Amber Giant\nManaCost:0\nTypes:Creature Giant\nPT:4/4\nK:Shroud\nOracle:Shroud";
const SMALL: &str = "Name:Test Amber Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nOracle:";
const GROW: &str = "Name:Test Amber Muscles\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +3 | NumDef$ +0 | SpellDescription$ Text.\nOracle:Text.";
const MOVE: &str = "Name:Test Amber Dust\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Amber Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[SPELL, BIG, SMALL, GROW, MOVE, SHIELD], &[]),
        1690,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Swamp", 6);
    }
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn gift_precedes_a_nontargeting_choice_and_the_return_follows_it() {
    let mut sc = setup();
    let fallen = sc.card(A, Graveyard, "Test Amber Cat");
    let small = sc.card(B, Battlefield, "Test Amber Cat");
    let big = sc.cards(B, Battlefield, &["Test Amber Giant", "Test Amber Giant"]);
    let safe = sc.card(C, Battlefield, "Test Amber Giant");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("target opponent sacrifices")
            && text.contains("greatest power")
            && text.contains("your graveyard")
            && !text.contains("any number"),
        "{text}"
    );
    s.cast(NAME)
        .pick("promise", |_, o| *o == OptionDesc::Player { player: C })
        .target_player(B)
        .target_object(fallen)
        .pay();
    assert!(s.st.zones.hands[C.index()].is_empty());
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Sacrifice, B));
    assert_eq!(
        s.options(),
        big.iter()
            .map(|&card| OptionDesc::Card { card })
            .collect::<Vec<_>>()
    );
    assert_eq!(s.st.zones.hands[C.index()].len(), 1);
    assert_eq!(s.find(A, Graveyard, "Test Amber Cat"), Some(fallen));
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pick("second", |_, o| *o == OptionDesc::Card { card: big[1] });
        assert!(!g.st.still_there(big[1]));
        for id in [big[0], small, safe] {
            assert!(g.st.still_there(id));
        }
        assert!(g.find(A, Hand, "Test Amber Cat").is_some());
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn recheck_targets_independently_and_give_nothing_when_both_illegal() {
    for (veil, exile) in [(true, false), (false, true), (true, true)] {
        let mut sc = setup();
        let fallen = sc.card(A, Graveyard, "Test Amber Cat");
        let creature = sc.card(B, Battlefield, "Test Amber Giant");
        if veil {
            sc.card(B, Hand, "Test Amber Veil");
        }
        if exile {
            sc.card(B, Hand, "Test Amber Dust");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .pick("promise", |_, o| *o == OptionDesc::Player { player: C })
            .target_player(B)
            .target_object(fallen)
            .pay();
        if veil {
            s.pass().cast("Test Amber Veil").pay().pass_all();
        }
        if exile {
            s.pass()
                .cast("Test Amber Dust")
                .target_object(fallen)
                .pay()
                .pass_all();
        }
        s.pass_all();
        if !veil {
            assert_eq!(s.options(), [OptionDesc::Card { card: creature }]);
            s.pick("sacrifice", |_, o| {
                *o == OptionDesc::Card { card: creature }
            });
        }
        assert_eq!(s.st.still_there(creature), veil);
        assert_eq!(s.find(A, Hand, "Test Amber Cat").is_some(), !exile);
        assert_eq!(
            s.st.zones.hands[C.index()].len(),
            usize::from(!veil || !exile)
        );
    }
}

#[test]
fn without_a_graveyard_target_the_ordinary_spell_uses_power_on_resolution() {
    let mut sc = setup();
    let small = sc.card(B, Battlefield, "Test Amber Cat");
    let big = sc.card(B, Battlefield, "Test Amber Giant");
    sc.card(B, Hand, "Test Amber Muscles");
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_player(B).pay();
    s.pass()
        .cast("Test Amber Muscles")
        .target_object(small)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: small }]);
    s.pick("strongest", |_, o| *o == OptionDesc::Card { card: small });
    assert!(s.st.still_there(big));
    assert!(s.st.zones.hands[C.index()].is_empty());
}

#[test]
fn decline_even_when_a_return_was_possible() {
    let mut sc = setup();
    let fallen = sc.card(A, Graveyard, "Test Amber Cat");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pick("ordinary", |_, o| *o == OptionDesc::Decline)
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!(s.find(A, Graveyard, "Test Amber Cat"), Some(fallen));
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.st.zones.hands[C.index()].is_empty());
}

#[test]
fn unsupported_targets_amounts_and_filters_stay_blocked() {
    assert!(forge_test_blockers(SPELL).is_empty());
    for bad in [
        SPELL.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        SPELL.replace("SacMessage$", "Optional$ True | SacMessage$"),
        SPELL.replace("SacMessage$", "Amount$ 2 | SacMessage$"),
        SPELL.replace("SacMessage$", "Defined$ You | SacMessage$"),
        SPELL.replace("SacMessage$", "TargetMax$ 2 | SacMessage$"),
        SPELL.replace(
            "greatestPowerControlledByTargeted",
            "greatestPowerControlledByRemembered",
        ),
        SPELL.replace(
            "greatestPowerControlledByTargeted",
            "greatestPowerControlledByTargeted+nonToken",
        ),
        SPELL.replace("Count$PromisedGift.1.0", "Count$PromisedGift.0.0"),
        SPELL.replace("Creature.YouOwn", "Creature.YouOwn | Something$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
