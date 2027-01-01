//! D-1157. A granted trigger checks the attacked player's life twice.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BACKGROUND: &str = "Name:Test Orchard Watcher\nManaCost:1\nTypes:Legendary Enchantment Background\n\
S:Mode$ Continuous | Affected$ Creature.IsCommander+YouOwn | AddTrigger$ Watch | Description$ Text.\n\
SVar:Watch:Mode$ Attacks | ValidCard$ Card.Self | Attacked$ Player | CheckSVar$ TriggeredDefendingPlayer$LifeTotal | SVarCompare$ GECount$OppGreatestLifeTotal | Execute$ Benefit | TriggerDescription$ Text.\n\
SVar:Benefit:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const SCOUT: &str = "Name:Test Orchard Chief\nManaCost:2\nTypes:Legendary Creature Elf\nPT:2/2\nK:Haste\nOracle:Haste";
const WALKER: &str = "Name:Test Canopy Scout\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Orchard Feast\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const OUT: &str = "Name:Test Orchard Truce\nManaCost:0\nTypes:Instant\nA:SP$ RemoveFromCombat | ValidTgts$ Creature.attacking,Creature.blocking | SpellDescription$ Text.\nOracle:Text.";
fn attack(owner: PlayerId, lives: &[i32], walker: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(lives.len() as u8),
        forge_test_catalog(&[BACKGROUND, SCOUT, WALKER, GAIN, OUT], &[]),
        1157,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for (i, &life) in lives.iter().enumerate() {
        let p = PlayerId(i as u8);
        sc.library(p, "Forest", 6);
        sc.life(p, life);
    }
    sc.cards(A, Hand, &["Test Orchard Feast", "Test Orchard Truce"]);
    let bg = sc.card(owner, Battlefield, "Test Orchard Watcher");
    let scout = sc.commander(owner, Battlefield, "Test Orchard Chief");
    let pw = sc.card(B, Battlefield, "Test Canopy Scout");
    sc.counters(pw, CounterKind::LOYALTY, 4);
    let mut st = sc.build();
    st.objects.get_mut(&scout).unwrap().controller = A;
    let text = rules_text(st.card_def(bg)).join(" ");
    assert!(
        text.contains("attacks a player, if no other opponent has more life than that player"),
        "{text}"
    );
    let mut s = Script::new(st);
    s.pass_all().pick("attack", |_, o| {
        *o == if walker {
            OptionDesc::AttackPlaneswalker {
                attacker: scout,
                planeswalker: pw,
            }
        } else {
            OptionDesc::Attack {
                attacker: scout,
                defender: B,
            }
        }
    });
    (s, scout)
}
#[test]
fn opponents_of_the_trigger_controller_only_including_ties_and_duels() {
    for (owner, lives, walker, qualifies) in [
        (A, &[50, 20, 20][..], false, true),
        (A, &[50, 20][..], false, true),
        (A, &[10, 20, 21][..], false, false),
        (A, &[10, 21, 20][..], true, false),
        (C, &[50, 20, 19][..], false, true),
        (C, &[10, 20, 21][..], false, false),
    ] {
        let (mut s, _) = attack(owner, lives, walker);
        assert_eq!(
            s.st.stack.len(),
            usize::from(qualifies),
            "{owner:?} {lives:?} {walker}"
        );
        if qualifies {
            assert_eq!(s.st.stack[0].controller, A);
            s.pass_all();
            assert_eq!(s.st.player(A).life, lives[0] + 3);
        }
    }
}
#[test]
fn life_changes_in_response_can_break_the_tie() {
    for gain in [A, B, C] {
        let (mut s, _) = attack(A, &[45, 30, 30], false);
        s.cast("Test Orchard Feast")
            .target_player(gain)
            .pay()
            .pass_all();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut replay] {
            t.pass_all();
            assert_eq!(
                t.st.player(A).life,
                if gain == C {
                    45
                } else if gain == A {
                    52
                } else {
                    48
                }
            );
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn leaving_combat_does_not_change_the_player_identified_by_the_event() {
    let (mut s, scout) = attack(A, &[45, 30, 30], false);
    s.cast("Test Orchard Truce")
        .target_object(scout)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 48);
}
#[test]
fn reject_nonplayer_attacks_declaration_only_checks_and_other_comparisons() {
    for invalid in [
        BACKGROUND.replace("Attacked$ Player", "Attacked$ Planeswalker"),
        BACKGROUND.replace("GECount$OppGreatest", "GTCount$OppGreatest"),
        BACKGROUND.replace("OppGreatest", "Greatest"),
        BACKGROUND.replace(
            "Attacked$ Player",
            "Attacked$ Player | NoResolvingCheck$ True",
        ),
        BACKGROUND.replace("ValidCard$ Card.Self", "ValidCard$ Creature"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
