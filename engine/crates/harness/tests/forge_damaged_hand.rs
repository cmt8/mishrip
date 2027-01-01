//! D-1286. See docs/rules-notes/d1286-cast-from-damaged-hand.md.
mod knowledge;
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, GameState, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    player_view, seat_view, step,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SNEAK: &str = "Name:Test Dusky Stoat\nManaCost:4 B\nTypes:Creature Weasel\nPT:2/3\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Peek | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Peek:DB$ RevealHand | Defined$ TriggeredTarget | Look$ True | SubAbility$ Steal\n\
SVar:Steal:DB$ Play | Valid$ Card.nonLand+OwnedBy TriggeredTarget | ValidZone$ Hand | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True\nOracle:Text.";
const GAIN: &str = "Name:Test Woodland Meal\nManaCost:6 G\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const FEE: &str = "Name:Test Full Fare\nManaCost:4\nTypes:Sorcery\nA:SP$ GainLife | Cost$ 4 Discard<1/Card> | LifeAmount$ 6 | SpellDescription$ Text.\nOracle:Text.";
const MODAL: &str = "Name:Test Secret Fold\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ R\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Folding Shadow\nManaCost:7 B\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
fn setup(hand: &[&str]) -> (GameState, Script) {
    hit(hand, 40)
}
fn hit(hand: &[&str], life: i32) -> (GameState, Script) {
    hit_with(SNEAK, hand, life)
}
fn hit_with(source: &str, hand: &[&str], life: i32) -> (GameState, Script) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[source, GAIN, FEE, MODAL], &[]),
        1286,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.life(B, life);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(A, Battlefield, "Test Dusky Stoat");
    sc.cards(B, Hand, hand);
    sc.card(C, Hand, "Test Woodland Meal");
    let start = sc.build();
    let text = rules_text(start.card_def(id)).join(" ");
    assert!(
        text.contains("that player's hand") && text.contains("without paying"),
        "{text}"
    );
    let mut s = Script::new(start.clone());
    s.pass_all()
        .pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        })
        .pass_all()
        .pass_all();
    assert_eq!(s.st.in_game(B), life > 2);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    (start, s)
}

#[test]
fn a_player_who_lost_to_the_hit_has_no_hand_to_look_at() {
    let (_, s) = hit(&["Test Woodland Meal"], 2);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, engine_core::Event::LookedAt { .. })),
        0
    );
    assert!(s.find(C, Hand, "Test Woodland Meal").is_some());
}

#[test]
fn the_chooser_sees_the_entire_hand_and_only_casts_one_spell() {
    let (start, mut s) = setup(&["Test Woodland Meal", "Forest", "Test Full Fare"]);
    assert_eq!(s.who(), A);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let card = s.find(B, Hand, "Test Woodland Meal").unwrap();
    assert_eq!(s.options(), &[OptionDesc::Card { card }]);
    let v = player_view(&s.st, A);
    assert_eq!(v.revealed.len(), 3);
    assert!(
        v.revealed
            .iter()
            .all(|o| s.st.zones.hands[B.index()].contains(&o.id))
    );
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
        Seat::Everyone,
    ] {
        let mut stream = EventView::new(&start, seat);
        let mut model = knowledge::Model::new(&start, seat);
        for event in &s.events {
            model.check(event, &stream.redact(std::slice::from_ref(event)));
        }
        model.check_view(&s.st, &seat_view(&s.st, seat));
    }
    let hash = s.st.state_hash();
    assert!(step(&mut s.st, Response::Pick(vec![1])).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.stack[0].controller, A);
        assert!(player_view(&g.st, A).revealed.is_empty());
        g.pass_all();
        assert_eq!(g.st.player(A).life, 44);
        assert!(g.find(B, Graveyard, "Test Woodland Meal").is_some());
        assert!(g.find(B, Hand, "Test Full Fare").is_some());
        assert!(g.find(C, Hand, "Test Woodland Meal").is_some());
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_decline_is_indistinguishable_from_a_hand_with_no_legal_spell() {
    for seat in [Seat::Player(C), Seat::Spectator] {
        let mut previous = None;
        for name in ["Forest", "Test Woodland Meal", "Test Full Fare"] {
            let (start, mut s) = setup(&[name]);
            assert_eq!(
                s.decision().prim,
                Primitive::PickN {
                    min: 0,
                    max: usize::from(name == "Test Woodland Meal")
                }
            );
            let mid = seat_view(&s.st, seat);
            assert!(mid.revealed.is_empty());
            assert_eq!(player_view(&s.st, A).revealed.len(), 1);
            s.respond(Response::Pick(vec![]));
            assert!(s.find(B, Hand, name).is_some());
            assert!(player_view(&s.st, A).revealed.is_empty());
            let mut stream = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let mut events = Vec::new();
            for event in &s.events {
                let redacted = stream.redact(std::slice::from_ref(event));
                model.check(event, &redacted);
                events.extend(redacted);
            }
            let after = seat_view(&s.st, seat);
            model.check_view(&s.st, &after);
            let now = (mid, after, events);
            if let Some(prior) = previous {
                assert_eq!(prior, now);
            }
            previous = Some(now);
        }
    }
    let (_, s) = setup(&[]);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn choose_a_spell_face_even_if_the_front_is_a_land() {
    let (_, mut s) = setup(&["Test Secret Fold"]);
    assert_eq!(s.options().len(), 1);
    s.cast_face("Test Folding Shadow").pass_all();
    assert_eq!(s.st.player(A).life, 42);
    assert!(s.find(B, Graveyard, "Test Secret Fold").is_some());
}

// D-2484. CR 108.4a, 603.5, 608.2g and 701.20e.
fn optional_look() -> String {
    SNEAK
        .replace("Execute$ Peek", "Execute$ Peek | OptionalDecider$ You")
        .replace("Card.nonLand+OwnedBy", "Card.ControlledBy")
}

#[test]
fn declining_the_look_never_reveals_the_hand_or_offers_a_spell() {
    let (_, mut s) = hit_with(&optional_look(), &["Test Woodland Meal"], 40);
    let attacker = s.find(A, Battlefield, "Test Dusky Stoat").unwrap();
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("you may look at that player's hand. If you do, you may cast"),
        "{text}"
    );
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, A));
    assert!(player_view(&s.st, A).revealed.is_empty());
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, engine_core::Event::LookedAt { .. })),
        0
    );
    assert!(s.find(B, Hand, "Test Woodland Meal").is_some());
}

#[test]
fn looking_is_private_and_does_not_commit_the_player_to_casting() {
    for cast in [false, true] {
        let (_, mut s) = hit_with(
            &optional_look(),
            &["Forest", "Test Full Fare", "Test Dusky Stoat"],
            40,
        );
        let spell = s.find(B, Hand, "Test Dusky Stoat").unwrap();
        s.pick("accept", |_, o| *o == OptionDesc::Accept);
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.who(), A);
        assert_eq!(player_view(&s.st, A).revealed.len(), 3);
        assert_eq!(s.options(), [OptionDesc::Card { card: spell }]);
        assert_eq!(seat_view(&s.st, Seat::Everyone).revealed.len(), 3);
        for seat in [Seat::Player(C), Seat::Spectator] {
            assert!(seat_view(&s.st, seat).revealed.is_empty());
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.respond(Response::Pick(if cast { vec![0] } else { vec![] }));
        assert!(player_view(&s.st, A).revealed.is_empty());
        if cast {
            assert_eq!(s.st.stack.last().unwrap().controller, A);
            s.pass_all();
            let id =
                s.st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .find(|&id| s.st.object(id).owner == B)
                    .unwrap();
            assert_eq!(engine_core::layers::controller_of(&s.st, id), A);
        } else {
            assert_eq!(s.st.object(spell).zone, Hand);
        }
        assert!(s.find(B, Hand, "Forest").is_some());
        assert!(s.find(B, Hand, "Test Full Fare").is_some());
    }
}

#[test]
fn another_players_hand_or_a_land_permission_remains_blocked() {
    let ok = optional_look();
    for bad in [
        ok.replace("ControlledBy TriggeredTarget", "ControlledBy You"),
        ok.replace("ValidSA$ Spell | ", ""),
        ok.replace("Optional$ True", "Optional$ False"),
        ok.replace("Look$ True", "Look$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn refuse_another_zone_or_permission() {
    for (old, new) in [
        ("ValidZone$ Hand", "ValidZone$ Library"),
        ("OwnedBy TriggeredTarget", "YouOwn"),
        ("Optional$ True", "Optional$ False"),
        ("Spell |", "Spell.cmcLE3 |"),
        ("WithoutManaCost$ True", "WithoutManaCost$ False"),
        ("Look$ True", "Look$ True | Random$ True"),
    ] {
        let bad = SNEAK.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
