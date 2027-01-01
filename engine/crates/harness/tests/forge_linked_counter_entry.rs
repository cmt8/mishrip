//! D-2013. One linked choice after one or more counters arrive together.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Bell Keeper";
const HOST:&str="Name:Test Bell Keeper
ManaCost:2
Types:Creature Human
PT:1/4
T:Mode$ Phase | ValidPlayer$ You | Phase$ BeginCombat | TriggerZones$ Battlefield | Execute$ File | TriggerDescription$ Text.
SVar:File:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | TargetMax$ 1 | TargetMin$ 0
A:AB$ PutCounter | Defined$ Self | Cost$ 0 | CounterType$ P1P1 | CounterNum$ 2 | SpellDescription$ Text.
T:Mode$ CounterAddedOnce | TriggerZones$ Battlefield | CounterType$ P1P1 | ValidCard$ Card.Self | Execute$ Recall | TriggerDescription$ Text.
SVar:Recall:DB$ ChangeZone | Hidden$ True | Mandatory$ True | Origin$ Exile | Destination$ Battlefield | ChangeType$ Creature.ExiledWithSource | GainControl$ True | WithCountersType$ FINALITY | RememberChanged$ True | SubAbility$ Speed
SVar:Speed:DB$ Pump | Defined$ Remembered | AtEOT$ Sacrifice | KW$ Haste | SubAbility$ Done
SVar:Done:DB$ Cleanup | ClearRemembered$ True
Oracle:Return a card to the battlefield under your control. It gains haste. Sacrifice it at the next end step.";
const FOX: &str = "Name:Test Bell Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/1\nOracle:";
const BIRD: &str = "Name:Test Bell Bird\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nOracle:";
const BOUNCE: &str = "Name:Test Bell Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Bell Thief\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    with_host(HOST)
}

fn with_host(host: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[host, FOX, BIRD, BOUNCE, TAKE], &[]),
        2013,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc
}

fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..80 {
        if s.st.turn.active == p && s.st.turn.step == step {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected decision {other:?}"),
        };
    }
    panic!("missed {step:?}");
}

#[test]
fn mandatory_return_survives_source_removal_and_finality_does_not_link_again() {
    let mut sc = scene();
    let fox = sc.card(B, Graveyard, "Test Bell Fox");
    sc.card(A, Hand, "Test Bell Recall");
    let mut s = Script::new(sc.build());
    let host = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        text.contains("finality counter")
            && text.contains("haste")
            && text.contains("next end step"),
        "{text}"
    );
    s.pass_all().target_object(fox).pass_all();
    s.activate(NAME).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.object(host).counters_of(CounterKind::PlusOne), 2);
    s.cast("Test Bell Recall").target_object(host).pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    let returned = s.find(B, Battlefield, "Test Bell Fox").unwrap();
    let c = chars(&s.st, returned);
    assert_eq!(c.controller, A);
    assert!(c.has(Keyword::Haste));
    assert_eq!(s.st.object(returned).counters_of(CounterKind::FINALITY), 1);
    advance(&mut s, A, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert!(s.find(B, Exile, "Test Bell Fox").is_some());
    assert!(s.find(B, Graveyard, "Test Bell Fox").is_none());
}

#[test]
fn resolve_chooses_only_creature_cards_still_linked_to_this_source() {
    let mut sc = scene();
    let fox = sc.card(B, Graveyard, "Test Bell Fox");
    let bird = sc.card(A, Graveyard, "Test Bell Bird");
    sc.card(B, Exile, "Test Bell Bird");
    let mut s = Script::new(sc.build());
    s.pass_all().target_object(fox).pass_all();
    advance(&mut s, B, Step::Upkeep);
    advance(&mut s, A, Step::BeginningOfCombat);
    s.target_object(bird).pass_all();
    s.activate(NAME).pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 2);
    let bird = s.find(A, Exile, "Test Bell Bird").unwrap();
    s.pick("take the bird", |_, o| {
        *o == OptionDesc::Card { card: bird }
    });
    assert!(s.find(A, Battlefield, "Test Bell Bird").is_some());
    assert!(s.find(B, Exile, "Test Bell Fox").is_some());
    advance(&mut s, A, Step::End);
    s.pass_all();
    s.activate(NAME).pass_all().pass_all();
    assert!(s.find(B, Battlefield, "Test Bell Fox").is_some());
    assert!(s.find(A, Exile, "Test Bell Bird").is_some());
}

#[test]
fn the_delayed_controller_cannot_sacrifice_an_opponents_permanent() {
    let mut sc = scene();
    let fox = sc.card(B, Graveyard, "Test Bell Fox");
    sc.card(B, Hand, "Test Bell Thief");
    let mut s = Script::new(sc.build());
    s.pass_all().target_object(fox).pass_all();
    s.activate(NAME).pass_all().pass_all();
    let returned = s.find(B, Battlefield, "Test Bell Fox").unwrap();
    advance(&mut s, A, Step::End);
    s.pass()
        .cast("Test Bell Thief")
        .target_object(returned)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(returned).zone, Battlefield);
    assert_eq!(chars(&s.st, returned).controller, B);
    advance(&mut s, B, Step::Upkeep);
    assert!(chars(&s.st, returned).has(Keyword::Haste));
}

#[test]
fn no_linked_creature_means_no_entry() {
    for choose in [false, true] {
        let mut sc = scene();
        let land = sc.card(A, Graveyard, "Forest");
        sc.card(B, Exile, "Test Bell Bird");
        let mut s = Script::new(sc.build());
        s.pass_all();
        if choose {
            s.target_object(land);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all().activate(NAME).pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(B, Exile, "Test Bell Bird").is_some());
        assert_eq!(s.st.zones.battlefield.len(), 1);
    }
}

#[test]
fn adapting_again_without_new_counters_does_not_trigger_another_entry() {
    let mut sc = with_host(&HOST.replace(
        "Defined$ Self | Cost$ 0 | CounterType$ P1P1 | CounterNum$ 2",
        "Cost$ 1 | Adapt$ 3",
    ));
    sc.cards(A, Battlefield, &["Forest"; 2]);
    let bird = sc.card(A, Graveyard, "Test Bell Bird");
    let mut s = Script::new(sc.build());
    s.pass_all().target_object(bird).pass_all();
    s.activate(NAME).pay().pass_all().pass_all();
    assert!(s.find(A, Battlefield, "Test Bell Bird").is_some());
    s.activate(NAME).pay().pass_all();
    assert!(s.st.stack.is_empty());
}

#[test]
fn reject_different_pairs_timing_and_effects() {
    for bad in [
        HOST.replace("Phase$ BeginCombat", "Phase$ Upkeep"),
        HOST.replace("CounterAddedOnce", "CounterAdded"),
        HOST.replace("Mandatory$ True", "Mandatory$ False"),
        HOST.replace("GainControl$ True", "GainControl$ False"),
        HOST.replace("AtEOT$ Sacrifice", "AtEOT$ Exile"),
        HOST.replace("KW$ Haste", "KW$ Flying"),
        HOST.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
