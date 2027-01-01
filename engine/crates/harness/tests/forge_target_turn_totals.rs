//! D-1163. Gross life lost and actual damage received are independent totals.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const ECHO: &str = "Name:Test Ash Echo\nManaCost:0\nTypes:Creature Bird\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Empty | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Empty:DB$ Discard | Mode$ Hand | SubAbility$ Learn\n\
 SVar:Learn:DB$ Draw | NumCards$ N | Defined$ You | ValidTgts$ Opponent\n\
 SVar:N:TargetedPlayer$DamageThisTurn\nOracle:Text.";
const MEAL: &str = "Name:Test Ash Banquet\nManaCost:2\nTypes:Creature Spirit\nPT:2/2\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Choose | TriggerDescription$ Text.\n\
 SVar:Choose:DB$ Charm | Choices$ Drain,Feast\n\
 SVar:Drain:DB$ LoseLife | ValidTgts$ Opponent | LifeAmount$ N | SpellDescription$ Text.\n\
 SVar:Feast:DB$ GainLife | Defined$ You | LifeAmount$ M | SpellDescription$ Text.\n\
 SVar:N:TargetedPlayer$LifeLostThisTurn\nSVar:M:Count$LifeYouGainedThisTurn\nOracle:Text.";
const ASH: &str = "Name:Test Ash Cloud\nManaCost:0\nTypes:Instant\n\
 A:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ N | SpellDescription$ Text.\nSVar:N:TargetedPlayer$DamageThisTurn\nOracle:Text.";
const SPARK: &str = "Name:Test Ash Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const STING: &str = "Name:Test Ash Sting\nManaCost:0\nTypes:Instant\nK:Infect\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Ash Ward\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CAP: &str = "Name:Test Ash Veil\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
const MASK: &str = "Name:Test Ash Mask\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Ash Balm\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[ECHO, MEAL, ASH, SPARK, STING, WARD, CAP, MASK, GAIN], &[]),
        1163,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 15);
    }
    sc
}
#[test]
fn announce_before_choosing_and_use_that_opponents_damage_on_resolution() {
    let mut sc = board();
    sc.cards(
        A,
        Hand,
        &[
            "Test Ash Echo",
            "Test Ash Spark",
            "Test Ash Spark",
            "Test Ash Spark",
            "Test Ash Sting",
            "Test Ash Ward",
            "Island",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Ash Echo").unwrap())).join(" ");
    assert!(text.contains("you may discard your hand and draw cards equal to the damage dealt to target opponent this turn"),"{text}");
    s.cast("Test Ash Spark")
        .target_player(C)
        .pass_all()
        .cast("Test Ash Spark")
        .target_player(C)
        .pass_all()
        .cast("Test Ash Ward")
        .target_player(B)
        .pass_all()
        .cast("Test Ash Spark")
        .target_player(B)
        .pass_all()
        .cast("Test Ash Echo")
        .pass_all();
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::Target {
            target: Target::Player(A)
        }
    )));
    s.target_player(B)
        .cast("Test Ash Sting")
        .target_player(B)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.st.player(B).life_lost_this_turn, 1);
    assert_eq!(s.st.player(B).damage_received_this_turn, 3);
    assert_eq!(s.st.player(C).damage_received_this_turn, 6);
    let saved = save_json(&s.st);
    let mut no = Script::new(load_json(&saved).unwrap());
    no.pick("pass", |_, o| *o == OptionDesc::Decline);
    assert!(no.find(A, Hand, "Island").is_some());
    assert_eq!(no.st.player(A).drawn_this_turn, 0);
    let mut replay = Script::new(load_json(&saved).unwrap());
    for t in [&mut s, &mut replay] {
        t.pick("accept", |_, o| *o == OptionDesc::Accept);
        assert!(t.find(A, Graveyard, "Island").is_some());
        assert_eq!(t.st.player(A).drawn_this_turn, 3);
        assert_eq!(t.st.player(B).drawn_this_turn, 0);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn an_empty_hand_can_be_discarded_but_exceeding_a_draw_limit_is_forbidden() {
    for limited in [false, true] {
        let mut sc = board();
        sc.cards(A, Hand, &["Test Ash Echo", "Test Ash Spark"]);
        if limited {
            sc.card(B, Battlefield, "Test Ash Veil");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Ash Spark")
            .target_player(B)
            .pass_all()
            .cast("Test Ash Echo")
            .pass_all()
            .target_player(B)
            .pass_all();
        if limited {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.stack.is_empty());
        } else {
            assert_eq!(s.kind(), ChoiceKind::MayAbility);
            s.pick("accept", |_, o| *o == OptionDesc::Accept);
            assert_eq!(s.st.player(A).drawn_this_turn, 3);
        }
    }
}
#[test]
fn illegal_target_prevents_the_optional_action() {
    let mut sc = board();
    sc.cards(A, Hand, &["Test Ash Echo", "Island"]);
    sc.card(B, Hand, "Test Ash Mask");
    let mut s = Script::new(sc.build());
    s.cast("Test Ash Echo")
        .pass_all()
        .target_player(B)
        .pass()
        .cast("Test Ash Mask")
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Hand, "Island").is_some());
}
#[test]
fn gross_loss_includes_direct_loss_and_ignores_gains() {
    let mut sc = board();
    let id = sc.card(A, Battlefield, "Test Ash Banquet");
    sc.cards(
        A,
        Hand,
        &[
            "Test Ash Spark",
            "Test Ash Sting",
            "Test Ash Cloud",
            "Test Ash Balm",
            "Test Ash Spark",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("target opponent loses life equal to the amount of life they lost this turn")
            || text.contains(
                "Target opponent loses life equal to the amount of life they lost this turn"
            ),
        "{text}"
    );
    s.cast("Test Ash Spark")
        .target_player(B)
        .pass_all()
        .cast("Test Ash Sting")
        .target_player(B)
        .pass_all()
        .cast("Test Ash Cloud")
        .target_player(B)
        .pass_all()
        .cast("Test Ash Balm")
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.player(B).life, 34);
    assert_eq!(s.st.player(B).life_lost_this_turn, 8);
    s.pass_all()
        .mode(0)
        .target_player(B)
        .cast("Test Ash Spark")
        .target_player(B)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 20);
    assert_eq!(s.st.player(C).life, 40);
}
#[test]
fn other_mode_counts_only_the_controllers_gain() {
    let mut sc = board();
    sc.card(A, Battlefield, "Test Ash Banquet");
    sc.card(A, Hand, "Test Ash Balm");
    let mut s = Script::new(sc.build());
    s.cast("Test Ash Balm")
        .target_player(A)
        .pass_all()
        .pass_all()
        .mode(1)
        .pass_all();
    assert_eq!(s.st.player(A).life, 44);
}
#[test]
fn reject_missing_optional_multiple_and_unrelated_targets() {
    for bad in [
        ASH.replace("ValidTgts$ Player | ", ""),
        ASH.replace("Player |", "Creature |"),
        ASH.replace("Player |", "Player | TargetMin$ 0 |"),
        ASH.replace("Player |", "Player | TargetMax$ 2 |"),
        ASH.replace("DamageThisTurn", "DamageThisTurn/Times.2"),
        ECHO.replace("Defined$ You", "Defined$ Opponent"),
        MEAL.replace("LifeLostThisTurn", "LifeGainedThisTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn accepting_zero_draws_still_discards() {
    let mut sc = board();
    sc.cards(A, Hand, &["Test Ash Echo", "Island"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Ash Echo")
        .pass_all()
        .target_player(C)
        .pass_all()
        .pick("accept", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(A, Graveyard, "Island").is_some());
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
}
