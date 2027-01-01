//! D-1796. Turn-based reductions on a single activated ability.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Brass Bell";
const BELL: &str = "Name:Test Brass Bell\nManaCost:2\nTypes:Artifact\n\
A:AB$ Tap | Cost$ 1 T | ValidTgts$ Creature | ReduceCost$ Cut | SpellDescription$ Text.\n\
SVar:Cut:PlayerCountPropertyYou$HasPropertyActive\n\
A:AB$ Draw | Cost$ 2 Sac<1/CARDNAME> | Defined$ You | NumCards$ N | SpellDescription$ Text.\n\
SVar:N:Count$Valid Creature.tapped+OppCtrl\nOracle:Text.";
const BIRD: &str = "Name:Test Brass Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
fn scene(bell: &str, active: PlayerId, lands: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[bell, BIRD], &[]),
        1796,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
        sc.card(p, Battlefield, "Test Brass Bird");
    }
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, lands);
    sc.turn(active, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    if active == B {
        s.pass();
    }
    assert_eq!(s.who(), A);
    s
}
fn can_activate(s: &Script) -> bool {
    s.has(|s, o| matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)==NAME))
}
#[test]
fn cr_602_2b_active_player_pays_only_the_tap_cost_even_with_an_available_land() {
    for active in [A, B] {
        for count in 0..=1 {
            let mut s = scene(BELL, active, &["Forest"][..count]);
            let bell = s.find(A, Battlefield, NAME).unwrap();
            let bird = s.find(B, Battlefield, "Test Brass Bird").unwrap();
            assert!(
                rules_text(s.st.card_def(bell))
                    .join(" ")
                    .contains("during your turn")
            );
            assert_eq!(can_activate(&s), active == A || count > 0);
            if !can_activate(&s) {
                continue;
            }
            s.activate(NAME);
            let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut restored] {
                g.target_object(bird).pay().pass_all();
                assert!(g.st.object(bird).tapped);
                assert!(g.st.object(bell).tapped);
                if let Some(land) = g.find(A, Battlefield, "Forest") {
                    assert_eq!(g.st.object(land).tapped, active == B);
                }
                assert!(!can_activate(g));
            }
            assert_eq!(s.st.state_hash(), restored.st.state_hash());
        }
    }
}
#[test]
fn cr_601_2f_colored_symbols_and_the_other_ability_do_not_receive_the_reduction() {
    let priced = BELL.replace("1 T", "1 G T");
    assert!(!can_activate(&scene(&priced, A, &["Island"])));
    assert!(can_activate(&scene(&priced, A, &["Forest"])));
    assert!(!can_activate(&scene(&priced, B, &["Forest"])));
    let mut s = scene(BELL, A, &["Forest", "Forest"]);
    let bird = s.find(B, Battlefield, "Test Brass Bird").unwrap();
    s.activate(NAME)
        .target_object(bird)
        .pass_all()
        .activate(NAME)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(engine_core::player_view(&s.st, A).hand.len(), 1);
}
#[test]
fn unsupported_turn_expressions_and_colored_reductions_stay_blocked() {
    for bad in [
        BELL.replace("HasPropertyActive", "HasPropertyInactive"),
        BELL.replace("PropertyYou", "PropertyTargeted"),
        BELL.replace("ReduceCost$ Cut", "ReduceCost$ Cut | ReduceAmount$ U"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
