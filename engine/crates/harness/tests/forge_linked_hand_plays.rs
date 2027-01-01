//! D-2720. Private hand choices and linked permissions until departure.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat,
    layers::controller_of, player_view, players, seat_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Copper Raven";
const RAVEN: &str = "Name:Test Copper Raven\nManaCost:0\nTypes:Creature Bird\nPT:1/1\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Borrow | TriggerDescription$ Text.\n\
SVar:Borrow:DB$ ChangeZone | Origin$ Hand | Destination$ Exile | ChangeType$ Card | DefinedPlayer$ Opponent | Mandatory$ True | Hidden$ True | Duration$ UntilHostLeavesPlay | IsCurse$ True\n\
S:Mode$ Continuous | MayPlay$ True | MayPlayIgnoreColor$ True | Affected$ Card.ExiledWithSource | AffectedZone$ Exile | Description$ Text.\nOracle:Text.";
const GLINT: &str = "Name:Test Light Glint\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const CLEAR: &str = "Name:Test Clear Stone\nManaCost:C\nTypes:Artifact\nOracle:Text.";
const BREAK: &str = "Name:Test Snap Wire\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Lure Bird\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TRADE: &str = "Name:Test Stone Toll\nManaCost:B\nTypes:Sorcery\nA:SP$ GainLife | Cost$ B Sac<1/Creature> | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const MODAL: &str = "Name:Test Sand Drake\nManaCost:R\nTypes:Creature Drake\nPT:2/2\nAlternateMode:Modal\nOracle:Text.\n\nALTERNATE\n\nName:Test Sand Hills\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
fn scene(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[RAVEN, GLINT, CLEAR, BREAK, TAKE, TRADE, MODAL], &[]),
        2720,
    );
    sc.turn(A, Step::PrecombatMain);
    for i in 0..n {
        sc.library(PlayerId(i), "Forest", 10);
    }
    sc.card(A, Battlefield, "Island");
    sc.cards(A, Hand, &[NAME, "Test Snap Wire"]);
    sc
}
fn enter(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("each opponent exiles a card")
            && text.contains("any color")
            && !text.contains("reveals"),
        "{text}"
    );
    s.cast(NAME).pass_all().pass_all();
    s
}
fn exile(s: &mut Script, p: PlayerId, id: ObjectId) {
    assert_eq!((s.who(), s.kind()), (p, ChoiceKind::ChooseCards));
    assert!(s.decision().validate(&Response::Pick(vec![])).is_err());
    s.pick("private exile", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn hidden_picks_in_turn_order_then_simultaneous_public_exile_and_return_of_unplayed_cards() {
    let mut sc = scene(4);
    let forest = sc.card(B, Hand, "Forest");
    sc.card(B, Hand, "Mountain");
    let glint = sc.card(C, Hand, "Test Light Glint");
    sc.card(C, Hand, "Swamp");
    let stone = sc.card(D, Hand, "Test Clear Stone");
    let mut s = enter(sc);
    let private = |s: &Script, p| {
        assert!(s.st.zones.exile.is_empty());
        let spectator = seat_view(&s.st, Seat::Spectator);
        assert!(spectator.decision.is_none() && spectator.revealed.is_empty());
        for q in [A, B, C, D] {
            let view = player_view(&s.st, q);
            assert_eq!(view.decision.is_some(), p == q);
            assert!(view.revealed.is_empty());
        }
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    };
    private(&s, B);
    exile(&mut s, B, forest);
    assert_eq!(s.st.object(forest).zone, Hand);
    private(&s, C);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        exile(g, C, glint);
        assert_eq!(g.st.object(glint).zone, Hand);
        private(g, D);
        exile(g, D, stone);
        let spectator = seat_view(&g.st, Seat::Spectator);
        assert_eq!(spectator.exile.len(), 3);
        assert!(spectator.revealed.is_empty());
        let host = g.find(A, Battlefield, NAME).unwrap();
        assert!(spectator.exile.iter().all(|o| o.exiled_until == Some(host)));
        let land = g.find(B, Exile, "Forest").unwrap();
        assert!(
            !g.can_cast("Test Clear Stone"),
            "colored mana cannot pay for colorless"
        );
        g.pick("play their land", |_, o| {
            *o == OptionDesc::PlayLand { card: land }
        });
        let land = g.find(B, Battlefield, "Forest").unwrap();
        assert_eq!(controller_of(&g.st, land), A);
        g.cast("Test Light Glint").pay().pass_all();
        assert_eq!(g.st.player(A).life, 43);
        g.cast("Test Snap Wire").target(NAME).pass_all();
        assert!(g.find(B, Battlefield, "Forest").is_some());
        assert!(g.find(C, Graveyard, "Test Light Glint").is_some());
        assert!(g.find(D, Hand, "Test Clear Stone").is_some());
        assert!(g.st.zones.exile.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn early_removal_leaves_every_hand_untouched() {
    let mut sc = scene(3);
    let card = sc.card(B, Hand, "Test Light Glint");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    s.cast("Test Snap Wire").target(NAME).pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.object(card).zone, Hand);
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
}
#[test]
fn empty_hand_is_a_miss_and_play_permission_follows_source_control() {
    let mut sc = scene(3);
    let offer = sc.card(B, Hand, "Test Light Glint");
    sc.card(B, Hand, "Test Lure Bird");
    sc.card(B, Battlefield, "Island");
    let other = sc.card(A, Exile, "Test Light Glint");
    let mut s = enter(sc);
    exile(&mut s, B, offer);
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::ChooseCards));
    s.respond(Response::Pick(vec![]));
    let linked = s.find(B, Exile, "Test Light Glint").unwrap();
    assert!(players::may_play_from(&s.st, A, linked));
    assert!(!players::may_play_from(&s.st, A, other));
    s.pass().cast("Test Lure Bird").target(NAME).pass_all();
    assert!(!players::may_play_from(&s.st, A, linked));
    assert!(players::may_play_from(&s.st, B, linked));
    s.pass().cast("Test Light Glint").pay().pass_all();
    assert_eq!(s.st.player(B).life, 43);
}
#[test]
fn sacrificing_the_host_during_payment_preserves_the_spell_and_spending_permission() {
    let mut sc = scene(3);
    let toll = sc.card(B, Hand, "Test Stone Toll");
    let other = sc.card(C, Hand, "Forest");
    let mut s = enter(sc);
    exile(&mut s, B, toll);
    exile(&mut s, C, other);
    let host = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Stone Toll")
        .pay()
        .pick("sacrifice", |_, o| *o == OptionDesc::Card { card: host })
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.find(C, Hand, "Forest").is_some());
    assert!(s.find(B, Graveyard, "Test Stone Toll").is_some());
    assert_eq!(s.st.player(A).life, 44);
}
#[test]
fn modal_faces_follow_normal_land_limit_and_timing() {
    let mut sc = scene(3);
    let modal = sc.card(B, Hand, "Test Sand Drake");
    let land = sc.card(C, Hand, "Swamp");
    let mut s = enter(sc);
    exile(&mut s, B, modal);
    exile(&mut s, C, land);
    assert!(s.can_cast("Test Sand Drake"));
    s.play_face("Test Sand Hills");
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    assert!(!s.can_cast("Test Sand Drake"));
}
#[test]
fn unmatched_links_durations_and_recipients_stay_blocked() {
    for bad in [
        RAVEN.replace("Duration$ UntilHostLeavesPlay", "Duration$ EndOfTurn"),
        RAVEN.replace("Mandatory$ True", "Mandatory$ False"),
        RAVEN.replace("DefinedPlayer$ Opponent", "DefinedPlayer$ You"),
        RAVEN.replace("MayPlayIgnoreColor$ True", "MayPlayIgnoreType$ True"),
        RAVEN.replace("ChangeType$ Card", "ChangeType$ Creature"),
        RAVEN.replace("Hidden$ True", "Hidden$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
