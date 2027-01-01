//! D-1093. Collect full discard costs before resolving any losses.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, client::Seat,
    seat_view, testing::Scenario, turn::Step, view::PublicPayment, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Frost Tribute";
const TRIBUTE:&str="Name:Test Frost Tribute
ManaCost:0
Types:Enchantment
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Demand | TriggerDescription$ Text.
SVar:Demand:DB$ RepeatEach | RepeatPlayers$ Opponent | RepeatSubAbility$ Pay
SVar:Pay:DB$ LoseLife | Defined$ Player.IsRemembered | LifeAmount$ Damage | UnlessCost$ Discard<Price/Card> | UnlessPayer$ Player.IsRemembered
SVar:Damage:Count$Monarch.7.2
SVar:Price:Count$Monarch.2.1
Oracle:Text.";
const CROWN: &str = "Name:Test Frost Crown\nManaCost:0\nTypes:Instant\nA:SP$ BecomeMonarch | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const SECRET: &str = "Name:Test Frost Diary\nManaCost:1\nTypes:Artifact\nOracle:Text.";
const MIST: &str = "Name:Test Frost Mist\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ValidCard$ Card.!token+OppOwn | Destination$ Graveyard | ActiveZones$ Battlefield | ReplaceWith$ Shift | Description$ Text.\n\
SVar:Shift:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[TRIBUTE, CROWN, SECRET, MIST], &[]),
        1093,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Hand, &[NAME, "Test Frost Crown"]);
    sc
}

fn start(sc: Scenario, monarch: PlayerId) -> Script {
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("each opponent loses")
            && words.contains("monarch")
            && words.contains("discard two cards"),
        "{words}"
    );
    s.cast(NAME).pay().pass_all();
    s.cast("Test Frost Crown")
        .target_player(monarch)
        .pay()
        .pass_all()
        .pass_all();
    s
}

fn answer(s: &mut Script, p: PlayerId, yes: bool) {
    assert_eq!(s.who(), p);
    let choice = if yes {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    s.pick("payment", |_, o| *o == choice)
        .keep_graveyard_order();
}

#[test]
fn the_monarch_at_resolution_sets_one_price_and_only_complete_payments_are_legal() {
    let mut sc = scene();
    let ids = sc.cards(B, Hand, &["Test Frost Diary", "Forest", "Plains"]);
    let short = sc.card(C, Hand, "Island");
    sc.cards(D, Hand, &["Mountain", "Swamp"]);
    let mut s = start(sc, A);
    assert_eq!(s.kind(), ChoiceKind::DiscardOrLose { cards: 2, life: 7 });
    let v = seat_view(&s.st, Seat::Player(B));
    assert_eq!(
        harness::text::option_line(&v, &OptionDesc::Accept),
        "Discard 2 cards"
    );
    assert_eq!(
        harness::text::option_line(&v, &OptionDesc::Decline),
        "Lose 7 life"
    );
    answer(&mut s, B, true);
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![0])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.who(), D);
    for seat in [Seat::Spectator, Seat::Player(D)] {
        let v = seat_view(&s.st, seat);
        assert_eq!(
            v.public_payments,
            [
                (B, PublicPayment::DiscardMany(2)),
                (C, PublicPayment::LoseLife)
            ]
        );
        assert!(
            !serde_json::to_string(&v)
                .unwrap()
                .contains("Test Frost Diary")
        );
        assert!(harness::text::earlier_payments(&v)[0].contains("discard 2 cards"));
    }
    assert_eq!(s.st.player(C).life, 40);
    assert!(ids.iter().all(|&id| s.st.object(id).zone == Hand));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        answer(g, D, false);
        assert_eq!(g.st.object(short).zone, Hand);
        assert_eq!(g.st.player(A).life, 40);
        assert_eq!(g.st.player(B).life, 40);
        assert_eq!(g.st.player(C).life, 33);
        assert_eq!(g.st.player(D).life, 33);
        assert_eq!(
            g.count(|e| matches!(e, Event::Discarded { player: B, .. })),
            2
        );
        assert_eq!(
            g.count(|e| matches!(e, Event::UnlessPaid { paid: false, .. })),
            2
        );
        let last = g
            .events
            .iter()
            .rposition(|e| matches!(e, Event::Discarded { .. }))
            .unwrap();
        let loss = g
            .events
            .iter()
            .position(|e| matches!(e, Event::LifeChanged { delta: -7, .. }))
            .unwrap();
        assert!(last < loss);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_replaced_discard_still_pays_and_an_opponents_crown_does_not_raise_the_price() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Frost Mist");
    sc.card(B, Hand, "Test Frost Diary");
    sc.card(C, Hand, "Mountain");
    let mut s = start(sc, C);
    assert_eq!(s.kind(), ChoiceKind::DiscardOrLose { cards: 1, life: 2 });
    answer(&mut s, B, true);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(B, Hand, "Test Frost Diary").is_some());
    answer(&mut s, C, true);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(B, Exile, "Test Frost Diary").is_some());
    assert!(s.find(C, Exile, "Mountain").is_some());
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.player(C).life, 40);
    assert_eq!(s.st.player(D).life, 38);
}

#[test]
fn everyone_short_of_cards_loses_life_without_a_discard_choice() {
    let mut sc = scene();
    for p in [B, C, D] {
        sc.card(p, Hand, "Island");
    }
    let s = start(sc, A);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    for p in [B, C, D] {
        assert_eq!(s.st.player(p).life, 33);
        assert!(s.find(p, Hand, "Island").is_some());
    }
}

#[test]
fn reject_wrong_payer_partial_costs_invalid_numbers_and_extra_steps() {
    for text in [
        TRIBUTE.replace("UnlessPayer$ Player.IsRemembered", "UnlessPayer$ You"),
        TRIBUTE.replace("Price/Card", "Price/Creature"),
        TRIBUTE.replace("Monarch.2.1", "Monarch.2.0"),
        TRIBUTE.replace("Monarch.7.2", "Monarch.7.X"),
        TRIBUTE.replace(
            "LifeAmount$ Damage",
            "LifeAmount$ Damage | SubAbility$ Demand",
        ),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
