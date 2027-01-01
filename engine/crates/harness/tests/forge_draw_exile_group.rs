//! D-2147. See docs/rules-notes/d2147-draw-exile-group.md.
mod knowledge;
use card_model::{CardDefId, FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CHEST: &str = "Test Star Chest";
const HOST: &str = "Name:Test Star Chest\nManaCost:0\nTypes:Artifact\n\
 R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Store | Description$ Text.\n\
 SVar:Store:DB$ ChangeZone | Origin$ Library | Destination$ Exile | Defined$ TopOfLibrary | ExileFaceDown$ True\n\
 A:AB$ Draw | Cost$ 0 | NumCards$ 2 | SpellDescription$ Text.\n\
 A:AB$ ChangeZoneAll | Cost$ 0 | Origin$ Exile | Destination$ Hand | ChangeType$ Card.ExiledWithSource | RememberChanged$ True | SubAbility$ Fee | SpellDescription$ Text.\n\
 SVar:Fee:DB$ LoseLife | LifeAmount$ Size | Defined$ You | SubAbility$ Drop\n\
 SVar:Drop:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:Size:Remembered$Amount\nOracle:Text.";
const TAKE: &str = "Name:Test Borrow Chest\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact\nOracle:Text.";
const BOUNCE: &str = "Name:Test Release Chest\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Artifact | Origin$ Battlefield | Destination$ Hand\nOracle:Text.";

fn setup(n: usize) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, TAKE, BOUNCE], &[]),
        2147,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", n);
    sc.library(B, "Island", 4);
    let id = sc.card(A, Battlefield, CHEST);
    (sc, id)
}
fn activate(s: &mut Script, id: ObjectId, index: usize) {
    let pick = s
        .options()
        .iter()
        .enumerate()
        .filter(|(_, o)| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
        .nth(index)
        .unwrap()
        .0;
    s.respond(Response::Pick(vec![pick])).pay();
}
#[test]
fn cr_121_6_each_draw_replaced_even_with_no_cards_left() {
    for n in 0..=2 {
        let (sc, id) = setup(n);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("exile the top card of your library face down instead")
                && text.contains("and you lose that much life"),
            "{text}"
        );
        activate(&mut s, id, 0);
        s.pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, 0);
        assert!(!s.st.is_over());
        assert_eq!(s.st.zones.exile.len(), n);
        assert!(player_view(&s.st, A).hand.is_empty());
        for _ in 0..2 {
            activate(&mut s, id, 1);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 40 - n as i32);
            assert!(s.st.zones.exile.is_empty());
            assert_eq!(player_view(&s.st, A).hand.len(), n);
        }
    }
}
#[test]
fn cr_406_3_no_seat_sees_even_its_own_card_until_the_return() {
    let mut observations = None;
    for top in ["Mountain", "Island"] {
        let (mut sc, id) = setup(0);
        sc.card(A, Library, top);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        activate(&mut s, id, 0);
        s.pass_all();
        let exiled = s.st.zones.exile[0];
        assert_eq!(s.st.object(exiled).face_down, Some(FaceDown::Exiled));
        let mut seen_all = Vec::new();
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            let mut stream = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let mut seen = Vec::new();
            for e in &s.events {
                let part = stream.redact(std::slice::from_ref(e));
                model.check(e, &part);
                seen.extend(part);
            }
            let view = seat_view(&s.st, seat);
            model.check_view(&s.st, &view);
            assert_eq!(view.exile[0].card, CardDefId::FORETOLD);
            assert!(view.exile[0].underneath.is_none());
            seen_all.push((view, seen));
        }
        if let Some(previous) = observations {
            assert_eq!(previous, seen_all);
        }
        observations = Some(seen_all);
        activate(&mut s, id, 1);
        s.pass_all();
        assert!(s.find(A, Hand, top).is_some());
        assert!(player_view(&s.st, B).hand.is_empty());
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            let mut stream = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            for e in &s.events {
                model.check(e, &stream.redact(std::slice::from_ref(e)));
            }
            model.check_view(&s.st, &seat_view(&s.st, seat));
        }
    }
}
#[test]
fn cr_607_2b_competing_replacements_keep_separate_groups() {
    let (mut sc, id) = setup(3);
    let second = sc.card(A, Battlefield, CHEST);
    let other = sc.card(A, Exile, "Forest");
    let mut s = Script::new(sc.build());
    activate(&mut s, id, 0);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick(
        "first",
        |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==id),
    );
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pick(
            "second",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==second),
        );
        assert_eq!(g.st.zones.exile.len(), 3);
        let last = g.st.zones.exile[2];
        activate(g, id, 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 39);
        assert_eq!(g.st.zones.exile, [other, last]);
        activate(g, second, 1);
        g.pass_all();
        assert_eq!(g.st.zones.exile, [other]);
        assert_eq!(g.st.player(A).life, 38);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn cr_400_3_return_to_each_owner_and_only_the_activator_loses_life() {
    let (mut sc, id) = setup(1);
    sc.card(B, Hand, "Test Borrow Chest");
    let mut s = Script::new(sc.build());
    activate(&mut s, id, 0);
    s.pass_all()
        .pass()
        .cast("Test Borrow Chest")
        .target_object(id)
        .pass_all()
        .pass();
    activate(&mut s, id, 0);
    s.pass_all().pass();
    activate(&mut s, id, 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(player_view(&s.st, A).hand.len(), 1);
    assert_eq!(player_view(&s.st, B).hand.len(), 2);
    assert!(s.find(A, Hand, "Forest").is_some());
    assert!(s.find(B, Hand, "Island").is_some());
}
#[test]
fn cr_400_7_the_pending_activation_remembers_the_old_group_a_new_source_does_not() {
    for pending in [false, true] {
        let (mut sc, id) = setup(4);
        sc.card(A, Hand, "Test Release Chest");
        let mut s = Script::new(sc.build());
        activate(&mut s, id, 0);
        s.pass_all();
        if pending {
            activate(&mut s, id, 1);
        }
        s.cast("Test Release Chest").target_object(id).pass_all();
        if pending {
            s.pass_all();
        }
        s.cast(CHEST).pass_all();
        let new = s.find(A, Battlefield, CHEST).unwrap();
        activate(&mut s, new, 1);
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), if pending { 0 } else { 2 });
        assert_eq!(s.st.player(A).life, if pending { 38 } else { 40 });
    }
}
#[test]
fn reject_unlinked_draws_and_unsupported_followups() {
    for bad in [
        HOST.replace("ExileFaceDown$ True", "ExileFaceDown$ False"),
        HOST.replace("TopOfLibrary", "BottomOfLibrary"),
        HOST.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        HOST.replace("LifeAmount$ Size", "LifeAmount$ 3"),
        HOST.replace("Card.ExiledWithSource", "Card.IsRemembered"),
        HOST.replace(" | RememberChanged$ True | SubAbility$ Fee", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
