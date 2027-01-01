//! D-279. Invented cards. See docs/rules-notes/d279-counter-destinations.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HEAL: &str = "Name:Test Calm Glade\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const FOLLOW: &str =
    " | SubAbility$ Follow | SpellDescription$ Text.\nSVar:Follow:DB$ Draw | NumCards$ 1";
const CLEAR: &str = "Name:Test Open Gate\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn denial(destination: &str, tail: &str) -> String {
    format!(
        "Name:Test Misdirect Wind\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | Destination$ {destination}{tail}\nOracle:Text."
    )
}

fn scene(heal: &str, counter: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[heal, counter, CLEAR], &[]),
        279,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(B, Zone::Hand, "Test Misdirect Wind");
    sc
}

#[test]
fn each_destination_replaces_one_move_to_the_owners_graveyard() {
    for (destination, zone) in [
        ("Exile", Zone::Exile),
        ("Hand", Zone::Hand),
        ("TopOfLibrary", Zone::Library),
        ("BottomOfLibrary", Zone::Library),
        ("Graveyard", Zone::Graveyard),
    ] {
        let mut sc = scene(HEAL, &denial(destination, FOLLOW));
        sc.card(A, Zone::Hand, "Test Calm Glade");
        let mut s = Script::new(sc.build());
        s.cast("Test Calm Glade");
        let spell = s.st.stack[0].id;
        s.pass().cast("Test Misdirect Wind").target_object(spell);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(s.st.player(A).life, 20);
        assert!(s.st.stack.is_empty());
        assert_eq!(
            s.count(|e| matches!(e,Event::Countered{object} if *object==spell)),
            1
        );
        assert_eq!(s.count(|e|matches!(e,Event::ZoneChange{old,from:Zone::Stack,to,..} if *old==spell && *to==zone)),1);
        let id = s.find(A, zone, "Test Calm Glade").unwrap();
        assert_ne!(spell, id);
        if zone == Zone::Library {
            let library = &s.st.zones.libraries[0];
            assert_eq!(
                if destination == "TopOfLibrary" {
                    library.last()
                } else {
                    library.first()
                },
                Some(&id)
            );
        }
        assert_eq!(s.st.zones.hands[1].len(), 1);
    }
}

#[test]
fn legal_uncounterable_target_stays_put_and_the_caster_still_draws() {
    let protected=HEAL.replace("Oracle:","R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nOracle:");
    let mut sc = scene(&protected, &denial("Hand", FOLLOW));
    sc.card(A, Zone::Hand, "Test Calm Glade");
    let mut s = Script::new(sc.build());
    s.cast("Test Calm Glade")
        .pass()
        .cast("Test Misdirect Wind")
        .target("Test Calm Glade")
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
    assert_eq!(s.st.zones.hands[1].len(), 1);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 23);
}

#[test]
fn no_legal_target_means_no_draw() {
    let mut sc = scene(HEAL, &denial("Hand", FOLLOW));
    sc.cards(A, Zone::Hand, &["Test Calm Glade", "Test Open Gate"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Calm Glade")
        .pass()
        .cast("Test Misdirect Wind")
        .target("Test Calm Glade")
        .pass()
        .cast("Test Open Gate")
        .target("Test Calm Glade")
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 1);
    assert!(s.st.zones.hands[1].is_empty());
    assert!(s.find(A, Zone::Graveyard, "Test Calm Glade").is_some());
}

#[test]
fn flashback_can_still_replace_the_return_to_hand() {
    let flash = HEAL.replace("Oracle:", "K:Flashback:G\nOracle:");
    let mut sc = scene(&flash, &denial("Hand", FOLLOW));
    sc.card(A, Zone::Graveyard, "Test Calm Glade");
    sc.card(A, Zone::Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Calm Glade")
        .pay()
        .pass()
        .cast("Test Misdirect Wind")
        .target("Test Calm Glade")
        .pass_all();
    assert!(s.find(A, Zone::Exile, "Test Calm Glade").is_some());
    assert!(s.st.zones.hands[0].is_empty());
    assert_eq!(s.st.zones.hands[1].len(), 1);
}

#[test]
fn only_an_unpaid_cost_counters_and_exiles() {
    for paid in [false, true] {
        let mut sc = scene(
            HEAL,
            &denial("Exile", " | UnlessCost$ 2 | SpellDescription$ Text."),
        );
        sc.card(A, Zone::Hand, "Test Calm Glade");
        sc.cards(A, Zone::Battlefield, &["Forest", "Forest"]);
        let mut s = Script::new(sc.build());
        let card = s.find(B, Zone::Hand, "Test Misdirect Wind").unwrap();
        let text = &rules_text(s.st.card_def(card))[0];
        assert!(
            text.contains("target spell unless")
                && text.contains("{2}. If that spell is countered this way"),
            "{text}"
        );
        s.cast("Test Calm Glade")
            .pass()
            .cast("Test Misdirect Wind")
            .target("Test Calm Glade")
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        assert_eq!(s.who(), A);
        if paid {
            s.pick("pay", |_, o| matches!(o, OptionDesc::Accept))
                .pay()
                .pass_all();
            assert_eq!(s.st.player(A).life, 23);
            assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
        } else {
            s.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
            assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 1);
        }
        assert_eq!(s.find(A, Zone::Exile, "Test Calm Glade").is_some(), !paid);
    }
}

#[test]
fn unsupported_destinations_choices_and_ability_targets_are_rejected() {
    for d in [
        "Battlefield",
        "Somewhere",
        "Hand | DestinationChoice$ Hand,Exile",
    ] {
        assert!(!forge_test_blockers(&denial(d, " | SpellDescription$ Text.")).is_empty());
    }
    let ability = denial("Hand", " | SpellDescription$ Text.")
        .replace("TargetType$ Spell", "TargetType$ Activated");
    assert!(!forge_test_blockers(&ability).is_empty());
}
