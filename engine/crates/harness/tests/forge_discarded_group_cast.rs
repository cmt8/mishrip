//! D-1596. CR 400.7, 601.3, 611.2 and 701.9 (2026-11-06).
//! See docs/rules-notes/d1596-discarded-group-cast.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Researcher\nManaCost:0\nTypes:Creature Human\nPT:1/1\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Loot | TriggerDescription$ Text.\n\
 SVar:Loot:AB$ Draw | Cost$ 1 Discard<1/Card>\n\
 T:Mode$ DiscardedAll | ValidPlayer$ You | ValidCard$ Card.nonLand | TriggerZones$ Battlefield | Execute$ Record | TriggerDescription$ Text.\n\
 SVar:Record:AB$ Effect | Cost$ ExileFromGrave<1/Card.TriggeredCards> | RememberObjects$ ExiledCards | StaticAbilities$ Grant | ExileOnMoved$ Stack\n\
 SVar:Grant:Mode$ Continuous | Affected$ Card.IsRemembered+nonLand | MayPlay$ True | AffectedZone$ Exile | Description$ Text.\nOracle:Text.";
const WIND: &str = "Name:Test Gale\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Defined$ Player | Mode$ Random | NumCards$ 3 | SpellDescription$ Text.\nOracle:Each player discards three cards at random.";
const GEM: &str = "Name:Test Gem\nManaCost:0\nTypes:Artifact\nOracle:";
const CLEAR: &str = "Name:Test Bell\nManaCost:0\nTypes:Artifact\nA:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const PRICE: &str = "Name:Test Tome\nManaCost:2 W\nTypes:Artifact\nOracle:";
const BURST: &str = "Name:Test Reach\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
fn setup(group: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, WIND, GEM, PRICE, BURST, CLEAR], &[]),
        1596,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let source = sc.card(A, Battlefield, "Test Researcher");
    sc.card(A, Battlefield, "Test Bell");
    sc.card(A, Hand, "Test Gale");
    sc.cards(A, Hand, group);
    sc.card(B, Hand, "Test Tome");
    sc.card(A, Graveyard, "Test Tome");
    sc.card(A, Exile, "Test Gem");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("from your graveyard") && text.contains("you may cast it this turn"),
        "{text}"
    );
    s.cast("Test Gale").pass_all().keep_graveyard_order();
    s
}
#[test]
fn choose_one_of_this_batch_and_pay_normal_costs_for_only_the_card_exiled() {
    for chosen in ["Test Gem", "Test Tome"] {
        let mut s = setup(&["Forest", "Test Gem", "Test Tome"]);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].remembered.len(), 2);
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
        assert_eq!(s.options().len(), 2);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick(
                chosen,
                |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==chosen),
            );
            assert_eq!(g.st.zones.hands[0].len(), 0);
            assert_eq!(g.st.zones.exile.len(), 2);
            assert!(!g.can_cast("Test Tome"));
            assert_eq!(g.can_cast("Test Gem"), chosen == "Test Gem");
            if chosen == "Test Gem" {
                g.cast("Test Gem").pass_all();
                assert!(g.find(A, Battlefield, "Test Gem").is_some());
                assert!(!g.can_cast("Test Gem"));
                assert!(g.find(A, Exile, "Test Gem").is_some());
            }
            g.st.check_invariants().unwrap();
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_single_discard_can_be_declined_and_only_nonlands_trigger() {
    let mut s = setup(&["Forest", "Test Gem"]);
    s.pass_all();
    assert_eq!(s.options().len(), 1);
    s.respond(Response::Pick(vec![]));
    assert!(s.find(A, Graveyard, "Test Gem").is_some());
    assert!(!s.can_cast("Test Gem"));
    assert!(setup(&["Forest"]).st.stack.is_empty());
}
#[test]
fn another_exile_cannot_pay_for_this_permission() {
    let mut s = setup(&["Test Reach"]);
    let card = s.find(A, Graveyard, "Test Reach").unwrap();
    s.activate("Test Bell")
        .target_object(card)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Exile, "Test Reach").is_some());
    assert!(!s.can_cast("Test Reach"));
}
#[test]
fn the_exile_permission_expires_even_for_an_instant() {
    let mut s = setup(&["Test Reach"]);
    s.pass_all().respond(Response::Pick(vec![0]));
    assert!(s.can_cast("Test Reach"));
    for _ in 0..30 {
        if s.st.turn.active == B {
            break;
        }
        match s.kind() {
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            ChoiceKind::Priority => s.pass_all(),
            k => panic!("{k:?}"),
        };
    }
    assert_eq!(s.st.turn.active, B);
    s.pass();
    assert_eq!(s.who(), A);
    assert!(s.find(A, Exile, "Test Reach").is_some());
    assert!(!s.can_cast("Test Reach"));
}
#[test]
fn deny_wrong_discard_groups_unrestricted_casting_and_additional_instructions() {
    for bad in [
        WATCH.replace("DiscardedAll", "Discarded"),
        WATCH.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        WATCH.replace("ValidCard$ Card.nonLand", "ValidCard$ Card"),
        WATCH.replace("Card.TriggeredCards", "Card"),
        WATCH.replace("Card.IsRemembered+nonLand", "Card.IsRemembered"),
        WATCH.replace(
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
        WATCH.replace("ExileOnMoved$ Stack", "ExileOnMoved$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
