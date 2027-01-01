//! D-1240. See docs/rules-notes/d1240-exiled-attacker.md.
use card_model::{FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    events::StackExit,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BIRD: &str = r#"Name:Test Starling
ManaCost:3
Types:Legendary Creature Bird
PT:2/2
K:Flying
K:Haste
A:AB$ GainLife | Cost$ T Exile<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.
T:Mode$ AttackerUnblocked | ValidCard$ Creature.Legendary+YouCtrl | TriggerZones$ Exile | Execute$ Join | TriggerDescription$ Text.
SVar:Join:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Self | Attacking$ True
Oracle:When a legendary creature of yours attacks unblocked, if this card is exiled, put it onto the battlefield attacking."#;
const NAME: &str = "Test Starling";
const KNIGHT: &str = "Test Birch Knight";
const SCOUT: &str = "Test Birch Scout";
const FOX: &str = "Test Birch Fox";
fn scene() -> Scenario {
    let legend =
        |name| format!("Name:{name}\nManaCost:3\nTypes:Legendary Creature Human\nPT:3/3\nOracle:");
    let fox = "Name:Test Birch Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/4\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BIRD, &legend(KNIGHT), &legend(SCOUT), fox], &[]),
        1240,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc
}
fn attack(s: &mut Script, id: ObjectId, who: PlayerId) {
    s.pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,defender} if *attacker==id&&*defender==who),
    );
}
#[test]
fn two_instances_choose_an_independent_defender_and_recheck_the_exiled_object() {
    let mut sc = scene();
    let knight = sc.card(A, Battlefield, KNIGHT);
    let scout = sc.card(A, Battlefield, SCOUT);
    let old = sc.card(A, Exile, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(old)).join(" ");
    assert!(
        text.contains("isn't blocked, if this card is exiled")
            && text.contains("battlefield attacking"),
        "{text}"
    );
    s.pass_all();
    attack(&mut s, knight, B);
    attack(&mut s, scout, B);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    let new = s.find(A, Battlefield, NAME).unwrap();
    assert_ne!(old, new);
    assert_eq!(s.kind(), ChoiceKind::ChooseDefender { attacker: new });
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        attack(game, new, C);
        assert!(!game.st.object(new).tapped);
        let info = game
            .st
            .combat
            .as_ref()
            .unwrap()
            .attackers
            .iter()
            .find(|a| a.attacker == new)
            .unwrap();
        assert_eq!(info.defender, C);
        assert!(!info.blocked);
        assert_eq!(
            game.count(|e| matches!(e,Event::AttackerDeclared{attacker,..} if *attacker==new)),
            0
        );
        // The same physical card in exile again is a new object.
        game.activate(NAME).pay().pass_all();
        let later = game.find(A, Exile, NAME).unwrap();
        assert_ne!(later, old);
        game.pass_all();
        assert_eq!(game.find(A, Exile, NAME), Some(later));
        assert_eq!(
            game.count(|e| matches!(
                e,
                Event::AbilityRemoved {
                    reason: StackExit::ConditionFalse,
                    ..
                }
            )),
            1
        );
        assert!(game.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn only_public_exile_owned_by_the_attacker_watches() {
    let mut sc = scene();
    let knight = sc.card(A, Battlefield, KNIGHT);
    sc.card(A, Graveyard, NAME);
    sc.card(C, Exile, NAME);
    let hidden = sc.card(A, Exile, NAME);
    sc.st.objects.get_mut(&hidden).unwrap().face_down = Some(FaceDown::Hideaway);
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, knight, B);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::DeclareBlockers);
    assert!(s.st.stack.is_empty());
}
#[test]
fn a_blocked_legend_and_an_unblocked_nonlegend_do_not_count() {
    let mut sc = scene();
    let knight = sc.card(A, Battlefield, KNIGHT);
    let fox = sc.card(A, Battlefield, FOX);
    sc.card(A, Exile, NAME);
    sc.card(B, Battlefield, FOX);
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, knight, B);
    attack(&mut s, fox, C);
    s.pass_all();
    s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }));
    assert!(s.st.stack.is_empty());
}
#[test]
fn activated_before_blockers_the_card_can_join_the_attack() {
    let mut sc = scene();
    let knight = sc.card(A, Battlefield, KNIGHT);
    sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().pass_all();
    assert!(s.find(A, Exile, NAME).is_some());
    s.pass_all();
    attack(&mut s, knight, B);
    s.pass_all().pass_all();
    let new = s.find(A, Battlefield, NAME).unwrap();
    attack(&mut s, new, C);
    assert_eq!(s.st.player(A).life, 41);
}
#[test]
fn reject_other_zones_subjects_or_intervening_conditions() {
    for bad in [
        BIRD.replace("TriggerZones$ Exile", "TriggerZones$ Battlefield"),
        BIRD.replace("Defined$ Self", "Defined$ TriggeredAttacker"),
        BIRD.replace("Attacking$ True", "Attacking$ False"),
        BIRD.replace("Attacking$ True", "Attacking$ True | Tapped$ True"),
        BIRD.replace("is exiled, put", "is untapped, put"),
        BIRD.replace("Legendary+YouCtrl", "Legendary+OppCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn exiling_after_declaration_is_too_late() {
    let mut sc = scene();
    let knight = sc.card(A, Battlefield, KNIGHT);
    sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s, knight, B);
    s.respond(Response::Pick(vec![]));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::DeclareBlockers);
    assert!(s.st.stack.is_empty());
    s.activate(NAME).pay().pass_all();
    assert!(s.find(A, Exile, NAME).is_some());
    assert!(s.st.stack.is_empty());
}
