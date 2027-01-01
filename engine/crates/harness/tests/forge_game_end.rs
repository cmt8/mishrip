//! D-193. Invented cards. See docs/rules-notes/d193-game-end.md.
use engine_core::events::LossReason;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);

const PRIZE: &str = "Name:Test Prize\nManaCost:0\nTypes:Instant\nA:SP$ WinsGame | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Defeat\nManaCost:0\nTypes:Instant\nA:SP$ LosesGame | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const BILL: &str = "Name:Test Borrow\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 2 | SubAbility$ Bill | SpellDescription$ Text.\n\
    SVar:Bill:DB$ DelayedTrigger | Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ Collect | TriggerDescription$ At the beginning of your next upkeep, pay {1}. If you don't, you lose the game.\n\
    SVar:Collect:DB$ LosesGame | Defined$ You | UnlessCost$ 1 | UnlessPayer$ You\nOracle:Text.";

fn setup(players: u8, cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(cards, &[]),
        411,
    );
    for seat in 0..players {
        sc.library(PlayerId(seat), "Forest", 20);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn losses(s: &Script) -> Vec<PlayerId> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::PlayerLost {
                player,
                reason: LossReason::Effect,
            } => Some(*player),
            _ => None,
        })
        .collect()
}

#[test]
fn cr_104_1_a_win_ends_resolution_before_later_instructions_or_state_based_actions() {
    let race = "Name:Test Race\nManaCost:0\nTypes:Instant\n\
        A:SP$ LoseLife | LifeAmount$ 3 | SubAbility$ Win | SpellDescription$ Text.\n\
        SVar:Win:DB$ WinsGame | Defined$ You | SubAbility$ Next\n\
        SVar:Next:DB$ GainLife | LifeAmount$ 8\nOracle:Text.";
    for n in [2, 4] {
        let mut sc = setup(n, &[race]);
        sc.life(A, 3);
        sc.card(A, Zone::Hand, "Test Race");
        let mut s = Script::new(sc.build());
        s.cast("Test Race").pay().pass_all();
        assert!(s.next.is_none());
        assert_eq!(s.st.player(A).life, 0);
        assert_eq!(s.st.result.as_ref().unwrap().winner, Some(A));
        assert_eq!(
            s.count(|e| matches!(e, Event::PlayerLost { .. } | Event::Resolved { .. })),
            0
        );
        assert_eq!(s.events.last(), Some(&Event::GameOver { winner: Some(A) }));
    }
}

#[test]
fn cr_608_2b_a_departed_player_can_no_longer_be_the_targeted_winner() {
    for departed in [false, true] {
        let mut sc = setup(3, &[LOSS, PRIZE]);
        sc.cards(A, Zone::Hand, &["Test Defeat", "Test Prize"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Prize").target_player(C).pay();
        if departed {
            s.cast("Test Defeat").target_player(C).pay().pass_all();
            assert_eq!(losses(&s), [C]);
            assert_eq!(s.st.stack.len(), 1);
        }
        s.pass_all();
        if departed {
            assert!(s.st.stack.is_empty() && s.st.result.is_none());
            assert!(!s.st.in_game(C));
        } else {
            assert_eq!(s.st.result.as_ref().unwrap().winner, Some(C));
            assert!(losses(&s).is_empty());
        }
    }
}

#[test]
fn cr_104_4a_simultaneous_losses_can_draw_or_leave_a_single_winner() {
    for (who, winner) in [("Player", None), ("Opponent", Some(A))] {
        let mass = LOSS.replace("ValidTgts$ Player", &format!("Defined$ {who}"));
        let mut sc = setup(3, &[&mass]);
        sc.card(A, Zone::Hand, "Test Defeat");
        let mut s = Script::new(sc.build());
        s.cast("Test Defeat").pay().pass_all();
        assert_eq!(
            losses(&s),
            if winner.is_some() {
                vec![B, C]
            } else {
                vec![A, B, C]
            }
        );
        assert_eq!(s.st.result.as_ref().unwrap().winner, winner);
        assert_eq!(s.count(|e| matches!(e, Event::GameOver { .. })), 1);
    }
}

#[test]
fn cr_608_2m_a_departing_controllers_spell_finishes_resolving() {
    let mass = "Name:Test Reckoning\nManaCost:0\nTypes:Instant\n\
        A:SP$ LosesGame | Defined$ Player.lifeEQ7 | SubAbility$ Later | SpellDescription$ Text.\n\
        SVar:Later:DB$ GainLife | LifeAmount$ 2 | Defined$ Player\nOracle:Text.";
    let mut sc = setup(4, &[mass]);
    sc.card(A, Zone::Hand, "Test Reckoning");
    sc.life(A, 7);
    sc.life(C, 7);
    sc.life(B, 6);
    sc.life(D, 8);
    let mut s = Script::new(sc.build());
    s.cast("Test Reckoning").pay().pass_all();
    assert_eq!(losses(&s), [A, C]);
    assert_eq!(s.st.player(B).life, 8);
    assert_eq!(s.st.player(D).life, 10);
    assert_eq!(s.who(), B);
    assert!(s.st.stack.is_empty() && s.st.result.is_none());
}

#[test]
fn cr_603_7_a_delayed_payment_comes_due_on_the_correct_upkeep() {
    for (pay, floating) in [(false, false), (true, false), (true, true)] {
        let mut sc = setup(2, &[BILL]);
        sc.card(A, Zone::Hand, "Test Borrow");
        sc.card(A, Zone::Battlefield, "Island");
        let mut s = Script::new(sc.build());
        s.cast("Test Borrow").pay().pass_all();
        assert_eq!(s.st.player(A).life, 42);
        for _ in 0..90 {
            if s.st.turn.step == Step::Upkeep && s.st.turn.active == A {
                break;
            }
            assert_eq!(s.kind(), ChoiceKind::Priority);
            s.pass();
        }
        assert_eq!(s.st.stack.len(), 1);
        let mut s = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        if floating {
            s.tap("Island", engine_core::mana::ManaType::Blue);
        }
        s.pass_all();
        if floating {
            // CR 118.3c. No option to withhold already available mana.
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.player(A).mana_pool.total(), 0);
        } else {
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            assert_eq!(s.who(), A);
            let answer = if pay {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            };
            s.pick("payment decision", |_, o| *o == answer).pay();
        }
        if pay {
            assert!(s.st.result.is_none() && s.st.delayed.is_empty());
        } else {
            assert_eq!(s.st.result.as_ref().unwrap().winner, Some(B));
            assert_eq!(losses(&s), [A]);
        }
    }
}

#[test]
fn cr_608_2a_a_win_checks_its_intervening_condition_again_on_resolution() {
    let prize = "Name:Test Collection\nManaCost:0\nTypes:Enchantment\n\
        T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | IsPresent$ Artifact.YouCtrl | PresentCompare$ GE1 | Execute$ Win | TriggerDescription$ Text.\n\
        SVar:Win:DB$ WinsGame | Defined$ You\nOracle:Text.";
    let crown = "Name:Test Crown\nManaCost:0\nTypes:Artifact\nOracle:Text.";
    let break_it = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
    for remove in [false, true] {
        let mut sc = setup(2, &[prize, crown, break_it]);
        sc.card(A, Zone::Battlefield, "Test Collection");
        sc.card(A, Zone::Battlefield, "Test Crown");
        sc.card(A, Zone::Hand, "Test Break");
        sc.turn(B, Step::End);
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(s.st.stack.len(), 1);
        if remove {
            s.cast("Test Break").target("Test Crown").pay().pass_all();
        }
        s.pass_all();
        if remove {
            assert!(s.st.result.is_none() && s.st.stack.is_empty());
        } else {
            assert_eq!(s.st.result.as_ref().unwrap().winner, Some(A));
        }
    }
}

#[test]
fn refuse_nonplayer_targets_ambiguous_wins_and_unsupported_continuations() {
    for bad in [
        BILL.replace("pay {1}", "pay {2}"),
        BILL.replace("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        BILL.replace(
            "UnlessPayer$ You",
            "UnlessPayer$ You | ConditionPlayerTurn$ True",
        ),
        BILL.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        BILL.replace("Phase$ Upkeep", "Phase$ End of Turn"),
        PRIZE.replace("ValidTgts$ Player", "Defined$ Player"),
        PRIZE.replace("ValidTgts$ Player", "Defined$ Opponent"),
        PRIZE.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        PRIZE.replace("ValidTgts$ Player", "ValidTgts$ Player | TargetMax$ 2"),
        LOSS.replace("ValidTgts$ Player", "ValidTgts$ Card"),
        LOSS.replace("ValidTgts$ Player", "Defined$ TriggeredTarget"),
        LOSS.replace("ValidTgts$ Player", "Defined$ Player.lifeEQX"),
        LOSS.replace(
            "ValidTgts$ Player",
            "Defined$ Player.lifeEQ7 | ValidTgts$ Player",
        ),
        LOSS.replace("ValidTgts$ Player", "Defined$ You | SubAbility$ Then")
            .replace("Oracle:", "SVar:Then:DB$ Scry | ScryNum$ 1\nOracle:"),
        LOSS.replace("ValidTgts$ Player", "Defined$ You | Unrecognized$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn counter_check_occurs_after_the_removal_instruction() {
    let clock = "Name:Test Watch\nManaCost:0\nTypes:Artifact\n\
        T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Tick | TriggerDescription$ Text.\n\
        SVar:Tick:DB$ RemoveCounter | Defined$ Self | CounterType$ CHARGE | CounterNum$ 1 | SubAbility$ Done\n\
        SVar:Done:DB$ LosesGame | Defined$ You | ConditionDefined$ Self | ConditionPresent$ Card.counters_EQ0_CHARGE\nOracle:Text.";
    for n in [1, 2] {
        let mut sc = setup(2, &[clock]);
        let id = sc.card(A, Zone::Battlefield, "Test Watch");
        let charge =
            card_model::CounterKind::Named(card_model::CounterName::new("charge").unwrap());
        sc.counters(id, charge, n);
        sc.turn(B, Step::End);
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        if n == 1 {
            assert_eq!(losses(&s), [A]);
        } else {
            assert!(s.st.result.is_none());
        }
    }
}

#[test]
fn damage_names_the_losing_player_and_the_trigger_can_be_answered() {
    let bell = "Name:Test Bell\nManaCost:0\nTypes:Artifact\n\
        A:AB$ DealDamage | Cost$ T | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\n\
        T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | Execute$ Defeat | TriggerDescription$ Text.\n\
        SVar:Defeat:DB$ LosesGame | Defined$ TriggeredTarget\nOracle:Text.";
    let mut sc = setup(3, &[bell]);
    sc.card(A, Zone::Battlefield, "Test Bell");
    let mut s = Script::new(sc.build());
    s.activate("Test Bell").target_player(C).pay().pass_all();
    assert_eq!(s.st.player(C).life, 39);
    assert!(s.st.in_game(C));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(losses(&s), [C]);
    assert_eq!(s.st.players_in_game(), 2);
}
