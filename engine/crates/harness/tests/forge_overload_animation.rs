//! D-2446. CR 205.1a, 608.2b, 611.2c, 613.1d–f, 613.4b–c, 702.96.
use card_model::{CardType, Color, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Reef Change";
const CHANGE: &str = "Name:Trial Reef Change\nManaCost:U\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature.YouCtrl | RemoveCreatureTypes$ True | Types$ Crab | Power$ 3 | Toughness$ 6 | Colors$ Blue | OverwriteColors$ True | SpellDescription$ Text.\nK:Overload:2 U\nOracle:Target creature you control becomes a blue Crab with base power and toughness 3/6 until end of turn.";
const BIRD: &str = "Name:Trial Iron Bird\nManaCost:R\nTypes:Artifact Creature Bird\nPT:2/1\nK:Vigilance\nOracle:Text.";
const SHADE: &str =
    "Name:Trial Veiled Shade\nManaCost:B\nTypes:Creature Shade\nPT:2/2\nK:Shroud\nOracle:Text.";
const VISITOR: &str =
    "Name:Trial Swift\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Flash\nOracle:Text.";
const TAKE: &str = "Name:Trial Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(change: &str, mana: usize) -> Scenario {
    assert_eq!(forge_test_blockers(change), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[change, BIRD, SHADE, VISITOR, TAKE], &[]),
        2446,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &vec!["Island"; mana]);
    sc.card(A, Hand, NAME);
    sc
}

fn transformed(s: &Script, id: ObjectId) {
    let c = chars(&s.st, id);
    assert!(c.is(CardType::Artifact) && c.is(CardType::Creature));
    assert!(c.has_subtype("Crab") && !c.has_subtype("Bird"));
    assert_eq!(c.colors, [Color::Blue]);
    assert!(c.has(Keyword::Vigilance));
    assert_eq!((c.power, c.toughness), (Some(4), Some(7)));
}

#[test]
fn ordinary_cast_checks_control_again_and_only_changes_its_target() {
    for steal in [true, false] {
        let mut sc = scene(CHANGE, 1);
        sc.card(A, Battlefield, "Trial Veiled Shade");
        let bird = sc.card(A, Battlefield, "Trial Iron Bird");
        sc.counters(bird, CounterKind::PlusOne, 1);
        let other = sc.card(B, Battlefield, "Trial Iron Bird");
        sc.card(B, Hand, "Trial Borrow");
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast_with(NAME));
        s.cast(NAME);
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(bird)
            }]
        );
        s.target_object(bird).pay();
        if steal {
            s.pass().cast("Trial Borrow").target_object(bird).pass_all();
        }
        s.pass_all();
        if steal {
            assert!(chars(&s.st, bird).has_subtype("Bird"));
        } else {
            transformed(&s, bird);
        }
        assert!(chars(&s.st, other).has_subtype("Bird"));
    }
}

#[test]
fn overload_reaches_shroud_and_response_creatures_but_stops_at_resolution() {
    let mut sc = scene(CHANGE, 3);
    let shade = sc.card(A, Battlefield, "Trial Veiled Shade");
    let bird = sc.card(A, Battlefield, "Trial Iron Bird");
    sc.counters(bird, CounterKind::PlusOne, 1);
    let other = sc.card(B, Battlefield, "Trial Iron Bird");
    sc.cards(A, Hand, &["Trial Swift"; 2]);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        words.contains("target creature you control") && words.contains("overload"),
        "{words}"
    );
    s.cast_with(NAME);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.pay().cast("Trial Swift").pass_all();
    let early = s.find(A, Battlefield, "Trial Swift").unwrap();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        transformed(g, bird);
        assert!(chars(&g.st, shade).has(Keyword::Shroud));
        assert!(chars(&g.st, shade).has_subtype("Crab"));
        assert!(chars(&g.st, early).has_subtype("Crab"));
        assert!(chars(&g.st, other).has_subtype("Bird"));
        g.cast("Trial Swift").pass_all();
        let late =
            g.st.zones
                .battlefield
                .iter()
                .copied()
                .find(|&id| id != early && g.name(id) == "Trial Swift")
                .unwrap();
        assert!(chars(&g.st, late).has_subtype("Bird"));
        for _ in 0..20 {
            if g.st.turn.active == B {
                break;
            }
            g.pass();
        }
        assert_eq!(g.st.turn.active, B);
        let c = chars(&g.st, bird);
        assert!(c.has_subtype("Bird") && !c.has_subtype("Crab"));
        assert_eq!((c.power, c.toughness), (Some(3), Some(2)));
        assert_eq!(c.colors, [Color::Red]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn ability_loss_happens_before_keyword_gain_and_a_target_is_unnecessary() {
    let spell = CHANGE.replace(
        "Colors$ Blue",
        "Colors$ Blue,Green | RemoveAllAbilities$ True | Keywords$ Flying",
    );
    let mut sc = scene(&spell, 3);
    let shade = sc.card(A, Battlefield, "Trial Veiled Shade");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast(NAME));
    s.cast_with(NAME).pay().pass_all();
    let c = chars(&s.st, shade);
    assert_eq!(c.colors.len(), 2);
    assert!(c.colors.contains(&Color::Blue) && c.colors.contains(&Color::Green));
    assert!(!c.has(Keyword::Shroud) && c.has(Keyword::Flying));
}

#[test]
fn reject_other_target_counts_extra_instructions_and_invalid_colors() {
    for bad in [
        CHANGE.replace("Creature.YouCtrl", "Player"),
        CHANGE.replace("Creature.YouCtrl", "Creature.YouCtrl | TargetMax$ 2"),
        CHANGE.replace("Power$ 3", "Power$ 3 | SubAbility$ More"),
        CHANGE.replace("Blue", "Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
