//! D-2473. CR 101.4, 113.7a, 607.2a, 607.3, 701.62.
use card_model::{CardDefId, FaceDown, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view, seat_view,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Sleep Cage";
const CAGE:&str="Name:Test Sleep Cage
ManaCost:0
Types:Artifact
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Take | TriggerDescription$ Text.
SVar:Take:DB$ ChangeZone | ValidTgts$ Creature.toughnessLE5 | TargetMin$ 0 | TargetMax$ 1 | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Any | Execute$ Dream | TriggerDescription$ Text.
SVar:Dream:DB$ ManifestDread | DefinedPlayer$ RememberedOwner | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
Oracle:Exile up to one target creature. The exiled card's owner manifests dread.";
const COPY: &str = "Name:Test Sleep Echo\nManaCost:3\nTypes:Artifact\nA:AB$ CopySpellAbility | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | Cost$ T | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const FOX: &str = "Name:Test Quiet Fox\nTypes:Creature Fox\nManaCost:2\nPT:2/5\nOracle:";
const BEAR: &str = "Name:Test Quiet Bear\nTypes:Creature Bear\nManaCost:2\nPT:2/6\nOracle:";
const KILL: &str = "Name:Test Sleep End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CAGE, COPY, FOX, BEAR, KILL], &[]),
        2473,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Sleep End"]);
    sc.card(A, Battlefield, "Test Sleep Echo");
    sc
}
fn take_two(mut sc: Scenario, second: PlayerId) -> Script {
    let fox = sc.card(second, Battlefield, "Test Quiet Fox");
    let first = sc.card(B, Battlefield, "Test Quiet Fox");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_object(first);
    let trigger = s.st.stack.last().unwrap().id;
    s.activate("Test Sleep Echo")
        .target_object(trigger)
        .pass_all()
        .target_object(fox)
        .pass_all()
        .pass_all()
        .cast("Test Sleep End")
        .target(NAME)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    s
}
fn chose(s: &mut Script, card: ObjectId) {
    s.pick("manifest", |_, o| *o == OptionDesc::Card { card });
}
fn verify_view(s: &Script, actor: PlayerId, cards: [ObjectId; 2]) {
    assert_eq!((s.who(), s.kind()), (actor, ChoiceKind::ChooseCards));
    for p in [A, B, C] {
        let v = player_view(&s.st, p);
        assert!(v.public_choices.is_empty());
        assert_eq!(v.decision.is_some(), p == actor);
        if p == actor {
            assert_eq!(v.revealed.iter().map(|c| c.id).collect::<Vec<_>>(), cards);
        } else {
            assert!(v.revealed.is_empty());
        }
    }
    let v = seat_view(&s.st, Seat::Spectator);
    assert!(v.public_choices.is_empty() && v.revealed.is_empty() && v.decision.is_none());
}
fn manifested(s: &Script) -> Vec<PlayerId> {
    s.events
        .iter()
        .filter_map(|e| {
            if let Event::ManifestedDread { player } = e {
                Some(*player)
            } else {
                None
            }
        })
        .collect()
}
#[test]
fn multiple_owners_choose_privately_before_any_face_down_entry() {
    let mut sc = scene();
    let b = sc.card(B, Library, "Test Quiet Fox");
    let other_b = sc.card(B, Library, "Forest");
    let other_c = sc.card(C, Library, "Island");
    let c = sc.card(C, Library, "Test Quiet Bear");
    let mut spectator = EventView::new(&sc.st, Seat::Spectator);
    let mut s = take_two(sc, C);
    verify_view(&s, B, [other_b, b]);
    chose(&mut s, b);
    assert!(s.st.still_there(b) && s.st.still_there(other_b));
    assert!(manifested(&s).is_empty());
    verify_view(&s, C, [c, other_c]);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        chose(g, c);
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|id| g.st.object(**id).face_down == Some(FaceDown::Manifest))
                .count(),
            2
        );
        assert!(g.find(B, Graveyard, "Forest").is_some());
        assert!(g.find(C, Graveyard, "Island").is_some());
        assert_eq!(manifested(g), [B, C]);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
    let movement = |id| {
        s.events
            .iter()
            .position(|e| matches!(e,Event::ZoneChange{old,..} if *old==id))
            .unwrap()
    };
    assert!(movement(b).max(movement(c)) < movement(other_b).min(movement(other_c)));
    let public = spectator.redact(&s.events);
    for &id in &s.st.zones.battlefield {
        if s.st.object(id).face_down.is_some() {
            assert!(public.iter().any(|e|matches!(e,Event::Identified{object,card,..} if *object==id&&*card==CardDefId::FACE_DOWN)));
        }
    }
}
#[test]
fn two_cards_with_one_owner_grant_only_one_manifest() {
    let mut sc = scene();
    let a = sc.card(B, Library, "Forest");
    let b = sc.card(B, Library, "Island");
    let mut s = take_two(sc, B);
    verify_view(&s, B, [b, a]);
    chose(&mut s, b);
    assert_eq!(manifested(&s), [B]);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn one_and_zero_cards_do_not_prevent_either_player_finishing() {
    let mut sc = scene();
    let forest = sc.card(C, Library, "Forest");
    let instance = sc.st.object(forest).card_instance;
    let s = take_two(sc, C);
    assert_eq!(manifested(&s), [B, C]);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let id = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|id| s.st.object(**id).card_instance == instance)
        .unwrap();
    assert_eq!(s.st.object(id).face_down, Some(FaceDown::Manifest));
}
#[test]
fn no_choice_or_an_early_departure_has_no_exiled_owner_at_resolution() {
    for take in [true, false] {
        let mut sc = scene();
        sc.library(B, "Forest", 2);
        let fox = sc.card(B, Battlefield, "Test Quiet Fox");
        sc.card(B, Battlefield, "Test Quiet Bear");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all();
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("up to one target")
                && text.contains("exiled card's owner manifests dread"),
            "{text}"
        );
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(fox)
            }]
        );
        if take {
            s.target_object(fox);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.cast("Test Sleep End")
            .target(NAME)
            .pass_all()
            .pass_all()
            .pass_all();
        assert!(manifested(&s).is_empty());
        assert_eq!(s.find(B, Exile, "Test Quiet Fox").is_some(), take);
    }
}
#[test]
fn the_owner_does_not_manifest_after_the_commander_leaves_exile() {
    let mut sc = scene();
    sc.library(B, "Forest", 2);
    let fox = sc.commander(B, Battlefield, "Test Quiet Fox");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_object(fox).pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::CommanderToCommandZone, B));
    s.pick("move to command zone", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(B, Command, "Test Quiet Fox").is_some());
    s.cast("Test Sleep End").target(NAME).pass_all().pass_all();
    assert!(manifested(&s).is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn keep_mismatched_links_and_other_manifest_receivers_blocked() {
    for bad in [
        CAGE.replace("RememberChanged$ True", "RememberChanged$ False"),
        CAGE.replace("RememberedOwner", "Opponent"),
        CAGE.replace("TargetMax$ 1", "TargetMax$ 2"),
        CAGE.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        CAGE.replace("ManifestDread |", "ManifestDread | Amount$ 2 |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
