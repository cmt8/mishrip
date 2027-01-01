//! D-1449. See docs/rules-notes/d1449-optional-death-return.md.
use card_model::{CounterKind::MinusOne, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::controller_of,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Grave Kite";
const KITE:&str="Name:Test Grave Kite
ManaCost:0
Types:Creature Bird
PT:2/4
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Mark | TriggerDescription$ Text.
SVar:Mark:DB$ PutCounter | CounterType$ M1M1 | CounterNum$ 1 | TargetMin$ 0 | TargetMax$ 2 | ValidTgts$ Creature
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.OppCtrl+counters_GE1_M1M1 | TriggerZones$ Battlefield | Execute$ Hunt | ResolvedLimit$ 1 | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Hunt:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | Defined$ TriggeredNewCardLKICopy
Oracle:Mark up to two creatures.\\nWhen an opponent's marked creature dies, you may return it to the battlefield under your control. Do this only once each turn.";
const SMALL: &str = "Name:Test Tiny Stoat\nManaCost:0\nTypes:Creature Weasel\nPT:1/1\nOracle:";
const BIG: &str =
    "Name:Test Big Stoat\nManaCost:0\nTypes:Legendary Creature Weasel\nPT:3/3\nOracle:";
const RAT: &str = "Name:Test Rat\nManaCost:1\nTypes:Creature Rat\nPT:2/2\nOracle:";
const KILL: &str = "Name:Test Snap\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const OUT: &str = "Name:Test Ban\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const WARD: &str = "Name:Test Gate Watcher\nManaCost:1\nTypes:Creature Human\nPT:2/2\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Battlefield | ValidCard$ Creature.!token+!wasCast | ReplaceWith$ Out | Description$ Text.\nSVar:Out:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True\nOracle:Text.";
const SEAL: &str = "Name:Test Gate Lock\nManaCost:2\nTypes:Artifact\nR:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen | Description$ Text.\nS:Mode$ CantBeCast | Origin$ Graveyard,Library | Description$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KITE, SMALL, BIG, RAT, KILL, OUT, WARD, SEAL], &[]),
        1449,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Snap",
            "Test Snap",
            "Test Snap",
            "Test Snap",
            "Test Ban",
        ],
    );
    sc
}
fn pair() -> (Scenario, ObjectId, ObjectId) {
    let mut sc = setup();
    sc.card(A, Battlefield, NAME);
    let first = sc.card(B, Battlefield, "Test Rat");
    let last = sc.card(B, Battlefield, "Test Big Stoat");
    for id in [first, last] {
        sc.counters(id, MinusOne, 1);
    }
    (sc, first, last)
}
fn kill(s: &mut Script, id: ObjectId) {
    s.cast("Test Snap").target_object(id).pass_all();
}
fn choose(s: &mut Script, yes: bool) {
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::MayAbility));
    s.pick("return", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn marking_an_opponents_creature_can_cause_the_death_itself() {
    let mut sc = setup();
    let kite = sc.card(A, Hand, NAME);
    let own = sc.card(A, Battlefield, "Test Tiny Stoat");
    let other = sc.card(B, Battlefield, "Test Tiny Stoat");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(kite)).join(" ");
    assert!(
        text.contains("-1/-1")
            && text.contains("only once each turn")
            && text.contains("under your control"),
        "{text}"
    );
    s.cast(NAME).pass_all();
    s.target_object(own).target_object(other).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    choose(&mut s, true);
    let returned = s.find(B, Battlefield, "Test Tiny Stoat").unwrap();
    assert_eq!(controller_of(&s.st, returned), A);
    assert_eq!(s.st.object(returned).counters_of(MinusOne), 0);
    assert!(s.find(A, Graveyard, "Test Tiny Stoat").is_some());
}
#[test]
fn a_later_trigger_can_spend_the_action_or_leave_it_for_the_earlier_one() {
    for accept in [true, false] {
        let (sc, first, last) = pair();
        let mut s = Script::new(sc.build());
        kill(&mut s, first);
        kill(&mut s, last);
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            choose(g, accept);
            g.pass_all();
            if !accept {
                choose(g, true);
            }
            assert_eq!(g.kind(), ChoiceKind::Priority);
            let returned = g
                .find(
                    B,
                    Battlefield,
                    if accept { "Test Big Stoat" } else { "Test Rat" },
                )
                .unwrap();
            assert_eq!(controller_of(&g.st, returned), A);
            assert_eq!(g.st.actions_taken_this_turn.len(), 1);
            assert_eq!(g.st.zones.graveyards[B.index()].len(), 1);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn missing_card_ban_or_commander_departure_do_not_spend_the_action() {
    for reason in ["ban", "moved", "commander"] {
        let mut sc = setup();
        sc.card(A, Battlefield, NAME);
        let first = if reason == "commander" {
            sc.commander(B, Battlefield, "Test Big Stoat")
        } else {
            sc.card(B, Battlefield, "Test Big Stoat")
        };
        let next = sc.card(B, Battlefield, "Test Rat");
        for id in [first, next] {
            sc.counters(id, MinusOne, 1);
        }
        let ban = (reason == "ban").then(|| sc.card(A, Battlefield, "Test Gate Lock"));
        let mut s = Script::new(sc.build());
        kill(&mut s, first);
        if reason == "moved" {
            let grave = s.find(B, Graveyard, "Test Big Stoat").unwrap();
            s.cast("Test Ban").target_object(grave).pass_all();
        } else if reason == "commander" {
            s.pick("command", |_, o| *o == OptionDesc::Accept);
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.actions_taken_this_turn.is_empty());
        if let Some(ban) = ban {
            kill(&mut s, ban);
        }
        kill(&mut s, next);
        s.pass_all();
        choose(&mut s, true);
        assert!(s.find(B, Battlefield, "Test Rat").is_some());
    }
}
#[test]
fn redirecting_the_return_to_exile_spends_the_action() {
    let (mut sc, first, next) = pair();
    sc.card(A, Battlefield, "Test Gate Watcher");
    let mut s = Script::new(sc.build());
    kill(&mut s, first);
    s.pass_all();
    choose(&mut s, true);
    assert!(s.find(B, Exile, "Test Rat").is_some());
    kill(&mut s, next);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.actions_taken_this_turn.len(), 1);
}
#[test]
fn reject_other_limits_events_and_destinations() {
    for (from, to) in [
        ("ResolvedLimit$ 1", "ResolvedLimit$ 2"),
        ("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        ("GainControl$ True | ", ""),
        (
            "Destination$ Battlefield | GainControl",
            "Destination$ Hand | GainControl",
        ),
    ] {
        assert!(
            !forge_test_blockers(&KITE.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
