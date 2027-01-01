//! D-1117. A literal exclusion and a requirement on pairs of names.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const OWL: &str = "Test Dawn, Bell Owl";
const HAWK: &str = "Test Dawn Hawk";
const SCOUT: &str = "Test Dawn Scout";
const SEARCH:&str="Name:Test Dawn, Bell Owl
ManaCost:0
Types:Creature Bird
PT:1/3
T:Mode$ ChangesZone | ValidCard$ Card.Self+wasCastByYou | Destination$ Battlefield | Execute$ Find | TriggerDescription$ Text.
SVar:Find:DB$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Bird.!namedTest_Dawn;_Bell_Owl | ChangeNum$ 2 | DifferentNames$ True
Oracle:When this creature enters, if you cast it, search your library for up to two Bird cards not named Test Dawn, Bell Owl with different names, reveal them, put them into your hand, then shuffle.";
const CARD: &str = "Name:Test Dawn Hawk\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nOracle:";
const PET: &str = "Name:Test Dawn Scout\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const MASK: &str = "Name:Test Silver Glass\nManaCost:0\nTypes:Creature Illusion\nPT:2/2\nK:ETBReplacement:Copy:Pick:Optional\nSVar:Pick:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Silver Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Silver Lamp\nManaCost:1\nTypes:Artifact\nT:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.!namedTest_Dawn_Hawk | TriggerZones$ Battlefield | Execute$ Grant | TriggerDescription$ Text.\nSVar:Grant:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const COUNT: &str = "Name:Test Silver Census\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$Valid Creature.YouCtrl+!namedTest_Dawn_Hawk\nOracle:Text.";
fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![SEARCH, CARD, PET, MASK, KILL, WATCH, COUNT];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        1117,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn same_named_copies_are_absent_and_the_chosen_pair_must_have_different_names() {
    let mut sc = scene(&[]);
    let source = sc.card(A, Hand, OWL);
    let ids = sc.cards(
        A,
        Library,
        &[OWL, OWL, HAWK, HAWK, SCOUT, "Test Silver Glass"],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("not named Test Dawn, Bell Owl") && text.contains("different names"),
        "{text}"
    );
    s.cast(OWL).pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.options().len(), 3);
    for &id in &ids[2..5] {
        assert!(s.options().contains(&OptionDesc::Card { card: id }));
    }
    s.pick("hawk", |_, o| *o == OptionDesc::Card { card: ids[2] });
    assert_eq!(s.options(), [OptionDesc::Card { card: ids[4] }]);
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(player_view(&s.st, B).revealed.is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        for name in [HAWK, SCOUT] {
            assert!(g.find(A, Hand, name).is_some());
        }
        assert_eq!(
            g.count(|e| matches!(e,Event::Revealed{cards,..} if cards.len()==2)),
            1
        );
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn finding_no_cards_still_shuffles() {
    let mut sc = scene(&[]);
    sc.card(A, Hand, OWL);
    sc.card(A, Library, OWL);
    let mut s = Script::new(sc.build());
    s.cast(OWL).pass_all().pass_all();
    assert!(s.options().is_empty());
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert!(s.st.zones.hands[A.index()].is_empty());
}
#[test]
fn both_the_live_count_and_the_death_trigger_use_the_copied_name() {
    for model in [HAWK, SCOUT] {
        let mut sc = scene(&[]);
        let original = sc.card(B, Battlefield, model);
        sc.card(A, Battlefield, "Test Silver Lamp");
        sc.cards(
            A,
            Hand,
            &[
                "Test Silver Glass",
                "Test Silver Storm",
                "Test Silver Census",
            ],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Silver Glass")
            .pass_all()
            .pick("copy", |_, o| *o == OptionDesc::Card { card: original });
        let copy = s.find(A, Battlefield, "Test Silver Glass").unwrap();
        assert_eq!(chars(&s.st, copy).name, model);
        s.cast("Test Silver Census").pass_all();
        assert_eq!(s.st.player(A).life, if model == HAWK { 40 } else { 41 });
        s.cast("Test Silver Storm").target_object(copy).pass_all();
        assert!(s.find(A, Graveyard, "Test Silver Glass").is_some());
        assert_eq!(s.st.stack.len(), usize::from(model == SCOUT));
        if model == SCOUT {
            s.pass_all();
            assert_eq!(s.st.player(A).life, 44);
        }
    }
}
#[test]
fn this_turns_history_uses_the_name_as_the_creature_died() {
    let spell = COUNT
        .replace("Test Silver Census", "Test Silver Record")
        .replace(
            "Valid Creature.YouCtrl+",
            "ThisTurnEntered_Graveyard_from_Battlefield_Creature.",
        );
    for model in [HAWK, SCOUT] {
        let mut sc = scene(&[&spell]);
        let original = sc.card(B, Battlefield, model);
        sc.cards(
            A,
            Hand,
            &[
                "Test Silver Glass",
                "Test Silver Storm",
                "Test Silver Record",
            ],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Silver Glass")
            .pass_all()
            .pick("copy", |_, o| *o == OptionDesc::Card { card: original });
        let copy = s.find(A, Battlefield, "Test Silver Glass").unwrap();
        s.cast("Test Silver Storm").target_object(copy).pass_all();
        s.cast("Test Silver Record").pass_all();
        assert_eq!(s.st.player(A).life, if model == HAWK { 40 } else { 41 });
    }
}
#[test]
fn the_old_selector_wire_shape_omits_the_exclusion() {
    let plain = card_model::Selector::default();
    let json = serde_json::to_string(&plain).unwrap();
    assert!(!json.contains("not_name"));
    assert_eq!(
        serde_json::from_str::<card_model::Selector>(&json).unwrap(),
        plain
    );
}
#[test]
fn either_name_of_a_split_card_can_be_excluded() {
    const SPLIT: &str = "Name:Test Dawn Mist\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\nName:Test Dusk Fog\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
    for name in ["Test Dawn Mist", "Test Dusk Fog", "Test Dawn"] {
        let count = COUNT
            .replace("Test Silver Census", "Test Dusk Census")
            .replace(
                "Valid Creature.YouCtrl+!namedTest_Dawn_Hawk",
                &format!("ValidGraveyard Card.!named{name}"),
            );
        let mut sc = scene(&[SPLIT, &count]);
        sc.card(A, Graveyard, "Test Dawn Mist // Test Dusk Fog");
        sc.card(A, Hand, "Test Dusk Census");
        let mut s = Script::new(sc.build());
        s.cast("Test Dusk Census").pass_all();
        assert_eq!(
            s.st.player(A).life,
            if name == "Test Dawn" { 41 } else { 40 }
        );
    }
}
#[test]
fn invalid_repeated_or_compound_tests_stay_blocked() {
    for name in [
        "!named",
        "!namedCARDNAME",
        "!namedNICKNAME",
        "!namedA+namedB",
        "namedB+!namedA",
        "!namedA+!namedB",
        "Other+!namedA",
        "!namedA+Other",
    ] {
        assert!(
            !forge_test_blockers(&COUNT.replace("!namedTest_Dawn_Hawk", name)).is_empty(),
            "{name}"
        );
    }
}
