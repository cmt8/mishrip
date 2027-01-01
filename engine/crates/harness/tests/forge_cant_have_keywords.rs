//! D-352. CR 113.11 and 613.1f. See docs/rules-notes/d352-cant-have-keywords.md.
use card_model::{
    CounterKind,
    Keyword::{Flying, Hexproof, Shroud, Vigilance},
};
use engine_core::{
    GameConfig, PlayerId, layers::chars, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BIRD: &str =
    "Name:Test Still Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/3\nK:Flying\nOracle:Text.";
const CRAB: &str = "Name:Test Still Crab\nManaCost:0\nTypes:Creature Crab\nPT:1/3\nOracle:Text.";
const MOTH: &str = "Name:Test Pale Moth\nManaCost:0\nTypes:Creature Insect\nPT:1/3\nK:Flash\nK:Hexproof:Blue\nK:Shroud\nOracle:Text.";
const NEST: &str = "Name:Test Glass Nest\nManaCost:0\nTypes:Artifact\n\
    S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Flying | Description$ Text.\n\
    S:Mode$ Continuous | Affected$ Creature.OppCtrl | RemoveKeyword$ Flying | CantHaveKeyword$ Flying | Description$ Text.\nOracle:Text.";
const WIND: &str = "Name:Test Wing Dust\nManaCost:0\nTypes:Instant\n\
    A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ Flying | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const END: &str = "Name:Test Clear Sky\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const FOG: &str = "Name:Test Bright Fog\nManaCost:0\nTypes:Instant\n\
    A:SP$ AnimateAll | ValidCards$ Creature.OppCtrl | RemoveKeywords$ Hexproof & Shroud | CantHaveKeyword$ Hexproof & Shroud | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Lilac Shield\nManaCost:0\nTypes:Artifact\nK:Flash\n\
    S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Hexproof:Red & Shroud & Vigilance | Description$ Text.\nOracle:Text.";

fn scene(fog: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BIRD, CRAB, MOTH, NEST, WIND, END, fog, SHIELD], &[]),
        352,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}

#[test]
fn cr_113_11_opposing_prohibitions_stop_earlier_and_later_grants() {
    let mut sc = scene(FOG);
    let mine = sc.card(A, Battlefield, "Test Still Bird");
    let theirs = sc.card(B, Battlefield, "Test Still Crab");
    let nest = sc.card(A, Battlefield, "Test Glass Nest");
    sc.card(B, Battlefield, "Test Glass Nest");
    sc.card(A, Hand, "Test Clear Sky");
    let mut s = Script::new(sc.build());
    for id in [mine, theirs] {
        assert!(!chars(&s.st, id).has(Flying));
    }
    s.cast("Test Clear Sky")
        .target_object(nest)
        .pay()
        .pass_all();
    assert!(!chars(&s.st, mine).has(Flying));
    assert!(chars(&s.st, theirs).has(Flying));
}

#[test]
fn cr_122_1b_a_later_flying_counter_remains_and_works_when_the_rule_ends() {
    let mut sc = scene(FOG);
    let nest = sc.card(A, Battlefield, "Test Glass Nest");
    let crab = sc.card(B, Battlefield, "Test Still Crab");
    sc.cards(A, Hand, &["Test Wing Dust", "Test Clear Sky"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Wing Dust")
        .target_object(crab)
        .pay()
        .pass_all();
    for p in [A, B] {
        let view = player_view(&s.st, p);
        let o = view.battlefield.iter().find(|o| o.id == crab).unwrap();
        assert_eq!(o.counters, [(CounterKind::of_keyword(Flying).unwrap(), 1)]);
        assert!(!o.keywords.contains(&Flying));
    }
    s.cast("Test Clear Sky")
        .target_object(nest)
        .pay()
        .pass_all();
    assert!(chars(&s.st, crab).has(Flying));
}

#[test]
fn cr_611_2c_fixed_recipients_and_later_hexproof_variants_after_reload() {
    let mut sc = scene(FOG);
    let mine = sc.card(A, Battlefield, "Test Pale Moth");
    let old = sc.card(B, Battlefield, "Test Pale Moth");
    sc.card(A, Hand, "Test Bright Fog");
    sc.cards(B, Hand, &["Test Lilac Shield", "Test Pale Moth"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Bright Fog").pay().pass_all();
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.pass().cast("Test Lilac Shield").pay().pass_all();
        assert!(chars(&game.st, old).has(Vigilance));
        game.pass().cast("Test Pale Moth").pay().pass_all();
        let later = game
            .st
            .zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| id != old && id != mine && game.name(id) == "Test Pale Moth")
            .unwrap();
        for k in [Hexproof, Shroud] {
            assert!(chars(&game.st, mine).has(k));
            assert!(!chars(&game.st, old).has(k));
            assert!(chars(&game.st, later).has(k));
        }
        for _ in 0..60 {
            if game.st.turn.active == B {
                break;
            }
            game.pass();
        }
        assert_eq!(game.st.turn.active, B);
        assert!(chars(&game.st, old).has(Hexproof));
        assert!(chars(&game.st, old).has(Shroud));
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn cr_113_10c_ordinary_loss_still_allows_later_grants() {
    let mut sc = scene(&FOG.replace(" | CantHaveKeyword$ Hexproof & Shroud", ""));
    let id = sc.card(B, Battlefield, "Test Pale Moth");
    sc.card(A, Hand, "Test Bright Fog");
    sc.card(B, Hand, "Test Lilac Shield");
    let mut s = Script::new(sc.build());
    s.cast("Test Bright Fog").pay().pass_all();
    assert!(!chars(&s.st, id).has(Hexproof));
    s.pass().cast("Test Lilac Shield").pay().pass_all();
    for k in [Hexproof, Shroud, Vigilance] {
        assert!(chars(&s.st, id).has(k));
    }
}

#[test]
fn unpaired_and_qualified_prohibitions_remain_blocked() {
    for bad in [
        FOG.replace("RemoveKeywords$ Hexproof & Shroud | ", ""),
        FOG.replace(
            "CantHaveKeyword$ Hexproof & Shroud",
            "CantHaveKeyword$ Shroud",
        ),
        NEST.replace("CantHaveKeyword$ Flying", "CantHaveKeyword$ Unknown"),
        NEST.replace("Flying", "Hexproof:Blue"),
        NEST.replace(
            "CantHaveKeyword$ Flying",
            "CantHaveKeyword$ Flying | AddKeyword$ Flying",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
