//! D-1592. CR 118.12. Both rewards depend on the same payment.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Marsh Guide";
const GUIDE: &str = "Name:Test Marsh Guide\nManaCost:2 G\nTypes:Planeswalker Ajani\nLoyalty:3\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 3 | UnlessCost$ Sac<1/Permanent.Other> | UnlessSwitched$ True | UnlessPayer$ You | SubAbility$ Benefit | SpellDescription$ Text.\n\
 SVar:Benefit:DB$ Draw | ConditionDefined$ Sacrificed | ConditionPresent$ Card | ConditionCompare$ GE1\n\
 A:AB$ Effect | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Ultimate$ True | Stackable$ False | Name$ Emblem — Test Marsh Guide | Triggers$ Attack | Duration$ Permanent | SpellDescription$ Text.\n\
 SVar:Attack:Mode$ DamageDone | ValidSource$ Creature.YouCtrl | ValidTarget$ Player | CombatDamage$ True | Execute$ Defeat | TriggerZones$ Command | TriggerDescription$ Text.\n\
 SVar:Defeat:DB$ LosesGame | Defined$ TriggeredTarget\nOracle:Text.";
const SCOUT: &str = "Name:Test Reed Scout\nManaCost:G\nTypes:Creature Scout\nPT:2/3\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[GUIDE, SCOUT], &[]),
        1592,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 8);
    }
    let walker = sc.card(A, Battlefield, NAME);
    sc.counters(walker, CounterKind::LOYALTY, 3);
    sc.card(B, Battlefield, "Forest");
    sc
}

#[test]
fn loyalty_is_paid_at_activation_and_only_sacrificing_rewards_the_controller() {
    for pay in [true, false] {
        let mut sc = scene();
        let own = sc.card(A, Battlefield, "Swamp");
        let mut s = Script::new(sc.build());
        let walker = s.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(s.st.card_def(walker)).join(" ");
        assert!(
            text.contains("another permanent") && text.contains("draw a card"),
            "{text}"
        );
        s.activate(NAME);
        assert_eq!(s.st.object(walker).counters_of(CounterKind::LOYALTY), 4);
        assert_eq!(s.st.player(A).life, 40);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("pay or decline", |_, o| {
                *o == if pay {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
            if pay {
                assert_eq!(g.options(), &[OptionDesc::Card { card: own }]);
                g.respond(Response::Pick(vec![0]));
            }
            assert_eq!(g.st.player(A).life, if pay { 43 } else { 40 });
            assert_eq!(g.find(A, Hand, "Island").is_some(), pay);
            assert_eq!(g.find(A, Graveyard, "Swamp").is_some(), pay);
            assert!(g.find(B, Battlefield, "Forest").is_some());
            g.st.check_invariants().unwrap();
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn with_nothing_else_to_sacrifice_no_reward_is_given() {
    let mut s = Script::new(scene().build());
    s.activate(NAME).pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).life, 40);
    assert!(s.find(A, Hand, "Island").is_none());
    assert!(s.find(A, Battlefield, NAME).is_some());
}
#[test]
fn the_emblem_can_defeat_only_the_player_hit_after_the_maker_leaves() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Reed Scout");
    let mut s = Script::new(sc.build());
    s.pick(
        "emblem",
        |_, o| matches!(o,OptionDesc::ActivateAbility{ability,..} if ability.index==2),
    )
    .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    for _ in 0..16 {
        if !s.st.in_game(B) {
            break;
        }
        match s.kind() {
            ChoiceKind::DeclareAttackers => {
                s.pick(
                    "attack",
                    |_, o| matches!(o,OptionDesc::Attack{defender,..} if *defender==B),
                );
            }
            ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(Vec::new()));
            }
            ChoiceKind::Priority => {
                s.pass_all();
            }
            other => panic!("{other:?}"),
        }
    }
    assert!(!s.st.in_game(B));
    assert!(s.st.in_game(C));
}
#[test]
fn other_payers_filters_and_additional_links_are_not_folded_into_the_reward() {
    for bad in [
        GUIDE.replace("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        GUIDE.replace("ConditionCompare$ GE1", "ConditionCompare$ GE2"),
        GUIDE.replace("ConditionPresent$ Card", "ConditionPresent$ Creature"),
        GUIDE.replace("UnlessSwitched$ True", "UnlessSwitched$ False"),
        GUIDE.replace(
            "ConditionCompare$ GE1",
            "ConditionCompare$ GE1 | SubAbility$ Defeat",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
