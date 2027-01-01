//! D-2272. The attacking creature supplies both values even after backup.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ridge Guide";
const GUIDE:&str="Name:Test Ridge Guide
ManaCost:0
Types:Creature Scout
PT:4/4
K:Backup:2:Share
SVar:Share:DB$ Animate | Triggers$ Look
SVar:Look:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Search | TriggerDescription$ Text.
SVar:Search:DB$ Dig | DigNum$ X | ChangeNum$ 1 | Optional$ True | ChangeValid$ Permanent.cmcLEX | DestinationZone$ Battlefield | DestinationZone2$ Library | LibraryPosition$ -1 | RestRandomOrder$ True
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Search | TriggerDescription$ Text.
SVar:X:TriggeredAttacker$CardPower
Oracle:Look at cards of your library. Put the rest on the bottom in a random order.";
const PUP: &str = "Name:Test Ridge Pup\nManaCost:1\nTypes:Creature Dog\nPT:1/4\nOracle:";
const GEM: &str = "Name:Test Ridge Gem\nManaCost:3\nTypes:Artifact\nOracle:";
const PEAK: &str = "Name:Test Ridge Peak\nManaCost:6\nTypes:Artifact\nOracle:";
const STAR: &str = "Name:Test Ridge Star\nManaCost:7\nTypes:Artifact\nOracle:";
const KILL: &str = "Name:Test Ridge End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const PUMP: &str = "Name:Test Ridge Leap\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +2 | SpellDescription$ Text.\nOracle:Text.";
const SHRINK: &str = "Name:Test Ridge Fog\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ -5 | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, PUP, GEM, PEAK, STAR, KILL, PUMP, SHRINK], &[]),
        2272,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 8);
    sc.cards(
        A,
        Hand,
        &["Test Ridge Leap", "Test Ridge End", "Test Ridge Fog"],
    );
    sc
}
fn attack(s: &mut Script, id: ObjectId) {
    s.pass_all().pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn cr_608_2h_both_values_use_current_or_last_known_power_and_reload_before_choosing() {
    for leaves in [false, true] {
        let mut sc = setup();
        let guide = sc.card(A, Battlefield, NAME);
        let below = sc.card(A, Library, "Forest");
        let seen = sc.cards(
            A,
            Library,
            &[
                "Test Ridge Peak",
                "Forest",
                "Test Ridge Star",
                "Test Ridge Leap",
                "Test Ridge Gem",
                "Test Ridge End",
            ],
        );
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(guide)).join(" ");
        assert!(
            text.contains("power") && text.contains("mana value"),
            "{text}"
        );
        attack(&mut s, guide);
        s.cast("Test Ridge Leap")
            .target_object(guide)
            .pay()
            .pass_all();
        if leaves {
            s.cast("Test Ridge End")
                .target_object(guide)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 3);
        for card in [seen[0], seen[1], seen[4]] {
            assert!(s.options().contains(&OptionDesc::Card { card }));
        }
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut replay] {
            game.pick("at the limit", |_, o| {
                *o == OptionDesc::Card { card: seen[0] }
            });
            assert!(game.find(A, Battlefield, "Test Ridge Peak").is_some());
            let remaining = game.st.zones.list(Library, A);
            assert_eq!(remaining.len(), 6);
            assert_eq!(remaining.last(), Some(&below));
            assert!(remaining[..5].iter().all(|card| seen[1..].contains(card)));
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn cr_702_165a_recipient_granted_the_ability_uses_its_own_power_even_with_a_short_library() {
    let mut sc = setup();
    let pup = sc.card(A, Battlefield, "Test Ridge Pup");
    sc.card(A, Hand, NAME);
    let gem = sc.card(A, Library, "Test Ridge Gem");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_object(pup).pass_all();
    s.cast("Test Ridge End").target(NAME).pay().pass_all();
    attack(&mut s, pup);
    s.pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: gem }]);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Battlefield, "Test Ridge Gem").is_some());
}
#[test]
fn cr_401_2_matching_cards_and_declines_are_private_and_the_limit_uses_the_recipient() {
    let mut public = Vec::new();
    for top in ["Test Ridge Gem", "Test Ridge Star"] {
        let mut sc = setup();
        let pup = sc.card(A, Battlefield, "Test Ridge Pup");
        sc.card(A, Hand, NAME);
        let below = sc.card(A, Library, "Forest");
        sc.cards(A, Library, &["Test Ridge Star", "Test Ridge End", top]);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast(NAME).pass_all().target_object(pup).pass_all();
        attack(&mut s, pup);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), usize::from(top == "Test Ridge Gem"));
        let opponent = player_view(&s.st, B);
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.st.zones.list(Library, A).last(), Some(&below));
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        public.push((
            opponent,
            EventView::new(&start, Seat::Spectator).redact(&s.events),
        ));
    }
    assert_eq!(public[0], public[1]);
}
#[test]
fn cr_107_1b_negative_power_looks_at_nothing() {
    let mut sc = setup();
    let guide = sc.card(A, Battlefield, NAME);
    let cards = sc.cards(A, Library, &["Test Ridge Gem", "Forest"]);
    let mut s = Script::new(sc.build());
    attack(&mut s, guide);
    s.cast("Test Ridge Fog")
        .target_object(guide)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.zones.list(Library, A), &cards);
}

#[test]
fn reject_other_triggers_unrelated_looks_and_unbound_mana_values() {
    for (from, to) in [
        ("DigNum$ X", "DigNum$ 3"),
        ("ChangeNum$ 1", "ChangeNum$ 2"),
        ("Card.Self", "Creature.YouCtrl"),
        ("DestinationZone$ Battlefield", "DestinationZone$ Hand"),
        ("Optional$ True", "Optional$ False"),
        ("RestRandomOrder$ True", "RestRandomOrder$ False"),
    ] {
        assert!(
            !forge_test_blockers(&GUIDE.replace(from, to)).is_empty(),
            "{from}"
        );
    }
    let death = GUIDE
        .replace(
            "Mode$ Attacks",
            "Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard",
        )
        .replace("TriggeredAttacker", "TriggeredCard");
    assert!(!forge_test_blockers(&death).is_empty());
}
