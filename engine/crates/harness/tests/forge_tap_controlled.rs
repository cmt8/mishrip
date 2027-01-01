//! D-1128. Group actions where the controller is the target.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CHARM: &str = "Name:Test Marsh Choice\nManaCost:0\nTypes:Instant\nA:SP$ Charm | Choices$ Rest,Sleep\n\
SVar:Rest:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\n\
SVar:Sleep:DB$ TapAll | ValidCards$ Creature | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Choose one.";
const RISE: &str = "Name:Test Marsh Rise\nManaCost:0\nTypes:Instant\nA:SP$ UntapAll | ValidCards$ Creature | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const TIDE: &str = "Name:Test Marsh Tide\nManaCost:0\nTypes:Creature Fish\nPT:1/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Douse | TriggerDescription$ Text.\n\
SVar:Douse:DB$ TapAll | ValidCards$ Land | ValidTgts$ Opponent\nOracle:Text.";
const WAKE: &str = "Name:Test Marsh Wake\nManaCost:0\nTypes:Instant\nA:SP$ UntapAll | ValidCards$ Land.Basic | ValidTgts$ Player | ControllerUntaps$ True | SpellDescription$ Text.\nOracle:Text.";
const SHRUB: &str = "Name:Test Marsh Shrub\nManaCost:0\nTypes:Creature Plant\nPT:1/1\nK:Shroud\nK:Flash\nOracle:Text.";
const LILY: &str = "Name:Test Marsh Lily\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Marsh Ward\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CHARM, RISE, TIDE, WAKE, SHRUB, LILY, WARD], &[]),
        1128,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Marsh Choice",
            "Test Marsh Tide",
            "Test Marsh Rise",
            "Test Marsh Wake",
        ],
    );
    sc
}
#[test]
fn target_no_creatures_then_tap_a_shrouded_responder() {
    let mut sc = scene();
    let own = sc.card(A, Battlefield, "Test Marsh Shrub");
    let other = sc.card(C, Battlefield, "Test Marsh Shrub");
    let land = sc.card(B, Battlefield, "Forest");
    sc.card(B, Hand, "Test Marsh Shrub");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Marsh Choice").unwrap())).join(" ");
    assert!(
        text.contains("Tap all creatures target player controls"),
        "{text}"
    );
    s.cast("Test Marsh Choice").mode(1).target_player(B).pay();
    s.pass().cast("Test Marsh Shrub").pay().pass_all();
    let entered = s.find(B, Battlefield, "Test Marsh Shrub").unwrap();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        assert!(game.st.object(entered).tapped);
        for id in [own, other, land] {
            assert!(!game.st.object(id).tapped);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn illegal_player_at_resolution_prevents_the_group_action() {
    let mut sc = scene();
    let shrub = sc.card(B, Battlefield, "Test Marsh Shrub");
    sc.card(B, Hand, "Test Marsh Ward");
    let mut s = Script::new(sc.build());
    s.cast("Test Marsh Choice")
        .mode(1)
        .target_player(B)
        .pay()
        .pass()
        .cast("Test Marsh Ward")
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(!s.st.object(shrub).tapped);
}
#[test]
fn opposing_lands_enter_tap_set_then_targeted_player_untaps_only_basics() {
    let mut sc = scene();
    let basic = sc.card(B, Battlefield, "Forest");
    let other = sc.card(C, Battlefield, "Island");
    let lily = sc.card(B, Battlefield, "Test Marsh Lily");
    let mut s = Script::new(sc.build());
    s.cast("Test Marsh Tide").pay().pass_all();
    assert_eq!(s.options().len(), 2);
    assert!(!s.has(|_, o| *o
        == OptionDesc::Target {
            target: Target::Player(A)
        }));
    s.target_player(B).pass_all();
    assert!(s.st.object(basic).tapped && s.st.object(lily).tapped);
    assert!(!s.st.object(other).tapped);
    s.cast("Test Marsh Wake").target_player(B).pay().pass_all();
    assert!(!s.st.object(basic).tapped);
    assert!(s.st.object(lily).tapped);
}
#[test]
fn untapping_your_own_creatures_applies_stun_once() {
    let mut sc = scene();
    let a = sc.card(A, Battlefield, "Test Marsh Shrub");
    let stunned = sc.card(A, Battlefield, "Test Marsh Shrub");
    let other = sc.card(B, Battlefield, "Test Marsh Shrub");
    for id in [a, stunned, other] {
        sc.tapped(id);
    }
    sc.counters(stunned, CounterKind::STUN, 2);
    let mut s = Script::new(sc.build());
    s.cast("Test Marsh Rise").target_player(A).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(!s.st.object(a).tapped);
    assert!(s.st.object(stunned).tapped && s.st.object(other).tapped);
    assert_eq!(s.st.object(stunned).counters_of(CounterKind::STUN), 1);
}
#[test]
fn reject_target_sets_and_unmodeled_controller_actions() {
    for bad in [
        CHARM.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        CHARM.replace("ValidTgts$ Player", "ValidTgts$ Player | TargetMax$ 2"),
        CHARM.replace("ValidTgts$ Player", "ValidTgts$ Player | Defined$ You"),
        CHARM.replace(
            "ValidTgts$ Player",
            "ValidTgts$ Player | ControllerUntaps$ True",
        ),
        WAKE.replace("ControllerUntaps$ True", "ControllerUntaps$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_second_player_target_is_checked_independently() {
    let pair = "Name:Test Marsh Calm\nManaCost:0\nTypes:Instant\n\
        A:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 3 | SubAbility$ Tide | SpellDescription$ Text.\n\
        SVar:Tide:DB$ TapAll | ValidCards$ Creature | ValidTgts$ Opponent\nOracle:Text.";
    for answer in [true, false] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[pair, SHRUB, WARD], &[]),
            1128,
        );
        sc.turn(A, Step::PrecombatMain);
        let own = sc.card(A, Battlefield, "Test Marsh Shrub");
        let other = sc.card(B, Battlefield, "Test Marsh Shrub");
        sc.card(A, Hand, "Test Marsh Calm");
        sc.card(B, Hand, "Test Marsh Ward");
        let mut s = Script::new(sc.build());
        s.cast("Test Marsh Calm")
            .target_player(A)
            .target_player(B)
            .pay();
        if answer {
            s.pass().cast("Test Marsh Ward").pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, 23);
        assert!(!s.st.object(own).tapped);
        assert_eq!(s.st.object(other).tapped, !answer);
    }
}
