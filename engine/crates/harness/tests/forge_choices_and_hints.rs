//! D-1699. See docs/rules-notes/d1699-choices-and-hints.md.
use card_model::{Color, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BLUE: &str = "Name:Test Brook Otter\nManaCost:U\nTypes:Creature Otter\nPT:1/2\nOracle:";
const GREEN: &str = "Name:Test Dusk Toad\nManaCost:G\nTypes:Creature Frog\nPT:1/2\nOracle:";
const LABEL: &str = "Name:Test Meadow Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Bloom | TriggerDescription$ Text.\n\
 SVar:Bloom:DB$ GainLife | LifeAmount$ 4\nOracle:Early May-Flower — When this creature enters, gain 4 life.";
const RETURN: &str = "Name:Test Colored Wind\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChooseColor | Defined$ You | SubAbility$ Lift | SpellDescription$ Text.\n\
 SVar:Lift:DB$ ChangeZoneAll | ChangeType$ Creature.ChosenColor | Origin$ Battlefield | Destination$ Hand\n\
 Oracle:Return creatures of the color of your choice to their owners' hands.";
const FALL: &str = "Name:Test Fallow Lands\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ LoseLife | Defined$ Player | LifeAmount$ 3 | AILifeThreshold$ 8 | SpellDescription$ Text. | SubAbility$ Discard\n\
 SVar:Discard:DB$ Discard | Defined$ Player | Mode$ TgtChoose | SubAbility$ First\n\
 SVar:First:DB$ Sacrifice | SacValid$ Creature | Defined$ Player | SubAbility$ Second\n\
 SVar:Second:DB$ Sacrifice | SacValid$ Land | Defined$ Player\nOracle:Each player loses 3 life, discards a card and sacrifices a creature and a land.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BLUE, GREEN, LABEL, RETURN, FALL], &[]),
        1699,
    );
    sc.turn(A, Step::PrecombatMain);
    for player in [A, B] {
        sc.library(player, "Forest", 8);
    }
    sc
}

#[test]
fn cr_207_2d_a_hyphenated_flavor_word_does_not_create_an_optional_trigger() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Meadow Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Meadow Fox").pay().pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 44);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    for bad in [
        LABEL.replace("gain 4", "you may gain 4"),
        LABEL.replace("gain 4", "you may—if able—gain 4"),
        LABEL.replace("Early May-Flower — ", "You may "),
    ] {
        assert!(
            forge_test_blockers(&bad)
                .iter()
                .any(|e| e.contains("says may")),
            "{bad}"
        );
    }
}

#[test]
fn cr_608_2d_choose_on_resolution_and_return_only_the_chosen_color() {
    let mut sc = scene();
    let spell = sc.card(A, Hand, "Test Colored Wind");
    for p in [A, B] {
        sc.cards(p, Battlefield, &["Test Brook Otter", "Test Dusk Toad"]);
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(text.contains("chosen color"), "{text}");
    s.cast("Test Colored Wind").pay().pass_all();
    assert!(matches!(
        s.kind(),
        ChoiceKind::Choose {
            what: card_model::ChoiceOf::Color,
            ..
        }
    ));
    assert_eq!(s.options().len(), 5);
    s.pick("blue", |_, o| {
        *o == OptionDesc::Color { color: Color::Blue }
    });
    for p in [A, B] {
        assert!(s.find(p, Hand, "Test Brook Otter").is_some());
        assert!(s.find(p, Battlefield, "Test Dusk Toad").is_some());
    }
    for bad in [
        RETURN.replace("Creature.ChosenColor", "Creature"),
        RETURN.replace("the color of your choice", "your choice"),
        RETURN.replace("the color of your choice", "the chosen type"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_101_4_and_608_2c_life_threshold_never_changes_each_players_sequence() {
    let mut sc = scene();
    for p in [A, B] {
        sc.cards(p, Hand, &["Swamp", "Mountain"]);
        sc.cards(
            p,
            Battlefield,
            &["Forest", "Island", "Test Brook Otter", "Test Dusk Toad"],
        );
    }
    sc.card(A, Hand, "Test Fallow Lands");
    sc.life(A, 5);
    let mut s = Script::new(sc.build());
    s.cast("Test Fallow Lands").pay().pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (2, 37));
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::Discard));
    s.respond(Response::Pick(vec![0]));
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::Discard));
    assert!(s.st.zones.graveyards[A.index()].is_empty());
    assert!(player_view(&s.st, B).revealed.is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.respond(Response::Pick(vec![1]));
        for n in 1..=2 {
            for p in [A, B] {
                assert_eq!(game.st.zones.graveyards[A.index()].len(), n);
                assert_eq!((game.who(), game.kind()), (p, ChoiceKind::Sacrifice));
                game.respond(Response::Pick(vec![0]));
            }
        }
        assert_eq!(game.st.zones.graveyards[A.index()].len(), 4);
        assert_eq!(game.st.zones.graveyards[B.index()].len(), 3);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert!(!forge_test_blockers(&FALL.replace("AILifeThreshold", "UnknownThreshold")).is_empty());
}

#[test]
fn documented_ai_keys_never_affect_a_rules_instruction() {
    for key in [
        "AILifeThreshold",
        "AIActivateLast",
        "AICheckSVar",
        "AISVarCompare",
        "AIMinTgts",
        "AIBidMax",
        "AIExpectAmount",
    ] {
        let script = LABEL.replace("LifeAmount$ 4", &format!("LifeAmount$ 4 | {key}$ 2"));
        assert!(forge_test_blockers(&script).is_empty(), "{script}");
    }
}
