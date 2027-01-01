//! D-2367. See docs/rules-notes/d2367-stat-sweep-return.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Test Rust Tide";
const SWEEP:&str="Name:Test Rust Tide
ManaCost:X B
Types:Sorcery
A:SP$ DestroyAll | ValidCards$ Creature.toughnessLEX | RememberDestroyed$ True | SubAbility$ Drain | SpellDescription$ Text.
SVar:Drain:DB$ LoseLife | Defined$ You | LifeAmount$ X | SubAbility$ Lift
SVar:Lift:DB$ ChangeZone | ConditionCheckSVar$ X | ConditionSVarCompare$ GE6 | ChangeType$ Creature.!token+IsRemembered | ChangeNum$ 1 | Hidden$ True | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | Mandatory$ True | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:X:Count$xPaid
Oracle:Put the chosen creature onto the battlefield under your control.";
const BIRD: &str = "Name:Test Rust Bird\nManaCost:W\nTypes:Creature Bird\nPT:7/6\nOracle:";
const FISH: &str = "Name:Test Rust Fish\nManaCost:U\nTypes:Creature Fish\nPT:1/2\nOracle:";
const STONE: &str = "Name:Test Rust Stone\nManaCost:1\nTypes:Artifact Creature Golem\nPT:1/1\nK:Indestructible\nOracle:Indestructible";
const ASH:&str="Name:Test Rust Ash
ManaCost:1
Types:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Evaporate | Description$ Text.
SVar:Evaporate:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
Oracle:Text.";

fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, BIRD, FISH, STONE, ASH], &[]),
        2367,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 4);
    }
    sc.cards(A, Battlefield, &["Swamp"; 8]);
    sc.card(A, Hand, SPELL);
    sc
}

#[test]
fn resolve_comparison_before_mandatory_choice_of_actual_deaths() {
    let mut sc = scene(SWEEP);
    let old = sc.card(B, Graveyard, "Test Rust Bird");
    let large = sc.card(A, Battlefield, "Test Rust Bird");
    sc.counters(large, CounterKind::PlusOne, 1);
    let stone = sc.card(A, Battlefield, "Test Rust Stone");
    sc.card(B, Battlefield, "Test Rust Bird");
    sc.card(A, Battlefield, "Test Rust Fish");
    let token = sc.card(B, Battlefield, "Test Rust Fish");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, SPELL).unwrap())).join(" ");
    assert!(
        text.contains("toughness")
            && text.contains("X")
            && text.contains("6")
            && text.contains("graveyard this way"),
        "{text}"
    );
    s.cast(SPELL).x(6).pay().pass_all().keep_graveyard_order();
    assert_eq!(s.st.player(A).life, 34);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Card { card: old }));
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pick(
            "bird",
            |s, o| matches!(o,OptionDesc::Card{card} if s.st.object(*card).owner==B),
        );
        let back = g.find(B, Battlefield, "Test Rust Bird").unwrap();
        assert_eq!(chars(&g.st, back).controller, A);
        assert_eq!(g.st.object(old).zone, Graveyard);
        for id in [stone, large] {
            assert_eq!(g.st.object(id).zone, Battlefield);
        }
        assert!(g.find(A, Graveyard, "Test Rust Fish").is_some());
        assert!(g.find(A, Graveyard, SPELL).is_some());
    }
}

#[test]
fn below_threshold_and_no_deaths_still_cost_life() {
    for x in [0, 1, 5] {
        let mut sc = scene(SWEEP);
        sc.card(B, Battlefield, "Test Rust Fish");
        let mut s = Script::new(sc.build());
        s.cast(SPELL).x(x).pay().pass_all();
        assert_eq!(s.st.player(A).life, 40 - x as i32);
        assert_eq!(s.find(B, Graveyard, "Test Rust Fish").is_some(), x >= 2);
        assert!(s.find(A, Graveyard, SPELL).is_some());
    }
}

#[test]
fn alternative_stat_and_threshold_still_exclude_replaced_deaths() {
    for exile in [true, false] {
        let mut sc = scene(
            &SWEEP
                .replace("toughnessLEX", "powerLTX")
                .replace("GE6", "GE2"),
        );
        if exile {
            sc.card(A, Battlefield, "Test Rust Ash");
        }
        sc.card(B, Battlefield, "Test Rust Fish");
        let mut s = Script::new(sc.build());
        s.cast(SPELL).x(2).pay().pass_all();
        assert_eq!(s.st.player(A).life, 38);
        if exile {
            assert!(s.find(B, Exile, "Test Rust Fish").is_some());
        } else {
            let back = s.find(B, Battlefield, "Test Rust Fish").unwrap();
            assert_eq!(chars(&s.st, back).controller, A);
        }
    }
}

#[test]
fn reject_changed_quantities_and_memory() {
    for bad in [
        SWEEP.replace("Count$xPaid", "Count$YourLifeTotal"),
        SWEEP.replace("toughnessLEX", "toughnessLEX+YouCtrl"),
        SWEEP.replace("LifeAmount$ X", "LifeAmount$ 1"),
        SWEEP.replace("Mandatory$ True", "Mandatory$ False"),
        SWEEP.replace("ConditionCheckSVar$ X", "ConditionCheckSVar$ Y"),
        SWEEP.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        SWEEP.replace("!token+IsRemembered", "!token"),
        SWEEP.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
