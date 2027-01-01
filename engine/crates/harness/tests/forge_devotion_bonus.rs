//! D-2026. Invented games. See docs/rules-notes/d2026-devotion-bonus.md.
use card_model::{
    Amount, CardType,
    Color::{Blue, Green, Red},
};
use engine_core::{
    GameConfig, OptionDesc, PlayerId,
    layers::{chars, count_amount},
    mana::ManaType,
    testing::Scenario,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ICON: &str = "Name:Test Cedar Icon\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ Devotion | ValidPlayer$ You | Description$ Text.\n\
 A:AB$ Mana | Cost$ T | Produced$ Any | SubAbility$ Gift | SpellDescription$ Text.\n\
 SVar:Gift:DB$ GainLife | LifeAmount$ 2 | ConditionPresent$ Elf.YouCtrl,Wizard.YouCtrl,Enchantment.YouCtrl+Legendary\nOracle:Text.";
const VINE: &str = "Name:Test Cedar Vine\nManaCost:R RG\nTypes:Enchantment Creature Elf\nPT:3/3\n\
 S:Mode$ Continuous | AffectedDefined$ Self | RemoveType$ Creature | CheckSVar$ X | SVarCompare$ LT3 | Description$ Text.\n\
 SVar:X:Count$Devotion.Red\nOracle:Text.";
const MASK: &str = "Name:Test Brass Dusk\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Artifact | RemoveAllAbilities$ True | Description$ Text.\nOracle:Text.";
const DUO: &str =
    "Name:Test Cedar Keeper\nManaCost:1\nTypes:Creature Elf Wizard\nPT:1/1\nOracle:Text.";
const SONG: &str = "Name:Test Grey Song\nManaCost:1\nTypes:Legendary Enchantment\nOracle:Text.";
const FLASH: &str = "Name:Test Simple Flash\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";

fn scenario() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ICON, VINE, MASK, DUO, SONG, FLASH], &[]),
        2026,
    );
    for p in [A, B] {
        sc.library(p, "Island", 20);
    }
    sc
}

#[test]
fn cr700_5a_devotion_precedes_type_change_and_ability_loss() {
    for icons in 0..=2 {
        let mut sc = scenario();
        sc.card(B, Battlefield, "Test Cedar Icon");
        let vine = sc.card(A, Battlefield, "Test Cedar Vine");
        sc.card(A, Battlefield, "Test Brass Dusk");
        let ids: Vec<_> = (0..icons)
            .map(|_| sc.card(A, Battlefield, "Test Cedar Icon"))
            .collect();
        let s = Script::new(sc.build());
        let devotion = |colors| count_amount(&s.st, &Amount::Devotion(colors), vine, A);
        assert_eq!(devotion(vec![Red]), 2 + icons);
        assert_eq!(devotion(vec![Green]), 1 + icons);
        assert_eq!(devotion(vec![Red, Green]), 2 + icons);
        assert_eq!(devotion(vec![Blue]), icons);
        assert_eq!(chars(&s.st, vine).is(CardType::Creature), icons > 0);
        for id in ids {
            assert!(chars(&s.st, id).abilities.is_empty());
            assert!(
                !s.options()
                    .iter()
                    .any(|o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id))
            );
        }
    }
}

#[test]
fn cr605_3b_gain_once_for_any_matching_permanent_you_control() {
    for (cards, life) in [
        (&[][..], 40),
        (&["Test Cedar Keeper"][..], 42),
        (&["Test Grey Song"][..], 42),
        (&["Test Cedar Vine"][..], 42),
        (&["Test Grey Song", "Test Cedar Keeper"][..], 42),
    ] {
        let mut sc = scenario();
        sc.card(B, Battlefield, "Test Cedar Keeper");
        sc.card(A, Battlefield, "Test Cedar Icon");
        sc.cards(A, Battlefield, cards);
        let mut s = Script::new(sc.build());
        s.tap("Test Cedar Icon", ManaType::Green);
        assert_eq!(s.st.player(A).life, life);
        assert_eq!(s.st.player(A).mana_pool.total(), 1);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn cr601_2g_life_gain_precedes_the_spell_it_funds() {
    let mut sc = scenario();
    sc.cards(A, Battlefield, &["Test Cedar Icon", "Test Cedar Keeper"]);
    sc.card(A, Hand, "Test Simple Flash");
    let mut s = Script::new(sc.build());
    s.cast("Test Simple Flash").pay();
    assert_eq!(s.st.player(A).life, 42);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 46);
}

#[test]
fn reject_different_scopes_and_additional_constraints() {
    for script in [
        ICON.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        ICON.replace("Mode$ Devotion", "Mode$ Devotion | Amount$ 2"),
        ICON.replace("Mode$ Devotion", "Mode$ Devotion | Condition$ Metalcraft"),
        ICON.replace("LifeAmount$ 2", "LifeAmount$ 2 | ConditionCompare$ EQ2"),
        ICON.replace("Elf.YouCtrl", "Elf.OppCtrl"),
        ICON.replace("LifeAmount$ 2", "LifeAmount$ 2 | ValidTgts$ Player"),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
