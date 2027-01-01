//! D-2303. CR 106.6, 702.114a, 707.9d. See docs/rules-notes/d2303-devoid-mana.md.
use card_model::{Color, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, mana::ManaType::Blue, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ROCK: &str = "Name:Test Pale Stream\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T PayLife<1> | Produced$ Any | Amount$ 1 | RestrictValid$ Spell.withDevoid | SpellDescription$ Text.\nOracle:Text.";
const FISH: &str = "Name:Test Pale Fish\nManaCost:U\nTypes:Creature Fish\nPT:1/1\nK:Devoid\nA:AB$ GainLife | Cost$ U | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Devoid";
const GREY: &str = "Name:Test Pale Cog\nManaCost:1\nTypes:Artifact\nOracle:";
const BLUE: &str = "Name:Test Bright Fish\nManaCost:U\nTypes:Creature Fish\nPT:2/1\nOracle:";
const COPY: &str = "Name:Test Red Lens\nManaCost:2\nTypes:Artifact\nT:Mode$ Discarded | ValidCard$ Creature.YouOwn | TriggerZones$ Battlefield | Execute$ Clone | TriggerDescription$ Text.\nSVar:Clone:AB$ CopyPermanent | Cost$ U | Defined$ TriggeredCard | SetPower$ 3 | SetToughness$ 2 | SetColor$ Red | SetCreatureTypes$ Bird | TokenTapped$ True\nOracle:Text.";
const TOSS: &str = "Name:Test Empty Net\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Mode$ Random | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Target player discards a card at random.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[ROCK, FISH, GREY, BLUE, COPY, TOSS], &[]),
        2303,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc
}
#[test]
fn spending_checks_actual_keyword_in_preview_and_after_floating() {
    for floated in [false, true] {
        let mut sc = scene();
        let land = sc.card(A, Battlefield, "Test Pale Stream");
        let source = sc.card(A, Battlefield, "Test Pale Fish");
        sc.cards(
            A,
            Hand,
            &["Test Pale Fish", "Test Pale Cog", "Test Bright Fish"],
        );
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(land)).join(" ");
        assert!(text.contains("cast spells with devoid"), "{text}");
        let c = chars(&s.st, source);
        assert!(c.colors.is_empty() && c.has(Keyword::Devoid));
        if floated {
            s.tap("Test Pale Stream", Blue);
        }
        assert!(!s.can_cast("Test Pale Cog"));
        assert!(!s.can_cast("Test Bright Fish"));
        assert!(
            !s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source))
        );
        assert!(s.can_cast("Test Pale Fish"));
        s.cast("Test Pale Fish");
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pay().pass_all();
            assert_eq!(g.st.player(A).life, 19);
            assert!(g.st.object(land).tapped);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn fixed_color_copy_exception_replaces_the_definition() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Test Red Lens", "Island"]);
    sc.cards(A, Hand, &["Test Empty Net", "Test Pale Fish"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Empty Net")
        .target_player(A)
        .pass_all()
        .pass_all();
    s.pick("pay", |_, o| {
        matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
    })
    .pay();
    let token =
        s.st.zones
            .battlefield
            .iter()
            .find(|&&id| s.st.object(id).is_token)
            .unwrap();
    let c = chars(&s.st, *token);
    assert_eq!(c.colors, [Color::Red]);
    assert!(!c.has(Keyword::Devoid));
}
#[test]
fn unrelated_activation_and_color_filters_remain_blocked() {
    for bad in [
        "Activated.withDevoid",
        "Spell.withDevoid+Blue",
        "Spell.withVoid",
    ] {
        assert!(!forge_test_blockers(&ROCK.replace("Spell.withDevoid", bad)).is_empty());
    }
}
