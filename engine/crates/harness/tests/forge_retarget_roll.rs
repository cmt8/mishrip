//! D-1281. CR 107.1b, 115.7d, 608.2b, 706.3 and 707.10.
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Wild Twist";
const TWIST: &str = "Name:Test Wild Twist\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | TargetType$ SpellAbility.numTargets GE1 | TgtZone$ Stack | ValidTgts$ Card,Emblem | SubAbility$ Throw | SpellDescription$ Text.\n\
SVar:Throw:DB$ RollDice | Sides$ 20 | Modifier$ Bonus | ResultSubAbilities$ 1-14:Redirect,Else:Double\n\
SVar:Bonus:Count$Valid Creature.YouCtrl$GreatestCardPower\n\
SVar:Redirect:DB$ ChangeTargets | Defined$ Targeted | Optional$ True\n\
SVar:Double:DB$ ChangeTargets | Defined$ Targeted | Optional$ True | SubAbility$ Repeat\n\
SVar:Repeat:DB$ CopySpellAbility | Defined$ Targeted | Controller$ You | MayChooseTarget$ True\nOracle:Use the greatest power among creatures you control. You may choose new targets for the copy.";
const IMP: &str = "Name:Test Imp\nManaCost:0\nTypes:Creature Imp\nPT:1/1\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SHOT: &str = "Name:Test Flick\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const STILL: &str = "Name:Test Rest\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test End\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene(power: Option<i32>, seed: u64) -> Script {
    let bonus = format!(
        "Name:Test Strong Rat\nManaCost:0\nTypes:Creature Rat\nPT:{}/2\nOracle:",
        power.unwrap_or(1)
    );
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[TWIST, IMP, SHOT, STILL, DENY, &bonus], &[]),
        seed,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Battlefield, "Test Imp");
    sc.cards(A, Hand, &["Test Rest", "Test Flick", "Test End"]);
    sc.card(B, Hand, NAME);
    if power.is_some() {
        sc.card(B, Battlefield, "Test Strong Rat");
    }
    sc.turn(A, Step::PrecombatMain);
    Script::new(sc.build())
}

#[test]
fn the_resolving_player_changes_the_original_then_the_copy() {
    for ability in [false, true] {
        for retain in [false, true] {
            let mut s = scene(Some(14), 1281);
            let card = s.find(B, Hand, NAME).unwrap();
            let text = card_model::describe::rules_text(s.st.card_def(card)).join(" ");
            assert!(
                text.contains("one or more targets")
                    && text.contains("15+")
                    && !text.contains("4294967295"),
                "{text}"
            );
            if ability {
                s.activate("Test Imp");
            } else {
                s.cast("Test Flick");
            }
            s.target_player(B).pay().pass();
            let id = s.st.stack[0].id;
            s.cast(NAME).target_object(id).pay().pass_all();
            assert_eq!(s.who(), B);
            assert_eq!(
                s.kind(),
                ChoiceKind::NewTarget {
                    object: id,
                    slot: 0
                }
            );
            assert_eq!(
                s.count(|e| matches!(
                    e,
                    Event::DiceRolled {
                        player: B,
                        modifier: 14,
                        ..
                    }
                )),
                1
            );
            let first = if retain { B } else { A };
            s.target_player(first);
            assert_eq!(s.who(), B);
            assert_eq!(
                s.st.stack[0].all_targets().next(),
                Some(&Target::Player(first))
            );
            assert_eq!(
                s.count(|e| matches!(e, Event::CopiedOnStack { controller: B, .. })),
                1
            );
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.target_player(A).pass_all().pass_all();
            assert_eq!(s.st.player(A).life, if retain { 19 } else { 18 });
            assert_eq!(s.st.player(B).life, if retain { 19 } else { 20 });
            assert!(s.st.stack.is_empty());
        }
    }
}
#[test]
fn negative_power_modifies_the_natural_roll_before_the_table() {
    let mut saw = [false; 2];
    for seed in 1..=40 {
        let mut s = scene(Some(-10), seed);
        s.cast("Test Flick").target_player(B).pay().pass();
        let id = s.st.stack[0].id;
        s.cast(NAME).target_object(id).pay().pass_all();
        let face = s
            .events
            .iter()
            .find_map(|e| match e {
                Event::DiceRolled {
                    natural,
                    modifier: -10,
                    ..
                } => Some(natural[0]),
                _ => None,
            })
            .unwrap();
        let change = face > 10;
        saw[usize::from(change)] = true;
        if change {
            s.target_player(A);
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
        }
        assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 0);
        s.pass_all();
        assert_eq!(s.st.player(B).life, if change { 20 } else { 19 });
        if saw == [true; 2] {
            break;
        }
    }
    assert_eq!(saw, [true; 2]);
}
#[test]
fn no_targetless_spell_and_no_roll_when_target_leaves() {
    let mut s = scene(None, 1281);
    s.cast("Test Rest").pay().pass();
    assert!(!s.can_cast(NAME));
    s.pass();
    s.cast("Test Flick").target_player(B).pay().pass();
    let id = s.st.stack[0].id;
    s.cast(NAME).target_object(id).pay().pass();
    s.cast("Test End")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::DiceRolled { .. })), 0);
}
#[test]
fn guard_the_whole_table_and_target_shape() {
    for (k, v) in [
        ("GE1", "GE2"),
        ("1-14", "1-13"),
        ("Creature.YouCtrl", "Creature.OppCtrl"),
        ("MayChooseTarget$ True", "MayChooseTarget$ False"),
        ("Controller$ You", "Controller$ TargetedController"),
    ] {
        assert!(!forge_test_blockers(&TWIST.replace(k, v)).is_empty(), "{k}");
    }
}
