//! D-314. CR 611.2c, 701.6 and 702.11. See docs/rules-notes/d314-hexproof-from.md.
use card_model::{Color, Keyword, Quality, TargetFilter};
use engine_core::events::Event;
use engine_core::layers::chars;
use engine_core::stack::Target;
use engine_core::targeting::is_legal;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{GameConfig, ObjectId, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SHIELD: &str = "Name:Test Harbor Mist\nManaCost:0\nTypes:Instant\n\
    A:SP$ Draw | Defined$ You | ConditionCheckSVar$ N | SubAbility$ Seal | SpellDescription$ Text.\n\
    SVar:Seal:DB$ Effect | ReplacementEffects$ Silence | SubAbility$ Cover\n\
    SVar:Silence:Event$ Counter | ValidSA$ Spell.YouCtrl | Layer$ CantHappen | Description$ Text.\n\
    SVar:Cover:DB$ Pump | Defined$ You & Valid Permanent.YouCtrl | KW$ Hexproof:Blue & Hexproof:Black\n\
    SVar:N:Count$ThisTurnCast_Card.OppCtrl+Black,Card.OppCtrl+Blue\nOracle:Text.";
const BLUE: &str = "Name:Test Blue Wave\nManaCost:U\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BLACK: &str = "Name:Test Black Wave\nManaCost:B\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const RED: &str = "Name:Test Red Wave\nManaCost:R\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const MIXED: &str = "Name:Test Mixed Wave\nManaCost:U R\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Disruption\nManaCost:U\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const HEAL: &str = "Name:Test Calm Water\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BODY: &str =
    "Name:Test Swift Crab\nManaCost:0\nTypes:Creature Crab\nPT:1/3\nK:Flash\nOracle:Text.";
const MONO: &str = "Name:Test Sea Crab\nManaCost:0\nTypes:Creature Crab\nPT:1/3\nK:Hexproof:Card.MonoColor:monocolored\nOracle:Text.";
const LOSE: &str = "Name:Test Clear Mist\nManaCost:0\nTypes:Instant\n\
    A:SP$ AnimateAll | ValidCards$ Creature | RemoveKeywords$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                SHIELD, BLUE, BLACK, RED, MIXED, COUNTER, HEAL, BODY, MONO, LOSE,
            ],
            &[],
        ),
        314,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Hand, "Test Harbor Mist");
    sc
}
fn allowed(s: &Script, from: ObjectId, controller: PlayerId, target: Target) -> bool {
    is_legal(
        &s.st,
        &TargetFilter::AnyTarget,
        target,
        controller,
        Some(from),
        None,
    )
}

#[test]
fn absent_cast_history_only_skips_the_draw_and_later_entries_do_not_gain_hexproof() {
    let mut sc = scene();
    sc.turn(A, Step::PostcombatMain);
    let body = sc.card(A, Battlefield, "Test Swift Crab");
    sc.card(A, Hand, "Test Swift Crab");
    let blue = sc.card(B, Hand, "Test Blue Wave");
    let black = sc.card(B, Hand, "Test Black Wave");
    let red = sc.card(B, Hand, "Test Red Wave");
    let own = sc.card(A, Hand, "Test Blue Wave");
    let mut s = Script::new(sc.build());
    s.cast("Test Harbor Mist").pay().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    for t in [Target::Player(A), Target::Object(body)] {
        for color in [blue, black] {
            assert!(!allowed(&s, color, B, t));
        }
        assert!(allowed(&s, red, B, t));
        assert!(allowed(&s, own, A, t));
    }
    s.cast("Test Swift Crab").pay().pass_all();
    let other =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|id| *id != body)
            .unwrap();
    assert!(allowed(&s, blue, B, Target::Object(other)));
    for _ in 0..70 {
        if s.st.turn.active == B {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(allowed(&s, blue, B, Target::Object(body)));
    assert!(allowed(&s, black, B, Target::Player(A)));
}

#[test]
fn check_cast_history_and_source_color_again_on_resolution() {
    for (wave, land, works) in [
        ("Test Blue Wave", "Island", true),
        ("Test Black Wave", "Swamp", true),
        ("Test Red Wave", "Mountain", false),
    ] {
        let mut sc = scene();
        sc.card(B, Hand, wave);
        sc.card(B, Battlefield, land);
        let mut s = Script::new(sc.build());
        s.pass()
            .cast(wave)
            .target_player(A)
            .pay()
            .pass()
            .cast("Test Harbor Mist")
            .pay();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for play in [&mut s, &mut replay] {
            play.pass_all().pass_all();
            assert_eq!(play.st.player(A).drawn_this_turn, u32::from(works));
            assert_eq!(play.st.player(A).life, if works { 40 } else { 38 });
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn restriction_protects_existing_and_future_spells_but_does_not_stop_counter_targets() {
    for later in [false, true] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Calm Water");
        sc.card(B, Battlefield, "Island");
        sc.card(B, Hand, "Test Disruption");
        let mut s = Script::new(sc.build());
        if later {
            s.cast("Test Harbor Mist").pay().pass_all();
        }
        s.cast("Test Calm Water").pay();
        let spell = s.st.stack[0].id;
        s.pass().cast("Test Disruption").target_object(spell).pay();
        if !later {
            s.pass().cast("Test Harbor Mist").pay().pass_all();
        }
        assert!(engine_core::replacement::cant_be_countered(&s.st, spell));
        s.pass_all().pass_all();
        assert_eq!(s.st.player(A).life, 43);
        assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
    }
}

#[test]
fn a_variant_counts_as_hexproof_and_losing_hexproof_removes_all_variants() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Clear Mist");
    let id = sc.card(A, Battlefield, "Test Sea Crab");
    let mixed = sc.card(B, Hand, "Test Mixed Wave");
    let red = sc.card(B, Hand, "Test Red Wave");
    let mut s = Script::new(sc.build());
    let t = Target::Object(id);
    assert!(chars(&s.st, id).has(Keyword::Hexproof));
    assert!(!allowed(&s, red, B, t));
    assert!(allowed(&s, mixed, B, t));
    s.cast("Test Harbor Mist").pay().pass_all();
    assert!(!allowed(&s, mixed, B, t));
    assert!(chars(&s.st, id).has(Keyword::HexproofFrom(Quality::Color(Color::Black))));
    s.cast("Test Clear Mist").pay().pass_all();
    assert!(!chars(&s.st, id).has(Keyword::Hexproof));
    assert!(allowed(&s, mixed, B, t));
    assert!(allowed(&s, red, B, t));
    assert!(!allowed(&s, mixed, B, Target::Player(A)));
}

#[test]
fn unresolved_qualities_extra_counter_conditions_and_unsupported_durations_are_blocked() {
    for bad in [
        MONO.replace("Card.MonoColor:monocolored", "ChosenColor"),
        MONO.replace("Card.MonoColor:monocolored", "Future"),
        SHIELD.replace("Spell.YouCtrl", "Spell.OppCtrl"),
        SHIELD.replace("Spell.YouCtrl", "Spell.YouCtrl | ValidCause$ Spell.Blue"),
        SHIELD.replace("Hexproof:Black", "Hexproof:Black | Duration$ Permanent"),
        SHIELD.replace("You & Valid Permanent.YouCtrl", "You & Valid Future"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_static_grant_on_a_player_checks_the_opposing_source() {
    let shield = "Name:Test Red Sail\nManaCost:0\nTypes:Artifact\n\
        S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof:Red | Description$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[shield, RED, BLUE], &[]),
        314,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Red Sail");
    let red = sc.card(B, Hand, "Test Red Wave");
    let blue = sc.card(B, Hand, "Test Blue Wave");
    let s = Script::new(sc.build());
    assert!(!allowed(&s, red, B, Target::Player(A)));
    assert!(allowed(&s, blue, B, Target::Player(A)));
}

#[test]
fn one_instruction_changes_stats_and_removes_a_keyword_from_the_same_set() {
    let effect = "Name:Test Cold Rain\nManaCost:0\nTypes:Instant\n\
        A:SP$ PumpAll | ValidCards$ Creature.withFlying | NumAtt$ -1 | NumDef$ -1 | SubAbility$ Drop | SpellDescription$ Creatures with flying get -1/-1 and lose flying until end of turn.\n\
        SVar:Drop:DB$ AnimateAll | ValidCards$ Creature.withFlying | RemoveKeywords$ Flying\nOracle:Text.";
    let bird =
        "Name:Test Shore Bird\nManaCost:0\nTypes:Creature Bird\nPT:2/3\nK:Flying\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[effect, bird, BODY], &[]),
        314,
    );
    sc.turn(A, Step::PrecombatMain);
    let ground = sc.card(A, Battlefield, "Test Swift Crab");
    let sky = sc.card(B, Battlefield, "Test Shore Bird");
    sc.card(A, Hand, "Test Cold Rain");
    let mut s = Script::new(sc.build());
    s.cast("Test Cold Rain").pay().pass_all();
    assert!(!chars(&s.st, sky).has(Keyword::Flying));
    assert_eq!(chars(&s.st, sky).toughness, Some(2));
    assert_eq!(chars(&s.st, ground).toughness, Some(3));
}
