//! D-243. CR 603.4, 701.27g, 800.4i. See docs/rules-notes/d243-spells-last-turn.md.
//! Original scripts. The last-turn conditions work independently of card type.

use engine_core::client::Seat;
use engine_core::testing::Scenario;
use engine_core::turn::{PreviousCasts, Step};
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, PlayerId, seat_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const STONE: &str = "Name:Test Quiet Stone\nManaCost:1\nTypes:Artifact\n\
    A:AB$ SetState | Cost$ T | Defined$ Self | Mode$ Transform | SpellDescription$ Transform CARDNAME.\n\
    T:Mode$ Phase | Phase$ Upkeep | WerewolfTransformCondition$ True | TriggerZones$ Battlefield | Execute$ Flip | TriggerDescription$ Text.\n\
    SVar:Flip:DB$ SetState | Defined$ Self | Mode$ Transform\n\
    AlternateMode:DoubleFaced\nOracle:{T}: Transform Test Quiet Stone.\\nAt the beginning of each upkeep, if no spells were cast last turn, transform Test Quiet Stone.\n\nALTERNATE\n\n\
    Name:Test Loud Stone\nManaCost:no cost\nTypes:Artifact\n\
    T:Mode$ Phase | Phase$ Upkeep | WerewolfUntransformCondition$ True | TriggerZones$ Battlefield | Execute$ Flip | TriggerDescription$ Text.\n\
    SVar:Flip:DB$ SetState | Defined$ Self | Mode$ Transform\n\
    Oracle:At the beginning of each upkeep, if a player cast two or more spells last turn, transform Test Loud Stone.";
const SPELL: &str = "Name:Test Chirp\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | Defined$ You | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Broken Bell\nManaCost:1\nTypes:Artifact\n\
    T:Mode$ Phase | Phase$ Upkeep | WerewolfUntransformCondition$ True | TriggerZones$ Battlefield | Execute$ Gone | TriggerDescription$ Text.\n\
    SVar:Gone:DB$ Sacrifice\nOracle:At the beginning of each upkeep, if a player cast two or more spells last turn, sacrifice Test Broken Bell.";

fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![STONE, SPELL, WATCH];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &[]),
        243,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 16);
        sc.cards(p, Zone::Hand, &["Test Chirp"; 2]);
    }
    sc.turn(A, Step::End);
    sc
}

fn next(s: &mut Script) -> PreviousCasts {
    let old = s.st.turn.turn_number;
    for _ in 0..128 {
        if s.st.turn.turn_number != old {
            assert_eq!(s.st.turn.step, Step::Upkeep);
            let casts = s.st.turn.previous_casts.unwrap();
            assert_eq!(
                seat_view(&s.st, Seat::Spectator).previous_casts,
                Some(casts)
            );
            return casts;
        }
        s.pass();
    }
    panic!("no next upkeep")
}

fn back(mut sc: Scenario) -> (Script, ObjectId) {
    let obj = sc.card(A, Zone::Battlefield, "Test Quiet Stone");
    let mut s = Script::new(sc.build());
    s.activate("Test Quiet Stone").pass_all();
    assert_eq!(s.st.object(obj).face, 1);
    (s, obj)
}

fn chirp(s: &mut Script, player: PlayerId) {
    for _ in 0..3 {
        if s.who() == player {
            s.cast("Test Chirp").pay().pass_all();
            return;
        }
        s.pass();
    }
    panic!("missing priority")
}

#[test]
fn a_spell_during_upkeep_cannot_change_the_previous_turn() {
    for any_cast in [true, false] {
        let mut sc = scenario(&[]);
        let id = sc.card(A, Zone::Battlefield, "Test Quiet Stone");
        let mut s = Script::new(sc.build());
        assert!(s.st.turn.previous_casts.is_none());
        if any_cast {
            chirp(&mut s, C);
        }
        let casts = next(&mut s);
        assert_eq!(casts.active_player, 0);
        assert_eq!(casts.most_by_one_player, u32::from(any_cast));
        assert_eq!(s.st.stack.len(), usize::from(!any_cast));
        if !any_cast {
            let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
            chirp(&mut s, B);
            chirp(&mut s, B);
            s.pass_all();
            assert_eq!(s.st.object(id).face, 1);
            assert_eq!(next(&mut s).active_player, 2);
            s.pass_all();
            assert_eq!(s.st.object(id).face, 0);
        }
    }
}

#[test]
fn two_spells_by_one_opponent_differ_from_one_by_each() {
    for one_player in [true, false] {
        let (mut s, id) = back(scenario(&[]));
        chirp(&mut s, B);
        chirp(&mut s, if one_player { B } else { C });
        let casts = next(&mut s);
        assert_eq!(casts.active_player, 0);
        assert_eq!(casts.most_by_one_player, if one_player { 2 } else { 1 });
        assert_eq!(s.st.stack.len(), usize::from(one_player));
        if one_player {
            s.pass_all();
        }
        assert_eq!(s.st.object(id).face, u8::from(!one_player));
    }
}

#[test]
fn transforming_in_response_prevents_a_second_transformation() {
    let mut sc = scenario(&[]);
    let obj = sc.card(A, Zone::Battlefield, "Test Quiet Stone");
    let mut s = Script::new(sc.build());
    next(&mut s);
    s.pass().pass();
    assert_eq!(s.who(), A);
    s.activate("Test Quiet Stone").pass_all();
    assert_eq!(s.st.object(obj).face, 1);
    s.pass_all();
    assert_eq!(s.st.object(obj).face, 1);
    assert!(s.st.stack.is_empty());
}

#[test]
fn an_extra_turn_follows_the_turn_that_cast_the_spells() {
    let extra = "Name:Test Replay\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[extra]);
    sc.card(A, Zone::Hand, "Test Replay");
    let (mut s, id) = back(sc);
    chirp(&mut s, A);
    s.cast("Test Replay").pay().pass_all();
    assert_eq!(next(&mut s).active_player, 2);
    assert_eq!(s.st.turn.active, A);
    s.pass_all();
    assert_eq!(s.st.object(id).face, 0);
    assert_eq!(next(&mut s).most_by_one_player, 0);
    assert_eq!(s.st.turn.active, B);
    s.pass_all();
    assert_eq!(s.st.object(id).face, 1);
}

#[test]
fn a_copy_is_not_a_cast_but_a_countered_spell_is() {
    let copy = "Name:Test Chorus\nManaCost:0\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
    let negate = "Name:Test Quieting Chirp\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
    for copied in [true, false] {
        let mut sc = scenario(&[copy, negate]);
        sc.card(A, Zone::Battlefield, "Test Chorus");
        sc.card(A, Zone::Hand, "Test Quieting Chirp");
        let (mut s, id) = back(sc);
        s.cast("Test Chirp").pay();
        let spell = s.st.stack[0].id;
        if copied {
            s.activate("Test Chorus")
                .target_object(spell)
                .pass_all()
                .pass_all()
                .pass_all();
        } else {
            s.cast("Test Quieting Chirp")
                .target_object(spell)
                .pay()
                .pass_all();
        }
        assert_eq!(next(&mut s).active_player, if copied { 1 } else { 2 });
        assert_eq!(s.st.stack.len(), usize::from(!copied));
        if !copied {
            s.pass_all();
        }
        assert_eq!(s.st.object(id).face, u8::from(copied));
    }
}

#[test]
fn actions_of_a_departed_player_still_count_for_the_sacrifice() {
    let quit = "Name:Test Hush\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 99 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[quit]);
    sc.card(B, Zone::Battlefield, "Test Broken Bell");
    sc.card(A, Zone::Hand, "Test Hush");
    let mut s = Script::new(sc.build());
    chirp(&mut s, A);
    s.cast("Test Hush").pay().pass_all();
    assert!(!s.st.in_game(A));
    assert_eq!(next(&mut s).active_player, 2);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(B, Zone::Graveyard, "Test Broken Bell").is_some());
}

#[test]
fn malformed_and_combined_conditions_stay_blocked() {
    let field = "WerewolfUntransformCondition$ True";
    for bad in [
        "WerewolfUntransformCondition$ False",
        "WerewolfUntransformCondition$ 1",
        "WerewolfTransformCondition$ True | WerewolfUntransformCondition$ True",
        "WerewolfTransformCondition$ True | Metalcraft$ True",
    ] {
        assert!(
            !forge_test_blockers(&WATCH.replace(field, bad)).is_empty(),
            "{bad}"
        );
    }
    assert!(!forge_test_blockers(&WATCH.replace("Phase$ Upkeep", "Phase$ End of Turn")).is_empty());
}
