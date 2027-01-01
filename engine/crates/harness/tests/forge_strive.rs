//! D-736. One full extra cost for each target after the first.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Rolling Frost";
const SPELL: &str = "Name:Test Rolling Frost\nManaCost:U\nTypes:Instant\nK:Strive:1 U\n\
A:SP$ Tap | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ N | SpellDescription$ Text.\n\
SVar:N:Count$Valid Creature\nOracle:Text.";
const FOX: &str = "Name:Test Ice Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const TAX: &str = "Name:Test Thorny Lynx\nManaCost:1\nTypes:Creature Cat\nPT:1/4\n\
S:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Player.Opponent | Type$ Spell | Cost$ PayLife<3> | Description$ Text.\nOracle:Text.";
const LESS: &str = "Name:Test Bright Ring\nManaCost:1\nTypes:Artifact\n\
S:Mode$ ReduceCost | Type$ Spell | ValidCard$ Instant | Activator$ You | Amount$ 1\nOracle:Text.";
fn setup(spell: &str, lands: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, FOX, TAX, LESS], &[]),
        736,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, lands);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc
}
#[test]
fn first_target_is_included_and_each_extra_price_is_colored() {
    for n in 0..=3 {
        let mut sc = setup(SPELL, &["Island"; 7]);
        sc.card(A, Hand, NAME);
        let ids: Vec<_> = (0..4)
            .map(|_| sc.card(B, Battlefield, "Test Ice Fox"))
            .collect();
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("Strive")
                && text.contains("{1}{U}")
                && text.contains("each target beyond the first"),
            "{text}"
        );
        s.cast(NAME);
        for &id in ids.iter().take(n) {
            s.target_object(id);
        }
        s.respond(Response::Pick(vec![])).pay();
        let spent = player_view(&s.st, B).stack[0].spent_to_cast.total();
        assert_eq!(spent, 1 + 2 * n.saturating_sub(1) as u32);
        s.pass_all();
        for (i, &id) in ids.iter().enumerate() {
            assert_eq!(s.st.object(id).tapped, i < n);
        }
    }
    let mut sc = setup(SPELL, &["Island", "Forest", "Forest", "Forest"]);
    sc.card(A, Hand, NAME);
    sc.cards(B, Battlefield, &["Test Ice Fox", "Test Ice Fox"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target("Test Ice Fox");
    assert_eq!(s.kind(), ChoiceKind::PayMana);
}
#[test]
fn price_combines_with_target_life_and_a_single_reduction() {
    let mut sc = setup(SPELL, &["Island"; 3]);
    sc.life(A, 5);
    sc.card(A, Battlefield, "Test Bright Ring");
    sc.card(A, Hand, NAME);
    sc.cards(
        B,
        Battlefield,
        &[
            "Test Thorny Lynx",
            "Test Thorny Lynx",
            "Test Ice Fox",
            "Test Ice Fox",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast(NAME).target("Test Thorny Lynx");
    assert_eq!(s.options().len(), 2);
    assert!(s.has(|_, o| matches!(o, OptionDesc::Target { .. })));
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.target("Test Ice Fox");
        assert_eq!(game.kind(), ChoiceKind::PayMana);
        game.pay();
        assert_eq!(game.st.player(A).life, 2);
        assert_eq!(player_view(&game.st, B).stack[0].spent_to_cast.total(), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn flashback_still_pays_each_increase() {
    let mut sc = setup(
        &SPELL.replace("K:Strive", "K:Flashback:1\nK:Strive"),
        &["Island"; 3],
    );
    sc.card(A, Graveyard, NAME);
    sc.cards(B, Battlefield, &["Test Ice Fox", "Test Ice Fox"]);
    let mut s = Script::new(sc.build());
    s.cast_with(NAME)
        .target("Test Ice Fox")
        .target("Test Ice Fox")
        .pay();
    assert_eq!(player_view(&s.st, B).stack[0].spent_to_cast.total(), 3);
}
#[test]
fn require_fixed_positive_mana_and_one_group() {
    for invalid in [
        SPELL.replace("1 U", "0"),
        SPELL.replace("1 U", "X"),
        SPELL.replace("1 U", "UP"),
        SPELL.replace("1 U", "U Sac<1/Creature>"),
        SPELL.replace("TargetMax$ N", "TargetMax$ 2"),
        SPELL.replace("K:Strive", "K:Strive:R\nK:Strive"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
