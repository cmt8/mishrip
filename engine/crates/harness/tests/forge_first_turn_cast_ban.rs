//! D-1448. See docs/rules-notes/d1448-first-turn-cast-ban.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::controller_of, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Slow Bloom";
const SPELL:&str="Name:Test Slow Bloom
ManaCost:0
Types:Legendary Creature Plant
PT:4/2
S:Mode$ CantBeCast | ValidCard$ Card.Self | EffectZone$ All | Caster$ Player.Active | CheckSVar$ Days | SVarCompare$ LE3 | Description$ Text.
SVar:Days:Count$YourTurns
Oracle:Text.";
const QUICK: &str = "Name:Test Bright Bud\nManaCost:0\nTypes:Creature Plant\nPT:2/1\nK:Flash\nS:Mode$ CantBeCast | ValidCard$ Card.Self | EffectZone$ All | Caster$ Player.Active | CheckSVar$ Days | SVarCompare$ LT2 | Description$ Text.\nSVar:Days:Count$YourTurns\nOracle:Flash\\nText.";
const EXTRA: &str = "Name:Test Windfall Day\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | NumTurns$ 3 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const SKIP: &str = "Name:Test Still Day\nManaCost:1\nTypes:Enchantment\nR:Event$ BeginTurn | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ExtraTurn$ True | Skip$ True | Description$ Text.\nOracle:Text.";
const RISE: &str = "Name:Test Rapid Bloom\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
const GLOW: &str = "Name:Test Pale Glint\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const ARCHIVE:&str="Name:Test Seed Pouch
ManaCost:2
Types:Enchantment
T:Mode$ SpellCast | ValidActivatingPlayer$ Player.Opponent | ActivatorThisTurnCast$ EQ1 | TriggerZones$ Battlefield | Execute$ Steal
SVar:Steal:DB$ Dig | Defined$ TriggeredActivator | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Borrow
SVar:Borrow:DB$ Play | Defined$ Remembered | ValidSA$ Spell | Controller$ You | WithoutManaCost$ True | Optional$ True | ShowCardToActivator$ True | ConditionDefined$ Remembered | ConditionPresent$ Card.nonLand | ConditionCompare$ EQ1 | SubAbility$ Done
SVar:Done:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, QUICK, EXTRA, SKIP, RISE, GLOW, ARCHIVE], &[]),
        1448,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc
}
fn main_phase(s: &mut Script, turn: u32) {
    for _ in 0..110 {
        if s.st.turn.turn_number == turn && s.st.turn.step == Step::PrecombatMain {
            return;
        }
        s.pass();
    }
    panic!("missed turn {turn}");
}
#[test]
fn first_through_third_own_turns_inclusive_from_hand_or_command() {
    for zone in [Hand, Command] {
        let mut sc = scene();
        let id = sc.commander(A, zone, NAME);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("can't cast this spell") && text.contains("first, second, or third turn"),
            "{text}"
        );
        for count in 1..=4 {
            main_phase(&mut s, count * 2 - 1);
            assert_eq!(s.who(), A);
            assert_eq!(s.st.player(A).turns_started, count);
            assert_eq!(s.can_cast(NAME), count == 4);
        }
        s.cast(NAME).pass_all();
        assert!(s.find(A, Battlefield, NAME).is_some());
    }
}
#[test]
fn consecutive_extra_turns_count_skipped_turns_do_not() {
    for skipped in [false, true] {
        let mut sc = scene();
        if skipped {
            sc.card(A, Battlefield, "Test Still Day");
        }
        sc.card(A, Hand, "Test Windfall Day");
        sc.card(B, Hand, NAME);
        let mut s = Script::new(sc.build());
        s.cast("Test Windfall Day").target_player(B).pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            main_phase(g, if skipped { 2 } else { 5 });
            assert_eq!(g.who(), B);
            assert_eq!(g.can_cast(NAME), !skipped);
            assert_eq!(g.st.player(B).turns_started, if skipped { 1 } else { 4 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn flash_works_only_off_turn_until_the_expiration() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Bright Bud", "Test Bright Bud", NAME]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Bright Bud"));
    main_phase(&mut s, 2);
    s.pass();
    assert!(!s.can_cast(NAME));
    s.cast("Test Bright Bud").pass_all();
    main_phase(&mut s, 3);
    assert!(s.can_cast("Test Bright Bud"));
}
#[test]
fn a_free_cast_during_resolution_uses_the_caster_not_the_owner() {
    for active in [A, B] {
        let mut sc = scene();
        sc.turn(active, Step::PrecombatMain);
        sc.card(A, Battlefield, "Test Seed Pouch");
        sc.card(B, Hand, "Test Pale Glint");
        sc.card(B, Library, NAME);
        let mut s = Script::new(sc.build());
        if active == A {
            s.pass();
        }
        s.cast("Test Pale Glint").pass_all();
        let id = s.find(B, Exile, NAME).unwrap();
        if active == A {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.stack.len(), 1);
        } else {
            assert_eq!(s.who(), A);
            s.pick("cast", |_, o| *o == OptionDesc::Card { card: id })
                .pass_all();
            let plant = s.find(B, Battlefield, NAME).unwrap();
            assert_eq!(controller_of(&s.st, plant), A);
        }
    }
}
#[test]
fn reanimating_early_is_not_casting() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Rapid Bloom");
    let id = sc.card(A, Graveyard, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Rapid Bloom").target_object(id).pass_all();
    assert!(s.find(A, Battlefield, NAME).is_some());
}
#[test]
fn reject_wrong_comparisons_caster_or_zone() {
    for (from, to) in [
        ("LE3", "GE3"),
        ("LE3", "LE0"),
        ("All", "Hand"),
        ("Player.Active", "Player.Opponent"),
        ("YourTurns", "Turns"),
        ("Card.Self", "Creature"),
        (" | Caster$ Player.Active", ""),
        (
            "SVarCompare$ LE3",
            "SVarCompare$ LE3 | OnlySorcerySpeed$ True",
        ),
    ] {
        assert!(
            !forge_test_blockers(&SPELL.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
