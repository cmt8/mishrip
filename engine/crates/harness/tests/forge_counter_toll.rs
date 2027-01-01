//! D-1564. See docs/rules-notes/d1564-attacker-counters.md.
use card_model::{CounterKind as Counter, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WARD: &str = "Name:Test Ridge Watch\nManaCost:3\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Mark | TriggerDescription$ Text.\n\
SVar:Mark:DB$ PutCounter | CounterType$ P1P1 | CounterNum$ 1 | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ Seats | TargetsForEachPlayer$ True\n\
SVar:Seats:PlayerCountPlayers$Amount\n\
S:Mode$ CantAttackUnless | ValidCard$ Creature.HasCounters | Target$ You,Planeswalker.YouCtrl | Cost$ X | RememberingAttacker$ True | Description$ Text.\n\
SVar:X:Remembered$CardCounters.ALL\nOracle:Text.";
const FOX: &str = "Name:Test Ridge Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";
const STEAL: &str = "Name:Test Ridge Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
const WALKER: &str = "Name:Test Ridge Sage\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Ridge Siege\nManaCost:3\nTypes:Battle Siege\nDefense:3\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Ridge Warden\nManaCost:no cost\nColors:blue\nTypes:Creature Giant\nPT:4/4\nOracle:";
fn game(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WARD, FOX, STEAL, WALKER, SIEGE], &[]),
        1564,
    );
    sc.turn(A, step);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc
}

#[test]
fn the_trigger_offers_one_per_player_then_rechecks_each_controller() {
    let mut sc = game(Step::PostcombatMain);
    let watch = sc.card(A, Battlefield, "Test Ridge Watch");
    let mine = sc.card(A, Battlefield, "Test Ridge Fox");
    let theirs = sc.card(B, Battlefield, "Test Ridge Fox");
    let last = sc.card(C, Battlefield, "Test Ridge Fox");
    sc.card(A, Hand, "Test Ridge Claim");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(watch)).join(" ");
    assert!(
        words.contains(
            "for each player, put a +1/+1 counter on up to one target creature that player controls"
        ),
        "{words}"
    );
    assert!(
        words.contains("where X is the number of counters on that creature"),
        "{words}"
    );
    s.pass_all();
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 1);
    s.target_object(mine);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(theirs);
        assert_eq!(g.options().len(), 1);
        g.respond(Response::Pick(vec![]));
        g.cast("Test Ridge Claim")
            .target_object(theirs)
            .pass_all()
            .pass_all();
        assert_eq!(g.st.object(mine).counters_of(Counter::PlusOne), 1);
        for id in [theirs, last] {
            assert_eq!(g.st.object(id).counters_of(Counter::PlusOne), 0);
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_price_per_attacker_sums_counter_kinds_and_is_specific_to_the_destination() {
    let mut sc = game(Step::BeginningOfCombat);
    let watch = sc.card(B, Battlefield, "Test Ridge Watch");
    sc.counters(watch, Counter::CHARGE, 9);
    let pw = sc.card(B, Battlefield, "Test Ridge Sage");
    sc.counters(pw, Counter::LOYALTY, 5);
    let battle = sc.card(A, Battlefield, "Test Ridge Siege");
    sc.counters(battle, Counter::DEFENSE, 3);
    let first = sc.card(A, Battlefield, "Test Ridge Fox");
    let second = sc.card(A, Battlefield, "Test Ridge Fox");
    let third = sc.card(A, Battlefield, "Test Ridge Fox");
    sc.counters(first, Counter::CHARGE, 2);
    sc.counters(first, Counter::PlusOne, 1);
    sc.counters(second, Counter::CHARGE, 1);
    sc.cards(A, Battlefield, &["Forest", "Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: B })
        .pass_all();
    let costs = &player_view(&s.st, A).declaration_rules.unwrap().rules;
    assert_eq!(costs.budget, 3);
    assert_eq!(
        costs.creatures[0].choices.iter().map(|x| x.cost).max(),
        Some(3)
    );
    assert_eq!(
        costs.creatures[1].choices.iter().map(|x| x.cost).max(),
        Some(1)
    );
    assert_eq!(
        costs.creatures[2].choices.iter().map(|x| x.cost).max(),
        Some(0)
    );
    s.pick("walker", |_, o| {
        *o == OptionDesc::AttackPlaneswalker {
            attacker: first,
            planeswalker: pw,
        }
    });
    assert!(!s.options().contains(&OptionDesc::Attack {
        attacker: second,
        defender: B
    }));
    assert!(!s.options().contains(&OptionDesc::AttackPlaneswalker {
        attacker: second,
        planeswalker: pw
    }));
    assert!(s.options().contains(&OptionDesc::Attack {
        attacker: second,
        defender: C
    }));
    s.pick("battle", |_, o| {
        *o == OptionDesc::AttackBattle {
            attacker: second,
            battle,
        }
    });
    s.pick("player", |_, o| {
        *o == OptionDesc::Attack {
            attacker: third,
            defender: B,
        }
    });
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    s.pay();
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::AttackCost {
                player: A,
                total: 3
            }
        )),
        1
    );
    assert_eq!(s.st.combat.as_ref().unwrap().attackers.len(), 3);
}

#[test]
fn reject_a_different_bound_or_missing_attacker_binding() {
    for bad in [
        WARD.replace("TargetMin$ 0", "TargetMin$ 1"),
        WARD.replace("PlayerCountPlayers$Amount", "Count$Valid Creature"),
        WARD.replace("RememberingAttacker$ True", "RememberingAttacker$ False"),
        WARD.replace(" | RememberingAttacker$ True", ""),
        WARD.replace("CardCounters.ALL", "CardCounters.P1P1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
