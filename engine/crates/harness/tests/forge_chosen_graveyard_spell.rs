//! D-1616. See docs/rules-notes/d1616-chosen-graveyard-spell.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GRANT:&str="Name:Test Mist Archive
ManaCost:0
Types:Instant
A:SP$ Surveil | Amount$ 2 | SubAbility$ Mark | SpellDescription$ Text.
SVar:Mark:DB$ ChooseCard | Choices$ Instant.YouCtrl,Sorcery.YouCtrl | ChoiceZone$ Graveyard | Mandatory$ True | SubAbility$ Permit
SVar:Permit:DB$ Effect | RememberObjects$ ChosenCard | StaticAbilities$ Play | ExileOnMoved$ Stack | ReplacementEffects$ Watch
SVar:Play:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered+nonLand | AffectedZone$ Graveyard | Description$ Text.
SVar:Watch:Event$ Moved | ValidCard$ Card.IsRemembered | Origin$ Stack | Destination$ Graveyard | ReplaceWith$ Redirect | Description$ Text.
SVar:Redirect:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ Stack | Destination$ Exile
Oracle:Text.";
const SONG: &str = "Name:Test Quiet Song\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const RITE: &str = "Name:Test Quiet Rite\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Quiet Denial\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Quiet Echo\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | TargetType$ Spell | ValidTgts$ Card | Origin$ Stack | Destination$ Hand | TgtZone$ Stack | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GRANT, SONG, RITE, STOP, BOUNCE], &[]),
        1616,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.card(A, Hand, "Test Mist Archive");
    sc.card(A, Graveyard, "Forest");
    sc.card(B, Graveyard, "Test Quiet Rite");
    sc.card(B, Hand, "Test Quiet Denial");
    sc.card(A, Hand, "Test Quiet Echo");
    sc.card(A, Library, "Test Quiet Song");
    sc
}
fn routes(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ZoneCast { card, .. } => Some(*card),
            _ => None,
        })
        .collect()
}
fn surveil(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let spell = s.find(A, Hand, "Test Mist Archive").unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("choose an instant or sorcery card in your graveyard")
            && text.contains("cast that card this turn")
            && text.contains("exile it instead"),
        "{text}"
    );
    s.cast("Test Mist Archive").pass_all();
    assert_eq!(s.kind(), ChoiceKind::SurveilGraveyard);
    assert!(player_view(&s.st, B).decision.is_none());
    s
}
fn mill(s: &mut Script) {
    s.pick(
        "surveil",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Quiet Song"),
    );
}
#[test]
fn choose_after_surveilling_and_exile_only_the_spell_cast_this_way() {
    for counter in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Island");
        let old = sc.card(A, Graveyard, "Test Quiet Rite");
        let mut s = surveil(sc);
        mill(&mut s);
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        let id = s.find(A, Graveyard, "Test Quiet Song").unwrap();
        assert_eq!(s.options().len(), 2);
        assert!(s.decision().validate(&Response::Pick(vec![])).is_err());
        for card in [id, old] {
            assert!(s.options().contains(&OptionDesc::Card { card }));
        }
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pick("choose", |_, o| *o == OptionDesc::Card { card: id });
            assert_eq!(routes(g), [id]);
            assert_eq!(g.st.object(old).zone, Graveyard);
            g.pick(
                "cast",
                |_, o| matches!(o,OptionDesc::ZoneCast{card,..} if *card==id),
            );
            assert_eq!(g.kind(), ChoiceKind::PayMana);
            g.pay();
            if counter {
                g.pass().cast("Test Quiet Denial").target("Test Quiet Song");
            }
            g.pass_all();
            assert_eq!(g.st.player(A).life, if counter { 40 } else { 43 });
            assert!(g.find(A, Exile, "Test Quiet Song").is_some());
            assert!(g.find(A, Graveyard, "Test Mist Archive").is_some());
            assert!(routes(g).is_empty());
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn a_return_to_hand_is_not_a_graveyard_destination() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Island");
    let mut s = surveil(sc);
    mill(&mut s);
    s.pick("cast", |_, o| matches!(o, OptionDesc::ZoneCast { .. }))
        .pay()
        .cast("Test Quiet Echo")
        .target("Test Quiet Song")
        .pass_all();
    assert!(s.find(A, Hand, "Test Quiet Song").is_some());
    assert!(routes(&s).is_empty());
}
#[test]
fn no_free_cast_and_no_permission_for_the_resolving_spell_itself() {
    let mut s = surveil(scene());
    mill(&mut s);
    assert!(routes(&s).is_empty());
    let mut s = surveil(scene());
    s.pick(
        "land",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Island"),
    );
    assert!(routes(&s).is_empty());
}
#[test]
fn normal_sorcery_timing_applies_and_the_permission_expires() {
    let mut sc = scene();
    sc.turn(A, Step::Upkeep);
    let rite = sc.card(A, Graveyard, "Test Quiet Rite");
    let mut s = surveil(sc);
    s.pick(
        "land",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Island"),
    );
    assert!(routes(&s).is_empty());
    let mut seen = false;
    let mut next = false;
    for _ in 0..128 {
        if s.st.turn.active == B {
            next = true;
        }
        if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain && s.who() == A {
            if next {
                break;
            }
            seen = true;
            assert_eq!(routes(&s), [rite]);
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            kind => panic!("{kind:?}"),
        }
    }
    assert!(seen && next);
    assert_eq!(
        (s.st.turn.active, s.st.turn.step, s.who()),
        (A, Step::PrecombatMain, A)
    );
    assert!(routes(&s).is_empty());
}
#[test]
fn require_one_chosen_card_and_the_full_replacement_and_duration() {
    for bad in [
        GRANT.replace("Mandatory$ True", "Mandatory$ False"),
        GRANT.replace("ChoiceZone$ Graveyard", "ChoiceZone$ Hand"),
        GRANT.replace("RememberObjects$ ChosenCard", "RememberObjects$ Targeted"),
        GRANT.replace("AffectedZone$ Graveyard", "AffectedZone$ Exile"),
        GRANT.replace("Destination$ Exile", "Destination$ Hand"),
        GRANT.replace("Origin$ Stack", "Origin$ All"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
