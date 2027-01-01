//! D-1290. Decide who will control an entrant before copy effects.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const GIFT:&str="Name:Test Guest
ManaCost:0
Types:Creature Raven
PT:2/2
R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ Ask | Layer$ Control | Description$ Text.
SVar:Ask:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | ChoiceTitle$ Pass it | AILogic$ Curse | SubAbility$ Put
SVar:Put:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Battlefield | Defined$ ReplacedCard | GainControl$ ChosenPlayer | SubAbility$ Clean
SVar:Clean:DB$ Cleanup | ClearChosenPlayer$ True
Oracle:Text.";
const MIRROR: &str = "Name:Test Reflection\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Fern Fox\nManaCost:0\nTypes:Creature Fox\nPT:3/4\nOracle:";
fn scene(script: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[script, MIRROR, FOX], &[]),
        1290,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Hand, &["Test Guest", "Test Reflection"]);
    sc
}
fn choose(s: &mut Script, p: PlayerId) {
    assert_eq!(s.kind(), ChoiceKind::ChoosePlayer);
    s.pick("opponent", |_, o| *o == OptionDesc::Player { player: p });
}
#[test]
fn the_original_controller_chooses_and_the_recipient_makes_the_next_entry_decision() {
    let sc = scene(&GIFT.replace("PT:2/2", "PT:2/2\nK:Riot"));
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, "Test Guest").unwrap();
    assert!(
        rules_text(s.st.card_def(id))
            .join(" ")
            .contains("under the control of an opponent")
    );
    s.cast("Test Guest").pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChoosePlayer, A));
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Player { player: B },
            OptionDesc::Player { player: C }
        ]
    );
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    choose(&mut s, C);
    assert_eq!(s.who(), C);
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    s.respond(Response::Pick(vec![0]));
    let id = s.find(A, Battlefield, "Test Guest").unwrap();
    assert_eq!(chars(&s.st, id).controller, C);
}
#[test]
fn control_precedes_copy_even_if_copying_removes_the_ability() {
    let mut sc=scene(&GIFT.replace("PT:2/2","PT:2/2\nK:ETBReplacement:Copy:Pick:Optional\nSVar:Pick:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text."));
    let fox = sc.card(B, Battlefield, "Test Fern Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Guest").pass_all();
    choose(&mut s, C);
    assert_eq!(s.who(), C);
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: fox });
    let id = s.find(A, Battlefield, "Test Guest").unwrap();
    assert_eq!(chars(&s.st, id).controller, C);
    assert!(chars(&s.st, id).has_subtype("Fox"));
}
#[test]
fn token_copy_belongs_to_the_creator_and_enters_under_the_chosen_players_control() {
    let mut sc = scene(&GIFT.replace(
        " | SubAbility$ Clean\nSVar:Clean:DB$ Cleanup | ClearChosenPlayer$ True",
        "",
    ));
    let guest = sc.card(B, Battlefield, "Test Guest");
    let mut s = Script::new(sc.build());
    s.cast("Test Reflection").target_object(guest).pass_all();
    assert_eq!(s.who(), A);
    choose(&mut s, C);
    let id =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.st.object(id).is_token)
            .unwrap();
    assert_eq!(s.st.object(id).owner, A);
    assert_eq!(chars(&s.st, id).controller, C);
    assert_eq!(
        s.count(|e| matches!(e,Event::TokenCreated{object,controller:A,..} if *object==id)),
        1
    );
}
#[test]
fn reject_variants_that_need_other_semantics() {
    for bad in [
        GIFT.replace("Player.Opponent", "Player"),
        GIFT.replace("ChosenPlayer | SubAbility", "You | SubAbility"),
        GIFT.replace("Card.Self", "Creature"),
        GIFT.replace("Origin$ All", "Origin$ Hand"),
        GIFT.replace("ClearChosenPlayer$ True", "ClearChosenPlayer$ False"),
        GIFT.replace("Layer$ Control", "Layer$ Control | Optional$ True"),
        GIFT.replace("Hidden$ True", "Hidden$ True | Tapped$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
