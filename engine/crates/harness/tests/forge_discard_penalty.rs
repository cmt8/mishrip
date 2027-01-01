//! D-1832. CR 101.4, 701.9. Each opponent who couldn't discard.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Storm Sail";
const SHIP:&str="Name:Test Storm Sail
ManaCost:2
Types:Artifact Spacecraft
PT:4/4
K:Station:4
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE2_CHARGE | AddTrigger$ Penalty | Description$ STATION 2+ Text.
SVar:Penalty:Mode$ Discarded | ValidCard$ Card.OppOwn | TriggerZones$ Battlefield | Execute$ Sting | TriggerDescription$ Text.
SVar:Sting:DB$ LoseLife | Defined$ TriggeredCardController | LifeAmount$ 1
S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.counters_GE4_CHARGE | AddType$ Creature | AddKeyword$ Flying & Deathtouch | AddTrigger$ Raid | Description$ STATION 4+ Flying, deathtouch,,,Text.
SVar:Raid:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Pitch | TriggerDescription$ Text.
SVar:Pitch:DB$ Discard | Mode$ TgtChoose | Defined$ Opponent | NumCards$ 1 | RememberDiscarded$ True | SubAbility$ Lose
SVar:Lose:DB$ LoseLife | Defined$ OppNonRememberedController | LifeAmount$ 2 | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Station (Tap another creature you control: Put charge counters equal to its power on this Spacecraft. Station only as a sorcery.)";
const WALKER:&str="Name:Test Evening Guide
ManaCost:3
Types:Legendary Planeswalker Test
Loyalty:2
A:AB$ Discard | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | Defined$ Player | NumCards$ 1 | Mode$ TgtChoose | RememberDiscarded$ True | SubAbility$ Lose | SpellDescription$ Text.
SVar:Lose:DB$ LoseLife | Defined$ OppNonRememberedController | LifeAmount$ 4 | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const BOX: &str = "Name:Test Quiet Halls\nManaCost:1\nTypes:Artifact\n\
R:Event$ Moved | ValidCard$ Card.YouCtrl | EffectOnly$ True | ActiveZones$ Battlefield | Discard$ True | ReplaceWith$ Store | Optional$ True | Description$ Text.\n\
SVar:Store:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Library | NoShuffle$ True | Hidden$ True\nOracle:Text.";
fn scene(source: &str, step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[source, BOX], &[]),
        1832,
    );
    sc.turn(A, step);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc
}
#[test]
fn discarders_are_penalized_by_a_separate_trigger() {
    let mut sc = scene(SHIP, Step::BeginningOfCombat);
    let ship = sc.card(A, Battlefield, NAME);
    sc.counters(ship, CounterKind::CHARGE, 4);
    sc.card(A, Hand, "Swamp");
    sc.card(B, Hand, "Island");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(ship)).join(" ");
    assert!(
        text.contains("each opponent who couldn't discard")
            || text.contains("Each opponent who couldn't discard"),
        "{text}"
    );
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: ship,
                defender: B,
            }
        })
        .pass_all();
    if s.kind() == ChoiceKind::Discard {
        s.respond(Response::Pick(vec![0]));
    }
    assert!(s.find(A, Hand, "Swamp").is_some());
    assert!(s.find(B, Graveyard, "Island").is_some());
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.player(C).life, 38);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 39);
    assert_eq!(s.st.player(C).life, 38);
}
#[test]
fn controller_can_also_discard_but_cannot_be_penalized() {
    let mut sc = scene(WALKER, Step::PrecombatMain);
    let walker = sc.card(A, Battlefield, "Test Evening Guide");
    sc.counters(walker, CounterKind::LOYALTY, 2);
    sc.cards(B, Hand, &["Island", "Swamp"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Evening Guide").pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::Discard, B));
    assert!(player_view(&s.st, A).decision.is_none());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Pick(vec![1]));
        for (p, life) in [(A, 40), (B, 40), (C, 36)] {
            assert_eq!(g.st.player(p).life, life);
        }
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn even_a_face_down_discard_to_the_library_counts() {
    let mut sc = scene(WALKER, Step::PrecombatMain);
    let walker = sc.card(A, Battlefield, "Test Evening Guide");
    sc.counters(walker, CounterKind::LOYALTY, 2);
    sc.card(B, Battlefield, "Test Quiet Halls");
    sc.card(A, Hand, "Swamp");
    let card = sc.card(B, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.activate("Test Evening Guide").pass_all();
    while s.kind() == ChoiceKind::Discard {
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!((s.kind(), s.who()), (ChoiceKind::DiscardOnTop, B));
    s.pick("put on top", |_, o| *o == OptionDesc::Card { card });
    assert!(s.find(B, Library, "Island").is_some());
    assert!(s.find(A, Graveyard, "Swamp").is_some());
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.player(C).life, 36);
}
#[test]
fn reject_different_groups_or_unrelated_memory() {
    for bad in [
        SHIP.replace("Defined$ Opponent", "Defined$ You"),
        SHIP.replace("RememberDiscarded$ True | ", ""),
        SHIP.replace("NumCards$ 1", "NumCards$ 2"),
        WALKER.replace("NumCards$ 1", "NumCards$ 2"),
        WALKER.replace("DB$ LoseLife", "DB$ GainLife"),
        WALKER.replace("LifeAmount$ 4", "LifeAmount$ 0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
