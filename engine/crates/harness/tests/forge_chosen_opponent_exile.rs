//! D-1610. See docs/rules-notes/d1610-chosen-opponent-exile.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Crossing";
const SPELL:&str="Name:Test Crossing
ManaCost:0
Types:Instant
A:SP$ Charm | Choices$ Smash,Seek
SVar:Smash:DB$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.
SVar:Seek:DB$ Dig | ValidTgts$ Opponent | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Pick | SpellDescription$ Text.
SVar:Pick:DB$ ChooseCard | Mandatory$ True | Choices$ Card.IsRemembered | ChoiceZone$ Exile | ChoiceTitle$ Choose a card | SubAbility$ Give
SVar:Give:DB$ Effect | StaticAbilities$ Rule | Duration$ UntilTheEndOfYourNextTurn | RememberObjects$ ChosenCard | ForgetOnMoved$ Exile | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True
SVar:Rule:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | MayPlayIgnoreColor$ True | Description$ Text.
Oracle:Choose one. You may play that card and spend mana as though it were mana of any color to cast it.";
const DOVE: &str =
    "Name:Test Dove\nManaCost:U R\nTypes:Creature Bird\nPT:1/2\nK:Flash\nOracle:Flash";
const STONE: &str = "Name:Test Stone\nManaCost:C\nTypes:Artifact\nOracle:";
const SHIELD: &str = "Name:Test Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn scene(deck: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SPELL, DOVE, STONE, SHIELD], &[]),
        1610,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Island", 8);
    sc.cards(A, Battlefield, &["Forest"; 2]);
    sc.card(A, Hand, NAME);
    sc.card(B, Battlefield, "Test Stone");
    sc.cards(B, Library, deck);
    sc
}
fn exile(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).mode(1).target_player(B).pay().pass_all();
    s
}
fn next_turn(s: &mut Script) {
    let start = s.st.turn.active;
    for _ in 0..60 {
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()))
            }
            _ => panic!("{:?}", s.decision()),
        };
        if s.st.turn.active != start {
            return;
        }
    }
    panic!("no next turn")
}
#[test]
fn caster_chooses_a_new_exile_and_pays_colored_cost_with_forests() {
    let mut sc = scene(&["Island", "Test Dove", "Test Stone"]);
    let old = sc.card(B, Exile, "Test Dove");
    let mut s = exile(sc);
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 2);
    assert!(!s.options().contains(&OptionDesc::Card { card: old }));
    assert!(player_view(&s.st, B).decision.is_none());
    let text = rules_text(s.st.card_def(s.st.stack[0].id)).join(" ");
    assert!(
        text.contains("target opponent")
            && text.contains("any color")
            && text.contains("next turn"),
        "{text}"
    );
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick(
            "take bird",
            |g, o| matches!(o,OptionDesc::Card{card}if g.name(*card)=="Test Dove"),
        );
        assert!(!g.options().contains(&OptionDesc::CastSpell { card: old }));
        g.cast("Test Dove").pay().pass_all();
        let id = g.find(B, Battlefield, "Test Dove").unwrap();
        assert_eq!(g.st.object(id).controller, A);
        assert!(g.find(B, Exile, "Test Stone").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn one_automatic_choice_can_be_a_land_but_any_color_cannot_supply_colorless() {
    let mut s = exile(scene(&["Mountain"]));
    let card = s.find(B, Exile, "Mountain").unwrap();
    s.pick("play land", |_, o| *o == OptionDesc::PlayLand { card });
    let id = s.find(B, Battlefield, "Mountain").unwrap();
    assert_eq!(s.st.object(id).controller, A);
    let s = exile(scene(&["Test Stone"]));
    assert!(s.find(B, Exile, "Test Stone").is_some());
    assert!(!s.can_cast("Test Stone"));
    assert_eq!(exile(scene(&[])).kind(), ChoiceKind::Priority);
}
#[test]
fn permission_lasts_through_the_casters_next_turn() {
    let mut s = exile(scene(&["Island", "Island", "Swamp", "Test Dove"]));
    s.pick(
        "bird",
        |s, o| matches!(o,OptionDesc::Card{card}if s.name(*card)=="Test Dove"),
    );
    for elapsed in 0..=3 {
        if s.who() == B {
            assert!(!s.can_cast("Test Dove"));
            s.pass();
        }
        assert_eq!(s.who(), A);
        assert_eq!(s.can_cast("Test Dove"), elapsed <= 2);
        if elapsed < 3 {
            next_turn(&mut s);
        }
    }
}
#[test]
fn an_illegal_target_stops_the_spell_and_the_other_mode_still_destroys() {
    let mut sc = scene(&["Mountain"]);
    sc.card(B, Hand, "Test Veil");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .mode(1)
        .target_player(B)
        .pay()
        .pass()
        .cast("Test Veil")
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(B, Library, "Mountain").is_some());
    let mut s = Script::new(scene(&["Mountain"]).build());
    s.cast(NAME).mode(0).target("Test Stone").pay().pass_all();
    assert!(s.find(B, Graveyard, "Test Stone").is_some());
    assert!(s.find(B, Library, "Mountain").is_some());
}
#[test]
fn refuse_different_choices_permissions_and_recipient() {
    for bad in [
        SPELL.replace("Mandatory$ True", "Mandatory$ False"),
        SPELL.replace("ChosenCard | Forget", "Remembered | Forget"),
        SPELL.replace("MayPlayIgnoreColor", "MayPlayIgnoreType"),
        SPELL.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        SPELL.replace("ChoiceZone$ Exile", "ChoiceZone$ Exile | Amount$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
