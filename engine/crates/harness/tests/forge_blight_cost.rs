//! D-1255. CR 118.3, 118.11–12, 701.68. Invented payment examples.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CALL: &str = "Name:Test Frost Call\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Ask | TriggerDescription$ Text.\n\
 SVar:Ask:AB$ GainLife | Cost$ Blight<2> | LifeAmount$ 3\nOracle:Text.";
const TOOL: &str = "Name:Test Frost Tool\nManaCost:2\nTypes:Artifact\nA:AB$ GainLife | Cost$ G Blight<1> | LifeAmount$ 1\nOracle:Text.";
const STUDENT: &str = "Name:Test Frost Pupil\nManaCost:1\nTypes:Creature Elf\nPT:1/4\nA:AB$ Blight | Cost$ T PayLife<1> Blight<2> | Num$ 1 | ValidTgts$ Opponent | SorcerySpeed$ True\nOracle:Text.";
const ELF: &str = "Name:Test Frost Elf\nManaCost:1\nTypes:Creature Elf\nPT:1/2\nA:AB$ Mana | Cost$ T | Produced$ G\nOracle:Text.";
const BUG: &str = "Name:Test Frost Bug\nManaCost:1\nTypes:Creature Insect\nPT:1/1\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ G\nOracle:Text.";
const SAFE: &str = "Name:Test Frost Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nS:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Frost Echo\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const PUPIL: &str = "Test Frost Pupil";
const DEVICE: &str = "Test Frost Tool";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CALL, TOOL, STUDENT, ELF, BUG, SAFE, DOUBLE], &[]),
        1255,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc
}
#[test]
fn cr_118_12_pay_or_decline_the_reward_only_if_possible() {
    for decision in [Some(true), Some(false), None] {
        let mut sc = scene();
        sc.turn(A, Step::PostcombatMain);
        let call = sc.card(A, Battlefield, "Test Frost Call");
        sc.card(A, Battlefield, "Test Frost Owl");
        sc.card(B, Battlefield, "Test Frost Elf");
        let bug = decision.map(|_| sc.card(A, Battlefield, "Test Frost Bug"));
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(call)).join(" ");
        assert!(
            text.contains("may blight 2") && text.contains("If you do"),
            "{text}"
        );
        s.pass_all().pass_all();
        if let (Some(yes), Some(card)) = (decision, bug) {
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            assert!(s.has(|_, o| matches!(o,OptionDesc::PayCost{cost} if cost.blight==Some(2))));
            s.pick("choice", |_, o| {
                matches!(o, OptionDesc::PayCost { .. }) == yes
            });
            if yes {
                assert_eq!(s.options(), [OptionDesc::Card { card }]);
                s.respond(Response::Pick(vec![0]));
                assert!(s.find(A, Graveyard, "Test Frost Bug").is_some());
            } else {
                assert!(s.st.objects.contains_key(&card));
            }
        }
        assert_eq!(
            s.st.player(A).life,
            if decision == Some(true) { 43 } else { 40 }
        );
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}

#[test]
fn cr_602_2b_the_source_can_tap_and_take_the_counters_before_the_opponents_choice() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, PUPIL);
    let victim = sc.card(B, Battlefield, PUPIL);
    for p in [A, B] {
        sc.card(p, Battlefield, "Test Frost Echo");
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("Blight 2") && text.contains("Target opponent blights 1"),
        "{text}"
    );
    s.activate(PUPIL).target_player(B);
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseForCounters {
            kind: K::MinusOne,
            count: 2
        }
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options(), [OptionDesc::Card { card: source }]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert!(g.st.object(source).tapped);
        assert_eq!(g.st.player(A).life, 39);
        assert_eq!(g.st.object(source).counters_of(K::MinusOne), 2);
        assert_eq!(g.st.object(victim).counters_of(K::MinusOne), 0);
        g.pass_all();
        assert_eq!(g.who(), B);
        assert_eq!(g.options(), [OptionDesc::Card { card: victim }]);
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.object(victim).counters_of(K::MinusOne), 2);
    }
    assert_eq!(saved.st.state_hash(), s.st.state_hash());
    assert_eq!(saved.events, &s.events[mark..]);
}

#[test]
fn cr_601_2g_mana_cannot_consume_the_last_eligible_creature() {
    for (creature, mana) in [
        ("Test Frost Bug", false),
        ("Test Frost Bug", true),
        ("Test Frost Elf", false),
    ] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, DEVICE);
        let card = sc.card(A, Battlefield, creature);
        if mana {
            sc.card(A, Battlefield, "Forest");
        }
        sc.card(A, Battlefield, "Test Frost Owl");
        let mut s = Script::new(sc.build());
        let offered =
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source:id,..} if *id==source));
        assert_eq!(offered, mana || creature == "Test Frost Elf");
        if offered {
            s.activate(DEVICE).pay();
            assert_eq!(s.options(), [OptionDesc::Card { card }]);
            s.respond(Response::Pick(vec![0])).pass_all();
            assert_eq!(s.st.player(A).life, 41);
            if !mana {
                assert!(s.st.object(card).tapped);
                assert_eq!(s.st.object(card).counters_of(K::MinusOne), 1);
            }
        }
    }
}

#[test]
fn reject_malformed_prices_and_mana_abilities() {
    for bad in [
        "Blight<X>",
        "Blight<0>",
        "Blight<2/Card>",
        "Blight<1> Blight<2>",
    ] {
        assert!(
            !forge_test_blockers(&CALL.replace("Blight<2>", bad)).is_empty(),
            "{bad}"
        );
    }
    assert!(!forge_test_blockers(&ELF.replace("Cost$ T", "Cost$ T Blight<1>")).is_empty());
}
#[test]
fn cr_601_2b_an_alternative_additional_cost_is_chosen_before_targets() {
    const CHOICE: &str = "Name:Test Frost Screen\nManaCost:G\nTypes:Instant\nK:AlternateAdditionalCost:Blight<1>:2\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 2\nOracle:Text.";
    for blight in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[CHOICE, STUDENT], &[]),
            1255,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 6);
        }
        sc.card(A, Hand, "Test Frost Screen");
        let id = sc.card(A, Battlefield, PUPIL);
        sc.cards(A, Battlefield, &["Forest"; 3]);
        let mut s = Script::new(sc.build());
        s.cast("Test Frost Screen");
        assert_eq!(s.kind(), ChoiceKind::ChooseAdditionalCost);
        assert_eq!(s.options().len(), 2);
        s.respond(Response::Pick(vec![usize::from(!blight)]))
            .target_player(B)
            .pay();
        if blight {
            assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
            let hash = s.st.state_hash();
            assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
            assert_eq!(s.st.state_hash(), hash);
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.st.object(id).counters_of(K::MinusOne), u32::from(blight));
        assert_eq!(
            engine_core::player_view(&s.st, A).stack[0]
                .spent_to_cast
                .total(),
            if blight { 1 } else { 3 }
        );
        s.pass_all();
        assert_eq!(s.st.player(B).life, 42);
    }
}
