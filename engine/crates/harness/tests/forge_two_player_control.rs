//! D-1573. See docs/rules-notes/d1573-two-player-control.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TRADE: &str = "Name:Test Evening Deal\nManaCost:0\nTypes:Instant\n\
A:SP$ UntapAll | ValidTgts$ Opponent | Defined$ TargetedAndYou | ValidCards$ Creature | SubAbility$ Take | SpellDescription$ Text.\n\
SVar:Take:DB$ GainControl | AllValid$ Creature.TargetedPlayerCtrl | AddKWs$ Haste | NewController$ You | LoseControl$ EOT | RememberControlled$ True | SubAbility$ Give\n\
SVar:Give:DB$ GainControl | AllValid$ Creature.!IsRemembered+YouCtrl | AddKWs$ Haste | NewController$ Targeted | LoseControl$ EOT | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const BEAR: &str = "Name:Test Evening Bear\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:";
const OWL: &str =
    "Name:Test Evening Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nK:Shroud\nOracle:Shroud";
const STEAL: &str = "Name:Test Evening Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Evening Ward\nManaCost:0\nTypes:Instant\nA:SP$ Pump | Defined$ Player | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[TRADE, BEAR, OWL, STEAL, WARD], &[]),
        1573,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
#[test]
fn both_groups_change_hands_even_if_a_stun_counter_replaces_untapping() {
    let mut sc = scene();
    let spell = sc.card(A, Hand, "Test Evening Deal");
    let a = sc.card(A, Battlefield, "Test Evening Bear");
    let b = sc.card(B, Battlefield, "Test Evening Owl");
    let c = sc.card(B, Battlefield, "Test Evening Bear");
    let d = sc.card(C, Battlefield, "Test Evening Bear");
    let land = sc.card(B, Battlefield, "Forest");
    for id in [a, b, d, land] {
        sc.tapped(id);
    }
    sc.counters(a, CounterKind::STUN, 1);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        words.contains("untap all creatures you control")
            || words.contains("Untap all creatures you control"),
        "{words}"
    );
    assert_eq!(words.matches("target opponent").count(), 1, "{words}");
    assert!(words.contains("gain haste until end of turn"), "{words}");
    s.cast("Test Evening Deal").target_player(B);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.object(a).counters_of(CounterKind::STUN), 0);
        for (id, controller, tapped, haste) in [
            (a, B, true, true),
            (b, A, false, true),
            (c, A, false, true),
            (d, C, true, false),
            (land, B, true, false),
        ] {
            let body = chars(&g.st, id);
            assert_eq!(
                (
                    body.controller,
                    g.st.object(id).tapped,
                    body.has(Keyword::Haste)
                ),
                (controller, tapped, haste)
            );
        }
        assert_eq!(g.count(|e| matches!(e, Event::ControlChanged { .. })), 3);
        for _ in 0..20 {
            if g.st.turn.active != A {
                break;
            }
            g.pass();
        }
        assert_eq!(g.st.turn.active, B);
        for (id, p) in [(a, A), (b, B), (c, B), (d, C)] {
            let body = chars(&g.st, id);
            assert_eq!(body.controller, p);
            assert!(!body.has(Keyword::Haste));
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn either_group_may_be_empty_and_the_old_control_effect_returns_at_cleanup() {
    for yours in [true, false] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Evening Deal");
        sc.card(A, Hand, "Test Evening Theft");
        let bear = sc.card(B, Battlefield, "Test Evening Bear");
        let mut s = Script::new(sc.build());
        if yours {
            s.cast("Test Evening Theft").target_object(bear).pass_all();
        }
        s.cast("Test Evening Deal").target_player(B).pass_all();
        assert_eq!(chars(&s.st, bear).controller, if yours { B } else { A });
        for _ in 0..20 {
            if s.st.turn.active != A {
                break;
            }
            s.pass();
        }
        assert_eq!(s.st.turn.active, B);
        assert_eq!(chars(&s.st, bear).controller, if yours { A } else { B });
    }
}
#[test]
fn an_illegal_opponent_prevents_even_your_own_creature_untapping() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Evening Deal");
    sc.card(A, Hand, "Test Evening Ward");
    let a = sc.card(A, Battlefield, "Test Evening Bear");
    sc.tapped(a);
    let mut s = Script::new(sc.build());
    s.cast("Test Evening Deal")
        .target_player(B)
        .cast("Test Evening Ward")
        .pass_all()
        .pass_all();
    assert!(s.st.object(a).tapped);
    assert_eq!(chars(&s.st, a).controller, A);
}
#[test]
fn losing_control_removes_the_attacker_from_combat() {
    let mut sc = scene();
    sc.turn(A, Step::PrecombatMain);
    let a = sc.card(A, Battlefield, "Test Evening Bear");
    sc.card(A, Hand, "Test Evening Deal");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: a,
            defender: C,
        }
    });
    s.cast("Test Evening Deal").target_player(B).pass_all();
    assert!(s.st.combat.as_ref().unwrap().attackers.is_empty());
    assert_eq!(chars(&s.st, a).controller, B);
}
#[test]
fn asymmetric_filters_or_duration_and_unrelated_targets_stay_blocked() {
    for bad in [
        TRADE.replace("!IsRemembered+", ""),
        TRADE.replace("Creature.!Is", "Land.!Is"),
        TRADE.replacen("AddKWs$ Haste | ", "", 1),
        TRADE.replace("Defined$ TargetedAndYou", "Defined$ You"),
        TRADE.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        TRADE.replace("LoseControl$ EOT", "LoseControl$ Untap"),
        TRADE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
