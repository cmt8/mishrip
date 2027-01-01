//! D-2475. CR 115.1b, 115.3, 115.9a, 601.2i, 707.10.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Test Counter Clerk";
const CLERK:&str="Name:Test Counter Clerk
ManaCost:2 G
Types:Creature Elf
PT:2/5
T:Mode$ SpellCast | ValidActivatingPlayer$ You | ValidSA$ Spell.numTargets GE1 | TriggerZones$ Battlefield | Execute$ Cards | TriggerDescription$ Text.
SVar:Cards:DB$ Draw | NumCards$ Count | Defined$ You
SVar:Count:TriggeredSpellAbility>TargetedObjects$Amount
Oracle:Whenever you cast a spell with at least one target, draw that many cards.";
const PAIR: &str = "Name:Test Sparks
ManaCost:0
Types:Instant
A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SubAbility$ Two | SpellDescription$ Text.
SVar:Two:DB$ DealDamage | NumDmg$ 1 | ValidTgts$ Any
Oracle:Text.";
const AURA: &str = "Name:Test Coat\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 1 | Description$ Text.\nOracle:Text.";
const TAP: &str = "Name:Test Rest\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | SpellDescription$ Text.\nOracle:Tap up to one target creature.";
const COPY: &str = "Name:Test Echo\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Spell | ValidTgts$ Permanent.YouCtrl | SpellDescription$ Text.\nOracle:Copy target permanent spell you control.";
const STOP: &str = "Name:Test Halt\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Counter target spell.";
fn start() -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[CLERK, PAIR, AURA, TAP, COPY, STOP], &[]),
        2475,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 10);
    sc.library(B, "Island", 10);
    sc.card(A, Battlefield, "Test Echo");
    let id = sc.card(A, Battlefield, WATCH);
    let text = rules_text(sc.st.card_def(id)).join(" ");
    assert!(
        text.contains("cast a spell with one or more targets")
            && text.contains("draw that many cards"),
        "{text}"
    );
    sc.cards(
        A,
        Hand,
        &["Test Sparks", "Test Coat", "Test Rest", "Test Halt"],
    );
    sc.cards(B, Hand, &["Test Halt", "Test Rest"]);
    Script::new(sc.build())
}
#[test]
fn two_occurrences_count_twice_even_on_one_object_or_player() {
    for players in [false, true] {
        let mut s = start();
        s.cast("Test Sparks");
        if players {
            s.target_player(B).target_player(B);
        } else {
            s.target(WATCH).target(WATCH);
        }
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, 2);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, 2);
    }
}
#[test]
fn the_event_amount_survives_a_counterspell_and_reload() {
    let mut s = start();
    s.cast("Test Sparks").target(WATCH).target_player(B);
    let spell = s.st.stack[0].id;
    s.pass().cast("Test Halt").target_object(spell);
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Sparks").is_some());
    assert_eq!(s.st.stack.len(), 1);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pass_all();
        assert_eq!(g.st.player(A).drawn_this_turn, 2);
        assert_eq!(g.st.player(B).drawn_this_turn, 0);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn casting_an_aura_counts_but_copying_it_with_a_targeted_activation_does_not() {
    let mut s = start();
    s.cast("Test Coat").target(WATCH);
    assert_eq!(s.st.stack.len(), 2);
    let spell = s.st.stack[0].id;
    s.activate("Test Echo").target_object(spell);
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}
#[test]
fn choosing_zero_targets_skips_the_trigger_and_a_spell_target_counts() {
    let mut s = start();
    s.cast("Test Rest").respond(Response::Pick(Vec::new()));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass().cast("Test Rest").target(WATCH);
    assert_eq!(s.st.stack.len(), 1);
    let spell = s.st.stack[0].id;
    s.pass().cast("Test Halt").target_object(spell).pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn different_counts_extra_filters_and_missing_event_amount_stay_blocked() {
    for bad in [
        CLERK.replace("GE1", "GE2"),
        CLERK.replace("Spell.numTargets", "Activated.numTargets"),
        CLERK.replace("SpellCast", "SpellCastOrCopy"),
        CLERK.replace("ValidSA$", "ValidCard$ Creature | ValidSA$"),
        CLERK.replace("Battlefield", "Exile"),
        CLERK.replace(
            "TriggeredSpellAbility>TargetedObjects$Amount",
            "TriggeredSpellAbility>TargetedCards$Amount",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
