//! D-2344. See docs/rules-notes/d2344-entry-direction.md.
use card_model::{ChoiceOf, Chosen, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Gate Wall";
const WALL: &str = "Name:Test Gate Wall\nManaCost:0\nTypes:Creature Wall\nPT:0/4\nK:Defender\n\
 K:ETBReplacement:Other:Side\nSVar:Side:DB$ ChooseDirection | SpellDescription$ Text.\n\
 S:Mode$ CantAttack | DefenderNotNearestToYouInChosenDirection$ True | Description$ Text.\nOracle:Text.";
const BAT: &str = "Name:Test Gate Bat\nManaCost:1\nTypes:Creature Bat\nPT:1/1\nOracle:";
const WALKER: &str =
    "Name:Test Gate Walker\nManaCost:2\nTypes:Planeswalker Teyo\nLoyalty:3\nOracle:";
const COPY: &str = "Name:Test Gate Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature\nOracle:Text.";
const SHIFTER: &str = "Name:Test Gate Mask\nManaCost:1\nTypes:Creature Shapeshifter\nPT:1/2\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature\nOracle:Text.";
const BREAK: &str = "Name:Test Gate Trap\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";

fn scene(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[WALL, BAT, WALKER, COPY, SHIFTER, BREAK], &[]),
        2344,
    );
    sc.turn(A, Step::PrecombatMain);
    for i in 0..n {
        let p = PlayerId(i);
        sc.library(p, "Island", 8);
        sc.card(p, Battlefield, "Test Gate Bat");
    }
    sc.card(A, Hand, NAME);
    sc
}
fn side(g: &mut Script, right: bool) {
    assert_eq!(g.who(), A);
    assert!(matches!(g.kind(),ChoiceKind::Choose{what, ..} if what==ChoiceOf::direction()));
    g.pick(
        "side",
        |_, o| matches!(o,OptionDesc::Word(w) if w.second==right),
    );
}

#[test]
fn choose_on_entry_then_limit_attacks_to_the_nearest_opponent_and_their_planeswalkers() {
    for right in [false, true] {
        let mut sc = scene(3);
        let walkers = [B, C].map(|p| {
            let id = sc.card(p, Battlefield, "Test Gate Walker");
            sc.counters(id, CounterKind::LOYALTY, 3);
            id
        });
        let mut g = Script::new(sc.build());
        let text = rules_text(g.st.card_def(g.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("choose left or right") && text.contains("nearest opponent"),
            "{text}"
        );
        g.cast(NAME).pass_all();
        assert!(g.find(A, Battlefield, NAME).is_none());
        assert!(player_view(&g.st, B).decision.is_none());
        let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
        for game in [&mut g, &mut saved] {
            side(game, right);
            let id = game.find(A, Battlefield, NAME).unwrap();
            assert!(
                matches!(game.st.object(id).chosen.as_slice(),[Chosen::Word(w)] if w.second==right)
            );
            game.pass_all().pass_all();
            let player = if right { C } else { B };
            assert_eq!(game.options().len(), 2);
            assert!(
                game.has(|_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==player))
            );
            assert!(game.has(|_,o|matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==walkers[usize::from(right)])));
        }
        assert_eq!(g.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn recompute_the_neighbor_from_each_active_seat() {
    let mut g = Script::new(scene(3).build());
    g.cast(NAME).pass_all();
    side(&mut g, false);
    for (active, other) in [(A, B), (B, C), (C, A), (A, B)] {
        for _ in 0..90 {
            if g.kind() == ChoiceKind::DeclareAttackers {
                break;
            }
            g.pass();
        }
        assert_eq!(g.st.turn.active, active);
        assert_eq!(g.options().len(), 1);
        assert!(g.has(|_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==other)));
        g.respond(Response::Pick(vec![]));
    }
}
#[test]
fn a_token_copy_chooses_independently_and_opposite_directions_agree_in_a_duel() {
    for seats in [2, 3] {
        let mut sc = scene(seats);
        sc.card(A, Hand, "Test Gate Echo");
        let mut g = Script::new(sc.build());
        g.cast(NAME).pass_all();
        side(&mut g, false);
        g.cast("Test Gate Echo").target(NAME).pass_all();
        side(&mut g, true);
        g.pass_all().pass_all();
        assert_eq!(g.kind() == ChoiceKind::DeclareAttackers, seats == 2);
    }
}
#[test]
fn an_existing_permanent_copying_the_wall_has_no_linked_choice() {
    let mut sc = scene(3);
    let mask = sc.card(A, Battlefield, "Test Gate Mask");
    sc.card(A, Hand, "Test Gate Trap");
    let mut g = Script::new(sc.build());
    g.cast(NAME).pass_all();
    side(&mut g, true);
    let original = g.find(A, Battlefield, NAME).unwrap();
    g.activate("Test Gate Mask")
        .target_object(original)
        .pay()
        .pass_all();
    assert_eq!(chars(&g.st, mask).toughness, Some(4));
    assert!(g.st.object(mask).chosen.is_empty());
    g.cast("Test Gate Trap")
        .target_object(original)
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(g.kind(), ChoiceKind::DeclareAttackers);
    assert_eq!(g.options().len(), 2);
}

#[test]
fn reject_unlinked_or_partial_restrictions() {
    for bad in [
        WALL.replace("K:ETBReplacement:Other:Side\n", ""),
        WALL.replace("ChooseDirection |", "ChooseDirection | Defined$ Opponent |"),
        WALL.replace("Direction$ True", "Direction$ False"),
        WALL.replace(
            "Mode$ CantAttack",
            "Mode$ CantAttack | ValidCard$ Creature.Red",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
