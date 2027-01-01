//! D-970. CR 118.7a–c, 601.2b,f,i. See docs/rules-notes/d970-first-color.md.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::mana::ManaType;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, step};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BEACON: &str = "Name:Test Beacon\nManaCost:0\nTypes:Artifact\n\
    S:Mode$ ReduceCost | Type$ Spell | Activator$ You | ValidCard$ Instant,Sorcery | OnlyFirstSpell$ True | Amount$ N | EffectZone$ Battlefield | Color$ U | Description$ Text.\n\
    SVar:N:Count$Valid Land.YouCtrl+counters_GE1_FLOOD\nOracle:Text.";
const SIGN: &str = "Name:Test Sign\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Test Crossing";
const SOURCE: &str = "Test Beacon";
fn flood() -> CounterKind {
    CounterKind::Named(CounterName::new("flood").unwrap())
}
fn scene(cost: &str, sources: usize, lands: usize) -> Scenario {
    let spell = format!(
        "Name:{SPELL}\nManaCost:{cost}\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text."
    );
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&spell, BEACON, SIGN], &[]),
        970,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    for _ in 0..sources {
        let id = sc.card(A, Battlefield, SOURCE);
        sc.counters(id, flood(), 2);
    }
    sc.card(B, Battlefield, SOURCE);
    // Neither an opponent's marked land nor an unmarked Island helps.
    let id = sc.card(B, Battlefield, "Forest");
    sc.counters(id, flood(), 1);
    let island = sc.card(A, Battlefield, "Island");
    sc.tapped(island);
    for _ in 0..lands {
        let id = sc.card(A, Battlefield, "Forest");
        sc.counters(id, flood(), 3);
        sc.tapped(id);
    }
    sc.cards(A, Hand, &[SPELL, SPELL, SIGN_NAME, SOURCE]);
    sc
}
const SIGN_NAME: &str = "Test Sign";

#[test]
fn count_lands_once_reduce_blue_then_generic_and_leave_other_types() {
    for (price, lands, sources, allowed) in [
        ("U", 0, 1, false),
        ("U", 1, 0, false),
        ("U", 1, 1, true),
        ("U U", 1, 1, false),
        ("1 U", 1, 1, false),
        ("1 U", 2, 1, true),
        ("2", 1, 2, true),
        ("C", 2, 1, false),
        ("G", 2, 1, false),
        ("1 GU", 1, 1, false),
        ("1 GU", 2, 1, true),
        ("U GU", 1, 1, false),
        ("U GU", 2, 1, true),
    ] {
        let mut s = Script::new(scene(price, sources, lands).build());
        assert_eq!(s.can_cast(SPELL), allowed, "{price} {lands} {sources}");
        if allowed {
            let src = s.find(A, Battlefield, SOURCE).unwrap();
            let text = rules_text(s.st.card_def(src)).join(" ");
            assert!(
                text.contains("{U} (or {1})") && text.contains("flood counter"),
                "{text}"
            );
            s.cast(SPELL).pay();
            assert_eq!(s.st.stack.len(), 1);
            assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 0);
            assert!(!s.can_cast(SPELL));
        }
    }
}

// Spending green after a discount on blue would be impossible if
// the effect incorrectly reduced generic mana first.
#[test]
fn exact_colored_unit_is_removed_before_generic_and_locked_after_x() {
    let mut sc = scene("X U", 1, 2);
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(SPELL);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    let before = s.st.state_hash();
    assert!(step(&mut s.st, Response::Number(3)).is_err());
    assert_eq!(before, s.st.state_hash());
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.x(2).tap("Forest", ManaType::Green).pay();
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 1);
}

#[test]
fn announce_hybrid_or_phyrexian_before_computing_excess() {
    for symbol in ["GU", "UP"] {
        for blue in [true, false] {
            let mut sc = scene(&format!("1 {symbol}"), 1, 1);
            sc.card(A, Battlefield, "Forest");
            let mut s = Script::new(sc.build());
            s.cast(SPELL);
            s.pick("announce", |_, o| match o {
                OptionDesc::HybridMana { choice } => choice.units().eq([ManaType::Blue]) == blue,
                OptionDesc::PhyrexianMana { choice } => (choice.life == 0) == blue,
                _ => false,
            });
            let life = symbol == "UP" && !blue;
            if !life {
                s.tap("Forest", ManaType::Green);
            }
            s.pay();
            let cost = s.st.object(s.st.stack[0].id).spent_to_cast.total();
            assert_eq!(cost, u32::from(!life));
            assert_eq!(s.st.player(A).life, if life { 18 } else { 20 });
        }
    }
}

#[test]
fn earlier_sorcery_before_source_counts_until_the_turn_changes() {
    let mut s = Script::new(scene("U", 0, 1).build());
    s.cast(SIGN_NAME)
        .pay()
        .pass_all()
        .cast(SOURCE)
        .pay()
        .pass_all();
    assert!(!s.can_cast(SPELL));
    for _ in 0..24 {
        if s.st.turn.active == B && s.who() == A {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(s.can_cast(SPELL));
    s.cast(SPELL).pay();
    assert!(!s.can_cast(SPELL));
}

// D-1041. Entry and the additional Island type supply one
// discount and one actual blue mana from the same marked land.
#[test]
fn newly_marked_land_also_produces_the_second_blue() {
    let script=BEACON.replace("Oracle:Text.","T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Mark | TriggerDescription$ Text.\n\
        SVar:Mark:DB$ PutCounter | ValidTgts$ Land | CounterNum$ 1 | CounterType$ FLOOD | SubAbility$ Change\n\
        SVar:Change:DB$ Effect | RememberObjects$ Targeted | StaticAbilities$ Expand | ForgetOnMoved$ Battlefield | ForgetCounter$ FLOOD | Duration$ Permanent\n\
        SVar:Expand:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Island | Description$ Text.\nOracle:Text.");
    let spell = "Name:Test Crossing\nManaCost:U U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&script, spell], &[]),
        970,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let land = sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &[SOURCE, SPELL]);
    let mut s = Script::new(sc.build());
    s.cast(SOURCE).pay().pass_all().target_object(land);
    assert!(!s.can_cast(SPELL));
    s.pass_all();
    assert!(s.can_cast(SPELL));
    s.cast(SPELL).tap("Forest", ManaType::Blue).pay();
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 1);
}

#[test]
fn reject_other_scope_unknown_counts_and_partial_color_rules() {
    for (old, new) in [
        ("OnlyFirstSpell$ True", "OnlyFirstSpell$ False"),
        ("Instant,Sorcery", "Instant"),
        ("Color$ U", "Color$ U R"),
        ("Color$ U", "Color$ U | IgnoreGeneric$ True"),
        ("Type$ Spell", "Type$ Ability"),
        ("Activator$ You", "Activator$ Opponent"),
        ("GE1_FLOOD", "GE2_FLOOD"),
        ("Land.YouCtrl", "Artifact.YouCtrl"),
    ] {
        assert!(
            !forge_test_blockers(&BEACON.replace(old, new)).is_empty(),
            "{old}"
        );
    }
}
