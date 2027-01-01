//! D-785. A second target can be chosen even outside the caster's main phase.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Evening Ash";
const SPELL: &str = "Name:Test Evening Ash\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Artifact,Enchantment | TargetMin$ 1 | TargetMax$ X | SpellDescription$ Text.\n\
SVar:X:Count$IfCastInOwnMainPhase.2.1\nOracle:Exile target enchantment or artifact. If you cast this spell during your main phase, you may exile up to one other target enchantment or artifact.";
const FIRST: &str = "Name:Test Ring\nManaCost:2\nTypes:Artifact\nOracle:";
const SECOND: &str = "Name:Test Shield\nManaCost:1\nTypes:Enchantment\nOracle:";
const COPY: &str = "Name:Test Double Ash\nManaCost:0\nTypes:Instant\n\
A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Pull Away\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn setup(active: PlayerId, step: Step) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, FIRST, SECOND, COPY, BOUNCE], &[]),
        785,
    );
    sc.turn(active, step);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let first = sc.card(A, Battlefield, "Test Ring");
    let second = sc.card(B, Battlefield, "Test Shield");
    sc.cards(A, Hand, &[NAME, "Test Double Ash", "Test Pull Away"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("target artifact or enchantment")
            && text.contains("during your main phase")
            && text.contains("may exile up to one other target"),
        "{text}"
    );
    if active == B {
        s.pass();
    }
    s.cast(NAME);
    assert!(s.decision().validate(&Response::Pick(Vec::new())).is_err());
    s.target_object(first);
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(second)
        }]
    );
    (s, first, second)
}
#[test]
fn choose_both_in_every_phase_but_only_offer_second_exile_in_own_main() {
    for (active, step, offer) in [
        (A, Step::PrecombatMain, true),
        (A, Step::PostcombatMain, true),
        (A, Step::End, false),
        (B, Step::PrecombatMain, false),
    ] {
        let (mut s, _, second) = setup(active, step);
        s.target_object(second).pass_all();
        assert!(s.find(A, Exile, "Test Ring").is_some());
        assert!(s.find(B, Battlefield, "Test Shield").is_some());
        assert_eq!(s.kind() == ChoiceKind::MayAbility, offer);
        if offer {
            let json = harness::save_json(&s.st);
            for accept in [false, true] {
                let mut saved = Script::new(harness::load_json(&json).unwrap());
                saved.pick("second exile", |_, o| {
                    *o == if accept {
                        OptionDesc::Accept
                    } else {
                        OptionDesc::Decline
                    }
                });
                assert_eq!(saved.find(B, Exile, "Test Shield").is_some(), accept);
            }
        }
    }
}
#[test]
fn unchosen_or_illegal_secondary_is_never_offered() {
    for lost in [false, true] {
        let (mut s, _, second) = setup(A, Step::PrecombatMain);
        if lost {
            s.target_object(second)
                .cast("Test Pull Away")
                .target_object(second)
                .pass_all();
        } else {
            s.respond(Response::Pick(Vec::new()));
        }
        s.pass_all();
        assert!(s.find(A, Exile, "Test Ring").is_some());
        assert!(s.find(B, Exile, "Test Shield").is_none());
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn copy_exiles_only_first_and_original_can_still_exile_second() {
    let (mut s, _, second) = setup(A, Step::PostcombatMain);
    s.target_object(second);
    let original = s.st.stack[0].id;
    s.cast("Test Double Ash")
        .target_object(original)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Test Ring").is_some());
    assert!(s.find(B, Battlefield, "Test Shield").is_some());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("exile", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(B, Exile, "Test Shield").is_some());
}
#[test]
fn reject_different_counts_destinations_and_nonpermanent_targets() {
    assert!(forge_test_blockers(SPELL).is_empty());
    for bad in [
        SPELL.replace(".2.1", ".3.1"),
        SPELL.replace("Destination$ Exile", "Destination$ Hand"),
        SPELL.replace("Artifact,Enchantment", "Player"),
        SPELL.replace("TargetMin$ 1", "TargetMin$ 0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
