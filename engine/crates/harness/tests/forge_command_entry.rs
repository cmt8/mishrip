//! D-1082. An activation using a commander card in the command zone.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{self, *},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Watch Captain";
const CAPTAIN: &str = "Name:Test Watch Captain\nManaCost:5 U\nTypes:Legendary Creature Wizard\nPT:2/3\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Touch | OptionalDecider$ You | TriggerDescription$ Text.\n\
T:Mode$ DamageDone | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | Execute$ Touch | TriggerZones$ Battlefield | OptionalDecider$ You | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Touch:DB$ TapOrUntap | ValidTgts$ Permanent\n\
A:AB$ ChangeZone | Cost$ 1 U | ActivationZone$ Command | Origin$ Command | Destination$ Battlefield | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Signal Lost\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scenario(zone: Zone) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CAPTAIN, STOP], &[]),
        1082,
    );
    for p in [A, B] {
        sc.library(p, "Island", 8);
        sc.cards(p, Battlefield, &["Island"; 4]);
    }
    sc.turn(A, Step::PrecombatMain);
    let card = sc.commander(A, zone, NAME);
    let instance = sc.st.object(card).card_instance;
    sc.st.players[0].commander_casts.insert(instance, 3);
    sc.card(B, Hand, "Test Signal Lost");
    (sc, card)
}
fn can(s: &Script, source: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..}if *id==source))
}
#[test]
fn no_cast_or_tax_and_an_ordinary_targeted_entry_trigger() {
    let (sc, card) = scenario(Command);
    let mut s = Script::new(sc.build());
    let instance = s.st.object(card).card_instance;
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("{1}{U}: Put this card onto the battlefield from the command zone."),
        "{text}"
    );
    s.pass();
    assert!(!can(&s, card));
    s.pass();
    // Beginning of combat. The spell itself would need sorcery timing.
    assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
    s.activate(NAME).pay();
    assert_eq!(s.st.object(card).zone, Command);
    assert_eq!(s.st.stack.len(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    let on = s.find(A, Battlefield, NAME).unwrap();
    assert_ne!(on, card);
    assert!(s.st.is_commander(on));
    assert_eq!(s.st.player(A).commander_casts[&instance], 3);
    assert!(s.st.player(A).cast_this_turn.is_empty());
    s.target_object(on).pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::TapOrUntap {
            object: on,
            untap: false
        }
    );
    s.pick("tap", |_, o| *o == OptionDesc::Accept);
    assert!(s.st.object(on).tapped);
    assert!(!can(&s, on));
}
#[test]
fn activating_twice_only_moves_the_original_once() {
    let (sc, _) = scenario(Command);
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().activate(NAME).pay().pass_all();
    let on = s.find(A, Battlefield, NAME).unwrap();
    s.target_object(on)
        .pass_all()
        .pick("leave", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.find(A, Battlefield, NAME), Some(on));
    assert!(s.st.stack.is_empty());
}
#[test]
fn responding_to_the_ability_can_stop_the_move() {
    let (sc, card) = scenario(Command);
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().pass();
    let action = s.st.stack[0].id;
    s.cast("Test Signal Lost").target_object(action).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.find(A, Command, NAME), Some(card));
    assert!(can(&s, card));
}
#[test]
fn unavailable_outside_the_command_zone() {
    for zone in [Battlefield, Hand, Graveyard, Exile] {
        let (sc, card) = scenario(zone);
        assert!(!can(&Script::new(sc.build()), card));
    }
}
#[test]
fn unrelated_zone_costs_and_destinations_stay_blocked() {
    for bad in [
        CAPTAIN.replace("Origin$ Command", "Origin$ Hand"),
        CAPTAIN.replace("Cost$ 1 U", "Cost$ X U"),
        CAPTAIN.replace("Cost$ 1 U", "Cost$ T"),
        CAPTAIN.replace(
            "Origin$ Command | Destination$ Battlefield",
            "Origin$ Command | Destination$ Hand",
        ),
        CAPTAIN.replace(
            "ActivationZone$ Command",
            "ActivationZone$ Command | Tapped$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
