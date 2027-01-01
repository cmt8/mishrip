//! D-1611. See docs/rules-notes/d1611-target-opponent-emblem.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Ashen Scribe";
const SCRIBE:&str="Name:Test Ashen Scribe
ManaCost:0
Types:Legendary Planeswalker Ajani
Loyalty:3
A:AB$ Effect | Cost$ SubCounter<3/LOYALTY> | ValidTgts$ Opponent | EffectOwner$ Targeted | Planeswalker$ True | Ultimate$ True | Name$ Emblem — Ashen Scribe | Triggers$ Ink | Duration$ Permanent | SpellDescription$ Text.
SVar:Ink:Mode$ Drawn | ValidCard$ Card | TriggerZones$ Command | Execute$ Loss | TriggerDescription$ Text.
SVar:Loss:DB$ LoseLife | LifeAmount$ 3
Oracle:Target opponent gets an emblem with \u{22}Whenever a player draws a card, you lose 3 life.\u{22}";
const DRAW: &str = "Name:Test Read\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Veil\nManaCost:0\nTypes:Enchantment\nK:Flash\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
fn scene() -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCRIBE, DRAW, SHIELD], &[]),
        1611,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Test Veil");
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.card(p, Hand, "Test Read");
    }
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    s
}
#[test]
fn recipient_controls_the_emblem_after_the_source_leaves_and_loses_life_for_every_draw() {
    for p in [A, B, C] {
        let mut s = scene();
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("Target opponent gets an emblem") && text.contains("draws a card"),
            "{text}"
        );
        s.activate(NAME);
        assert_eq!(s.options().len(), 2);
        assert!(!s.has(|_, o| matches!(
            o,
            OptionDesc::Target {
                target: engine_core::stack::Target::Player(A)
            }
        )));
        s.target_player(B).pay().pass_all();
        assert!(s.find(A, Graveyard, NAME).is_some());
        let [id] = s.st.zones.command.as_slice() else {
            panic!()
        };
        let o = s.st.object(*id);
        assert!(o.emblem.is_some());
        assert_eq!((o.owner, o.controller), (B, B));
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            while g.who() != p {
                g.pass();
            }
            g.cast("Test Read").pay().pass_all();
            if g.kind() == ChoiceKind::OrderTriggers {
                assert_eq!(g.who(), B);
                g.respond(Response::Order(vec![0, 1]));
            }
            assert_eq!(g.st.stack.len(), 2);
            assert!(g.st.stack.iter().all(|x| x.controller == B));
            g.pass_all().pass_all();
            assert_eq!(g.st.player(B).life, 34);
            assert_eq!(g.st.player(A).life, 40);
            assert_eq!(g.st.player(C).life, 40);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn an_illegal_recipient_gets_no_emblem() {
    let mut s = scene();
    s.activate(NAME)
        .target_player(B)
        .pay()
        .pass()
        .cast("Test Veil")
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.zones.command.is_empty());
}
#[test]
fn require_exactly_one_targeted_opponent_and_a_permanent_emblem() {
    for bad in [
        SCRIBE.replace("ValidTgts$ Opponent", "ValidTgts$ Player"),
        SCRIBE.replace("ValidTgts$ Opponent", "ValidTgts$ Opponent | TargetMax$ 2"),
        SCRIBE.replace("ValidTgts$ Opponent | ", ""),
        SCRIBE.replace("EffectOwner$ Targeted", "EffectOwner$ You"),
        SCRIBE.replace("Duration$ Permanent", "Duration$ EndOfTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
