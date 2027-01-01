//! D-894. The caster's lands limit noncreature spells by mana value.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Primitive, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GATE: &str = "Name:Test Far Gate\nManaCost:3\nTypes:Artifact\n\
 S:Mode$ CantBeCast | Caster$ Opponent | cmcGT$ Land | ValidCard$ Card.nonCreature+nonLand | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Fare Keeper\nManaCost:2\nTypes:Creature Fox\nPT:1/1\n\
 T:Mode$ SpellCast | ValidActivatingPlayer$ Opponent | ValidCard$ Card | ValidSA$ Spell.ManaSpent EQ0 | TriggerZones$ Battlefield | Execute$ Deny | TriggerDescription$ Text.\n\
 SVar:Deny:DB$ Counter | Defined$ TriggeredSpellAbility\nOracle:Text.";
const BATTERY: &str = "Name:Test Brass Battery\nManaCost:0\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ T | Produced$ C | Amount$ 6 | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Gate Bird\nManaCost:4\nTypes:Artifact Creature Bird\nPT:1/1\nOracle:";
const GROW: &str = "Name:Test Long Rest\nManaCost:X X 1\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const TEA: &str = "Name:Test Warm Tea\nManaCost:2\nTypes:Instant\nK:Flashback:0\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DISCOUNT: &str = "Name:Test Cheap Route\nManaCost:0\nTypes:Artifact\n\
 S:Mode$ ReduceCost | Type$ Spell | Activator$ You | ValidCard$ Card.cmcGE5 | Amount$ 5\nOracle:Text.";
const ODD: &str = "Name:Test Odd Route\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ CantBeCast | ValidCard$ Card.cmcEven | Caster$ Opponent | Description$ Text.\nOracle:Text.";
fn scene(lands: usize, extra: &[&str]) -> Scenario {
    let mut cards = vec![GATE, WATCH, BATTERY, BIRD, GROW, TEA, DISCOUNT, ODD];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        894,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    for _ in 0..lands {
        let id = sc.card(A, Battlefield, "Island");
        sc.tapped(id);
    }
    sc.cards(B, Battlefield, &["Island"; 6]);
    sc
}

#[test]
fn count_the_casters_tapped_lands_and_exempt_creatures_even_with_other_types() {
    for (controller, n, legal) in [(A, 0, true), (B, 1, false), (B, 2, true)] {
        let mut sc = scene(n, &[]);
        let gate = sc.card(controller, Battlefield, "Test Far Gate");
        sc.card(A, Battlefield, "Test Brass Battery");
        sc.cards(A, Hand, &["Test Gate Bird", "Test Warm Tea"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(gate)).join(" ");
        assert!(
            text.contains("Each opponent") && text.contains("lands that player controls"),
            "{text}"
        );
        assert_eq!(s.can_cast("Test Warm Tea"), legal);
        s.cast("Test Gate Bird").pay().pass_all();
        assert!(s.find(A, Battlefield, "Test Gate Bird").is_some());
    }
}

#[test]
fn a_free_alternative_keeps_mana_value_and_the_separate_trigger_can_counter_it() {
    for lands in [1, 2] {
        let mut sc = scene(lands, &[]);
        sc.cards(B, Battlefield, &["Test Far Gate", "Test Fare Keeper"]);
        sc.card(A, Graveyard, "Test Warm Tea");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with("Test Warm Tea"), lands == 2);
        if lands == 2 {
            s.cast_with("Test Warm Tea").pay();
            assert_eq!(s.st.stack.len(), 2);
            s.pass_all();
            assert!(s.st.stack.is_empty());
            assert!(s.find(A, Exile, "Test Warm Tea").is_some());
            assert_eq!(s.st.player(A).life, 40);
        }
    }
}

#[test]
fn both_x_symbols_count_during_announcement() {
    let mut sc = scene(4, &[]);
    sc.card(B, Battlefield, "Test Far Gate");
    sc.card(A, Battlefield, "Test Brass Battery");
    sc.card(A, Hand, "Test Long Rest");
    let mut s = Script::new(sc.build());
    s.cast("Test Long Rest");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.x(1).pay().pass_all();
        assert_eq!(g.st.player(A).life, 41);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_discount_cannot_make_an_illegal_x_affordable() {
    for n in [4, 5] {
        let mut sc = scene(n, &[]);
        sc.card(B, Battlefield, "Test Far Gate");
        sc.card(A, Battlefield, "Test Cheap Route");
        sc.card(A, Hand, "Test Long Rest");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Long Rest"), n == 5);
        if n == 5 {
            s.cast("Test Long Rest").x(2).pay().pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}

#[test]
fn the_odd_value_rule_can_remove_every_legal_choice() {
    let spell = GROW
        .replace("Test Long Rest", "Test Tiny Rest")
        .replace("X X 1", "X");
    for n in [0, 1] {
        let mut sc = scene(n, &[&spell]);
        sc.cards(B, Battlefield, &["Test Odd Route", "Test Far Gate"]);
        sc.card(A, Battlefield, "Test Brass Battery");
        sc.card(A, Hand, "Test Tiny Rest");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Tiny Rest"), n == 1);
        if n == 1 {
            s.cast("Test Tiny Rest");
            assert_eq!(s.options(), [OptionDesc::AnnounceX { value: 1 }]);
        }
    }
}

#[test]
fn reject_other_reference_counts_filters_and_qualifiers() {
    for bad in [
        GATE.replace("cmcGT$ Land", "cmcGT$ Creature"),
        GATE.replace("cmcGT", "cmcGE"),
        GATE.replace("nonCreature+nonLand", "nonArtifact"),
        GATE.replace("Land | ValidCard", "Land | Origin$ Hand | ValidCard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2503. CR 202.3e, 601.3a. Each applicable ceiling constrains
// the announced X independently of the amount of mana spent.
const LOW: &str = "Name:Test Narrow Arch\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nS:Mode$ CantBeCast | ValidCard$ Card.nonCreature+cmcGE4 | Description$ Text.\nOracle:Text.";
#[test]
fn fixed_and_land_based_noncreature_ceilings_intersect() {
    for (lands, limit) in [(2, 0), (7, 1)] {
        let mut sc = scene(lands, &[LOW]);
        sc.cards(B, Battlefield, &["Test Narrow Arch", "Test Far Gate"]);
        sc.card(A, Battlefield, "Test Brass Battery");
        sc.cards(A, Hand, &["Test Long Rest", "Test Gate Bird"]);
        let mut s = Script::new(sc.build());
        assert!(s.can_cast("Test Gate Bird"));
        s.cast("Test Long Rest");
        assert_eq!(
            s.decision().prim,
            Primitive::PickNumber { min: 0, max: limit }
        );
        s.x(limit).pay().pass_all();
        assert_eq!(s.st.player(A).life, 40 + limit as i32);
    }
}

#[test]
fn the_x_symbol_prohibition_is_independent_and_flashback_does_not_change_mana_value() {
    let both = LOW.replace(
        "Oracle:",
        "S:Mode$ CantBeCast | ValidCard$ Card.nonCreature+hasXCost | Description$ Text.\nOracle:",
    );
    let large = TEA
        .replace("Test Warm Tea", "Test Tall Cup")
        .replace("ManaCost:2", "ManaCost:4");
    for owner in [A, B] {
        let mut sc = scene(0, &[&both, &large]);
        sc.card(owner, Battlefield, "Test Narrow Arch");
        sc.card(A, Battlefield, "Test Brass Battery");
        sc.cards(
            A,
            Hand,
            &[
                "Test Long Rest",
                "Test Gate Bird",
                "Test Tall Cup",
                "Test Warm Tea",
            ],
        );
        sc.card(A, Graveyard, "Test Tall Cup");
        let s = Script::new(sc.build());
        assert!(!s.can_cast("Test Long Rest"));
        assert!(!s.can_cast("Test Tall Cup") && !s.can_cast_with("Test Tall Cup"));
        assert!(s.can_cast("Test Warm Tea") && s.can_cast("Test Gate Bird"));
        let lines = rules_text(
            s.st.catalog
                .get(s.st.catalog.find("Test Narrow Arch").unwrap()),
        );
        assert!(
            lines
                .iter()
                .any(|t| t.contains("noncreature spells with mana value 4 or greater")),
            "{lines:?}"
        );
    }
    for bad in [
        LOW.replace("cmcGE4", "cmcGE0"),
        LOW.replace("cmcGE4", "cmcGE4 | NumLimitEachTurn$ 1"),
        LOW.replace("cmcGE4", "cmcGE4 | Origin$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2504. An unrestricted entry number must not expand into a
// four-billion-element menu or clamp the chosen value to a byte.
const CHOOSE: &str = "Name:Test Brass Prefect\nManaCost:0\nTypes:Creature Fox\nPT:1/3\n\
K:ETBReplacement:Other:PickValue\n\
SVar:PickValue:DB$ ChooseNumber | Defined$ You\n\
S:Mode$ CantBeCast | ValidCard$ Card.nonCreature+cmcEQChosen | Description$ Text.\nOracle:Text.";

fn enter_prefect(game: &mut Script, n: u32) {
    game.cast("Test Brass Prefect").pay().pass_all();
    assert_eq!(
        game.decision().prim,
        Primitive::PickNumber {
            min: 0,
            max: u32::MAX
        }
    );
    assert!(game.options().is_empty());
    let hash = game.st.state_hash();
    assert!(engine_core::step(&mut game.st, engine_core::Response::Pick(vec![0])).is_err());
    assert_eq!(game.st.state_hash(), hash);
    game.st = load_json(&save_json(&game.st)).unwrap();
    game.respond(engine_core::Response::Number(n));
}

#[test]
fn a_chosen_value_checks_fixed_spells_without_changing_their_price() {
    for n in [0, 2, 4, 258, u32::MAX] {
        let mut sc = scene(0, &[CHOOSE]);
        sc.card(A, Battlefield, "Test Brass Battery");
        sc.cards(
            A,
            Hand,
            &[
                "Test Brass Prefect",
                "Test Warm Tea",
                "Test Gate Bird",
                "Test Brass Battery",
            ],
        );
        sc.card(A, Graveyard, "Test Warm Tea");
        let mut s = Script::new(sc.build());
        enter_prefect(&mut s, n);
        let id = s.find(A, Battlefield, "Test Brass Prefect").unwrap();
        assert_eq!(s.st.object(id).chosen, [card_model::Chosen::Number(n)]);
        assert!(s.can_cast("Test Gate Bird"));
        assert_eq!(s.can_cast("Test Brass Battery"), n != 0);
        assert_eq!(s.can_cast("Test Warm Tea"), n != 2);
        assert_eq!(s.can_cast_with("Test Warm Tea"), n != 2);
    }
}
#[test]
fn individual_prohibited_values_leave_gaps_for_each_x_symbol() {
    let mut sc = scene(0, &[CHOOSE]);
    sc.card(A, Battlefield, "Test Brass Battery");
    sc.cards(
        A,
        Hand,
        &["Test Brass Prefect", "Test Brass Prefect", "Test Long Rest"],
    );
    let mut s = Script::new(sc.build());
    enter_prefect(&mut s, 3);
    s.cast("Test Long Rest");
    assert_eq!(
        s.options(),
        &[
            OptionDesc::AnnounceX { value: 0 },
            OptionDesc::AnnounceX { value: 2 }
        ]
    );
    s.respond(engine_core::Response::Pick(vec![1]))
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 42);
}
#[test]
fn simultaneous_restrictions_can_rule_out_every_affordable_announcement() {
    let mut sc = scene(0, &[CHOOSE]);
    sc.card(A, Battlefield, "Test Brass Battery");
    sc.cards(
        A,
        Hand,
        &[
            "Test Brass Prefect",
            "Test Brass Prefect",
            "Test Brass Prefect",
            "Test Long Rest",
        ],
    );
    let mut s = Script::new(sc.build());
    for n in [1, 3, 5] {
        assert!(s.can_cast("Test Long Rest"));
        enter_prefect(&mut s, n);
    }
    assert!(!s.can_cast("Test Long Rest"));
    for bad in [
        CHOOSE.replace("K:ETBReplacement:Other:PickValue\n", ""),
        CHOOSE.replace("Defined$ You", "Defined$ You | Min$ 1"),
        CHOOSE.replace("Defined$ You", "Defined$ You | Min$ 1 | Max$ 5"),
        CHOOSE.replace("Defined$ You", "Defined$ You | Random$ True"),
        CHOOSE.replace("Defined$ You", "Defined$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn an_alternative_cost_without_x_cannot_escape_a_banned_base_value() {
    let free = GROW
        .replace("Test Long Rest", "Test Gratis Rest")
        .replace("A:SP$", "K:Flashback:0\nA:SP$");
    for n in [1, 3] {
        let mut sc = scene(0, &[CHOOSE, &free]);
        sc.card(A, Hand, "Test Brass Prefect");
        sc.card(A, Graveyard, "Test Gratis Rest");
        let mut s = Script::new(sc.build());
        enter_prefect(&mut s, n);
        assert_eq!(s.can_cast_with("Test Gratis Rest"), n == 3);
    }
}
