//! D-1617. See docs/rules-notes/d1617-opposing-graveyard-cast.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ink Raid";
const RAID:&str="Name:Test Ink Raid
ManaCost:0
Types:Sorcery
K:Cipher
A:SP$ Play | TgtZone$ Graveyard | WithoutManaCost$ True | ValidTgts$ Instant.OppOwn,Sorcery.OppOwn | ValidSA$ Spell | Optional$ True | ReplaceGraveyard$ Exile | SpellDescription$ Text.
Oracle:Text.\\nCipher";
const FOX: &str = "Name:Test Ink Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const RITE: &str = "Name:Test Ink Rite\nManaCost:3 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Ink Halt\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const BACK: &str = "Name:Test Ink Echo\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | TargetType$ Spell | ValidTgts$ Card | Origin$ Stack | Destination$ Hand | TgtZone$ Stack | SpellDescription$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Ink Eraser\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RAID, FOX, RITE, STOP, BACK, CUT], &[]),
        1617,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, NAME);
    sc.card(A, Graveyard, "Test Ink Rite");
    sc.card(B, Graveyard, "Test Ink Fox");
    sc.cards(
        B,
        Hand,
        &["Test Ink Halt", "Test Ink Echo", "Test Ink Eraser"],
    );
    let fox = sc.card(A, Battlefield, "Test Ink Fox");
    (sc, fox)
}
fn cast(s: &mut Script, id: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.pick("free cast", |_, o| *o == OptionDesc::Card { card: id });
}
fn encode(s: &mut Script, fox: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::Encode);
    s.pick("encode", |_, o| *o == OptionDesc::Card { card: fox });
    assert!(s.find(A, Exile, NAME).is_some());
}
#[test]
fn choose_only_an_opponents_card_then_handle_the_two_spells_separately() {
    for response in [None, Some("Test Ink Halt"), Some("Test Ink Echo")] {
        let (mut sc, fox) = scene();
        let id = sc.card(B, Graveyard, "Test Ink Rite");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("an opponent's graveyard")
                && text.contains("its owner's graveyard")
                && text.contains("without paying"),
            "{text}"
        );
        s.cast(NAME);
        assert_eq!(s.options().len(), 1);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        s.target_object(id).pass_all();
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            cast(g, id);
            encode(g, fox);
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(g.st.stack[0].controller, A);
            if let Some(name) = response {
                g.pass().cast(name).target("Test Ink Rite");
            }
            g.pass_all();
            let dest = if response == Some("Test Ink Echo") {
                Hand
            } else {
                Exile
            };
            assert!(g.find(B, dest, "Test Ink Rite").is_some());
            assert!(g.find(A, Graveyard, "Test Ink Rite").is_some());
            assert_eq!(
                g.st.player(A).life,
                if response.is_none() { 44 } else { 40 }
            );
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn declining_the_cast_allows_encoding_and_a_copy_can_cast_a_fresh_target() {
    let (mut sc, fox) = scene();
    let first = sc.card(B, Graveyard, "Test Ink Halt");
    let second = sc.card(B, Graveyard, "Test Ink Rite");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .target_object(second)
        .pass_all()
        .respond(Response::Pick(vec![]));
    encode(&mut s, fox);
    assert_eq!(s.st.object(second).zone, Graveyard);
    for _ in 0..36 {
        if !s.st.stack.is_empty() {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers => {
                s.pick("attack", |_, o| {
                    *o == OptionDesc::Attack {
                        attacker: fox,
                        defender: B,
                    }
                });
            }
            ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            kind => panic!("{kind:?}"),
        }
    }
    s.pass_all()
        .pick("copy", |_, o| *o == OptionDesc::Accept)
        .respond(Response::Pick(vec![0]));
    assert_eq!(s.options().len(), 2);
    s.target_object(second).pass_all();
    cast(&mut s, second);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert!(s.find(B, Exile, "Test Ink Rite").is_some());
    assert_eq!(s.st.object(first).zone, Graveyard);
    assert_eq!(s.st.player(A).life, 44);
}
#[test]
fn losing_the_sole_target_prevents_the_cast_and_encoding() {
    let (sc, _) = scene();
    assert!(!Script::new(sc.build()).can_cast(NAME));
    let (mut sc, _) = scene();
    let id = sc.card(B, Graveyard, "Test Ink Rite");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .target_object(id)
        .pass()
        .cast("Test Ink Eraser")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn reject_unchecked_costs_replacements_and_card_counts() {
    for bad in [
        RAID.replace("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Hand"),
        RAID.replace("WithoutManaCost$ True | ", ""),
        RAID.replace("ValidSA$ Spell", "ValidSA$ Spell | TargetMax$ 2"),
        RAID.replace("Optional$ True", "Optional$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
