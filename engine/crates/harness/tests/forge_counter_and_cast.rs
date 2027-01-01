//! D-2187. See docs/rules-notes/d2187-counter-and-cast.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BIRD: &str = "Name:Test Cloud Jay\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Flash\n\
 T:Mode$ ChangesZone | ValidCard$ Card.wasCastByYou+Self | Destination$ Battlefield | Execute$ Catch | TriggerDescription$ Text.\n\
 SVar:Catch:DB$ Counter | TargetType$ Spell | ValidTgts$ Card | RememberCountered$ True | Destination$ Exile | SubAbility$ Try\n\
 SVar:Try:DB$ Play | Valid$ Card.nonLand+IsRemembered | ValidSA$ Spell | ValidZone$ Exile | WithoutManaCost$ True | Controller$ You | Optional$ True | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const SONG: &str = "Name:Test Sky Song\nManaCost:G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Sky Bell\nManaCost:0\nTypes:Artifact\n\
 A:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Instant.YouCtrl,Sorcery.YouCtrl | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell you control. You may choose new targets for the copy.";
fn scene(copy: bool, protected: bool) -> Script {
    let song = if protected {
        SONG.replace("Oracle:","R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nOracle:")
    } else {
        SONG.into()
    };
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[BIRD, &song, ECHO], &[]),
        2187,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Battlefield, "Test Sky Bell");
    sc.card(A, Hand, "Test Sky Song");
    let jay = sc.card(B, Hand, "Test Cloud Jay");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(jay)).join(" ");
    assert!(
        text.contains("counter target spell")
            && text.contains("exile")
            && text.contains("without paying"),
        "{text}"
    );
    s.cast("Test Sky Song").pay();
    if copy {
        s.activate("Test Sky Bell")
            .target("Test Sky Song")
            .pass_all();
    }
    let spell = s.st.stack.last().unwrap().id;
    s.pass()
        .cast("Test Cloud Jay")
        .pass_all()
        .target_object(spell)
        .pass_all();
    s
}
#[test]
fn cr_608_2g_caster_may_take_the_opponents_sorcery_during_resolution() {
    let mut s = scene(false, false);
    let card = s.find(A, Exile, "Test Sky Song").unwrap();
    assert_eq!(s.who(), B);
    assert_eq!(s.options(), [OptionDesc::Card { card }]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    saved.respond(Response::Pick(vec![]));
    assert!(saved.st.still_there(card) && saved.st.stack.is_empty());
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.stack[0].controller, B);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 23);
    assert!(s.find(A, Graveyard, "Test Sky Song").is_some());
}
#[test]
fn cr_701_6_ignored_counter_and_copy_supply_no_exiled_card() {
    for (copy, protected) in [(false, true), (true, false)] {
        let mut s = scene(copy, protected);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.zones.exile.is_empty());
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 23);
    }
}
#[test]
fn reject_mismatched_destinations_and_cast_permissions() {
    for card in [
        BIRD.replace("Destination$ Exile", "Destination$ Hand"),
        BIRD.replace("Controller$ You", "Controller$ Opponent"),
        BIRD.replace("Optional$ True", "Optional$ False"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
