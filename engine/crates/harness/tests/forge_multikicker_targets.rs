//! D-735. Distinct targets, one extra per multikicker payment.
use card_model::OptionalCostKind::Multikicker;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Primitive, Response, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Gust of Embers";
const SPELL: &str = "Name:Test Gust of Embers\nManaCost:X R\nTypes:Instant\nK:Multikicker:1\n\
A:SP$ DealDamage | NumDmg$ X | ValidTgts$ Any | TargetMin$ N | TargetMax$ N | SpellDescription$ Text.\n\
SVar:N:Count$TimesKicked/Plus.1\nSVar:X:Count$xPaid\nOracle:Text.";
const FOX: &str = "Name:Test Thorny Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/4\n\
S:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Player.Opponent | Type$ Spell | Cost$ PayLife<3> | Description$ Text.\nOracle:Text.";
const SAVE: &str = "Name:Test Ember Rescue\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(spell: &str, lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[spell, FOX, SAVE], &[]),
        735,
    );
    sc.turn(A, Step::PrecombatMain);
    for _ in 0..lands {
        sc.card(A, Battlefield, "Mountain");
    }
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc.cards(A, Hand, &[NAME, "Test Ember Rescue"]);
    sc
}

#[test]
fn the_target_count_depends_on_kicks_and_damage_on_x() {
    for kicks in 0..=2 {
        let mut s = Script::new(scene(SPELL, 7).build());
        s.cast(NAME);
        assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Multikicker(0)));
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
        s.respond(Response::Number(kicks));
        assert_eq!(
            s.decision().prim,
            Primitive::PickNumber {
                min: 0,
                max: 6 - kicks
            }
        );
        s.x(4);
        let n = 1 + kicks as usize;
        assert_eq!(s.decision().prim, Primitive::PickN { min: n, max: n });
        assert!(
            s.decision()
                .validate(&Response::Pick(vec![0; n + 1]))
                .is_err()
        );
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.respond(Response::Pick((0..n).collect())).pay();
            let v = player_view(&game.st, B);
            assert_eq!(
                v.stack[0].optional,
                (kicks > 0).then_some(Multikicker(kicks))
            );
            assert_eq!(v.stack[0].targets.len(), n);
            game.pass_all();
            for (i, p) in [A, B, C].into_iter().enumerate() {
                assert_eq!(game.st.player(p).life, if i < n { 36 } else { 40 });
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn zero_damage_still_requires_every_announced_target() {
    let mut s = Script::new(scene(SPELL, 2).build());
    s.cast(NAME);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
    s.respond(Response::Number(1));
    if s.decision().prim == (Primitive::PickNumber { min: 0, max: 0 }) {
        s.x(0);
    }
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    s.respond(Response::Pick(vec![0, 1])).pay().pass_all();
    for p in [A, B, C] {
        assert_eq!(s.st.player(p).life, 40);
    }
}
#[test]
fn the_maximum_accounts_for_life_paid_on_distinct_targets() {
    let mut sc = scene(&SPELL.replace("ValidTgts$ Any", "ValidTgts$ Creature"), 7);
    sc.life(A, 5);
    sc.card(A, Battlefield, "Test Thorny Fox");
    let fox = sc.card(B, Battlefield, "Test Thorny Fox");
    sc.card(C, Battlefield, "Test Thorny Fox");
    sc.card(B, Hand, "Test Ember Rescue");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
    s.respond(Response::Number(1)).x(2).target_object(fox);
    assert_eq!(s.options().len(), 1);
    s.respond(Response::Pick(vec![0])).pay();
    assert_eq!(s.st.player(A).life, 2);
    s.pass()
        .cast("Test Ember Rescue")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert!(s.find(B, Hand, "Test Thorny Fox").is_some());
    let mine = s.find(A, Battlefield, "Test Thorny Fox").unwrap();
    assert_eq!(s.st.object(mine).damage_marked, 2);
}
#[test]
fn mismatched_target_limits_or_missing_keyword_stay_blocked() {
    for bad in [
        SPELL.replace("K:Multikicker:1\n", ""),
        SPELL.replace("Plus.1", "Plus.2"),
        SPELL.replace("TargetMin$ N", "TargetMin$ 0"),
        SPELL.replace("TargetMax$ N", "TargetMax$ X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
