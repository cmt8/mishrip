//! D-363. Invented scripts. See docs/rules-notes/d363-mana-combinations.md.
use engine_core::mana::ManaType::{self, Black, Blue, Green, Red, White};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view, step,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MIX: &str = "Name:Test Prism Mix\nManaCost:0\nTypes:Instant\n\
    A:SP$ Mana | Produced$ Combo Any | Amount$ 3 | SubAbility$ Later | SpellDescription$ Text.\n\
    SVar:Later:DB$ Draw | Defined$ You | NumCards$ 1\nOracle:Text.";
const SWEEP: &str = "Name:Test Prism Sweep\nManaCost:0\nTypes:Sorcery\n\
    A:SP$ DestroyAll | ValidCards$ Permanent.nonLand+cmcLE3 | RememberDestroyed$ True | SubAbility$ Reward | SpellDescription$ Text.\n\
    SVar:Reward:DB$ Mana | Produced$ Combo B G | Amount$ N | SubAbility$ End\n\
    SVar:N:Remembered$Amount\nSVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const PRICE: &str = "Name:Test Prism Bargain\nManaCost:0\nTypes:Instant\n\
    A:SP$ Mana | Cost$ 0 Sac<1/Creature> | Produced$ Combo W U | Amount$ X | SpellDescription$ Text.\n\
    SVar:X:Sacrificed$CardManaCost\nOracle:Text.";
const PAWN: &str = "Name:Test Prism Pawn\nManaCost:2 G\nTypes:Creature Human\nPT:1/2\nOracle:";
const TOWER: &str =
    "Name:Test Prism Tower\nManaCost:2\nTypes:Artifact\nK:Indestructible\nOracle:Indestructible";

fn game(spell: &str, name: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, PAWN, TOWER], &[]),
        363,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, name);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc
}

fn amount(s: &Script, t: ManaType) -> u32 {
    s.st.player(A).mana_pool.amounts[t.index()]
}

#[test]
fn cr_608_2d_one_allocation_before_draw_and_invalid_responses_preserve_the_save() {
    let mut s = Script::new(game(MIX, "Test Prism Mix").build());
    s.cast("Test Prism Mix");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ManaCombination);
    assert_eq!(
        s.options(),
        [White, Blue, Black, Red, Green].map(|mana| OptionDesc::Mana { mana })
    );
    assert_eq!(
        s.decision().prim,
        Primitive::Allocate {
            total: 3,
            per_min: vec![0; 5],
            per_max: vec![3; 5]
        }
    );
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(s.st.zones.hands[0].is_empty());
    let before = save_json(&s.st);
    for bad in [
        vec![0, 2, 0, 0, 0],
        vec![1, 3, 0, 0, 0],
        vec![3, 0],
        vec![0, 4, 0, 0, 0],
    ] {
        assert!(step(&mut s.st, Response::Allocate(bad)).is_err());
        assert_eq!(save_json(&s.st), before);
    }
    let mut again = Script::new(load_json(&before).unwrap());
    for g in [&mut s, &mut again] {
        g.respond(Response::Allocate(vec![0, 1, 0, 2, 0]));
        assert_eq!((amount(g, Blue), amount(g, Red)), (1, 2));
        assert_eq!(g.st.player(A).mana_pool.total(), 3);
        assert_eq!(g.st.zones.hands[0].len(), 1);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(save_json(&s.st), save_json(&again.st));
}

#[test]
fn cr_106_4_combination_can_be_one_color_but_any_one_color_cannot_be_split() {
    for (text, mix) in [
        (MIX.to_string(), true),
        (MIX.replace("Combo Any", "Any"), false),
    ] {
        let mut s = Script::new(game(&text, "Test Prism Mix").build());
        s.cast("Test Prism Mix").pass_all();
        if mix {
            s.respond(Response::Allocate(vec![0, 0, 0, 0, 3]));
        } else {
            assert_eq!(s.kind(), ChoiceKind::ChooseColor);
            s.respond(Response::Pick(vec![4]));
        }
        assert_eq!(amount(&s, Green), 3);
        s.pass_all();
        assert_eq!(amount(&s, Green), 0);
    }
}

#[test]
fn cr_608_2h_only_destroyed_permanents_pay_including_a_zero_result() {
    for n in 0..=2usize {
        let mut sc = game(SWEEP, "Test Prism Sweep");
        sc.card(B, Battlefield, "Test Prism Tower");
        sc.card(A, Battlefield, "Forest");
        for p in [A, B].into_iter().take(n) {
            sc.card(p, Battlefield, "Test Prism Pawn");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Prism Sweep").pass_all();
        assert!(s.find(B, Battlefield, "Test Prism Tower").is_some());
        if n > 0 {
            assert_eq!(
                s.options(),
                [Black, Green].map(|mana| OptionDesc::Mana { mana })
            );
            if n == 1 {
                s.respond(Response::Pick(vec![0]));
            } else {
                s.respond(Response::Allocate(vec![1, 1]));
            }
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).mana_pool.total(), n as u32);
        assert_eq!(amount(&s, Green), u32::from(n == 2));
    }
}

#[test]
fn cr_608_2h_mana_value_of_the_creature_sacrificed_as_a_cost() {
    let mut sc = game(PRICE, "Test Prism Bargain");
    sc.card(A, Battlefield, "Test Prism Pawn");
    let mut s = Script::new(sc.build());
    s.cast("Test Prism Bargain")
        .respond(Response::Pick(vec![0]))
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Prism Pawn").is_some());
    assert_eq!(s.kind(), ChoiceKind::ManaCombination);
    s.respond(Response::Allocate(vec![2, 1]));
    assert_eq!((amount(&s, White), amount(&s, Blue)), (2, 1));
}

#[test]
fn reject_distinct_only_and_unknown_or_duplicate_mana_types() {
    for bad in [
        "Combo AnyDifferent",
        "Combo",
        "Combo W W",
        "Combo W Nope",
        "Combo Any U",
    ] {
        assert!(!forge_test_blockers(&MIX.replace("Combo Any", bad)).is_empty());
    }
}
