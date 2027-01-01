//! D-1887. CR 122, 400.7, 406, 508.5, 608.2h and 614.6.
use card_model::{CounterKind, UndercityRoom as Room, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Passage Shade";
const SHADE: &str = "Name:Test Passage Shade\nManaCost:1\nTypes:Creature Shade\nPT:2/3\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature.OppCtrl | ReplaceWith$ Away | Description$ Text.\n\
SVar:Away:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Place\n\
SVar:Place:DB$ PutCounter | Defined$ Remembered | CounterType$ CHARGE | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Drain | CheckSVar$ Finished | TriggerDescription$ Text.\n\
SVar:Drain:DB$ LoseLife | Defined$ TriggeredDefendingPlayer | LifeAmount$ Marked\n\
SVar:Finished:DungeonsCompleted$Amount\n\
SVar:Marked:TriggeredDefendingPlayer$ValidExile Card.YouOwn+counters_GE1_CHARGE\nOracle:Text.";
const CUT: &str = "Name:Test Passage Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GUARD: &str = "Name:Test Passage Guard\nManaCost:2\nTypes:Creature Dog\nPT:2/2\nOracle:";
const KEY: &str = "Name:Test Passage Key\nManaCost:0\nTypes:Instant\nA:SP$ TakeInitiative | SpellDescription$ Text.\nOracle:Text.";
const TOKENS: &[(&str, &str)] = &[
    (
        "c_a_treasure_sac",
        "Name:Test Passage Cache\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:Text.",
    ),
    (
        "b_4_1_skeleton_menace",
        "Name:Test Passage Bones\nManaCost:no cost\nColors:black\nTypes:Creature Skeleton\nPT:4/1\nK:Menace\nOracle:Text.",
    ),
];
fn setup() -> (Script, ObjectId, [ObjectId; 3]) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SHADE, CUT, GUARD, KEY], TOKENS),
        1887,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 11);
    }
    sc.turn(A, Step::PrecombatMain);
    let shade = sc.card(A, Battlefield, NAME);
    let others = [A, B, C].map(|p| sc.card(p, Battlefield, "Test Passage Guard"));
    let marked = sc.card(B, Exile, "Forest");
    sc.counters(marked, CounterKind::CHARGE, 3);
    sc.card(B, Exile, "Forest");
    sc.cards(A, Hand, &["Test Passage Key"; 5]);
    sc.cards(A, Hand, &["Test Passage Cut"; 3]);
    (Script::new(sc.build()), shade, others)
}
fn attack(s: &mut Script, id: ObjectId) {
    s.pass_all().pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    while s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
}
fn kill(s: &mut Script, id: ObjectId) {
    s.cast("Test Passage Cut").target_object(id).pass_all();
}
#[test]
fn only_an_opponents_dying_creature_is_exiled_and_completion_is_required() {
    let (mut s, shade, [ours, other, _]) = setup();
    kill(&mut s, ours);
    assert!(s.find(A, Graveyard, "Test Passage Guard").is_some());
    kill(&mut s, other);
    let exile = s.find(B, Exile, "Test Passage Guard").unwrap();
    assert_eq!(s.st.object(exile).counters_of(CounterKind::CHARGE), 1);
    attack(&mut s, shade);
    assert!(s.st.stack.is_empty());
}
#[test]
fn count_cards_owned_by_the_defender_at_resolution_once_each() {
    let (mut s, shade, [_, guard, another]) = setup();
    let text = rules_text(s.st.card_def(shade)).join(" ");
    assert!(
        text.contains("completed a dungeon")
            && text.contains("that player owns")
            && text.contains("charge counter"),
        "{text}"
    );
    s.cast("Test Passage Key")
        .pass_all()
        .pass_all()
        .pass_all()
        .respond(Response::Pick(vec![0]));
    for next in [Room::Forge, Room::Trap] {
        s.cast("Test Passage Key").pass_all().pass_all().pick(
            "room",
            |_, o| matches!(o,OptionDesc::Instruction{text,..} if text.starts_with(next.name())),
        );
        if next == Room::Forge {
            s.target_object(shade);
        } else {
            s.target_player(C);
        }
        s.pass_all();
    }
    for _ in 0..2 {
        s.cast("Test Passage Key").pass_all().pass_all().pass_all();
    }
    assert_eq!(s.st.player(A).completed_dungeons, 1);
    attack(&mut s, shade);
    assert_eq!(s.st.stack.len(), 1);
    kill(&mut s, guard);
    kill(&mut s, another);
    let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
    g.pass_all();
    assert_eq!(g.st.player(B).life, 38);
    assert_eq!(g.st.player(C).life, 35);
}
#[test]
fn do_not_ignore_extra_counters_or_another_owner() {
    for bad in [
        SHADE.replace("CounterType$ CHARGE", "CounterType$ CHARGE | CounterNum$ 2"),
        SHADE.replace("Card.YouOwn", "Card.OppOwn"),
        SHADE.replace("GE1_CHARGE", "GE2_CHARGE"),
        SHADE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
