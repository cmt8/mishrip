//! D-1535. Only colorless units can substitute for a colored symbol on the named spell.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    mana::ManaType::{self, Blue, Colorless, Green, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const STEAL: &str = "Name:Test Archive\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Permanent.nonLand | RememberChanged$ True | SubAbility$ Permit | SpellDescription$ Text.\n\
SVar:Permit:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Play,Spend | SubAbility$ End | Duration$ Permanent | ForgetOnMoved$ Exile | SpellDescription$ Text.\n\
SVar:Play:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered+nonLand | AffectedZone$ Exile | Description$ Text.\n\
SVar:Spend:Mode$ ManaConvert | ValidPlayer$ You | ValidCard$ Card.IsRemembered | ValidSA$ Spell.MayPlaySource | ManaConversion$ C->AnyColor | AffectedZone$ Exile | Description$ Text.\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const SOURCE: &str = "Name:Test Crag\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const FILTER: &str = "Name:Test Filter\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ G T | Produced$ C C | SpellDescription$ Text.\nOracle:Text.";
const LIMITED: &str = "Name:Test Silo\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | RestrictValid$ CantPayGenericCosts | SpellDescription$ Text.\nOracle:Text.";
const BEAR: &str = "Test Bright Bear";
fn scene(cost: &str, floating: &[ManaType], lands: &[&str]) -> Script {
    let bear =
        format!("Name:{BEAR}\nManaCost:{cost}\nTypes:Creature Bear\nPT:2/2\nK:Flash\nOracle:Flash");
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&bear, STEAL, SOURCE, FILTER, LIMITED], &[]),
        1535,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    for &t in floating {
        sc.st.players[0].mana_pool.add(t, 1);
    }
    for t in [Blue, Red, Colorless] {
        sc.st.players[1].mana_pool.add(t, 3);
    }
    sc.cards(A, Battlefield, lands);
    sc.card(A, Hand, "Test Archive");
    let original = sc.card(B, Battlefield, BEAR);
    sc.card(B, Exile, BEAR);
    let mut s = Script::new(sc.build());
    s.cast("Test Archive")
        .target_object(original)
        .pay()
        .pass_all();
    s
}
#[test]
fn actual_colorless_can_cover_a_deficit_but_only_on_the_named_spell() {
    for (pool, legal) in [
        ([Red, Colorless, Colorless], true),
        ([Blue, Green, Colorless], false),
        ([Green, Colorless, Colorless], false),
        ([Blue, Red, Green], false),
        ([Colorless, Colorless, Colorless], true),
    ] {
        let mut s = scene("U R C", &pool, &[]);
        assert_eq!(s.can_cast(BEAR), legal, "{pool:?}");
        if !legal {
            continue;
        }
        let options = s
            .decision()
            .options
            .iter()
            .filter(|o| matches!(o,OptionDesc::CastSpell{card} if s.name(*card)==BEAR))
            .count();
        assert_eq!(options, 1);
        s.pass();
        assert!(!s.can_cast(BEAR));
        s.pass();
    }
}

#[test]
fn spend_a_choice_of_actual_types_and_reload_the_second_decision() {
    let mut s = scene("U R C", &[Blue, Red, Colorless, Colorless, Colorless], &[]);
    s.cast(BEAR).pay();
    assert_eq!(s.decision().kind, ChoiceKind::SpendMana { mana: Blue });
    s.respond(Response::Allocate(vec![0, 1]));
    assert_eq!(s.decision().kind, ChoiceKind::SpendMana { mana: Red });
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Allocate(vec![1, 0]));
        assert!(g.events.iter().any(
            |e| matches!(e,Event::ManaPaid{player:A,mana,..} if mana==&[Red,Colorless,Colorless])
        ));
        g.pass_all();
        let bear = g.find(B, Battlefield, BEAR).unwrap();
        assert_eq!(g.st.object(bear).controller, A);
        assert!(!g.can_cast(BEAR));
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn reserve_the_only_colorless_for_the_other_color_and_honor_activation_costs() {
    let mut s = scene("U R", &[Blue, Colorless], &[]);
    s.cast(BEAR).pay().pass_all();
    assert!(s.find(B, Battlefield, BEAR).is_some());
    assert!(!scene("U R", &[Colorless], &["Test Filter"]).can_cast(BEAR));
    let mut s = scene("U R", &[], &["Test Crag", "Test Crag"]);
    s.cast(BEAR).pay().pass_all();
    assert!(s.find(B, Battlefield, BEAR).is_some());
}

#[test]
fn a_symbol_only_colorless_unit_can_free_ordinary_mana_for_generic() {
    assert!(!scene("1 U", &[], &["Test Silo", "Test Silo"]).can_cast(BEAR));
    let mut s = scene("1 U", &[Blue], &["Test Silo"]);
    s.cast(BEAR).pay().pass_all();
    assert!(s.find(B, Battlefield, BEAR).is_some());
}

#[test]
fn malformed_spending_or_permissions_stay_blocked() {
    for (from, to) in [
        ("C->AnyColor", "AnyType->AnyColor"),
        ("ValidCard$ Card.IsRemembered", "ValidCard$ Card"),
        ("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        ("Spell.MayPlaySource", "Spell"),
        ("AffectedZone$ Exile", "AffectedZone$ Graveyard"),
        ("Duration$ Permanent", "Duration$ EndOfTurn"),
        ("ForgetOnMoved$ Exile", "ForgetOnMoved$ Hand"),
        ("Permanent.nonLand", "Permanent"),
        ("+nonLand", ""),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(
            !forge_test_blockers(&STEAL.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
