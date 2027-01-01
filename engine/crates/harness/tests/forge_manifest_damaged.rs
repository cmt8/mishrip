//! D-1185. See docs/rules-notes/d1185-manifest-damaged-library.md.
use card_model::{CardDefId, FaceDown, TurnUpKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, HIDDEN, Seat},
    layers::chars,
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LIGHT:&str="Name:Test Shrouded Signal
ManaCost:2
Types:Enchantment
T:Mode$ DamageDoneOnce | ValidSource$ Creature.YouCtrl | CombatDamage$ True | ValidTarget$ Player | TriggerZones$ Battlefield | Execute$ First | TriggerDescription$ Text.
SVar:First:DB$ Token | TokenScript$ test_a_pebble | TokenOwner$ You | SubAbility$ Mist
SVar:Mist:DB$ Manifest | Amount$ 1 | Defined$ ValidLibrary Card.TopLibrary+ControlledBy TriggeredTarget
Oracle:Text.";
const BANDIT: &str = "Name:Test Signal Runner\nManaCost:1\nTypes:Creature Scout\nPT:1/1\nOracle:";
const BIRD:&str="Name:Test Reed Gull
ManaCost:U
Types:Creature Bird
PT:3/4
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Read | TriggerDescription$ Text.
SVar:Read:DB$ Draw | NumCards$ 2
Oracle:Text.";
const TRICK: &str = "Name:Test Searchlight\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(
            &[LIGHT, BANDIT, BIRD, TRICK],
            &[(
                "test_a_pebble",
                "Name:Test Pebble\nManaCost:no cost\nTypes:Artifact\nOracle:",
            )],
        ),
        1185,
    );
    sc.turn(A, Step::BeginningOfCombat);
    sc.library(A, "Plains", 8);
    sc.library(C, "Forest", 8);
    sc.card(A, Battlefield, "Island");
    sc.card(A, Battlefield, "Test Shrouded Signal");
    sc
}
fn attack(mut sc: Scenario, defenders: &[PlayerId]) -> Script {
    let attackers: Vec<_> = defenders
        .iter()
        .map(|_| sc.card(A, Battlefield, "Test Signal Runner"))
        .collect();
    let mut s = Script::new(sc.build());
    s.pass_all();
    for (attacker, &defender) in attackers.into_iter().zip(defenders) {
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order((0..s.options().len()).collect()));
    }
    s
}
#[test]
fn once_per_recipient_and_only_the_new_controller_sees_the_face() {
    let mut sc = scene();
    let old = sc.card(B, Library, "Test Reed Gull");
    let mut s = attack(sc, &[B, B, C]);
    assert_eq!(s.st.stack.len(), 2);
    let host = s.find(A, Battlefield, "Test Shrouded Signal").unwrap();
    let text = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        text.contains("manifest the top card of that player's library"),
        "{text}"
    );
    let card = s.st.object(old).card;
    s.st = load_json(&save_json(&s.st)).unwrap();
    let owner = Seat::Player(B);
    let mut events = EventView::new(&s.st, owner);
    let offset = s.events.len();
    s.pass_all().pass_all();
    let owned = |p| {
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.st.object(id).owner == p)
            .unwrap()
    };
    let id = owned(B);
    let other = owned(C);
    assert_eq!(s.st.object(id).card, card);
    assert_eq!(
        s.st.object(other).card,
        s.st.catalog.find("Forest").unwrap()
    );
    for face in [id, other] {
        let c = chars(&s.st, face);
        assert_eq!(s.st.object(face).face_down, Some(FaceDown::Manifest));
        assert_eq!((c.power, c.toughness, c.controller), (Some(2), Some(2), A));
        assert!(c.name.is_empty());
    }
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Test Pebble")
            .count(),
        2
    );
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    for seat in [Seat::Player(A), owner, Seat::Player(C), Seat::Spectator] {
        let view = seat_view(&s.st, seat);
        let object = view.battlefield.iter().find(|o| o.id == id).unwrap();
        assert_eq!(object.underneath, (seat == Seat::Player(A)).then_some(card));
    }
    let redacted = events.redact(&s.events[offset..]);
    assert!(
        redacted
            .iter()
            .any(|e| matches!(e, Event::MovedUnseen{owner:B,old:HIDDEN,new,..} if *new==id))
    );
    assert!(redacted.iter().any(
        |e| matches!(e,Event::Identified{object,card:CardDefId::FACE_DOWN,..} if *object==id)
    ));
    assert!(
        !redacted
            .iter()
            .any(|e| matches!(e,Event::Identified{card:c,..} if *c==card))
    );
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TurnFaceUp{object,..} if *object==other)));
    s.pick("turn up",|_,o|matches!(o,OptionDesc::TurnFaceUp{object,kind:TurnUpKind::ManaCost,..} if *object==id)).pay();
    assert!(s.st.object(id).face_down.is_none());
    assert_eq!(chars(&s.st, id).controller, A);
    assert_eq!(s.st.object(id).owner, B);
}
#[test]
fn read_the_top_at_resolution_and_finish_other_instructions_when_empty() {
    for draw in [false, true] {
        let mut sc = scene();
        if draw {
            sc.card(B, Library, "Mountain");
            sc.card(B, Library, "Test Reed Gull");
            sc.card(B, Hand, "Test Searchlight");
        }
        let mut s = attack(sc, &[B]);
        if draw {
            s.pass().cast("Test Searchlight").pass_all();
        }
        s.pass_all();
        assert!(s.find(A, Battlefield, "Test Pebble").is_some());
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .any(|&id| s.st.object(id).owner == B
                    && s.st.object(id).card == s.st.catalog.find("Mountain").unwrap()),
            draw
        );
        assert_eq!(s.find(B, Hand, "Test Reed Gull").is_some(), draw);
        assert!(
            !s.st
                .zones
                .battlefield
                .iter()
                .any(|&id| s.st.object(id).owner == A && s.st.object(id).face_down.is_some())
        );
    }
}
#[test]
fn unsupported_sources_and_extra_choices_fail_closed() {
    let def = LIGHT.replace(
        "Token | TokenScript$ test_a_pebble | TokenOwner$ You",
        "GainLife | LifeAmount$ 1",
    );
    assert!(
        forge_test_blockers(&def).is_empty(),
        "{:?}",
        forge_test_blockers(&def)
    );
    for (from, to) in [
        ("Amount$ 1 | Defined$", "Amount$ 2 | Defined$"),
        ("TriggeredTarget", "TriggeredSource"),
        ("TopLibrary", "BottomLibrary"),
        ("Manifest |", "Cloak |"),
        ("Manifest |", "Manifest | Choices$ Card.YouCtrl |"),
        ("ValidTarget$ Player", "ValidTarget$ Creature"),
    ] {
        assert!(
            !forge_test_blockers(&def.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
