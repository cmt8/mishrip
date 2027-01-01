//! CR 101.4, 105.4, 608.2h. Public choices in turn order before one exile.
use card_model::{ChoiceOf, Chosen, Color};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Palette";
const SWEEP: &str = "Name:Test Palette\nManaCost:0\nTypes:Instant\n\
A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Hue | SubAbility$ Remove | SpellDescription$ Text.\n\
SVar:Hue:DB$ ChooseColor | Defined$ Remembered | SubAbility$ Keep\n\
SVar:Keep:DB$ Pump | RememberObjects$ Valid Permanent.RememberedPlayerCtrl+MonoColor+ChosenColor\n\
SVar:Remove:DB$ ChangeZoneAll | Origin$ Battlefield | Destination$ Exile | ChangeType$ Card.nonColorless+!IsRemembered | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const BLUE: &str = "Name:Test Azure\nManaCost:U\nTypes:Creature Drake\nPT:1/1\nOracle:";
const RED: &str = "Name:Test Scarlet\nManaCost:R\nTypes:Enchantment\nOracle:Text.";
const BOTH: &str = "Name:Test Violet\nManaCost:U R\nTypes:Artifact\nOracle:Text.";
const CLAIM: &str = "Name:Test Repaint\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SWEEP, BLUE, RED, BOTH, CLAIM], &[]),
        1317,
    );
    sc.turn(C, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
fn choose(s: &mut Script, p: PlayerId, c: Color) {
    assert_eq!(s.who(), p);
    assert!(matches!(
        s.kind(),
        ChoiceKind::Choose {
            what: ChoiceOf::Color,
            ..
        }
    ));
    assert_eq!(s.options().len(), 5);
    s.pick(
        "color",
        |_, o| matches!(o,OptionDesc::Color{color} if *color==c),
    );
    assert!(s.events.iter().any(
        |e| matches!(e,Event::Chose{player,chosen:Chosen::Color(v),..} if *player==p && *v==c)
    ));
}
#[test]
fn active_player_first_even_when_the_spell_controller_is_next_and_one_seat_has_no_permanents() {
    let mut sc = scene();
    sc.cards(
        A,
        Battlefield,
        &["Test Azure", "Test Violet", "Test Scarlet", "Forest"],
    );
    sc.cards(
        B,
        Battlefield,
        &["Test Azure", "Test Violet", "Test Scarlet"],
    );
    let mut s = Script::new(sc.build());
    s.pass().cast(NAME).pass_all();
    choose(&mut s, C, Color::Green);
    choose(&mut s, A, Color::Blue);
    assert_eq!(s.st.zones.battlefield.len(), 7);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        choose(g, B, Color::Red);
        assert_eq!(g.st.zones.battlefield.len(), 3);
        for (p, stay, go) in [
            (A, "Test Azure", "Test Scarlet"),
            (B, "Test Scarlet", "Test Azure"),
        ] {
            assert!(g.find(p, Battlefield, stay).is_some());
            assert!(g.find(p, Exile, go).is_some());
            assert!(g.find(p, Exile, "Test Violet").is_some());
        }
        assert!(g.find(A, Battlefield, "Forest").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&copy.st));
}
#[test]
fn check_the_controller_at_resolution_and_allow_two_players_to_name_the_same_color() {
    let mut sc = scene();
    let drake = sc.card(B, Battlefield, "Test Azure");
    sc.card(A, Hand, "Test Repaint");
    let mut s = Script::new(sc.build());
    s.pass()
        .cast(NAME)
        .cast("Test Repaint")
        .target_object(drake)
        .pass_all()
        .pass_all();
    choose(&mut s, C, Color::Red);
    choose(&mut s, A, Color::Blue);
    choose(&mut s, B, Color::Red);
    assert_eq!(s.st.zones.battlefield, [drake]);
}
#[test]
fn a_distinct_filter_destination_or_chooser_stays_blocked() {
    for invalid in [
        SWEEP.replace("MonoColor+", ""),
        SWEEP.replace("Defined$ Remembered", "Defined$ You"),
        SWEEP.replace("Destination$ Exile", "Destination$ Graveyard"),
        SWEEP.replace("!IsRemembered", "IsRemembered"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty());
    }
}
