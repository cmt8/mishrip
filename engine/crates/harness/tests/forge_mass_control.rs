//! D-1370. See docs/rules-notes/d1370-mass-control.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CHOICE: &str = "Name:Test Rousing Tune
ManaCost:0
Types:Sorcery
A:SP$ Charm | Choices$ Strong,Small
SVar:Strong:DB$ GainControl | AllValid$ Creature.powerGE3 | Untap$ True | AddKWs$ Haste | LoseControl$ EOT
SVar:Small:DB$ GainControl | AllValid$ Creature.powerLE2 | Untap$ True | AddKWs$ Haste | LoseControl$ EOT
Oracle:Text.";
const TAKE: &str = "Name:Test Reclamation
ManaCost:0
Types:Sorcery
A:SP$ GainControl | AllValid$ Artifact.OppCtrl | Untap$ True | AddKWs$ Haste | LoseControl$ EOT
Oracle:Text.";
const ALL: &str = "Name:Test Recruiting
ManaCost:0
Types:Creature Elf
PT:3/3
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Lead | TriggerDescription$ Text.
SVar:Lead:DB$ GainControl | AllValid$ Elf | Untap$ True | NewController$ You
Oracle:Text.";
const ELF: &str = "Name:Test Small Elf\nManaCost:0\nTypes:Creature Elf\nPT:2/2\nOracle:";
const BIG: &str = "Name:Test Big Golem\nManaCost:0\nTypes:Artifact Creature Golem\nPT:3/3\nK:Shroud\nOracle:Shroud";
const BOOST: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CHOICE, TAKE, ALL, ELF, BIG, BOOST], &[]),
        1370,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn cleanup(s: &mut Script) {
    for _ in 0..20 {
        if s.st.turn.active != A {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
}
#[test]
fn cr_608_2h_filter_on_resolution_untap_and_grant_even_if_stunned() {
    for mode in [0, 1] {
        let mut sc = scene();
        let spell = sc.card(A, Hand, "Test Rousing Tune");
        sc.card(A, Hand, "Test Lift");
        let own = sc.card(A, Battlefield, "Test Big Golem");
        let other = sc.card(B, Battlefield, "Test Small Elf");
        let boosted = sc.card(C, Battlefield, "Test Small Elf");
        let blocked = sc.card(C, Battlefield, "Test Big Golem");
        for id in [own, other, boosted, blocked] {
            sc.tapped(id);
        }
        sc.counters(blocked, CounterKind::STUN, 1);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ").to_lowercase();
        assert!(
            text.contains("untap them") && text.contains("they gain haste"),
            "{text}"
        );
        s.cast("Test Rousing Tune").mode(mode);
        s.cast("Test Lift")
            .target_object(boosted)
            .pass_all()
            .pass_all();
        for (id, owner, large) in [
            (own, A, true),
            (other, B, false),
            (boosted, C, true),
            (blocked, C, true),
        ] {
            let hit = large == (mode == 0);
            let c = chars(&s.st, id);
            assert_eq!(c.controller, if hit { A } else { owner });
            assert_eq!(c.has(Keyword::Haste), hit);
            assert_eq!(s.st.object(id).tapped, !hit || id == blocked);
        }
        assert_eq!(
            s.st.object(blocked).counters_of(CounterKind::STUN),
            u32::from(mode)
        );
        cleanup(&mut s);
        assert_eq!(chars(&s.st, boosted).controller, C);
        assert_eq!(chars(&s.st, other).controller, B);
        assert!(!chars(&s.st, own).has(Keyword::Haste));
        assert!(!chars(&s.st, other).has(Keyword::Haste));
    }
}
#[test]
fn cr_611_2c_they_no_longer_match_the_original_control_filter() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Reclamation");
    let mine = sc.card(A, Battlefield, "Test Big Golem");
    let theirs = sc.card(B, Battlefield, "Test Big Golem");
    let ready = sc.card(C, Battlefield, "Test Big Golem");
    sc.tapped(mine);
    sc.tapped(theirs);
    let mut s = Script::new(sc.build());
    s.cast("Test Reclamation").pass_all();
    assert!(s.st.object(mine).tapped);
    assert!(!chars(&s.st, mine).has(Keyword::Haste));
    for id in [theirs, ready] {
        assert_eq!(chars(&s.st, id).controller, A);
        assert!(!s.st.object(id).tapped);
        assert!(chars(&s.st, id).has(Keyword::Haste));
    }
}
#[test]
fn cr_611_2a_standalone_subtype_form_untaps_without_grant_or_expiration() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Recruiting");
    let elf = sc.card(C, Battlefield, "Test Small Elf");
    let other = sc.card(C, Battlefield, "Test Big Golem");
    sc.tapped(elf);
    sc.tapped(other);
    let mut s = Script::new(sc.build());
    s.cast("Test Recruiting").pass_all().pass_all();
    assert_eq!(chars(&s.st, elf).controller, A);
    assert!(!s.st.object(elf).tapped);
    assert!(!chars(&s.st, elf).has(Keyword::Haste));
    assert!(s.st.object(other).tapped);
    cleanup(&mut s);
    assert_eq!(chars(&s.st, elf).controller, A);
}
#[test]
fn no_guess_for_bare_untap_with_a_changing_controller_or_extra_memory() {
    assert!(
        !forge_test_blockers(&ALL.replace("AllValid$ Elf", "AllValid$ Creature.OppCtrl"))
            .is_empty()
    );
    assert!(
        !forge_test_blockers(
            &TAKE.replace("Untap$ True", "Untap$ True | RememberControlled$ True")
        )
        .is_empty()
    );
}
