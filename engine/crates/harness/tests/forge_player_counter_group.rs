//! D-488. The whole counter group follows the targeted player's current control.
use card_model::CounterKind::{MinusOne, PlusOne};
use engine_core::{
    GameConfig, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Barracks Call";
const GROUP: &str = "Name:Test Barracks Call\nManaCost:0\nTypes:Instant\n\
 A:SP$ PutCounterAll | ValidTgts$ Player | ValidCards$ Creature | CounterType$ P1P1 | SpellDescription$ Text.\nOracle:Text.";
const PET: &str = "Name:Test Soft Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/2\nOracle:Text.";
const BIRD: &str =
    "Name:Test Quiet Jay\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nK:Shroud\nOracle:Shroud";
const CHARM: &str = "Name:Test New Friend\nManaCost:0\nTypes:Instant\n\
 A:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup(spec: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[spec, PET, BIRD, CHARM], &[]),
        488,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn cr_115_1_only_the_player_is_targeted() {
    for kind in [PlusOne, MinusOne] {
        let mut sc = setup(&GROUP.replace("P1P1", if kind == PlusOne { "P1P1" } else { "M1M1" }));
        let own = sc.card(A, Battlefield, "Test Soft Cat");
        let cat = sc.card(B, Battlefield, "Test Soft Cat");
        let bird = sc.card(B, Battlefield, "Test Quiet Jay");
        let land = sc.card(B, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        let id = s.find(A, Hand, NAME).unwrap();
        let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("on each creature target player controls"),
            "{text}"
        );
        s.cast(NAME).target_player(B);
        assert_eq!(s.st.stack[0].targets[0].len(), 1);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            for (id, n) in [(own, 0), (cat, 1), (bird, 1), (land, 0)] {
                assert_eq!(g.st.object(id).counters_of(kind), n);
            }
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn cr_608_2h_use_current_control_even_if_the_original_group_was_empty() {
    for target in [A, B] {
        let mut sc = setup(GROUP);
        let cat = sc.card(B, Battlefield, "Test Soft Cat");
        sc.card(A, Hand, "Test New Friend");
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .target_player(target)
            .cast("Test New Friend")
            .target_object(cat)
            .pass_all()
            .pass_all();
        assert_eq!(
            s.st.object(cat).counters_of(PlusOne),
            u32::from(target == A)
        );
    }
}
#[test]
fn cr_700_2c_a_group_in_a_priced_mode_uses_that_modes_player() {
    let spec=GROUP.replace("A:SP$ PutCounterAll","K:Spree\nA:SP$ Charm | Choices$ Life,Power | CharmNum$ 2 | MinCharmNum$ 1\n\
    SVar:Life:DB$ GainLife | ModeCost$ 1 | ValidTgts$ Player | LifeAmount$ 3 | SpellDescription$ Text.\n\
    SVar:Power:DB$ PutCounterAll | ModeCost$ 1");
    let mut sc = setup(&spec);
    sc.cards(A, Battlefield, &["Forest"; 2]);
    let own = sc.card(A, Battlefield, "Test Soft Cat");
    let bird = sc.card(B, Battlefield, "Test Quiet Jay");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pick(
        "both",
        |_, o| matches!(o,OptionDesc::Spree{modes,..} if modes==&[0,1]),
    );
    s.target_player(A).target_player(B).pay().pass_all();
    assert_eq!(s.st.player(A).life, 23);
    assert_eq!(s.st.object(own).counters_of(PlusOne), 0);
    assert_eq!(s.st.object(bird).counters_of(PlusOne), 1);
}
#[test]
fn do_not_drop_placer_filters_or_multiple_players() {
    for bad in [
        GROUP.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        GROUP.replace("ValidTgts$ Player", "ValidTgts$ Player | TargetMax$ 2"),
        GROUP.replace(
            "ValidTgts$ Player",
            "ValidTgts$ Player | Placer$ TargetedPlayer",
        ),
        GROUP.replace("ValidCards$ Creature", "ValidCards$ Creature.YouCtrl"),
        GROUP.replace(
            "ValidTgts$ Player",
            "ValidTgts$ Player | TargetUnique$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
