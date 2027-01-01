//! D-1829. X and a target at activation, then a color during resolution.
use card_model::{ChoiceOf, Color, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Shore Scout";
const SCOUT: &str = "Name:Test Shore Scout\nManaCost:2 U\nTypes:Creature Bird\nPT:1/2\n\
 A:AB$ ChooseColor | Cost$ X UB | Defined$ You | SubAbility$ Find | SpellDescription$ Text.\n\
 SVar:Find:DB$ Dig | ValidTgts$ Opponent | DigNum$ X | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grow\n\
 SVar:Grow:DB$ Token | TokenAmount$ N | TokenScript$ test_bird | TokenOwner$ You | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$xPaid\nSVar:N:Remembered$Valid Card.ChosenColor\nOracle:Choose a color. For each exiled card of the chosen color, create a token.";
const TOKEN: &str = "Name:Test Chick\nManaCost:no cost\nColors:blue\nTypes:Creature Bird\nPT:1/1\nK:Flying\nOracle:Flying";
const RED: &str = "Name:Test Shore Fire\nManaCost:R\nTypes:Creature Cat\nPT:1/1\nOracle:Text.";
const BOTH: &str =
    "Name:Test Dual Star\nManaCost:U R\nTypes:Creature Starfish\nPT:1/1\nOracle:Text.";
const CUT: &str = "Name:Test Disperse\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn start() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCOUT, RED, BOTH, CUT], &[("test_bird", TOKEN)]),
        1829,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, C] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(B, Library, &["Forest", "Test Shore Fire", "Test Dual Star"]);
    sc.card(B, Exile, "Test Shore Fire");
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Island"; 7]);
    sc.card(B, Hand, "Test Disperse");
    Script::new(sc.build())
}
fn choose(s: &mut Script, color: Color) {
    assert!(matches!(
        s.kind(),
        ChoiceKind::Choose {
            what: ChoiceOf::Color,
            ..
        }
    ));
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 5);
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick("choose color", |_, o| *o == OptionDesc::Color { color });
}
fn tokens(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| {
            s.st.object(id).is_token && engine_core::layers::controller_of(&s.st, id) == A
        })
        .count()
}
#[test]
fn no_library_information_before_color_choice_and_count_only_exiled_matches() {
    for (color, count) in [(Color::Red, 2), (Color::Blue, 1), (Color::Green, 0)] {
        let mut s = start();
        let source = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("Choose a color")
                && text.contains("then target opponent")
                && text.contains("chosen color"),
            "{text}"
        );
        s.activate(NAME).x(5);
        assert_eq!(s.options().len(), 2);
        s.target_player(B).pay();
        s.pass()
            .cast("Test Disperse")
            .target_object(source)
            .pass_all()
            .pass_all();
        assert!(s.find(A, Graveyard, NAME).is_some());
        assert_eq!(s.st.zones.libraries[1].len(), 3);
        assert_eq!(s.st.zones.exile.len(), 1);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            choose(g, color);
            assert_eq!(tokens(g), count);
            assert_eq!(g.st.zones.exile.len(), 4);
            assert_eq!(g.st.zones.libraries[2].len(), 12);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn separate_activations_have_independent_choices_even_for_zero() {
    let mut s = start();
    let source = s.find(A, Battlefield, NAME).unwrap();
    s.activate(NAME).x(0).target_player(C).pay().pass_all();
    choose(&mut s, Color::Red);
    assert_eq!(tokens(&s), 0);
    assert_eq!(s.st.zones.exile.len(), 1);
    s.activate(NAME).x(3).target_player(B).pay().pass_all();
    choose(&mut s, Color::Blue);
    assert_eq!(tokens(&s), 1);
    assert!(s.st.object(source).chosen.is_empty());
}
#[test]
fn no_unverified_choice_links_or_changes_to_the_group() {
    let tokens = [("test_bird".into(), TOKEN.into())];
    for bad in [
        SCOUT.replace("Cost$ X UB", "Cost$ UB"),
        SCOUT.replace("Count$xPaid", "Count$YourLifeTotal"),
        SCOUT.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        SCOUT.replace("ChangeNum$ All", "ChangeNum$ Any"),
        SCOUT.replace("Card.ChosenColor", "Card.Blue"),
        SCOUT.replace("DestinationZone$ Exile", "DestinationZone$ Graveyard"),
        SCOUT.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        SCOUT.replace("TokenOwner$ You", "TokenOwner$ Targeted"),
        SCOUT.replace("Oracle:", "S:Mode$ Continuous | Affected$ Creature.ChosenColor | AddPower$ 1 | Description$ Text.\nOracle:"),
    ] {
        let lib = card_db::forge::Library::build(&[("test".into(), bad.clone())], &tokens, None);
        assert!(!lib.blocked.is_empty(), "{bad}");
    }
}
