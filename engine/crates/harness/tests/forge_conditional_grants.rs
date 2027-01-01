//! D-568. See docs/rules-notes/d568-conditional-grants.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Closed Crown";
const CROWN: &str = "Name:Test Closed Crown\nManaCost:0\nTypes:Artifact Equipment\n\
S:Mode$ CantBeCast | ValidCard$ Card | Caster$ Opponent | Condition$ PlayerTurn | IsPresent$ Card.Self+AttachedTo Creature | Description$ Text.\nK:Equip:1\nOracle:As long as this Equipment is attached to a creature, your opponents can't cast spells during your turn.";
const RING: &str = "Name:Test Closed Crown\nManaCost:0\nTypes:Artifact Equipment\n\
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | CheckSVar$ Threshold | SVarCompare$ GE30 | AddPower$ 3 | AddToughness$ 3 | AddKeyword$ Indestructible & Prevent all damage that would be dealt to CARDNAME. | Description$ Text.\n\
SVar:Threshold:Count$YourLifeTotal\nK:Equip:1\nOracle:As long as you have 30 or more life, equipped creature gets +3/+3 and has indestructible and \"Prevent all damage that would be dealt to this creature.\"";
const HILL: &str = "Name:Test Best Hill\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Check | TriggerDescription$ Text.\n\
SVar:Check:DB$ Draw | Defined$ You | NumCards$ 1 | ConditionPresent$ Creature.YouCtrl | ConditionCompare$ GE1 | ConditionCheckSVar$ Mine | ConditionSVarCompare$ GETheirs\n\
SVar:Mine:Count$Valid Creature.YouCtrl$GreatestCardPower\nSVar:Theirs:Count$Valid Creature.YouDontCtrl$GreatestCardPower\nOracle:Text.";
const WOLF: &str = "Test Reed Wolf";
const CUB: &str = "Name:Test Reed Wolf\nManaCost:0\nTypes:Creature Wolf\nPT:2/4\nOracle:";
const DROP: &str = "Name:Test Scratch\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const BOLT: &str = "Name:Test Pin\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ERASE: &str = "Name:Test Dim\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, CUB, DROP, BOLT, ERASE], &[]),
        568,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn can_cast(s: &Script) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::CastSpell { .. }))
}
#[test]
fn cr_601_3_both_the_turn_and_attachment_are_needed() {
    for (active, attached, allowed) in [(A, true, false), (A, false, true), (B, true, true)] {
        let mut sc = scene(CROWN);
        let host = sc.card(B, Battlefield, WOLF);
        let crown = sc.card(A, Battlefield, NAME);
        sc.card(B, Hand, "Test Pin");
        if attached {
            sc.attach(crown, host);
        }
        sc.turn(active, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        if active == A {
            s.pass();
        }
        assert_eq!(s.who(), B);
        assert_eq!(can_cast(&s), allowed);
        let words = rules_text(s.st.card_def(crown)).join(" ");
        assert!(
            words.contains("your turn") && words.contains("attached to a creature"),
            "{words}"
        );
    }
}
#[test]
fn cr_611_3_destroying_the_host_reopens_casting() {
    let mut sc = scene(CROWN);
    let host = sc.card(A, Battlefield, WOLF);
    let crown = sc.card(A, Battlefield, NAME);
    sc.attach(crown, host);
    sc.card(A, Hand, "Test Scratch");
    sc.card(B, Hand, "Test Pin");
    let mut s = Script::new(sc.build());
    s.cast("Test Scratch").target_object(host).pay().pass();
    assert!(!can_cast(&s));
    s.pass().pass();
    assert_eq!(s.who(), B);
    assert!(can_cast(&s));
}
#[test]
fn cr_615_1_life_of_the_equipment_controller_at_the_damage_event() {
    let mut sc = scene(RING);
    let host = sc.card(B, Battlefield, WOLF);
    let ring = sc.card(A, Battlefield, NAME);
    sc.attach(ring, host);
    sc.life(A, 30);
    sc.life(B, 12);
    sc.cards(A, Hand, &["Test Pin", "Test Pin", "Test Pin"]);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(ring)).join(" ");
    assert!(
        words.to_lowercase().contains("prevent all damage") && words.contains("30"),
        "{words}"
    );
    assert_eq!(chars(&s.st, host).power, Some(5));
    assert!(
        chars(&s.st, host)
            .keywords
            .contains(&Keyword::Indestructible)
    );
    s.cast("Test Pin").target_object(host).pay().pass_all();
    assert_eq!(s.st.object(host).damage_marked, 0);
    s.cast("Test Pin")
        .target_object(host)
        .pay()
        .cast("Test Pin")
        .target_player(A)
        .pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 29);
        assert_eq!(chars(&g.st, host).power, Some(2));
        assert_eq!(g.st.object(host).damage_marked, 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_613_1f_a_later_effect_removes_the_granted_prevention() {
    let mut sc = scene(RING);
    let host = sc.card(A, Battlefield, WOLF);
    let ring = sc.card(A, Battlefield, NAME);
    sc.attach(ring, host);
    sc.cards(A, Hand, &["Test Pin", "Test Dim"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Dim").target_object(host).pay().pass_all();
    assert!(
        !chars(&s.st, host)
            .keywords
            .contains(&Keyword::Indestructible)
    );
    s.cast("Test Pin").target_object(host).pay().pass_all();
    assert_eq!(s.st.object(host).damage_marked, 1);
}
#[test]
fn cr_608_2h_maximum_power_tie_or_removal_at_resolution() {
    for remove in [false, true] {
        let mut sc = scene(HILL);
        let host = sc.card(A, Battlefield, WOLF);
        sc.card(B, Battlefield, WOLF);
        sc.card(A, Battlefield, "Test Best Hill");
        sc.card(A, Hand, "Test Scratch");
        sc.turn(A, Step::PostcombatMain);
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        if remove {
            s.cast("Test Scratch").target_object(host).pay().pass_all();
        }
        let n = s.st.zones.hands[0].len();
        s.pass_all();
        assert_eq!(s.st.zones.hands[0].len(), n + usize::from(!remove));
    }
}
#[test]
fn other_comparisons_or_ambiguous_grants_stay_blocked() {
    for bad in [
        HILL.replace("GETheirs", "GTTheirs"),
        HILL.replace("YouDontCtrl", "YouCtrl"),
        RING.replace("AddKeyword", "AddHiddenKeyword"),
        CROWN.replace("PlayerTurn", "OtherTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
