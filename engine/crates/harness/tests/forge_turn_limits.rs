//! D-173. Whose turn matters and when. Invented scripts and games.
//! See docs/rules-notes/d173-turn-limits.md.

use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const GIFT: &str = "Name:Test Present\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Apprentice\nManaCost:1\nTypes:Creature Human\nPT:1/3\n\
    T:Mode$ SpellCast | ValidActivatingPlayer$ You | OpponentTurn$ True | ActivatorThisTurnCast$ EQ1 | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
    SVar:Mark:DB$ PutCounter | CounterType$ P1P1\nOracle:Text.";
const SHIELD: &str = "Name:Test Bubble\nManaCost:2\nTypes:Enchantment\n\
    R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ You | Prevent$ True | PlayerTurn$ True | Description$ Text.\nOracle:Text.";
const BRANCH: &str = "Name:Test Forecast\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 1 | ConditionPlayerTurn$ True | SubAbility$ Away | SpellDescription$ Text.\n\
    SVar:Away:DB$ GainLife | LifeAmount$ 2 | ConditionPlayerTurn$ False | SubAbility$ More\n\
    SVar:More:DB$ GainLife | LifeAmount$ 4 | ConditionOpponentTurn$ True | ConditionPresent$ Artifact.YouCtrl | SubAbility$ End\n\
    SVar:End:DB$ GainLife | LifeAmount$ 8\nOracle:Text.";

fn activation(limit: &str) -> String {
    format!(
        "Name:Test Hourglass\nManaCost:1\nTypes:Artifact\n\
        A:AB$ GainLife | Cost$ 1 | LifeAmount$ 2 | {limit} | ActivationLimit$ 1 | SpellDescription$ Text.\nOracle:Text."
    )
}

fn scenario(cards: &[&str], active: PlayerId) -> Scenario {
    let mut cards = cards.to_vec();
    cards.push(GIFT);
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&cards, &[]),
        173,
    );
    sc.turn(active, Step::PostcombatMain);
    sc
}

fn priority(s: &mut Script, player: PlayerId) {
    for _ in 0..3 {
        if s.who() == player {
            return;
        }
        s.pass();
    }
    panic!("player never got priority");
}

fn can_activate(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}

// CR 602.5. Your turn can include another spell on the stack.
// Additional restrictions, like the per-turn limit, apply as usual.
#[test]
fn restricted_activation_at_instant_speed() {
    for (when, yours) in [("PlayerTurn$ True", true), ("OpponentTurn$ True", false)] {
        for active in [P0, P1, P2] {
            let mut sc = scenario(&[&activation(when)], active);
            let source = sc.card(P1, Zone::Battlefield, "Test Hourglass");
            sc.cards(P1, Zone::Battlefield, &["Forest"; 2]);
            sc.card(P1, Zone::Hand, "Test Present");
            let mut s = Script::new(sc.build());
            assert!(
                rules_text(s.st.card_def(source))
                    .join(" ")
                    .contains("Activate only during")
            );
            priority(&mut s, P1);
            s.cast("Test Present");
            let allowed = (active == P1) == yours;
            assert_eq!(can_activate(&s, source), allowed);
            if allowed {
                s.activate("Test Hourglass").pay().pass_all();
                priority(&mut s, P1);
                assert!(!can_activate(&s, source));
                assert_eq!(s.st.stack.len(), 1);
                assert_eq!(s.st.player(P1).life, 22);
            }
        }
    }
}

// CR 603.2. A spell cast on each opponent's turn means the
// opponent is active, not necessarily casting the spell.
#[test]
fn first_spell_on_each_opponents_turn() {
    for active in [P0, P1, P2] {
        let mut sc = scenario(&[WATCH], active);
        let id = sc.card(P1, Zone::Battlefield, "Test Apprentice");
        sc.cards(P1, Zone::Hand, &["Test Present"; 2]);
        let mut s = Script::new(sc.build());
        for n in 1..=2 {
            priority(&mut s, P1);
            s.cast("Test Present").pass_all();
            if n == 1 && active != P1 {
                s.pass_all();
            }
            assert!(s.st.stack.is_empty());
            assert_eq!(
                s.st.object(id).counters_of(CounterKind::PlusOne),
                u32::from(active != P1)
            );
        }
    }
}

// CR 603.2c, 603.10a. The turn restriction belongs to just the
// first alternative of a single trigger. The death always counts.
#[test]
fn only_one_of_two_trigger_events_has_a_turn_limit() {
    let card = "Name:Test Lookout\nManaCost:1\nTypes:Creature Human\nPT:2/2\n\
        T:Mode$ SpellCast | ValidActivatingPlayer$ Opponent | TriggerZones$ Battlefield | PlayerTurn$ True | Execute$ Gift | TriggerDescription$ Text.\n\
        T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Gift | Secondary$ True | TriggerDescription$ Text.\n\
        SVar:Gift:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
    let remove = "Name:Test Vanish\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    for active in [P0, P1, P2] {
        let mut sc = scenario(&[card, remove], active);
        let spy = sc.card(P0, Zone::Battlefield, "Test Lookout");
        sc.card(P1, Zone::Hand, "Test Vanish");
        let mut s = Script::new(sc.build());
        priority(&mut s, P1);
        s.cast("Test Vanish").target_object(spy);
        let n = 1 + usize::from(active == P0);
        assert_eq!(s.st.stack.len(), n);
        for _ in 0..=n {
            s.pass_all();
        }
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source,..} if *source==spy)),
            n
        );
        assert_eq!(s.st.player(P0).life, 20 + 3 * n as i32);
        assert!(s.st.stack.is_empty());
    }
}

// CR 608.2c. Only the conditional instruction is skipped. A second
// test on the same instruction must pass as well.
#[test]
fn turn_tests_apply_to_a_single_instruction() {
    for active in [P0, P1] {
        for artifact in [true, false] {
            let mut sc = scenario(&[BRANCH, &activation("PlayerTurn$ True")], active);
            if artifact {
                sc.card(P1, Zone::Battlefield, "Test Hourglass");
            }
            sc.card(P1, Zone::Hand, "Test Forecast");
            let mut s = Script::new(sc.build());
            priority(&mut s, P1);
            s.cast("Test Forecast").pass_all();
            let bonus = if active == P1 {
                1
            } else if artifact {
                6
            } else {
                2
            };
            assert_eq!(s.st.player(P1).life, 28 + bonus);
        }
    }
}

// CR 800.4j. Once the active player leaves, the turn continues
// without anyone active. It still isn't the surviving player's turn.
#[test]
fn a_departed_active_player_is_not_an_active_opponent() {
    let quit = "Name:Test Depart\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 99 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(
        &[quit, WATCH, BRANCH, &activation("OpponentTurn$ True")],
        P0,
    );
    let glass = sc.card(P1, Zone::Battlefield, "Test Hourglass");
    let watch = sc.card(P1, Zone::Battlefield, "Test Apprentice");
    sc.card(P1, Zone::Battlefield, "Forest");
    sc.card(P1, Zone::Hand, "Test Forecast");
    sc.card(P0, Zone::Hand, "Test Depart");
    let mut s = Script::new(sc.build());
    s.cast("Test Depart").pass_all();
    assert!(!s.st.in_game(P0));
    assert_eq!(s.who(), P1);
    assert!(!can_activate(&s, glass));
    s.cast("Test Forecast").pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(P1).life, 30);
    assert_eq!(s.st.object(watch).counters_of(CounterKind::PlusOne), 0);
}

#[test]
fn damage_prevention_is_active_only_on_the_controllers_turn() {
    let burn = "Name:Test Cinders\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
    for active in [P0, P1, P2] {
        let mut sc = scenario(&[SHIELD, burn], active);
        sc.card(P1, Zone::Battlefield, "Test Bubble");
        sc.card(P0, Zone::Hand, "Test Cinders");
        let mut s = Script::new(sc.build());
        priority(&mut s, P0);
        s.cast("Test Cinders").target_player(P1).pass_all();
        assert_eq!(s.st.player(P1).life, if active == P1 { 20 } else { 17 });
        assert_eq!(
            s.count(|e| matches!(e, Event::DamagePrevented { amount: 3, .. })),
            usize::from(active == P1)
        );
    }
}

#[test]
fn entering_tapped_unless_its_your_turn() {
    let crab = "Name:Test Skitter\nManaCost:0\nTypes:Creature Crab\nPT:1/2\nK:Flash\n\
        K:ETBReplacement:Other:Enter\n\
        SVar:Enter:DB$ Tap | Defined$ Self | ETB$ True | ConditionPlayerTurn$ False\nOracle:Text.";
    for active in [P0, P1] {
        let mut sc = scenario(&[crab], active);
        sc.card(P1, Zone::Hand, "Test Skitter");
        let mut s = Script::new(sc.build());
        priority(&mut s, P1);
        s.cast("Test Skitter").pass_all();
        let id = s.find(P1, Zone::Battlefield, "Test Skitter").unwrap();
        assert_eq!(s.st.object(id).tapped, active != P1);
    }
}

#[test]
fn activation_from_hand_respects_turn_and_per_object_limit() {
    let script = activation("PlayerTurn$ True | ActivationZone$ Hand");
    for active in [P0, P1, P2] {
        let mut sc = scenario(&[&script], active);
        let first = sc.card(P1, Zone::Hand, "Test Hourglass");
        let second = sc.card(P1, Zone::Hand, "Test Hourglass");
        sc.cards(P1, Zone::Battlefield, &["Forest"; 2]);
        let mut s = Script::new(sc.build());
        priority(&mut s, P1);
        assert_eq!(can_activate(&s, first), active == P1);
        if active == P1 {
            s.pick(
                "activate the first copy",
                |_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == first),
            )
            .pay()
            .pass_all();
            priority(&mut s, P1);
            assert_eq!(s.st.player(P1).life, 22);
            assert!(!can_activate(&s, first));
            assert!(can_activate(&s, second));
        }
    }
}

#[test]
fn malformed_or_unimplemented_turn_fields_still_block() {
    for bad in [
        activation("PlayerTurn$ False"),
        activation("PlayerTurn$ True | OpponentTurn$ True"),
        activation("PlayerTurn$ True | SorcerySpeed$ True"),
        activation("PlayerTurn$ True | ActivationPhases$ Unknown"),
        activation("PlayerTurn$ True | ActivationZone$ Unknown"),
        WATCH.replace(
            "OpponentTurn$ True",
            "OpponentTurn$ True | PlayerTurn$ True",
        ),
        WATCH.replace("OpponentTurn$ True", "OpponentTurn$ Maybe"),
        WATCH.replace(
            "DB$ PutCounter",
            "AB$ PutCounter | Cost$ 1 | PlayerTurn$ True",
        ),
        SHIELD.replace("PlayerTurn$ True", "PlayerTurn$ Targeted"),
        BRANCH.replace(
            "ConditionPlayerTurn$ False",
            "ConditionPlayerTurn$ False | ConditionOpponentTurn$ True",
        ),
        GIFT.replace("LifeAmount$ 1", "LifeAmount$ 1 | PlayerTurn$ Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
