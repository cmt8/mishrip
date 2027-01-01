//! D-485. CR 607.2f, 614.12. The two words identify linked printed abilities.
use card_model::{ChoiceOf, Chosen};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Crossroads";
const ROUTES: &str = "Name:Test Crossroads\nManaCost:0\nTypes:Enchantment\n\
 K:ETBReplacement:Other:Route\n\
 SVar:Route:DB$ GenericChoice | Choices$ Sunrise,Sunset | Defined$ You | SetChosenMode$ True | ShowChoice$ ExceptSelf | SpellDescription$ Text.\n\
 SVar:Sunrise:DB$ Pump | SpellDescription$ Sunrise\n\
 SVar:Sunset:DB$ Pump | SpellDescription$ Sunset\n\
 S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.ChosenModeSunrise | AddStaticAbility$ Echo | Description$ Text.\n\
 S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.ChosenModeSunset | AddTrigger$ Read | Description$ Text.\n\
 SVar:Echo:Mode$ Panharmonicon | ValidMode$ Attacks,AttackersDeclared,AttackersDeclaredOneTarget | ValidCard$ Permanent.YouCtrl | ValidCause$ Creature | Secondary$ True | Description$ Text.\n\
 SVar:Read:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Study | Secondary$ True | TriggerDescription$ Text.\n\
 SVar:Study:DB$ Draw | NumCards$ 1\nOracle:Text.";
const RUNNER: &str = "Name:Test Relay Hare\nManaCost:1\nTypes:Creature Rabbit\nPT:1/1\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Pack | TriggerDescription$ Text.\n\
 SVar:Pack:DB$ Draw | NumCards$ 1\nOracle:Text.";
const MOVE: &str = "Name:Test Trail Change\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const FOOD: &str = "Name:Test Trail Lunch\nManaCost:0\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[ROUTES, RUNNER, MOVE, FOOD], &[]),
        485,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn pick(s: &mut Script, word: &str) {
    s.pick(
        word,
        |_, o| matches!(o,OptionDesc::Word(choice) if choice.word().text()==word),
    );
}
fn entry(s: &mut Script, word: &str) {
    s.cast(NAME).pass_all();
    pick(s, word);
}
#[test]
fn cr_614_12a_public_selection_before_entry_recorded_across_reload() {
    let mut s = Script::new(setup().build());
    let card = s.find(A, Hand, NAME).unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(card)).join(" ");
    for expected in ["choose Sunrise or Sunset", "• Sunrise —", "• Sunset —"] {
        assert!(text.contains(expected), "{text}");
    }
    s.cast(NAME).pass_all();
    assert!(matches!(
        s.kind(),
        ChoiceKind::Choose {
            what: ChoiceOf::Words(_),
            ability: Some(_),
            ..
        }
    ));
    assert_eq!(s.who(), A);
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(s.find(A, Battlefield, NAME).is_none());
    assert_eq!(s.options().len(), 2);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        pick(g, "Sunrise");
        let id = g.find(A, Battlefield, NAME).unwrap();
        assert!(
            matches!(g.st.object(id).chosen.as_slice(),[Chosen::Word(choice)] if choice.word().text()=="Sunrise")
        );
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(save_json(&s.st), save_json(&restored.st));
}

#[test]
fn cr_603_2d_the_additional_attack_trigger_requires_the_first_word() {
    for (word, n) in [("Sunrise", 2), ("Sunset", 1)] {
        let mut sc = setup();
        sc.card(A, Battlefield, "Test Relay Hare");
        let mut s = Script::new(sc.build());
        entry(&mut s, word);
        s.pass_all().pass_all();
        s.pick(
            "attack",
            |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==B),
        );
        while s.kind() == ChoiceKind::OrderTriggers {
            s.respond(Response::Order((0..s.options().len()).collect()));
        }
        assert_eq!(s.st.stack.len(), n);
        for _ in 0..n {
            s.pass_all();
        }
        assert_eq!(s.st.zones.hands[0].len(), n);
    }
}

#[test]
fn cr_607_2f_separate_permanents_remember_separate_words() {
    let mut sc = setup();
    sc.cards(A, Hand, &[NAME, "Test Trail Lunch"]);
    let mut s = Script::new(sc.build());
    entry(&mut s, "Sunrise");
    entry(&mut s, "Sunset");
    s.cast("Test Trail Lunch").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 1);
}

#[test]
fn cr_400_7_a_returning_card_makes_a_new_choice() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Test Trail Change", "Test Trail Lunch"]);
    let mut s = Script::new(sc.build());
    entry(&mut s, "Sunset");
    s.cast("Test Trail Change").target(NAME).pass_all();
    let fresh = s.find(A, Hand, NAME).unwrap();
    assert!(s.st.object(fresh).chosen.is_empty());
    entry(&mut s, "Sunrise");
    s.cast("Test Trail Lunch").pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.st.zones.hands[0].is_empty());
}

#[test]
fn reject_unlinked_words_or_hidden_actions() {
    for bad in [
        ROUTES.replace("ChosenModeSunset", "ChosenModeNight"),
        ROUTES.replace("Sunrise,Sunset", "Sunrise,Sunrise"),
        ROUTES.replace("Sunrise,Sunset", "Sunrise,Sunset,Night"),
        ROUTES.replace("SetChosenMode$ True", "SetChosenMode$ False"),
        ROUTES.replace("Defined$ You", "Defined$ Opponent"),
        ROUTES.replace(
            "DB$ Pump | SpellDescription$ Sunrise",
            "DB$ Pump | NumAtt$ 1 | SpellDescription$ Sunrise",
        ),
        ROUTES.replace("SpellDescription$ Sunset", "SpellDescription$ Other"),
        ROUTES.replace("K:ETBReplacement:Other:Route\n", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
