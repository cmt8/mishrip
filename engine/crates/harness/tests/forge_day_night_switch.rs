//! D-2516. CR 502.4, 614.12, 702.145, 732.
//! See docs/rules-notes/d2516-day-night-switch.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    seat_view,
    testing::Scenario,
    turn::{
        Step,
        TimeOfDay::{Day, Night},
    },
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DUSK: &str = "Name:Test Silver Dusk\nManaCost:0\nTypes:Instant\n\
 A:SP$ DayTime | Value$ Night | SpellDescription$ Text.\nOracle:It becomes night.";
const DAWN: &str = "Name:Test Pink Dawn\nManaCost:0\nTypes:Instant\n\
 A:SP$ DayTime | Value$ Day | SpellDescription$ Text.\nOracle:It becomes day.";
const DIAL: &str = "Name:Test Brass Dial\nManaCost:0\nTypes:Artifact\n\
 R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | DayTime$ Neither | ReplaceWith$ First | ReplacementResult$ Updated | Description$ Text.\n\
 SVar:First:DB$ DayTime | Value$ Day\n\
 A:AB$ DayTime | Cost$ 1 T | Value$ Switch | SorcerySpeed$ True | SpellDescription$ Text.\n\
 T:Mode$ DayTimeChanges | Execute$ Gift | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Gift:DB$ GainLife | LifeAmount$ 2\n\
 Oracle:If it's neither day nor night, it becomes day as Test Brass Dial enters.\\n{1}, {T}: If it's night, it becomes day. Otherwise, it becomes night. Activate only as a sorcery.\\nWhenever day becomes night or night becomes day, you gain 2 life.";
const SHIFT: &str = "Name:Test First Watch\nManaCost:0\nTypes:Creature Wolf\nPT:1/1\nK:Daybound\n\
 AlternateMode:DoubleFaced\nOracle:Daybound\n\nALTERNATE\n\n\
 Name:Test Last Watch\nManaCost:no cost\nTypes:Creature Werewolf\nPT:3/3\nK:Nightbound\n\
 T:Mode$ DayTimeChanges | Execute$ Gift | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Gift:DB$ GainLife | LifeAmount$ 3\n\
 Oracle:Nightbound\\nWhenever day becomes night or night becomes day, you gain 3 life.";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![DUSK, DAWN];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        2516,
    );
    for player in [A, B] {
        sc.library(player, "Forest", 12);
    }
    sc.card(A, Battlefield, "Plains");
    sc
}

#[test]
fn cr_614_12_initial_designation_during_entry_is_public_and_does_not_trigger() {
    let mut sc = scene(&[DIAL]);
    sc.card(A, Hand, "Test Brass Dial");
    let initial = sc.build();
    let mut watch = EventView::new(&initial, Seat::Spectator);
    let mut s = Script::new(initial);
    s.cast("Test Brass Dial").pay().pass_all();
    assert_eq!(s.st.time_of_day, Some(Day));
    assert_eq!(seat_view(&s.st, Seat::Spectator).time_of_day, Some(Day));
    let id = s.find(A, Battlefield, "Test Brass Dial").unwrap();
    let events = watch.redact(&s.events);
    let start = events
        .iter()
        .position(|e| {
            matches!(
                e,
                Event::TimeOfDayChanged {
                    previous: None,
                    now: Day
                }
            )
        })
        .unwrap();
    let entry = events
        .iter()
        .position(|e| matches!(e,Event::ZoneChange{new,to:Battlefield,..} if *new==id))
        .unwrap();
    assert!(start < entry);
    assert!(s.st.stack.is_empty());
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        text.contains("neither day nor night") && text.contains("whenever day becomes night"),
        "{text}"
    );
    s.activate("Test Brass Dial").pay().pass_all();
    assert_eq!(s.st.time_of_day, Some(Night));
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).life, 40);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
}

#[test]
fn cr_732_1a_start_repeat_enter_at_night_and_switch_both_ways() {
    let mut sc = scene(&[DIAL]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Silver Dusk",
            "Test Silver Dusk",
            "Test Silver Dusk",
            "Test Brass Dial",
        ],
    );
    let mut s = Script::new(sc.build());
    for name in ["Test Silver Dusk", "Test Brass Dial", "Test Silver Dusk"] {
        s.cast(name).pay().pass_all();
        assert_eq!(s.st.time_of_day, Some(Night));
        assert!(s.st.stack.is_empty());
    }
    assert_eq!(s.count(|e| matches!(e, Event::TimeOfDayChanged { .. })), 1);
    s.activate("Test Brass Dial").pay().pass_all();
    assert_eq!(s.st.time_of_day, Some(Day));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all()
        .cast("Test Silver Dusk")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.time_of_day, Some(Night));
    assert_eq!(s.st.player(A).life, 44);
}

#[test]
fn cr_732_1a_switch_from_neither_and_resolve_against_the_current_time() {
    for respond in [false, true] {
        let mut sc = scene(&[DIAL]);
        sc.card(A, Battlefield, "Test Brass Dial");
        sc.card(A, Hand, "Test Silver Dusk");
        let mut s = Script::new(sc.build());
        s.activate("Test Brass Dial").pay();
        assert_eq!(s.st.time_of_day, None);
        if respond {
            s.cast("Test Silver Dusk").pay().pass_all();
            assert_eq!(s.st.time_of_day, Some(Night));
            assert_eq!(s.st.stack.len(), 1);
        }
        s.pass_all();
        assert_eq!(s.st.time_of_day, Some(if respond { Day } else { Night }));
        assert_eq!(s.st.stack.len(), usize::from(respond));
    }
}

#[test]
fn cr_502_4_trigger_during_untap_waits_until_upkeep() {
    let mut sc = scene(&[DIAL]);
    sc.card(B, Battlefield, "Test Brass Dial");
    sc.st.time_of_day = Some(Day);
    sc.turn(A, Step::End);
    let mut s = Script::new(sc.build());
    for _ in 0..10 {
        if s.st.turn.active == B {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert_eq!(s.st.time_of_day, Some(Night));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 42);
}

#[test]
fn cr_603_10_only_the_new_face_watches_the_switch_including_after_a_saved_choice() {
    for choose in [false, true] {
        let card = if choose {
            SHIFT.replace("K:Nightbound\n","K:Nightbound\nR:Event$ Transform | ValidCard$ Card.Self | ReplaceWith$ Rival | Description$ Text.\nSVar:Rival:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent\n")
        } else {
            SHIFT.to_owned()
        };
        let mut sc = scene(&[&card]);
        let source = sc.card(A, Battlefield, "Test First Watch");
        sc.cards(A, Hand, &["Test Silver Dusk", "Test Pink Dawn"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Silver Dusk").pay().pass_all();
        if choose {
            assert_eq!(s.kind(), ChoiceKind::AsTransformsOpponent { source });
            let json = save_json(&s.st);
            assert!(json.contains("\"day_night_switch\""));
            let mut saved = Script::new(load_json(&json).unwrap());
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
            for game in [&mut s, &mut saved] {
                game.respond(Response::Pick(vec![0]));
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
        assert_eq!(s.st.object(source).face, 1);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all().cast("Test Pink Dawn").pay().pass_all();
        assert_eq!(s.st.object(source).face, 0);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(A).life, 43);
    }
}

#[test]
fn mismatched_events_and_unbound_replacements_fail_closed() {
    for bad in [
        DIAL.replace("DayTime$ Neither", "DayTime$ Night"),
        DIAL.replace(
            "First:DB$ DayTime | Value$ Day",
            "First:DB$ DayTime | Value$ Night",
        ),
        DIAL.replace("ReplacementResult$ Updated", "ReplacementResult$ Replaced"),
        DIAL.replace("First:DB$ DayTime", "First:DB$ DayTime | Defined$ You"),
        DIAL.replace("DayTimeChanges |", "DayTimeChanges | ValidPlayer$ You |"),
        DIAL.replace("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
        DIAL.replace(
            "Whenever day becomes night or night becomes day",
            "Whenever it becomes night",
        ),
        DIAL.replace("Value$ Switch", "Value$ Twilight"),
        DIAL.replace(
            "If it's night, it becomes day. Otherwise, it becomes night.",
            "It becomes night.",
        ),
        DUSK.replace("Value$ Night", "Value$ Neither"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

fn answer(s: &mut Script, accept: bool) {
    let choice = if accept {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    s.pick("optional action", |_, o| *o == choice);
}

#[test]
fn cr_113_6m_only_the_graveyard_object_can_pay_to_return_after_a_change() {
    const BIRD: &str = "Name:Test Dawn Swift\nManaCost:1 R\nTypes:Creature Bird\nPT:1/1\n\
        T:Mode$ DayTimeChanges | Execute$ Rise | TriggerZones$ Graveyard | TriggerDescription$ Text.\n\
        SVar:Rise:AB$ ChangeZone | Cost$ 1 R | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True\n\
        Oracle:Whenever day becomes night or night becomes day, you may pay {1}{R}. If you do, return Test Dawn Swift from your graveyard to the battlefield tapped.";
    for accept in [false, true] {
        let mut sc = scene(&[BIRD]);
        sc.st.time_of_day = Some(Day);
        sc.card(A, Battlefield, "Test Dawn Swift");
        sc.cards(B, Battlefield, &["Mountain", "Island"]);
        sc.card(B, Graveyard, "Test Dawn Swift");
        sc.card(A, Hand, "Test Silver Dusk");
        let mut s = Script::new(sc.build());
        s.cast("Test Silver Dusk").pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!((s.who(), s.kind()), (B, ChoiceKind::PayUnlessCost));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            answer(game, accept);
            game.pay();
            assert_eq!(game.kind(), ChoiceKind::Priority);
            assert_eq!(game.find(B, Graveyard, "Test Dawn Swift").is_none(), accept);
            assert_eq!(
                game.find(B, Battlefield, "Test Dawn Swift")
                    .is_some_and(|id| game.st.object(id).tapped),
                accept
            );
            assert!(
                !game
                    .st
                    .object(game.find(A, Battlefield, "Test Dawn Swift").unwrap())
                    .tapped
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn cr_118_12_replacing_the_optional_draw_does_not_avoid_the_discard() {
    const SIEVE: &str = "Name:Test Brass Net\nManaCost:0\nTypes:Artifact\n\
        R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Sort | Description$ Text.\n\
        SVar:Sort:DB$ Dig | DigNum$ 3 | ChangeNum$ 1 | ChangeValid$ Card | DestinationZone2$ Graveyard | NoReveal$ True\nOracle:Text.";
    let dial=DIAL.replace("LifeAmount$ 2", "LifeAmount$ 2 | SubAbility$ Loot\nSVar:Loot:DB$ Discard | Defined$ You | Mode$ TgtChoose | NumCards$ 1 | UnlessCost$ Draw<1/You> | UnlessPayer$ You | UnlessSwitched$ True")
        .replace("you gain 2 life.","you gain 2 life. You may draw a card. If you do, discard a card.");
    for (accept, replace) in [(false, false), (true, false), (true, true)] {
        let mut sc = scene(&[&dial, SIEVE]);
        sc.st.time_of_day = Some(Day);
        sc.card(A, Battlefield, "Test Brass Dial");
        if replace {
            sc.card(A, Battlefield, "Test Brass Net");
        }
        sc.cards(A, Hand, &["Test Silver Dusk", "Island"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Silver Dusk").pay().pass_all().pass_all();
        assert_eq!(s.st.player(A).life, 42);
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        answer(&mut s, accept);
        if replace {
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            s.respond(Response::Pick(vec![1]));
            assert_eq!(s.kind(), ChoiceKind::OrderGraveyard);
            s.respond(Response::Order(vec![0, 1]));
        }
        if accept {
            assert_eq!(s.kind(), ChoiceKind::Discard);
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.st.zones.list(Hand, A).len(), 1);
        assert_eq!(
            s.st.zones.list(Graveyard, A).len(),
            1 + usize::from(accept) + 2 * usize::from(replace)
        );
        assert!(s.st.stack.is_empty());
    }
}
