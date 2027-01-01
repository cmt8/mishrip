//! D-2029. See docs/rules-notes/d2029-waterbend-tap.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, player_view,
    testing::Scenario,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAGE: &str = "Name:Test Cove Sage\nManaCost:2\nTypes:Creature Wizard\nPT:2/2\n\
 A:AB$ Play | Cost$ Waterbend<2> T | Valid$ Card | ValidZone$ Hand | ValidSA$ Spell.nonCreature+YouOwn | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True | SpellDescription$ Text.\nOracle:Text.";
const PET: &str = "Name:Test Cove Pet\nManaCost:U\nTypes:Creature Cat\nPT:2/2\nOracle:Text.";
const GAIN: &str = "Name:Test Cove Pool\nManaCost:4 R R\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";

fn scene(mage: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[mage, PET, GAIN], &[]),
        2029,
    );
    for p in [A, B] {
        sc.library(p, "Island", 20);
    }
    let source = sc.card(A, Battlefield, "Test Cove Sage");
    sc.cards(A, Hand, &["Test Cove Pool", "Test Cove Pet", "Island"]);
    sc.card(B, Hand, "Test Cove Pool");
    (sc, source)
}

#[test]
fn cr701_67a_the_tap_symbol_reserves_this_creature() {
    for variant in 0..3 {
        let (mut sc, id) = scene(MAGE);
        sc.card(A, Battlefield, "Island");
        sc.card(B, Battlefield, "Test Cove Pet");
        if variant != 0 {
            sc.card(A, Battlefield, "Test Cove Pet");
        }
        match variant {
            1 => sc.sick(id),
            2 => sc.tapped(id),
            _ => {}
        }
        let s = Script::new(sc.build());
        assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)));
    }
}

#[test]
fn cr302_6_another_sick_creature_can_waterbend_and_the_source_pays_the_symbol() {
    for mage in [
        MAGE.to_string(),
        MAGE.replace("Waterbend<2> T", "T Waterbend<2>"),
    ] {
        let (mut sc, id) = scene(&mage);
        let pet = sc.card(A, Battlefield, "Test Cove Pet");
        sc.sick(pet);
        sc.card(A, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(text.contains("Waterbend {2}, {T}"), "{text}");
        s.activate("Test Cove Sage");
        s.tap("Island", engine_core::mana::ManaType::Blue);
        assert_eq!(
            s.options(),
            &[OptionDesc::TapToPay {
                source: pet,
                mana: None
            }]
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pay();
            assert!(g.st.object(id).tapped && g.st.object(pet).tapped);
            g.pass_all();
            assert!(player_view(&g.st, B).decision.is_none());
            assert_eq!(
                g.options()
                    .iter()
                    .filter(|o| matches!(o, OptionDesc::Card { .. }))
                    .count(),
                1
            );
            g.pick(
                "cast the sorcery",
                |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Cove Pool"),
            );
            g.pass_all();
            assert_eq!(g.st.player(A).life, 43);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn reject_other_cost_components_and_nonbattlefield_payments() {
    for price in [
        "Waterbend<0> T",
        "Waterbend<X> T",
        "Waterbend<2> 1 T",
        "Waterbend<2> T T",
        "Waterbend<2> T | ActivationZone$ Graveyard",
    ] {
        assert!(
            !forge_test_blockers(&MAGE.replace("Waterbend<2> T", price)).is_empty(),
            "{price}"
        );
    }
}
