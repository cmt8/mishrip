//! D-1008. See docs/rules-notes/d1008-granted-entry-counters.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Bay Guide\nManaCost:0\nTypes:Enchantment Creature Spirit\nPT:1/1\n\
 S:Mode$ Continuous | Affected$ Creature.IsCommander+YouOwn | AddReplacementEffect$ Arrival & Company | Description$ Text.\n\
 SVar:Arrival:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Mark\n\
 SVar:Company:Event$ Moved | ValidCard$ Creature.Other+YouCtrl | Destination$ Battlefield | ActiveZones$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ Mark\n\
 SVar:Mark:DB$ PutCounter | ETB$ True | CounterType$ P1P1 | Defined$ ReplacedCard\nOracle:Text.";
const LEADER: &str =
    "Name:Test Bay Pilot\nManaCost:0\nTypes:Legendary Creature Human\nPT:2/2\nOracle:";
const MATE: &str = "Name:Test Bay Mate\nManaCost:0\nTypes:Creature Elf\nPT:2/1\nOracle:";
const SUMMON: &str = "Name:Test Bay Recovery\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const HIRE: &str = "Name:Test Bay Hire\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(leader: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, leader, MATE, SUMMON, HIRE], &[]),
        1008,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
fn count(s: &Script, name: &str) -> u32 {
    let id = s.find(A, Battlefield, name).unwrap();
    s.st.object(id).counters_of(C::PlusOne)
}
#[test]
fn a_commander_gets_its_own_replacement_once_then_gives_an_extra_counter_to_others() {
    for commander in [false, true] {
        let mut sc = scene(LEADER);
        let guide = sc.card(A, Battlefield, "Test Bay Guide");
        if commander {
            sc.commander(A, Command, "Test Bay Pilot");
        } else {
            sc.card(A, Hand, "Test Bay Pilot");
        }
        sc.card(A, Hand, "Test Bay Mate");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(guide)).join(" ");
        assert!(
            text.to_lowercase().contains("commander creatures you own"),
            "{text}"
        );
        s.cast("Test Bay Pilot").pass_all();
        assert_eq!(count(&s, "Test Bay Pilot"), u32::from(commander));
        s.cast("Test Bay Mate").pass_all();
        assert_eq!(count(&s, "Test Bay Mate"), u32::from(commander));
    }
}
#[test]
fn a_simultaneous_arrival_cannot_supply_a_replacement_for_a_peer() {
    for prior in [false, true] {
        let mut sc = scene(LEADER);
        sc.card(
            A,
            if prior { Battlefield } else { Graveyard },
            "Test Bay Guide",
        );
        sc.commander(A, Graveyard, "Test Bay Pilot");
        sc.card(A, Graveyard, "Test Bay Mate");
        sc.card(A, Hand, "Test Bay Recovery");
        let mut s = Script::new(sc.build());
        s.cast("Test Bay Recovery").pass_all();
        assert_eq!(count(&s, "Test Bay Pilot"), u32::from(prior));
        assert_eq!(count(&s, "Test Bay Mate"), 0);
        assert_eq!(count(&s, "Test Bay Guide"), 0);
    }
}
#[test]
fn the_owner_grants_but_the_new_controller_benefits() {
    for owner in [A, B] {
        let mut sc = scene(LEADER);
        sc.card(owner, Battlefield, "Test Bay Guide");
        let leader = sc.commander(B, Battlefield, "Test Bay Pilot");
        sc.cards(A, Hand, &["Test Bay Hire", "Test Bay Mate"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Bay Hire").target_object(leader).pass_all();
        s.cast("Test Bay Mate").pass_all();
        assert_eq!(count(&s, "Test Bay Mate"), u32::from(owner == B));
    }
}
#[test]
fn two_grants_and_a_printed_replacement_each_apply_once() {
    let mut sc = scene(&LEADER.replace("Oracle:", "K:etbCounter:P1P1:2\nOracle:"));
    sc.cards(A, Battlefield, &["Test Bay Guide"; 2]);
    sc.commander(A, Hand, "Test Bay Pilot");
    let mut s = Script::new(sc.build());
    s.cast("Test Bay Pilot").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.options().len(), 3);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("second grant", |_, o| {
            matches!(o, OptionDesc::Replacement { nth: 1, .. })
        });
        g.pick(
            "first grant",
            |_, o| matches!(o,OptionDesc::Replacement{ability,..} if ability.granted),
        );
        assert_eq!(count(g, "Test Bay Pilot"), 4);
        assert_eq!(g.kind(), ChoiceKind::Priority);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn invalid_recipients_and_entry_windows_stay_blocked() {
    for bad in [
        GUIDE.replace("Defined$ ReplacedCard", "Defined$ Self"),
        GUIDE.replace("ETB$ True", "ETB$ False"),
        GUIDE.replace(
            "ValidCard$ Card.Self",
            "ValidCard$ Card.Self | ActiveZones$ Battlefield",
        ),
        GUIDE.replace("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
