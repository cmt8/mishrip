//! D-901. CR 702.60a–b, 603.3 and 608.2g.
mod knowledge;
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SHORE: &str = "Name:Test Quiet Shore\nManaCost:2\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Card.YouCtrl+wasCast | AffectedZone$ Stack | AddKeyword$ Ripple:4 | Description$ Text.\nOracle:Spells you cast have ripple 4.";
const FOX: &str = "Name:Test Beach Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/2\nOracle:";
const REED: &str = "Name:Test Beach Reed\nManaCost:0\nTypes:Artifact\nOracle:";
const GIFT: &str = "Name:Test Tide Gift\nManaCost:0\nTypes:Instant\nK:Ripple:3\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Ripple 3\\nYou gain 2 life.";
const STOP: &str = "Name:Test Tide Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Counter target spell.";
const COST: &str = "Name:Test Tide Rake\nManaCost:0\nTypes:Sorcery\nK:Ripple:2\nA:SP$ GainLife | Cost$ 0 Sac<1/Artifact> | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:As an additional cost to cast this spell, sacrifice an artifact.\\nRipple 2\\nYou gain 2 life.";
const NAME: &str = "Test Beach Fox";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SHORE, FOX, REED, GIFT, STOP, COST], &[]),
        901,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 6);
    sc.cards(A, Battlefield, &["Forest"; 2]);
    sc
}
fn reveal(s: &mut Script, yes: bool) {
    s.pick("optional reveal", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
fn cast_now(s: &mut Script, card: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.pick("free cast", |_, o| *o == OptionDesc::Card { card });
}
#[test]
fn cast_matching_cards_in_either_order_then_order_the_rest_before_new_triggers() {
    for first in [0, 1] {
        let mut sc = setup();
        sc.library(A, "Forest", 5);
        let source = sc.card(A, Battlefield, "Test Quiet Shore");
        sc.card(A, Hand, NAME);
        let reed = sc.card(A, Library, "Test Beach Reed");
        let low = sc.card(A, Library, NAME);
        let land = sc.card(A, Library, "Plains");
        let high = sc.card(A, Library, NAME);
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(source))
                .join(" ")
                .contains("Spells you cast have ripple 4")
        );
        s.cast(NAME).pay().pass_all();
        assert!(player_view(&s.st, A).revealed.is_empty());
        reveal(&mut s, true);
        assert_eq!(
            s.options(),
            [
                OptionDesc::Card { card: high },
                OptionDesc::Card { card: low }
            ]
        );
        for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
            let view = seat_view(&s.st, seat);
            assert_eq!(
                view.revealed.iter().map(|o| o.id).collect::<Vec<_>>(),
                [high, land, low, reed]
            );
            assert_eq!(view.decision.is_some(), seat == Seat::Player(A));
        }
        let cards = [low, high];
        cast_now(&mut s, cards[first]);
        assert_eq!(
            s.options(),
            [OptionDesc::Card {
                card: cards[1 - first]
            }]
        );
        assert_eq!(player_view(&s.st, B).revealed.len(), 3);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            cast_now(g, cards[1 - first]);
            assert_eq!(g.kind(), ChoiceKind::OrderBottom);
            assert_eq!(
                g.options(),
                [
                    OptionDesc::Card { card: land },
                    OptionDesc::Card { card: reed }
                ]
            );
            g.respond(Response::Order(vec![1, 0]));
            assert_eq!(&g.st.zones.list(Library, A)[..2], &[land, reed]);
            assert_eq!(g.kind(), ChoiceKind::OrderTriggers);
            assert_eq!(g.options().len(), 2);
            assert!(player_view(&g.st, B).revealed.is_empty());
            g.respond(Response::Order(vec![0, 1]));
            for _ in 0..2 {
                g.pass_all();
                reveal(g, false);
            }
            assert_eq!(g.st.stack.len(), 3);
            assert_eq!(g.st.player(A).cast_this_turn.len(), 3);
            g.pass_all().pass_all().pass_all();
            assert_eq!(
                g.st.zones
                    .battlefield
                    .iter()
                    .filter(|&&id| g.name(id) == NAME)
                    .count(),
                3
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn the_countered_spell_still_supplies_its_name_for_a_short_library() {
    let mut sc = setup();
    sc.card(B, Hand, "Test Tide Stop");
    let id = sc.card(A, Hand, "Test Tide Gift");
    let hit = sc.card(A, Library, "Test Tide Gift");
    let miss = sc.card(A, Library, "Test Beach Reed");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Ripple 3") && text.contains("the same name as this spell"),
        "{text}"
    );
    s.cast("Test Tide Gift");
    let spell = s.st.stack[0].id;
    s.pass()
        .cast("Test Tide Stop")
        .target_object(spell)
        .pass_all()
        .pass_all();
    reveal(&mut s, true);
    assert_eq!(s.options(), [OptionDesc::Card { card: hit }]);
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{cards,..} if cards==&[miss,hit])),
        1
    );
    cast_now(&mut s, hit);
    s.pass_all();
    reveal(&mut s, false);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(s.st.zones.list(Library, A), &[miss]);
}
#[test]
fn stopping_after_one_cast_bottoms_the_rest_and_the_new_spell_can_reveal_again() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Tide Gift");
    let deeper = sc.card(A, Library, "Test Tide Gift");
    let missed = sc.card(A, Library, "Test Beach Reed");
    let second = sc.card(A, Library, "Test Tide Gift");
    let first = sc.card(A, Library, "Test Tide Gift");
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Gift").pass_all();
    reveal(&mut s, true);
    cast_now(&mut s, first);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.kind(), ChoiceKind::OrderBottom);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.zones.list(Library, A), &[missed, second, deeper]);
    s.pass_all();
    reveal(&mut s, true);
    cast_now(&mut s, deeper);
    s.respond(Response::Pick(vec![]));
    s.respond(Response::Order(vec![1, 0]));
    assert_eq!(s.st.zones.list(Library, A), &[second, missed]);
    s.pass_all();
    reveal(&mut s, false);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 46);
}
#[test]
fn declining_the_reveal_discloses_no_library_cards() {
    for name in ["Test Tide Gift", "Test Beach Reed"] {
        let mut sc = setup();
        sc.card(A, Hand, "Test Tide Gift");
        let top = sc.card(A, Library, name);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast("Test Tide Gift").pass_all();
        assert!(player_view(&s.st, A).revealed.is_empty());
        reveal(&mut s, false);
        assert_eq!(s.st.zones.list(Library, A), &[top]);
        assert_eq!(
            s.count(|e| matches!(e, Event::Revealed { .. } | Event::LookedAt { .. })),
            0
        );
        for seat in [Seat::Player(B), Seat::Spectator] {
            let mut model = knowledge::Model::new(&start, seat);
            let mut stream = EventView::new(&start, seat);
            for event in &s.events {
                let redacted = stream.redact(std::slice::from_ref(event));
                model.check(event, &redacted);
            }
            model.check_view(&s.st, &seat_view(&s.st, seat));
        }
    }
}
#[test]
fn casting_without_mana_still_requires_an_additional_sacrifice() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Beach Reed");
    sc.card(A, Hand, "Test Tide Rake");
    let cards = sc.cards(A, Library, &["Test Tide Rake", "Test Beach Reed"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Rake");
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.respond(Response::Pick(vec![0])).pay().pass_all();
    reveal(&mut s, true);
    assert_eq!(s.kind(), ChoiceKind::OrderBottom);
    s.respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.zones.list(Library, A), &cards);
    assert_eq!(s.st.player(A).cast_this_turn.len(), 1);
}
#[test]
fn printed_and_granted_instances_both_trigger_but_the_opponents_other_spells_do_not() {
    let mut sc = setup();
    sc.library(A, "Plains", 3);
    sc.card(A, Battlefield, "Test Quiet Shore");
    sc.card(A, Hand, "Test Tide Gift");
    sc.card(B, Hand, "Test Tide Stop");
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Gift");
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Order(vec![1, 0]));
    let spell = s.st.stack[0].id;
    s.pass().cast("Test Tide Stop").target_object(spell);
    assert_eq!(s.st.stack.len(), 4);
    s.pass_all();
    for _ in 0..2 {
        s.pass_all();
        reveal(&mut s, false);
    }
    assert!(s.st.stack.is_empty());
}
#[test]
fn reject_missing_amounts_and_unsupported_grants() {
    for bad in [
        SHORE.replace("Card.YouCtrl+wasCast", "Card"),
        SHORE.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        SHORE.replace("Ripple:4", "Ripple:0"),
        GIFT.replace("Ripple:3", "Ripple:3:optional"),
        GIFT.replace("Ripple:3", "Ripple:X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
