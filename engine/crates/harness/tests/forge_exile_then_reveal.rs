//! D-2819. CR 101.4, 115.3, 603.3, 608.2b,c,h–i, 701.20a, 701.24d,
//! 702.125a, 713.8c, 731.3c and 903.9a. See d2819-exile-then-reveal.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TRIAL:&str="Name:Test Solar Cycle
ManaCost:2
Types:Instant
K:Undaunted
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2 | RememberLKI$ True | SubAbility$ Loop | SpellDescription$ Text.
SVar:Loop:DB$ RepeatEach | Zone$ Exile | DefinedCards$ DirectRemembered | ChooseOrder$ True | UseImprinted$ True | RepeatSubAbility$ Find | SubAbility$ Finish
SVar:Find:DB$ DigUntil | Amount$ 1 | Defined$ ImprintedController | FoundDestination$ Battlefield | Valid$ Creature | RevealedDestination$ Library | RevealedLibraryPosition$ 0 | Shuffle$ True
SVar:Finish:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const CYCLE: &str = "Test Solar Cycle";
const BAT: &str = "Test Solar Bat";
const ELK: &str = "Test Solar Elk";
const WATCH: &str = "Test Solar Watch";
const RECALL: &str = "Test Solar Wind";
const TAKE: &str = "Test Solar Beam";
const GATE: &str = "Name:Test Solar Arch\nManaCost:1\nTypes:Creature Angel\nPT:1/1\n\
T:Mode$ Phase | Phase$ End of Turn | IsPresent$ Card.Self+YouCtrl+YouOwn | IsPresent2$ Creature.YouCtrl+YouOwn+namedTest Solar Light | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Join | TriggerDescription$ Text.\n\
SVar:Join:DB$ Meld | Primary$ Test Solar Arch | Secondary$ Test Solar Light | Name$ Test Solar Sun\n\
MeldPair:Test Solar Light\nAlternateMode:Meld\nOracle:Text.\nALTERNATE\n\
Name:Test Solar Sun\nManaCost:no cost\nTypes:Creature Angel\nPT:7/7\nOracle:";
const MATE: &str = "Name:Test Solar Light\nManaCost:1\nTypes:Creature Angel\nPT:1/1\nMeldPair:Test Solar Arch\nAlternateMode:Meld\nOracle:Text.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                TRIAL,
                GATE,
                MATE,
                "Name:Test Solar Bat\nManaCost:1\nTypes:Creature Bat\nPT:1/1\nOracle:",
                "Name:Test Solar Elk\nManaCost:2\nTypes:Creature Elk\nPT:2/2\nOracle:",
                "Name:Test Solar Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.",
                "Name:Test Solar Beam\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.",
                "Name:Test Solar Watch\nManaCost:3\nTypes:Creature Scout\nPT:2/3\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other+YouCtrl | Execute$ Observe | TriggerZones$ Battlefield | TriggerDescription$ Text.\nSVar:Observe:DB$ GainLife | LifeAmount$ 1 | Defined$ You\nOracle:Text.",
            ],
            &[],
        ),
        2819,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 3);
    }
    sc.cards(A, Hand, &[CYCLE, TAKE, RECALL, RECALL]);
    sc
}
fn steps(s: &Script) -> Vec<(PlayerId, usize)> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::Shuffled { player } => Some((*player, 0)),
            Event::Revealed { player, cards } => Some((*player, cards.len())),
            _ => None,
        })
        .collect()
}
#[test]
fn two_targets_are_mandatory_and_each_players_reveal_and_shuffle_finish_in_turn_order() {
    let mut sc = board();
    sc.card(B, Battlefield, BAT);
    let s = Script::new(sc.build());
    assert!(!s.can_cast(CYCLE));
    let mut sc = board();
    let b = sc.card(B, Battlefield, BAT);
    let c = sc.card(C, Battlefield, BAT);
    sc.card(B, Library, ELK);
    sc.card(B, Library, "Plains");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, CYCLE).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("two target creatures")
            && text.contains("its controller")
            && text.contains("shuffles"),
        "{text}"
    );
    s.cast(CYCLE).target_object(c);
    assert_eq!(s.options().len(), 1);
    s.target_object(b).pay().pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(steps(&s), [(B, 2), (B, 0), (C, 3), (C, 0)]);
    assert!(s.find(B, Battlefield, ELK).is_some());
    assert!(s.find(C, Battlefield, BAT).is_none());
}
#[test]
fn one_controller_reveals_twice_and_only_the_first_watcher_sees_the_second_enter() {
    let mut sc = board();
    let ids = sc.cards(B, Battlefield, &[BAT, BAT]);
    sc.cards(B, Library, &[WATCH, WATCH]);
    let mut s = Script::new(sc.build());
    s.cast(CYCLE)
        .target_object(ids[0])
        .target_object(ids[1])
        .pay()
        .pass_all();
    let trace = steps(&s);
    assert_eq!(trace.len(), 4);
    assert_eq!(trace[..2], [(B, 1), (B, 0)]);
    assert_eq!(trace[2].0, B);
    assert!(trace[2].1 >= 1);
    assert_eq!(trace[3], (B, 0));
    assert_eq!(s.st.stack.len(), 1);
    let life = s.st.player(B).life;
    s.pass_all();
    assert_eq!(s.st.player(B).life, life + 1);
}
#[test]
fn simultaneous_exile_uses_last_controllers_and_commander_choice_is_later() {
    let mut sc = board();
    let b = sc.commander(B, Battlefield, BAT);
    let c = sc.card(C, Battlefield, BAT);
    sc.card(A, Library, ELK);
    let mut s = Script::new(sc.build());
    s.cast(CYCLE).target_object(c).target_object(b).pay();
    s.cast(TAKE).target_object(b).pass_all().pass_all();
    assert_eq!(steps(&s), [(A, 1), (A, 0), (C, 3), (C, 0)]);
    assert!(s.find(A, Battlefield, ELK).is_some());
    assert_eq!(s.who(), B);
    s.pick("command zone", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(B, Command, BAT).is_some());
}

#[test]
fn no_reveal_for_a_departed_target_and_no_resolution_if_both_leave() {
    for both in [false, true] {
        let mut sc = board();
        let b = sc.card(B, Battlefield, BAT);
        let c = sc.card(C, Battlefield, BAT);
        let mut s = Script::new(sc.build());
        s.cast(CYCLE).target_object(c).target_object(b).pay();
        s.cast(RECALL).target_object(b).pass_all();
        if both {
            s.cast(RECALL).target_object(c).pass_all();
        }
        s.pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Fizzled { .. })),
            usize::from(both)
        );
        assert_eq!(s.st.zones.exile.len(), usize::from(!both));
        if both {
            assert!(steps(&s).is_empty());
        } else {
            assert_eq!(steps(&s), [(C, 3), (C, 0)]);
        }
    }
}
#[test]
fn one_melded_target_exiles_both_cards_and_yields_only_one_reveal_after_resume() {
    let mut sc = board();
    sc.cards(A, Battlefield, &["Test Solar Arch", "Test Solar Light"]);
    let b = sc.card(B, Battlefield, BAT);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    let sun = s.find(A, Battlefield, "Test Solar Sun").unwrap();
    s.cast(CYCLE)
        .target_object(sun)
        .target_object(b)
        .pay()
        .pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::OrderMeld {
            object: sun,
            zone: Exile
        }
    );
    assert!(steps(&s).is_empty());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Order(vec![1, 0]));
        assert_eq!(g.st.zones.exile.len(), 3);
        assert_eq!(steps(g), [(A, 3), (A, 0), (B, 3), (B, 0)]);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn only_a_complete_controller_reveal_loop_is_accepted() {
    assert_eq!(forge_test_blockers(TRIAL), Vec::<String>::new());
    for bad in [
        TRIAL.replace("TargetMin$ 2", "TargetMin$ 1"),
        TRIAL.replace("TargetMax$ 2", "TargetMax$ 3"),
        TRIAL.replace("ImprintedController", "You"),
        TRIAL.replace("ChooseOrder$ True", "ChooseOrder$ False"),
        TRIAL.replace("Zone$ Exile", "Zone$ Graveyard"),
        TRIAL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        TRIAL.replace("Amount$ 1", "Amount$ 2"),
        TRIAL.replace("Shuffle$ True", "Shuffle$ False"),
        TRIAL.replace("FoundDestination$ Battlefield", "FoundDestination$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
