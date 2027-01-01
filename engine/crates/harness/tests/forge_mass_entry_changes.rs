//! D-1767. Shared entry characteristics for simultaneous graveyard returns.
use card_model::{Color, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BELL: &str = "Name:Test Copper Bell\nManaCost:2\nTypes:Artifact\n\
A:AB$ ChangeZoneAll | Cost$ T SubCounter<2/CHARGE> Sac<1/CARDNAME> | ChangeType$ Creature | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | StaticEffect$ Bell | SpellDescription$ Text.\n\
SVar:Bell:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Spirit | AddColor$ Red\nOracle:Put each creature card from every graveyard onto the battlefield under your control as a red Spirit.";
const WAVE: &str = "Name:Test Copper Wave\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZoneAll | ChangeType$ Creature.YouOwn | Origin$ Graveyard | Destination$ Battlefield | StaticEffect$ Wave | SubAbility$ End | SpellDescription$ Text.\n\
SVar:Wave:Mode$ Continuous | Affected$ Card.IsRemembered | SetPower$ 2 | SetToughness$ 1 | AddType$ Dragon | AddKeyword$ Flying\n\
SVar:End:DB$ ChangeZone | Origin$ Stack | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Copper Bird\nManaCost:U\nTypes:Creature Bird\nPT:1/3\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Spirit+Other | TriggerZones$ Battlefield | Execute$ Watch | TriggerDescription$ Text.\n\
SVar:Watch:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const CAT: &str = "Name:Test Copper Cat\nManaCost:G\nTypes:Creature Cat\nPT:4/4\nOracle:";
const GLASS: &str = "Name:Test Spirit Glass\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ValidCard$ Creature.Spirit | Destination$ Battlefield | ReplaceWith$ Tap | ReplacementResult$ Updated | ActiveZones$ Battlefield | Description$ Text.\n\
SVar:Tap:DB$ Tap | ETB$ True | Defined$ ReplacedCard\nOracle:Text.";
const SMASH: &str = "Name:Test Shatter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(wave: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BELL, wave, BIRD, CAT, GLASS, SMASH], &[]),
        1767,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Spirit Glass");
    sc.cards(A, Graveyard, &["Test Copper Bird", "Forest"]);
    sc.card(B, Graveyard, "Test Copper Cat");
    sc.cards(A, Hand, &["Test Copper Wave", "Test Shatter"]);
    sc
}

#[test]
fn both_owners_enter_together_under_the_activating_players_control() {
    let mut sc = scene(WAVE);
    let bell = sc.card(A, Battlefield, "Test Copper Bell");
    sc.counters(bell, CounterKind::CHARGE, 2);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(bell)).join(" ");
    assert!(
        text.contains("all graveyards")
            && text.contains("under your control")
            && text.contains("red"),
        "{text}"
    );
    assert!(text.find("Remove two").unwrap() < text.find("Sacrifice").unwrap());
    s.activate("Test Copper Bell").pay();
    assert_eq!(s.count(|e|matches!(e,engine_core::Event::CountersRemoved{object,kind:CounterKind::CHARGE,n:2} if *object==bell)),1);
    assert!(s.find(A, Graveyard, "Test Copper Bell").is_some());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        for (p, name, kind, color) in [
            (A, "Test Copper Bird", "Bird", Color::Blue),
            (B, "Test Copper Cat", "Cat", Color::Green),
        ] {
            let id = g.find(p, Battlefield, name).unwrap();
            let c = chars(&g.st, id);
            assert_eq!(c.controller, A);
            assert!(c.colors.contains(&color) && c.colors.contains(&Color::Red));
            assert!(c.has_subtype(kind) && c.has_subtype("Spirit"));
            assert!(g.st.object(id).tapped);
        }
        assert!(g.find(A, Graveyard, "Forest").is_some());
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 43);
        g.cast("Test Shatter").target("Test Copper Cat").pass_all();
        let cat = g.find(B, Graveyard, "Test Copper Cat").unwrap();
        assert!(!chars(&g.st, cat).has_subtype("Spirit"));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn only_your_cards_gain_the_new_characteristics_and_entry_counters() {
    for extra in [false, true] {
        let mut s = Script::new(
            scene(&if extra {
                WAVE.replace(
                    "StaticEffect$ Wave",
                    "StaticEffect$ Wave | WithCountersType$ FINALITY",
                )
            } else {
                WAVE.to_string()
            })
            .build(),
        );
        s.cast("Test Copper Wave").pass_all();
        let bird = s.find(A, Battlefield, "Test Copper Bird").unwrap();
        let c = chars(&s.st, bird);
        assert_eq!((c.power, c.toughness), (Some(2), Some(1)));
        assert!(c.has_subtype("Dragon") && c.has_subtype("Bird"));
        assert!(c.has(Keyword::Flying));
        assert_eq!(
            s.st.object(bird).counters_of(CounterKind::FINALITY),
            u32::from(extra)
        );
        assert!(s.find(B, Graveyard, "Test Copper Cat").is_some());
        assert!(s.find(A, Exile, "Test Copper Wave").is_some());
    }
}
#[test]
fn missing_counters_prevent_activation_and_unknown_entry_changes_stay_blocked() {
    let mut sc = scene(WAVE);
    let bell = sc.card(A, Battlefield, "Test Copper Bell");
    sc.counters(bell, CounterKind::CHARGE, 1);
    let s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==bell)));
    for (old, new) in [
        ("GainControl$ True | ", ""),
        ("Card.IsRemembered", "Creature.YouCtrl"),
        ("AddColor$ Red", "AddColor$ ChosenColor"),
        ("Destination$ Battlefield", "Destination$ Hand"),
        ("ChangeType$ Creature", "ChangeType$ Card"),
        (
            "StaticEffect$ Bell",
            "StaticEffect$ Bell | WithCountersType$ P1P1,CHARGE",
        ),
    ] {
        assert!(
            !forge_test_blockers(&BELL.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
