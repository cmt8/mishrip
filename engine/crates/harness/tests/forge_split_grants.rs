//! D-2025. A resolving spell owns the grants of the chosen half.
use card_model::describe::rules_text;
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sun // Test Spark";
const PAIR:&str="Name:Test Sun
ManaCost:0
Types:Instant
A:SP$ Effect | StaticAbilities$ Clear | ReplacementEffects$ Hot | SpellDescription$ Text.
SVar:Clear:Mode$ CantPreventDamage | Description$ Text.
SVar:Hot:Event$ DamageDone | ValidSource$ Card.YouCtrl,Emblem.YouCtrl | ReplaceWith$ Warm | Description$ Text.
SVar:Warm:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ N
SVar:N:ReplaceCount$DamageAmount/Twice
AlternateMode:Split
Oracle:Text.

ALTERNATE

Name:Test Spark
ManaCost:0
Types:Sorcery
K:Aftermath
A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 3 | SpellDescription$ Text.
Oracle:Aftermath\\nText.";
const FROST: &str = "A:SP$ Pump | ValidTgts$ Creature | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent | SpellDescription$ Text.";
const BIRD: &str = "Name:Test Sun Bird\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nOracle:";
fn setup(card: &str) -> Scenario {
    let blocked = forge_test_blockers(card);
    assert!(blocked.is_empty(), "{blocked:?}");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card, BIRD], &[]),
        2025,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc
}

#[test]
fn aftermath_spell_uses_the_resolved_left_halfs_rules_only_when_they_were_created() {
    for cast_left in [false, true] {
        let mut sc = setup(PAIR);
        sc.card(A, if cast_left { Hand } else { Graveyard }, NAME);
        let mut s = Script::new(sc.build());
        if cast_left {
            let def = s.st.card_def(s.find(A, Hand, NAME).unwrap());
            let text = rules_text(def.face(1)).join(" ");
            assert!(
                text.contains("prevented") && text.contains("double"),
                "{text}"
            );
            s.cast_face("Test Sun");
            s.st = load_json(&save_json(&s.st)).unwrap();
            s.pass_all();
        }
        assert!(s.find(A, Graveyard, NAME).is_some());
        s.cast_face("Test Spark").target_player(B);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.player(B).life, if cast_left { 34 } else { 37 });
            assert!(g.find(A, Exile, NAME).is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn both_halves_can_use_their_own_grant_at_index_zero() {
    let card = PAIR.replace(
        "A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 3 | SpellDescription$ Text.",
        FROST,
    );
    let mut sc = setup(&card);
    sc.card(A, Hand, NAME);
    let bird = sc.card(B, Battlefield, "Test Sun Bird");
    sc.tapped(bird);
    let mut s = Script::new(sc.build());
    s.cast_face("Test Sun").pass_all();
    s.cast_face("Test Spark").target_object(bird).pass_all();
    assert!(s.find(A, Exile, NAME).is_some());
    assert!(s.st.lasting.iter().any(|rule| rule.about == Some(bird)));
    for _ in 0..12 {
        if s.st.turn.active == B {
            break;
        }
        if s.kind() == engine_core::ChoiceKind::DeclareAttackers {
            s.respond(engine_core::Response::Pick(Vec::new()));
        } else {
            s.pass_all();
        }
    }
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.object(bird).tapped);
}

#[test]
fn reject_fused_grant_references_and_unbound_variables() {
    let fuse = PAIR
        .replace("K:Aftermath\n", "")
        .replace("AlternateMode:Split", "K:Fuse\nAlternateMode:Split");
    for bad in [
        fuse,
        PAIR.replace("StaticAbilities$ Clear", "StaticAbilities$ Unbound"),
        PAIR.replace("K:Aftermath", "K:Aftermath\nK:Cycling:1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
