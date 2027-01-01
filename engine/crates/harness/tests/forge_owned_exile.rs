//! D-689. See docs/rules-notes/d689-exile-to-hand.md.
use card_model::{CardType, CounterKind, FaceDown};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WALKER: &str = "Name:Test Copper Walker\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
 A:AB$ ChangeZone | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | Origin$ Sideboard,Exile | Destination$ Hand | ChangeType$ Artifact.YouOwn | ChangeTypeDesc$ an artifact | ChangeNum$ 1 | Hidden$ True | Reveal$ True | SpellDescription$ Text.\nOracle:Text.";
const TEACH: &str = "Name:Test Copper Teacher\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\n\
 A:AB$ Animate | Cost$ AddCounter<1/LOYALTY> | TargetMin$ 0 | TargetMax$ 1 | Planeswalker$ True | ValidTgts$ Artifact.nonCreature | Power$ Size | Toughness$ Size | Types$ Artifact,Creature | Duration$ UntilYourNextTurn | SpellDescription$ Text.\n\
 SVar:Size:Targeted$CardManaCost\nOracle:Text.";
const SPELL: &str = "Name:Test Copper Call\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Sideboard,Exile | Destination$ Hand | ChangeType$ Card.Eldrazi+YouOwn | ChangeNum$ 1 | Hidden$ True | Reveal$ True | SpellDescription$ Text.\nOracle:Text.";
const TOOL: &str = "Name:Test Copper Horn\nManaCost:3\nTypes:Artifact\nOracle:";
const BEAST: &str = "Name:Test Copper Beast\nManaCost:1\nTypes:Creature Eldrazi\nPT:1/1\nOracle:";
fn scene() -> Scenario {
    for card in [WALKER, TEACH, SPELL] {
        assert!(
            forge_test_blockers(card).is_empty(),
            "{:?}",
            forge_test_blockers(card)
        );
    }
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WALKER, TEACH, TOOL, SPELL, BEAST], &[]),
        689,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
#[test]
fn offer_only_owned_face_up_artifacts_even_if_the_hidden_one_has_the_same_name() {
    let mut sc = scene();
    let horn = sc.card(A, Exile, "Test Copper Horn");
    let hidden = sc.card(A, Exile, "Test Copper Horn");
    let theirs = sc.card(B, Exile, "Test Copper Horn");
    sc.card(A, Exile, "Test Copper Beast");
    sc.card(A, Hand, "Test Copper Walker");
    let mut st = sc.build();
    st.objects.get_mut(&hidden).unwrap().face_down = Some(FaceDown::Hideaway);
    let mut s = Script::new(st);
    s.cast("Test Copper Walker").pay().pass_all();
    let walker = s.find(A, Battlefield, "Test Copper Walker").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(walker)).join(" ");
    assert!(
        text.contains("choose a face-up artifact card you own in exile"),
        "{text}"
    );
    s.activate("Test Copper Walker").pay().pass_all();
    assert_eq!(s.st.object(walker).counters_of(CounterKind::LOYALTY), 2);
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert_eq!(s.options(), &[OptionDesc::Card { card: horn }]);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mut decline = Script::new(s.st.clone());
    decline.respond(Response::Pick(vec![]));
    assert!(decline.st.zones.hands[A.index()].is_empty());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Pick(vec![0]));
        assert!(g.find(A, Hand, "Test Copper Horn").is_some());
        assert!(!g.st.objects.contains_key(&horn));
        assert_eq!(g.st.object(theirs).zone, Exile);
        assert_eq!(g.st.object(hidden).face_down, Some(FaceDown::Hideaway));
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn a_subtype_wish_can_have_an_empty_pool() {
    for own in [false, true] {
        let mut sc = scene();
        let id = sc.card(if own { A } else { B }, Exile, "Test Copper Beast");
        sc.card(A, Exile, "Test Copper Horn");
        sc.card(A, Hand, "Test Copper Call");
        let mut s = Script::new(sc.build());
        s.cast("Test Copper Call").pay().pass_all();
        if own {
            assert_eq!(s.options(), &[OptionDesc::Card { card: id }]);
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.find(A, Hand, "Test Copper Beast").is_some(), own);
        assert!(s.find(A, Exile, "Test Copper Horn").is_some());
    }
}
#[test]
fn animate_up_to_one_noncreature_artifact_until_the_next_turn() {
    for choose in [true, false] {
        let mut sc = scene();
        let horn = sc.card(A, Battlefield, "Test Copper Horn");
        sc.card(A, Hand, "Test Copper Teacher");
        let mut s = Script::new(sc.build());
        s.cast("Test Copper Teacher").pay().pass_all();
        s.activate("Test Copper Teacher");
        if choose {
            s.target_object(horn);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pay().pass_all();
        let c = chars(&s.st, horn);
        assert_eq!(c.is(CardType::Creature), choose);
        if choose {
            assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
        }
        assert!(c.is(CardType::Artifact));
        for _ in 0..120 {
            if s.st.turn.active == B {
                break;
            }
            if s.kind() == ChoiceKind::DeclareAttackers {
                s.respond(Response::Pick(vec![]));
            } else {
                s.pass();
            }
        }
        assert_eq!(s.st.turn.active, B);
        assert_eq!(chars(&s.st, horn).is(CardType::Creature), choose);
        for _ in 0..120 {
            if s.st.turn.active == A {
                break;
            }
            s.pass();
        }
        assert_eq!(s.st.turn.active, A);
        assert!(!chars(&s.st, horn).is(CardType::Creature));
    }
}
#[test]
fn keep_other_outside_requests_and_unsupported_filters_blocked() {
    for bad in [
        WALKER.replace("Sideboard,Exile", "Sideboard"),
        WALKER.replace("Artifact.YouOwn", "Artifact"),
        WALKER.replace("Hidden$ True", "Hidden$ False"),
        WALKER.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        WALKER.replace("Reveal$ True", "Reveal$ True | Mandatory$ True"),
        SPELL.replace("Destination$ Hand", "Destination$ Battlefield"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
