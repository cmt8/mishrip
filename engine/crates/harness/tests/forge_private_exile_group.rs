//! D-2044. See docs/rules-notes/d2044-private-exile-group.md.
mod knowledge;
use card_model::{CardDefId, FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    mana::ManaType::Green,
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Winter Scout";
const LOOK: &str = "Name:Test Winter Scout\nManaCost:0\nTypes:Creature Bird Scout\nPT:1/2\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Find | TriggerDescription$ Text.\n\
 SVar:Find:DB$ Dig | DigNum$ 5 | ValidTgts$ Opponent | DestinationZone$ Exile | ChangeNum$ 2 | ExileFaceDown$ True | WithMayLook$ True | ChangeValid$ Card | DestinationZone2$ Library | RestRandomOrder$ True | LibraryPosition$ -1 | RememberChanged$ True | SubAbility$ Use\n\
 SVar:Use:DB$ Effect | StaticAbilities$ Allow | Duration$ Permanent | ForgetOnMoved$ Exile | RememberObjects$ Remembered | SubAbility$ Clear\n\
 SVar:Allow:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | MayPlayIgnoreType$ True\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const SPELL: &str = "Name:Test Winter Star\nManaCost:U C\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const AWAY: &str = "Name:Test Winter Fog\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
fn scene(script: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[script, SPELL, AWAY], &[]),
        2044,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 6);
    sc.cards(A, Hand, &[NAME, "Test Winter Fog"]);
    sc
}
fn look(s: &mut Script) {
    s.cast(NAME).pay().pass_all().target_player(B).pass_all();
}
fn choose(s: &mut Script, cards: &[ObjectId]) {
    let ids = cards
        .iter()
        .map(|card| {
            s.options()
                .iter()
                .position(|o| *o == OptionDesc::Card { card: *card })
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(ids));
}

#[test]
fn both_picks_are_private_and_other_seats_cannot_distinguish_them() {
    let mut sc = scene(LOOK);
    let base = sc.card(B, Library, "Forest");
    let top = sc.cards(
        B,
        Library,
        &["Island", "Plains", "Test Winter Star", "Mountain", "Swamp"],
    );
    let start = sc.build();
    let mut reports = None;
    for pair in [[0, 1], [1, 2], [3, 4], [4, 1]] {
        let mut s = Script::new(start.clone());
        look(&mut s);
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
        assert_eq!(s.options().len(), 5);
        assert_eq!(player_view(&s.st, A).revealed.len(), 5);
        assert!(player_view(&s.st, B).revealed.is_empty());
        let before = save_json(&s.st);
        for ids in [vec![0], vec![0, 0], vec![0, 1, 2]] {
            assert!(engine_core::step(&mut s.st, Response::Pick(ids)).is_err());
            assert_eq!(save_json(&s.st), before);
        }
        let chosen = pair.map(|i| top[i]);
        let mut saved = Script::new(load_json(&before).unwrap());
        choose(&mut s, &chosen);
        choose(&mut saved, &chosen);
        assert_eq!(save_json(&s.st), save_json(&saved.st));
        assert_eq!(s.st.zones.exile.len(), 2);
        assert!(
            s.st.zones
                .exile
                .iter()
                .all(|&id| s.st.object(id).face_down == Some(FaceDown::Exiled))
        );
        assert_eq!(s.st.zones.libraries[B.index()].len(), 4);
        assert_eq!(s.st.zones.libraries[B.index()][3], base);
        assert!(
            player_view(&s.st, A)
                .exile
                .iter()
                .all(|o| o.underneath.is_some())
        );
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::Shuffled { .. } | Event::Revealed { .. } | Event::SearchedLibraryOf { .. }
            )),
            0
        );
        let mut seen = Vec::new();
        for seat in [Seat::Player(B), Seat::Spectator] {
            let mut redactor = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let mut events = Vec::new();
            for event in &s.events {
                let sent = redactor.redact(std::slice::from_ref(event));
                model.check(event, &sent);
                events.extend(sent);
            }
            let view = seat_view(&s.st, seat);
            model.check_view(&s.st, &view);
            assert!(
                view.exile
                    .iter()
                    .all(|o| o.underneath.is_none() && o.card == CardDefId::FORETOLD)
            );
            seen.push((view, events));
        }
        if let Some(previous) = reports {
            assert_eq!(previous, seen);
        }
        reports = Some(seen);
    }
}

#[test]
fn both_permissions_survive_departure_and_enable_a_land_and_a_colorless_cost() {
    let mut sc = scene(LOOK);
    sc.cards(A, Battlefield, &["Forest"; 2]);
    let top = sc.cards(
        B,
        Library,
        &["Mountain", "Test Winter Star", "Plains", "Island", "Swamp"],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("exile two of them face down")
            && text.contains("in a random order")
            && text.contains("mana of any type"),
        "{text}"
    );
    look(&mut s);
    choose(&mut s, &top[..2]);
    s.cast("Test Winter Fog").target(NAME).pay().pass_all();
    s.pick("borrowed land", |_, o| {
        matches!(o, OptionDesc::PlayLand { .. })
    });
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(s.find(B, Battlefield, "Mountain").is_some());
    let spell = s.st.zones.exile[0];
    s.pick("cast hidden spell", |_, o| {
        *o == OptionDesc::CastSpell { card: spell }
    })
    .pay()
    .pass_all();
    assert_eq!(s.st.player(A).life, 23);
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::ManaPaid{player:A,mana,..} if mana==&[Green,Green]))
    );
    assert!(s.st.zones.exile.is_empty());
    assert!(s.find(B, Graveyard, "Test Winter Star").is_some());
}

#[test]
fn short_libraries_supply_only_available_cards() {
    for n in 0..=3 {
        let mut sc = scene(&LOOK.replace("ChangeNum$ 2", "ChangeNum$ 3"));
        sc.library(B, "Island", n);
        let mut s = Script::new(sc.build());
        look(&mut s);
        if s.kind() == ChoiceKind::ChooseCards {
            s.respond(Response::Pick((0..s.options().len()).collect()));
        }
        assert_eq!(s.st.zones.exile.len(), n);
        assert!(s.st.zones.libraries[B.index()].is_empty());
    }
}
#[test]
fn reject_unclear_count_order_visibility_or_permission() {
    for bad in [
        LOOK.replace("ChangeNum$ 2", "ChangeNum$ 0"),
        LOOK.replace("ChangeNum$ 2", "ChangeNum$ 6"),
        LOOK.replace("ChangeNum$ 2", "ChangeNum$ X"),
        LOOK.replace("RestRandomOrder$ True | ", ""),
        LOOK.replace("ChangeValid$ Card", "ChangeValid$ Creature"),
        LOOK.replace("WithMayLook$ True", "WithMayLook$ False"),
        LOOK.replace("Duration$ Permanent", "Duration$ UntilYourNextTurn"),
        LOOK.replace(
            "MayPlayIgnoreType$ True",
            "MayPlayIgnoreType$ True | FutureConstraint$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
