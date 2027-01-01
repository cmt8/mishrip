//! D-454. See docs/rules-notes/d454-graveyard-owner.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, player_view,
    testing::Scenario,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Pale Owl\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | TriggerZones$ Battlefield | IsPresent$ Card.Self+counters_GE2_CHARGE | Execute$ Loss | OptionalDecider$ You | TriggerDescription$ Whenever a card is put into an opponent's graveyard from anywhere, if CARDNAME has two or more charge counters on it, you may have that player lose 3 life. If you do, you gain 1 life.\n\
 SVar:Loss:DB$ LoseLife | Defined$ TriggeredCardOwner | LifeAmount$ 3 | SubAbility$ Gain\n\
 SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ 1\n\
 Oracle:Whenever a card is put into an opponent's graveyard from anywhere, if this artifact has two or more charge counters on it, you may have that player lose 3 life. If you do, you gain 1 life.";
const MILL: &str = "Name:Test Pale Mist\nManaCost:0\nTypes:Instant\nA:SP$ Mill | NumCards$ 1 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Pale Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COUNTERS: &str = "Name:Test Pale Pluck\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Permanent | CounterType$ CHARGE | CounterNum$ All | SpellDescription$ Text.\nOracle:Text.";
const DESTROY: &str = "Name:Test Pale Ash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Pale Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Pale Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";

fn scene(counters: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, MILL, REMOVE, COUNTERS, DESTROY, TAKE, FOX], &[]),
        454,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    let owl = sc.card(A, Battlefield, "Test Pale Owl");
    sc.counters(owl, CounterKind::CHARGE, counters);
    sc.cards(
        A,
        Hand,
        &[
            "Test Pale Mist",
            "Test Pale Wind",
            "Test Pale Pluck",
            "Test Pale Ash",
        ],
    );
    sc
}

fn mill(counters: u32, who: PlayerId) -> Script {
    let mut s = Script::new(scene(counters).build());
    s.cast("Test Pale Mist").target_player(who).pay().pass_all();
    s
}

#[test]
fn the_owner_is_remembered_after_the_card_leaves_and_the_controller_chooses() {
    for accept in [false, true] {
        let mut s = mill(2, C);
        let owl = s.find(A, Battlefield, "Test Pale Owl").unwrap();
        let text = rules_text(s.st.card_def(owl)).join(" ");
        assert!(
            text.contains("you may have that player lose 3 life. If you do,"),
            "{text}"
        );
        assert_eq!(s.st.stack.len(), 1);
        let card = s.find(C, Graveyard, "Forest").unwrap();
        s.cast("Test Pale Wind")
            .target_object(card)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, A));
        assert!(player_view(&s.st, C).decision.is_none());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let option = if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            };
            g.pick("loss", |_, o| *o == option);
            assert_eq!(g.st.player(C).life, if accept { 37 } else { 40 });
            assert_eq!(g.st.player(B).life, 40);
            assert_eq!(g.st.player(A).life, if accept { 41 } else { 40 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn use_ownership_after_death_even_when_another_opponent_controlled_the_permanent() {
    let mut sc = scene(2);
    let fox = sc.card(B, Battlefield, "Test Pale Fox");
    sc.card(C, Hand, "Test Pale Loan");
    let mut s = Script::new(sc.build());
    s.pass()
        .pass()
        .cast("Test Pale Loan")
        .target_object(fox)
        .pay()
        .pass_all();
    assert_eq!(engine_core::layers::controller_of(&s.st, fox), C);
    // First handle the spell that went to C's graveyard.
    s.pass_all().pick("no", |_, o| *o == OptionDesc::Decline);
    s.cast("Test Pale Ash")
        .target_object(fox)
        .pay()
        .pass_all()
        .pass_all();
    s.pick("yes", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.st.player(C).life, 40);
}

#[test]
fn source_counters_matter_twice_and_use_last_known_information_after_departure() {
    assert!(mill(1, B).st.stack.is_empty());
    assert!(mill(2, A).st.stack.is_empty());
    for leave in [false, true] {
        let mut s = mill(2, B);
        assert_eq!(s.st.stack.len(), 1);
        s.cast(if leave {
            "Test Pale Ash"
        } else {
            "Test Pale Pluck"
        })
        .target("Test Pale Owl")
        .pay()
        .pass_all()
        .pass_all();
        if leave {
            s.pick("yes", |_, o| *o == OptionDesc::Accept);
        }
        assert_eq!(s.st.player(B).life, if leave { 37 } else { 40 });
        assert_eq!(s.st.player(A).life, if leave { 41 } else { 40 });
    }
}

#[test]
fn an_absent_player_cannot_supply_the_optional_action() {
    let mut s = mill(2, B);
    engine_core::actions::execute(
        &mut s.st,
        engine_core::actions::GameAction::LoseGame {
            player: B,
            reason: engine_core::events::LossReason::Effect,
        },
    );
    engine_core::actions::execute(
        &mut s.st,
        engine_core::actions::GameAction::LeaveGame { player: B },
    );
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).life, 40);
}

#[test]
fn unrelated_events_and_groups_cannot_supply_one_graveyard_owner() {
    for bad in [
        WATCH.replace("Mode$ ChangesZone", "Mode$ ChangesZoneAll"),
        WATCH.replace("Destination$ Graveyard", "Destination$ Battlefield"),
        WATCH.replace("Origin$ Any", "Origin$ Battlefield"),
        WATCH.replace("TriggeredCardOwner", "TriggeredPlayer"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_temporary_effect_also_remembers_each_owner() {
    let watch = "Name:Test Pale Shroud\nManaCost:0\nTypes:Instant\n\
      A:SP$ Effect | Triggers$ Observe | SpellDescription$ Text.\n\
      SVar:Observe:Mode$ ChangesZone | Origin$ Any | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | TriggerZones$ Command | Execute$ Loss | TriggerDescription$ Text.\n\
      SVar:Loss:DB$ LoseLife | Defined$ TriggeredCardOwner | LifeAmount$ 2\n\
      Oracle:Whenever a card is put into an opponent's graveyard from anywhere this turn, that player loses 2 life.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, MILL], &[]),
        454,
    );
    sc.cards(
        A,
        Hand,
        &["Test Pale Shroud", "Test Pale Mist", "Test Pale Mist"],
    );
    for p in [B, C] {
        sc.library(p, "Island", 3);
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Pale Shroud").pay().pass_all();
    for p in [C, B] {
        s.cast("Test Pale Mist").target_player(p).pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].facts.player, Some(p));
        s.pass_all();
        assert_eq!(s.st.player(p).life, 38);
    }
    assert_eq!(s.st.player(A).life, 40);
}
