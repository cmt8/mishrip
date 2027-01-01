//! D-151. CR 702.83, 119.9, 603.2 (2026-11-06). Invented scripts.
//! See docs/rules-notes/d151-exalted-first-life.md.

use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const HARE: &str =
    "Name:Test Hare\nManaCost:1\nTypes:Creature Rabbit\nPT:2/2\nK:Lifelink\nOracle:Lifelink";
const BELL: &str = "Name:Test Bell\nManaCost:1\nTypes:Artifact Clue\nOracle:";
const FIELD: &str = "Name:Test Field\nManaCost:1\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ Clue.YouCtrl | AddKeyword$ Exalted | Description$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Smash\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Stream\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Blight\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Sundial\nManaCost:0\nTypes:Artifact\n\
    T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | FirstTime$ True | Execute$ DBLook | TriggerDescription$ Text.\n\
    SVar:DBLook:DB$ Draw\nOracle:Text.";

fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![HARE, BELL, FIELD, KILL, GAIN, LOSE];
    cards.extend_from_slice(extra);
    let token = (
        "w_1_1_test_fox",
        "Name:Test Fox Token\nManaCost:no cost\nColors:white\nTypes:Creature Fox\nPT:1/1\nOracle:Text.",
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[token]),
        151,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 14);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn until(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..100 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            ChoiceKind::OrderTriggers => {
                s.respond(Response::Order((0..s.options().len()).collect()))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("never reached {step:?}");
}

fn attack(s: &mut Script, ids: &[ObjectId]) {
    until(s, P0, Step::BeginningOfCombat);
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.pick(
            "attack",
            |_, o| matches!(o,OptionDesc::Attack{attacker,defender:P1} if ids.contains(attacker)),
        );
    }
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
}

fn power(s: &Script, id: ObjectId) -> i32 {
    chars(&s.st, id).power.unwrap()
}

fn hits(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,..} if *source==id))
}

fn text(s: &Script, id: ObjectId) -> String {
    card_model::describe::rules_text(s.st.card_def(id)).join(" ")
}

// CR 113.2c, 113.7a. Each clue is the source of two independent
// instances. Losing the grants and one source after declaration is fine.
#[test]
fn every_grant_on_every_matching_permanent_triggers() {
    let mut sc = scenario(&[]);
    let id = sc.card(P0, Zone::Battlefield, "Test Hare");
    let fields = sc.cards(P0, Zone::Battlefield, &["Test Field"; 2]);
    let clues = sc.cards(P0, Zone::Battlefield, &["Test Bell"; 2]);
    let foe = sc.card(P1, Zone::Battlefield, "Test Bell");
    sc.cards(P0, Zone::Hand, &["Test Smash"; 2]);
    let mut s = Script::new(sc.build());
    let words = text(&s, fields[0]);
    assert!(
        words.contains("attacks alone") && words.contains("+1/+1"),
        "{words}"
    );
    attack(&mut s, &[id]);
    assert_eq!(hits(&s, foe), 0);
    assert_eq!(s.st.stack.len(), 4);
    for &clue in &clues {
        assert_eq!(hits(&s, clue), 2);
    }
    s.cast("Test Smash")
        .target_object(fields[0])
        .pay()
        .pass_all();
    s.cast("Test Smash")
        .target_object(clues[1])
        .pay()
        .pass_all();
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        for n in 3..=6 {
            g.pass_all();
            assert_eq!(power(g, id), n);
        }
        until(g, P1, Step::Upkeep);
        assert_eq!(power(g, id), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

// CR 506.5. Two declared and then one left means nobody attacked alone.
#[test]
fn attacking_alone_now_does_not_mean_attacked_alone() {
    let mut sc = scenario(&[]);
    let ids = sc.cards(P0, Zone::Battlefield, &["Test Hare"; 2]);
    sc.cards(P0, Zone::Battlefield, &["Test Field", "Test Bell"]);
    sc.card(P0, Zone::Hand, "Test Smash");
    let mut s = Script::new(sc.build());
    attack(&mut s, &ids);
    assert!(s.st.stack.is_empty());
    s.cast("Test Smash").target_object(ids[1]).pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(power(&s, ids[0]), 2);
}

// CR 508.4, 506.5. A token entering attacking before declaration does
// not count against the only creature declared. It also triggers nothing.
#[test]
fn entering_attacking_does_not_change_the_declaration() {
    let rush = "Name:Test Rush\nManaCost:0\nTypes:Instant\n\
        A:SP$ Token | TokenScript$ w_1_1_test_fox | TokenAttacking$ True | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[rush]);
    let id = sc.card(P0, Zone::Battlefield, "Test Hare");
    sc.cards(P0, Zone::Battlefield, &["Test Field", "Test Bell"]);
    sc.card(P0, Zone::Hand, "Test Rush");
    let mut s = Script::new(sc.build());
    until(&mut s, P0, Step::BeginningOfCombat);
    s.cast("Test Rush").pay().pass_all();
    assert!(s.st.stack.is_empty());
    attack(&mut s, &[id]);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(power(&s, id), 3);
    assert_eq!(s.st.player(P0).attackers_declared_this_turn.len(), 1);
}

// CR 603.7c, 707.10. Temporary grants go on the same stack as printed
// exalted. A copy remembers the original attacking creature.
#[test]
fn temporary_grant_and_copy_keep_the_original_attacker() {
    let rally = "Name:Test Rally\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ PumpAll | ValidCards$ Artifact.YouCtrl | KW$ Exalted | SpellDescription$ Text.\nOracle:Text.";
    let prism = "Name:Test Paragon Prism\nManaCost:1\nTypes:Artifact\n\
        A:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
    let knight = "Name:Test Paragon Knight\nManaCost:1\nTypes:Creature Knight\nPT:2/2\nK:Exalted\nOracle:Exalted";
    let mut sc = scenario(&[rally, prism, knight]);
    let id = sc.card(P0, Zone::Battlefield, "Test Paragon Knight");
    let source = sc.card(P0, Zone::Battlefield, "Test Paragon Prism");
    sc.card(P0, Zone::Hand, "Test Rally");
    let mut s = Script::new(sc.build());
    s.cast("Test Rally").pay().pass_all();
    attack(&mut s, &[id]);
    let view = player_view(&s.st, P1);
    assert_eq!(view.stack.len(), 2);
    let trigger = view
        .stack
        .iter()
        .find(|t| t.ability_of == Some(source))
        .unwrap();
    assert_eq!(trigger.about, Some(id));
    s.activate("Test Paragon Prism")
        .target_object(trigger.id)
        .pass_all();
    assert_eq!(s.st.stack.last().unwrap().subject, Some(id));
    for n in 3..=5 {
        s.pass_all();
        assert_eq!(power(&s, id), n);
    }
    until(&mut s, P1, Step::Upkeep);
    assert_eq!(chars(&s.st, source).abilities.len(), 1);
}

// CR 400.7 and 113.7a. A past attacker is not a permanent to affect.
#[test]
fn departed_attacker_is_not_found_by_its_old_trigger() {
    let mut sc = scenario(&[]);
    let id = sc.card(P0, Zone::Battlefield, "Test Hare");
    sc.cards(P0, Zone::Battlefield, &["Test Field", "Test Bell"]);
    sc.card(P0, Zone::Hand, "Test Smash");
    let mut s = Script::new(sc.build());
    attack(&mut s, &[id]);
    s.cast("Test Smash").target_object(id).pay().pass_all();
    assert!(s.st.stack.last().unwrap().subject_lki.is_some());
    s.pass_all();
    assert!(s.st.stack.is_empty());
    let card = s.find(P0, Zone::Graveyard, "Test Hare").unwrap();
    assert_eq!(power(&s, card), 2);
}

// CR 119.9 and 603.2c. Two lifelink sources gain at once. Both first-gain
// and first-loss effects see their respective players only once.
#[test]
fn simultaneous_lifelink_and_damage_each_have_one_first() {
    let loss = WATCH
        .replace("LifeGained", "LifeLost")
        .replace("Sundial", "Mirror");
    let ordinary = WATCH
        .replace("FirstTime$ True | ", "")
        .replace("Sundial", "Old Bell");
    let mut sc = scenario(&[WATCH, &loss, &ordinary]);
    let gain = sc.card(P0, Zone::Battlefield, "Test Sundial");
    let hurt = sc.card(P1, Zone::Battlefield, "Test Mirror");
    let regular = sc.card(P0, Zone::Battlefield, "Test Old Bell");
    let ids = sc.cards(P0, Zone::Battlefield, &["Test Hare"; 2]);
    let mut s = Script::new(sc.build());
    attack(&mut s, &ids);
    until(&mut s, P0, Step::PostcombatMain);
    assert_eq!(s.st.player(P0).life, 44);
    assert_eq!(s.st.player(P1).life, 36);
    assert_eq!(
        (hits(&s, gain), hits(&s, hurt), hits(&s, regular)),
        (1, 1, 2)
    );
}

// CR 119.9, 603.10. Each turn starts afresh. Entering after a gain
// does not let the permanent trigger on the second gain that turn.
#[test]
fn first_gain_is_per_player_not_per_ability() {
    let mut sc = scenario(&[WATCH]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Stream", "Test Sundial", "Test Stream"],
    );
    sc.cards(P1, Zone::Hand, &["Test Stream"; 2]);
    let mut s = Script::new(sc.build());
    s.cast("Test Stream").target_player(P0).pay().pass_all();
    s.cast("Test Sundial").pay().pass_all();
    let watch = s.find(P0, Zone::Battlefield, "Test Sundial").unwrap();
    assert!(text(&s, watch).contains("for the first time each turn"));
    s.cast("Test Stream").target_player(P0).pay().pass_all();
    assert_eq!(hits(&s, watch), 0);
    until(&mut s, P1, Step::Upkeep);
    s.cast("Test Stream").target_player(P1).pay().pass_all();
    assert_eq!(hits(&s, watch), 0);
    s.cast("Test Stream").target_player(P0).pay().pass_all();
    assert_eq!(hits(&s, watch), 1);
}

// CR 119.4, 119.9. Paying life counts. Damage later the same turn
// isn't the first loss. The first gain is tracked independently.
#[test]
fn paying_life_and_gain_and_loss_track_independently() {
    let loss = WATCH
        .replace("LifeGained", "LifeLost")
        .replace("Sundial", "Mirror");
    let pen = "Name:Test Pen\nManaCost:1\nTypes:Artifact\n\
        A:AB$ Draw | Cost$ PayLife<2> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[WATCH, &loss, pen]);
    let watch = sc.card(P0, Zone::Battlefield, "Test Sundial");
    let mirror = sc.card(P0, Zone::Battlefield, "Test Mirror");
    sc.card(P0, Zone::Battlefield, "Test Pen");
    sc.cards(P0, Zone::Hand, &["Test Blight", "Test Stream"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Pen");
    assert_eq!(hits(&s, mirror), 1);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all()
        .pass_all()
        .cast("Test Blight")
        .target_player(P0)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(hits(&s, mirror), 1);
    s.cast("Test Stream").target_player(P0).pay().pass_all();
    assert_eq!(hits(&s, watch), 1);
}

// CR 603.2g. Neither gaining zero nor a forbidden gain can use up first.
#[test]
fn only_the_first_actual_gain_counts() {
    let empty = GAIN
        .replace("Stream", "Mist")
        .replace("LifeAmount$ 3", "LifeAmount$ 0");
    let stop = "Name:Test Drought\nManaCost:2\nTypes:Artifact\n\
        S:Mode$ CantGainLife | ValidPlayer$ Player | Description$ Players can't gain life.\nOracle:Players can't gain life.";
    let mut sc = scenario(&[WATCH, &empty, stop]);
    let watch = sc.card(P0, Zone::Battlefield, "Test Sundial");
    let drought = sc.card(P0, Zone::Battlefield, "Test Drought");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Smash", "Test Mist", "Test Stream", "Test Stream"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Stream").target_player(P0).pay().pass_all();
    s.cast("Test Smash").target_object(drought).pay().pass_all();
    s.cast("Test Mist").target_player(P0).pay().pass_all();
    assert_eq!(hits(&s, watch), 0);
    s.cast("Test Stream").target_player(P0).pay().pass_all();
    assert_eq!(hits(&s, watch), 1);
    assert_eq!(s.st.player(P0).life, 43);
}

// Forge PlayerTurn vs Opponent.Active. The player doing the gaining
// or losing must have the turn. Other players' histories are independent.
#[test]
fn first_gain_on_your_own_turn_and_loss_on_an_opponents_turn() {
    let yours = WATCH.replace("FirstTime$ True", "FirstTime$ True | PlayerTurn$ True");
    let theirs = WATCH
        .replace("LifeGained", "LifeLost")
        .replace("ValidPlayer$ You", "ValidPlayer$ Opponent.Active")
        .replace("Sundial", "Mirror");
    let mut sc = scenario(&[&yours, &theirs]);
    let watch = sc.card(P0, Zone::Battlefield, "Test Sundial");
    let mirror = sc.card(P0, Zone::Battlefield, "Test Mirror");
    for p in [P0, P1] {
        sc.cards(
            p,
            Zone::Hand,
            &["Test Stream", "Test Blight", "Test Blight"],
        );
    }
    let mut s = Script::new(sc.build());
    assert!(text(&s, watch).contains("during each of your turns"));
    assert_eq!(text(&s, watch).matches("during ").count(), 1);
    assert!(text(&s, mirror).contains("during each of their turns"));
    s.cast("Test Blight").target_player(P1).pay().pass_all();
    assert_eq!(hits(&s, mirror), 0);
    s.cast("Test Stream")
        .target_player(P0)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(hits(&s, watch), 1);
    until(&mut s, P1, Step::Upkeep);
    s.cast("Test Stream").target_player(P0).pay().pass_all();
    assert_eq!(hits(&s, watch), 1);
    s.cast("Test Blight")
        .target_player(P1)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(hits(&s, mirror), 1);
    s.cast("Test Blight").target_player(P1).pay().pass_all();
    assert_eq!(hits(&s, mirror), 1);
}

// CR 603.7. A delayed watch created after a gain doesn't see the next
// gain as first. The original source can already be in its graveyard.
#[test]
fn delayed_watch_uses_history_before_it_existed() {
    let delay = "Name:Test Lantern\nManaCost:0\nTypes:Instant\n\
        A:SP$ Effect | Triggers$ TrigLife | SpellDescription$ Text.\n\
        SVar:TrigLife:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Command | FirstTime$ True | Execute$ Draw | TriggerDescription$ Text.\n\
        SVar:Draw:DB$ Draw\nOracle:Text.";
    for prior in [true, false] {
        let mut sc = scenario(&[delay]);
        sc.cards(
            P0,
            Zone::Hand,
            &["Test Stream", "Test Stream", "Test Lantern"],
        );
        let mut s = Script::new(sc.build());
        if prior {
            s.cast("Test Stream").target_player(P0).pay().pass_all();
        }
        s.cast("Test Lantern").pay().pass_all();
        assert!(s.find(P0, Zone::Graveyard, "Test Lantern").is_some());
        s.cast("Test Stream").target_player(P0).pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(!prior));
    }
}

#[test]
fn guard_unsupported_first_time_and_grants() {
    for key in [
        "FirstTime$ False",
        "FirstTime$ True | ValidSource$ Creature",
        "FirstTime$ True | PlayerTurn$ False",
        "FirstTime$ True | LifeAmount$ GE3",
    ] {
        assert!(
            !forge_test_blockers(&WATCH.replace("FirstTime$ True", key)).is_empty(),
            "{key}"
        );
    }
    for card in [
        WATCH.replace("LifeGained", "Discarded"),
        WATCH.replace("LifeGained", "Drawn"),
        WATCH.replace(
            "DB$ Draw",
            "DB$ Draw | NumCards$ X\nSVar:X:TriggerCount$LifeAmount",
        ),
        FIELD.replace("AddKeyword$", "AddHiddenKeyword$"),
        FIELD.replace("AddKeyword$", "AffectedZone$ Graveyard | AddKeyword$"),
        FIELD.replace("Exalted", "Exalted:2"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

// CR 603.2c. Two lines describing the same occurrence in a single
// ability don't give it a second trigger for the first gain.
#[test]
fn first_and_ordinary_conditions_share_one_occurrence() {
    let both = WATCH.replace(
        "SVar:DBLook:",
        "T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Secondary$ True | Execute$ DBLook | TriggerDescription$ Text.\nSVar:DBLook:");
    let mut sc = scenario(&[&both]);
    let watch = sc.card(P0, Zone::Battlefield, "Test Sundial");
    sc.cards(P0, Zone::Hand, &["Test Stream"; 2]);
    let mut s = Script::new(sc.build());
    for i in 1..=2 {
        s.cast("Test Stream").target_player(P0).pay().pass_all();
        assert_eq!(hits(&s, watch), i);
        s.pass_all();
    }
}
