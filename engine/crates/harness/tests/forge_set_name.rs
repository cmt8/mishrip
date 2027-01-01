//! D-399. See docs/rules-notes/d399-set-name.md.
use card_model::{CardType, Color, CounterKind, Keyword, Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    view::player_view, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Court Mask";
const OWL: &str = "Test Copper Owl";
const MASK: &str = "Name:Test Court Mask\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | SetPower$ 2 | SetToughness$ 3 | AddType$ Creature & Fox | RemoveCreatureTypes$ True | RemoveCardTypes$ True | SetColor$ Green & White | RemoveAllAbilities$ True | SetName$ Test Pale Fox | Description$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Pale Fox\nManaCost:0\nTypes:Legendary Creature Fox\nPT:1/1\nOracle:";
const BIRD: &str = "Name:Test Copper Owl\nManaCost:U\nTypes:Legendary Artifact Creature Bird\nPT:4/5\nK:Flying\nOracle:Flying";
const DROP: &str = "Name:Test Peel\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Print\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let second = MASK
        .replace("Test Court Mask", "Test Garden Mask")
        .replace("Test Pale Fox", "Test Quiet Fox");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MASK, &second, BIRD, FOX, DROP, COPY], &[]),
        399,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[NAME, "Test Garden Mask", "Test Peel", "Test Print"],
    );
    sc
}
#[test]
fn cr_612_8_name_and_other_layers_end_when_the_aura_leaves() {
    let mut sc = scene();
    let bird = sc.card(B, Battlefield, OWL);
    sc.counters(bird, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(bird).pay().pass_all();
    let mask = s.find(A, Battlefield, NAME).unwrap();
    let desc = rules_text(s.st.card_def(mask)).join(" ");
    assert!(desc.contains("named Test Pale Fox"), "{desc}");
    let c = chars(&s.st, bird);
    assert_eq!(c.name, "Test Pale Fox");
    assert_eq!(c.card_types, [CardType::Creature]);
    assert!(c.supertypes.contains(&Supertype::Legendary));
    assert_eq!(c.subtypes, ["Fox"]);
    assert_eq!(c.colors.len(), 2);
    assert!(c.colors.contains(&Color::Green) && c.colors.contains(&Color::White));
    assert!(!c.has(Keyword::Flying));
    assert_eq!((c.power, c.toughness), (Some(3), Some(4)));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        for p in [A, B] {
            let view = player_view(&game.st, p);
            assert_eq!(
                view.battlefield.iter().find(|o| o.id == bird).unwrap().name,
                "Test Pale Fox"
            );
        }
        game.cast("Test Peel").target_object(mask).pay().pass_all();
        let c = chars(&game.st, bird);
        assert_eq!(c.name, OWL);
        assert!(c.has(Keyword::Flying));
        assert_eq!(c.colors, [Color::Blue]);
        assert_eq!((c.power, c.toughness), (Some(5), Some(6)));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_613_7_latest_name_wins_until_its_source_leaves() {
    let mut sc = scene();
    let bird = sc.card(B, Battlefield, OWL);
    let mut s = Script::new(sc.build());
    for spell in [NAME, "Test Garden Mask"] {
        s.cast(spell).target_object(bird).pay().pass_all();
    }
    assert_eq!(chars(&s.st, bird).name, "Test Quiet Fox");
    let mask = s.find(A, Battlefield, "Test Garden Mask").unwrap();
    s.cast("Test Peel").target_object(mask).pay().pass_all();
    assert_eq!(chars(&s.st, bird).name, "Test Pale Fox");
}
#[test]
fn cr_704_5j_legend_rule_uses_the_current_name() {
    let mut sc = scene();
    let bird = sc.card(B, Battlefield, OWL);
    sc.card(B, Battlefield, "Test Pale Fox");
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(bird).pay().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::LegendRule, B));
    s.pick("keep the renamed one", |_, o| {
        *o == OptionDesc::Card { card: bird }
    });
    assert!(s.find(B, Graveyard, "Test Pale Fox").is_some());
}
#[test]
fn cr_707_2_layer_three_is_not_copied() {
    let mut sc = scene();
    let bird = sc.card(B, Battlefield, OWL);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(bird).pay().pass_all();
    s.cast("Test Print").target_object(bird).pay().pass_all();
    let copy =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .map(|id| chars(&s.st, id))
            .find(|c| c.controller == A && c.name == OWL)
            .unwrap();
    assert!(copy.has(Keyword::Flying));
    assert_eq!(chars(&s.st, bird).name, "Test Pale Fox");
}
#[test]
fn no_chosen_or_additional_names_or_arbitrary_targets() {
    for bad in [
        MASK.replace("Test Pale Fox", "ChosenName"),
        MASK.replace("SetName$", "AddNames$"),
        MASK.replace("AffectedDefined$ Enchanted | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
