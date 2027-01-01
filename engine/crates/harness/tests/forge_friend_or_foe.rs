//! D-2331. See docs/rules-notes/d2331-friend-or-foe.md.
use ai::HeuristicAgent;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);

const LAND:&str="Name:Test Invitation
ManaCost:0
Types:Sorcery
A:SP$ AssignGroup | Defined$ Player | Choices$ Find,Break | SpellDescription$ Text.
SVar:Find:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | DefinedPlayer$ Remembered | ChangeType$ Land | ChangeNum$ 1 | Tapped$ True
SVar:Break:DB$ Sacrifice | Defined$ Remembered | SacValid$ Artifact,Enchantment
Oracle:Text.";
const RECOVER:&str="Name:Test Reunion
ManaCost:0
Types:Sorcery
A:SP$ AssignGroup | Defined$ Player | Choices$ Find,Break | SpellDescription$ Text.
SVar:Find:DB$ ChangeZone | DefinedPlayer$ Remembered | ChangeType$ Creature | Hidden$ True | Mandatory$ True | Origin$ Graveyard | Destination$ Hand
SVar:Break:DB$ Sacrifice | Defined$ Remembered | SacValid$ Creature
Oracle:Text.";
const RIDGE: &str = "Name:Test Ridge\nManaCost:no cost\nTypes:Land\nOracle:Text.";
const BELL:&str="Name:Test Bell
ManaCost:1
Types:Artifact
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.
SVar:Gain:DB$ GainLife | LifeAmount$ 1
Oracle:Text.";
const RUNE: &str = "Name:Test Rune\nManaCost:1\nTypes:Enchantment\nOracle:Text.";
const BIRD: &str = "Name:Test Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:Text.";
const FOX: &str = "Name:Test Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[LAND, RECOVER, RIDGE, BELL, RUNE, BIRD, FOX], &[]),
        2331,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 6);
        sc.card(p, Library, "Test Ridge");
    }
    sc
}
fn begin(mut sc: Scenario, name: &str) -> Script {
    sc.card(A, Hand, name);
    let mut s = Script::new(sc.build());
    s.cast(name).pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseFriends));
    assert_eq!(
        s.options(),
        [A, B, C, D].map(|player| OptionDesc::Player { player })
    );
    s
}

fn pick(s: &mut Script, id: ObjectId) {
    s.pick("pick a card", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn friends_search_privately_and_shuffle_before_public_sacrifices() {
    let mut sc = scene();
    let bell = sc.card(A, Battlefield, "Test Bell");
    let rune = sc.card(C, Battlefield, "Test Rune");
    sc.card(A, Battlefield, "Test Rune");
    sc.card(C, Battlefield, "Test Bird");
    let mut s = begin(sc, "Test Invitation");
    let view = player_view(&s.st, A);
    let mut bot = HeuristicAgent::new(2331, s.st.catalog.clone());
    assert_eq!(bot.decide(&view, s.decision()), Response::Pick(vec![0]));
    let mut spectator = EventView::new(&s.st, Seat::Spectator);
    let mark = s.events.len();
    s.respond(Response::Pick(vec![3, 1]));
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::SearchLibrary));
    let land = s.find(B, Library, "Test Ridge").unwrap();
    pick(&mut s, land);
    assert_eq!((s.who(), s.kind()), (D, ChoiceKind::SearchLibrary));
    assert!(s.find(B, Battlefield, "Test Ridge").is_none());
    assert_eq!(s.count(|e| matches!(e, Event::SearchFound { .. })), 0);
    assert!(player_view(&s.st, D).public_choices.is_empty());
    assert!(player_view(&s.st, A).decision.is_none());
    let public = spectator.redact(&s.events[mark..]);
    assert!(public.contains(&Event::FriendsAndFoes {
        player: A,
        friends: vec![B, D],
        foes: vec![A, C]
    }));
    assert!(
        !public
            .iter()
            .any(|e| engine_core::client::object_ids(e).contains(&land))
    );
    let mark = s.events.len();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![]));
        assert!(
            g.st.object(g.find(B, Battlefield, "Test Ridge").unwrap())
                .tapped
        );
        assert!(g.find(D, Battlefield, "Test Ridge").is_none());
        for player in [B, D] {
            assert!(g.events.contains(&Event::Shuffled { player }));
        }
        assert_eq!((g.who(), g.kind()), (A, ChoiceKind::Sacrifice));
        assert_eq!(g.options().len(), 2);
        pick(g, bell);
        assert_eq!((g.who(), g.kind()), (C, ChoiceKind::Sacrifice));
        assert!(g.st.objects.contains_key(&bell));
        assert_eq!(player_view(&g.st, C).public_choices, [(A, vec![bell])]);
        assert_eq!(g.options(), [OptionDesc::Card { card: rune }]);
        pick(g, rune);
        assert!(!g.st.objects.contains_key(&bell));
        assert!(!g.st.objects.contains_key(&rune));
        // The friend action triggered an ability even though the
        // creature's controller later sacrificed the source as a foe.
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 41);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    assert_eq!(&s.events[mark..], replay.events);
}

#[test]
fn public_graveyard_choices_precede_group_returns_and_foe_sacrifices() {
    let mut sc = scene();
    let a = sc.card(A, Graveyard, "Test Bird");
    sc.card(A, Graveyard, "Test Fox");
    sc.card(C, Graveyard, "Test Bird");
    let c = sc.card(C, Graveyard, "Test Fox");
    let b = sc.card(B, Battlefield, "Test Bird");
    let d = sc.card(D, Battlefield, "Test Fox");
    let mut s = begin(sc, "Test Reunion");
    s.respond(Response::Pick(vec![2, 0]));
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ChooseCards));
    pick(&mut s, a);
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::ChooseCards));
    assert_eq!(player_view(&s.st, C).public_choices, [(A, vec![a])]);
    assert!(s.find(A, Hand, "Test Bird").is_none());
    pick(&mut s, c);
    assert!(s.find(A, Hand, "Test Bird").is_some());
    assert!(s.find(C, Hand, "Test Fox").is_some());
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::Sacrifice));
    pick(&mut s, b);
    assert_eq!((s.who(), s.kind()), (D, ChoiceKind::Sacrifice));
    assert_eq!(player_view(&s.st, D).public_choices, [(B, vec![b])]);
    assert!(s.st.objects.contains_key(&b));
    pick(&mut s, d);
    assert!(s.st.stack.is_empty());
    assert!(!s.st.objects.contains_key(&b));
    assert!(!s.st.objects.contains_key(&d));
}

#[test]
fn either_group_may_be_empty() {
    for friends in [false, true] {
        let mut s = begin(scene(), "Test Invitation");
        let indices = if friends { vec![0, 1, 2, 3] } else { vec![] };
        s.respond(Response::Pick(indices));
        if friends {
            for p in [A, B, C, D] {
                assert_eq!((s.who(), s.kind()), (p, ChoiceKind::SearchLibrary));
                s.respond(Response::Pick(vec![]));
            }
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { .. })),
            if friends { 4 } else { 0 }
        );
    }
}

#[test]
fn malformed_or_reversed_assignments_are_rejected() {
    assert!(forge_test_blockers(LAND).is_empty());
    assert!(forge_test_blockers(RECOVER).is_empty());
    for bad in [
        LAND.replace("Defined$ Player", "Defined$ Opponent"),
        LAND.replace("Find,Break", "Break,Find"),
        LAND.replace("Tapped$ True", "Tapped$ False"),
        LAND.replace("DefinedPlayer$ Remembered", "DefinedPlayer$ You"),
        LAND.replace("SacValid$ Artifact,Enchantment", "SacValid$ Artifact"),
        RECOVER.replace("Mandatory$ True", "Mandatory$ False"),
        RECOVER.replace("Origin$ Graveyard", "Origin$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
