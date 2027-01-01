//! D-1720. Public hands follow the rule and the current controller.
mod knowledge;
use card_model::{PlayerRule, describe::rules_text};
use engine_core::{
    Event, GameConfig, PlayerId,
    client::{EventView, Seat},
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Glass Pool";
const OPEN:&str="Name:Test Glass Pool
ManaCost:0
Types:Enchantment
S:Mode$ Continuous | AffectedZone$ Hand | Affected$ Card.OppOwn | MayLookAt$ Player | Description$ Text.
Oracle:Text.";
const GIFT: &str = "Name:Test Rain
ManaCost:0
Types:Instant
A:SP$ Draw | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.
Oracle:Text.";
const TAKE: &str = "Name:Test Claim
ManaCost:0
Types:Instant
A:SP$ GainControl | ValidTgts$ Enchantment | SpellDescription$ Text.
Oracle:Text.";
const BREAK: &str = "Name:Test Shatter
ManaCost:0
Types:Instant
A:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.
Oracle:Text.";
fn scene(raw: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[raw, GIFT, TAKE, BREAK], &[]),
        1720,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 6);
        sc.card(p, Hand, "Forest");
    }
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            NAME,
            "Test Rain",
            "Test Rain",
            "Test Shatter",
            "Test Shatter",
        ],
    );
    sc.card(B, Hand, "Test Claim");
    Script::new(sc.build())
}
fn public(s: &Script, owners: &[PlayerId]) {
    for seat in
        std::iter::once(Seat::Spectator).chain(s.st.players.iter().map(|p| Seat::Player(p.id)))
    {
        let v = seat_view(&s.st, seat);
        for p in &v.players {
            let shown = owners.contains(&p.id);
            assert_eq!(p.rules.contains(&PlayerRule::HandRevealed), shown);
            assert_eq!(p.hand.is_some(), shown, "{seat:?}: {:?}", p.id);
            if let Some(cards) = &p.hand {
                assert_eq!(cards.len(), p.hand_size);
            }
            assert!(p.library.is_none() && p.library_top.is_none());
        }
    }
}
#[test]
fn hands_open_on_resolution_include_draws_and_close_on_removal() {
    let mut s = scene(OPEN);
    let mut clients = [
        Seat::Spectator,
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
    ]
    .map(|seat| {
        (
            EventView::new(&s.st, seat),
            knowledge::Model::new(&s.st, seat),
        )
    });
    let mut seen = s.events.len();
    let mut audit = |s: &Script, owners: &[PlayerId]| {
        public(s, owners);
        for (events, m) in &mut clients {
            for truth in &s.events[seen..] {
                m.check(truth, &events.redact(std::slice::from_ref(truth)));
            }
            m.check_view(&s.st, &seat_view(&s.st, m.seat));
            assert!(m.unknown().next().is_some());
        }
        seen = s.events.len();
    };
    s.cast(NAME);
    audit(&s, &[]);
    s.pass_all();
    audit(&s, &[B, C]);
    let open = s.find(A, Battlefield, NAME).unwrap();
    assert!(
        rules_text(s.st.card_def(open))
            .join(" ")
            .contains("Your opponents play with their hands revealed")
    );
    s.cast("Test Rain").target_player(B).pass_all();
    audit(&s, &[B, C]);
    let card = s.find(B, Hand, "Island").unwrap();
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::Revealed{player:B,cards} if cards.contains(&card)))
    );
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    public(&loaded, &[B, C]);
    let mut spectator = EventView::new(&loaded.st, Seat::Spectator);
    for g in [&mut s, &mut loaded] {
        g.cast("Test Shatter").target_object(open).pass_all();
        public(g, &[]);
        g.cast("Test Rain").target_player(C).pass_all();
    }
    audit(&s, &[]);
    let told = spectator.redact(&loaded.events);
    assert!(
        told.iter()
            .any(|e| matches!(e,Event::NoLongerRevealed{cards} if cards.contains(&card)))
    );
    assert!(
        !told
            .iter()
            .any(|e| matches!(e, Event::Identified { owner: C, .. }))
    );
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn control_change_switches_hands_without_hiding_a_shared_opponent() {
    let mut s = scene(OPEN);
    s.cast(NAME).pass_all();
    let open = s.find(A, Battlefield, NAME).unwrap();
    let was = s.find(B, Hand, "Forest").unwrap();
    let now = s.find(A, Hand, "Forest").unwrap();
    let shared = s.find(C, Hand, "Forest").unwrap();
    let start = s.events.len();
    s.pass().cast("Test Claim").target_object(open).pass_all();
    public(&s, &[A, C]);
    let events = &s.events[start..];
    assert!(
        events
            .iter()
            .any(|e| matches!(e,Event::Revealed{player:A,cards} if cards.contains(&now)))
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e,Event::NoLongerRevealed{cards} if cards.contains(&was)))
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e,Event::NoLongerRevealed{cards} if cards.contains(&shared)))
    );
}
#[test]
fn two_rules_reveal_once_and_other_ownership_scopes_are_exact() {
    for (script, owners) in [
        (OPEN.to_string(), vec![B, C]),
        (OPEN.replace("Card.OppOwn", "Card.YouOwn"), vec![A]),
        (OPEN.replace("Affected$ Card.OppOwn | ", ""), vec![A, B, C]),
    ] {
        let mut s = scene(&script);
        s.cast(NAME).pass_all();
        let open = s.find(A, Battlefield, NAME).unwrap();
        let before = s.events.len();
        s.cast(NAME)
            .pass_all()
            .cast("Test Shatter")
            .target_object(open)
            .pass_all();
        public(&s, &owners);
        assert!(
            !s.events[before..]
                .iter()
                .any(|e| matches!(e, Event::NoLongerRevealed { .. } | Event::Revealed { .. }))
        );
    }
}
#[test]
fn unsupported_viewers_conditions_and_filters_do_not_reveal_extra_information() {
    for bad in [
        OPEN.replace("Card.OppOwn", "Card.IsRemembered"),
        OPEN.replace("Player |", "You |"),
        OPEN.replace("Player |", "Player | MayPlay$ True |"),
        OPEN.replace("Hand |", "Hand | EffectZone$ Command |"),
        OPEN.replace("Hand |", "Hand | IsPresent$ Creature |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn returning_source_and_an_opponents_permanent_together_does_not_expose_the_new_object() {
    let tide = "Name:Test Tide\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZoneAll | Origin$ Battlefield | Destination$ Hand | ChangeType$ Permanent.nonLand | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[tide, OPEN, OPEN_ANIMAL], &[]),
        1720,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(B, Battlefield, "Test Water Mole");
    sc.card(A, Battlefield, NAME);
    sc.card(B, Hand, "Forest");
    sc.card(A, Hand, "Test Tide");
    let mut s = Script::new(sc.build());
    public(&s, &[B]);
    let mut stream = EventView::new(&s.st, Seat::Spectator);
    s.cast("Test Tide").pass_all();
    let new = s.find(B, Hand, "Test Water Mole").unwrap();
    public(&s, &[]);
    assert!(
        !stream
            .redact(&s.events)
            .iter()
            .any(|e| engine_core::client::object_ids(e).contains(&new))
    );
}
const OPEN_ANIMAL: &str = "Name:Test Water Mole\nManaCost:2\nTypes:Creature Mole\nPT:2/2\nOracle:";

#[test]
fn miracle_keeps_one_card_public_until_the_trigger_leaves() {
    let special = "Name:Test Quiet Snow\nManaCost:7 W\nTypes:Sorcery\nK:Miracle:W\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[special, GIFT, OPEN, BREAK], &[]),
        1720,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(B, Library, "Test Quiet Snow");
    let open = sc.card(A, Battlefield, NAME);
    sc.card(B, Hand, "Forest");
    sc.cards(A, Hand, &["Test Rain", "Test Shatter"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Rain").target_player(B).pass_all();
    let special = s.find(B, Hand, "Test Quiet Snow").unwrap();
    s.pick("miracle", |_, o| {
        *o == engine_core::OptionDesc::Card { card: special }
    });
    s.cast("Test Shatter").target_object(open).pass_all();
    public(&s, &[]);
    let view = seat_view(&s.st, Seat::Spectator);
    assert_eq!(
        view.revealed.iter().map(|o| o.id).collect::<Vec<_>>(),
        vec![special]
    );
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e,Event::NoLongerRevealed{cards} if cards.contains(&special)))
    );
    s.pass_all();
    assert!(seat_view(&s.st, Seat::Spectator).revealed.is_empty());
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e,Event::NoLongerRevealed{cards} if cards.contains(&special)))
    );
}
