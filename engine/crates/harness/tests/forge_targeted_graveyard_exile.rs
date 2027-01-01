//! D-1759. See docs/rules-notes/d1759-targeted-graveyard-exile.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Fog Prism";
const PRISM: &str = "Name:Test Fog Prism\nManaCost:2\nTypes:Artifact\n\
A:AB$ ChangeZoneAll | Cost$ T Sac<1/CARDNAME> | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Player | ChangeType$ Card | SpellDescription$ Text.\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | OptionalDecider$ TriggeredCardController | Execute$ Read | TriggerDescription$ Text.\n\
SVar:Read:AB$ Draw | Cost$ U | NumCards$ 2\nOracle:Text.";
const FOG: &str = "Name:Test Fog Note\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[PRISM, FOG], &[]),
        1759,
    );
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Island");
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn the_draw_resolves_first_and_a_response_also_goes_to_exile() {
    for pay in [false, true] {
        let mut sc = scene();
        sc.card(A, Graveyard, "Swamp");
        sc.card(B, Graveyard, "Forest");
        sc.card(B, Hand, "Test Fog Note");
        let mut s = Script::new(sc.build());
        let before = s.st.zones.list(Library, B).to_vec();
        s.activate(NAME).target_player(B);
        assert_eq!(s.st.stack.len(), 2);
        assert!(s.find(A, Graveyard, NAME).is_some());
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::PayUnlessCost, A));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            if pay {
                g.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
            } else {
                g.pick("decline", |_, o| *o == OptionDesc::Decline);
            }
            assert_eq!(g.st.zones.list(Hand, A).len(), if pay { 2 } else { 0 });
            assert!(g.find(B, Graveyard, "Forest").is_some());
            g.pass().cast("Test Fog Note").pass_all().pass_all();
            assert_eq!(g.st.zones.list(Exile, B).len(), 2);
            assert!(g.find(B, Exile, "Test Fog Note").is_some());
            assert_eq!(g.st.zones.list(Graveyard, A).len(), 2);
            assert_eq!(g.st.zones.list(Library, B), &before);
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 0);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn an_empty_graveyard_is_legal_even_before_the_sacrifice() {
    for target in [A, B] {
        let mut s = Script::new(scene().build());
        s.activate(NAME).target_player(target).pass_all();
        s.pick("skip", |_, o| *o == OptionDesc::Decline).pass_all();
        assert_eq!(s.find(A, Exile, NAME).is_some(), target == A);
        assert_eq!(s.find(A, Graveyard, NAME).is_some(), target == B);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { .. })), 0);
    }
}
#[test]
fn unreviewed_shuffle_flags_do_not_disappear() {
    let bad = PRISM.replace("ChangeType$ Card", "ChangeType$ Card | Shuffle$ True");
    assert!(
        forge_test_blockers(&bad)
            .iter()
            .any(|b| b.contains("Shuffle"))
    );
}
