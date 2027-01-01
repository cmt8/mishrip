//! D-2449. CR 107.14, 120.4b, 603.2c, 608.2i, 614.7a and 616.1.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Window";
const WINDOW:&str="Name:Trial Window
ManaCost:0
Types:Enchantment
R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Permanent.OppCtrl,Opponent | ValidSource$ Card.YouCtrl,Emblem.YouCtrl | IsCombat$ False | Revolt$ True | ReplaceWith$ Grow | Description$ Text.
SVar:Grow:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ ReplaceCount$DamageAmount/Plus.3
T:Mode$ CounterAddedOnce | ValidPlayer$ You | CounterType$ ENERGY | TriggerZones$ Battlefield | Execute$ Burn | TriggerDescription$ Text.
SVar:Burn:DB$ DealDamage | ValidTgts$ Any | NumDmg$ TriggerCount$Amount
Oracle:Text.";
const CHARGE: &str = "Name:Trial Spark\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Trial Coil\nManaCost:1\nTypes:Artifact\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ You | ValidCounterType$ ENERGY | ReplaceWith$ Two | Description$ Text.\nSVar:Two:DB$ ReplaceCounter | ValidCounterType$ ENERGY | ChooseCounter$ True | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
const HIT: &str = "Name:Trial Bolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Trial Shell\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const FUSE: &str = "Name:Trial Fuse\nManaCost:1\nTypes:Artifact\nA:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Trial Snap\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const SINK: &str = "Name:Trial Battery\nManaCost:1\nTypes:Artifact\nA:AB$ GainLife | Cost$ PayEnergy<1> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WAVE: &str = "Name:Trial Tide\nManaCost:0\nTypes:Instant\nA:SP$ DamageAll | ValidCards$ Creature | ValidPlayers$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WALL: &str = "Name:Trial Guard\nManaCost:2\nTypes:Creature Crab\nPT:2/8\nOracle:Text.";
fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(WINDOW), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                WINDOW, CHARGE, DOUBLE, HIT, SHIELD, FUSE, BREAK, SINK, WAVE, WALL,
            ],
            &[],
        ),
        2449,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}

#[test]
fn the_energy_trigger_uses_the_actual_batch_even_after_spending() {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Trial Battery", "Trial Coil"]);
    sc.card(A, Hand, "Trial Spark");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.contains("one or more {E}")
            && words.contains("plus 3")
            && words.contains("left the battlefield this turn"),
        "{words}"
    );
    s.cast("Trial Spark").pass_all().target_player(B);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].facts.amount, 4);
    s.activate("Trial Battery").pay().pass_all();
    assert_eq!(s.st.player(A).life, 41);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 36);
}

#[test]
fn revolt_is_checked_for_each_positive_damage_recipient_using_the_source_controller() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Trial Fuse");
    let ours = sc.card(A, Battlefield, "Trial Guard");
    let theirs = sc.card(B, Battlefield, "Trial Guard");
    sc.cards(A, Hand, &["Trial Bolt", "Trial Tide", "Trial Snap"]);
    sc.card(B, Hand, "Trial Bolt");
    let other = sc.card(B, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    s.cast("Trial Snap").target_object(other).pass_all();
    s.cast("Trial Bolt").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 38);
    s.activate("Trial Fuse").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 34);
    s.cast("Trial Tide").pass_all();
    assert_eq!(s.st.player(A).life, 39);
    assert_eq!(s.st.player(B).life, 30);
    assert_eq!(s.st.object(ours).damage_marked, 1);
    assert_eq!(s.st.object(theirs).damage_marked, 4);
    s.pass().cast("Trial Bolt").target_player(A).pass_all();
    assert_eq!(s.st.player(A).life, 37);
}
#[test]
fn departure_while_the_trigger_is_pending_can_enable_or_remove_the_bonus() {
    for remove_source in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, NAME);
        let land = sc.card(A, Battlefield, "Island");
        sc.cards(A, Hand, &["Trial Spark", "Trial Snap"]);
        let mut s = Script::new(sc.build());
        s.cast("Trial Spark").pass_all().target_player(B);
        s.cast("Trial Snap")
            .target_object(if remove_source { source } else { land })
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(B).life, if remove_source { 38 } else { 35 });
    }
}

#[test]
fn the_affected_player_can_prevent_damage_before_the_bonus_even_if_the_enchantment_entered_late() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Trial Fuse");
    sc.cards(A, Hand, &[NAME, "Trial Shell", "Trial Bolt"]);
    let mut s = Script::new(sc.build());
    s.activate("Trial Fuse").target_player(A).pay().pass_all();
    s.cast(NAME).pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Trial Shell").target_player(B).pass_all();
    s.cast("Trial Bolt").target_player(B).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, B));
    for first in [false, true] {
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.pick("order", |_, o| {
            matches!(o,OptionDesc::Replacement{source,..}if *source==id) == first
        });
        assert_eq!(g.st.player(B).life, if first { 37 } else { 40 });
    }
}

#[test]
fn combat_damage_and_a_fresh_turn_ignore_prior_departures() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Trial Fuse");
    let attacker = sc.card(A, Battlefield, "Trial Guard");
    sc.card(A, Hand, "Trial Bolt");
    let mut s = Script::new(sc.build());
    s.activate("Trial Fuse")
        .target_player(A)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    for _ in 0..34 {
        if s.st.turn.active == B && s.who() == A {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.st.player(B).life, 38);
    s.cast("Trial Bolt").target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 36);
}

#[test]
fn unsupported_revolt_operations_and_unbound_trigger_quantities_stay_blocked() {
    for bad in [
        WINDOW.replace("Revolt$ True", "Revolt$ False"),
        WINDOW.replace("Plus.3", "Twice"),
        WINDOW.replace("Plus.3", "Plus.0"),
        WINDOW.replace("IsCombat$ False", "IsCombat$ True"),
        WINDOW.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        WINDOW.replace("TriggerCount$Amount", "TriggerCount$Other"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
