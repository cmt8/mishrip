//! D-2177. See docs/rules-notes/d2177-shared-creature-life.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str = "Name:Test Garden Fox\nManaCost:no cost\nTypes:Creature Fox\nPT:1/1\nOracle:";
const CAT: &str = "Name:Test Garden Cat\nManaCost:1\nTypes:Creature Cat\nPT:2/1\nOracle:";
const SPELL: &str = "Name:Test Garden Blessing\nManaCost:0\nTypes:Instant\n\
A:SP$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | SubAbility$ Sprout | SpellDescription$ Text.\n\
SVar:Sprout:DB$ Token | TokenOwner$ .Chosen,You | TokenAmount$ 2 | TokenScript$ test_garden_fox | SubAbility$ Again\n\
SVar:Again:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | SubAbility$ Gain\n\
SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ Yours | SubAbility$ Opponent\n\
SVar:Opponent:DB$ GainLife | Defined$ ChosenPlayer | LifeAmount$ Theirs\n\
SVar:Yours:Count$Valid Creature.YouCtrl/Twice\n\
SVar:Theirs:Count$Valid Creature.ChosenCtrl/Twice\nOracle:Text.";
const DOUBLE: &str = "Name:Test Garden Echo\nManaCost:1\nTypes:Enchantment\n\
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Edit | Description$ Text.\n\
SVar:Edit:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const SMALL: &str = "Name:Test Garden Frost\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature | AddToughness$ -1 | Description$ Text.\nOracle:Text.";
fn choose(g: &mut Script, player: PlayerId) {
    assert_eq!((g.kind(), g.who()), (ChoiceKind::ChoosePlayer, A));
    g.pick("opponent", |_, o| *o == OptionDesc::Player { player });
}
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, CAT, DOUBLE, SMALL], &[("test_garden_fox", FOX)]),
        2177,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Test Garden Blessing");
    sc
}
#[test]
fn cr_608_2d_choose_the_same_or_a_different_opponent_after_creations() {
    for second in [B, C] {
        let mut sc = scene();
        sc.card(B, Battlefield, "Test Garden Echo");
        sc.card(C, Battlefield, "Test Garden Cat");
        let mut s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(A, Hand, "Test Garden Blessing").unwrap())).join(" ");
        assert!(text.contains("for each creature they control"), "{text}");
        s.cast("Test Garden Blessing").pass_all();
        choose(&mut s, B);
        assert_eq!(s.st.zones.battlefield.len(), 8);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            choose(g, second);
            assert_eq!(g.st.player(A).life, 44);
            assert_eq!(g.st.player(B).life, if second == B { 48 } else { 40 });
            assert_eq!(g.st.player(C).life, if second == C { 42 } else { 40 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_704_4_zero_toughness_creatures_still_count_during_resolution() {
    let mut sc = scene();
    sc.card(C, Battlefield, "Test Garden Frost");
    let mut s = Script::new(sc.build());
    s.cast("Test Garden Blessing").pass_all();
    choose(&mut s, B);
    assert_eq!(s.st.zones.battlefield.len(), 5);
    choose(&mut s, B);
    assert_eq!(s.st.zones.battlefield.len(), 1);
    assert_eq!(s.st.player(A).life, 44);
    assert_eq!(s.st.player(B).life, 44);
}
#[test]
fn mismatched_amounts_recipients_or_extra_effects_remain_blocked() {
    for bad in [
        SPELL.replace("ChosenCtrl", "OppCtrl"),
        SPELL.replace("ChosenCtrl/Twice", "ChosenCtrl"),
        SPELL.replace("ChosenPlayer", "Opponent"),
        SPELL.replace(
            "LifeAmount$ Theirs",
            "LifeAmount$ Theirs | SubAbility$ Other",
        ),
    ] {
        let lib = card_db::forge::Library::build(
            &[("test".into(), bad)],
            &[("test_garden_fox".into(), FOX.into())],
            None,
        );
        assert!(!lib.blocked.is_empty());
    }
}
