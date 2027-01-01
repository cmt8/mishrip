//! D-2609. An intervening condition and an untargeted counter division.
use card_model::{CounterKind as C, DivisionKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const REWARD: &str = "Name:Test Autumn Harvest\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ N | Execute$ Gain | TriggerDescription$ Text.\n\
 SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ N | SubAbility$ Share\n\
 SVar:Share:DB$ PutCounter | Choices$ Creature.YouCtrl | ChoiceTitle$ Share counters | CounterType$ P1P1 | CounterNum$ N | DividedAsYouChoose$ N | MinChoiceAmount$ 1 | ChoiceAmount$ N\n\
 SVar:N:Count$ThisTurnEntered_Graveyard_from_Battlefield_Creature\nOracle:Text.";
const KILL: &str = "Name:Test Fallen Leaf\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CREATE: &str = "Name:Test Seeds\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_plant | SpellDescription$ Text.\nOracle:Text.";
const PLANT: &str = "Name:Test Plant\nManaCost:no cost\nTypes:Creature Plant\nPT:1/1\nOracle:";
const FOX: &str = "Name:Test Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nK:Flash\nOracle:Flash";
const OWL: &str = "Name:Test Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nK:Shroud\nOracle:Shroud";
const WOLF: &str = "Name:Test Wolf\nManaCost:0\nTypes:Creature Wolf\nPT:1/1\n\
 S:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const FROST: &str = "Name:Test Frost\nManaCost:1\nTypes:Enchantment\n\
 S:Mode$ CantGainLife | ValidPlayer$ Player | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Spring\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[REWARD, KILL, CREATE, FOX, OWL, WOLF, FROST, DOUBLE],
            &[("test_plant", PLANT)],
        ),
        2609,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Autumn Harvest");
    sc.card(A, Hand, "Test Fallen Leaf");
    sc
}

#[test]
fn death_count_includes_tokens_and_responses_then_divides_among_current_creatures() {
    let mut sc = setup();
    sc.cards(
        A,
        Hand,
        &[
            "Test Seeds",
            "Test Fallen Leaf",
            "Test Fallen Leaf",
            "Test Fox",
        ],
    );
    sc.cards(A, Battlefield, &["Test Wolf", "Test Spring"]);
    let owl = sc.card(A, Battlefield, "Test Owl");
    let first = sc.card(A, Battlefield, "Test Fox");
    let other = sc.card(B, Battlefield, "Test Fox");
    sc.card(B, Battlefield, "Test Owl");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, "Test Autumn Harvest").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ").to_lowercase();
    assert!(
        text.contains("distribute x +1/+1 counters")
            && text.contains("died this turn")
            && !text.contains("target"),
        "{text}"
    );
    s.cast("Test Seeds").pass_all();
    s.cast("Test Fallen Leaf").target("Test Plant").pass_all();
    assert!(s.find(A, Graveyard, "Test Plant").is_none());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    assert!(player_view(&s.st, A).stack[0].targets.is_empty());
    for id in [first, other] {
        s.cast("Test Fallen Leaf").target_object(id).pass_all();
    }
    s.cast("Test Fox").pass_all();
    let late = s.find(A, Battlefield, "Test Fox").unwrap();
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert_eq!(
        s.kind(),
        ChoiceKind::Divide {
            kind: DivisionKind::Counters(C::PlusOne)
        }
    );
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: owl },
            OptionDesc::Card { card: late }
        ]
    );
    assert_eq!(
        s.decision().prim,
        Primitive::Allocate {
            total: 3,
            per_min: vec![0; 2],
            per_max: vec![3; 2]
        }
    );
    assert!(
        s.decision()
            .validate(&Response::Allocate(vec![1, 1]))
            .is_err()
    );
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.respond(Response::Allocate(vec![1, 2]));
        assert_eq!(g.st.object(owl).counters_of(C::PlusOne), 2);
        assert_eq!(g.st.object(late).counters_of(C::PlusOne), 4);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn the_condition_must_hold_at_end_step_and_only_on_your_turn() {
    for dies in [true, false] {
        let mut sc = setup();
        let foe = sc.card(B, Battlefield, "Test Fox");
        if dies {
            sc.turn(B, Step::PostcombatMain);
        }
        let mut s = Script::new(sc.build());
        if dies {
            s.pass()
                .cast("Test Fallen Leaf")
                .target_object(foe)
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert!(s.st.stack.is_empty());
        if !dies {
            s.cast("Test Fallen Leaf").target_object(foe).pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(A).life, 40);
    }
}

#[test]
fn a_missing_recipient_and_a_life_prohibition_each_affect_one_instruction() {
    for gain in [true, false] {
        let mut sc = setup();
        let foe = sc.card(B, Battlefield, "Test Fox");
        let own = if gain {
            sc.card(A, Battlefield, "Test Wolf")
        } else {
            sc.card(B, Battlefield, "Test Frost");
            sc.card(A, Battlefield, "Test Owl")
        };
        let mut s = Script::new(sc.build());
        s.cast("Test Fallen Leaf")
            .target_object(foe)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(A).life, if gain { 41 } else { 40 });
        assert_eq!(s.st.object(own).counters_of(C::PlusOne), u32::from(!gain));
    }
}

#[test]
fn mismatched_counts_recipient_filters_or_choice_ranges_stay_blocked() {
    for bad in [
        REWARD.replace("CounterNum$ N", "CounterNum$ 2"),
        REWARD.replace("DividedAsYouChoose$ N", "DividedAsYouChoose$ 1"),
        REWARD.replace("ChoiceAmount$ N", "ChoiceAmount$ 3"),
        REWARD.replace("MinChoiceAmount$ 1", "MinChoiceAmount$ 0"),
        REWARD.replace("Creature.YouCtrl", "Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
