//! D-2383. CR 603.10a, 611.2c and 702.135.
use card_model::{AFTERLIFE_TOKEN, Color, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GRANT: &str = "Name:Test Shadow Vow\nManaCost:0\nTypes:Instant\n\
 A:SP$ PumpAll | ValidCards$ Creature.YouCtrl | KW$ Afterlife:1 | SubAbility$ Read | SpellDescription$ Text.\n\
 SVar:Read:DB$ Draw\nOracle:Text.";
const KNIGHT: &str = "Name:Test Dusk Knight\nManaCost:3\nTypes:Creature Knight\nPT:2/2\nK:Afterlife:2\nOracle:Afterlife 2";
const FOX: &str = "Name:Test Dusk Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:Text.";
const BANISH: &str = "Name:Test Dusk Veil\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const SWEEP: &str = "Name:Test Dusk Storm\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Dusk Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SPIRIT: (&str, &str) = (
    AFTERLIFE_TOKEN,
    "Name:Test Dusk Spirit\nManaCost:no cost\nTypes:Creature Spirit\nColors:white,black\nPT:1/1\nK:Flying\nOracle:Flying",
);
const VOW: &str = "Test Shadow Vow";
const STORM: &str = "Test Dusk Storm";
fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[GRANT, KNIGHT, FOX, BANISH, SWEEP, STEAL], &[SPIRIT]),
        2383,
    );
    sc.turn(A, step);
    sc.cards(A, Hand, &[VOW, STORM, "Test Dusk Fox", "Test Dusk Veil"]);
    sc.card(B, Hand, "Test Dusk Borrow");
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
fn spirits(s: &Script, player: PlayerId) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| {
            s.st.object(id).is_token && {
                let c = chars(&s.st, id);
                assert_eq!(c.colors, [Color::White, Color::Black]);
                assert!(c.keywords.contains(&Keyword::Flying));
                assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
                c.controller == player
            }
        })
        .count()
}
#[test]
fn each_instance_is_a_separate_trigger_and_one_batch_of_tokens() {
    let mut sc = scene(Step::PrecombatMain);
    let knight = sc.card(A, Battlefield, "Test Dusk Knight");
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(knight))
            .join(" ")
            .contains("Afterlife 2")
    );
    let grant = s.find(A, Hand, VOW).unwrap();
    let text = rules_text(s.st.card_def(grant)).join(" ");
    assert!(
        text.contains("Afterlife 1") && text.contains("until end of turn"),
        "{text}"
    );
    s.cast(VOW).pay().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast(STORM).pay().pass_all();
        assert_eq!(g.kind(), ChoiceKind::OrderTriggers);
        g.respond(Response::Order(vec![0, 1]));
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all();
        assert!(matches!(spirits(g, A), 1 | 2));
        g.pass_all();
        assert_eq!(spirits(g, A), 3);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn grant_follows_the_creature_but_only_its_last_controller_makes_the_token() {
    let mut sc = scene(Step::PrecombatMain);
    let old = sc.card(A, Battlefield, "Test Dusk Fox");
    sc.card(B, Battlefield, "Test Dusk Fox");
    let mut s = Script::new(sc.build());
    s.cast(VOW)
        .pay()
        .pass_all()
        .cast("Test Dusk Fox")
        .pay()
        .pass_all()
        .pass()
        .cast("Test Dusk Borrow")
        .target_object(old)
        .pay()
        .pass_all()
        .cast(STORM)
        .pay()
        .pass_all()
        .keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!((spirits(&s, A), spirits(&s, B)), (0, 1));
}

#[test]
fn no_trigger_for_exile_or_an_expired_grant() {
    let mut sc = scene(Step::End);
    sc.cards(A, Battlefield, &["Test Dusk Knight", "Test Dusk Fox"]);
    let mut s = Script::new(sc.build());
    s.cast(VOW)
        .pay()
        .pass_all()
        .cast("Test Dusk Veil")
        .target("Test Dusk Knight")
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    s.pass_all().pass().cast(STORM).pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(spirits(&s, A), 0);
}

#[test]
fn only_positive_fixed_counts() {
    for n in ["0", "X", "1:2", "-1", "4294967296"] {
        let bad = KNIGHT.replace("Afterlife:2", &format!("Afterlife:{n}"));
        assert!(
            forge_test_blockers(&bad)
                .iter()
                .any(|b| b.contains("Afterlife")),
            "{bad}"
        );
    }
}
