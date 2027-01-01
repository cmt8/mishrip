//! D-561. See docs/rules-notes/d561-convoked-connive.md.
use card_model::{CounterKind::PlusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SCHEME:&str="Name:Test Secret Vote
ManaCost:2
Types:Instant
K:Convoke
A:SP$ Destroy | ValidTgts$ Creature,Planeswalker | SubAbility$ Reward | SpellDescription$ Text.
SVar:Reward:DB$ Connive | Defined$ Convoked
Oracle:Convoke\\nDestroy target creature or planeswalker. Each creature that convoked CARDNAME connives.";
const SPELL: &str = "Test Secret Vote";
const CAT: &str = "Test Covert Cat";
const STEAL: &str = "Test Coerce";
const STEAL_BODY: &str = "Name:Test Coerce\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Recite\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const VANISH: &str = "Name:Test Escape Clause\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup(spell: &str) -> Scenario {
    let cat = "Name:Test Covert Cat\nManaCost:1\nTypes:Artifact Creature Cat\nPT:2/1\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, cat, STEAL_BODY, VANISH, COPY], &[]),
        561,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, CAT, 10);
    }
    sc.card(A, Hand, SPELL);
    sc
}
fn vote(s: &mut Script, target: ObjectId, a: ObjectId, b: ObjectId) {
    s.cast(SPELL).target_object(target);
    for id in [a, b] {
        s.pick("convoke", |_, o| {
            *o == OptionDesc::TapToPay {
                source: id,
                mana: None,
            }
        });
    }
    s.pay();
    assert_eq!(
        player_view(&s.st, B).stack.last().unwrap().convokers,
        [a, b]
    );
}
fn discard(s: &mut Script, p: PlayerId) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, p));
    assert!(
        player_view(&s.st, if p == A { B } else { A })
            .decision
            .is_none()
    );
    s.pick(
        "discard the drawn cat",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==CAT),
    );
}
fn connived(s: &Script) -> Vec<(PlayerId, ObjectId)> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::Connived {
                object,
                player,
                count: 1,
            } => Some((*player, *object)),
            _ => None,
        })
        .collect()
}
#[test]
fn one_convoker_can_be_the_destroyed_target_and_still_connive() {
    let mut sc = setup(SCHEME);
    let first = sc.card(A, Battlefield, CAT);
    let second = sc.card(A, Battlefield, CAT);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, SPELL).unwrap())).join(" ");
    assert!(
        text.contains("each creature that convoked this spell connives"),
        "{text}"
    );
    vote(&mut s, first, first, second);
    s.pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ConniveOrder));
    assert!(s.find(A, Graveyard, CAT).is_some());
    let saved = save_json(&s.st);
    for order in [[first, second], [second, first]] {
        let mut s = Script::new(load_json(&saved).unwrap());
        s.pick(
            "one convoker",
            |_, o| matches!(o,OptionDesc::Conniver{creature,..} if *creature==order[0]),
        );
        discard(&mut s, A);
        assert_eq!(connived(&s), [(A, order[0])]);
        discard(&mut s, A);
        assert_eq!(connived(&s), order.map(|id| (A, id)));
        assert_eq!(s.st.object(second).counters_of(PlusOne), 1);
        assert_eq!(s.st.zones.libraries[A.index()].len(), 8);
    }
}
#[test]
fn current_controllers_connive_in_apnap_order() {
    let mut sc = setup(SCHEME);
    let first = sc.card(A, Battlefield, CAT);
    let second = sc.card(A, Battlefield, CAT);
    let other = sc.card(B, Battlefield, CAT);
    sc.card(B, Hand, STEAL);
    let mut s = Script::new(sc.build());
    vote(&mut s, other, first, second);
    s.pass()
        .cast(STEAL)
        .target_object(first)
        .pay()
        .pass_all()
        .pass_all();
    discard(&mut s, A);
    discard(&mut s, B);
    assert_eq!(connived(&s), [(A, second), (B, first)]);
}
#[test]
fn as_the_only_target_becomes_illegal_the_convokers_do_nothing() {
    let mut sc = setup(SCHEME);
    let first = sc.card(A, Battlefield, CAT);
    let second = sc.card(A, Battlefield, CAT);
    let other = sc.card(B, Battlefield, CAT);
    sc.card(A, Hand, "Test Escape Clause");
    let mut s = Script::new(sc.build());
    vote(&mut s, other, first, second);
    s.cast("Test Escape Clause")
        .target_object(other)
        .pay()
        .pass_all()
        .pass_all();
    assert!(connived(&s).is_empty());
    assert_eq!(s.st.zones.libraries[A.index()].len(), 10);
    assert!(s.st.stack.is_empty());
}
#[test]
fn an_artifact_creature_chooses_between_convoke_and_improvise() {
    let spell = SCHEME
        .replace("K:Convoke", "K:Convoke\nK:Improvise")
        .replace("ManaCost:2", "ManaCost:1");
    for convoke in [true, false] {
        let mut sc = setup(&spell);
        let helper = sc.card(A, Battlefield, CAT);
        let other = sc.card(B, Battlefield, CAT);
        let mut s = Script::new(sc.build());
        s.cast(SPELL).target_object(other);
        s.pick("pay", |_, o| {
            *o == OptionDesc::TapForGeneric {
                source: helper,
                convoke,
            }
        })
        .pay()
        .pass_all();
        if convoke {
            discard(&mut s, A);
        }
        assert!(s.st.object(helper).tapped);
        assert_eq!(s.st.object(helper).counters_of(PlusOne), u32::from(convoke));
        assert_eq!(connived(&s).len(), usize::from(convoke));
    }
}
#[test]
fn reject_nonconvoke_unimplemented_multiplicity_and_followups() {
    for bad in [
        SCHEME.replace("K:Convoke", "K:Improvise"),
        SCHEME.replace("Defined$ Convoked", "Defined$ Convoked | ConniveNum$ 2"),
        SCHEME.replace("Defined$ Convoked", "Defined$ Convoked | SubAbility$ Next"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_copy_keeps_the_phased_out_convokers_old_identity() {
    use engine_core::actions::{GameAction, execute};
    let mut sc = setup(&SCHEME.replace("ManaCost:2", "ManaCost:1"));
    let cat = sc.card(A, Battlefield, CAT);
    let other = sc.card(B, Battlefield, CAT);
    sc.card(B, Hand, "Test Recite");
    let mut s = Script::new(sc.build());
    s.cast(SPELL)
        .target_object(other)
        .pick("convoke", |_, o| {
            *o == OptionDesc::TapToPay {
                source: cat,
                mana: None,
            }
        })
        .pay();
    execute(&mut s.st, GameAction::PhaseOut { objects: vec![cat] });
    s.pass().cast("Test Recite").target(SPELL).pay().pass_all();
    assert_eq!(player_view(&s.st, A).stack.last().unwrap().convokers, [cat]);
    s.pass_all();
    discard(&mut s, A);
    assert_eq!(connived(&s), [(A, cat)]);
    assert_eq!(s.st.object(cat).counters_of(PlusOne), 0);
    s.pass_all(); // original's only target is now illegal
    assert_eq!(connived(&s), [(A, cat)]);
}
