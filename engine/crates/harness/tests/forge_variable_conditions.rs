//! D-309. Invented cards. See docs/rules-notes/d309-variable-conditions.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, HIDDEN, Seat},
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MOTH: &str = "Name:Test Archive Moth\nManaCost:G G\nTypes:Creature Insect\nPT:1/1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Look | TriggerDescription$ Text.\n\
 SVar:Look:DB$ Dig | DigNum$ Light | ChangeNum$ 1 | Optional$ True | DestinationZone$ Library | LibraryPosition$ 0 | RestRandomOrder$ True | SubAbility$ Prize\n\
 SVar:Prize:DB$ WinsGame | Defined$ You | ConditionCheckSVar$ Pages | ConditionSVarCompare$ LELight\n\
 SVar:Pages:Count$ValidLibrary Card.YouOwn\nSVar:Light:Count$Devotion.Green\nOracle:Look at the top cards. Put the rest back in a random order.";
const GATE: &str = "Name:Test Archive Gate\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ Opponent | TriggerZones$ Battlefield | CheckSVar$ Theirs | SVarCompare$ GTMine | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 2\nSVar:Theirs:Count$Valid Creature.ControlledBy TriggeredPlayer\nSVar:Mine:Count$Valid Creature.YouCtrl\nOracle:Text.";
const READER: &str = "Name:Test Archive Reader\nManaCost:0\nTypes:Creature Fox\nPT:1/2\n\
 S:Mode$ Continuous | AffectedDefined$ Self | AddPower$ 2 | CheckSVar$ Mine | SVarCompare$ GTTheirs | Description$ Text.\n\
 SVar:Mine:Count$ValidHand Card.YouOwn\nSVar:Theirs:PlayerCountOpponents$HighestCardsInHand\nOracle:Text.";
const KILL: &str = "Name:Test Banish Moth\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup(library: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[MOTH, GATE, READER, KILL], &[]),
        309,
    );
    sc.library(A, "Forest", library);
    sc.library(B, "Forest", 7);
    sc.library(C, "Forest", 7);
    sc.turn(A, Step::PrecombatMain);
    sc
}

// CR 104.2b, 608.2c, 700.5, 701.20e (2026-11-06).
#[test]
fn private_look_then_compare_the_whole_library_to_devotion() {
    for (n, take) in [(1, false), (2, true), (2, false), (3, true), (3, false)] {
        let mut sc = setup(n);
        sc.cards(A, Battlefield, &["Forest", "Forest"]);
        sc.card(B, Battlefield, "Test Archive Moth");
        sc.card(A, Hand, "Test Archive Moth");
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast("Test Archive Moth").pay().pass_all().pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
        assert_eq!(s.options().len(), n.min(2));
        let seen = EventView::new(&start, Seat::Spectator).redact(&s.events);
        assert!(seen.iter().any(
            |e| matches!(e,Event::LookedAt {player:A,cards} if *cards == vec![HIDDEN;n.min(2)])
        ));
        let OptionDesc::Card { card } = s.options().last().unwrap().clone() else {
            panic!()
        };
        let choice = Response::Pick(if take {
            vec![s.options().len() - 1]
        } else {
            vec![]
        });
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
        let i = s.events.len();
        s.respond(choice.clone());
        restored.respond(choice);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
        assert_eq!(s.events[i..], restored.events);
        let lib = &s.st.zones.libraries[A.index()];
        assert_eq!(lib.len(), n);
        if take {
            assert_eq!(lib.last(), Some(&card));
        } else if n > 2 {
            assert_eq!(lib.last(), start.zones.libraries[A.index()].first());
        }
        assert_eq!(
            s.st.result.as_ref().map(|r| r.winner),
            (n <= 2).then_some(Some(A))
        );
    }
}

// CR 603.4, 608.2h. A later condition cannot suppress the trigger.
#[test]
fn removing_the_source_can_reduce_devotion_to_zero() {
    for n in [0, 1] {
        let mut sc = setup(n);
        sc.cards(A, Battlefield, &["Forest", "Forest"]);
        sc.cards(A, Hand, &["Test Archive Moth", "Test Banish Moth"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Archive Moth").pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Banish Moth")
            .target("Test Archive Moth")
            .pass_all()
            .pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::LookedAtLibrary { .. })), 0);
        assert_eq!(
            s.st.result.as_ref().map(|r| r.winner),
            (n == 0).then_some(Some(A))
        );
    }
}

// CR 603.4, 608.2a. A third player's creatures cannot satisfy the condition.
#[test]
fn only_the_player_whose_step_began_counts_at_both_checks() {
    for (ahead, remove) in [(false, false), (true, false), (true, true)] {
        let mut sc = setup(3);
        sc.turn(B, Step::PostcombatMain);
        sc.cards(
            A,
            Battlefield,
            &["Test Archive Gate", "Test Archive Reader"],
        );
        sc.cards(
            C,
            Battlefield,
            &[
                "Test Archive Reader",
                "Test Archive Reader",
                "Test Archive Reader",
            ],
        );
        let target = sc.card(B, Battlefield, "Test Archive Reader");
        if ahead {
            sc.card(B, Battlefield, "Test Archive Reader");
        }
        sc.card(B, Hand, "Test Banish Moth");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.stack.len(), usize::from(ahead));
        if remove {
            s.cast("Test Banish Moth").target_object(target).pass_all();
        }
        if ahead {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, if ahead && !remove { 42 } else { 40 });
    }
}

// CR 611.3a, 613.4c. Tying any opponent removes the bonus.
#[test]
fn a_larger_hand_than_each_opponent_is_a_live_comparison() {
    let mut sc = setup(3);
    let reader = sc.card(A, Battlefield, "Test Archive Reader");
    sc.cards(A, Hand, &["Test Archive Reader", "Forest", "Forest"]);
    sc.cards(B, Hand, &["Forest", "Forest"]);
    sc.cards(C, Hand, &["Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, reader).power, Some(3));
    s.cast("Test Archive Reader");
    assert_eq!(chars(&s.st, reader).power, Some(1));
}

#[test]
fn unrelated_operands_and_unknown_comparisons_stay_blocked() {
    for bad in [
        GATE.replace("Creature.YouCtrl", "Land.YouCtrl"),
        GATE.replace("Creature.ControlledBy", "Creature.YouCtrl+ControlledBy"),
        GATE.replace("GTMine", "GEMine"),
        READER.replace("Card.YouOwn", "Land.YouOwn"),
        MOTH.replace("LELight", "LTMissing"),
        MOTH.replace("Card.YouOwn", "Card.OppOwn"),
        MOTH.replace("Card.YouOwn", "Land.YouOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// CR 608.2h. The first instruction fixes X for the resolution.
// Moving the permanent before the comparison cannot change that X.
#[test]
fn a_repeated_svar_reads_the_original_value_even_after_the_source_leaves() {
    let card = "Name:Test Archive Bell\nManaCost:R R\nTypes:Artifact\n\
    A:AB$ GainLife | Cost$ T | LifeAmount$ N | SubAbility$ Break | SpellDescription$ Text.\n\
    SVar:Break:DB$ Destroy | Defined$ Self | SubAbility$ Reward\n\
    SVar:Reward:DB$ GainLife | LifeAmount$ 4 | ConditionCheckSVar$ Left | ConditionSVarCompare$ LEN\n\
    SVar:Left:Count$ValidLibrary Card.YouOwn\nSVar:N:Count$Devotion.Red\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card], &[]),
        309,
    );
    sc.card(A, Battlefield, "Test Archive Bell");
    sc.library(A, "Forest", 2);
    sc.library(B, "Forest", 5);
    let mut s = Script::new(sc.build());
    s.activate("Test Archive Bell").pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Archive Bell").is_some());
    assert_eq!(s.st.player(A).life, 46);
}
