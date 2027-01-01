//! D-834. Invented scripts. See docs/rules-notes/d834-event-graveyard.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCHER: &str = "Name:Test Bottle Collector
ManaCost:2
Types:Creature Goblin
PT:1/2
T:Mode$ Sacrificed | ValidCard$ Permanent.!token+OppCtrl | OptionalDecider$ You | Execute$ Take | TriggerZones$ Battlefield | TriggerDescription$ Text.
T:Mode$ Discarded | ValidCard$ Permanent.!token+OppCtrl | OptionalDecider$ You | Execute$ Take | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Take:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | Defined$ TriggeredCard
Oracle:Whenever an opponent sacrifices a nontoken permanent or discards a permanent card, you may put that card from a graveyard onto the battlefield under your control.";
const BOTTLE: &str = "Name:Test Milk Bottle
ManaCost:1
Types:Artifact
A:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Sacrifice this artifact: You gain 1 life.";
const DRAIN:&str = "Name:Test Rain Drain
ManaCost:1
Types:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Dry | Description$ Text.
SVar:Dry:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard
Oracle:Text.";
const REMOVE: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Exile target card from a graveyard.";
const TOSS: &str = "Name:Test Empty\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Mode$ Random | ValidTgts$ Player | NumCards$ 1 | SpellDescription$ Text.\nOracle:Target player discards a card at random.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[WATCHER, BOTTLE, DRAIN, REMOVE, TOSS], &[]),
        834,
    );
    sc.turn(B, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Bottle Collector");
    sc
}
fn start(sacrifice: bool, exile: bool) -> Script {
    let mut sc = scene();
    sc.card(
        B,
        if sacrifice { Battlefield } else { Hand },
        "Test Milk Bottle",
    );
    if exile {
        sc.card(A, Battlefield, "Test Rain Drain");
    }
    if !sacrifice {
        sc.card(B, Hand, "Test Empty");
    }
    sc.card(A, Hand, "Test Break");
    let mut s = Script::new(sc.build());
    if sacrifice {
        s.activate("Test Milk Bottle").pay();
    } else {
        s.cast("Test Empty").target_player(B).pay().pass_all();
    }
    assert_eq!(s.st.stack.len(), 1 + usize::from(sacrifice));
    s
}
#[test]
fn cr_603_5_controller_chooses_on_resolution_after_either_event() {
    for sacrifice in [true, false] {
        for take in [true, false] {
            let mut s = start(sacrifice, false);
            let text =
                rules_text(s.st.card_def(s.find(A, Battlefield, "Test Bottle Collector").unwrap()))
                    .join(" ");
            assert!(
                text.contains("discards a permanent card")
                    && text.contains("that card from a graveyard")
                    && text.contains("under your control"),
                "{text}"
            );
            s.pass_all();
            assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, A));
            assert!(player_view(&s.st, B).decision.is_none());
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            let mark = s.events.len();
            for g in [&mut s, &mut saved] {
                g.pick("return", |_, o| {
                    *o == if take {
                        OptionDesc::Accept
                    } else {
                        OptionDesc::Decline
                    }
                });
                let card = g
                    .find(
                        B,
                        if take { Battlefield } else { Graveyard },
                        "Test Milk Bottle",
                    )
                    .unwrap();
                if take {
                    assert_eq!(chars(&g.st, card).controller, A);
                }
                assert_eq!(g.st.player(B).life, 20);
                if sacrifice {
                    g.pass_all();
                    assert_eq!(g.st.player(B).life, 21);
                }
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
            assert_eq!(&s.events[mark..], &saved.events);
        }
    }
}
#[test]
fn cr_400_7e_replacement_exile_or_later_removal_is_ineligible() {
    for sacrifice in [true, false] {
        for replaced in [true, false] {
            let mut s = start(sacrifice, replaced);
            if !replaced {
                s.pass()
                    .cast("Test Break")
                    .target("Test Milk Bottle")
                    .pay()
                    .pass_all();
            }
            s.pass_all();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.find(B, Exile, "Test Milk Bottle").is_some());
        }
    }
}
#[test]
fn cr_110_4a_a_land_qualifies_but_an_instant_and_your_own_card_do_not() {
    for (p, name, hit) in [
        (B, "Forest", true),
        (B, "Test Break", false),
        (A, "Forest", false),
    ] {
        let mut sc = scene();
        sc.card(B, Hand, "Test Empty");
        sc.card(p, Hand, name);
        let mut s = Script::new(sc.build());
        s.cast("Test Empty").target_player(p).pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(hit));
    }
}
#[test]
fn no_unreviewed_group_or_zone_variants() {
    for bad in [
        WATCHER.replace("Mode$ Discarded", "Mode$ DiscardedAll"),
        WATCHER.replace("GainControl$ True", "GainControl$ False"),
        WATCHER.replace("Origin$ Graveyard", "Origin$ Exile"),
        WATCHER.replace(
            "that card from a graveyard",
            "that card from your graveyard",
        ),
        WATCHER.replace("OptionalDecider$ You", "OptionalDecider$ TriggeredPlayer"),
        WATCHER.replace(
            "Defined$ TriggeredCard",
            "Defined$ TriggeredCard | Tapped$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
