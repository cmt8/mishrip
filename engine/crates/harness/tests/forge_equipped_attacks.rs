//! D-1787. CR 301.5, 508.3 and 603.4.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TOOL:&str="Name:Test Siege Pennant
ManaCost:3
Types:Artifact Equipment
K:Equip:1
T:Mode$ Attacks | ValidCard$ Card.EquippedBy | TriggerZones$ Battlefield | IsPresent$ Creature.attacking+!EquippedBy | NoResolvingCheck$ True | Execute$ Learn | TriggerDescription$ Text.
SVar:Learn:DB$ Draw | NumCards$ 2
Oracle:Whenever equipped creature and at least one other creature attack, draw two cards.";
const FOX: &str = "Name:Test Rally Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const KILL: &str = "Name:Test Rush\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact,Creature | SpellDescription$ Text.\nOracle:Text.";
fn attack(card: &str, host: Option<usize>, n: usize) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[card, FOX, KILL], &[]),
        1787,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let tool = sc.card(C, Battlefield, "Test Siege Pennant");
    let troops = sc.cards(A, Battlefield, &["Test Rally Fox"; 3]);
    if let Some(i) = host {
        sc.attach(tool, troops[i]);
    }
    sc.card(A, Hand, "Test Rush");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(tool)).join(" ");
    assert!(
        text.contains("equipped creature and at least") && text.contains("other creature"),
        "{text}"
    );
    s.pass_all();
    for (i, &attacker) in troops.iter().take(n).enumerate() {
        s.pick("split attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: if i == 0 { B } else { C },
            }
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s
}
#[test]
fn a_split_attack_triggers_once_for_the_equipment_controller_and_does_not_recheck() {
    for remove in ["Test Siege Pennant", "Test Rally Fox"] {
        let mut s = attack(TOOL, Some(0), 2);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].controller, C);
        s.cast("Test Rush").target(remove).pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.zones.hands[C.index()].len(), 2);
            assert!(g.st.zones.hands[A.index()].is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn the_host_must_attack_and_never_counts_as_its_own_companion() {
    for (host, n) in [(None, 3), (Some(0), 1), (Some(2), 2)] {
        assert!(attack(TOOL, host, n).st.stack.is_empty());
    }
    let pair = TOOL
        .replace(
            "NoResolvingCheck$ True",
            "NoResolvingCheck$ True | PresentCompare$ GE2",
        )
        .replace("one other creature", "two other creatures");
    for n in 1..=3 {
        assert_eq!(
            attack(&pair, Some(0), n).st.stack.len(),
            usize::from(n == 3)
        );
    }
}
#[test]
fn reject_other_domains_and_live_checks() {
    for bad in [
        TOOL.replace("NoResolvingCheck$ True", "NoResolvingCheck$ False"),
        TOOL.replace("Card.EquippedBy", "Card.Self"),
        TOOL.replace("!EquippedBy", "!EnchantedBy"),
        TOOL.replace("Execute$", "PresentCompare$ LT2 | Execute$"),
        TOOL.replace("Execute$", "PresentZone$ Graveyard | Execute$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
