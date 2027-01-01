//! D-902. CR 601.2a, 611.3, 701.6a and 707.10.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIELD: &str = "Name:Test Stone Haven\nManaCost:2\nTypes:Enchantment\n\
 S:Mode$ ReduceCost | ValidCard$ Card.cmcGE4 | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\n\
 R:Event$ Counter | ValidCard$ Card.cmcGE4+wasCastByYou | ValidSA$ Spell | Layer$ CantHappen | ActiveZones$ Battlefield | Secondary$ True | Description$ Text.\n\
 Oracle:Spells you cast with mana value 4 or greater cost {1} less to cast and can't be countered.";
const FLASH: &str = "Name:Test Reed Haven\nManaCost:1\nTypes:Artifact\n\
 R:Event$ Counter | ValidSA$ Spell.hasKeywordFlash+wasCastByYou | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Text.\nOracle:Spells with flash you cast can't be countered.";
const PULSE: &str = "Name:Test Cliff Pulse\nManaCost:X G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:You gain X life.";
const BIRD: &str =
    "Name:Test Cliff Bird\nManaCost:4\nTypes:Creature Bird\nPT:2/2\nK:Flash\nOracle:Flash";
const STOP: &str = "Name:Test Cliff Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Counter target spell.";
const TAKE: &str = "Name:Test Cliff Loan\nManaCost:0\nTypes:Instant\nA:SP$ ControlSpell | Mode$ Gain | TargetType$ Spell | ValidTgts$ Card | SubAbility$ Shift\nSVar:Shift:DB$ ChangeTargets | Optional$ True | Defined$ Targeted\nOracle:Text.";
const COPY: &str = "Name:Test Cliff Twin\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Permanent.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target permanent spell you control.";
const REMOVE: &str = "Name:Test Cliff Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FIELD, FLASH, PULSE, BIRD, STOP, TAKE, COPY, REMOVE], &[]),
        902,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.card(p, Hand, "Test Cliff Stop");
    }
    sc.cards(
        A,
        Hand,
        &["Test Cliff Pulse", "Test Cliff Bird", "Test Cliff Twin"],
    );
    sc.cards(B, Hand, &["Test Cliff Loan", "Test Cliff Break"]);
    sc
}
#[test]
fn the_announced_x_counts_and_a_reduction_does_not_change_mana_value() {
    for (n, countered) in [(2, true), (3, false)] {
        let mut sc = setup();
        let source = sc.card(A, Battlefield, "Test Stone Haven");
        sc.cards(A, Battlefield, &["Forest"; 3]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("Spells you cast with mana value 4 or greater can't be countered"),
            "{text}"
        );
        s.cast("Test Cliff Pulse").x(n).pay();
        let spell = s.st.stack[0].id;
        s.pass().cast("Test Cliff Stop").target_object(spell);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.stack.is_empty(), countered);
            if !countered {
                g.pass_all();
            }
            assert_eq!(g.st.player(A).life, if countered { 40 } else { 43 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn the_caster_is_independent_of_the_spells_current_controller() {
    for holder in [A, B] {
        let mut sc = setup();
        sc.card(holder, Battlefield, "Test Reed Haven");
        sc.cards(A, Battlefield, &["Forest"; 4]);
        let mut s = Script::new(sc.build());
        s.cast("Test Cliff Bird").pay();
        let spell = s.st.stack[0].id;
        s.pass()
            .cast("Test Cliff Loan")
            .target_object(spell)
            .pass_all();
        assert_eq!(s.st.stack[0].controller, B);
        s.cast("Test Cliff Stop").target_object(spell).pass_all();
        assert_eq!(s.st.stack.is_empty(), holder == B);
    }
}
#[test]
fn a_direct_spell_copy_has_no_caster() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Stone Haven");
    sc.cards(A, Battlefield, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    s.cast("Test Cliff Bird").pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Cliff Twin").target_object(spell).pass_all();
    let copy = s.st.stack[1].id;
    s.pass()
        .cast("Test Cliff Stop")
        .target_object(copy)
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].id, spell);
}
#[test]
fn removing_the_static_source_during_a_counter_attempt_allows_it_to_succeed() {
    let mut sc = setup();
    let source = sc.card(A, Battlefield, "Test Stone Haven");
    sc.cards(A, Battlefield, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    s.cast("Test Cliff Bird").pay();
    let spell = s.st.stack[0].id;
    s.pass().cast("Test Cliff Stop").target_object(spell);
    s.cast("Test Cliff Break")
        .target_object(source)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, "Test Cliff Bird").is_some());
}
#[test]
fn refuse_unsupported_caster_bindings_and_counter_filters() {
    for bad in [
        FIELD.replace("cmcGE4+wasCastByYou", "cmcGE4+wasCastByOpponent"),
        FIELD.replace("cmcGE4+wasCastByYou", "cmcGE4+wasCastByYou+Other"),
        FIELD.replace("ValidSA$ Spell", "ValidSA$ Activated"),
        FLASH.replace("ActiveZones$ Battlefield", "ActiveZones$ Hand"),
        FLASH.replace("hasKeywordFlash", "hasKeywordFlying"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

fn threshold_scene(cost: &str, field: &str, n: usize) -> Script {
    let pulse = PULSE.replace("X G", cost);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[field, &pulse], &[]),
        902,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Battlefield, &vec!["Test Stone Haven"; n]);
    sc.card(A, Hand, "Test Cliff Pulse");
    Script::new(sc.build())
}
#[test]
fn cumulative_reductions_can_open_a_disconnected_set_of_x_values() {
    for (cost, n, x) in [("X G", 3, 3), ("X X G", 4, 2)] {
        let mut s = threshold_scene(cost, FIELD, n);
        s.cast("Test Cliff Pulse");
        assert_eq!(
            s.options(),
            [
                engine_core::OptionDesc::AnnounceX { value: 0 },
                engine_core::OptionDesc::AnnounceX { value: x }
            ]
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.x(x).pay();
            assert_eq!(g.st.object(g.st.stack[0].id).spent_to_cast.total(), 1);
            g.pass_all();
            assert_eq!(g.st.player(A).life, 40 + x as i32);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_larger_x_can_be_payable_when_zero_is_not() {
    assert!(!threshold_scene("X 2 G", FIELD, 2).can_cast("Test Cliff Pulse"));
    let mut s = threshold_scene("X 2 G", FIELD, 3);
    s.cast("Test Cliff Pulse");
    assert_eq!(
        s.decision().prim,
        engine_core::Primitive::PickNumber { min: 1, max: 1 }
    );
    s.x(1).pay().pass_all();
    assert_eq!(s.st.player(A).life, 41);
}
#[test]
fn a_discount_with_an_upper_bound_stops_at_that_bound() {
    let source = FIELD.replacen("cmcGE4", "cmcLE2", 1);
    let mut s = threshold_scene("X G", &source, 3);
    s.cast("Test Cliff Pulse");
    assert_eq!(
        s.decision().prim,
        engine_core::Primitive::PickNumber { min: 0, max: 1 }
    );
    s.x(1).pay().pass_all();
    assert_eq!(s.st.player(A).life, 41);
}
