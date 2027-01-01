//! D-2261. A linked life-total note belongs to one permanent.
use card_model::{ManaType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, PlayerId, Response, objects::LinkedValue, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LEDGER:&str="Name:Test Spring Ledger
ManaCost:0
Types:Enchantment
K:Flash
K:ETBReplacement:Other:Mark
SVar:Mark:DB$ StoreSVar | SVar$ Previous | Type$ CountSVar | Expression$ Total
SVar:Previous:Number$0
SVar:Total:Count$YourLifeTotal
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.
SVar:Read:DB$ Draw | ConditionCheckSVar$ Total | ConditionSVarCompare$ GEPrevious | NumCards$ 1 | SubAbility$ Mark
T:Mode$ SpellCast | ValidCard$ Card.White | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.
SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ 1
Oracle:Text.";
const LOSS: &str = "Name:Test Ledger Drain\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 2 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Ledger Retreat\nManaCost:W\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Ledger Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Enchantment | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Ledger Silence\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Echo\nManaCost:1\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";

fn scene(hand: &[&str]) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LEDGER, LOSS, GAIN, BOUNCE, TAKE, STOP, COPY, MIRROR], &[]),
        2261,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 15);
    }
    sc.life(B, 17);
    sc.card(A, Battlefield, "Test Echo");
    sc.card(A, Battlefield, "Plains");
    sc.card(A, Hand, "Test Spring Ledger");
    sc.cards(A, Hand, hand);
    sc.card(B, Hand, "Test Loan");
    let mut s = Script::new(sc.build());
    s.cast("Test Spring Ledger").pass_all();
    let id = s.find(A, Battlefield, "Test Spring Ledger").unwrap();
    note(&s, id, 40);
    (s, id)
}
fn note(s: &Script, id: ObjectId, total: i32) {
    for p in [A, B] {
        let view = player_view(&s.st, p);
        let object = view.battlefield.iter().find(|o| o.id == id).unwrap();
        assert_eq!(object.linked_choices, [LinkedValue::LifeTotal(total)]);
    }
}
fn upkeep(s: &mut Script, player: PlayerId) -> ObjectId {
    for _ in 0..100 {
        if s.st.turn.active == player && s.st.turn.step == Step::Upkeep && !s.st.stack.is_empty() {
            assert_eq!(s.st.stack.len(), 1);
            return s.st.stack[0].id;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(Vec::new()));
            }
            _ => panic!("unexpected {:?}", s.kind()),
        }
    }
    panic!("no upkeep trigger")
}
fn cards(s: &Script, p: PlayerId) -> usize {
    s.st.objects
        .values()
        .filter(|o| o.owner == p && o.zone == Hand)
        .count()
}
fn loss(s: &mut Script) {
    s.cast("Test Ledger Drain").target_player(A).pass_all();
    assert_eq!(s.st.player(A).life, 38);
}
#[test]
fn cr_608_2c_failed_draw_still_updates_the_note_and_equality_draws() {
    let (mut s, id) = scene(&["Test Ledger Drain"]);
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("As this enchantment enters, note your life total."),
        "{text}"
    );
    assert!(text.contains("Then note your life total."), "{text}");
    upkeep(&mut s, A);
    loss(&mut s);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut replay] {
        let before = cards(s, A);
        s.pass_all();
        assert_eq!(cards(s, A), before);
        note(s, id, 38);
        upkeep(s, A);
        let before = cards(s, A);
        s.pass_all();
        assert_eq!(cards(s, A), before + 1);
        note(s, id, 38);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn cr_603_4_life_is_compared_only_at_resolution() {
    let (mut s, id) = scene(&["Test Ledger Drain", "Test Ledger Retreat"]);
    loss(&mut s);
    upkeep(&mut s, A);
    s.cast("Test Ledger Retreat")
        .tap("Plains", ManaType::White)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 39);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
    note(&s, id, 40);
    let before = cards(&s, A);
    s.pass_all();
    assert_eq!(cards(&s, A), before + 1);
    note(&s, id, 42);
}
#[test]
fn cr_701_6a_countering_the_trigger_preserves_the_old_note() {
    let (mut s, id) = scene(&["Test Ledger Drain", "Test Ledger Silence"]);
    loss(&mut s);
    let trigger = upkeep(&mut s, A);
    s.cast("Test Ledger Silence")
        .target_object(trigger)
        .pass_all();
    assert!(s.st.stack.is_empty());
    note(&s, id, 40);
}
#[test]
fn cr_707_10_a_copied_trigger_can_update_the_originals_threshold() {
    let (mut s, id) = scene(&["Test Ledger Drain"]);
    loss(&mut s);
    let trigger = upkeep(&mut s, A);
    s.activate("Test Echo").target_object(trigger).pass_all();
    let before = cards(&s, A);
    s.pass_all();
    assert_eq!(cards(&s, A), before);
    note(&s, id, 38);
    s.pass_all();
    assert_eq!(cards(&s, A), before + 1);
}
#[test]
fn cr_608_2h_old_trigger_uses_last_note_and_cannot_overwrite_reentry() {
    for before_reentry in [true, false] {
        let (mut s, id) = scene(&["Test Ledger Drain", "Test Ledger Lift"]);
        upkeep(&mut s, A);
        s.cast("Test Ledger Lift").target_object(id).pass_all();
        if before_reentry {
            loss(&mut s);
        }
        s.cast("Test Spring Ledger").pass_all();
        if !before_reentry {
            loss(&mut s);
        }
        let expected = if before_reentry { 38 } else { 40 };
        let new = s.find(A, Battlefield, "Test Spring Ledger").unwrap();
        assert_ne!(new, id);
        note(&s, new, expected);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for s in [&mut s, &mut replay] {
            let before = cards(s, A);
            s.pass_all();
            assert_eq!(cards(s, A), before);
            note(s, new, expected);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn cr_607_2e_control_changes_do_not_reset_a_note() {
    let (mut s, id) = scene(&[]);
    s.pass().cast("Test Loan").target_object(id).pass_all();
    note(&s, id, 40);
    upkeep(&mut s, B);
    let before = cards(&s, B);
    s.pass_all();
    assert_eq!(cards(&s, B), before);
    note(&s, id, 17);
}
#[test]
fn cr_707_2_a_new_copy_enters_with_its_own_note() {
    let (mut s, id) = scene(&["Test Ledger Drain", "Test Mirror"]);
    loss(&mut s);
    s.cast("Test Mirror").target_object(id).pass_all();
    let copy =
        s.st.objects
            .values()
            .find(|o| o.zone == Battlefield && o.is_token)
            .unwrap()
            .id;
    note(&s, id, 40);
    note(&s, copy, 38);
}
#[test]
fn reject_unlinked_counts_and_different_comparisons() {
    for bad in [
        LEDGER.replace("GEPrevious", "GTPrevious"),
        LEDGER.replace("GEPrevious", "GE2"),
        LEDGER.replace("Previous:Number$0", "Previous:Number$3"),
        LEDGER.replace("Phase$ Upkeep", "Phase$ Draw"),
        LEDGER.replace("Count$YourLifeTotal", "Count$Domain"),
        LEDGER.replace(" | SubAbility$ Mark", ""),
        LEDGER.replace("K:ETBReplacement:Other:Mark\n", ""),
        LEDGER.replace("NumCards$ 1", "NumCards$ 2"),
        LEDGER.replace("Expression$ Total", "Expression$ Total | Defined$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
