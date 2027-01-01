//! D-2302. CR 401.2, 406.3, 601.2a, 707.10. See docs/rules-notes/d2302-private-library.md.
use card_model::{FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BIRD:&str="Name:Test Twilight Finch
ManaCost:2
Types:Creature Bird
PT:1/1
T:Mode$ SpellCast | TriggerZones$ Battlefield | ValidActivatingPlayer$ You | OpponentTurn$ True | ValidCard$ Card | ActivatorThisTurnCast$ EQ1 | Execute$ Peek | TriggerDescription$ Text.
SVar:Peek:DB$ Dig | Defined$ ActivePlayer | DigNum$ 1 | DestinationZone$ Exile | ChangeNum$ All | ExileFaceDown$ True | RememberChanged$ True | WithMayLook$ True | SubAbility$ Grant
SVar:Grant:DB$ Effect | Duration$ Permanent | ForgetOnMoved$ Exile | RememberObjects$ RememberedCard | StaticAbilities$ Play | SubAbility$ End
SVar:Play:Mode$ Continuous | AffectedZone$ Exile | MayPlay$ True | Affected$ Card.IsRemembered | MayPlayIgnoreType$ True
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Look at the top card, then test. You may play it.";
const NOTE: &str = "Name:Test Dusk Note\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FEE: &str = "Name:Test Grey Note\nManaCost:C\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Dusk Reading";
const READ:&str="Name:Test Dusk Reading
ManaCost:0
Types:Instant
K:Flashback:0
A:SP$ Dig | DigNum$ 3 | ChangeNum$ N | SpellDescription$ Text.
SVar:N:Count$wasCastFromYourHand.1.3
Oracle:Test. If this spell was cast from anywhere other than your hand, put each of those cards into your hand instead.";
const COPY: &str = "Name:Test Dusk Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BIRD, NOTE, FEE, READ, COPY], &[]),
        2302,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc
}
#[test]
fn active_players_library_is_private_and_permission_is_only_for_the_chooser() {
    for active in [B, C] {
        let mut sc = scene(active);
        let owl = sc.card(A, Battlefield, "Test Twilight Finch");
        sc.card(A, Battlefield, "Island");
        sc.card(A, Hand, "Test Dusk Note");
        let top = sc.card(active, Library, "Test Grey Note");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(owl)).join(" ");
        assert!(text.contains("active player's library"), "{text}");
        while s.who() != A {
            s.pass();
        }
        s.cast("Test Dusk Note");
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::LookedAt { player: A, cards } if cards == &[top])),
            1
        );
        assert!(player_view(&s.st, active).revealed.is_empty());
        let id = s.st.zones.exile[0];
        assert_eq!(s.st.object(id).face_down, Some(FaceDown::Exiled));
        assert!(player_view(&s.st, A).exile[0].underneath.is_some());
        for p in [B, C] {
            assert!(player_view(&s.st, p).exile[0].underneath.is_none());
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            while g.who() != A {
                assert!(!g.has(|_, o| *o == OptionDesc::CastSpell { card: id }));
                g.pass();
            }
            g.pick("cast the privately exiled card", |_, o| {
                *o == OptionDesc::CastSpell { card: id }
            })
            .pay();
            assert_eq!(g.st.stack.len(), 2, "no second first spell trigger");
            g.pass_all();
            assert_eq!(g.st.player(A).life, 44);
            assert!(g.find(active, Graveyard, "Test Grey Note").is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn own_turn_is_excluded() {
    let mut sc = scene(A);
    sc.card(A, Battlefield, "Test Twilight Finch");
    sc.card(A, Hand, "Test Dusk Note");
    let mut s = Script::new(sc.build());
    s.cast("Test Dusk Note").pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.st.zones.exile.is_empty());
}
fn take_one(s: &mut Script) {
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), 3);
    assert!(player_view(&s.st, B).revealed.is_empty());
    s.respond(Response::Pick(vec![1]));
    assert_eq!(s.kind(), ChoiceKind::OrderBottom);
    s.respond(Response::Order(vec![1, 0]));
}
#[test]
fn spell_copy_takes_one_even_when_original_was_cast_from_graveyard() {
    let mut sc = scene(A);
    sc.card(A, Graveyard, NAME);
    sc.card(A, Hand, "Test Dusk Echo");
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).pay();
    let original = s.st.stack[0].id;
    s.cast("Test Dusk Echo")
        .target_object(original)
        .pass_all()
        .pass_all();
    take_one(&mut s);
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    s.pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 4);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
}
#[test]
fn from_hand_requires_a_choice_and_preserves_private_order() {
    let mut sc = scene(A);
    let id = sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("anywhere other than your hand"), "{text}");
    s.cast(NAME).pass_all();
    take_one(&mut s);
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
}
#[test]
fn keep_the_trigger_scope_and_cast_condition_exact() {
    for bad in [
        BIRD.replace("DigNum$ 1", "DigNum$ 2"),
        BIRD.replace("WithMayLook$ True", "WithMayLook$ False"),
        BIRD.replace("RememberedCard", "Remembered"),
        BIRD.replace(
            "Defined$ ActivePlayer",
            "ValidTgts$ Opponent | Defined$ ActivePlayer",
        ),
        BIRD.replace("ExileFaceDown$ True", "ExileFaceDown$ False"),
        READ.replace("ChangeNum$ N", "ChangeNum$ N | Optional$ True"),
        READ.replace(".1.3", ".1.2"),
        READ.replace("anywhere other than your hand", "a graveyard"),
        READ.replace("ChangeNum$ N", "ChangeNum$ N | DestinationZone$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
