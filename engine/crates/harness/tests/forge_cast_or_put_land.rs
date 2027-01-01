//! D-1349. Choose a permanent spell during resolution or put a land.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE:&str="Name:Test Sun Guide
ManaCost:0
Types:Creature Scout
PT:2/3
T:Mode$ SpellCast | ValidCard$ Card.!wasCastFromYourHand | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Offer | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Offer:DB$ Play | Valid$ Permanent.YouOwn+cmcLEN | ValidSA$ Spell | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Optional$ True | RememberPlayed$ True | SubAbility$ Rest
SVar:Rest:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Land.YouCtrl | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ EQ0 | Optional$ True | SubAbility$ Clean
SVar:Clean:DB$ Cleanup | ClearRemembered$ True
SVar:N:TriggeredCard$CardManaCost
Oracle:Whenever you cast a spell from anywhere other than your hand, you may cast a permanent spell with equal or lesser mana value from your hand without paying its mana cost. If you don't, you may put a land card from your hand onto the battlefield.";
const CALL: &str = "Name:Test Sun Call\nManaCost:2\nTypes:Instant\nK:Flashback:0\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Sun Block\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const SMALL: &str = "Name:Test Sun Mouse\nManaCost:1 G\nTypes:Creature Mouse\nPT:2/1\nOracle:";
const BIG: &str = "Name:Test Sun Giant\nManaCost:2 G\nTypes:Creature Giant\nPT:3/3\nOracle:";
const BOTH: &str = "Name:Test Sun Path\nManaCost:no cost\nTypes:Land\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Sun Idol\nManaCost:1\nTypes:Artifact\nOracle:";
fn scene(hand: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[GUIDE, CALL, STOP, SMALL, BIG, BOTH], &[]),
        1349,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(A, Battlefield, "Test Sun Guide");
    sc.card(A, Graveyard, "Test Sun Call");
    sc.card(B, Hand, "Test Sun Block");
    sc.cards(A, Hand, hand);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("permanent spell") && text.contains("put a land card"),
        "{text}"
    );
    s.cast_with("Test Sun Call").pay();
    assert_eq!(s.st.stack.len(), 2);
    s
}
#[test]
fn the_spell_value_survives_a_counter_and_the_back_face_can_be_a_permanent() {
    for back in [true, false] {
        let mut s = scene(&[
            "Test Sun Mouse",
            "Test Sun Giant",
            "Test Sun Path",
            "Test Sun Call",
            "Forest",
        ]);
        let spell = s.st.stack[0].id;
        s.pass()
            .cast("Test Sun Block")
            .target_object(spell)
            .pay()
            .pass_all()
            .pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        let mouse = s.find(A, Hand, "Test Sun Mouse").unwrap();
        let path = s.find(A, Hand, "Test Sun Path").unwrap();
        assert_eq!(s.options().len(), 2);
        assert!(s.has(|_, o| *o == OptionDesc::Card { card: mouse }));
        assert!(s.has(|_, o| *o
            == OptionDesc::CastFace {
                card: path,
                face: 1
            }));
        let mark = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("cast", |_, o| {
                *o == if back {
                    OptionDesc::CastFace {
                        card: path,
                        face: 1,
                    }
                } else {
                    OptionDesc::Card { card: mouse }
                }
            })
            .pay();
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert_eq!(g.st.stack.len(), 1);
            g.pass_all();
            assert_eq!(g.st.zones.battlefield.len(), 2);
            assert!(g.find(A, Hand, "Forest").is_some());
            assert_eq!(g.st.player(A).lands_played_this_turn, 0);
        }
        assert_eq!(saved.st.state_hash(), s.st.state_hash());
        assert_eq!(s.events[mark..], saved.events);
    }
}
#[test]
fn no_cast_allows_one_land_even_if_the_hand_has_no_legal_spell() {
    for (legal, put) in [(true, true), (false, true), (true, false)] {
        let mut s = scene(&[
            "Forest",
            if legal {
                "Test Sun Mouse"
            } else {
                "Test Sun Giant"
            },
        ]);
        s.pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.options().len(), usize::from(legal));
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 1);
        s.respond(Response::Pick(if put { vec![0] } else { vec![] }));
        assert_eq!(s.st.player(A).lands_played_this_turn, 0);
        assert_eq!(s.find(A, Battlefield, "Forest").is_some(), put);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 21);
    }
}
#[test]
fn reject_unrelated_prices_limits_or_fallbacks() {
    for (a, b) in [
        ("TriggeredCard$CardManaCost", "Count$xPaid"),
        ("cmcLEN", "cmcLTN"),
        ("WithoutManaCost$ True", "WithoutManaCost$ False"),
        ("Land.YouCtrl", "Creature.YouCtrl"),
        ("EQ0", "GE1"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("!wasCastFromYourHand", "wasCastFromYourHand"),
        (
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
    ] {
        assert!(!forge_test_blockers(&GUIDE.replace(a, b)).is_empty(), "{b}");
    }
}
