//! D-1601. See docs/rules-notes/d1601-reflexive-equipment.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BELL:&str = "Name:Test Fox Bell
ManaCost:0
Types:Enchantment
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Look | TriggerDescription$ Text.
SVar:Look:DB$ Dig | DigNum$ 3 | ChangeNum$ Any | ChangeValid$ Equipment | DestinationZone$ Battlefield | RestRandomOrder$ True | RememberChanged$ True | SubAbility$ Wait
SVar:Wait:DB$ ImmediateTrigger | Execute$ Host | ConditionDefined$ Remembered | ConditionPresent$ Equipment | ConditionCompare$ GE1 | TriggerDescription$ Text.
SVar:Host:DB$ ChooseCard | Choices$ Creature.Fox+YouCtrl | Amount$ 1 | ConditionDefined$ Remembered | ConditionPresent$ Equipment | ConditionCompare$ GE1 | SubAbility$ Put
SVar:Put:DB$ Attach | Choices$ Equipment.YouCtrl+IsRemembered | Defined$ ChosenCard | Optional$ True | SubAbility$ Finish
SVar:Finish:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True
Oracle:When this enters, look at the top three cards. You may put any number of Equipment cards among them onto the battlefield. Put the rest on the bottom in a random order. When you put one or more Equipment onto the battlefield this way, you may attach one of them to a Fox you control.";
const BOOT: &str =
    "Name:Test Fox Boot\nManaCost:2\nTypes:Artifact Equipment\nK:Equip:1\nOracle:Text.";
const GLOVE: &str =
    "Name:Test Fox Glove\nManaCost:2\nTypes:Artifact Equipment\nK:Equip:2\nOracle:Text.";
const FOX: &str =
    "Name:Test Fox Scout\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nK:Shroud\nOracle:Shroud";
const SAFE: &str = "Name:Test Fox Chief\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nK:Protection:Artifact:artifacts\nOracle:Protection from artifacts.";
const OWL: &str = "Name:Test Quiet Owl\nManaCost:2\nTypes:Creature Bird\nPT:1/3\nOracle:";
const TAKE: &str = "Name:Test Boot Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Boot Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BELL, BOOT, GLOVE, FOX, SAFE, OWL, TAKE, BREAK], &[]),
        1601,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Fox Bell");
    sc
}
fn look(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Fox Bell").unwrap())).join(" ");
    assert!(
        text.contains("one or more Equipment onto the battlefield this way")
            && text.contains("one of them to a Fox you control"),
        "{text}"
    );
    s.cast("Test Fox Bell").pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    s
}
#[test]
fn a_decline_is_private_and_does_not_trigger() {
    let mut views = Vec::new();
    for name in ["Forest", "Test Fox Glove"] {
        let mut sc = scene();
        sc.card(A, Library, name);
        let mut s = look(sc);
        views.push(player_view(&s.st, B));
        s.respond(Response::Pick(vec![]));
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.zones.list(Library, A).len(), 9);
    }
    assert_eq!(views[0], views[1]);
}
#[test]
fn a_single_reflexive_trigger_remembers_only_these_entrants() {
    let mut sc = scene();
    let old = sc.card(A, Battlefield, "Test Fox Glove");
    let hosts = sc.cards(A, Battlefield, &["Test Fox Scout"; 2]);
    sc.cards(A, Battlefield, &["Test Fox Chief", "Test Quiet Owl"]);
    sc.card(B, Battlefield, "Test Fox Scout");
    sc.cards(A, Library, &["Test Fox Glove", "Test Fox Boot", "Mountain"]);
    let mut s = look(sc);
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.zones.list(Library, A).len(), 9);
    let boot = s.find(A, Battlefield, "Test Fox Boot").unwrap();
    assert_eq!(s.st.object(boot).attached_to, None);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseEquipment { optional: true });
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Card { card: old }));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("boot", |_, o| *o == OptionDesc::Card { card: boot });
        assert_eq!(g.kind(), ChoiceKind::AuraHost);
        assert_eq!(g.options().len(), 2);
        g.pick("shrouded fox", |_, o| {
            *o == OptionDesc::Card { card: hosts[1] }
        });
        assert_eq!(g.st.object(boot).attached_to, Some(hosts[1]));
        assert_eq!(g.st.object(old).attached_to, None);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn you_can_respond_to_the_trigger_and_choose_on_resolution() {
    for (spell, attach) in [
        ("Test Boot Theft", true),
        ("Test Boot Theft", false),
        ("Test Boot Break", false),
    ] {
        let mut sc = scene();
        sc.card(B, Hand, spell);
        let host = sc.card(A, Battlefield, "Test Fox Scout");
        sc.card(A, Library, "Test Fox Boot");
        let mut s = look(sc);
        s.respond(Response::Pick(vec![0]));
        let boot = s.find(A, Battlefield, "Test Fox Boot").unwrap();
        s.pass()
            .cast(spell)
            .target_object(boot)
            .pass_all()
            .pass_all();
        if spell == "Test Boot Break" {
            assert!(!s.st.still_there(boot));
            assert!(s.st.stack.is_empty());
            assert_eq!(s.kind(), ChoiceKind::Priority);
            continue;
        }
        assert_eq!(chars(&s.st, boot).controller, B);
        assert_eq!(s.who(), A);
        assert_eq!(s.kind(), ChoiceKind::ChooseEquipment { optional: true });
        s.respond(Response::Pick(if attach { vec![0] } else { vec![] }));
        assert_eq!(s.st.object(boot).attached_to, attach.then_some(host));
    }
}
#[test]
fn unsupported_look_choices_and_trigger_conditions_are_rejected() {
    for bad in [
        BELL.replace("Any | ChangeValid", "All | ChangeValid"),
        BELL.replace("GE1", "GE2"),
        BELL.replace("Creature.Fox+YouCtrl", "Creature.Fox+OppCtrl"),
        BELL.replace("Equipment.YouCtrl+IsRemembered", "Equipment.YouCtrl"),
        BELL.replace("one of them", "one of them you control"),
        BELL.replace("Optional$ True", "Optional$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
