//! D-2823. CR 400.7, 514.2, 514.3a, 603.2c, 603.3a, 603.10d, 613.1b.
//! See docs/rules-notes/d2823-opponent-gains-control.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const ROGUE: &str = "Test Cinder Rogue";
const FOX: &str = "Test Cinder Fox";
const TAKE: &str = "Test Cinder Grip";
const BREAK: &str = "Test Cinder Ash";
const SWEEP: &str = "Test Cinder Sweep";
const QUIET: &str = "Test Cinder Quiet";
const COIN: &str = "Name:Test Cinder Coin\nManaCost:no cost\nTypes:Artifact\nOracle:";
const HOST:&str="Name:Test Cinder Rogue
ManaCost:0
Types:Artifact Creature Rogue
PT:2/3
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Borrow | TriggerDescription$ Text.
SVar:Borrow:DB$ GainControl | ValidTgts$ Creature.OppCtrl | Untap$ True | AddKWs$ Lifelink & Haste | LoseControl$ EOT
T:Mode$ ChangesController | ValidOriginalController$ You | ValidCard$ Card.OppCtrl | TriggerZones$ Battlefield | Execute$ Earn | TriggerDescription$ Text.
SVar:Earn:DB$ Token | TokenScript$ test_coin | TokenOwner$ You
Oracle:On entry, borrow target creature an opponent controls. Earn a coin on transfers.";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                HOST,
                "Name:Test Cinder Fox\nManaCost:1\nTypes:Artifact Creature Fox\nPT:2/2\nOracle:",
                "Name:Test Cinder Stone\nManaCost:1\nTypes:Artifact\nOracle:",
                "Name:Test Cinder Grip\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.",
                "Name:Test Cinder Ash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.",
                "Name:Test Cinder Quiet\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.",
                "Name:Test Cinder Sweep\nManaCost:0\nTypes:Sorcery\nA:SP$ GainControl | AllValid$ Artifact.OppCtrl | Untap$ True | AddKWs$ Haste | LoseControl$ EOT | SpellDescription$ Text.\nOracle:Text.",
                "Name:Test Cinder Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.",
            ],
            &[("test_coin", COIN)],
        ),
        2823,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Hand, &[ROGUE, TAKE, SWEEP, BREAK, QUIET]);
    sc
}
fn hits(s: &Script, id: ObjectId, p: PlayerId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,controller,..} if *source==id && *controller==p))
}
fn coins(s: &Script, p: PlayerId) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| {
            s.st.object(id).is_token
                && s.st.object(id).owner == p
                && s.name(id) == "Test Cinder Coin"
        })
        .count()
}
#[test]
fn expiration_gives_the_borrower_a_reward_at_cleanup_before_the_next_turn() {
    let mut sc = board();
    let fox = sc.card(B, Battlefield, FOX);
    sc.tapped(fox);
    let mut s = Script::new(sc.build());
    s.cast(ROGUE).pass_all().target_object(fox).pass_all();
    let id = s.find(A, Battlefield, ROGUE).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        text.contains("opponent gains control of a permanent from you"),
        "{text}"
    );
    let c = chars(&s.st, fox);
    assert!(c.has(Keyword::Haste) && c.has(Keyword::Lifelink));
    assert_eq!(c.controller, A);
    assert!(!s.st.object(fox).tapped);
    assert!(s.st.stack.is_empty());
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.step, Step::Cleanup);
    assert_eq!(chars(&s.st, fox).controller, B);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
    s.pass_all();
    assert_eq!(coins(&s, A), 1);
    assert_eq!(coins(&s, B), 0);
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
}
#[test]
fn the_previous_controller_sees_the_source_and_each_other_permanent_in_one_batch() {
    let mut sc = board();
    let watcher = sc.card(B, Battlefield, ROGUE);
    let fox = sc.card(B, Battlefield, FOX);
    let stone = sc.card(B, Battlefield, "Test Cinder Stone");
    sc.card(C, Battlefield, FOX);
    let mut s = Script::new(sc.build());
    s.cast(SWEEP).pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    assert_eq!(s.who(), B);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Order(vec![1, 2, 0]));
        assert_eq!(g.st.stack.len(), 3);
        for id in [watcher, fox, stone] {
            assert_eq!(chars(&g.st, id).controller, A);
            assert!(
                g.st.stack
                    .iter()
                    .any(|t| t.subject == Some(id) && t.controller == B)
            );
        }
        g.pass_all().pass_all().pass_all();
        assert_eq!(coins(g, B), 3);
        assert_eq!(coins(g, A) + coins(g, C), 0);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn no_trigger_for_a_departure_or_a_transfer_between_other_players() {
    let mut sc = board();
    let source = sc.card(B, Battlefield, ROGUE);
    let fox = sc.card(B, Battlefield, FOX);
    let other = sc.card(C, Battlefield, FOX);
    let mut s = Script::new(sc.build());
    s.cast(BREAK).target_object(fox).pass_all();
    s.cast(TAKE).target_object(other).pass_all();
    assert_eq!(hits(&s, source, B), 0);
    assert!(s.st.stack.is_empty());
}
#[test]
fn removing_the_ability_before_the_transfer_suppresses_the_trigger() {
    for quiet in [false, true] {
        let mut sc = board();
        let source = sc.card(B, Battlefield, ROGUE);
        let mut s = Script::new(sc.build());
        if quiet {
            s.cast(QUIET).target_object(source).pass_all();
        }
        s.cast(TAKE).target_object(source).pass_all();
        assert_eq!(hits(&s, source, B), usize::from(!quiet));
        assert_eq!(hits(&s, source, A), 0);
    }
}
#[test]
fn reject_other_controller_filters_and_unsupported_recipient_rules() {
    let check = |text: &str| forge_test_blockers_with_tokens(text, &[("test_coin", COIN)]);
    assert_eq!(check(HOST), Vec::<String>::new());
    for bad in [
        HOST.replace(
            "ValidOriginalController$ You",
            "ValidOriginalController$ Opponent",
        ),
        HOST.replace("Card.OppCtrl", "Card.YouCtrl"),
        HOST.replace("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
        HOST.replace("TokenOwner$ You", "TokenOwner$ Opponent"),
        HOST.replace(
            "TriggerZones$ Battlefield",
            "TriggerZones$ Battlefield | Secondary$ True",
        ),
    ] {
        assert!(!check(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_token_copy_uses_its_own_previous_controller() {
    let mut sc = board();
    let original = sc.card(B, Battlefield, ROGUE);
    let fox = sc.card(C, Battlefield, FOX);
    sc.card(A, Hand, "Test Cinder Echo");
    sc.card(B, Hand, TAKE);
    let mut s = Script::new(sc.build());
    s.cast("Test Cinder Echo")
        .target_object(original)
        .pass_all()
        .target_object(fox)
        .pass_all();
    let copy =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.st.object(id).is_token)
            .unwrap();
    s.pass().cast(TAKE).target_object(copy).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
    s.pass_all();
    assert_eq!(coins(&s, A), 1);
    assert_eq!(coins(&s, B), 0);
}
