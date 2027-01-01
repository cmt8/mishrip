//! D-807. CR 101.2, 104.2, 614.17 and 704.3 (2026-11-06).
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, events::LossReason, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Boundary Hawk";
const SHIELD: &str = "Name:Test Boundary Hawk\nManaCost:3\nTypes:Creature Bird\nPT:3/2\n\
 R:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | Layer$ CantHappen | Description$ Text.\n\
 R:Event$ GameWin | ActiveZones$ Battlefield | ValidPlayer$ Opponent | Layer$ CantHappen | Secondary$ True | Description$ Text.\nOracle:Text.";
const LOW: &str = "Name:Test Last Ember\nManaCost:4\nTypes:Artifact\n\
 R:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | Layer$ CantHappen | ValidLoseReason$ LifeReachedZero | Description$ Text.\nOracle:Text.";
const DRAW_WIN: &str = "Name:Test Final Page\nManaCost:4\nTypes:Artifact\n\
 R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | IsPresent$ Card.YouOwn | PresentZone$ Library | PresentCompare$ EQ0 | ReplaceWith$ End | Description$ Text.\n\
 SVar:End:DB$ WinsGame | Defined$ You\nOracle:Text.";
const LOSS: &str = "Name:Test Fold\nManaCost:0\nTypes:Instant\nA:SP$ LosesGame | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const WIN: &str = "Name:Test Crown\nManaCost:0\nTypes:Instant\nA:SP$ WinsGame | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Shatter Shield\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Steal Shield\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test Empty Pail\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TOXIC: &str = "Name:Test Heavy Venom\nManaCost:0\nTypes:Instant\nA:SP$ Poison | ValidTgts$ Player | Num$ 10 | SpellDescription$ Text.\nOracle:Text.";
fn scene(players: u8, additional: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(
            &[
                additional, LOW, DRAW_WIN, WIN, LOSS, KILL, TAKE, DRAW, TOXIC,
            ],
            &[],
        ),
        807,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[
            "Test Crown",
            "Test Fold",
            "Test Shatter Shield",
            "Test Empty Pail",
            "Test Heavy Venom",
        ],
    );
    sc
}
fn lost(s: &Script, reason: LossReason) -> usize {
    s.count(|e| matches!(e,Event::PlayerLost{player:A,reason:r} if *r==reason))
}
#[test]
fn cr_704_3_persistent_losses_are_checked_again_when_the_rule_ends() {
    for reason in [
        LossReason::ZeroLife,
        LossReason::CommanderDamage,
        LossReason::Poison,
    ] {
        let mut sc = scene(2, SHIELD);
        let source = sc.card(A, Battlefield, NAME);
        if reason == LossReason::ZeroLife {
            sc.life(A, -3);
        }
        if reason == LossReason::CommanderDamage {
            let leader = sc.commander(B, Command, NAME);
            sc.commander_damage(A, leader, 21);
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("You can't lose the game")
                && text.contains("opponents can't win the game"),
            "{text}"
        );
        if reason == LossReason::Poison {
            s.cast("Test Heavy Venom").target_player(A).pass_all();
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(lost(&s, reason), 0);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.cast("Test Shatter Shield")
                .target_object(source)
                .pass_all();
            assert_eq!(game.st.result.as_ref().unwrap().winner, Some(B));
            assert_eq!(lost(game, reason), 1);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_704_5b_a_previously_checked_failed_draw_is_not_a_new_loss() {
    let mut sc = scene(2, SHIELD);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Empty Pail");
    let mut s = Script::new(sc.build());
    s.cast("Test Empty Pail")
        .pass_all()
        .cast("Test Shatter Shield")
        .target(NAME)
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(lost(&s, LossReason::DrewFromEmptyLibrary), 0);
    s.cast("Test Empty Pail").pass_all();
    assert_eq!(lost(&s, LossReason::DrewFromEmptyLibrary), 1);
}
#[test]
fn cr_614_6_prohibited_wins_still_replace_each_draw_from_an_empty_library() {
    let mut sc = scene(2, SHIELD);
    sc.card(B, Battlefield, NAME);
    let page = sc.card(A, Battlefield, "Test Final Page");
    let mut s = Script::new(sc.build());
    s.cast("Test Empty Pail").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(
        s.count(|e| matches!(e,Event::Replaced{source} if *source==page)),
        2
    );
    assert_eq!(lost(&s, LossReason::DrewFromEmptyLibrary), 0);
}
#[test]
fn a_negative_life_total_stays_negative_for_a_later_instruction() {
    let spell = "Name:Test Ember Price\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 3 | SubAbility$ Draw | SpellDescription$ Text.\n\
 SVar:Draw:DB$ Draw | ConditionCheckSVar$ Life | ConditionSVarCompare$ LE0\nSVar:Life:Count$YourLifeTotal\nOracle:Text.";
    let mut sc = scene(2, spell);
    sc.life(A, 1);
    sc.library(A, "Forest", 8);
    sc.card(A, Battlefield, "Test Last Ember");
    let price = sc.card(A, Hand, "Test Ember Price");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(price)).join(" ");
    assert!(text.contains("0 or less"), "{text}");
    s.cast("Test Ember Price").pass_all();
    assert_eq!(s.st.player(A).life, -2);
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}
#[test]
fn low_life_alone_leaves_instruction_poison_and_empty_draw_losses_intact() {
    for reason in [
        LossReason::Effect,
        LossReason::Poison,
        LossReason::DrewFromEmptyLibrary,
    ] {
        let mut sc = scene(2, SHIELD);
        sc.card(A, Battlefield, "Test Last Ember");
        sc.life(A, 0);
        let mut s = Script::new(sc.build());
        match reason {
            LossReason::Effect => s.cast("Test Fold").target_player(A),
            LossReason::Poison => s.cast("Test Heavy Venom").target_player(A),
            _ => s.cast("Test Empty Pail"),
        }
        .pass_all();
        assert_eq!(s.st.result.as_ref().unwrap().winner, Some(B));
        assert_eq!(lost(&s, reason), 1);
    }
}
#[test]
fn cr_613_11_live_controller_decides_both_prohibitions() {
    let mut sc = scene(3, SHIELD);
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Fold", "Test Crown"]);
    sc.card(B, Hand, "Test Steal Shield");
    let mut s = Script::new(sc.build());
    s.cast("Test Fold")
        .target_player(A)
        .pass_all()
        .cast("Test Crown")
        .target_player(C)
        .pass_all();
    assert!(s.st.result.is_none());
    assert!(s.st.in_game(A));
    s.pass().cast("Test Steal Shield").target(NAME).pass_all();
    s.cast("Test Fold").target_player(A).pass_all();
    assert!(!s.st.in_game(A));
    assert_eq!(lost(&s, LossReason::Effect), 1);
}
#[test]
fn cr_104_2a_the_last_player_wins_even_under_a_win_prohibition() {
    let mass = LOSS
        .replace("ValidTgts$ Player", "Defined$ Opponent")
        .replace("Test Fold", "Test Sweep");
    let deny = "Name:Test Boundary Hawk\nManaCost:4\nTypes:Artifact\nR:Event$ GameWin | ActiveZones$ Battlefield | ValidPlayer$ Player | Layer$ CantHappen | Description$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[deny, &mass, WIN], &[]),
        807,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Crown", "Test Sweep"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Crown").target_player(A).pass_all();
    assert!(s.st.result.is_none());
    s.cast("Test Sweep").pass_all();
    assert_eq!(s.st.result.as_ref().unwrap().winner, Some(A));
}
const HOST: &str = "Name:Test Boundary Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const GRANT: &str = "Name:Test Boundary Mark\nManaCost:2\nTypes:Artifact\n\
 A:AB$ PutCounter | Cost$ T Exile<1/CARDNAME> | ValidTgts$ Fox | CounterType$ ENLIGHTENED | CounterNum$ 1 | SorcerySpeed$ True | SubAbility$ Grant | SpellDescription$ Text.\n\
 SVar:Grant:DB$ Animate | Defined$ Targeted | Duration$ Permanent | Replacements$ Protect,Stop\n\
 SVar:Protect:Event$ GameLoss | ValidPlayer$ You | Layer$ CantHappen | Description$ Text.\n\
 SVar:Stop:Event$ GameWin | ValidPlayer$ Opponent | Layer$ CantHappen | Secondary$ True | Description$ Text.\nOracle:Text.";
const TEMP: &str = "Name:Test Brief Stay\nManaCost:0\nTypes:Instant\n\
 A:SP$ Effect | ReplacementEffects$ Protect,Stop | SpellDescription$ Text.\n\
 SVar:Protect:Event$ GameLoss | ValidPlayer$ You | Layer$ CantHappen | Description$ Text.\n\
 SVar:Stop:Event$ GameWin | ValidPlayer$ Opponent | Layer$ CantHappen | Secondary$ True | Description$ Text.\nOracle:Text.";
#[test]
fn the_controller_of_the_recipient_gets_the_granted_rule() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GRANT, HOST, WIN, LOSS, KILL], &[]),
        807,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Boundary Mark");
    let host = sc.card(B, Battlefield, "Test Boundary Fox");
    sc.cards(
        A,
        Hand,
        &[
            "Test Crown",
            "Test Fold",
            "Test Shatter Shield",
            "Test Crown",
        ],
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Boundary Mark")
        .target_object(host)
        .pass_all();
    assert!(s.find(A, Exile, "Test Boundary Mark").is_some());
    s.cast("Test Crown")
        .target_player(A)
        .pass_all()
        .cast("Test Fold")
        .target_player(B)
        .pass_all();
    assert!(s.st.result.is_none());
    s.cast("Test Shatter Shield")
        .target_object(host)
        .pass_all()
        .cast("Test Crown")
        .target_player(A)
        .pass_all();
    assert_eq!(s.st.result.as_ref().unwrap().winner, Some(A));
}
#[test]
fn temporary_protection_expires_at_cleanup() {
    let mut sc = scene(2, TEMP);
    sc.turn(A, Step::End);
    sc.card(A, Hand, "Test Brief Stay");
    sc.card(B, Hand, "Test Crown");
    let mut s = Script::new(sc.build());
    s.cast("Test Brief Stay")
        .pass_all()
        .cast("Test Fold")
        .target_player(A)
        .pass_all();
    s.cast("Test Crown").target_player(B).pass_all();
    assert!(s.st.result.is_none());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    s.cast("Test Crown").target_player(B).pass_all();
    assert_eq!(s.st.result.as_ref().unwrap().winner, Some(B));
}

#[test]
fn unhandled_reasons_conditions_or_replacements_must_not_grant_protection() {
    for bad in [
        LOW.replace("LifeReachedZero", "Milled"),
        LOW.replace("Battlefield", "Hand"),
        LOW.replace("CantHappen", "CantHappen | CheckSVar$ Bound"),
        SHIELD.replace("CantHappen", "CantHappen | ReplaceWith$ Other"),
        SHIELD.replace("Opponent", "Remembered"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
