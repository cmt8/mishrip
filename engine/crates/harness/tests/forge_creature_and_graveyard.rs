//! D-1510. One opponent chooses one creature, then exile it and their graveyard together.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Winter Sweep";
const SWEEP:&str="Name:Test Winter Sweep
ManaCost:0
Types:Sorcery
A:SP$ ChooseCard | ValidTgts$ Opponent | Mandatory$ True | Choices$ Creature.TargetedPlayerCtrl | SubAbility$ Out | SpellDescription$ Text.
SVar:Out:DB$ ChangeZoneAll | Origin$ Battlefield,Graveyard | Destination$ Exile | DefinedPlayer$ Targeted | ChangeType$ Card.ChosenCard,Card.TargetedPlayerOwn+inZoneGraveyard
Oracle:Target opponent exiles a creature they control and their graveyard.";
const ROCK: &str = "Name:Test Frozen Wolf\nManaCost:1\nTypes:Creature Wolf\nPT:2/4\nK:Hexproof\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.\nOracle:Text.";
const CAT: &str = "Name:Test Snow Cat\nManaCost:1\nTypes:Creature Cat\nPT:4/4\nOracle:";
const TAKE: &str = "Name:Test Winter Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SAFE: &str = "Name:Test Winter Retreat\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SWEEP, ROCK, CAT, TAKE, SAFE], &[]),
        1510,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.cards(B, Hand, &["Test Winter Theft", "Test Winter Retreat"]);
    sc.card(B, Battlefield, "Island");
    sc.card(A, Graveyard, "Mountain");
    sc.card(C, Graveyard, "Forest");
    sc
}
#[test]
fn choose_from_current_control_without_targeting_or_sacrificing_after_restore() {
    let mut sc = scene();
    let wolf = sc.card(B, Battlefield, "Test Frozen Wolf");
    let other = sc.card(C, Battlefield, "Test Snow Cat");
    let cat = sc.card(C, Battlefield, "Test Snow Cat");
    let dead = sc.cards(
        B,
        Graveyard,
        &["Test Snow Cat", "Swamp", "Test Winter Theft"],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("Target opponent exiles a creature they control and their graveyard"),
        "{text}"
    );
    s.cast(NAME).target_player(B).pay().pass();
    s.cast("Test Winter Theft")
        .target_object(cat)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::ChooseCards));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Card { card: other }));
    assert!(s.st.zones.exile.is_empty());
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    for chosen in [cat, wolf] {
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        replay.pick("creature", |_, o| *o == OptionDesc::Card { card: chosen });
        assert_eq!(replay.kind(), ChoiceKind::Priority);
        assert!(replay.st.stack.is_empty());
        assert_eq!(replay.st.zones.exile.len(), 5);
        assert!(replay.st.zones.graveyards[B.index()].is_empty());
        assert_eq!(replay.st.zones.graveyards[C.index()].len(), 1);
        assert!(replay.find(A, Graveyard, "Mountain").is_some());
        assert!(replay.st.still_there(other));
        assert!(
            replay
                .st
                .still_there(if chosen == cat { wolf } else { cat })
        );
        for target in dead.iter().chain([&chosen]) {
            assert_eq!(
                replay.count(|e| matches!(e,Event::ZoneChange{old,to:Exile,..} if old==target)),
                1
            );
        }
    }
}
#[test]
fn each_nonempty_zone_is_processed_even_when_the_other_is_empty() {
    for creature in [false, true] {
        for grave in [false, true] {
            let mut sc = scene();
            if grave {
                sc.card(B, Graveyard, "Forest");
            }
            if creature {
                sc.card(B, Battlefield, "Test Frozen Wolf");
            }
            let mut s = Script::new(sc.build());
            s.cast(NAME).target_player(B).pay().pass_all();
            if creature {
                assert_eq!(s.kind(), ChoiceKind::ChooseCards);
                s.respond(Response::Pick(vec![0]));
            }
            assert_eq!(
                s.st.zones.exile.len(),
                usize::from(creature) + usize::from(grave)
            );
            assert!(s.st.stack.is_empty());
        }
    }
}
#[test]
fn a_lost_target_skips_both_zones() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, "Test Snow Cat");
    let dead = sc.card(B, Graveyard, "Island");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .target_player(B)
        .pay()
        .pass()
        .cast("Test Winter Retreat")
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert!(s.st.still_there(id) && s.st.still_there(dead));
    assert!(s.st.stack.is_empty());
}
#[test]
fn keep_other_distributions_and_choosers_blocked() {
    for bad in [
        SWEEP.replace("Mandatory$ True", "Mandatory$ False"),
        SWEEP.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        SWEEP.replace("DefinedPlayer$ Targeted", "DefinedPlayer$ You"),
        SWEEP.replace("Destination$ Exile", "Destination$ Hand"),
        SWEEP.replace("Card.TargetedPlayerOwn", "Card.YouOwn"),
        SWEEP.replace("Target opponent exiles", "You exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
