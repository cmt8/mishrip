//! D-1232. Invented scripts. See docs/rules-notes/d1232-creature-aura-return.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WEAVE: &str = "Name:Test Spring Weave\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZone | Defined$ ValidGraveyard Aura.YouOwn | Origin$ Graveyard | Destination$ Battlefield | AttachedTo$ Creature | SpellDescription$ Text.\nOracle:Text.";
const THREAD: &str =
    "Name:Test Green Thread\nManaCost:G\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const STRING: &str = "Name:Test Green String\nManaCost:G\nTypes:Enchantment Aura\nK:Enchant:Permanent:permanent\nOracle:Text.";
const LOOP: &str = "Name:Test Green Loop\nManaCost:G\nTypes:Enchantment Aura\nK:Enchant:Creature.YouCtrl:creature you control\nOracle:Text.";
const SOIL: &str =
    "Name:Test Green Soil\nManaCost:G\nTypes:Enchantment Aura\nK:Enchant:Land\nOracle:Text.";
const MARK: &str =
    "Name:Test Green Mark\nManaCost:G\nTypes:Enchantment Aura\nK:Enchant:Player\nOracle:Text.";
const BIRD: &str =
    "Name:Test Hidden Bird\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nK:Shroud\nOracle:Text.";
const CAT: &str = "Name:Test Protected Cat\nManaCost:W\nTypes:Creature Cat\nPT:1/2\nK:Protection from green\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WEAVE, THREAD, STRING, LOOP, SOIL, MARK, BIRD, CAT], &[]),
        1232,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Spring Weave");
    sc.card(A, Battlefield, "Island");
    sc.card(A, Battlefield, "Test Protected Cat");
    sc.cards(
        A,
        Graveyard,
        &[
            "Test Green String",
            "Test Green Thread",
            "Test Green Soil",
            "Test Green Mark",
            "Test Green Loop",
            "Test Hidden Bird",
        ],
    );
    sc.card(B, Graveyard, "Test Green String");
    sc
}

#[test]
fn all_choices_precede_the_batch_and_shroud_does_not_prevent_attachment() {
    let mut sc = setup();
    let ours = sc.card(A, Battlefield, "Test Hidden Bird");
    let theirs = sc.card(B, Battlefield, "Test Hidden Bird");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Spring Weave").unwrap())).join(" ");
    assert!(
        text.contains("all Aura cards from your graveyard")
            && text.contains("enchanting creatures"),
        "{text}"
    );
    s.cast("Test Spring Weave").pass_all();
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::AuraHost));
    assert_eq!(s.options().len(), 2);
    assert!(s.options().contains(&OptionDesc::Card { card: ours }));
    s.pick("choose", |_, o| *o == OptionDesc::Card { card: theirs });
    assert_eq!(s.kind(), ChoiceKind::AuraHost);
    assert_eq!(s.options().len(), 2);
    for name in ["Test Green String", "Test Green Thread", "Test Green Loop"] {
        assert!(s.find(A, Graveyard, name).is_some());
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let n = s.events.len();
    for game in [&mut s, &mut saved] {
        game.pick("choose", |_, o| *o == OptionDesc::Card { card: theirs });
        assert_eq!(game.kind(), ChoiceKind::Priority);
        for (name, host) in [
            ("Test Green String", theirs),
            ("Test Green Thread", theirs),
            ("Test Green Loop", ours),
        ] {
            let id = game.find(A, Battlefield, name).unwrap();
            assert_eq!(game.st.object(id).attached_to, Some(host));
        }
        for name in ["Test Green Soil", "Test Green Mark", "Test Hidden Bird"] {
            assert!(game.find(A, Graveyard, name).is_some());
        }
        assert!(game.find(B, Graveyard, "Test Green String").is_some());
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn no_legal_creature_leaves_even_an_enchant_permanent_aura_in_the_graveyard() {
    let mut s = Script::new(setup().build());
    s.cast("Test Spring Weave").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    for name in [
        "Test Green String",
        "Test Green Thread",
        "Test Green Soil",
        "Test Green Mark",
        "Test Green Loop",
    ] {
        assert!(s.find(A, Graveyard, name).is_some());
    }
}

#[test]
fn a_single_opposing_host_is_automatic_only_for_legal_auras() {
    let mut sc = setup();
    let theirs = sc.card(B, Battlefield, "Test Hidden Bird");
    let mut s = Script::new(sc.build());
    s.cast("Test Spring Weave").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    for name in ["Test Green String", "Test Green Thread"] {
        let id = s.find(A, Battlefield, name).unwrap();
        assert_eq!(s.st.object(id).attached_to, Some(theirs));
    }
    assert!(s.find(A, Graveyard, "Test Green Loop").is_some());
}

#[test]
fn narrower_filters_and_other_moves_need_their_own_implementation() {
    for invalid in [
        WEAVE.replace("Aura.YouOwn", "Aura"),
        WEAVE.replace("AttachedTo$ Creature", "AttachedTo$ Creature.YouCtrl"),
        WEAVE.replace("AttachedTo$ Creature", "AttachedTo$ Player"),
        WEAVE.replace("Origin$ Graveyard", "Origin$ Exile"),
        WEAVE.replace("Destination$ Battlefield", "Destination$ Hand"),
        WEAVE.replace(
            "AttachedTo$ Creature",
            "AttachedTo$ Creature | ValidTgts$ Creature",
        ),
        WEAVE.replace(
            "AttachedTo$ Creature",
            "AttachedTo$ Creature | Tapped$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
