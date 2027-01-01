//! D-1802. See docs/rules-notes/d1802-hideaway-group.md.
use card_model::{CardDefId, FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE:&str="Name:Test Veiled Scout
ManaCost:0
Types:Creature Scout
PT:2/2
K:Haste
K:Hideaway:3
K:Hideaway:3
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CheckSVar$ Hidden | SVarCompare$ GT0 | CombatDamage$ True | Execute$ Offer | TriggerDescription$ Text.
SVar:Offer:DB$ Play | Defined$ ExiledWith | Amount$ 1 | Controller$ You | WithoutManaCost$ True | Optional$ True
SVar:Hidden:Count$ValidExile Card.ExiledWithSource
Oracle:Text.";
const DRAFT: &str = "Name:Test Quiet Draft\nManaCost:8\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const NAME: &str = "Test Veiled Scout";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[SOURCE, DRAFT], &[]),
        1802,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 6);
    sc.cards(
        A,
        Library,
        &[
            "Island",
            "Mountain",
            "Test Quiet Draft",
            "Plains",
            "Forest",
            "Swamp",
        ],
    );
    sc
}
fn enter(sc: Scenario) -> (Script, ObjectId) {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![1, 0]));
    }
    assert_eq!(s.st.stack.len(), 2);
    for name in ["Swamp", "Test Quiet Draft"] {
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Hideaway);
        s.pick(
            "hide",
            |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
        );
    }
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert_eq!(text.matches("Hideaway 3").count(), 2, "{text}");
    assert!(
        text.contains("if there are cards exiled") && text.contains("play one of those cards"),
        "{text}"
    );
    (s, id)
}
fn attack(s: &mut Script, attacker: ObjectId) {
    s.pass_all()
        .pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
}
#[test]
fn each_trigger_offers_one_play_or_decline_from_the_shared_private_pool() {
    for choice in [None, Some(0), Some(1)] {
        let mut sc = scene();
        sc.card(A, Hand, NAME);
        let (mut s, attacker) = enter(sc);
        let cards = s.st.zones.exile.clone();
        assert_eq!(cards.len(), 2);
        let offset = s.events.len();
        let mut public = EventView::new(&s.st, Seat::Spectator);
        attack(&mut s, attacker);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.options().len(), 2);
        for seat in [Seat::Player(B), Seat::Spectator] {
            let v = seat_view(&s.st, seat);
            assert!(v.decision.is_none());
            assert!(
                v.exile
                    .iter()
                    .all(|o| o.underneath.is_none() && o.card == CardDefId::FORETOLD)
            );
        }
        assert!(
            seat_view(&s.st, Seat::Player(A))
                .exile
                .iter()
                .all(|o| o.underneath.is_some())
        );
        assert!(
            !public
                .redact(&s.events[offset..])
                .iter()
                .any(|e| matches!(e, Event::Revealed { .. }))
        );
        s.st = load_json(&save_json(&s.st)).unwrap();
        if let Some(i) = choice {
            s.pick("one", |_, o| *o == OptionDesc::Card { card: cards[i] });
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.zones.exile, [cards[1 - i]]);
            assert_eq!(
                s.st.object(cards[1 - i]).face_down,
                Some(FaceDown::Hideaway)
            );
            if i == 0 {
                assert_eq!(s.st.player(A).lands_played_this_turn, 1);
                assert!(s.find(A, Battlefield, "Swamp").is_some());
            } else {
                assert_eq!(s.st.stack.len(), 1);
                s.pass_all();
                assert_eq!(s.st.player(A).life, 23);
            }
        } else {
            s.respond(Response::Pick(vec![]));
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.zones.exile, cards);
        }
    }
}
#[test]
fn a_second_copy_cannot_use_the_first_permanents_hidden_pool() {
    let mut sc = scene();
    let old = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, NAME);
    let (mut s, _) = enter(sc);
    attack(&mut s, old);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.exile.len(), 2);
}
#[test]
fn reject_unbound_links_wrong_thresholds_and_other_counts() {
    for bad in [
        SOURCE.replace("GT0", "GE2"),
        SOURCE.replace("Amount$ 1", "Amount$ All"),
        SOURCE.replace("Amount$ 1", "Amount$ 2"),
        SOURCE.replace("ExiledWithSource", "IsRemembered"),
        SOURCE.replace("ValidSource$ Card.Self", "ValidSource$ Creature"),
        SOURCE.replace("Optional$ True", "Optional$ False"),
        SOURCE.replace("K:Hideaway:3\n", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
