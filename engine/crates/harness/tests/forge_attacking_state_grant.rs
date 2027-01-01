//! D-1831. An attacker returns another attacker with a state trigger.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Tide Runner";
const RUNNER: &str = "Name:Test Tide Runner\nManaCost:4\nTypes:Legendary Creature Fox\nPT:3/3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Return | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Return:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouOwn | Tapped$ True | Attacking$ True | RememberChanged$ True | SubAbility$ Grant\n\
 SVar:Grant:DB$ Animate | Defined$ Remembered | Duration$ Permanent | Triggers$ Check | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Check:Mode$ Always | TriggerZones$ Battlefield | IsPresent$ Fox.YouCtrl+Legendary | PresentCompare$ EQ0 | Execute$ Out | TriggerDescription$ Text.\n\
 SVar:Out:DB$ ChangeZone | Defined$ Self | Origin$ Battlefield | Destination$ Exile\nOracle:Text.";
const OWL: &str = "Name:Test Cliff Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/2\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Life | TriggerDescription$ Text.\n\
 SVar:Life:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const DENY: &str = "Name:Test Narrow Escape\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Frost Wave\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Red Sunset\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str =
    "Name:Test White Fox\nManaCost:0\nTypes:Legendary Creature Fox\nPT:1/1\nK:Flash\nOracle:Flash";
const BAN: &str = "Name:Test Winter Vault\nManaCost:1\nTypes:Artifact\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen\nOracle:Text.";
fn begin(ban: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[RUNNER, OWL, DENY, KILL, TAKE, FOX, BAN], &[]),
        1831,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    let source = sc.card(A, Battlefield, NAME);
    let owl = sc.card(A, Graveyard, "Test Cliff Owl");
    sc.card(B, Graveyard, "Test Cliff Owl");
    sc.card(A, Graveyard, "Island");
    sc.cards(
        A,
        Hand,
        &["Test Frost Wave", "Test Narrow Escape", "Test White Fox"],
    );
    sc.card(B, Hand, "Test Red Sunset");
    sc.card(C, Battlefield, "Test White Fox");
    if ban {
        sc.card(B, Battlefield, "Test Winter Vault");
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("tapped and attacking") && text.contains("don't control a legendary Fox"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: source,
            defender: B,
        }
    });
    assert_eq!(s.options().len(), 1);
    s.target_object(owl);
    s
}
fn attack(s: &mut Script) -> ObjectId {
    let id = s.find(A, Battlefield, "Test Cliff Owl").unwrap();
    assert!(s.st.object(id).tapped);
    assert_eq!(s.kind(), ChoiceKind::ChooseDefender { attacker: id });
    s.pick("choose a different defender", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: C,
        }
    });
    assert_eq!(s.st.player(A).life, 40);
    id
}
#[test]
fn only_the_returned_creature_gains_the_trigger_and_a_counter_allows_retriggering() {
    let mut s = begin(false);
    s.pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let id = attack(g);
        assert!(g.st.stack.is_empty());
        g.cast("Test Frost Wave").target(NAME).pass_all();
        assert_eq!(g.st.stack.len(), 1);
        let first = g.st.stack[0].id;
        g.cast("Test Narrow Escape").target_object(first).pass_all();
        assert_eq!(g.st.stack.len(), 1);
        assert_ne!(g.st.stack[0].id, first);
        assert_eq!(
            g.count(|e| matches!(e,Event::Triggered{source,..} if *source==id)),
            2
        );
        g.cast("Test White Fox").pass_all().pass_all();
        assert!(g.find(A, Exile, "Test Cliff Owl").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn already_true_on_entry_after_source_loss_and_a_different_legend_can_satisfy_the_test() {
    for replace in [false, true] {
        let mut s = begin(false);
        s.cast("Test Frost Wave").target(NAME).pass_all();
        if replace {
            s.cast("Test White Fox").pass_all();
        }
        s.pass_all();
        attack(&mut s);
        assert_eq!(s.st.stack.len(), usize::from(!replace));
        if !replace {
            s.pass_all();
            assert!(s.find(A, Exile, "Test Cliff Owl").is_some());
        }
    }
}
#[test]
fn state_condition_follows_the_entrants_current_controller() {
    let mut s = begin(false);
    s.pass_all();
    let owl = attack(&mut s);
    s.pass()
        .cast("Test Red Sunset")
        .target_object(owl)
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, B);
    s.pass_all();
    assert!(s.find(A, Exile, "Test Cliff Owl").is_some());
    assert!(s.find(A, Battlefield, NAME).is_some());
}
#[test]
fn blocked_entry_leaves_the_card_in_the_graveyard_without_granting_a_trigger() {
    let mut s = begin(true);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, "Test Cliff Owl").is_some());
    s.cast("Test Frost Wave").target(NAME).pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_incompatible_returns_and_conditions() {
    for bad in [
        RUNNER.replace("Creature.YouOwn", "Creature"),
        RUNNER.replace("Attacking$ True", "Attacking$ False"),
        RUNNER.replace("Duration$ Permanent", "Duration$ EndOfTurn"),
        RUNNER.replace("PresentCompare$ EQ0", "PresentCompare$ GT0"),
        RUNNER.replace("Fox.YouCtrl", "Fox.OppCtrl"),
        RUNNER.replace("Destination$ Exile", "Destination$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
