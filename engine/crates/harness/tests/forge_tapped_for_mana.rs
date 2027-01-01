//! D-580. See docs/rules-notes/d580-tapped-for-mana.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId,
    layers::controller_of,
    mana::ManaType::Red,
    player_view,
    testing::Scenario,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LAND: &str = "Name:Test Rowan Mead\nManaCost:no cost\nTypes:Land\n\
 A:AB$ Mana | Cost$ T | Produced$ Any | SpellDescription$ Add one mana of any color.\n\
 T:Mode$ TapsForMana | ValidCard$ Card.Self | Activator$ You | Execute$ Summon | TriggerDescription$ Text.\n\
 SVar:Summon:DB$ Token | ValidTgts$ Opponent | TokenScript$ g_2_2_rowan | TokenOwner$ Targeted\n\
 Oracle:{T}: Add one mana of any color.\\nWhenever you tap this land for mana, target opponent creates a 2/2 green Fox creature token.";
const SUMMON: (&str, &str) = (
    "g_2_2_rowan",
    "Name:Test Rowan Fox\nManaCost:no cost\nColors:green\nTypes:Creature Fox\nPT:2/2\nOracle:",
);
const BELL: &str = "Name:Test Rowan Bell\nManaCost:1\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ T | Produced$ R | Amount$ 2 | SpellDescription$ Add {R}{R}.\n\
 T:Mode$ TapsForMana | ValidCard$ Card.Self | Activator$ You | TriggerZones$ Battlefield | Execute$ Ring | TriggerDescription$ Text.\n\
 SVar:Ring:DB$ DealDamage | NumDmg$ 1 | Defined$ Player.Opponent\n\
 Oracle:{T}: Add {R}{R}.\\nWhenever you tap this artifact for mana, it deals 1 damage to each opponent.";
const TWICE: &str = "Name:Test Rowan Tower\nManaCost:2\nTypes:Artifact\n\
 R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Permanent | ReplaceWith$ Repeat | Description$ Text.\n\
 SVar:Repeat:DB$ ReplaceMana | ReplaceAmount$ 2\nOracle:Text.";
const CAST: &str = "Name:Test Rowan Glint\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const TAP: &str = "Name:Test Rowan Mist\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LAND, BELL, TWICE, CAST, TAP], &[SUMMON]),
        580,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &["Test Rowan Mist", "Test Rowan Glint"]);
    sc
}

#[test]
fn a_trigger_with_a_target_waits_for_casting_to_finish() {
    let mut sc = scene();
    let land = sc.card(A, Battlefield, "Test Rowan Mead");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(land)).join(" ");
    assert!(text.contains("for mana, target opponent creates"), "{text}");
    s.cast("Test Rowan Glint").tap("Test Rowan Mead", Red).pay();
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 2);
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 0);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_player(C);
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all();
        let token = g.find(C, Battlefield, "Test Rowan Fox").unwrap();
        assert_eq!(controller_of(&g.st, token), C);
        assert_eq!(g.st.player(A).life, 40);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 43);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn no_target_does_not_make_a_damage_trigger_a_mana_ability() {
    for doubled in [false, true] {
        let mut sc = scene();
        let bell = sc.card(A, Battlefield, "Test Rowan Bell");
        if doubled {
            sc.card(A, Battlefield, "Test Rowan Tower");
        }
        let mut s = Script::new(sc.build());
        s.tap("Test Rowan Bell", Red);
        assert_eq!(
            s.st.player(A).mana_pool.amounts[Red.index()],
            if doubled { 4 } else { 2 }
        );
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..} if *source==bell)),
            1
        );
        assert_eq!(s.st.player(B).life, 40);
        s.pass_all();
        assert_eq!((s.st.player(B).life, s.st.player(C).life), (39, 39));
    }
}

#[test]
fn tapping_a_different_permanent_or_without_making_mana_does_not_trigger() {
    let mut sc = scene();
    let land = sc.card(A, Battlefield, "Test Rowan Mead");
    sc.card(A, Battlefield, "Mountain");
    let mut s = Script::new(sc.build());
    s.tap("Mountain", Red);
    s.cast("Test Rowan Mist")
        .target_object(land)
        .pay()
        .pass_all();
    assert!(s.st.object(land).tapped);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 0);
}

#[test]
fn do_not_reclassify_other_mana_conditions_or_abilities() {
    for bad in [
        LAND.replace("Activator$ You", "Activator$ Opponent"),
        LAND.replace("Activator$ You", "Activator$ You | Produced$ R"),
        LAND.replace("Activator$ You", "Activator$ You | Static$ True"),
        LAND.replace("Card.Self", "Card.EnchantedBy"),
        BELL.replace(
            "DB$ DealDamage | NumDmg$ 1 | Defined$ Player.Opponent",
            "DB$ Mana | Produced$ R",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
