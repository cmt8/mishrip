//! D-1620. Reflexive triggers from a graveyard replacement.
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEER: &str = "Name:Test Ash Seer\nManaCost:B\nTypes:Creature Wizard\nPT:1/2\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Card.Creature+OppCtrl | ReplaceWith$ Divert | Description$ Text.\n\
SVar:Divert:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | SubAbility$ Watch\n\
SVar:Watch:DB$ ImmediateTrigger | Execute$ Make | TriggerDescription$ Text.\n\
SVar:Make:DB$ Token | TokenScript$ test_wisp | TokenOwner$ You\nOracle:Text.";
const WISP: &str = "Name:Test Wisp\nManaCost:no cost\nTypes:Creature Spirit\nPT:2/1\nOracle:";
const OTHER: &str = "Name:Test Ash Seal\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Banish | Description$ Text.\n\
SVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const DOUBLE: &str = "Name:Test Ash Echo\nManaCost:1\nTypes:Enchantment\n\
R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const CUT: &str = "Name:Test Ash Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const FALL: &str = "Name:Test Ash Fall\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const HARE: &str = "Name:Test Ash Hare\nManaCost:1\nTypes:Creature Rabbit\nPT:1/1\nOracle:";

fn setup() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[SEER, OTHER, DOUBLE, CUT, FALL, HARE],
            &[("test_wisp", WISP)],
        ),
        1620,
    );
    for seat in [A, B] {
        sc.library(seat, "Island", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &["Test Ash Cut", "Test Ash Fall"]);
    let source = sc.card(A, Battlefield, "Test Ash Seer");
    (sc, source)
}
fn wisps(s: &Script) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| s.name(id) == "Test Wisp")
        .count()
}

#[test]
fn the_token_waits_for_its_trigger_and_creation_can_be_replaced() {
    let (mut sc, source) = setup();
    sc.card(A, Battlefield, "Test Ash Echo");
    let hare = sc.card(B, Battlefield, "Test Ash Hare");
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("exile it instead. When you do, create"),
        "{text}"
    );
    s.cast("Test Ash Cut").target_object(hare).pay().pass_all();
    assert!(s.find(B, Exile, "Test Ash Hare").is_some());
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
    assert_eq!(wisps(&s), 0);
    s.pass_all();
    assert_eq!(wisps(&s), 2);
}

#[test]
fn the_source_can_leave_with_both_a_token_and_a_card() {
    let (mut sc, _) = setup();
    sc.card(B, Battlefield, "Test Ash Hare");
    let token = sc.card(B, Battlefield, "Test Ash Hare");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    let mut s = Script::new(sc.build());
    s.cast("Test Ash Fall").pay().pass_all();
    if matches!(s.decision().prim, Primitive::Order) {
        s.respond(Response::Order(vec![0, 1]));
    }
    assert!(s.find(A, Graveyard, "Test Ash Seer").is_some());
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(wisps(&s), 0);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.pass_all();
        assert_eq!(wisps(game), 1);
        game.pass_all();
        assert_eq!(wisps(game), 2);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn a_borrowed_source_rewards_its_controller_even_if_it_leaves() {
    let (mut sc, source) = setup();
    sc.st.objects.get_mut(&source).unwrap().controller = B;
    sc.card(A, Battlefield, "Test Ash Hare");
    let mut s = Script::new(sc.build());
    s.cast("Test Ash Fall").pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Ash Seer").is_some());
    assert!(s.find(A, Exile, "Test Ash Hare").is_some());
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, B);
    s.pass_all();
    assert!(s.find(B, Battlefield, "Test Wisp").is_some());
}

#[test]
fn the_affected_controller_decides_which_replacement_applies() {
    let (mut sc, source) = setup();
    let other = sc.card(A, Battlefield, "Test Ash Seal");
    let hare = sc.card(B, Battlefield, "Test Ash Hare");
    let mut s = Script::new(sc.build());
    s.cast("Test Ash Cut").target_object(hare).pay().pass_all();
    assert_eq!(s.decision().player, B);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for (game, chosen) in [(&mut s, source), (&mut replay, other)] {
        game.pick(
            "choose effect",
            |_, o| matches!(o,OptionDesc::Replacement{source:id,..}if *id==chosen),
        );
        assert!(game.find(B, Exile, "Test Ash Hare").is_some());
        assert_eq!(game.st.stack.len(), usize::from(chosen == source));
    }
}

#[test]
fn own_creatures_and_opposing_noncreatures_still_go_to_the_graveyard() {
    for (seat, name) in [(A, "Test Ash Hare"), (B, "Test Ash Echo")] {
        let (mut sc, _) = setup();
        let target = sc.card(seat, Battlefield, name);
        let mut s = Script::new(sc.build());
        s.cast("Test Ash Cut")
            .target_object(target)
            .pay()
            .pass_all();
        assert!(s.find(seat, Graveyard, name).is_some());
        assert!(s.st.stack.is_empty());
        assert_eq!(wisps(&s), 0);
    }
}

#[test]
fn reject_other_trigger_costs_conditions_and_recipients() {
    for (old, new) in [
        ("Execute$ Make", "Execute$ Make | Cost$ 1"),
        ("Execute$ Make", "Execute$ Make | Condition$ Threshold"),
        ("TokenOwner$ You", "TokenOwner$ Opponent"),
        ("TokenOwner$ You", "TokenOwner$ You | TokenAmount$ 2"),
        ("ImmediateTrigger", "DelayedTrigger"),
    ] {
        let library = card_db::forge::Library::build(
            &[("test".into(), SEER.replace(old, new))],
            &[("test_wisp".into(), WISP.into())],
            None,
        );
        assert!(
            library
                .blocked
                .values()
                .flatten()
                .any(|why| why.contains("ChangeZone+SubAbility")),
            "{new}: {:?}",
            library.blocked
        );
    }
}

// D-2639. Choose and pay only on resolution of the resulting trigger.
fn paid_seer() -> String {
    SEER.replace("Creature+OppCtrl", "Creature+!token+OppCtrl")
        .replace("Make:DB$ Token", "Make:AB$ Token | Cost$ 2")
        .replace("Oracle:Text.", "Oracle:When you do, you may pay {2}.")
}
fn paid_scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[&paid_seer(), OTHER, DOUBLE, CUT, FALL, HARE],
            &[("test_wisp", WISP)],
        ),
        2639,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.cards(A, Battlefield, &["Island", "Island"]);
    sc.cards(A, Hand, &["Test Ash Cut", "Test Ash Fall"]);
    let seer = sc.card(A, Battlefield, "Test Ash Seer");
    (sc, seer)
}
fn payment(s: &mut Script, yes: bool) {
    assert_eq!(s.who(), A);
    assert_eq!(s.kind(), engine_core::ChoiceKind::PayUnlessCost);
    s.pick("offer", |_, o| {
        if yes {
            matches!(o, OptionDesc::PayCost { .. } | OptionDesc::Accept)
        } else {
            *o == OptionDesc::Decline
        }
    })
    .pay();
}
#[test]
fn only_the_chosen_replacement_can_offer_payment() {
    let (mut sc, seer) = paid_scene();
    let seal = sc.card(A, Battlefield, "Test Ash Seal");
    let hare = sc.card(B, Battlefield, "Test Ash Hare");
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(seer)).join(" ");
    assert!(
        text.contains("nontoken creature") && text.contains("When you do, you may pay {2}."),
        "{text}"
    );
    s.cast("Test Ash Cut").target_object(hare).pay().pass_all();
    assert_eq!(s.who(), B);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for (g, id) in [(&mut s, seal), (&mut saved, seer)] {
        g.pick(
            "replacement",
            |_, o| matches!(o,OptionDesc::Replacement{source,..} if *source==id),
        );
        assert!(g.find(B, Exile, "Test Ash Hare").is_some());
        assert_eq!(g.st.stack.len(), usize::from(id == seer));
        if id == seer {
            g.pass_all();
            payment(g, false);
            assert!(g.find(B, Exile, "Test Ash Hare").is_some());
        }
        assert_eq!(wisps(g), 0);
    }
}
#[test]
fn each_exiled_nontoken_gets_a_separate_choice_after_the_source_leaves() {
    let (mut sc, seer) = paid_scene();
    sc.cards(B, Battlefield, &["Test Ash Hare"; 2]);
    let token = sc.card(B, Battlefield, "Test Ash Hare");
    sc.st.objects.get_mut(&token).unwrap().is_token = true;
    sc.card(A, Battlefield, "Test Ash Echo");
    let mut s = Script::new(sc.build());
    s.cast("Test Ash Fall").pay().pass_all();
    if matches!(s.decision().prim, Primitive::Order) {
        s.respond(Response::Order(vec![1, 0]));
    }
    assert!(!s.st.still_there(seer));
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(wisps(&s), 0);
    s.pass_all();
    payment(&mut s, false);
    assert_eq!(wisps(&s), 0);
    s.pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        payment(g, true);
        assert_eq!(wisps(g), 2);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn other_replacement_payments_remain_blocked() {
    for (a, b) in [
        ("Cost$ 2", "Cost$ X"),
        ("Cost$ 2", "Cost$ 1 T"),
        ("Cost$ 2", "Cost$ 0"),
        ("AB$ Token", "DB$ Token"),
        ("TokenOwner$ You", "TokenOwner$ Opponent"),
        ("TokenOwner$ You", "TokenOwner$ You | TokenAmount$ 2"),
    ] {
        let library = card_db::forge::Library::build(
            &[("test".into(), paid_seer().replace(a, b))],
            &[("test_wisp".into(), WISP.into())],
            None,
        );
        assert!(
            library
                .blocked
                .values()
                .flatten()
                .any(|why| why.contains("ChangeZone+SubAbility")),
            "{b}: {:?}",
            library.blocked
        );
    }
}
