//! D-1216. See docs/rules-notes/d1216-reviewed-bottom.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Test Ember Cartographer";
const CHART: &str = "Name:Test Ember Cartographer\nManaCost:0\nTypes:Legendary Planeswalker Jace\nLoyalty:2\n\
 A:AB$ Dig | Planeswalker$ True | Cost$ AddCounter<1/LOYALTY> | ChangeValid$ Creature,Land | DigNum$ 4 | RestRandomOrder$ True | Optional$ True | ChangeNum$ 1 | SpellDescription$ Text.\n\
 Oracle:[+1]: Look at the top four cards of your library. You may reveal a land or creature card there and put it into your hand. Put the rest on the bottom in a random order.";
const CAT: &str = "Name:Test Ember Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";
const GEM: &str = "Name:Test Ember Gem\nManaCost:1\nTypes:Artifact\nOracle:";

#[test]
fn cr_401_4_randomize_the_remainder_and_leave_the_next_card_untouched() {
    let mut seen = std::collections::BTreeSet::new();
    for take in [false, true] {
        for seed in 0..4 {
            let mut sc = Scenario::new(
                GameConfig::constructed_1v1(),
                forge_test_catalog(&[CHART, CAT, GEM], &[]),
                seed,
            );
            sc.turn(A, Step::PrecombatMain);
            sc.library(B, "Forest", 8);
            sc.card(A, Hand, HOST);
            let next = sc.card(A, Library, "Plains");
            let look = sc.cards(
                A,
                Library,
                &["Test Ember Cat", "Test Ember Gem", "Swamp", "Island"],
            );
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(s.find(A, Hand, HOST).unwrap())).join(" ");
            assert!(text.contains("random order"), "{text}");
            s.cast(HOST).pass_all().activate(HOST).pay().pass_all();
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            assert_eq!(s.options().len(), 3);
            assert!(!s.options().contains(&OptionDesc::Card { card: look[1] }));
            assert_eq!(player_view(&s.st, A).revealed.len(), 4);
            assert!(player_view(&s.st, B).revealed.is_empty());
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            for game in [&mut s, &mut replay] {
                if take {
                    game.pick("cat", |_, o| *o == OptionDesc::Card { card: look[0] });
                } else {
                    game.respond(Response::Pick(vec![]));
                }
                assert_eq!(game.kind(), ChoiceKind::Priority);
                assert_eq!(game.count(|e| matches!(e, Event::Shuffled { .. })), 0);
                assert_eq!(
                    game.count(|e| matches!(e,Event::Revealed{cards,..} if *cards==[look[0]])),
                    usize::from(take)
                );
                assert_eq!(game.find(A, Hand, "Test Ember Cat").is_some(), take);
                assert_eq!(game.st.zones.libraries[A.index()].last(), Some(&next));
                assert_eq!(
                    game.st.zones.libraries[A.index()].len(),
                    5 - usize::from(take)
                );
            }
            assert_eq!(s.st.state_hash(), replay.st.state_hash());
            if take {
                seen.insert(s.st.zones.libraries[A.index()].clone());
            }
        }
    }
    assert!(seen.len() > 1);
}

#[test]
fn a_similar_unreviewed_omission_remains_blocked() {
    let stale = CHART.replace(" | RestRandomOrder$ True", "");
    assert!(
        forge_test_blockers(&stale)
            .iter()
            .any(|e| e.contains("order of the rest differs"))
    );
    let opposite = CHART.replace("a random order", "any order");
    assert!(
        forge_test_blockers(&opposite)
            .iter()
            .any(|e| e.contains("order of the rest differs"))
    );
}
