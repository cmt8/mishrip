//! D-508. See docs/rules-notes/d508-creature-activation-mana.md.
use engine_core::mana::ManaType::{Blue, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{Event, GameConfig, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DISC: &str = "Name:Test Prism Disc\nManaCost:3\nTypes:Artifact\nS:Mode$ ManaConvert | ValidPlayer$ You | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ValidSA$ Activated | ManaConversion$ AnyType->AnyColor | Description$ Text.\nOracle:Text.";
const TAP: &str = "Name:Test Classmate\nManaCost:W\nTypes:Creature Wizard\nPT:1/2\nA:AB$ Draw | Cost$ U | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LENS: &str = "Name:Test Prism Conduit\nManaCost:2\nTypes:Creature Wizard\nPT:1/2\nA:AB$ Mana | Cost$ W T | Produced$ U U | SpellDescription$ Text.\nOracle:Text.";
const WORD: &str = "Name:Test Words\nManaCost:U U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(ability: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[DISC, ability, WORD], &[]),
        508,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Prism Disc");
    sc.card(A, Battlefield, "Forest");
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn artifact(card: &str) -> String {
    card.replace("Types:Creature Wizard\nPT:1/2", "Types:Artifact")
}
#[test]
fn cr_109_2_only_a_creature_permanent() {
    for (card, legal) in [
        (TAP.to_string(), true),
        (artifact(TAP), false),
        (TAP.replace("Cost$ U", "Cost$ C"), false),
    ] {
        let mut sc = scene(&card);
        sc.card(A, Hand, "Test Classmate");
        let id = sc.card(A, Battlefield, "Test Classmate");
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast("Test Classmate"));
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id)),
            legal
        );
        if legal {
            s.activate("Test Classmate");
            assert!(player_view(&s.st, B).decision.is_none());
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut replay] {
                g.tap("Forest", Green).pass_all();
                assert_eq!(
                    g.count(|e| matches!(e,Event::ManaPaid{player:A,mana,..}if mana==&[Green])),
                    1
                );
            }
            assert_eq!(save_json(&s.st), save_json(&replay.st));
        }
    }
}
#[test]
fn cr_605_3_activation_only_spending_while_casting_a_spell() {
    for (producer, legal) in [(LENS.to_string(), true), (artifact(LENS), false)] {
        let mut sc = scene(&producer);
        sc.card(A, Battlefield, "Test Prism Conduit");
        sc.card(A, Hand, "Test Words");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Words"), legal);
        if legal {
            s.cast("Test Words")
                .tap("Forest", Green)
                .tap("Test Prism Conduit", Blue)
                .pay()
                .pass_all();
            assert_eq!(s.st.player(A).life, 21);
        }
    }
}
#[test]
fn refuse_unhandled_activation_scopes() {
    for bad in [
        DISC.replace("+inZoneBattlefield", ""),
        DISC.replace("AnyType->AnyColor", "AnyType->AnyType"),
        DISC.replace("Activated", "Spell"),
        DISC.replace("You |", "Opponent |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn cr_607_2a_the_bearer_activates_a_linked_ability() {
    let box_card=DISC.replace("Oracle:Text.","S:Mode$ Continuous | Affected$ Creature.YouCtrl+counters_GE1_P1P1 | EffectZone$ Battlefield | GainsAbilitiesOf$ Creature.ExiledWithSource | GainsAbilitiesOfZones$ Exile | Description$ Text.\n\
A:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Exile | RememberChanged$ True | ValidTgts$ Card | SubAbility$ Watch | SpellDescription$ Text.\n\
SVar:Watch:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Creature | ConditionCompare$ GE1 | Execute$ Grow | SubAbility$ Clean | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | ValidTgts$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ 1\n\
SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile target card from a graveyard. When a creature card is exiled this way, put a +1/+1 counter on target creature you control.");
    let cub = "Name:Test Cub Golem\nManaCost:1\nTypes:Creature Golem\nPT:1/1\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&box_card, cub, TAP], &[]),
        508,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(
        A,
        Battlefield,
        &["Test Prism Disc", "Forest", "Test Cub Golem"],
    );
    sc.card(B, engine_core::zones::Zone::Graveyard, "Test Classmate");
    sc.turn(A, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.activate("Test Prism Disc")
        .target("Test Classmate")
        .pass_all()
        .target("Test Cub Golem")
        .pass_all();
    s.activate("Test Cub Golem").tap("Forest", Green).pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::ManaPaid{player:A,mana,..}if mana==&[Green])),
        1
    );
}
