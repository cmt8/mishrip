//! D-767. See docs/rules-notes/d767-cascade-grants.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FALLS: &str = "Name:Test Moon Falls\nManaCost:0\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Card.YouCtrl+wasCastFromExile | AffectedZone$ Stack | AddKeyword$ Cascade | CheckSVar$ Earlier | SVarCompare$ EQ0 | Description$ Text.\n\
SVar:Earlier:Count$ThisTurnCast_Card.YouCtrl+wasCastFromExile\nOracle:Text.";
const GLYPH: &str = "Name:Test Moon Glyph\nManaCost:0\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Enchantment.YouCtrl+YouOwn+wasCastFromHand | AffectedZone$ Stack | AddKeyword$ Cascade | Description$ Text.\nOracle:Text.";
const RIDGE: &str = "Name:Test Moon Ridge\nManaCost:0\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Card.YouCtrl+cmcGE4+wasCast | AffectedZone$ Stack | AddKeyword$ Cascade | Description$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Moon Jay\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nK:Cascade\n\
S:Mode$ Continuous | Affected$ Card.Bird+YouCtrl+wasCast | AffectedZone$ Stack | AddKeyword$ Cascade | Description$ Text.\nOracle:Text.";
const SILK: &str = "Name:Test Moon Silk\nManaCost:1\nTypes:Enchantment\nOracle:";
const STAR: &str = "Name:Test Moon Star\nManaCost:0\nTypes:Artifact\nOracle:";
const GIFT: &str = "Name:Test Moon Gift\nManaCost:X X G\nTypes:Sorcery\n\
A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const RAY: &str = "Name:Test Moon Ray\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Dig | Defined$ You | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Allow | SpellDescription$ Text.\n\
SVar:Allow:DB$ Effect | StaticAbilities$ Access | RememberObjects$ Remembered | ForgetOnMoved$ Exile | SubAbility$ Finish\n\
SVar:Finish:DB$ Cleanup | ClearRemembered$ True\n\
SVar:Access:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | Description$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FALLS, GLYPH, RIDGE, BIRD, SILK, STAR, GIFT, RAY], &[]),
        767,
    );
    sc.library(A, "Test Moon Star", 9);
    sc.library(B, "Forest", 5);
    sc.cards(A, Battlefield, &["Forest"; 6]);
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn first_cast_from_exile_counts_even_before_the_grant_arrives() {
    for early in [true, false] {
        let mut sc = setup();
        sc.card(A, if early { Battlefield } else { Hand }, "Test Moon Falls");
        sc.card(A, Hand, "Test Moon Ray");
        sc.cards(A, Library, &["Test Moon Silk"; 2]);
        let mut s = Script::new(sc.build());
        s.cast("Test Moon Ray").pass_all();
        s.cast("Test Moon Silk").pay();
        if early {
            assert_eq!(s.st.stack.len(), 2);
            s.pass_all();
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
            assert!(player_view(&s.st, B).decision.is_none());
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            let mark = s.events.len();
            for g in [&mut s, &mut saved] {
                // This cast also comes from exile. It must not cascade.
                g.respond(Response::Pick(vec![0]));
                assert_eq!(g.st.stack.len(), 2);
                g.pass_all().pass_all().cast("Test Moon Silk").pay();
                assert_eq!(g.st.stack.len(), 1);
            }
            assert_eq!(save_json(&s.st), save_json(&saved.st));
            assert_eq!(s.events[mark..], saved.events);
        } else {
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all()
                .cast("Test Moon Falls")
                .pass_all()
                .cast("Test Moon Silk")
                .pay();
            assert_eq!(s.st.stack.len(), 1);
        }
    }
}
#[test]
fn enchantments_from_hand_only() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Moon Glyph");
    sc.card(A, Hand, "Test Moon Ray");
    sc.card(A, Hand, "Test Moon Silk");
    sc.cards(A, Library, &["Test Moon Silk"; 2]);
    let mut s = Script::new(sc.build());
    s.cast("Test Moon Ray").pass_all();
    s.cast("Test Moon Silk").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().respond(Response::Pick(vec![])).pass_all();
    s.cast("Test Moon Silk").pay();
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn threshold_uses_the_chosen_x_for_every_x() {
    for (x, owner, triggers) in [(1, A, 0), (2, B, 0), (2, A, 1)] {
        let mut sc = setup();
        let grant = sc.card(owner, Battlefield, "Test Moon Ridge");
        sc.card(A, Hand, "Test Moon Gift");
        let mut s = Script::new(sc.build());
        assert!(
            rules_text(s.st.card_def(grant))
                .join(" ")
                .contains("mana value 4 or greater")
        );
        s.cast("Test Moon Gift").x(x).pay();
        assert_eq!(s.st.stack.len(), 1 + triggers);
        if triggers == 1 {
            assert_eq!(s.st.stack[1].facts.amount, 5);
        }
    }
}
#[test]
fn a_grant_starts_on_the_battlefield_and_stacks_with_printed_cascade() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Test Moon Jay"; 2]);
    sc.card(A, Hand, "Test Moon Silk");
    let mut s = Script::new(sc.build());
    s.cast("Test Moon Jay").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().respond(Response::Pick(vec![])).pass_all();
    s.cast("Test Moon Silk").pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test Moon Jay").pay();
    if s.kind() == ChoiceKind::OrderTriggers {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 3);
}
#[test]
fn refuse_unimplemented_grants() {
    for text in [
        FALLS.replace("EQ0", "EQ1"),
        FALLS.replace("Count$ThisTurnCast_Card.YouCtrl", "Count$ThisTurnCast_Card"),
        GLYPH.replace("YouOwn+", ""),
        BIRD.replace("Bird+YouCtrl", "Bird+OppCtrl"),
        RIDGE.replace("cmcGE4", "cmcGEX"),
        RIDGE.replace("wasCast", "wasCast+token"),
        RIDGE.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        RIDGE.replace(
            "AddKeyword$ Cascade",
            "AddKeyword$ Cascade | SVarCompare$ EQ0",
        ),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
