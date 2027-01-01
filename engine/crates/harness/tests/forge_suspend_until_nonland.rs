//! D-2258. CR 400.7j, 508.3d, 702.62. Only the match gets suspend.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CLOCK:&str="Name:Test Time Scout
ManaCost:2 U
Types:Creature Wizard
PT:2/2
T:Mode$ AttackersDeclared | AttackingPlayer$ You | TriggerZones$ Battlefield | Execute$ Search | TriggerDescription$ Text.
SVar:Search:DB$ DigUntil | Valid$ Card.nonLand | FoundDestination$ Exile | RevealedDestination$ Exile | RememberFound$ True | SubAbility$ Set
SVar:Set:DB$ PutCounter | Defined$ Remembered | CounterType$ TIME | CounterNum$ 3 | SubAbility$ Lend
SVar:Lend:DB$ Pump | Defined$ Remembered.withoutSuspend | KW$ Suspend | Duration$ Permanent | PumpZone$ Exile | SubAbility$ Finish
SVar:Finish:DB$ Cleanup | ClearRemembered$ True
A:AB$ TimeTravel | Cost$ 0 | SorcerySpeed$ True | Amount$ 3 | SpellDescription$ Text.
Oracle:Text.";
const GIFT: &str = "Name:Test Bell\nManaCost:5 W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Messenger\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const RETURN: &str = "Name:Test Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
fn start(cards: &[&str], printed: bool) -> (Script, ObjectId) {
    let spell = if printed {
        GIFT.replace("Oracle:", "K:Suspend:6:W\nOracle:")
    } else {
        GIFT.into()
    };
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CLOCK, &spell, FOX, RETURN], &[]),
        2258,
    );
    sc.turn(A, Step::BeginningOfCombat);
    let source = sc.card(A, Battlefield, "Test Time Scout");
    sc.tapped(source);
    let attackers = sc.cards(A, Battlefield, &["Test Messenger"; 2]);
    sc.cards(A, Library, cards);
    sc.card(A, Hand, "Test Retreat");
    sc.library(B, "Plains", 12);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("nonland card")
            && text.contains("time counters")
            && text.contains("gains suspend"),
        "{text}"
    );
    s.pass_all();
    for attacker in attackers {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
    }
    assert_eq!(s.st.stack.len(), 1);
    (s, source)
}
fn advance(s: &mut Script, step: Step) {
    for _ in 0..100 {
        if s.st.turn.active == A && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        s.pass();
    }
    panic!("missing {step:?}");
}
fn can_travel(s: &Script, source: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source))
}

#[test]
fn cr_508_3d_two_attackers_one_trigger_and_time_travel_releases_only_the_match() {
    for printed in [false, true] {
        let (mut s, source) = start(&["Test Messenger", "Test Bell", "Swamp", "Forest"], printed);
        s.pass_all();
        assert!(!can_travel(&s, source));
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.zones.exile.len(), 3);
        assert!(s.find(A, Library, "Test Messenger").is_some());
        for land in ["Swamp", "Forest"] {
            let id = s.find(A, Exile, land).unwrap();
            assert_eq!(s.st.object(id).counters_of(CounterKind::TIME), 0);
        }
        let card = s.find(A, Exile, "Test Bell").unwrap();
        assert_eq!(s.st.object(card).counters_of(CounterKind::TIME), 3);
        advance(&mut s, Step::PostcombatMain);
        assert!(can_travel(&s, source));
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for s in [&mut s, &mut loaded] {
            s.activate("Test Time Scout").pass_all();
            for left in (0..3).rev() {
                s.pick("remove time", |_, o| {
                    *o == OptionDesc::AdjustCounter {
                        object: card,
                        kind: CounterKind::TIME,
                        add: false,
                    }
                });
                assert_eq!(s.st.object(card).counters_of(CounterKind::TIME), left);
            }
            // A printed instance was never granted a second copy.
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
            assert_eq!(s.options(), [OptionDesc::Card { card }]);
            s.respond(Response::Pick(vec![0]));
            assert_eq!(s.st.stack.len(), 1);
            assert_eq!(
                s.st.object(s.st.stack[0].id).arrived.cast.unwrap().from,
                Exile
            );
            s.pass_all();
            assert_eq!(s.st.player(A).life, 43);
            assert!(s.find(A, Graveyard, "Test Bell").is_some());
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn cr_702_62a_source_removal_before_resolution_leaves_a_working_upkeep_trigger() {
    let (mut s, source) = start(&["Forest", "Test Bell"], false);
    s.cast("Test Retreat")
        .target_object(source)
        .pass_all()
        .pass_all();
    let card = s.find(A, Exile, "Test Bell").unwrap();
    assert!(s.find(A, Hand, "Test Time Scout").is_some());
    advance(&mut s, Step::Upkeep);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.object(card).counters_of(CounterKind::TIME), 2);
}
#[test]
fn cr_609_3_all_lands_stay_exiled_and_there_is_no_draw() {
    for deck in [&["Forest", "Plains"][..], &[]] {
        let (mut s, _) = start(deck, false);
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), deck.len());
        assert!(s.st.stack.is_empty());
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::SpellCast { .. } | Event::Drew { .. } | Event::DrewFromEmptyLibrary { .. }
            )),
            0
        );
        for &id in &s.st.zones.exile {
            assert_eq!(s.st.object(id).counters_of(CounterKind::TIME), 0);
        }
        advance(&mut s, Step::PostcombatMain);
        s.activate("Test Time Scout").pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}
#[test]
fn reject_different_destinations_missing_memory_and_mismatched_grants() {
    for (before, after) in [
        ("FoundDestination$ Exile", "FoundDestination$ Hand"),
        (
            "RevealedDestination$ Exile",
            "RevealedDestination$ Graveyard",
        ),
        ("CounterType$ TIME", "CounterType$ CHARGE"),
        ("CounterNum$ 3", "CounterNum$ 0"),
        ("Remembered.withoutSuspend", "Remembered"),
        ("RememberFound$ True", "RememberFound$ False"),
        ("Duration$ Permanent", "Duration$ UntilYourNextTurn"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        let bad = CLOCK.replace(before, after);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
