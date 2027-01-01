//! D-1570. See docs/rules-notes/d1570-mana-type-threshold.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Response, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Stone Passage";
const WAVE: &str = "Name:Test Stone Passage\nManaCost:3\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Permanent.OppCtrl+cmcEven | TargetMin$ 0 | TargetMax$ Each | TargetsForEachPlayer$ True | SubAbility$ Find | SpellDescription$ Text.\n\
SVar:Find:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Permanent.cmcOdd+YouOwn | Hidden$ True | Mandatory$ True | ChangeNum$ 1 | ConditionCheckSVar$ Paid\n\
SVar:Paid:Count$Adamant.Colorless.1.0\nSVar:Each:PlayerCountOpponents$Amount\nOracle:Text.";
const SONG: &str = "Name:Test Stone Song\nManaCost:2 U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ Gift | SpellDescription$ Text.\nSVar:Gift:Count$Adamant.Blue.5.2\nOracle:Text.";
const COPY: &str = "Name:Test Stone Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const WELL: &str = "Name:Test Stone Well\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Stone Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const OWL: &str = "Name:Test Stone Owl\nManaCost:2\nTypes:Creature Bird\nPT:2/2\nOracle:";
const KILL: &str = "Name:Test Stone Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(colorless: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WAVE, SONG, COPY, WELL, FOX, OWL, KILL], &[]),
        1570,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 6);
    }
    for i in 0..3 {
        sc.card(
            A,
            Battlefield,
            if i < colorless {
                "Test Stone Well"
            } else {
                "Island"
            },
        );
    }
    sc.cards(A, Hand, &[NAME, "Test Stone Song", "Test Stone Echo"]);
    sc.card(B, Hand, "Test Stone Dust");
    sc
}
#[test]
fn target_even_values_including_zero_then_choose_an_odd_permanent() {
    for colorless in [2, 3] {
        let mut sc = scene(colorless);
        let land = sc.card(B, Battlefield, "Forest");
        sc.card(B, Battlefield, "Test Stone Fox");
        let owl = sc.card(C, Battlefield, "Test Stone Owl");
        let fox = sc.card(A, Graveyard, "Test Stone Fox");
        let second = sc.card(A, Graveyard, "Test Stone Fox");
        sc.cards(A, Graveyard, &["Test Stone Owl", "Test Stone Song"]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("even mana value")
                && text.contains("odd mana value")
                && text.contains("at least three colorless mana"),
            "{text}"
        );
        s.cast(NAME);
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(land)
            }]
        );
        s.target_object(land).target_object(owl).pay();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert!(g.find(B, Exile, "Forest").is_some());
            assert!(g.find(C, Exile, "Test Stone Owl").is_some());
            if colorless == 3 {
                assert_eq!(g.options().len(), 2);
                assert!(g.options().contains(&OptionDesc::Card { card: second }));
                g.pick("the first fox", |_, o| *o == OptionDesc::Card { card: fox });
            }
            assert_eq!(
                g.find(A, Battlefield, "Test Stone Fox").is_some(),
                colorless == 3
            );
            assert!(g.find(A, Graveyard, "Test Stone Owl").is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn no_targets_is_different_from_an_illegal_sole_target() {
    for illegal in [false, true] {
        let mut sc = scene(3);
        let land = sc.card(B, Battlefield, "Forest");
        sc.card(A, Graveyard, "Test Stone Fox");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        if illegal {
            s.target_object(land)
                .pay()
                .pass()
                .cast("Test Stone Dust")
                .target_object(land)
                .pass_all();
        } else {
            s.respond(Response::Pick(vec![])).pay();
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.find(A, Battlefield, "Test Stone Fox").is_some(), !illegal);
    }
}
#[test]
fn the_copy_did_not_spend_mana_and_generic_costs_can_use_colored_mana() {
    for colorless in [0, 1] {
        let mut s = Script::new(scene(colorless).build());
        s.cast("Test Stone Song")
            .pay()
            .cast("Test Stone Echo")
            .target("Test Stone Song")
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(A).life, 42);
        s.pass_all();
        assert_eq!(s.st.player(A).life, if colorless == 0 { 47 } else { 44 });
    }
}
#[test]
fn unknown_types_ambiguous_values_and_unhandled_thresholds_stay_blocked() {
    for bad in [
        WAVE.replace("Colorless", "Snow"),
        WAVE.replace("Colorless.1.0", "Colorless.1"),
        WAVE.replace("cmcOdd", "cmcOdd+cmcEven"),
        WAVE.replace("cmcEven", "cmcNotEven"),
        SONG.replace("Adamant.Blue", "Adamant_2.Blue"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
