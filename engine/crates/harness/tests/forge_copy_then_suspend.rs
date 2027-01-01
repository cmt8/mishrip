//! D-1002. See docs/rules-notes/d1002-copy-then-suspend.md.
use card_model::{CardDefId, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ARCH: &str = "Name:Test Red Arch\nManaCost:1\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidActivatingPlayer$ You | ValidCard$ Card.YouCtrl | TriggerZones$ Battlefield | ActivatorThisTurnCast$ EQ2 | Execute$ Mirror | TriggerDescription$ Text.\n\
 SVar:Mirror:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | SubAbility$ Hide\n\
 SVar:Hide:DB$ ChangeZone | Origin$ Stack | Destination$ Exile | Defined$ TriggeredCardLKICopy | RememberChanged$ True | SubAbility$ Mark\n\
 SVar:Mark:DB$ PutCounter | CounterType$ TIME | CounterNum$ 2 | Defined$ Remembered | SubAbility$ Give\n\
 SVar:Give:DB$ Pump | Defined$ Remembered.withoutSuspend | KW$ Suspend | PumpZone$ Exile | Duration$ Permanent | SubAbility$ End\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Whenever you cast your second spell each turn, copy that spell and exile the original.";
const FOX: &str = "Name:Test Red Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const SHOT: &str = "Name:Test Red Shot\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | NumDmg$ 3 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Red Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Script {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[ARCH, FOX, SHOT, STOP], &[]),
        1002,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let source = sc.card(A, Battlefield, "Test Red Arch");
    sc.cards(A, Hand, &["Test Red Fox", "Test Red Fox", "Test Red Shot"]);
    sc.card(B, Hand, "Test Red Stop");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("second spell")
            && text.contains("copy")
            && text.contains("exile that spell")
            && text.contains("two time counters"),
        "{text}"
    );
    s.cast("Test Red Fox").pass_all();
    assert!(s.st.stack.is_empty());
    s
}
#[test]
fn copy_keeps_the_original_target_and_is_not_another_cast() {
    let mut s = scene();
    s.cast("Test Red Shot").target_player(B);
    assert_eq!(s.st.stack.len(), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.stack.len(), 1);
        assert!(g.st.object(g.st.stack[0].id).spell_copy);
        let ex = g.find(A, Exile, "Test Red Shot").unwrap();
        assert_eq!(g.st.object(ex).counters_of(CounterKind::TIME), 2);
        assert!(
            player_view(&g.st, B).exile[0]
                .granted
                .iter()
                .any(|a| a.card == CardDefId::SUSPEND)
        );
        assert_eq!(g.count(|e| matches!(e, Event::Countered { .. })), 0);
        g.pass_all();
        assert_eq!(g.st.player(B).life, 17);
        assert_eq!(g.st.object(ex).zone, Exile);
        g.cast("Test Red Fox");
        assert_eq!(g.st.stack.len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_spell_countered_in_response_supplies_only_the_copy() {
    let mut s = scene();
    s.cast("Test Red Shot")
        .target_player(B)
        .pass()
        .cast("Test Red Stop")
        .target("Test Red Shot")
        .pass_all();
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Red Shot").is_some());
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.object(s.st.stack[0].id).spell_copy);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 17);
}
#[test]
fn a_copied_permanent_spell_resolves_as_a_token_while_the_card_waits() {
    let mut s = scene();
    s.cast("Test Red Fox").pass_all().pass_all();
    assert!(s.find(A, Exile, "Test Red Fox").is_some());
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).is_token)
            .count(),
        1
    );
}
#[test]
fn unrelated_zone_and_card_references_remain_unsupported() {
    for bad in [
        ARCH.replace("Origin$ Stack", "Origin$ Graveyard"),
        ARCH.replace("Defined$ TriggeredCardLKICopy", "Defined$ Self"),
        ARCH.replace("Remembered.withoutSuspend", "Remembered"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
