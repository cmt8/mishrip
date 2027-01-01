//! D-244. CR 502.2, 702.145, 732. Invented cards only.
//! See docs/rules-notes/d244-day-night.md.

use card_model::{CounterKind, Keyword};
use engine_core::client::{EventView, Seat};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::{
    Step,
    TimeOfDay::{Day, Night},
};
use engine_core::zones::Zone;
use engine_core::{Event, GameConfig, OptionDesc, PlayerId, seat_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CLOCK: &str = "Name:Test Noon Clock\nManaCost:0\nTypes:Artifact\nK:Daybound\n\
    A:AB$ SetState | Cost$ T | Defined$ Self | Mode$ Transform | SpellDescription$ Transform CARDNAME.\n\
    AlternateMode:DoubleFaced\nOracle:Daybound\\n{T}: Transform Test Noon Clock.\n\nALTERNATE\n\n\
    Name:Test Midnight Clock\nManaCost:no cost\nTypes:Artifact\nK:Nightbound\n\
    A:AB$ SetState | Cost$ T | Defined$ Self | Mode$ Transform | SpellDescription$ Transform CARDNAME.\n\
    Oracle:Nightbound\\n{T}: Transform Test Midnight Clock.";
const FROG: &str = "Name:Test Noon Frog\nManaCost:0\nTypes:Creature Frog\nPT:2/2\nK:Daybound\n\
    AlternateMode:DoubleFaced\nOracle:Daybound\n\nALTERNATE\n\n\
    Name:Test Midnight Frog\nManaCost:no cost\nTypes:Creature Frog\nPT:3/3\nK:Nightbound\nOracle:Nightbound";
const SPELL: &str = "Name:Test Noon Song\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | Defined$ You | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Noon Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scenario(card: &str, extra: &[&str]) -> Scenario {
    let mut cards = vec![card, SPELL, BREAK];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&cards, &[]),
        244,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 16);
        sc.cards(p, Zone::Hand, &["Test Noon Song"; 2]);
    }
    sc.turn(A, Step::End);
    sc
}

fn next(s: &mut Script) {
    let old = s.st.turn.turn_number;
    for _ in 0..128 {
        if s.st.turn.turn_number != old {
            assert_eq!(s.st.turn.step, Step::Upkeep);
            assert_eq!(
                seat_view(&s.st, Seat::Spectator).time_of_day,
                s.st.time_of_day
            );
            return;
        }
        s.pass();
    }
    panic!("no next upkeep");
}

fn song(s: &mut Script, p: PlayerId) {
    for _ in 0..3 {
        if s.who() == p {
            s.cast("Test Noon Song").pay().pass_all();
            return;
        }
        s.pass();
    }
    panic!("no priority");
}

#[test]
fn public_designation_uses_only_the_previous_active_player_and_survives_its_source() {
    let mut sc = scenario(CLOCK, &[]);
    let id = sc.card(A, Zone::Battlefield, "Test Noon Clock");
    sc.card(A, Zone::Hand, "Test Noon Break");
    let st = sc.build();
    assert_eq!(st.time_of_day, None);
    let mut observer = EventView::new(&st, Seat::Spectator);
    let mut s = Script::new(st);
    assert_eq!(s.st.time_of_day, Some(Day));
    song(&mut s, B);
    song(&mut s, B);
    next(&mut s);
    assert_eq!(s.st.time_of_day, Some(Night));
    assert_eq!(s.st.object(id).face, 1);
    assert!(s.st.stack.is_empty());
    assert!(
        observer
            .redact(&s.events)
            .contains(&Event::TimeOfDayChanged {
                previous: Some(Day),
                now: Night
            })
    );
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    song(&mut s, C);
    song(&mut s, C);
    next(&mut s);
    assert_eq!(s.st.time_of_day, Some(Night));
    assert_eq!(s.st.object(id).transforms, 1);
    s.pass()
        .cast("Test Noon Break")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(s.st.zones.battlefield.is_empty());
    assert_eq!(s.st.time_of_day, Some(Night));
    next(&mut s);
    song(&mut s, A);
    song(&mut s, A);
    next(&mut s);
    assert_eq!(s.st.time_of_day, Some(Day));
}

#[test]
fn ordinary_transform_effects_do_nothing_on_either_face() {
    for time in [Day, Night] {
        let mut sc = scenario(CLOCK, &[]);
        sc.st.time_of_day = Some(time);
        let id = sc.card(A, Zone::Battlefield, "Test Noon Clock");
        let mut s = Script::new(sc.build());
        let before = s.st.object(id).transforms;
        let name = if time == Day {
            "Test Noon Clock"
        } else {
            "Test Midnight Clock"
        };
        s.activate(name).pass_all();
        assert!(s.st.object(id).tapped);
        assert_eq!(s.st.object(id).transforms, before);
        assert_eq!(s.name(id), name);
    }
}

#[test]
fn at_night_enter_with_the_back_faces_replacements_and_trigger() {
    let card=FROG.replace("K:Nightbound","K:Nightbound\nK:etbCounter:P1P1:2\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Croak | TriggerDescription$ Text.\n\
        SVar:Croak:DB$ GainLife | Defined$ You | LifeAmount$ 4");
    for time in [None, Some(Night)] {
        let mut sc = scenario(&card, &[]);
        sc.turn(A, Step::PostcombatMain);
        sc.st.time_of_day = time;
        sc.card(A, Zone::Hand, "Test Noon Frog");
        let mut s = Script::new(sc.build());
        s.cast("Test Noon Frog").pay().pass_all();
        let obj = s.st.object(s.st.zones.battlefield[0]);
        assert_eq!(obj.transforms, 0);
        assert_eq!(s.count(|e| matches!(e, Event::Transformed { .. })), 0);
        assert_eq!(s.st.time_of_day, Some(time.unwrap_or(Day)));
        if time.is_some() {
            assert_eq!(obj.face, 1);
            assert_eq!(obj.counters_of(CounterKind::PlusOne), 2);
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 44);
        } else {
            assert_eq!(obj.face, 0);
            assert_eq!(obj.counters_of(CounterKind::PlusOne), 0);
            assert!(s.st.stack.is_empty());
        }
    }
}

#[test]
fn a_skipped_untap_skips_the_check_then_transform_before_untapping() {
    let short = "Name:Test Noon Nap\nManaCost:0\nTypes:Instant\nA:SP$ AddTurn | SkipUntap$ True | NumTurns$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let barrier=CLOCK.replace("K:Nightbound","K:Nightbound\nR:Event$ Untap | ValidCard$ Card.Self | ValidStepTurnToController$ You | Layer$ CantHappen | Description$ Text. | ActiveZones$ Battlefield");
    let mut sc = scenario(&barrier, &[short]);
    let id = sc.card(B, Zone::Battlefield, "Test Noon Clock");
    sc.tapped(id);
    sc.card(B, Zone::Hand, "Test Noon Nap");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Noon Nap").pay().pass_all();
    next(&mut s);
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.st.time_of_day, Some(Day));
    assert!(s.st.object(id).tapped);
    next(&mut s);
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.st.time_of_day, Some(Night));
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.object(id).face, 1);
}

#[test]
fn losing_daybound_blocks_its_entry_replacement_until_the_ability_returns() {
    let fog = "Name:Test Noon Smog\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature | RemoveAllAbilities$ True | Description$ Text.\nOracle:Text.";
    let mut sc = scenario(FROG, &[fog]);
    sc.st.time_of_day = Some(Night);
    sc.turn(A, Step::PostcombatMain);
    let id = sc.card(A, Zone::Battlefield, "Test Noon Smog");
    sc.cards(A, Zone::Hand, &["Test Noon Frog", "Test Noon Break"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Noon Frog").pay().pass_all();
    let frog = s.find(A, Zone::Battlefield, "Test Noon Frog").unwrap();
    assert!(!chars(&s.st, frog).has(Keyword::Daybound));
    s.cast("Test Noon Break").target_object(id).pay().pass_all();
    assert_eq!(s.st.object(frog).face, 1);
    assert_eq!(s.st.object(frog).transforms, 1);
    assert!(chars(&s.st, frog).has(Keyword::Nightbound));
}

#[test]
fn phasing_out_precedes_the_check_and_phasing_in_catches_up() {
    let card = CLOCK.replace("K:Daybound", "K:Daybound\nK:Phasing");
    let mut sc = scenario(&card, &[]);
    let id = sc.card(B, Zone::Battlefield, "Test Noon Clock");
    let mut s = Script::new(sc.build());
    next(&mut s);
    assert_eq!(s.st.object(id).zone, Zone::PhasedOut);
    assert_eq!(s.st.object(id).face, 0);
    assert_eq!(s.st.time_of_day, Some(Night));
    next(&mut s);
    next(&mut s);
    next(&mut s);
    assert_eq!(s.st.object(id).zone, Zone::Battlefield);
    assert_eq!(s.st.object(id).face, 1);
    assert_eq!(s.st.object(id).transforms, 1);
}

#[test]
fn only_a_double_faced_copy_can_transform() {
    let clone = "Name:Test Noon Clay\nManaCost:0\nTypes:Creature Shapeshifter\nPT:0/0\n\
        K:ETBReplacement:Copy:DBCopy:Optional\n\
        SVar:DBCopy:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
    let twin = "Name:Test Noon Twin\nManaCost:0\nTypes:Artifact\nA:AB$ CopyPermanent | Cost$ T | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(FROG, &[clone, twin]);
    sc.turn(A, Step::PostcombatMain);
    let id = sc.card(A, Zone::Battlefield, "Test Noon Frog");
    sc.card(A, Zone::Battlefield, "Test Noon Twin");
    sc.card(A, Zone::Hand, "Test Noon Clay");
    let mut s = Script::new(sc.build());
    s.cast("Test Noon Clay").pay().pass_all();
    s.pick("copy the frog", |_, o| *o == OptionDesc::Card { card: id });
    let clay = s.find(A, Zone::Battlefield, "Test Noon Clay").unwrap();
    s.activate("Test Noon Twin").target_object(id).pass_all();
    let token = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&t| s.st.object(t).is_token)
        .unwrap();
    for obj in [id, clay, token] {
        assert!(chars(&s.st, obj).has(Keyword::Daybound));
    }
    next(&mut s);
    assert_eq!(s.st.time_of_day, Some(Day));
    next(&mut s);
    assert_eq!(s.st.time_of_day, Some(Night));
    assert!(chars(&s.st, clay).has(Keyword::Daybound));
    for obj in [id, token] {
        assert_eq!(s.st.object(obj).face, 1);
        assert!(chars(&s.st, obj).has(Keyword::Nightbound));
    }
}

#[test]
fn a_transformed_permanent_can_introduce_night() {
    let source=FROG.replace("K:Daybound","K:Daybound\nA:AB$ ChangeZone | Cost$ 0 | Origin$ Graveyard | Destination$ Battlefield | ActivationZone$ Graveyard | SorcerySpeed$ True | Transformed$ True | SpellDescription$ Text.");
    let mut sc = scenario(&source, &[]);
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Zone::Graveyard, "Test Noon Frog");
    let mut s = Script::new(sc.build());
    assert_eq!(s.st.time_of_day, None);
    s.activate("Test Noon Frog").pay().pass_all();
    assert_eq!(s.st.time_of_day, Some(Night));
    assert!(s.find(A, Zone::Battlefield, "Test Midnight Frog").is_some());
}

#[test]
fn reject_incomplete_inverted_or_nontransforming_faces() {
    for bad in [
        FROG.replace("K:Nightbound", "K:Flying"),
        FROG.replace("K:Daybound", "K:Flying"),
        FROG.replace("K:Nightbound", "K:Daybound"),
        FROG.replace("K:Daybound", "K:Nightbound"),
        FROG.replace("K:Daybound", "K:Daybound\nK:Daybound"),
        FROG.replace("DoubleFaced", "Modal"),
        FROG.replace("K:Nightbound", "K:Nightbound:False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_single_cast_maintains_either_designation_and_two_bring_back_day() {
    let mut sc = scenario(CLOCK, &[]);
    let id = sc.card(C, Zone::Battlefield, "Test Noon Clock");
    let mut s = Script::new(sc.build());
    song(&mut s, A);
    next(&mut s);
    assert_eq!(s.st.time_of_day, Some(Day));
    assert_eq!(s.st.object(id).transforms, 0);
    next(&mut s);
    assert_eq!(s.st.time_of_day, Some(Night));
    assert_eq!(s.st.object(id).face, 1);
    song(&mut s, C);
    next(&mut s);
    assert_eq!(s.st.time_of_day, Some(Night));
    next(&mut s);
    song(&mut s, B);
    song(&mut s, B);
    let saved = save_json(&s.st);
    let mut replay = Script::new(load_json(&saved).unwrap());
    next(&mut s);
    next(&mut replay);
    assert_eq!(s.st.time_of_day, Some(Day));
    assert_eq!(s.st.object(id).face, 0);
    assert_eq!(s.st.object(id).transforms, 2);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
