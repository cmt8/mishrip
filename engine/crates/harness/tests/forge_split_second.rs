//! D-394. See docs/rules-notes/d394-split-second.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sudden Breeze";
const SPELL: &str = "Name:Test Sudden Breeze\nManaCost:0\nTypes:Instant\nK:Split second\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Split second\\nText.";
const RESPONSE: &str = "Name:Test Leaf Signal\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ROCK: &str = "Name:Test Wind Rock\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nA:AB$ Draw | Cost$ T | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str =
    "Name:Test Wind Bird\nManaCost:4\nTypes:Creature Bird\nPT:2/2\nK:Cycling:1\nOracle:Cycling {1}";
const WINTER: &str = "Name:Test Wind of Winter\nManaCost:4\nTypes:Instant\nK:Foretell:1 U\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.\\nForetell {1}{U}";
const COUNTER: &str = "Name:Test Quiet Charm\nManaCost:0\nTypes:Artifact\nT:Mode$ SpellCast | ValidCard$ Card | Execute$ Stop | TriggerZones$ Battlefield | TriggerDescription$ Text.\nSVar:Stop:DB$ Counter | Defined$ TriggeredSpellAbility\nOracle:Text.";

fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, RESPONSE, ROCK, BIRD, WINTER, COUNTER], &[]),
        394,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
        sc.cards(p, Battlefield, &["Forest", "Forest", "Test Wind Rock"]);
        sc.cards(p, Hand, &["Test Leaf Signal", "Test Wind Bird"]);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
fn options(s: &Script, other: bool) {
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(
        s.has(|_, o| matches!(o, OptionDesc::CastSpell { .. })),
        other
    );
    for name in ["Test Wind Rock", "Test Wind Bird"] {
        assert_eq!(
            s.has(
                |s, o| matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)==name)
            ),
            other,
            "{name}"
        );
    }
}
#[test]
fn cr_702_61a_both_players_keep_priority_and_mana_abilities() {
    let mut s = Script::new(scene(SPELL).build());
    options(&s, true);
    s.cast(NAME).pay();
    let spell = s.st.stack[0].id;
    assert!(
        rules_text(s.st.card_def(spell))
            .join(" ")
            .contains("Split second")
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        for p in [A, B] {
            assert_eq!(game.who(), p);
            options(game, false);
            game.pick("mana",|game,o|matches!(o,OptionDesc::TapForMana{source,..} if game.name(*source)=="Test Wind Rock"));
            assert_eq!(game.st.stack.len(), 1);
            options(game, false);
            game.pass();
        }
        // B's mana activation broke the sequence of passes.
        assert_eq!(game.who(), A);
        game.pass();
        assert_eq!(game.st.player(A).life, 42);
        assert!(game.has(|_, o| matches!(o, OptionDesc::CastSpell { .. })));
        game.pass();
        assert!(game.has(|_, o| matches!(o, OptionDesc::CastSpell { .. })));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_702_61b_a_trigger_can_counter_the_spell_and_does_not_hide_the_restriction() {
    let mut sc = scene(SPELL);
    sc.card(B, Battlefield, "Test Quiet Charm");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay();
    assert_eq!(s.st.stack.len(), 2);
    options(&s, false);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 40);
    options(&s, true);
}
#[test]
fn a_resolving_trigger_cannot_cast_its_free_spell() {
    let mut sc = scene(
        &SPELL
            .replace("ManaCost:0", "ManaCost:1")
            .replace("K:Split second", "K:Split second\nK:Cascade"),
    );
    sc.card(A, Library, "Test Leaf Signal");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.zones.exile.is_empty());
    assert!(s.find(A, Library, "Test Leaf Signal").is_some());
    options(&s, false);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn cr_707_10_copying_a_spell_does_not_cast_it() {
    let mut s =
        Script::new(scene(&SPELL.replace("K:Split second", "K:Split second\nK:Storm")).build());
    s.cast("Test Leaf Signal").pay().pass_all();
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.st.stack.len(), 2);
    for item in &s.st.stack {
        assert!(chars(&s.st, item.id).has(Keyword::SplitSecond));
    }
    assert_eq!(s.st.player(A).cast_this_turn.len(), 2);
    options(&s, false);
    s.pass_all();
    options(&s, false);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 45);
    assert!(s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
}
#[test]
fn cr_702_61b_foretell_is_still_available_as_a_special_action() {
    let mut sc = scene(SPELL);
    let card = sc.card(A, Hand, "Test Wind of Winter");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .pick("foretell", |_, o| *o == OptionDesc::Foretell { card })
        .pay();
    assert_eq!(s.st.zones.exile.len(), 1);
    options(&s, false);
}
#[test]
fn cr_702_61a_a_permanent_does_not_restrict_actions_after_resolution() {
    let creature = "Name:Test Sudden Breeze\nManaCost:0\nTypes:Creature Human\nPT:2/2\nK:Split second\nOracle:Split second";
    let mut s = Script::new(scene(creature).build());
    s.cast(NAME).pay();
    options(&s, false);
    s.pass_all();
    assert!(s.find(A, Battlefield, NAME).is_some());
    options(&s, true);
}
#[test]
fn extra_keyword_arguments_stay_blocked() {
    assert!(!forge_test_blockers(&SPELL.replace("K:Split second", "K:Split second:1")).is_empty());
}
const GRANT: &str = "Name:Test Quiet Garden\nManaCost:0\nTypes:Creature Human\nPT:1/1\nS:Mode$ Continuous | AddKeyword$ Split second | Affected$ Instant.YouCtrl,Sorcery.YouCtrl | AffectedZone$ Stack | Description$ Text.\nOracle:Text.";
#[test]
fn only_the_named_spells_of_the_static_controller_receive_the_keyword() {
    for caster in [A, B] {
        let mut sc = scene(&GRANT.replace("Test Quiet Garden", NAME));
        let id = sc.card(A, Battlefield, NAME);
        sc.card(caster, Hand, "Test Leaf Signal");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("spells you control have split second"),
            "{words}"
        );
        if caster == B {
            s.pass();
        }
        s.cast("Test Leaf Signal").pay();
        assert_eq!(
            chars(&s.st, s.st.stack[0].id).has(Keyword::SplitSecond),
            caster == A
        );
        options(&s, caster != A);
    }
    for bad in [
        GRANT.replace("Split second", "Flash"),
        GRANT.replace("Split second", "Split second & Haste"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
