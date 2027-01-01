//! D-787. A resolution-time recipient, including a preceding mode's new token.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str =
    "Name:Test Shy Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nK:Shroud\nOracle:Shroud";
const CAT: &str = "Name:Test Cat\nManaCost:2\nTypes:Creature Cat\nPT:3/2\nOracle:";
const GROW: &str = "Name:Test Spring Song\nManaCost:0\nTypes:Instant\n\
A:SP$ PutCounter | Choices$ Creature.YouCtrl | ChoiceTitle$ Choose one | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ More | SpellDescription$ Text.\n\
SVar:More:DB$ Proliferate\nOracle:Text.";
const MAKER: &str = "Name:Test Flock Guard\nManaCost:0\nTypes:Creature Giant\nPT:4/4\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Charm | TriggerDescription$ Text.\n\
SVar:Charm:DB$ Charm | Choices$ Flock,Shield,Life | CharmNum$ 2\n\
SVar:Flock:DB$ Token | TokenScript$ test_swift | SpellDescription$ Text.\n\
SVar:Shield:DB$ PutCounter | Choices$ Creature.YouCtrl | ChoiceTitle$ Choose one | CounterType$ SHIELD | SpellDescription$ Text.\n\
SVar:Life:DB$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SWIFT: &str = "Name:Test Swift\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nOracle:";
fn setup(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, FOX, CAT, MAKER], &[("test_swift", SWIFT)]),
        787,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Hand, &["Test Spring Song", "Test Flock Guard"]);
    sc.card(B, Battlefield, "Test Cat");
    sc
}
#[test]
fn no_target_and_shroud_is_eligible_then_proliferate_sees_the_placement() {
    let mut sc = setup(GROW);
    let fox = sc.card(A, Battlefield, "Test Shy Fox");
    let cat = sc.card(A, Battlefield, "Test Cat");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Spring Song").unwrap())).join(" ");
    assert!(
        text.contains("a creature you control")
            && !text.contains("target")
            && text.contains("proliferate"),
        "{text}"
    );
    s.cast("Test Spring Song");
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: fox },
            OptionDesc::Card { card: cat }
        ]
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert!(player_view(&s.st, B).decision.is_none());
    let mut loaded = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        game.pick("choose shrouded fox", |_, o| {
            *o == OptionDesc::Card { card: fox }
        });
        assert_eq!(game.st.object(fox).counters_of(CounterKind::PlusOne), 1);
        assert_eq!(game.kind(), ChoiceKind::Proliferate);
        game.respond(Response::Pick(vec![0]));
        assert_eq!(game.st.object(fox).counters_of(CounterKind::PlusOne), 2);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn empty_pool_and_declined_optional_choice_both_continue_to_proliferation() {
    for optional in [true, false] {
        let spell = if optional {
            GROW.replace(
                "Choices$ Creature.YouCtrl",
                "Choices$ Creature.YouCtrl | ChoiceOptional$ True",
            )
        } else {
            GROW.to_owned()
        };
        let mut sc = setup(&spell);
        let land = sc.card(B, Battlefield, "Forest");
        sc.counters(land, CounterKind::STUN, 1);
        if optional {
            sc.card(A, Battlefield, "Test Shy Fox");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Spring Song").pass_all();
        if optional {
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
            s.respond(Response::Pick(Vec::new()));
        }
        assert_eq!(s.kind(), ChoiceKind::Proliferate);
        assert_eq!(s.options().len(), 1);
        s.respond(Response::Pick(vec![0]));
        assert_eq!(s.st.object(land).counters_of(CounterKind::STUN), 2);
    }
}
#[test]
fn modal_trigger_can_shield_a_token_created_by_its_previous_mode() {
    let mut s = Script::new(setup(GROW).build());
    s.cast("Test Flock Guard").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    s.respond(Response::Pick(vec![0, 1])).pass_all();
    let token = s.find(A, Battlefield, "Test Swift").unwrap();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    s.pick("token", |_, o| *o == OptionDesc::Card { card: token });
    assert_eq!(s.st.object(token).counters_of(CounterKind::SHIELD), 1);
}
#[test]
fn mixed_targets_divisions_and_remembered_recipients_are_blocked() {
    assert!(forge_test_blockers(GROW).is_empty());
    for extra in [
        "ValidTgts$ Creature",
        "ChoiceAmount$ 2",
        "RememberCards$ True",
        "DividedAsYouChoose$ 1",
        "ChoiceZone$ Graveyard",
    ] {
        let bad = GROW.replace("CounterNum$ 1", &format!("CounterNum$ 1 | {extra}"));
        assert!(!forge_test_blockers(&bad).is_empty(), "{extra}");
    }
}
