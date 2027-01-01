//! D-1727. A defender's loss asks about a past declaration.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Final Dawn";
const WIN:&str="Name:Test Final Dawn
ManaCost:0
Types:Enchantment
K:Flash
T:Mode$ LosesGame | ValidPlayer$ Player.Other+wasAttackedThisTurnBy Elf.YouCtrl | TriggerZones$ Battlefield | Execute$ Finale | TriggerDescription$ Text.
SVar:Finale:DB$ WinsGame | Defined$ You
Oracle:Text.";
const SCOUT: &str = "Name:Test Dawn Scout\nManaCost:1\nTypes:Creature Elf\nPT:1/1\nOracle:";
const WOLF: &str = "Name:Test Dawn Wolf\nManaCost:1\nTypes:Creature Wolf\nPT:1/1\nOracle:";
const MIST: &str = "Name:Test Dawn Mist\nManaCost:2\nTypes:Creature Shapeshifter\nPT:2/2\nK:Changeling\nOracle:Changeling";
const WALKER: &str = "Name:Test Dawn Guide\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Hold Breath\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 50 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Erase\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const ELF: &str = "Name:Test Wood Mask\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AddType$ Elf | Description$ Text.\nOracle:Text.";
fn setup(attacker: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WIN, SCOUT, WOLF, MIST, WALKER, LOSS, KILL, ELF], &[]),
        1727,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.cards(
        A,
        Hand,
        &[NAME, "Test Hold Breath", "Test Erase", "Test Wood Mask"],
    );
    let id = sc.card(A, Battlefield, attacker);
    (sc, id)
}
fn attack(sc: Scenario, id: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    s
}
fn lose(s: &mut Script, player: PlayerId, won: bool) {
    s.cast("Test Hold Breath")
        .target_player(player)
        .pay()
        .pass_all();
    assert!(s.st.player(player).has_lost);
    assert_eq!(
        s.count(|e| matches!(e, Event::Triggered { .. })),
        usize::from(won)
    );
    assert!(s.st.result.is_none());
    if won {
        s.pass_all();
        assert_eq!(s.st.result.as_ref().unwrap().winner, Some(A));
    }
}
#[test]
fn a_late_source_sees_a_departed_attacker_even_after_loading() {
    for attacker in ["Test Dawn Scout", "Test Dawn Mist"] {
        let (sc, id) = setup(attacker);
        let mut s = attack(sc, id);
        s.cast("Test Erase").target_object(id).pay().pass_all();
        s.cast(NAME).pay().pass_all();
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("attacked this turn by an Elf you controlled"),
            "{text}"
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            lose(g, B, true);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn only_the_directly_attacked_player_and_attacking_controller_qualify() {
    for which in 0..3 {
        let (mut sc, id) = setup("Test Dawn Scout");
        sc.card(if which == 2 { C } else { A }, Battlefield, NAME);
        let mut s = if which == 0 {
            let walker = sc.card(B, Battlefield, "Test Dawn Guide");
            sc.counters(walker, card_model::CounterKind::LOYALTY, 5);
            let mut s = Script::new(sc.build());
            s.pass_all().pick("planeswalker", |_, o| {
                *o == OptionDesc::AttackPlaneswalker {
                    attacker: id,
                    planeswalker: walker,
                }
            });
            s
        } else {
            attack(sc, id)
        };
        lose(&mut s, if which == 1 { C } else { B }, false);
    }
}
#[test]
fn gain_or_loss_of_a_type_afterwards_does_not_change_the_declaration() {
    for before in [true, false] {
        let (mut sc, id) = setup("Test Dawn Wolf");
        sc.card(A, Battlefield, NAME);
        if before {
            sc.card(A, Battlefield, "Test Wood Mask");
        }
        let mut s = attack(sc, id);
        if before {
            s.cast("Test Erase")
                .target("Test Wood Mask")
                .pay()
                .pass_all();
        } else {
            s.cast("Test Wood Mask").pay().pass_all();
        }
        lose(&mut s, B, before);
    }
}
#[test]
fn declarations_expire_at_the_next_turn() {
    let (mut sc, id) = setup("Test Dawn Scout");
    sc.card(A, Battlefield, NAME);
    let mut s = attack(sc, id);
    for _ in 0..18 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    s.pass().pass();
    lose(&mut s, B, false);
}
#[test]
fn reject_other_controller_tests_and_unknown_types() {
    for bad in ["Elf.OppCtrl", "Elf.YouCtrl+Other", "Elf", "Plains.YouCtrl"] {
        assert!(
            !forge_test_blockers(&WIN.replace("Elf.YouCtrl", bad)).is_empty(),
            "{bad}"
        );
    }
}
