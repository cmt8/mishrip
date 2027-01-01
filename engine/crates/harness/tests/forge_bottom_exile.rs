//! D-1830. Bottom cards and private permission for permanent spells.
mod knowledge;
use card_model::{CardDefId, CardType, FaceDown, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId,
    client::{EventView, Seat},
    layers::chars,
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Tidal Gate";
const GATE: &str = "Name:Test Tidal Gate\nManaCost:2 B\nTypes:Enchantment Creature Horror\nPT:4/5\n\
 S:Mode$ Continuous | AffectedDefined$ Self | RemoveType$ Creature | IsPresent$ Permanent.YouCtrl+YouDontOwn | PresentCompare$ LT3 | Description$ Text.\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | Execute$ Hide | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Hide:DB$ ChangeZoneAll | Defined$ Opponent | ChangeType$ Card.BottomLibrary | Origin$ Library | Destination$ Exile | ExileFaceDown$ True | RememberChanged$ True | SubAbility$ Grant\n\
 SVar:Grant:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ See,Use | Duration$ Permanent | ForgetOnMoved$ Exile | SubAbility$ Done\n\
 SVar:See:Mode$ Continuous | MayLookAt$ You | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
 SVar:Use:Mode$ Continuous | MayPlay$ True | MayPlayIgnoreType$ True | Affected$ Card.IsRemembered+Permanent+nonLand | AffectedZone$ Exile | Secondary$ True | Description$ Text.\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:This enchantment isn't a creature unless you control three or more permanents you don't own. You may spend mana as though it were mana of any color to cast those spells.";
const SUN: &str = "Name:Test Last Sun\nManaCost:no cost\nTypes:Land\nA:AB$ ChangeZoneAll | Cost$ 1 T | ValidTgts$ Opponent | ChangeType$ Card.BottomLibrary | Origin$ Library | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str =
    "Name:Test Sea Fox\nManaCost:W\nTypes:Creature Fox\nPT:1/1\nK:Flash\nOracle:Flash";
const ROCK: &str = "Name:Test Sea Stone\nManaCost:C\nTypes:Artifact\nK:Flash\nOracle:Flash";
const SPLIT: &str = "Name:Test Spray\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3\nAlternateMode:Modal\nOracle:Text.\n\nALTERNATE\n\nName:Test Spray Hawk\nManaCost:W\nTypes:Creature Bird\nPT:1/1\nK:Flash\nOracle:Flash";
const LAND: &str = "Name:Test Lamp\nManaCost:U\nTypes:Artifact\nAlternateMode:Modal\nOracle:Text.\n\nALTERNATE\n\nName:Test Flood Gate\nManaCost:no cost\nTypes:Land\nOracle:Text.";
const REMOVE: &str = "Name:Test Sundown\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn scene(gate: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[gate, SUN, FOX, ROCK, SPLIT, LAND, REMOVE], &[]),
        1830,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.library(A, "Island", 10);
    sc.cards(A, Battlefield, &["Forest"; 3]);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Sundown");
    sc
}

#[test]
fn only_the_trigger_controller_can_look_even_if_the_source_has_left() {
    let mut previous = None;
    for first in ["Test Sea Fox", "Test Sea Stone"] {
        let mut sc = scene(GATE);
        sc.cards(B, Library, &[first, "Island"]);
        sc.cards(C, Library, &["Test Spray", "Forest"]);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        let source = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("unless you control three or more permanents your opponents own")
                && text.contains("bottom card")
                && text.contains("permanent spells")
                && text.contains("mana of any color"),
            "{text}"
        );
        assert!(!chars(&s.st, source).is(CardType::Creature));
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        s.cast("Test Sundown").target_object(source).pass_all();
        assert!(s.find(A, Graveyard, NAME).is_some());
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), 2);
        assert_eq!(s.st.zones.libraries[0].len(), 10);
        assert!(s.find(B, Library, "Island").is_some());
        assert!(s.find(C, Library, "Forest").is_some());
        assert!(
            s.events
                .iter()
                .all(|e| !matches!(e, Event::Revealed { .. } | Event::Shuffled { .. }))
        );
        for &id in &s.st.zones.exile {
            assert_eq!(s.st.object(id).face_down, Some(FaceDown::Exiled));
        }
        assert!(
            player_view(&s.st, A)
                .exile
                .iter()
                .all(|o| o.underneath.is_some())
        );
        let mut reports = Vec::new();
        for seat in [Seat::Player(B), Seat::Player(C), Seat::Spectator] {
            let mut redactor = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let mut events = Vec::new();
            for e in &s.events {
                let sent = redactor.redact(std::slice::from_ref(e));
                model.check(e, &sent);
                events.extend(sent);
            }
            let view = seat_view(&s.st, seat);
            model.check_view(&s.st, &view);
            assert!(
                view.exile
                    .iter()
                    .all(|o| o.card == CardDefId::FORETOLD && o.underneath.is_none())
            );
            reports.push((view, events));
        }
        if let Some(last) = previous {
            assert_eq!(last, reports);
        }
        previous = Some(reports);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let [left, right] = [B, C].map(|owner| {
                *g.st
                    .zones
                    .exile
                    .iter()
                    .find(|&&id| g.st.object(id).owner == owner)
                    .unwrap()
            });
            let cast = OptionDesc::CastSpell { card: left };
            assert_eq!(
                g.has(|_, o| *o == cast),
                first == "Test Sea Fox",
                "{:?}",
                g.options()
            );
            assert!(!g.has(|_, o| *o == OptionDesc::CastSpell { card: right }));
            g.cast_face("Test Spray Hawk").pay().pass_all();
            let id = g.find(C, Battlefield, "Test Spray Hawk").unwrap();
            assert_eq!(chars(&g.st, id).controller, A);
            if first == "Test Sea Fox" {
                g.pick("cast first", |_, o| *o == cast).pay().pass_all();
                let id = g.find(B, Battlefield, first).unwrap();
                assert_eq!(chars(&g.st, id).controller, A);
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn no_choice_for_an_empty_library_and_no_land_permission_even_during_main() {
    let mut sc = scene(GATE);
    sc.card(B, Library, "Test Lamp");
    sc.library(B, "Island", 8);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(!s.has(|_, o| *o
        == OptionDesc::CastSpell {
            card: s.st.zones.exile[0]
        }));
    // Check the proposed faces before timing permits a land play.
    let card = s.st.zones.exile[0];
    assert!(!engine_core::players::may_play_face(&s.st, A, card, 1));
    assert!(!engine_core::players::may_play_face(&s.st, B, card, 0));
    for _ in 0..70 {
        s.pass();
        if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain && s.who() == A {
            break;
        }
    }
    assert_eq!(s.st.turn.step, Step::PrecombatMain);
    assert!(s.has(|_, o| *o == OptionDesc::CastSpell { card }));
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLandFace { .. })));
}
#[test]
fn a_targeted_public_exile_does_not_grant_permission() {
    let mut sc = scene(GATE);
    sc.cards(B, Library, &["Test Sea Fox", "Forest"]);
    sc.cards(C, Library, &["Test Spray", "Island"]);
    sc.card(A, Battlefield, "Test Last Sun");
    let mut s = Script::new(sc.build());
    s.activate("Test Last Sun")
        .target_player(B)
        .pay()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(s.find(B, Exile, "Test Sea Fox").is_some());
    assert!(!s.can_cast("Test Sea Fox"));
    assert_eq!(s.st.zones.libraries[2].len(), 2);
    assert_eq!(s.st.object(s.st.zones.exile[0]).face_down, None);
}
#[test]
fn reject_mixed_permissions_and_unknown_destinations() {
    for bad in [
        GATE.replace("See,Use", "Use"),
        GATE.replace("IsRemembered+Permanent+nonLand", "IsRemembered+nonLand"),
        GATE.replace("MayLookAt$ You", "MayLookAt$ Opponent"),
        GATE.replace("ForgetOnMoved$ Exile", "ForgetOnMoved$ Graveyard"),
        GATE.replace("Card.BottomLibrary", "Card.TopLibrary"),
        GATE.replace("ExileFaceDown$ True", "ExileFaceDown$ False"),
        SUN.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn each_cast_adds_one_foreign_permanent_to_the_live_threshold() {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[GATE, FOX], &[]),
        1830,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.library(A, "Island", 6);
    for player in [B, C, PlayerId(3)] {
        sc.card(player, Library, "Test Sea Fox");
    }
    let source = sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.exile.len(), 3);
    for i in 0..3 {
        assert!(!chars(&s.st, source).is(CardType::Creature));
        let card = s.st.zones.exile[0];
        s.pick("cast", |_, o| *o == OptionDesc::CastSpell { card })
            .pay()
            .pass_all();
        assert_eq!(s.st.zones.exile.len(), 2 - i);
    }
    assert!(chars(&s.st, source).is(CardType::Creature));
}

// D-1538. Eligibility is tested at resolution for each opponent.
const CORRUPTED: &str = "Name:Test Tidal Gate\nManaCost:2 B\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Hide | TriggerDescription$ Text.\n\
SVar:Hide:DB$ Dig | DigNum$ 1 | ChangeNum$ All | Defined$ Opponent.IsCorrupted | DestinationZone$ Exile | ExileFaceDown$ True | WithMayLook$ True | RememberChanged$ True | SubAbility$ Grant\n\
SVar:Grant:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Use | Duration$ Permanent | ForgetOnMoved$ Exile | SubAbility$ Done\n\
SVar:Use:Mode$ Continuous | MayPlay$ True | MayPlayIgnoreColor$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";

fn poison(sc: &mut Scenario, p: PlayerId, n: u32) {
    sc.st.players[p.index()]
        .counters
        .insert(card_model::CounterKind::POISON, n);
}

#[test]
fn each_poisoned_opponent_exiles_only_the_top_card_for_the_trigger_controller() {
    let mut previous = None;
    for top in ["Test Sea Fox", "Test Sea Stone"] {
        let mut sc = scene(CORRUPTED);
        for (p, n) in [(A, 5), (B, 3), (C, 7)] {
            poison(&mut sc, p, n);
        }
        sc.cards(B, Library, &["Forest", top]);
        sc.cards(C, Library, &["Island", "Test Spray"]);
        let initial = sc.build();
        let mut s = Script::new(initial.clone());
        let source = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("three or more poison counters") && text.contains("look at and play"),
            "{text}"
        );
        s.pass_all()
            .cast("Test Sundown")
            .target_object(source)
            .pass_all()
            .pass_all();
        assert!(s.find(A, Graveyard, NAME).is_some());
        assert_eq!(s.st.zones.exile.len(), 2);
        let [card, other] = [B, C].map(|p| {
            *s.st
                .zones
                .exile
                .iter()
                .find(|&&id| s.st.object(id).owner == p)
                .unwrap()
        });
        assert_eq!(s.face_name(card, 0), top);
        assert_eq!(s.face_name(other, 0), "Test Spray");
        assert!(s.find(B, Library, "Forest").is_some());
        assert!(
            player_view(&s.st, A)
                .exile
                .iter()
                .all(|o| o.underneath.is_some())
        );
        let mut reports = Vec::new();
        for seat in [Seat::Player(B), Seat::Player(C), Seat::Spectator] {
            let mut redactor = EventView::new(&initial, seat);
            let sent = redactor.redact(&s.events);
            let view = seat_view(&s.st, seat);
            assert!(
                view.exile
                    .iter()
                    .all(|o| o.underneath.is_none() && o.card == CardDefId::FORETOLD)
            );
            reports.push((view, sent));
        }
        if let Some(prior) = previous {
            assert_eq!(prior, reports);
        }
        previous = Some(reports);
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            assert_eq!(
                g.has(|_, o| *o == OptionDesc::CastSpell { card }),
                top == "Test Sea Fox"
            );
            assert!(!engine_core::players::may_play_face(&g.st, B, card, 0));
            g.pick("cast exiled instant", |_, o| {
                *o == OptionDesc::CastSpell { card: other }
            })
            .pay()
            .pass_all();
            assert!(g.find(C, Graveyard, "Test Spray").is_some());
            if top == "Test Sea Fox" {
                g.pick("cast the exiled fox", |_, o| {
                    *o == OptionDesc::CastSpell { card }
                })
                .pay()
                .pass_all();
                assert!(g.find(B, Battlefield, top).is_some());
            }
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}

#[test]
fn the_threshold_skips_two_counters_and_empty_libraries_and_permits_a_later_land() {
    for empty in [false, true] {
        let mut sc = scene(CORRUPTED);
        poison(&mut sc, B, 2);
        poison(&mut sc, C, 3);
        sc.library(B, "Forest", 8);
        if !empty {
            sc.library(C, "Island", 8);
        }
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        assert_eq!(s.st.zones.exile.len(), usize::from(!empty));
        if empty {
            continue;
        }
        let card = s.st.zones.exile[0];
        assert_eq!(s.st.object(card).owner, C);
        assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        for _ in 0..80 {
            if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain && s.who() == A {
                break;
            }
            s.pass();
        }
        s.pick("play the exiled land", |_, o| {
            *o == OptionDesc::PlayLand { card }
        });
        let id = s.find(C, Battlefield, "Island").unwrap();
        assert_eq!(chars(&s.st, id).controller, A);
    }
}

#[test]
fn incomplete_or_broader_private_permissions_are_rejected() {
    for (a, b) in [
        ("Opponent.IsCorrupted", "Opponent"),
        ("WithMayLook$ True", "WithMayLook$ False"),
        ("ExileFaceDown$ True", "ExileFaceDown$ False"),
        ("MayPlayIgnoreColor", "MayPlayIgnoreType"),
        ("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        ("DigNum$ 1", "DigNum$ 2"),
        ("Affected$ Card.IsRemembered", "Affected$ Card"),
        ("ForgetOnMoved$ Exile", "ForgetOnMoved$ Hand"),
    ] {
        assert!(
            !forge_test_blockers(&CORRUPTED.replace(a, b)).is_empty(),
            "{a}"
        );
    }
}
