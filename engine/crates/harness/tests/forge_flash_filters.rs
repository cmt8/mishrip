//! D-720. See docs/rules-notes/d720-flash-filters.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TUTOR: &str = "Name:Test Tide Pages\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | ChangeType$ Instant,Card.hasKeywordFlash | ChangeNum$ 1 | Origin$ Library | Destination$ Hand | Shuffle$ True | SpellDescription$ Text.\nOracle:Search your library for an instant card or a card with flash, reveal it, put it into your hand, then shuffle.";
const FAST: &str =
    "Name:Test Quick Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nK:Flash\nOracle:Flash";
const SLOW: &str = "Name:Test Slow Bird\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nOracle:";
const PERMIT: &str = "Name:Test Hurried Hall\nManaCost:1\nTypes:Artifact\nS:Mode$ CastWithFlash | ValidCard$ Creature | ValidSA$ Spell | Caster$ You | Description$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Bird Watcher\nManaCost:1\nTypes:Enchantment\nT:Mode$ SpellCast | ValidCard$ Card.hasKeywordFlash+Other | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Bonus | TriggerDescription$ Text.\nSVar:Bonus:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TUTOR, FAST, SLOW, PERMIT, WATCH], &[]),
        720,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, "Test Hurried Hall");
    sc
}
#[test]
fn search_keeps_both_branches_and_reveals_only_the_found_card() {
    for found in [true, false] {
        let mut sc = scene();
        let spell = sc.card(A, Hand, "Test Tide Pages");
        let a = sc.card(A, Library, "Test Tide Pages");
        let b = sc.card(A, Library, "Test Quick Bird");
        sc.card(A, Library, "Test Slow Bird");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            words.contains("instant") && words.contains("with flash") && words.contains("reveal"),
            "{words}"
        );
        s.cast("Test Tide Pages").pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.options().len(), 2);
        assert!(player_view(&s.st, B).revealed.is_empty());
        for id in [a, b] {
            assert!(s.has(|_, o| matches!(o,OptionDesc::Card{card} if *card==id)));
        }
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        if found {
            g.pick(
                "bird",
                |_, o| matches!(o,OptionDesc::Card{card} if *card==b),
            );
        } else {
            g.respond(Response::Pick(vec![]));
        }
        assert_eq!(
            g.count(|e| matches!(e,Event::Revealed{cards,..} if cards==&[b])),
            usize::from(found)
        );
        assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(g.find(A, Hand, "Test Quick Bird").is_some(), found);
    }
}
#[test]
fn flash_timing_alone_never_satisfies_a_cast_trigger() {
    for (name, triggers) in [
        ("Test Quick Bird", true),
        ("Test Slow Bird", false),
        ("Test Tide Pages", false),
    ] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, "Test Bird Watcher");
        sc.card(A, Hand, name);
        let mut s = Script::new(sc.build());
        s.cast(name);
        assert_eq!(
            s.count(|e| matches!(e,Event::Triggered{source:id,..} if *id==source)),
            usize::from(triggers)
        );
        if triggers {
            s.pass_all();
            assert_eq!(s.st.player(A).life, 42);
        }
    }
}
#[test]
fn unknown_property_names_stay_blocked() {
    for bad in ["hasKeywordFlashback", "hasKeywordFlashTime", "hasKeyword"] {
        assert!(!forge_test_blockers(&TUTOR.replace("hasKeywordFlash", bad)).is_empty());
    }
}
#[test]
fn cast_permission_for_keywords_excludes_a_land_even_with_the_ability() {
    let book = "Name:Test Swift Guide\nManaCost:1\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl+withFlying,Card.TopLibrary+YouCtrl+hasKeywordFlash | MayPlay$ True | AffectedZone$ Library | Description$ Text.\nOracle:You may look at the top card of your library any time. You may cast spells with flash or flying from the top of your library.";
    let land = "Name:Test Swift Coast\nManaCost:no cost\nTypes:Land\nK:Flash\nOracle:Flash";
    for (name, yes) in [
        ("Test Quick Bird", true),
        ("Test Slow Bird", false),
        ("Test Swift Coast", false),
    ] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[book, land, FAST, SLOW], &[]),
            720,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 6);
        }
        let guide = sc.card(A, Battlefield, "Test Swift Guide");
        let top = sc.card(A, Library, name);
        let s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(guide)).join(" ");
        assert!(words.contains("cast spells with flash"), "{words}");
        assert_eq!(
            player_view(&s.st, A).players[0]
                .library_top
                .as_ref()
                .map(|o| o.id),
            Some(top)
        );
        assert!(player_view(&s.st, B).players[0].library_top.is_none());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::CastSpell{card} if *card==top)),
            yes
        );
        assert!(!s.has(|_, o| matches!(o,OptionDesc::PlayLand{card} if *card==top)));
    }
}
