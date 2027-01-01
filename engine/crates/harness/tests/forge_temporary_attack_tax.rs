//! D-1065. Lasting per-attacker costs. CR 508.1d, 508.1h-j and 611.2a.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WALL: &str = "Name:Test Mist Wall\nManaCost:2\nTypes:Enchantment Saga\n\
K:Chapter:3:Gift,Shield,Gift\n\
SVar:Gift:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\n\
SVar:Shield:DB$ Effect | StaticAbilities$ Toll | Duration$ UntilYourNextTurn | SpellDescription$ Text.\n\
SVar:Toll:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 2 | Description$ Text.\n\
Oracle:Until your next turn, creatures can't attack you unless their controller pays {2} for each of those creatures.";
const FOX: &str = "Name:Test Mist Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:Text.";
const WIND: &str = "Name:Test Fresh Wind\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn until(s: &mut Script, who: PlayerId, step: Step) {
    for _ in 0..120 {
        if s.st.turn.active == who && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("no {step:?}");
}
#[test]
fn removing_the_saga_leaves_the_tax_on_attacks_against_its_controller_only() {
    for defender in [A, C] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[WALL, FOX, WIND], &[]),
            1065,
        );
        for p in [A, B, C] {
            sc.library(p, "Forest", 12);
        }
        sc.turn(A, Step::Draw);
        let wall = sc.card(A, Battlefield, "Test Mist Wall");
        sc.counters(wall, CounterKind::LORE, 1);
        sc.card(A, Hand, "Test Fresh Wind");
        let attacker = sc.card(B, Battlefield, "Test Mist Fox");
        sc.cards(B, Battlefield, &["Island", "Island"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(wall)).join(" ").to_lowercase();
        assert!(
            text.contains("until your next turn")
                && text.contains("unless")
                && text.contains("{2}"),
            "{text}"
        );
        s.pass_all()
            .pass_all()
            .cast("Test Fresh Wind")
            .target_object(wall)
            .pass_all();
        assert!(s.find(A, Graveyard, "Test Mist Wall").is_some());
        assert_eq!(s.st.lasting.len(), 1);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        until(&mut s, B, Step::BeginningOfCombat);
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
        let taxed = defender == A;
        assert_eq!(s.kind() == ChoiceKind::PayMana, taxed);
        if taxed {
            s.pay();
        }
        assert_eq!(
            s.events.iter().any(|e| matches!(
                e,
                Event::AttackCost {
                    player: B,
                    total: 2
                }
            )),
            taxed
        );
        until(&mut s, A, Step::Upkeep);
        assert!(s.st.lasting.is_empty());
        until(&mut s, B, Step::BeginningOfCombat);
        s.pass_all().pick("attack again", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: A,
            }
        });
        assert_ne!(s.kind(), ChoiceKind::PayMana);
    }
}
#[test]
fn reject_unrelated_costs_defenders_and_durations() {
    for bad in [
        WALL.replace("Cost$ 2", "Cost$ X"),
        WALL.replace("Target$ You", "Target$ Opponent"),
        WALL.replace("ValidCard$ Creature", "ValidCard$ Card.Self"),
        WALL.replace("Duration$ UntilYourNextTurn", "Duration$ Permanent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
