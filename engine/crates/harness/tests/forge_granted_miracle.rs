//! D-1856. CR 702.94a. A hand grant and its linked trigger are independent.
mod knowledge;
use card_model::{AbilityDef, AltKind, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GRANT: &str = "Name:Test Linen Oracle\nManaCost:4\nTypes:Creature Human\nPT:2/3\n\
S:Mode$ Continuous | Affected$ Card.Enchantment+YouOwn | AffectedZone$ Hand | AddKeyword$ Miracle:ManaCost:3 | Description$ Text.\nOracle:Each enchantment card in your hand has miracle. Its miracle cost is equal to its mana cost reduced by {3}.";
const DRAW: &str = "Name:Test Linen Thread\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Draw a card.";
const TWO: &str = "Name:Test Linen Loom\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Draw two cards.";
const REMOVE: &str = "Name:Test Linen Shears\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const NAME: &str = "Test Silk";
const SILK: &str = "Name:Test Silk\nManaCost:4 W\nTypes:Enchantment\nOracle:";
const WEAVE: &str = "Name:Test Weave\nManaCost:X 1 G\nTypes:Enchantment Creature Spider\nPT:1/1\nK:etbCounter:P1P1:X\nSVar:X:Count$xPaid\nOracle:Text.";
const DOORS: &str = "Test Dawn // Test Dusk";
const ROOM: &str = "Name:Test Dawn\nManaCost:3 W\nTypes:Enchantment Room\n\
AlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\n\
Name:Test Dusk\nManaCost:5 G\nTypes:Enchantment Room\nOracle:Text.";
fn scene(silk: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GRANT, DRAW, TWO, REMOVE, silk, WEAVE, ROOM], &[]),
        1856,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Linen Thread");
    sc
}

#[test]
fn cr_607_2h_source_can_leave_before_the_discounted_cast_and_the_reveal_stays_visible() {
    let mut sc = scene(SILK);
    let oracle = sc.card(A, Battlefield, "Test Linen Oracle");
    sc.cards(A, Battlefield, &["Plains", "Forest"]);
    sc.card(B, Hand, "Test Linen Shears");
    sc.card(A, Library, NAME);
    let start = sc.build();
    let text = rules_text(start.card_def(oracle)).join(" ");
    assert!(
        text.contains("Each enchantment card in your hand has miracle")
            && text.contains("mana cost reduced by {3}"),
        "{text}"
    );
    let mut s = Script::new(start.clone());
    s.cast("Test Linen Thread").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::RevealFirstDraw);
    let id = s.find(A, Hand, NAME).unwrap();
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(seat_view(&s.st, Seat::Spectator).revealed.is_empty());
    s.pick("reveal", |_, o| *o == OptionDesc::Card { card: id });
    s.pass()
        .cast("Test Linen Shears")
        .target_object(oracle)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(!s.can_cast_with(NAME));
    for seat in [Seat::Spectator, Seat::Player(A), Seat::Player(B)] {
        let mut model = knowledge::Model::new(&start, seat);
        let mut stream = EventView::new(&start, seat);
        for event in &s.events {
            model.check(event, &stream.redact(std::slice::from_ref(event)));
        }
        model.check_view(&s.st, &seat_view(&s.st, seat));
    }
    assert!(player_view(&s.st, B).revealed.iter().any(|v| v.id == id));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(
            matches!(g.options(),[OptionDesc::CastWith{ability,..}] if ability.granted && matches!(g.st.catalog.ability(*ability),AbilityDef::AlternativeCost(a) if matches!(a.kind,AltKind::ReducedMiracle{reduction:3,..})))
        );
        g.cast_with(NAME).pay();
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| g.st.object(id).tapped)
                .count(),
            2
        );
        assert_eq!(
            engine_core::layers::chars(&g.st, g.st.stack[0].id).mana_value(),
            5
        );
        g.pass_all();
        assert!(g.find(A, Battlefield, NAME).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn no_grant_wrong_player_wrong_type_or_second_draw_never_gives_a_cast() {
    for (controller, first) in [
        (None, NAME),
        (Some(B), NAME),
        (Some(A), "Forest"),
        (Some(A), NAME),
    ] {
        let mut sc = scene(SILK);
        if let Some(p) = controller {
            sc.card(p, Battlefield, "Test Linen Oracle");
        }
        sc.card(A, Hand, "Test Linen Loom");
        sc.cards(A, Library, &[NAME, first]);
        let mut s = Script::new(sc.build());
        s.cast("Test Linen Loom").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::RevealFirstDraw);
        assert_eq!(
            s.options().len(),
            if controller == Some(A) && first == NAME {
                2
            } else {
                1
            }
        );
        assert!(player_view(&s.st, B).decision.is_none());
        s.pick("decline", |_, o| *o == OptionDesc::Decline);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        assert_eq!(s.st.player(A).drawn_this_turn, 2);
    }
}

#[test]
fn no_unpayable_color_or_missing_mana_cost_becomes_free() {
    for silk in [
        SILK.to_string(),
        SILK.replace("4 W", "no cost")
            .replace("Oracle:", "K:Suspend:2:G\nOracle:Suspend 2—{G}"),
    ] {
        let mut sc = scene(&silk);
        sc.card(A, Battlefield, "Test Linen Oracle");
        sc.cards(A, Battlefield, &["Forest"; 4]);
        sc.card(A, Library, NAME);
        let mut s = Script::new(sc.build());
        s.cast("Test Linen Thread")
            .pay()
            .pass_all()
            .pick("reveal", |_, o| matches!(o, OptionDesc::Card { .. }))
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Hand, NAME).is_some());
        assert!(player_view(&s.st, B).revealed.is_empty());
    }
}

#[test]
fn cr_107_3g_generic_reduction_preserves_x_and_excess_never_pays_for_it() {
    let mut sc = scene(SILK);
    sc.card(A, Battlefield, "Test Linen Oracle");
    sc.cards(A, Battlefield, &["Forest"; 3]);
    sc.card(A, Library, "Test Weave");
    let mut s = Script::new(sc.build());
    s.cast("Test Linen Thread")
        .pay()
        .pass_all()
        .pick("reveal", |_, o| matches!(o, OptionDesc::Card { .. }))
        .pass_all()
        .cast_with("Test Weave")
        .x(2)
        .pay()
        .pass_all();
    let id = s.find(A, Battlefield, "Test Weave").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).tapped)
            .count(),
        3
    );
}

#[test]
fn cr_709_3a_only_an_affordable_door_is_offered() {
    let mut sc = scene(SILK);
    sc.card(A, Battlefield, "Test Linen Oracle");
    sc.cards(A, Battlefield, &["Forest", "Plains"]);
    sc.card(A, Library, DOORS);
    let mut s = Script::new(sc.build());
    s.cast("Test Linen Thread")
        .pay()
        .pass_all()
        .pick("reveal", |_, o| matches!(o, OptionDesc::Card { .. }))
        .pass_all();
    assert_eq!(s.options().len(), 1);
    s.cast_with("Test Dawn").pay().pass_all();
    assert!(s.find(A, Battlefield, DOORS).is_some());
}

#[test]
fn cr_113_2c_each_grant_has_its_own_optional_reveal_and_linked_trigger() {
    let mut sc = scene(SILK);
    sc.cards(A, Battlefield, &["Test Linen Oracle"; 2]);
    sc.cards(A, Battlefield, &["Forest", "Plains"]);
    sc.card(A, Library, NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Linen Thread").pay().pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.options().len(), 2);
    assert_ne!(s.options()[0], s.options()[1]);
    s.respond(Response::Pick(vec![0, 1]));
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![1, 0]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().respond(Response::Pick(vec![])).pass_all();
    s.cast_with(NAME).pay().pass_all();
    assert!(s.find(A, Battlefield, NAME).is_some());
}

#[test]
fn grant_rejects_other_zones_owners_and_price_expressions() {
    for card in [
        GRANT.replace("Hand |", "Graveyard |"),
        GRANT.replace("YouOwn", "OppOwn"),
        GRANT.replace("ManaCost:3", "ManaCost:X"),
        GRANT.replace("ManaCost:3", "ManaCost:3:1"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

#[test]
fn printed_and_granted_reveals_do_not_borrow_one_anothers_costs() {
    let silk = SILK.replace("Oracle:", "K:Miracle:W\nOracle:Miracle {W}");
    for price in ["{W}", "{1}{W}"] {
        let mut sc = scene(&silk);
        sc.card(A, Battlefield, "Test Linen Oracle");
        sc.card(A, Battlefield, "Plains");
        sc.card(A, Library, NAME);
        let mut s = Script::new(sc.build());
        s.cast("Test Linen Thread").pay().pass_all();
        assert_eq!(s.options().len(), 2);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        saved.pick("one instance",|_,o|matches!(o,OptionDesc::RevealMiracle{price:Some(cost),..} if cost.to_text()==price)).pass_all();
        if price == "{W}" {
            saved.cast_with(NAME).pay().pass_all();
            assert!(saved.find(A, Battlefield, NAME).is_some());
        } else {
            assert_eq!(saved.kind(), ChoiceKind::Priority);
            assert!(saved.find(A, Hand, NAME).is_some());
        }
    }
}
