//! D-745. See docs/rules-notes/d745-controlled-departures.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const REVIVE: &str = "Name:Test Willow Dream\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Sacrifice | SacValid$ Creature | Defined$ Player | RememberSacrificed$ True | SubAbility$ Return | SpellDescription$ Text.\n\
 SVar:Return:DB$ ChangeZone | ConditionDefined$ Remembered | ConditionPresent$ Card.Permanent+YouCtrl | ConditionCompare$ GE1 | Origin$ Graveyard | Destination$ Battlefield | Hidden$ True | ChangeType$ Permanent.YouCtrl+!IsRemembered | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Each player sacrifices a creature. If you sacrificed a creature this way, you may return another permanent card from your graveyard to the battlefield.";
const SWEEP: &str = "Name:Test Willow Wind\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ChangeZoneAll | ChangeType$ Permanent.nonLand | Origin$ Battlefield | Destination$ Hand | RememberChanged$ True | SubAbility$ Return | SpellDescription$ Text.\n\
 SVar:Return:DB$ ChangeZone | Origin$ Hand | Destination$ Battlefield | ChangeType$ Permanent.YouCtrl | Optional$ True | ChangeNum$ 1 | ConditionDefined$ Remembered | ConditionPresent$ Permanent.!token+YouCtrl | ConditionCompare$ GE2 | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Return all nonland permanents to their owners' hands. If you return two or more nontoken permanents you control this way, you may put a permanent card from your hand onto the battlefield.";
const FOX: &str = "Name:Test Willow Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const STONE: &str = "Name:Test Willow Stone\nManaCost:1\nTypes:Artifact\nOracle:";
const LOAN: &str = "Name:Test Willow Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Gain control of target permanent.";
const TOKEN: &str = "Name:Test Willow Wish\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_willow | SpellDescription$ Text.\nOracle:Text.";
fn setup(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[spell, FOX, STONE, LOAN, TOKEN],
            &[(
                "test_willow",
                "Name:Test Willow Tree\nManaCost:no cost\nTypes:Creature Treefolk\nPT:1/1\nOracle:",
            )],
        ),
        745,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}
fn sacrifice(s: &mut Script) {
    while s.kind() == ChoiceKind::Sacrifice {
        s.respond(Response::Pick(vec![0]));
    }
}
#[test]
fn a_sacrificed_card_is_excluded_and_the_old_card_is_optional() {
    for to_hand in [true, false] {
        let spell = if to_hand {
            REVIVE
                .replace("SacValid$ Creature ", "SacValid$ Creature,Planeswalker ")
                .replace("Destination$ Battlefield", "Destination$ Hand")
                .replace("to the battlefield.", "to your hand.")
        } else {
            REVIVE.to_owned()
        };
        let mut sc = setup(&spell);
        sc.card(A, Hand, "Test Willow Dream");
        sc.card(A, Battlefield, "Test Willow Fox");
        sc.card(B, Battlefield, "Test Willow Fox");
        let stone = sc.card(A, Graveyard, "Test Willow Stone");
        sc.card(B, Graveyard, "Test Willow Stone");
        let mut s = Script::new(sc.build());
        s.cast("Test Willow Dream").pay().pass_all();
        sacrifice(&mut s);
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options(), [OptionDesc::Card { card: stone }]);
        let mut skip = Script::new(load_json(&save_json(&s.st)).unwrap());
        skip.respond(Response::Pick(vec![]));
        assert!(skip.st.still_there(stone));
        let n = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![0]));
            assert!(
                g.find(
                    A,
                    if to_hand { Hand } else { Battlefield },
                    "Test Willow Stone"
                )
                .is_some()
            );
            for p in [A, B] {
                assert!(g.find(p, Graveyard, "Test Willow Fox").is_some());
            }
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(player_view(&s.st, A), player_view(&saved.st, A));
    }
}
#[test]
fn test_the_departing_controller_including_a_sacrificed_token() {
    for source in ["theirs", "mine", "token"] {
        let mut sc = setup(REVIVE);
        let (owner, taker) = if source == "mine" { (B, A) } else { (A, B) };
        let fox = sc.card(owner, Battlefield, "Test Willow Fox");
        sc.card(taker, Hand, "Test Willow Loan");
        sc.card(A, Hand, "Test Willow Dream");
        sc.card(A, Graveyard, "Test Willow Stone");
        sc.card(A, Hand, "Test Willow Wish");
        let mut s = Script::new(sc.build());
        if taker == B {
            s.pass();
        }
        s.cast("Test Willow Loan")
            .target_object(fox)
            .pay()
            .pass_all();
        if source == "token" {
            s.cast("Test Willow Wish").pay().pass_all();
        }
        s.cast("Test Willow Dream").pay().pass_all();
        sacrifice(&mut s);
        assert_eq!(
            s.kind() == ChoiceKind::ChooseCards,
            source != "theirs",
            "{source}"
        );
        assert!(s.find(owner, Graveyard, "Test Willow Fox").is_some());
    }
}
#[test]
fn count_returned_nontokens_even_when_they_went_to_an_opponents_hand() {
    for borrowed in [false, true] {
        let mut sc = setup(SWEEP);
        let spell = sc.card(A, Hand, "Test Willow Wind");
        sc.card(A, Battlefield, "Test Willow Stone");
        let fox = sc.card(B, Battlefield, "Test Willow Fox");
        sc.card(A, Hand, "Test Willow Loan");
        sc.card(A, Hand, "Test Willow Wish");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("nontoken permanents you controlled"),
            "{text}"
        );
        if borrowed {
            s.cast("Test Willow Loan")
                .target_object(fox)
                .pay()
                .pass_all();
        }
        s.cast("Test Willow Wish")
            .pay()
            .pass_all()
            .cast("Test Willow Wind")
            .pay()
            .pass_all();
        assert!(s.find(A, Hand, "Test Willow Stone").is_some());
        assert!(s.find(B, Hand, "Test Willow Fox").is_some());
        if borrowed {
            assert_eq!(s.kind(), ChoiceKind::MayAbility);
            s.pick("yes", |_, o| *o == OptionDesc::Accept);
            assert!(player_view(&s.st, B).decision.is_none());
            s.respond(Response::Pick(vec![0]));
            assert!(s.find(A, Battlefield, "Test Willow Stone").is_some());
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
        }
    }
}
#[test]
fn only_the_prior_controller_is_supported_here() {
    for (text, old, new) in [
        (REVIVE, "Permanent+YouCtrl", "Permanent+YouOwn"),
        (SWEEP, "!token+YouCtrl", "!token+OppCtrl"),
    ] {
        assert!(
            forge_test_blockers(&text.replace(old, new))
                .iter()
                .any(|b| b == "condition:remembered whose")
        );
    }
}
