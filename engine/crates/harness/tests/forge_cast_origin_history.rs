//! D-2431. CR 601.2i, 608.2h–i, 702.143a–c and 707.10.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PAGE: &str = "Test Ice Page";
const READ: &str = "Name:Test Ice Page\nManaCost:0\nTypes:Instant\nK:Foretell:0\n\
A:SP$ Draw | NumCards$ N | SpellDescription$ Text.\n\
SVar:N:Count$ThisTurnCast_Card.YouCtrl+!wasCastFromYourHand\nOracle:Text.\\nForetell {0}";
const BURN: &str = "Name:Test Ice Ember\nManaCost:0\nTypes:Instant\nK:Foretell:0\n\
A:SP$ DamageAll | NumDmg$ N | ValidPlayers$ Opponent | ValidCards$ Creature.OppCtrl | SpellDescription$ Text.\n\
SVar:N:Count$ThisTurnCast_Card.YouCtrl+!wasCastFromYourHand/Plus.2\nOracle:Text.\\nForetell {0}";
const COPY: &str = "Name:Test Ice Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Ice Denial\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const WIND: &str = "Name:Test Ice Wind\nManaCost:0\nTypes:Instant\nK:Flashback:1\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.\\nFlashback {1}";
const WALL: &str = "Name:Test Ice Barrier\nManaCost:2\nTypes:Creature Wall\nPT:0/3\nOracle:";
fn scene(page: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[page, BURN, COPY, COUNTER, WIND, WALL], &[]),
        2431,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 10);
        sc.cards(p, Battlefield, &["Island", "Island", "Island", "Island"]);
    }
    sc
}
fn foretell(sc: Scenario, id: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    s.pick("foretell", |_, o| *o == OptionDesc::Foretell { card: id })
        .pay();
    assert!(s.st.player(A).cast_this_turn.is_empty());
    for _ in 0..35 {
        if s.st.turn.active == B && s.st.turn.step == Step::Upkeep {
            s.pass();
            return s;
        }
        s.pass();
    }
    panic!("did not reach upkeep")
}
#[test]
fn a_foretold_spell_counts_itself_and_a_direct_copy_adds_no_cast() {
    let mut sc = scene(READ);
    let id = sc.card(A, Hand, PAGE);
    sc.card(A, Hand, "Test Ice Mirror");
    let mut s = foretell(sc, id);
    s.cast_with(PAGE)
        .pay()
        .cast("Test Ice Mirror")
        .target(PAGE)
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.player(A).cast_this_turn.len(), 2);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    s.pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
}
#[test]
fn a_countered_response_counts_but_the_other_players_flashback_does_not() {
    let mut sc = scene(READ);
    let id = sc.card(A, Hand, PAGE);
    sc.card(A, Graveyard, "Test Ice Wind");
    sc.card(B, Graveyard, "Test Ice Wind");
    sc.card(B, Hand, "Test Ice Denial");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("anywhere other than your hand"), "{text}");
    s.cast(PAGE)
        .cast_with("Test Ice Wind")
        .pay()
        .pass()
        .cast("Test Ice Denial")
        .target("Test Ice Wind")
        .pass_all();
    assert!(s.find(A, Exile, "Test Ice Wind").is_some());
    s.pass()
        .cast_with("Test Ice Wind")
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}
#[test]
fn arithmetic_applies_after_counting_the_cast_from_exile() {
    let mut sc = scene(READ);
    let id = sc.card(A, Hand, "Test Ice Ember");
    sc.card(B, Battlefield, "Test Ice Barrier");
    let mut s = foretell(sc, id);
    s.cast_with("Test Ice Ember").pay().pass_all();
    assert_eq!([A, B].map(|p| s.st.player(p).life), [40, 37]);
    assert!(s.find(B, Graveyard, "Test Ice Barrier").is_some());
}
#[test]
fn the_history_uses_the_casters_zone_even_after_the_card_moved() {
    for (filter, n) in [
        ("wasCastFromYourGraveyard", 1),
        ("wasCastFromExile", 0),
        ("wasCastFromExile,Card.YouCtrl+wasCastFromYourGraveyard", 1),
    ] {
        let script = READ.replace("!wasCastFromYourHand", filter);
        let mut sc = scene(&script);
        sc.card(A, Hand, PAGE);
        sc.card(A, Graveyard, "Test Ice Wind");
        let mut s = Script::new(sc.build());
        s.cast_with("Test Ice Wind").pay().pass_all();
        assert!(s.find(A, Exile, "Test Ice Wind").is_some());
        s.cast(PAGE).pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, n, "{filter}");
    }
}
#[test]
fn other_zones_property_tests_and_unrelated_controllers_remain_blocked() {
    for filter in [
        "Card.YouCtrl+wasCastFromGraveyard",
        "Card.OppCtrl+!wasCastFromYourHand",
        "Card.YouCtrl+!wasCastFromYourHand$CardTypes",
        "Creature.YouCtrl+!wasCastFromYourHand",
    ] {
        assert!(
            !forge_test_blockers(&READ.replace("Card.YouCtrl+!wasCastFromYourHand", filter))
                .is_empty(),
            "{filter}"
        );
    }
}
