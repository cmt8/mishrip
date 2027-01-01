//! D-2405. CR 601.2i, 608.2h, 707.10 (2026-11-06).
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);

const PAGES: &str = "Name:Test Second Page\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Draw | Defined$ You | NumCards$ 1 | SubAbility$ More | SpellDescription$ Text.\n\
 SVar:More:DB$ Draw | Defined$ You | NumCards$ Total\n\
 SVar:Total:Count$ThisTurnCast_Instant.YouCtrl,Sorcery.YouCtrl+!CastSaSource\nOracle:Text.";
const WINGS: &str = "Name:Test Chorus Wings\nManaCost:0\nTypes:Instant\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Repeat | TriggerDescription$ Text.\n\
 SVar:Repeat:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Amount$ Total | MayChooseTarget$ True\n\
 SVar:Total:Count$ThisTurnCast_Instant.YouCtrl+!CastSaSource,Sorcery.YouCtrl\n\
 A:SP$ PutCounter | ValidTgts$ Creature | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Ready | SpellDescription$ Text.\n\
 SVar:Ready:DB$ Pump | Defined$ Targeted | KW$ Vigilance\nOracle:Text. You may choose new targets for the copies.";
const SPARK: &str = "Name:Test Flaring Echo\nManaCost:0\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ Total | SpellDescription$ Text.\n\
 SVar:Total:Count$ThisTurnCast_Card.YouCtrl+!CastSaSource/Plus.2\nOracle:Text.";
const WALL: &str = "Name:Test Echo Wall\nManaCost:0\nTypes:Creature Wall\nPT:0/16\nOracle:";
const DENY: &str = "Name:Test Quiet Echo\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Page Copy\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Little Echo\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[PAGES, WINGS, SPARK, WALL, DENY, COPY, GAIN], &[]),
        2405,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 16);
    }
    sc
}

#[test]
fn a_countered_spell_a_second_copy_of_a_card_and_a_response_count() {
    let mut sc = scene();
    let page = sc.card(A, Hand, "Test Second Page");
    sc.cards(
        A,
        Hand,
        &[
            "Test Echo Wall",
            "Test Little Echo",
            "Test Second Page",
            "Test Little Echo",
        ],
    );
    sc.card(B, Hand, "Test Quiet Echo");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(page)).join(" ");
    assert!(
        text.contains("other instant or sorcery spells you cast this turn"),
        "{text}"
    );
    s.cast("Test Echo Wall")
        .pass_all()
        .cast("Test Little Echo")
        .pass()
        .cast("Test Quiet Echo")
        .target("Test Little Echo")
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Little Echo").is_some());
    s.cast("Test Second Page").pass_all();
    assert_eq!(s.st.zones.list(Hand, A).len(), 4);
    s.cast("Test Second Page")
        .cast("Test Little Echo")
        .pass_all()
        .pass_all();
    // Two cards already drawn, plus one and the three other instant/sorcery casts.
    assert_eq!(s.st.zones.list(Hand, A).len(), 6);
}

#[test]
fn the_copy_counts_the_original_and_does_not_add_a_cast() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Second Page", "Test Page Copy"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Second Page")
        .cast("Test Page Copy")
        .target("Test Second Page")
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(s.st.zones.list(Hand, A).len(), 3);
    s.pass_all();
    assert_eq!(s.st.zones.list(Hand, A).len(), 5);
}

#[test]
fn a_cast_trigger_excludes_its_own_spell_even_when_countered() {
    for countered in [false, true] {
        let mut sc = scene();
        let p = sc.card(A, Battlefield, "Test Echo Wall");
        let q = sc.card(B, Battlefield, "Test Echo Wall");
        sc.cards(A, Hand, &["Test Chorus Wings", "Test Little Echo"]);
        sc.card(B, Hand, "Test Quiet Echo");
        let mut s = Script::new(sc.build());
        s.cast("Test Chorus Wings")
            .target_object(p)
            .cast("Test Little Echo")
            .pass_all();
        assert_eq!(s.st.stack.len(), 2);
        if countered {
            let original = s.st.stack[0].id;
            s.pass()
                .cast("Test Quiet Echo")
                .target_object(original)
                .pass_all();
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all().target_object(q);
        assert_eq!(s.st.stack.len(), if countered { 1 } else { 2 });
        s.pass_all();
        assert_eq!(s.st.object(q).counters_of(C::PlusOne), 1);
        if !countered {
            s.pass_all();
        }
        assert_eq!(
            s.st.object(p).counters_of(C::PlusOne),
            u32::from(!countered)
        );
    }
}

#[test]
fn an_untyped_count_includes_a_permanent_spell_still_on_the_stack() {
    let mut sc = scene();
    let wall = sc.card(B, Battlefield, "Test Echo Wall");
    sc.cards(A, Hand, &["Test Echo Wall", "Test Flaring Echo"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Wall")
        .cast("Test Flaring Echo")
        .target_object(wall)
        .pass_all();
    assert_eq!(s.st.object(wall).damage_marked, 3);
}

#[test]
fn mismatched_exclusions_and_other_properties_do_not_compile() {
    for bad in [
        PAGES.replace("Types:Sorcery", "Types:Instant"),
        PAGES.replace("Sorcery.YouCtrl", "Sorcery.OppCtrl"),
        WINGS.replace("Types:Instant", "Types:Creature Cat\nPT:1/1"),
        WINGS.replace("MayChooseTarget$ True", ""),
        SPARK.replace("!CastSaSource", "!CastSaSource+Blue"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_color_test_excludes_the_matching_spell_itself_and_uses_the_former_controller() {
    const FADE: &str = "Name:Test Fading Song\nManaCost:B\nTypes:Sorcery\n\
     A:SP$ Destroy | ValidTgts$ Creature.nonGreen | SubAbility$ Hurt | SpellDescription$ Text.\n\
     SVar:Hurt:DB$ LoseLife | Defined$ TargetedController | LifeAmount$ 3 | ConditionCheckSVar$ Earlier\n\
     SVar:Earlier:Count$ThisTurnCast_Card.Black+!CastSaSource+YouCtrl\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[FADE, WALL, GAIN], &[]),
        2405,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 4);
    }
    sc.cards(A, Battlefield, &["Swamp"; 2]);
    sc.cards(
        A,
        Hand,
        &["Test Little Echo", "Test Fading Song", "Test Fading Song"],
    );
    let p = sc.card(B, Battlefield, "Test Echo Wall");
    let q = sc.card(B, Battlefield, "Test Echo Wall");
    let mut s = Script::new(sc.build());
    s.cast("Test Little Echo")
        .pass_all()
        .cast("Test Fading Song")
        .target_object(p)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(B).life, 20);
    s.cast("Test Fading Song").target_object(q).pay().pass_all();
    assert_eq!(s.st.player(B).life, 17);
}

#[test]
fn an_explicit_exclusion_on_both_branches_ignores_other_spell_types() {
    let arc = SPARK.replace(
        "Card.YouCtrl+!CastSaSource",
        "Card.!CastSaSource+Instant+YouCtrl,Card.!CastSaSource+Sorcery+YouCtrl",
    );
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&arc, WALL, GAIN, PAGES], &[]),
        2405,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Echo Wall",
            "Test Little Echo",
            "Test Second Page",
            "Test Flaring Echo",
        ],
    );
    let wall = sc.card(B, Battlefield, "Test Echo Wall");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Wall")
        .pass_all()
        .cast("Test Second Page")
        .pass_all()
        .cast("Test Little Echo")
        .pass_all()
        .cast("Test Flaring Echo")
        .target_object(wall)
        .pass_all();
    assert_eq!(s.st.object(wall).damage_marked, 4);
}
