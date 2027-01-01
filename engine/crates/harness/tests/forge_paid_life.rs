//! D-2114. See docs/rules-notes/d2114-paid-life.md.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FONT: &str = "Test Crimson Gauge";
const GAUGE: &str = "Name:Test Crimson Gauge\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ PayLife | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Count | TriggerDescription$ Text.\n\
 SVar:Count:DB$ PutCounter | Defined$ Self | CounterType$ BLOOD | CounterNum$ X\n\
 SVar:X:TriggerCount$LifeAmount\n\
 A:AB$ Destroy | Cost$ SubCounter<3/BLOOD> | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LAND: &str = "Name:Test Marsh\nManaCost:no cost\nTypes:Land Swamp\n\
 R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ Tap | ReplacementResult$ Updated | Description$ Text.\n\
 SVar:Tap:DB$ Tap | ETB$ True | Defined$ Self | UnlessCost$ PayLife<2> | UnlessPayer$ You\nOracle:Text.";
const ROCK: &str = "Name:Test Coal\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T PayLife<1> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
const STUDY: &str = "Name:Test History\nManaCost:R UP UP\nTypes:Instant\nA:SP$ Draw | Cost$ R UP UP PayLife<3> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Bite\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const PING: &str = "Name:Test Scrape\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LAMP: &str = "Name:Test Lamp\nManaCost:1\nTypes:Artifact\nA:AB$ Draw | Cost$ PayLife<3> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Dark Glass\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ LifeReduced | ValidPlayer$ Opponent | PlayerTurn$ True | ReplaceWith$ Double | ActiveZones$ Battlefield | Description$ Text.\n\
 SVar:Double:DB$ ReplaceEffect | VarName$ Amount | VarValue$ ReplaceCount$Amount/Twice\nOracle:Text.";
const FOX: &str = "Name:Test Brittle Fox\nManaCost:R\nTypes:Creature Fox\nPT:1/1\n\
 S:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Player.Opponent | Type$ Spell | Cost$ PayLife<2> | Description$ Text.\nOracle:Text.";
const TWO: &str = "Name:Test Rest\nManaCost:1\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[GAUGE, LAND, ROCK, STUDY, LOSS, PING, LAMP, MIRROR, FOX, TWO],
            &[],
        ),
        2114,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.card(p, Battlefield, FONT);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn blood(s: &Script, p: PlayerId) -> u32 {
    s.st.object(s.find(p, Battlefield, FONT).unwrap())
        .counters_of(CounterKind::Named(CounterName::new("blood").unwrap()))
}
#[test]
fn accepted_entry_payment_triggers_and_decline_does_nothing() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Marsh");
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(s.find(A, Battlefield, FONT).unwrap()))
            .join(" ")
            .contains("Whenever you pay life")
    );
    s.pick("play land", |_, o| matches!(o, OptionDesc::PlayLand { .. }));
    assert!(s.st.stack.is_empty());
    let save = save_json(&s.st);
    for yes in [true, false] {
        let mut g = Script::new(load_json(&save).unwrap());
        g.pick("entry payment", |_, o| {
            *o == if yes {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        assert_eq!(g.st.stack.len(), usize::from(yes));
        assert_eq!(blood(&g, A), 0);
        if yes {
            g.pass_all();
        }
        assert_eq!(blood(&g, A), if yes { 2 } else { 0 });
        assert_eq!(blood(&g, B), 0);
    }
}
#[test]
fn mana_payment_two_phyrexian_symbols_and_an_independent_life_cost() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Coal");
    sc.card(A, Hand, "Test History");
    let mut s = Script::new(sc.build());
    s.cast("Test History").pay();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 3);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Order(vec![2, 0, 1]));
        assert_eq!(g.st.stack.len(), 4);
        let mut paid = g.st.stack[1..]
            .iter()
            .map(|o| o.facts.amount)
            .collect::<Vec<_>>();
        paid.sort_unstable();
        assert_eq!(paid, [1, 3, 4]);
        g.pass_all().pass_all().pass_all();
        assert_eq!(blood(g, A), 8);
        assert_eq!(g.st.player(A).life, 32);
        assert_eq!(g.st.player(A).drawn_this_turn, 0);
        g.pass_all();
        assert_eq!(g.st.player(A).drawn_this_turn, 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn distinct_targeting_costs_survive_the_mana_window() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Rest");
    sc.card(A, Battlefield, "Forest");
    let one = sc.card(B, Battlefield, "Test Brittle Fox");
    let two = sc.card(B, Battlefield, "Test Brittle Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Rest").target_object(one).target_object(two);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    saved.pay();
    assert_eq!(saved.kind(), ChoiceKind::OrderTriggers);
    saved
        .respond(Response::Order(vec![0, 1]))
        .pass_all()
        .pass_all();
    assert_eq!(blood(&saved, A), 4);
    assert_eq!(saved.st.player(A).life, 36);
}
#[test]
fn price_and_actual_loss_are_distinct_and_counters_can_be_spent() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Dark Glass");
    sc.card(B, Battlefield, "Test Lamp");
    sc.card(A, Battlefield, "Test Brittle Fox");
    let mut s = Script::new(sc.build());
    s.pass().activate("Test Lamp").pay();
    assert_eq!(s.st.player(B).life, 34);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(blood(&s, B), 3);
    assert_eq!(blood(&s, A), 0);
    s.pass()
        .activate(FONT)
        .target("Test Brittle Fox")
        .pay()
        .pass_all();
    assert_eq!(blood(&s, B), 0);
    assert!(s.find(A, Graveyard, "Test Brittle Fox").is_some());
}
#[test]
fn damage_and_life_loss_are_not_payments() {
    let mut sc = scene();
    sc.cards(A, Hand, &["Test Bite", "Test Scrape"]);
    let mut s = Script::new(sc.build());
    for name in ["Test Bite", "Test Scrape"] {
        s.cast(name).target_player(A).pay().pass_all();
        assert!(s.st.stack.is_empty());
    }
    assert_eq!(s.st.player(A).life, 37);
    assert_eq!(blood(&s, A), 0);
    for bad in ["Player.Active", "You+Opponent"] {
        assert!(
            !forge_test_blockers(
                &GAUGE.replace("ValidPlayer$ You", &format!("ValidPlayer$ {bad}"))
            )
            .is_empty()
        );
    }
    assert!(
        !forge_test_blockers(&GAUGE.replace("TriggerCount$LifeAmount", "TriggerCount$Amount"))
            .is_empty()
    );
}
