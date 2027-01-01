//! D-1325. Commander designation and public information through a merge.
use card_model::{CardDefId, FaceDown};
use engine_core::{
    ChoiceKind, Event, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    client::{EventView, HIDDEN, Seat},
    events::DamageTarget,
    layers::chars,
    meld::MeldMove,
    objects::MergedPart,
    replacement::{MoveCause, Proposed, RepKey, apply},
    seat_view,
    testing::Scenario,
    zones::{LibraryPosition, Zone::*},
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Wood Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const BIRD: &str = "Name:Test Light Owl\nManaCost:2\nTypes:Creature Bird\nPT:1/2\nOracle:";
fn setup() -> Scenario {
    Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX, BIRD, FIN, TUCK, EXILE, DESTROY], &[]),
        1325,
    )
}
fn merge(st: &mut GameState, top: ObjectId, under: ObjectId, hide: bool) {
    let mut part = MergedPart::of(st.object(under));
    if hide {
        part.face_down = Some(FaceDown::Manifest);
    }
    st.zones.battlefield.retain(|id| *id != under);
    st.objects.remove(&under);
    st.objects.get_mut(&top).unwrap().merged.push(part);
    st.check_invariants().unwrap();
}
#[test]
fn the_designated_physical_card_keeps_its_damage_regardless_of_component_position() {
    for above in [false, true] {
        let mut sc = setup();
        let leader = sc.commander(A, Battlefield, "Test Wood Fox");
        let other = sc.card(A, Battlefield, "Test Light Owl");
        let key = sc.st.object(leader).card_instance;
        let plain = sc.st.object(other).card_instance;
        sc.commander_damage(B, leader, 7);
        let mut st = sc.build();
        let (top, under) = if above {
            (leader, other)
        } else {
            (other, leader)
        };
        merge(&mut st, top, under, false);
        let mut st = load_json(&save_json(&st)).unwrap();
        assert!(st.is_commander(top));
        assert!(chars(&st, top).is_commander);
        let v = seat_view(&st, Seat::Spectator);
        assert!(v.battlefield[0].is_commander);
        assert_eq!(v.battlefield[0].card_instance, key);
        assert_eq!(
            v.battlefield[0]
                .components
                .iter()
                .map(|part| part.is_commander)
                .collect::<Vec<_>>(),
            [above, !above]
        );
        for combat in [false, true] {
            execute(
                &mut st,
                GameAction::Damage {
                    source: top,
                    target: DamageTarget::Player(B),
                    amount: 9,
                    combat,
                    deathtouch: false,
                    infect: false,
                    wither: false,
                },
            );
        }
        assert_eq!(st.player(B).commander_damage[&key], 16);
        assert!(!st.player(B).commander_damage.contains_key(&plain));
        for to in [Hand, Library] {
            let movement = Proposed::moving(top, to, MoveCause::Rule);
            let actual = apply(&mut st, RepKey::CommanderReturn, movement).unwrap();
            assert!(
                matches!(actual,Proposed::Move{to:Command,meld:Some(MeldMove::Command{other_to,..}),..}if other_to==to)
            );
        }
    }
}
#[test]
fn a_hidden_lower_component_is_only_visible_to_the_controller() {
    let mut sc = setup();
    let top = sc.card(A, Battlefield, "Test Light Owl");
    let under = sc.card(A, Battlefield, "Test Wood Fox");
    let card = sc.st.object(under).card;
    let mut st = sc.build();
    merge(&mut st, top, under, true);
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Spectator,
        Seat::Everyone,
    ] {
        let v = seat_view(&st, seat);
        let parts = &v.battlefield[0].components;
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[1].card, CardDefId::FACE_DOWN);
        assert_eq!(
            parts[1].underneath,
            matches!(seat, Seat::Player(A) | Seat::Everyone).then_some(card)
        );
        assert_eq!(parts[0].card, st.object(top).card);
        assert!(!v.battlefield[0].is_commander);
    }
}
#[test]
fn a_new_top_is_identified_publicly_and_library_ids_are_never_exposed() {
    let mut sc = setup();
    let object = sc.card(A, Battlefield, "Test Light Owl");
    let spell = sc.card(A, Battlefield, "Test Wood Fox");
    let st = sc.build();
    let mut client = EventView::new(&st, Seat::Spectator);
    let events = client.redact(&[Event::Mutated {
        object,
        spell,
        above: true,
    }]);
    assert!(events.iter().any(|e|matches!(e,Event::Identified{object:id,card,..}if *id==object&&*card==st.object(spell).card)));
    let new = ObjectId(8001);
    let out = client.redact(&[Event::MergedSeparated {
        old: object,
        new,
        owner: A,
        card: st.object(object).card,
        card_instance: st.object(object).card_instance,
        to: Library,
        position: Some(LibraryPosition::Top),
    }]);
    assert!(matches!(out.as_slice(),[Event::MovedUnseen{new:HIDDEN,old,..}]if *old==object));
}
#[test]
fn a_component_order_preserves_other_slots_and_sets_relative_exile_timestamps() {
    for zone in [Library, Graveyard, Exile] {
        let mut sc = setup();
        let cards = sc.cards(
            A,
            zone,
            &[
                "Test Wood Fox",
                "Test Light Owl",
                "Test Light Owl",
                "Test Wood Fox",
            ],
        );
        let mut st = sc.build();
        let [x, y, z] = [cards[3], cards[0], cards[2]].map(|id| st.object(id).card_instance);
        execute(
            &mut st,
            GameAction::OrderComponents {
                owner: A,
                zone,
                cards: vec![x, y, z],
            },
        );
        assert_eq!(
            *st.zones.list(zone, A),
            [cards[3], cards[1], cards[0], cards[2]]
        );
        if zone == Exile {
            assert!(st.object(cards[3]).timestamp < st.object(cards[0]).timestamp);
            assert!(st.object(cards[0]).timestamp < st.object(cards[2]).timestamp);
        }
        st.check_invariants().unwrap();
    }
}
const FIN: &str = "Name:Test Fin\nManaCost:2\nTypes:Creature Fish\nPT:2/2\nOracle:";

const TUCK: &str = "Name:Test Nest\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Library | LibraryPosition$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Flight\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DESTROY: &str = "Name:Test Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn flight(spell: &str, leader: Option<usize>, hidden: bool) -> (Script, ObjectId) {
    let mut sc = setup();
    sc.turn(B, engine_core::turn::Step::PrecombatMain);
    sc.card(B, Hand, spell);
    for p in [A, B] {
        sc.library(p, "Forest", 3);
    }
    let mut cards = Vec::new();
    for (i, name) in ["Test Light Owl", "Test Wood Fox", "Test Fin"]
        .into_iter()
        .enumerate()
    {
        cards.push(if Some(i) == leader {
            sc.commander(A, Battlefield, name)
        } else {
            sc.card(A, Battlefield, name)
        });
    }
    merge(&mut sc.st, cards[0], cards[1], hidden);
    merge(&mut sc.st, cards[0], cards[2], false);
    let mut s = Script::new(sc.build());
    s.cast(spell).target_object(cards[0]).pass_all();
    (s, cards[0])
}
#[test]
fn only_the_designated_card_moves_to_command_before_ordering_the_others() {
    for leader in [0, 1] {
        for order in [vec![0, 1], vec![1, 0]] {
            let (mut s, id) = flight("Test Nest", Some(leader), false);
            s.pick("send to command", |_, o| *o == OptionDesc::Accept);
            assert_eq!(
                s.kind(),
                ChoiceKind::OrderMeld {
                    object: id,
                    zone: Library
                }
            );
            assert_eq!(s.who(), A);
            assert_eq!(s.options().len(), 2);
            s.st = load_json(&save_json(&s.st)).unwrap();
            let names = ["Test Light Owl", "Test Wood Fox"];
            let expected = [names[1 - leader], "Test Fin"][order[1]];
            s.respond(Response::Order(order));
            assert!(s.find(A, Command, names[leader]).is_some());
            assert_eq!(s.st.zones.list(Command, A).len(), 1);
            assert_eq!(
                s.st.card_def(*s.st.zones.list(Library, A).last().unwrap())
                    .name,
                expected
            );
            s.st.check_invariants().unwrap();
        }
    }
}

#[test]
fn one_creature_dies_before_the_graveyard_commander_offer() {
    let (mut s, id) = flight("Test Fall", Some(1), false);
    assert_eq!(
        s.kind(),
        ChoiceKind::OrderMeld {
            object: id,
            zone: Graveyard
        }
    );
    assert_eq!(s.who(), A);
    s.respond(Response::Order(vec![2, 1, 0]));
    let order: Vec<_> =
        s.st.zones
            .list(Graveyard, A)
            .iter()
            .map(|&x| s.st.card_def(x).name.as_str())
            .collect();
    assert_eq!(order, ["Test Fin", "Test Wood Fox", "Test Light Owl"]);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ZoneChange {
                from: Battlefield,
                to: Graveyard,
                creature: true,
                ..
            }
        )),
        1
    );
    s.pick("send to command", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(A, Command, "Test Wood Fox").is_some());
    assert_eq!(s.st.zones.list(Graveyard, A).len(), 2);
    s.st.check_invariants().unwrap();
}

#[test]
fn the_exiling_opponent_orders_timestamps_without_peeking_under_a_face_down_card() {
    let (mut s, id) = flight("Test Flight", None, true);
    assert_eq!(
        s.kind(),
        ChoiceKind::OrderMeld {
            object: id,
            zone: Exile
        }
    );
    assert_eq!(s.who(), B);
    assert_eq!(
        s.options()[1],
        OptionDesc::CardName {
            name: "Face-down component 2".into()
        }
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.respond(Response::Order(vec![1, 2, 0]));
    let ids =
        ["Test Wood Fox", "Test Fin", "Test Light Owl"].map(|name| s.find(A, Exile, name).unwrap());
    assert_eq!(s.st.zones.exile, ids);
    assert!(
        ids.windows(2)
            .all(|p| s.st.object(p[0]).timestamp < s.st.object(p[1]).timestamp)
    );
    s.st.check_invariants().unwrap();
}
