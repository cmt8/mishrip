//! D-2030. See docs/rules-notes/d2030-radiation-gain.md.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GROW: &str = "Name:Test Ash Lizard\nManaCost:2 G\nTypes:Creature Lizard\nPT:2/3\n\
 T:Mode$ DamageDoneOnce | ValidTarget$ Card.Self | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ Radiation | Defined$ You | Num$ 2 | SubAbility$ Grow\n\
 SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1\n\
 S:Mode$ GainLifeRadiation | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const HIT: &str = "Name:Test Ash Rain\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Ash Blight\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Ash Smoke\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Ash Blessing\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ N\nSVar:N:ReplaceCount$LifeGained/Twice\nOracle:Text.";
const BLOCK: &str = "Name:Test Ash Curse\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantGainLife | ValidPlayer$ Player | Description$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GROW, HIT, KILL, LOSS, DOUBLE, BLOCK], &[]),
        2030,
    );
    sc.turn(A, Step::Draw);
    sc.cards(A, Library, &["Island", "Test Ash Rain", "Forest"]);
    sc.library(B, "Island", 10);
    sc.cards(
        A,
        Hand,
        &["Test Ash Rain", "Test Ash Blight", "Test Ash Smoke"],
    );
    sc.card(B, Battlefield, "Test Ash Lizard");
    sc
}
fn finish(s: &mut Script) {
    s.pass_all();
    if s.kind() == ChoiceKind::OrderGraveyard {
        s.respond(Response::Order((0..s.options().len()).rev().collect()));
    }
    assert_eq!(s.st.zones.libraries[0].len(), 1);
    assert_eq!(s.st.player(A).counters_of(card_model::CounterKind::RAD), 1);
    assert_eq!(s.st.player(B).life, 40);
}

#[test]
fn cr729_1_gain_is_modified_once_and_counters_are_removed_independently() {
    for (others, life) in [
        (&[][..], 39),
        (&["Test Ash Lizard"][..], 39),
        (&["Test Ash Blessing"][..], 40),
        (&["Test Ash Curse"][..], 38),
    ] {
        let mut sc = setup();
        let source = sc.card(A, Battlefield, "Test Ash Lizard");
        sc.cards(A, Battlefield, others);
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(source))
                .join(" ")
                .contains("gain life from radiation")
        );
        s.cast("Test Ash Smoke").pass_all();
        assert_eq!(s.st.player(A).life, 38);
        s.cast("Test Ash Rain")
            .target_object(source)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.object(source).counters_of(PlusOne), 1);
        assert_eq!(s.st.player(A).counters_of(card_model::CounterKind::RAD), 2);
        s.pass_all();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            finish(g);
            assert_eq!(g.st.player(A).life, life);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn cr113_7a_damage_trigger_survives_but_the_static_rule_must_still_be_in_force() {
    for early in [true, false] {
        let mut sc = setup();
        let source = sc.card(A, Battlefield, "Test Ash Lizard");
        let mut s = Script::new(sc.build());
        s.cast("Test Ash Rain").target_object(source).pass_all();
        if early {
            s.cast("Test Ash Blight").target_object(source).pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).counters_of(card_model::CounterKind::RAD), 2);
        s.pass_all();
        if !early {
            s.cast("Test Ash Blight").target_object(source).pass_all();
        }
        finish(&mut s);
        assert_eq!(s.st.player(A).life, 39);
    }
}

#[test]
fn reject_unknown_radiation_scopes_and_conditions() {
    for bad in [
        GROW.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        GROW.replace(
            "ValidPlayer$ You",
            "ActiveZones$ Graveyard | ValidPlayer$ You",
        ),
        GROW.replace(
            "ValidPlayer$ You",
            "Condition$ Metalcraft | ValidPlayer$ You",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
