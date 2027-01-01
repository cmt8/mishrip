//! D-2002. CR 107.3a and 701.68. The largest creature need not pay.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Winter Light";
const LIGHT:&str="Name:Test Winter Light
ManaCost:1
Types:Instant
S:Mode$ RaiseCost | Activator$ You | EffectZone$ All | Type$ Spell | ValidCard$ Card.Self | Cost$ Blight<X> | Description$ Text.
A:SP$ DamageAll | ValidCards$ Creature.OppCtrl | ValidPlayers$ Player.Opponent | XMax$ Limit | Announce$ X | NumDmg$ X | SpellDescription$ Text.
SVar:Limit:Count$Valid Creature.YouCtrl$GreatestCardToughness
SVar:X:Count$xPaid
Oracle:Text.";
const BUG: &str = "Name:Test Winter Bee\nManaCost:0\nTypes:Creature Insect\nPT:1/1\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ U\nOracle:Text.";
const OWL: &str = "Name:Test Winter Owl\nManaCost:2\nTypes:Creature Bird\nPT:1/6\nS:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Winter Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/3\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LIGHT, BUG, OWL, FOX], &[]),
        2002,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn cr_601_2b_the_maximum_and_eligible_payers_are_independent() {
    let mut sc = scene();
    let payer = sc.card(A, Battlefield, "Test Winter Bee");
    let owl = sc.card(A, Battlefield, "Test Winter Owl");
    sc.card(A, Battlefield, "Island");
    sc.card(B, Battlefield, "Test Winter Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    for part in [
        "blight x",
        "greatest toughness",
        "each opponent",
        "x damage",
    ] {
        assert!(text.contains(part), "{text}");
    }
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 6 });
    s.respond(Response::Number(5)).pay();
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseForCounters {
            kind: K::MinusOne,
            count: 5
        }
    );
    assert_eq!(s.options(), [OptionDesc::Card { card: payer }]);
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    g.respond(Response::Pick(vec![0]));
    assert!(g.find(A, Graveyard, "Test Winter Bee").is_some());
    assert_eq!(g.st.object(owl).counters_of(K::MinusOne), 0);
    let spell = g.st.stack.last().unwrap();
    assert_eq!(chars(&g.st, spell.id).mana_value(), 1);
    assert_eq!(spell.x, 5);
    g.pass_all();
    assert!(g.find(B, Graveyard, "Test Winter Fox").is_some());
    assert_eq!([A, B, C].map(|p| g.st.player(p).life), [40, 35, 35]);
}
#[test]
fn cr_118_3_reserve_a_legal_creature_through_mana_production() {
    for group in [
        vec!["Island"],
        vec!["Test Winter Owl", "Island"],
        vec!["Test Winter Bee"],
    ] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &group);
        sc.card(B, Battlefield, "Test Winter Fox");
        let s = Script::new(sc.build());
        assert!(!s.can_cast(NAME));
    }
}
#[test]
fn cr_107_3a_count_current_toughness_then_keep_the_announced_value() {
    for n in [0, 3] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Island");
        let payer = sc.card(A, Battlefield, "Test Winter Fox");
        sc.counters(payer, K::PlusOne, 2);
        sc.card(B, Battlefield, "Test Winter Owl");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 5 });
        s.respond(Response::Number(n)).pay();
        s.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(chars(&s.st, payer).toughness, Some(5 - n as i32));
        assert_eq!(s.st.player(C).life, 40 - n as i32);
    }
}
#[test]
fn reject_other_caps_payment_modes_and_x_bindings() {
    for bad in [
        LIGHT.replace("GreatestCardToughness", "GreatestCardPower"),
        LIGHT.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        LIGHT.replace("All | Type", "Battlefield | Type"),
        LIGHT.replace("Activator$ You", "Activator$ Opponent"),
        LIGHT.replace("ManaCost:1", "ManaCost:X"),
        LIGHT.replace("NumDmg$ X", "NumDmg$ 3"),
        LIGHT.replace("Count$xPaid", "Number$1"),
        LIGHT.replace("Announce$ X | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
