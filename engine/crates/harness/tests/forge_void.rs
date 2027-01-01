//! D-1653. Void is a shared turn fact, independent of resolution.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SENTRY: &str = "Test Window Sentry";
const WATCH: &str = "Name:Test Window Sentry\nManaCost:2\nTypes:Creature Human\nPT:2/3\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | CheckSVar$ Enabled | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 2\n\
 SVar:Enabled:Count$Void.1.0\nOracle:Text.";
const CAT: &str = "Test Window Cat";
const WARP: &str = "Name:Test Window Cat\nManaCost:1 G\nTypes:Creature Cat\nPT:1/1\nK:Flash\nK:Warp:G\nOracle:Flash\\nWarp {G}";
const LAND: &str =
    "Name:Test Window Tree\nManaCost:no cost\nTypes:Land Creature Treefolk\nPT:1/1\nOracle:";
const DENY: &str = "Name:Test Glass Lock\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Glass Return\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Glass Gift\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ N | SpellDescription$ Text.\nSVar:N:Count$Void.5.2\nOracle:Text.";
const CHEAP: &str = "Name:Test Glass Toll\nManaCost:2\nTypes:Instant\n\
 S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ 2 | EffectZone$ All | CheckSVar$ Test | Description$ Text.\n\
 SVar:Test:Count$Void.1.0\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Glass End\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 40 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";

const LAMP: &str = "Name:Test Glass Lamp\nManaCost:0\nTypes:Instant\n\
 A:SP$ Draw | NumCards$ 1 | SubAbility$ Dark | SpellDescription$ Text.\n\
 SVar:Dark:DB$ LoseLife | LifeAmount$ 4 | ConditionCheckSVar$ Seen | ConditionSVarCompare$ EQ0 | SubAbility$ Bright\n\
 SVar:Bright:DB$ LoseLife | Defined$ Opponent | LifeAmount$ 4 | ConditionCheckSVar$ Seen\n\
 SVar:Seen:Count$Void.1.0\nOracle:Draw, then lose 4 life. Under the condition, instead you draw and each opponent loses 4 life.";
const PHASE: &str = "Name:Test Glass Blur\nManaCost:0\nTypes:Instant\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MAKE: &str = "Name:Test Glass Shard\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenOwner$ You | TokenScript$ test_glass | TokenAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PIECE: &str =
    "Name:Test Glass Piece\nManaCost:no cost\nTypes:Artifact Creature Construct\nPT:1/1\nOracle:";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                WATCH, WARP, LAND, DENY, BOUNCE, GIFT, CHEAP, LOSE, LAMP, PHASE, MAKE,
            ],
            &[("test_glass", PIECE)],
        ),
        1653,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, SENTRY);
    sc.cards(
        A,
        Hand,
        &[
            "Test Glass Toll",
            "Test Glass Gift",
            "Test Glass Return",
            "Test Glass End",
            "Test Glass Lock",
        ],
    );
    sc.turn(A, Step::PostcombatMain);
    sc
}

#[test]
fn cr_702_185c_countering_a_warped_spell_does_not_undo_the_event() {
    for warp in [false, true] {
        let mut sc = scene();
        sc.cards(B, Battlefield, &["Forest", "Forest"]);
        sc.card(B, Hand, CAT);
        let mut s = Script::new(sc.build());
        let sentry = s.find(A, Battlefield, SENTRY).unwrap();
        let words = rules_text(s.st.card_def(sentry)).join(" ");
        assert!(
            words.contains("nonland permanent left") && words.contains("a spell was warped"),
            "{words}"
        );
        assert!(!s.can_cast("Test Glass Toll"));
        s.pass();
        if warp {
            s.cast_with(CAT);
        } else {
            s.cast(CAT);
        }
        s.pay();
        assert_eq!(s.st.void_this_turn, warp);
        assert_eq!(player_view(&s.st, C).void_this_turn, warp);
        let spell = s.st.stack[0].id;
        s.pass()
            .pass()
            .cast("Test Glass Lock")
            .target_object(spell)
            .pay()
            .pass_all();
        assert!(s.find(B, Graveyard, CAT).is_some());
        assert_eq!(s.can_cast("Test Glass Toll"), warp);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.stack.len(), usize::from(warp));
            if warp {
                g.pass_all();
            }
            assert_eq!(
                g.st.object(sentry).counters_of(PlusOne),
                if warp { 2 } else { 0 }
            );
            g.pass_all();
            assert_eq!(g.st.turn.active, B);
            assert!(!g.st.void_this_turn);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_608_2h_the_branch_changes_during_resolution_only_after_a_nonland_left() {
    for (name, enabled) in [(CAT, true), ("Test Window Tree", false)] {
        let mut sc = scene();
        let card = sc.card(C, Battlefield, name);
        let mut s = Script::new(sc.build());
        s.cast("Test Glass Gift")
            .pay()
            .cast("Test Glass Return")
            .target_object(card)
            .pay()
            .pass_all();
        assert_eq!(s.st.void_this_turn, enabled);
        s.pass_all();
        assert_eq!(s.st.player(A).life, if enabled { 45 } else { 42 });
    }
}

#[test]
fn cr_603_6c_a_permanent_leaving_with_its_owner_also_counts() {
    for (name, enabled) in [(CAT, true), ("Test Window Tree", false)] {
        let mut sc = scene();
        sc.card(C, Battlefield, name);
        let mut s = Script::new(sc.build());
        s.cast("Test Glass End").target_player(C).pay().pass_all();
        assert!(!s.st.in_game(C));
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.void_this_turn, enabled);
    }
}

#[test]
fn malformed_branches_remain_unsupported() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for bad in ["Void.0", "Void.3.X", "Void.2.1.0", "VoidOther.1.0"] {
        assert!(
            !forge_test_blockers(&WATCH.replace("Void.1.0", bad)).is_empty(),
            "{bad}"
        );
    }
}
#[test]
fn phasing_out_is_not_a_departure_but_a_token_returned_to_hand_counts() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Glass Blur", "Test Glass Shard"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Glass Blur").target(SENTRY).pay().pass_all();
    assert!(!s.st.void_this_turn);
    s.cast("Test Glass Shard").pay().pass_all();
    assert!(!s.st.void_this_turn);
    s.cast("Test Glass Return")
        .target("Test Glass Piece")
        .pay()
        .pass_all();
    assert!(s.st.void_this_turn);
}

#[test]
fn cr_614_15_draw_before_the_selected_players_lose_life() {
    for enabled in [false, true] {
        let mut sc = scene();
        let lamp = sc.card(A, Hand, "Test Glass Lamp");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(lamp)).join(" ");
        assert!(words.contains("Otherwise"), "{words}");
        if enabled {
            s.cast("Test Glass Return").target(SENTRY).pay().pass_all();
        }
        s.cast("Test Glass Lamp").pay().pass_all();
        assert_eq!(s.st.zones.libraries[A.index()].len(), 7);
        assert_eq!(s.st.player(A).life, if enabled { 40 } else { 36 });
        for p in [B, C] {
            assert_eq!(s.st.player(p).life, if enabled { 36 } else { 40 });
        }
    }
}
