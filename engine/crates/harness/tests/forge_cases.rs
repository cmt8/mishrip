//! D-626. CR 720.3 and 702.169. Designations, private permissions and solved triggers.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, players::sees_library_top,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIELD:&str="Name:Test Field Mystery
ManaCost:0
Types:Enchantment Case
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ X | SVarCompare$ GE2 | IsPresent$ Card.Self+!IsSolved | Execute$ Finish | TriggerDescription$ Text.
SVar:X:Count$Valid Land.YouCtrl
SVar:Finish:DB$ AlterAttribute | Defined$ Self | Attributes$ Solved
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | IsPresent$ Card.Self+IsSolved | Secondary$ True | Description$ Text.
S:Mode$ Continuous | Affected$ Land.TopLibrary+YouCtrl,Creature.TopLibrary+YouCtrl,Enchantment.TopLibrary+YouCtrl | IsPresent$ Card.Self+IsSolved | AffectedZone$ Library | MayLookAt$ You | MayPlay$ True | Description$ Text.
Oracle:To solve — You control two or more lands.\\nSolved — You may look at the top card of your library any time. You may play lands and cast creature and enchantment spells from the top of your library.";
const LAB:&str="Name:Test Ink Mystery
ManaCost:0
Types:Enchantment Case
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ Count$ThisTurnCast_Instant.YouCtrl,Sorcery.YouCtrl | SVarCompare$ GE2 | IsPresent$ Card.Self+!IsSolved | Execute$ Finish | TriggerDescription$ Text.
SVar:Finish:DB$ AlterAttribute | Defined$ Self | Attributes$ Solved
T:Mode$ SpellCast | IsPresent$ Card.Self+IsSolved | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.
SVar:Reward:DB$ Draw
Oracle:To solve — You've cast two or more instant and sorcery spells this turn.\\nSolved — Whenever you cast an instant or sorcery spell, draw a card.";
const GAIN: &str = "Name:Test Ink Drop\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Lost Key\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Take Key\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const CLONE: &str = "Name:Test Duplicate Key\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const PET: &str = "Name:Test Ink Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/1\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FIELD, LAB, GAIN, BOUNCE, TAKE, CLONE, PET], &[]),
        626,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn solved(s: &Script, id: ObjectId) -> bool {
    s.st.object(id).solved
}
#[test]
fn a_case_checks_lands_at_the_beginning_and_at_resolution() {
    for n in 1..=2 {
        let mut sc = scene();
        let case = sc.card(A, Battlefield, "Test Field Mystery");
        let land = sc.cards(A, Battlefield, &vec!["Forest"; n])[0];
        sc.card(A, Hand, "Test Lost Key");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert_eq!(
            s.st.stack.len(),
            usize::from(n == 2),
            "{:?}",
            s.st.card_def(case).abilities
        );
        if n == 2 {
            s.cast("Test Lost Key")
                .target_object(land)
                .pass_all()
                .pass_all();
        }
        assert!(!solved(&s, case));
        assert!(!sees_library_top(&s.st, A, A));
    }
}
#[test]
fn solving_enables_private_inspection_and_play_with_normal_timing() {
    let mut sc = scene();
    let case = sc.card(A, Battlefield, "Test Field Mystery");
    sc.cards(A, Battlefield, &["Forest"; 2]);
    sc.cards(A, Library, &["Test Ink Drop", "Test Ink Cat", "Forest"]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert!(!solved(&s, case));
    assert!(!sees_library_top(&s.st, A, A));
    s.pass_all();
    assert!(solved(&s, case));
    assert!(sees_library_top(&s.st, A, A));
    assert!(!sees_library_top(&s.st, B, A));
    s.st = load_json(&save_json(&s.st)).unwrap();
    for _ in 0..60 {
        if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    assert!(s.can_cast("Test Ink Cat"));
    s.cast("Test Ink Cat").pass_all();
    assert!(!s.can_cast("Test Ink Drop"));
    assert_eq!(s.count(|e| matches!(e, Event::CaseSolved { .. })), 1);
}
#[test]
fn solved_stays_with_the_permanent_but_not_a_token_copy_or_returning_card() {
    let mut sc = scene();
    let case = sc.card(A, Battlefield, "Test Field Mystery");
    sc.cards(A, Battlefield, &["Forest"; 2]);
    sc.cards(A, Hand, &["Test Duplicate Key", "Test Lost Key"]);
    sc.card(B, Hand, "Test Take Key");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    s.cast("Test Duplicate Key").target_object(case).pass_all();
    let token = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|id| s.st.object(**id).is_token)
        .unwrap();
    assert!(!solved(&s, token));
    s.pass()
        .cast("Test Take Key")
        .target_object(case)
        .pass_all();
    assert!(solved(&s, case));
    assert!(sees_library_top(&s.st, B, B));
    assert!(!sees_library_top(&s.st, A, A));
    s.cast("Test Lost Key").target_object(case).pass_all();
    let hand = s.find(A, Hand, "Test Field Mystery").unwrap();
    assert_ne!(case, hand);
    assert!(!solved(&s, hand));
    assert!(!sees_library_top(&s.st, B, B));
}
#[test]
fn count_earlier_casts_and_keep_the_solved_draw_on_the_stack() {
    let mut sc = scene();
    sc.cards(
        A,
        Hand,
        &[
            "Test Ink Drop",
            "Test Ink Drop",
            "Test Ink Drop",
            "Test Ink Mystery",
            "Test Lost Key",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Ink Drop")
        .pass_all()
        .cast("Test Ink Mystery")
        .pass_all();
    let case = s.find(A, Battlefield, "Test Ink Mystery").unwrap();
    s.cast("Test Ink Drop");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass_all().pass_all();
    assert!(solved(&s, case));
    s.cast("Test Ink Drop");
    assert_eq!(s.st.stack.len(), 2);
    s.cast("Test Lost Key").target_object(case);
    assert_eq!(s.st.stack.len(), 4);
    s.pass_all().pass_all();
    assert!(s.find(A, Hand, "Test Ink Mystery").is_some());
    let before = s.st.zones.hands[A.index()].len();
    s.pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), before + 1);
}
#[test]
fn reject_mismatched_designations_conditions_zones_and_owners() {
    for bad in [
        FIELD.replace("Enchantment Case", "Enchantment"),
        FIELD.replace("Attributes$ Solved", "Attributes$ Suspected"),
        FIELD.replace("Land.YouCtrl", "Land.OppCtrl"),
        FIELD.replace("Secondary$ True", "Secondary$ False"),
        FIELD.replace("ValidPlayer$ You", "ValidPlayer$ Player"),
        LAB.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Player",
        ),
        LAB.replace("DB$ Draw", "DB$ Draw | NumCards$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
