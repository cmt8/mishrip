//! D-1151. Attack declaration taps versus costs and later effects.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, events::TapCause,
    mana::ManaType::Green, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Still Water";
const WATCH: &str = "Name:Test Still Water\nManaCost:2\nTypes:Enchantment\n\
 T:Mode$ Taps | ValidCard$ Creature.OppCtrl | Attacker$ False | OptionalDecider$ You | TriggerZones$ Battlefield | Execute$ Study | TriggerDescription$ Text.\n\
 SVar:Study:DB$ Draw | Defined$ You | NumCards$ 1\n\
 A:AB$ Tap | Cost$ 0 | ValidTgts$ Creature.withoutFlying | SpellDescription$ Text.\nOracle:Tap target creature without flying.";
const ELF: &str = "Name:Test Water Scout\nManaCost:1\nTypes:Creature Elf\nPT:2/1\n\
 A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const OWL: &str =
    "Name:Test Water Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nK:Flying\nOracle:Flying";
const SLEEP: &str = "Name:Test Water Dragon\nManaCost:0\nTypes:Creature Dragon\nPT:3/3\n\
 R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Rest | Description$ Text.\n\
 SVar:Rest:DB$ Tap | Defined$ Self | ETB$ True\nOracle:Text.";
fn scene(elf: &str, step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WATCH, elf, OWL, SLEEP], &[]),
        1151,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(B, Battlefield, NAME);
    sc.turn(A, step);
    sc
}
#[test]
fn declaration_tap_is_excluded_but_a_vigilant_attacker_can_still_be_tapped() {
    for vigilant in [false, true] {
        let elf = if vigilant {
            ELF.replace("PT:2/1", "PT:2/1\nK:Vigilance")
        } else {
            ELF.to_owned()
        };
        let mut sc = scene(&elf, Step::BeginningOfCombat);
        let attacker = sc.card(A, Battlefield, "Test Water Scout");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(B, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("if it isn't being declared as an attacker"),
            "{text}"
        );
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(Response::Pick(vec![]));
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.object(attacker).tapped, !vigilant);
        s.pass().activate(NAME).target_object(attacker).pass_all();
        assert!(s.st.object(attacker).tapped);
        let cause = if vigilant {
            TapCause::Effect
        } else {
            TapCause::Attack
        };
        assert_eq!(
            s.count(
                |e| matches!(e,Event::Tapped{object,cause:c} if *object==attacker && *c==cause)
            ),
            1
        );
        assert_eq!(s.st.stack.len(), usize::from(vigilant));
        if vigilant {
            s.pass_all();
            assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, B));
            let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
            for game in [&mut s, &mut loaded] {
                game.pick("draw", |_, o| *o == OptionDesc::Accept);
                assert_eq!(game.st.player(B).drawn_this_turn, 1);
            }
            assert_eq!(s.st.state_hash(), loaded.st.state_hash());
        }
    }
}
#[test]
fn mana_taps_trigger_but_the_controller_can_decline() {
    let mut sc = scene(ELF, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Water Scout");
    let mut s = Script::new(sc.build());
    s.tap("Test Water Scout", Green);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, B));
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
}
#[test]
fn tapped_entry_another_tap_and_a_friendly_tap_do_not_trigger() {
    let mut sc = scene(ELF, Step::PrecombatMain);
    let own = sc.card(B, Battlefield, "Test Water Scout");
    let flying = sc.card(A, Battlefield, "Test Water Owl");
    sc.card(A, Hand, "Test Water Dragon");
    let mut s = Script::new(sc.build());
    s.cast("Test Water Dragon").pass_all();
    let dragon = s.find(A, Battlefield, "Test Water Dragon").unwrap();
    assert!(s.st.object(dragon).tapped && s.st.stack.is_empty());
    for target in [dragon, own] {
        s.pass().activate(NAME);
        assert!(!s.options().contains(&OptionDesc::Target {
            target: Target::Object(flying)
        }));
        s.target_object(target).pass_all();
        assert!(s.st.object(target).tapped && s.st.stack.is_empty());
    }
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
}
#[test]
fn reject_unimplemented_tap_restrictions() {
    for condition in [
        "True",
        "Maybe",
        "False | ValidCause$ Spell",
        "False | FirstTime$ True",
    ] {
        assert!(
            !forge_test_blockers(
                &WATCH.replace("Attacker$ False", &format!("Attacker$ {condition}"))
            )
            .is_empty()
        );
    }
}
