//! D-419. See docs/rules-notes/d419-spectacle.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Stunt";
const STUNT: &str = "Name:Test Stunt\nManaCost:2 R\nTypes:Sorcery\nK:Spectacle:R\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DRAIN: &str = "Name:Test Gloom\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SOURCE: &str = "Name:Test Drawbridge\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ PayLife<2> | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BAN: &str = "Name:Test Shield\nManaCost:2\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const FLASH: &str = "Name:Test Sparks\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[STUNT, DRAIN, SOURCE, BAN, FLASH], &[]),
        419,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 14);
    }
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, "Mountain");
    sc
}
#[test]
fn cr_702_137a_opponent_pays_life_and_gains_it_back() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Drawbridge");
    sc.cards(A, Battlefield, &["Island", "Island"]);
    let mut s = Script::new(sc.build());
    let card = s.find(A, Hand, NAME).unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(card)).join(" ");
    assert!(text.contains("Spectacle {R}"), "{text}");
    assert!(s.can_cast(NAME) && !s.can_cast_with(NAME));
    let before = s.st.player(B).life;
    s.pass().activate("Test Drawbridge").pass_all();
    assert_eq!(s.st.player(B).life, before);
    assert!(s.can_cast(NAME) && s.can_cast_with(NAME));
    s.cast_with(NAME);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert!(player_view(&s.st, B).decision.is_none());
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pay().pass_all();
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::ManaPaid {
                    player: A,
                    amount: 1,
                    ..
                }
            )),
            1
        );
        assert!(g.find(A, Graveyard, NAME).is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&copy.st));
}
#[test]
fn cr_119_8_neither_own_loss_nor_damage_without_loss_counts() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Gloom", "Test Sparks"]);
    sc.card(B, Battlefield, "Test Shield");
    let mut s = Script::new(sc.build());
    s.cast("Test Gloom").target_player(A).pass_all();
    assert!(!s.can_cast_with(NAME));
    s.cast("Test Sparks").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life_lost_this_turn, 0);
    assert!(!s.can_cast_with(NAME));
}
#[test]
fn cr_702_137a_eliminated_opponent_still_counts_until_the_turn_changes() {
    let mut sc = scene();
    sc.life(B, 2);
    sc.card(A, Hand, "Test Gloom");
    sc.card(A, Graveyard, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Gloom").target_player(B).pass_all();
    assert!(!s.st.in_game(B));
    assert!(s.can_cast_with(NAME));
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::CastWith { .. }))
            .count(),
        1
    );
    let turn = s.st.turn.turn_number;
    for _ in 0..500 {
        if s.st.turn.turn_number > turn
            && s.st.turn.active == A
            && s.st.turn.step == Step::PrecombatMain
        {
            break;
        }
        s.pass();
    }
    assert!(s.st.turn.turn_number > turn);
    assert_eq!(s.st.turn.active, A);
    assert!(!s.can_cast_with(NAME));
}
#[test]
fn reject_nonmana_and_extra_parameters() {
    for bad in [
        STUNT.replace("Spectacle:R", "Spectacle:R PayLife<2>"),
        STUNT.replace("Spectacle:R", "Spectacle:R:other"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
