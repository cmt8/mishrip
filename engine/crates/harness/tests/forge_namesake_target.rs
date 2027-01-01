//! D-2018. A copied name controls both announcing and resolving a granted trigger.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Lake Mirror";
const GLASS:&str="Name:Test Lake Mirror
ManaCost:0
Types:Creature Bird
PT:1/2
K:ETBReplacement:Copy:Echo:Optional
SVar:Echo:DB$ Clone | Choices$ Creature.Other | IntoPlayTapped$ True | AddTriggers$ Spill | AddSVars$ Sink | SpellDescription$ Text.
SVar:Spill:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Self | Execute$ Sink | TriggerDescription$ Text.
SVar:Sink:DB$ Destroy | ValidTgts$ Creature.Other+sameName | TargetMin$ 0 | TargetMax$ 1 | TgtPrompt$ Select an echo
Oracle:Text.";
const GULL: &str = "Name:Test High Gull\nManaCost:3\nTypes:Creature Bird\nPT:3/3\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FISH: &str = "Name:Test Red Fish\nManaCost:2\nTypes:Creature Fish\nPT:1/2\nOracle:";
const BOUNCE: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn game(copy: bool) -> (Script, ObjectId, ObjectId, ObjectId, ObjectId) {
    assert_eq!(forge_test_blockers(GLASS), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GLASS, GULL, FISH, BOUNCE], &[]),
        2018,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Hand, &[NAME, "Test Lift"]);
    let original = sc.card(B, Battlefield, "Test High Gull");
    let twin = sc.card(A, Battlefield, "Test High Gull");
    let fish = sc.card(A, Battlefield, "Test Red Fish");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("enter tapped")
            && text.contains("up to one other target creature with the same name"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    let choice = if copy {
        OptionDesc::Card { card: original }
    } else {
        OptionDesc::Decline
    };
    s.pick("copy or decline", |_, o| *o == choice);
    let mirror = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(s.st.object(mirror).tapped, copy);
    (s, mirror, original, twin, fish)
}

#[test]
fn any_other_namesake_is_legal_even_if_the_controller_differs() {
    let (mut s, mirror, original, twin, _) = game(true);
    assert_eq!(chars(&s.st, mirror).name, "Test High Gull");
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert_eq!(s.options().len(), 2);
    for id in [original, twin] {
        assert!(s.has(|_, o| *o
            == OptionDesc::Target {
                target: Target::Object(id)
            }));
    }
    s.target_object(original);
    s.cast("Test Lift").target_object(mirror).pass_all();
    assert!(s.find(A, Hand, NAME).is_some());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.find(B, Graveyard, "Test High Gull").is_some());
        assert!(g.st.still_there(twin));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn recheck_both_names_when_the_trigger_resolves() {
    for change_source in [true, false] {
        let (mut s, mirror, _, twin, fish) = game(true);
        s.target_object(twin);
        let change = if change_source { mirror } else { twin };
        s.pick(
            "copy a fish",
            |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==change),
        );
        s.target_object(fish).pass_all();
        assert_eq!(chars(&s.st, change).name, "Test Red Fish");
        s.pass_all();
        assert!(s.st.still_there(twin));
    }
}
#[test]
fn copying_and_targeting_are_independent_choices() {
    let (s, mirror, _, _, _) = game(false);
    assert_eq!(chars(&s.st, mirror).name, NAME);
    assert!(s.st.stack.is_empty());
    let (mut s, _, original, twin, _) = game(true);
    s.respond(Response::Pick(vec![])).pass_all();
    assert!(s.st.still_there(original) && s.st.still_there(twin));
}
#[test]
fn reject_different_events_target_counts_and_extra_instructions() {
    for bad in [
        GLASS.replace("Origin$ Any", "Origin$ Graveyard"),
        GLASS.replace("TargetMin$ 0", "TargetMin$ 1"),
        GLASS.replace("TargetMax$ 1", "TargetMax$ 2"),
        GLASS.replace("DB$ Destroy", "DB$ Destroy | NoRegen$ True"),
        GLASS.replace("Creature.Other+sameName", "Creature.sameName"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
