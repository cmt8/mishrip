//! D-817. CR 104.3, 119.5, 400.6, 614–616, 704.3 and 704.7.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, events::LossReason, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIXED: &str = "Name:Test Lifeboat\nManaCost:2\nTypes:Artifact\n\
 R:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Gone | Description$ Text.\n\
 SVar:Gone:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | Defined$ Self | SubAbility$ Restore\n\
 SVar:Restore:DB$ SetLife | Defined$ You | LifeAmount$ 7\nOracle:Text.";
const START: &str = "Name:Test Cloudbird\nManaCost:3\nTypes:Creature Bird\nPT:1/2\n\
 R:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Gone | Description$ Text.\n\
 SVar:Gone:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | Defined$ Self | SubAbility$ Restore\n\
 SVar:Restore:DB$ SetLife | Defined$ You | LifeAmount$ Goal\nSVar:Goal:Count$YourStartingLife\nOracle:Text.";
const DOUBLE: &str = "Name:Test Spring\nManaCost:2\nTypes:Artifact\n\
 R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ More\nSVar:More:ReplaceCount$LifeGained/Twice\nOracle:Text.";
const LOCK: &str = "Name:Test Locked Gate\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const SAFE: &str = "Name:Test Guardian\nManaCost:3\nTypes:Artifact\n\
 R:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | Layer$ CantHappen | Description$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Collapse\nManaCost:0\nTypes:Instant\nA:SP$ LosesGame | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const HIT: &str = "Name:Test Squall\nManaCost:0\nTypes:Instant\n\
 A:SP$ DamageAll | ValidPlayers$ Player | ValidCards$ Creature | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const EMPTY: &str = "Name:Test Last Letter\nManaCost:0\nTypes:Instant\n\
 A:SP$ Draw | NumCards$ 1 | SubAbility$ Lose | SpellDescription$ Text.\n\
 SVar:Lose:DB$ LoseLife | Defined$ You | LifeAmount$ 5\nOracle:Text.";

fn scene() -> Scenario {
    let mut config = GameConfig::commander(2);
    config.starting_life = 31;
    let mut sc = Scenario::new(
        config,
        forge_test_catalog(&[FIXED, START, DOUBLE, LOCK, SAFE, LOSS, HIT, EMPTY], &[]),
        817,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &["Test Collapse", "Test Squall", "Test Last Letter"],
    );
    sc
}

#[test]
fn cr_704_7_one_replacement_covers_both_a_failed_draw_and_nonpositive_life() {
    let mut sc = scene();
    sc.life(A, 2);
    let boat = sc.card(A, Battlefield, "Test Lifeboat");
    sc.card(A, Battlefield, "Test Spring");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(boat)).join(" ");
    assert!(
        text.contains("If you would lose the game, instead exile this artifact")
            && text.contains("life total becomes 7"),
        "{text}"
    );
    s.cast("Test Last Letter").pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::Replaced{source} if *source==boat)),
        1
    );
    // 2 - 5 = -3. The gain of 10 doubles.
    assert_eq!(s.st.player(A).life, 17);
    assert!(!s.st.player(A).drew_from_empty_library);
    assert!(s.find(A, Exile, "Test Lifeboat").is_some());
    assert!(s.st.result.is_none());
}

#[test]
fn cr_400_6_simultaneous_lethal_damage_allows_either_destination_with_the_life_change() {
    let mut sc = scene();
    sc.life(A, 2);
    let bird = sc.card(A, Battlefield, "Test Cloudbird");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(bird)).join(" ");
    assert!(text.contains("equal to your starting life total"), "{text}");
    s.cast("Test Squall").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseDestination { object: bird });
    assert_eq!(s.who(), A);
    let prompt = harness::text::decision_prompt(&player_view(&s.st, A), s.decision());
    assert!(prompt.contains("Test Cloudbird"), "{prompt}");
    assert_eq!(s.options().len(), 2);
    for zone in [Exile, Graveyard] {
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        saved.pick("destination", |_, o| *o == OptionDesc::MoveTo { zone });
        assert!(saved.find(A, zone, "Test Cloudbird").is_some());
        assert_eq!(saved.st.player(A).life, 31);
        assert_eq!(saved.st.player(B).life, 28);
        assert!(saved.st.result.is_none());
    }
}

#[test]
fn cr_616_1_choose_one_source_for_an_explicit_loss_and_leave_the_other() {
    let mut sc = scene();
    let boat = sc.card(A, Battlefield, "Test Lifeboat");
    let bird = sc.card(A, Battlefield, "Test Cloudbird");
    let mut s = Script::new(sc.build());
    s.cast("Test Collapse").target_player(A).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 2);
    s.pick(
        "fixed life",
        |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==boat),
    );
    assert_eq!(s.st.player(A).life, 7);
    assert_eq!(s.st.player(A).life_lost_this_turn, 24);
    assert!(s.find(A, Exile, "Test Lifeboat").is_some());
    assert!(s.st.still_there(bird));
    assert!(s.st.result.is_none());
}

#[test]
fn cr_614_17_a_forbidden_loss_preserves_the_source_but_a_forbidden_life_change_does_not() {
    for protected in [true, false] {
        let mut sc = scene();
        let boat = sc.card(A, Battlefield, "Test Lifeboat");
        sc.card(
            A,
            Battlefield,
            if protected {
                "Test Guardian"
            } else {
                "Test Locked Gate"
            },
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Collapse").target_player(A).pass_all();
        assert_eq!(s.st.still_there(boat), protected);
        assert_eq!(s.st.player(A).life, 31);
        assert!(s.st.result.is_none());
    }
}

#[test]
fn cr_704_3_a_persistent_reason_causes_a_new_loss_on_the_next_check() {
    for reason in [
        LossReason::Poison,
        LossReason::CommanderDamage,
        LossReason::ZeroLife,
    ] {
        let mut sc = scene();
        let boat = sc.card(A, Battlefield, "Test Lifeboat");
        if reason == LossReason::Poison {
            sc.st.players[A.index()]
                .counters
                .insert(CounterKind::POISON, 10);
        } else if reason == LossReason::CommanderDamage {
            let leader = sc.commander(B, Command, "Test Cloudbird");
            sc.commander_damage(A, leader, 21);
        } else {
            sc.card(A, Battlefield, "Test Locked Gate");
            sc.life(A, 0);
        }
        let s = Script::new(sc.build());
        assert_eq!(
            s.count(|e| matches!(e,Event::Replaced{source} if *source==boat)),
            1
        );
        assert_eq!(
            s.count(|e| matches!(e,Event::PlayerLost{player:A,reason:r} if *r==reason)),
            1
        );
        assert_eq!(s.st.result.unwrap().winner, Some(B));
    }
}

#[test]
fn an_opponents_loss_and_other_replacement_shapes_do_not_use_this_rule() {
    let mut sc = scene();
    let boat = sc.card(A, Battlefield, "Test Lifeboat");
    let mut s = Script::new(sc.build());
    s.cast("Test Collapse").target_player(B).pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::Replaced{source} if *source==boat)),
        0
    );
    assert_eq!(s.st.result.unwrap().winner, Some(A));
    for bad in [
        FIXED.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        FIXED.replace("ActiveZones$ Battlefield", "ActiveZones$ Command"),
        FIXED.replace("Destination$ Exile", "Destination$ Hand"),
        FIXED.replace("Defined$ Self", "Defined$ Targeted"),
        FIXED.replace("LifeAmount$ 7", "LifeAmount$ 7 | SubAbility$ More"),
        START.replace("Count$YourStartingLife", "Count$YourLifeTotal"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
