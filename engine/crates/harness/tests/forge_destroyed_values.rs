//! D-544. See docs/rules-notes/d544-destroyed-values.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Test Divide";
const BEAST: &str = "Test Rook";
const LIFE: &str = "Test Vulture";
const SPLIT:&str="Name:Test Divide
ManaCost:0
Types:Instant
A:SP$ Destroy | ValidTgts$ Creature | SubAbility$ Split | RememberLKI$ True | SpellDescription$ Text.
SVar:Split:DB$ CopyPermanent | Defined$ RememberedLKI | NumCopies$ 2 | Controller$ TargetedController | SetPower$ Power | SetToughness$ Tough | ConditionCheckSVar$ Moved | SubAbility$ Clear
SVar:Power:RememberedLKI$CardPower/HalfUp
SVar:Tough:RememberedLKI$CardToughness/HalfUp
SVar:Moved:Remembered$Amount
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Destroy target creature. If it dies this way, its controller creates two copies of it.";
const VULTURE:&str="Name:Test Vulture
ManaCost:0
Types:Creature Bird
PT:2/3
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Strike | OptionalDecider$ You | TriggerDescription$ When CARDNAME enters, you may destroy another target creature. If it is destroyed this way, you gain life equal to its toughness.
SVar:Strike:DB$ Destroy | ValidTgts$ Creature.Other | RememberLKI$ True | SubAbility$ Life
SVar:Life:DB$ GainLife | LifeAmount$ X | SubAbility$ Clear
SVar:X:RememberedLKI$CardToughness
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:When this creature enters, you may destroy another target creature. If destroyed this way, you gain life equal to its toughness.";
const ROOK: &str =
    "Name:Test Rook\nManaCost:1\nTypes:Creature Bird\nPT:3/4\nK:Flying\nOracle:Flying";
const IRON: &str = "Name:Test Iron Rook\nManaCost:1\nTypes:Creature Bird\nPT:2/3\nK:Indestructible\nOracle:Indestructible";
const GATE:&str="Name:Test Empty Gate
ManaCost:1
Types:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Exile | Description$ Text.
SVar:Exile:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
Oracle:Text.";
const BOOST: &str = "Name:Test Growing\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +3 | NumDef$ +2 | KW$ Trample | SpellDescription$ Text.\nOracle:Text.";
const SMALL: &str = "Name:Test Shrinking\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -6 | SpellDescription$ Text.\nOracle:Text.";
const REGEN: &str = "Name:Test Protect\nManaCost:0\nTypes:Instant\nA:SP$ Regenerate | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Red Fox\nManaCost:no cost\nTypes:Creature Fox\nPT:1/1\nOracle:";
const SUMMON: &str = "Name:Test Fox\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_fox | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                SPLIT, VULTURE, ROOK, IRON, GATE, BOOST, SMALL, REGEN, SUMMON,
            ],
            &[("test_fox", FOX)],
        ),
        544,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            SPELL,
            LIFE,
            "Test Growing",
            "Test Shrinking",
            "Test Protect",
            "Test Fox",
        ],
    );
    sc
}
fn copies(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.st.object(id).is_token)
        .count()
}
fn consume(s: &mut Script, name: &str) {
    s.cast(LIFE).pay().pass_all().target(name).pass_all();
    s.pick("destroy", |_, o| *o == OptionDesc::Accept);
}
#[test]
fn cr_707_9_prior_stats_include_pumps_and_counters_but_the_modifiers_are_not_copied() {
    let mut sc = setup();
    let old = sc.card(B, Battlefield, BEAST);
    sc.counters(old, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, LIFE).unwrap())).join(" ");
    assert!(
        text.contains("destroyed this way, you gain life equal to its toughness"),
        "{text}"
    );
    let text = rules_text(s.st.card_def(s.find(A, Hand, SPELL).unwrap())).join(" ");
    assert!(
        text.contains("dies this way") && text.contains("rounded up"),
        "{text}"
    );
    s.cast(SPELL).target_object(old).pay();
    s.cast("Test Growing").target_object(old).pay().pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pass_all();
        assert!(g.find(B, Graveyard, BEAST).is_some());
        assert_eq!(copies(g), 2);
        for &id in &g.st.zones.battlefield {
            let c = chars(&g.st, id);
            assert_eq!(c.controller, B);
            assert_eq!((c.power, c.toughness), (Some(4), Some(4)));
            assert!(c.keywords.contains(&Keyword::Flying));
            assert!(!c.keywords.contains(&Keyword::Trample));
            assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 0);
        }
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_107_1b_negative_power_rounds_toward_positive_infinity() {
    let mut sc = setup();
    sc.card(B, Battlefield, BEAST);
    let mut s = Script::new(sc.build());
    s.cast("Test Shrinking").target(BEAST).pay().pass_all();
    s.cast(SPELL).target(BEAST).pay().pass_all();
    assert_eq!(copies(&s), 2);
    for &id in &s.st.zones.battlefield {
        assert_eq!(chars(&s.st, id).power, Some(-1));
    }
}
#[test]
fn cr_700_4_replacement_with_exile_is_destruction_without_death() {
    for exile in [false, true] {
        let mut sc = setup();
        let id = sc.card(B, Battlefield, BEAST);
        sc.counters(id, CounterKind::PlusOne, 2);
        sc.card(B, Battlefield, BEAST);
        if exile {
            sc.card(A, Battlefield, "Test Empty Gate");
        }
        let mut s = Script::new(sc.build());
        let before = s.st.player(A).life;
        s.cast(LIFE).pay().pass_all().target_object(id).pass_all();
        s.pick("destroy", |_, o| *o == OptionDesc::Accept);
        assert_eq!(s.st.player(A).life, before + 6);
        assert!(
            s.find(B, if exile { Exile } else { Graveyard }, BEAST)
                .is_some()
        );
        s.cast(SPELL).target(BEAST).pay().pass_all();
        assert_eq!(copies(&s), if exile { 0 } else { 2 });
    }
}
#[test]
fn cr_701_8_an_indestructible_or_regenerated_target_was_not_destroyed() {
    for name in [BEAST, "Test Iron Rook"] {
        for life in [false, true] {
            let mut sc = setup();
            let id = sc.card(B, Battlefield, name);
            let mut s = Script::new(sc.build());
            if name == BEAST {
                s.cast("Test Protect").target(name).pay().pass_all();
            }
            let before = s.st.player(A).life;
            if life {
                consume(&mut s, name);
            } else {
                s.cast(SPELL).target(name).pay().pass_all();
            }
            assert_eq!(s.find(B, Battlefield, name), Some(id));
            assert_eq!(s.st.player(A).life, before);
            assert_eq!(copies(&s), 0);
        }
    }
}
#[test]
fn cr_111_7_a_dying_token_provides_its_values() {
    let mut s = Script::new(setup().build());
    s.cast("Test Fox").pay().pass_all();
    s.cast(SPELL).target("Test Red Fox").pay().pass_all();
    assert_eq!(copies(&s), 2);
}
#[test]
fn reject_missing_conditions_unimplemented_copy_exceptions_and_ambiguous_targets() {
    for bad in [
        SPLIT.replace(" | ConditionCheckSVar$ Moved", ""),
        SPLIT.replace("Controller$ TargetedController", "Controller$ You"),
        SPLIT.replace("CardPower/HalfUp", "CardPower/HalfDown"),
        SPLIT.replace("ValidTgts$ Creature", "ValidTgts$ Artifact"),
        SPLIT.replace("ValidTgts$ Creature", "ValidTgts$ Creature | TargetMax$ 2"),
        SPLIT.replace("NumCopies$ 2", "NumCopies$ 2 | TokenTapped$ True"),
        SPLIT.replace(" | RememberLKI$ True", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
