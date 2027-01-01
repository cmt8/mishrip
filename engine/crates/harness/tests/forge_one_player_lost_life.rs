//! D-453. See docs/rules-notes/d453-life-lost-by-one-player.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Stone Owl\nManaCost:3\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | CheckSVar$ Lost | SVarCompare$ GE2 | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 3\n\
 SVar:Lost:PlayerCountRegisteredOpponents$HighestLifeLostThisTurn\n\
 Oracle:At the beginning of each end step, if an opponent lost 2 or more life this turn, you gain 3 life.";
const FALL: &str = "Name:Test Stone Toll\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const RISE: &str = "Name:Test Stone Balms\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";

fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, FALL, RISE], &[]),
        453,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Stone Owl");
    sc.cards(A, Hand, &["Test Stone Toll"; 4]);
    sc.card(A, Hand, "Test Stone Balms");
    sc
}

fn lose(s: &mut Script, p: PlayerId) {
    s.cast("Test Stone Toll").target_player(p).pay().pass_all();
}

#[test]
fn combine_only_the_same_players_losses_and_trigger_only_once() {
    for (first, second, extra, qualifies) in [
        (A, A, false, false),
        (A, B, false, false),
        (B, C, false, false),
        (B, B, false, true),
        (B, B, true, true),
    ] {
        let mut s = Script::new(scene(WATCH).build());
        lose(&mut s, first);
        lose(&mut s, second);
        if extra {
            lose(&mut s, C);
            lose(&mut s, C);
        }
        s.cast("Test Stone Balms").target_player(B).pay().pass_all();
        assert!(s.st.player(B).life > 40);
        let life = s.st.player(A).life;
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert_eq!(s.st.stack.len(), usize::from(qualifies));
        if qualifies {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, life + if qualifies { 3 } else { 0 });
    }
}

#[test]
fn any_player_includes_the_controller_and_uses_the_printed_threshold() {
    let watch = WATCH
        .replace("RegisteredOpponents", "DefinedRegistered")
        .replace("an opponent", "a player")
        .replace("GE2", "GT1");
    let mut s = Script::new(scene(&watch).build());
    let owl = s.find(A, Battlefield, "Test Stone Owl").unwrap();
    let text = rules_text(s.st.card_def(owl)).join(" ");
    assert!(
        text.contains("if a player lost 2 or more life this turn"),
        "{text}"
    );
    lose(&mut s, A);
    lose(&mut s, A);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}

#[test]
fn losses_survive_player_departure_before_or_after_the_step_trigger() {
    for life in [2, 3] {
        let mut sc = scene(WATCH);
        sc.life(B, life);
        let mut s = Script::new(sc.build());
        lose(&mut s, B);
        lose(&mut s, B);
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        if life == 3 {
            lose(&mut s, B);
        }
        assert!(!s.st.in_game(B));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        saved.pass_all();
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(s.st.player(A).life, 43);
        s.pass_all();
        assert_eq!(s.st.turn.active, C);
        assert_eq!(s.st.player(B).life_lost_this_turn, 0);
    }
}

#[test]
fn quantities_and_conditions_from_other_events_do_not_default_to_this_check() {
    for bad in [
        WATCH.replace("GE2", "GE0"),
        WATCH.replace("GE2", "EQ2"),
        WATCH.replace("GE2", "LE2"),
        WATCH.replace("RegisteredOpponents", "Opponents"),
        WATCH.replace("an opponent", "a player"),
        WATCH.replace("HighestLifeLost", "LowestLifeLost"),
        WATCH.replace(
            "SVarCompare$ GE2",
            "SVarCompare$ GE2 | IsPresent$ Creature.YouCtrl",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
