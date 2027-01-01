//! D-730. See docs/rules-notes/d730-artifact-types.md.
use card_model::{CardType, Color, CounterKind, Keyword, Supertype, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, mana::ManaType, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Copper Fox";
const FOX: &str = "Name:Test Copper Fox\nManaCost:1 R\nTypes:Legendary Artifact Creature Food Fox\nPT:2/2\nK:Flying\nA:AB$ GainLife | Cost$ 0 | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Flying\\n{0}: You gain 1 life.";
const GEM: &str = "Name:Test Copper Gem\nManaCost:1\nTypes:Artifact Treasure\nOracle:";
const SAGE: &str = "Name:Test Copper Sage\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:2\n\
A:AB$ Animate | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | ValidTgts$ Creature | RemoveAllAbilities$ True | Types$ Artifact,Treasure | Abilities$ Trade | RemoveCardTypes$ True | Duration$ Permanent | SpellDescription$ Text.\n\
SVar:Trade:AB$ Mana | Cost$ T Sac<1/CARDNAME/this artifact> | Produced$ Any | SpellDescription$ Add one mana of any color.\nOracle:[-2]: Target creature becomes a Treasure artifact with \"{T}, Sacrifice this artifact: Add one mana of any color\" and loses all other card types and abilities.";
const AURA: &str = "Name:Test Copper Seal\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Permanent.nonLand:nonland permanent\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Permanent | AddType$ Artifact & Treasure | RemoveCardTypes$ True | RemoveArtifactTypes$ True | AddAbility$ Trade | RemoveAllAbilities$ True | Description$ Text.\n\
SVar:Trade:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ Any | SpellDescription$ Add one mana of any color.\nOracle:Enchant nonland permanent\\nEnchanted permanent is a Treasure artifact with \"{T}, Sacrifice this artifact: Add one mana of any color\" and it loses all other abilities.";
const BREAK: &str = "Name:Test Copper Knife\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Destroy target enchantment.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SAGE, FOX, GEM, AURA, BREAK], &[]),
        730,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc
}
fn only_treasure(s: &Script, id: ObjectId) {
    let c = chars(&s.st, id);
    assert_eq!(c.card_types, [CardType::Artifact]);
    assert_eq!(c.subtypes, ["Treasure"]);
    assert_eq!(c.supertypes, [Supertype::Legendary]);
    assert_eq!(c.mana_value(), 2);
    assert_eq!(c.colors, [Color::Red]);
    assert!(!c.has(Keyword::Flying));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)));
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id))
            .count(),
        5
    );
}
#[test]
fn after_the_source_leaves_a_permanent_change_still_grants_the_mana_ability() {
    let mut sc = scene();
    let pw = sc.card(A, Battlefield, "Test Copper Sage");
    sc.counters(pw, CounterKind::LOYALTY, 2);
    let fox = sc.card(A, Battlefield, NAME);
    sc.counters(fox, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(pw)).join(" ");
    assert!(
        words.contains("Treasure artifact") && words.contains("mana of any color"),
        "{words}"
    );
    s.activate("Test Copper Sage").target_object(fox);
    assert!(!s.st.objects.contains_key(&pw));
    s.pass_all();
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut g, &mut s] {
        only_treasure(game, fox);
        assert_eq!(game.st.object(fox).counters_of(CounterKind::PlusOne), 1);
        game.tap(NAME, ManaType::Blue);
        assert_eq!(game.st.player(A).mana_pool.total(), 1);
        assert!(game.find(A, Graveyard, NAME).is_some());
    }
    assert_eq!(s.st.state_hash(), g.st.state_hash());
}
#[test]
fn aura_treasure_restores_its_old_types_and_abilities_when_released() {
    let mut sc = scene();
    let fox = sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Copper Seal", "Test Copper Knife"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Copper Seal").target_object(fox).pass_all();
    only_treasure(&s, fox);
    s.cast("Test Copper Knife")
        .target("Test Copper Seal")
        .pass_all();
    let c = chars(&s.st, fox);
    assert!(c.is(CardType::Creature) && c.has_subtype("Food") && c.has_subtype("Fox"));
    assert!(c.has(Keyword::Flying));
    assert!(!c.has_subtype("Treasure"));
    s.activate(NAME).pass_all();
    assert_eq!(s.st.player(A).life, 41);
}
#[test]
fn unsupported_subtypes_and_incompatible_removals_stay_blocked() {
    for bad in [
        SAGE.replace("Artifact,Treasure", "Artifact,Fox"),
        SAGE.replace("Artifact,Treasure", "Creature,Treasure"),
        AURA.replace("RemoveArtifactTypes$ True", "RemoveArtifactTypes$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
