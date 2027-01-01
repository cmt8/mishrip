//! D-1509. Delirium and a limit set by the entering spell's X.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Echo Fair";
const FAIR:&str="Name:Test Echo Fair
ManaCost:X 1
Types:Enchantment
R:Event$ DamageDone | Delirium$ True | ActiveZones$ Battlefield | ValidSource$ Card.YouCtrl,Emblem.YouCtrl | ValidTarget$ Permanent,Player | IsCombat$ False | ReplaceWith$ Twice | Description$ Text.
SVar:Twice:DB$ ReplaceEffect | VarName$ DamageAmount | VarValue$ ReplaceCount$DamageAmount/Twice
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Hit | TriggerDescription$ Text.
SVar:Hit:DB$ DealDamage | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ X | NumDmg$ X
SVar:X:Count$xPaid
Oracle:Text.";
const BIG: &str = "Name:Test Fair Bear\nManaCost:2\nTypes:Artifact Creature Bear\nPT:2/9\nOracle:";
const PING: &str = "Name:Test Fair Shot\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | NumDmg$ 1 | ValidTgts$ Any | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Fair Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(grave: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[FAIR, BIG, PING, KILL], &[]),
        1509,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Plains", 8);
        sc.card(p, Hand, "Test Fair Shot");
    }
    sc.card(A, Hand, NAME);
    sc.card(A, Hand, "Test Fair Fall");
    sc.cards(A, Battlefield, &["Forest"; 6]);
    sc.cards(A, Graveyard, grave);
    sc
}
#[test]
fn the_same_x_limits_distinct_targets_and_sets_the_damage_to_each() {
    for delirium in [false, true] {
        let mut sc = scene(&["Test Fair Bear", "Forest", "Plains"]);
        sc.card(if delirium { A } else { B }, Graveyard, NAME);
        let creatures = sc.cards(B, Battlefield, &["Test Fair Bear"; 3]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("four or more card types")
                && text.contains("noncombat damage")
                && text.contains("up to X target creatures")
                && text.contains("X damage"),
            "{text}"
        );
        s.cast(NAME).x(2).pay().pass_all();
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
        assert_eq!(s.options().len(), 3);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Pick(vec![0, 2])).pass_all();
            assert_eq!(
                g.st.object(creatures[0]).damage_marked,
                if delirium { 4 } else { 2 }
            );
            assert_eq!(g.st.object(creatures[1]).damage_marked, 0);
            assert_eq!(
                g.st.object(creatures[2]).damage_marked,
                if delirium { 4 } else { 2 }
            );
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn check_types_at_damage_time_after_one_target_leaves() {
    let mut sc = scene(&["Forest", "Test Fair Bear"]);
    let ids = sc.cards(B, Battlefield, &["Test Fair Bear"; 2]);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .x(3)
        .pay()
        .pass_all()
        .respond(Response::Pick(vec![0, 1]));
    // The instant is the fourth type. Only one target is still legal.
    s.cast("Test Fair Fall")
        .target_object(ids[0])
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(ids[1]).damage_marked, 6);
    s.cast("Test Fair Shot").target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 18);
    s.pass()
        .cast("Test Fair Shot")
        .target_player(A)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 19);
}
#[test]
fn zero_or_no_targets_and_combat_damage() {
    for x in [0, 2] {
        let mut sc = scene(&["Forest", "Test Fair Bear", NAME]);
        let attacker = sc.card(A, Battlefield, "Test Fair Bear");
        let mut s = Script::new(sc.build());
        s.cast(NAME).x(x).pay().pass_all();
        if x > 0 {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
            s.respond(Response::Pick(Vec::new()));
        }
        if !s.st.stack.is_empty() {
            s.pass_all();
        }
        assert_eq!(s.st.object(attacker).damage_marked, 0);
        s.pass_all().pass_all();
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all().pass_all();
        assert_eq!(s.st.player(B).life, 18);
    }
}
#[test]
fn unsupported_conditions_and_disconnected_limits_remain_blocked() {
    for bad in [
        FAIR.replace("Delirium$ True", "Delirium$ False"),
        FAIR.replace("IsCombat$ False", "IsCombat$ True"),
        FAIR.replace("Card.YouCtrl,Emblem.YouCtrl", "Card.OppCtrl"),
        FAIR.replace("NumDmg$ X", "NumDmg$ 2"),
        FAIR.replace("Card.Self", "Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
