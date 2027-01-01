//! D-1042. Optional, public choices during resolution.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CALL: &str = "Name:Test Twilight Feast\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ PassOut | TriggerDescription$ Text.\n\
 SVar:PassOut:DB$ ChooseCard | Defined$ Player | Amount$ 1 | MinAmount$ 0 | Choices$ Creature | ControlledByPlayer$ Chooser | SubAbility$ Grow\n\
 SVar:Grow:DB$ PutCounterAll | Placer$ Controller | ValidCards$ Creature.ChosenCard | CounterType$ P1P1 | CounterNum$ 3 | RememberPut$ True | SubAbility$ Taunt\n\
 SVar:Taunt:DB$ Goad | Defined$ Remembered | SubAbility$ Finish\n\
 SVar:Finish:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True\nOracle:Text.";
const VISITOR: &str = "Name:Test Quick Hand\nManaCost:0\nTypes:Creature Rogue\nPT:1/1\nK:Flash\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Ask | TriggerDescription$ Text.\n\
 SVar:Ask:DB$ ChooseCard | Defined$ Player | StartingWith$ You | Choices$ Artifact.YouDontCtrl,Enchantment.YouDontCtrl | Optional$ True | ChoiceTitle$ Text | SubAbility$ Break\n\
 SVar:Break:DB$ Destroy | Defined$ ChosenCard | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearChosenCard$ True\nOracle:Text.";
const BIRD: &str = "Name:Test Smoke Bird\nManaCost:0\nTypes:Artifact Creature Bird\nPT:1/2\nK:Shroud\nOracle:Text.";
const BRICK: &str = "Name:Test Brick\nManaCost:0\nTypes:Artifact\nK:Indestructible\nOracle:Text.";
const COLD: &str = "Name:Test Pale Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/2\n\
 S:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Reflection\nManaCost:0\nTypes:Enchantment\n\
 R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\nSVar:X:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const CHECK: &str = "Name:Test Witness Bell\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ CounterAddedOnce | ValidCard$ Creature | CounterType$ P1P1 | ValidSource$ You | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggerCount$Amount\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[CALL, VISITOR, BIRD, BRICK, COLD, DOUBLE, CHECK], &[]),
        1042,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PostcombatMain);
    sc
}
fn choose(s: &mut Script, id: ObjectId) {
    s.pick("choose", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn start_with_the_controller_and_keep_prior_choices_eligible() {
    for duplicate in [false, true] {
        let mut sc = setup();
        let visitor = sc.card(B, Hand, "Test Quick Hand");
        let own = sc.card(B, Battlefield, "Test Smoke Bird");
        let first = sc.card(C, Battlefield, "Test Smoke Bird");
        let second = sc.card(A, Battlefield, "Test Reflection");
        let brick = sc.card(A, Battlefield, "Test Brick");
        sc.counters(first, K::SHIELD, 1);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(visitor)).join(" ");
        assert!(text.contains("starting with you, each player may choose an artifact or an enchantment you don't control"),"{text}");
        s.pass().cast("Test Quick Hand").pass_all().pass_all();
        let pool = [first, second, brick].map(|card| OptionDesc::Card { card });
        assert_eq!(s.who(), B);
        assert_eq!(s.kind(), ChoiceKind::ChooseToDestroy);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options(), pool);
        choose(&mut s, first);
        assert_eq!(s.who(), C);
        assert_eq!(s.options(), pool);
        assert_eq!(player_view(&s.st, C).public_choices, [(B, vec![first])]);
        if duplicate {
            choose(&mut s, first);
        } else {
            s.respond(Response::Pick(Vec::new()));
        }
        assert_eq!(s.who(), A);
        assert_eq!(s.st.object(first).counters_of(K::SHIELD), 1);
        assert_eq!(s.options(), pool);
        s.st = load_json(&save_json(&s.st)).unwrap();
        choose(&mut s, if duplicate { second } else { brick });
        assert_eq!(s.st.object(first).counters_of(K::SHIELD), 0);
        assert!(
            s.st.zones.battlefield.contains(&first)
                && s.st.zones.battlefield.contains(&own)
                && s.st.zones.battlefield.contains(&brick)
        );
        assert_eq!(s.st.zones.battlefield.contains(&second), !duplicate);
    }
}
#[test]
fn each_chooser_places_counters_before_the_ability_controller_goads() {
    let mut sc = setup();
    let call = sc.card(A, Battlefield, "Test Twilight Feast");
    let a = sc.card(A, Battlefield, "Test Smoke Bird");
    let b = sc.card(B, Battlefield, "Test Smoke Bird");
    let c = sc.card(C, Battlefield, "Test Smoke Bird");
    let barred = sc.card(C, Battlefield, "Test Pale Cat");
    sc.counters(barred, K::PlusOne, 1);
    sc.counters(a, K::PlusOne, 1);
    sc.card(B, Battlefield, "Test Reflection");
    sc.card(B, Battlefield, "Test Witness Bell");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(call)).join(" ");
    assert!(
        text.contains("each player may put three +1/+1 counters")
            && text.contains("Goad each creature"),
        "{text}"
    );
    s.pass_all().pass_all();
    assert_eq!(s.who(), A);
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseForCounters {
            kind: K::PlusOne,
            count: 3
        }
    );
    assert_eq!(s.options(), [OptionDesc::Card { card: a }]);
    s.respond(Response::Pick(Vec::new()));
    assert_eq!(s.who(), B);
    assert_eq!(s.options(), [OptionDesc::Card { card: b }]);
    choose(&mut s, b);
    assert_eq!(s.who(), C);
    assert_eq!(s.options(), [OptionDesc::Card { card: c }]);
    assert_eq!(
        player_view(&s.st, C).public_choices,
        [(A, vec![]), (B, vec![b])]
    );
    assert_eq!(s.st.object(b).counters_of(K::PlusOne), 0);
    s.st = load_json(&save_json(&s.st)).unwrap();
    choose(&mut s, c);
    for (id, count, goaded) in [
        (a, 1, false),
        (b, 6, true),
        (c, 3, true),
        (barred, 1, false),
    ] {
        assert_eq!(s.st.object(id).counters_of(K::PlusOne), count);
        assert_eq!(
            s.st.object(id).goaded,
            if goaded { vec![A] } else { vec![] }
        );
    }
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 26);
}
#[test]
fn a_prohibition_or_an_empty_pool_means_nobody_has_to_choose() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Test Twilight Feast");
    let id = sc.card(B, Battlefield, "Test Pale Cat");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert!(s.st.stack.is_empty() && s.st.object(id).goaded.is_empty());
    assert_eq!(s.st.object(id).counters_of(K::PlusOne), 0);
}
#[test]
fn reject_partial_chains_and_different_scopes() {
    for (script, old, new) in [
        (BARGAIN, "You,Planeswalker.YouCtrl", "You"),
        (BARGAIN, "UntilYourNextTurn", "EndOfTurn"),
        (BARGAIN, "ChosenCardController", "ChosenCard"),
        (BARGAIN, "Creature.RememberedPlayerCtrl", "Creature.YouCtrl"),
        (CALL, "MinAmount$ 0", "MinAmount$ 1"),
        (CALL, "Placer$ Controller", "Placer$ You"),
        (CALL, "Creature.ChosenCard", "Creature"),
        (CALL, "CounterNum$ 3", "CounterNum$ 0"),
        (CALL, "Defined$ Remembered", "Defined$ ChosenCard"),
        (CALL, "ClearRemembered$ True", "ClearRemembered$ False"),
        (VISITOR, "StartingWith$ You", "StartingWith$ Player"),
        (VISITOR, "Artifact.YouDontCtrl", "Artifact.YouCtrl"),
        (VISITOR, "Optional$ True", "Optional$ False"),
        (VISITOR, "Defined$ ChosenCard", "Defined$ Remembered"),
        (VISITOR, "ClearChosenCard$ True", "ClearChosenCard$ False"),
    ] {
        let bad = script.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1352. The duration follows each player who chooses to pay.
const BARGAIN: &str = "Name:Test Spring Bargain\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Ask | TriggerDescription$ Text.\n\
 SVar:Ask:DB$ ChooseCard | Defined$ Player | Amount$ 1 | MinAmount$ 0 | Choices$ Creature | ControlledByPlayer$ Chooser | SubAbility$ Feed\n\
 SVar:Feed:DB$ PutCounterAll | Placer$ Controller | ValidCards$ Creature.ChosenCard | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Bind\n\
 SVar:Bind:DB$ Effect | RememberObjects$ ChosenCardController | StaticAbilities$ Restrict | Duration$ UntilYourNextTurn | SubAbility$ Finish\n\
 SVar:Restrict:Mode$ CantAttack | ValidCard$ Creature.RememberedPlayerCtrl | Target$ You,Planeswalker.YouCtrl | Description$ Text.\n\
 SVar:Finish:DB$ Cleanup | ClearChosenCard$ True\nOracle:Text.";
const SHIELD: &str = "Name:Test Spring Shield\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Spring Siege\nManaCost:1\nTypes:Battle Siege\nDefense:3\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Spring Sage\nManaCost:no cost\nColors:blue\nTypes:Creature Wizard\nPT:1/2\nOracle:";
const RUNNER: &str =
    "Name:Test Spring Runner\nManaCost:0\nTypes:Creature Elk\nPT:3/1\nK:Haste\nOracle:Text.";

fn bargain_setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[BARGAIN, SHIELD, SIEGE, RUNNER, BIRD, COLD, DOUBLE], &[]),
        1352,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Battlefield, "Test Spring Bargain");
    sc
}
fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..60 {
        if s.st.turn.active == p && s.st.turn.step == step {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers => s.respond(Response::Pick(vec![])),
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("never reached {step:?}");
}

#[test]
fn cr_611_2c_attack_restriction_follows_the_player_including_new_and_stolen_creatures() {
    use engine_core::actions::{GameAction, execute};
    let mut sc = bargain_setup();
    let walker = sc.card(A, Battlefield, "Test Spring Shield");
    sc.counters(walker, K::LOYALTY, 4);
    let battle = sc.card(C, Battlefield, "Test Spring Siege");
    sc.counters(battle, K::DEFENSE, 3);
    let bird = sc.card(B, Battlefield, "Test Smoke Bird");
    sc.card(B, Battlefield, "Test Reflection");
    sc.card(B, Hand, "Test Spring Runner");
    let mut s = Script::new(sc.build());
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: A })
        .pass_all()
        .pass_all();
    assert_eq!(s.who(), B);
    choose(&mut s, bird);
    assert_eq!(s.st.object(bird).counters_of(K::PlusOne), 2);
    assert_eq!(s.st.lasting.len(), 1);
    assert_eq!(s.st.lasting[0].affected_player, Some(B));
    let card = s.st.object(battle).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source: battle,
            controller: C,
            affected: vec![bird],
            effects: vec![card_model::ContinuousEffect::GainControl],
            until_end_of_turn: false,
            card,
        },
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    advance(&mut s, B, Step::PrecombatMain);
    s.cast("Test Spring Runner").pay().pass_all();
    let attacker = s.find(B, Battlefield, "Test Spring Runner").unwrap();
    advance(&mut s, B, Step::DeclareAttackers);
    assert!(!s.has(|_, o| *o
        == OptionDesc::Attack {
            attacker,
            defender: A
        }));
    assert!(!s.has(|_, o| *o
        == OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker: walker
        }));
    assert!(s.has(|_, o| *o
        == OptionDesc::Attack {
            attacker,
            defender: C
        }));
    assert!(s.has(|_, o| *o == OptionDesc::AttackBattle { attacker, battle }));
    advance(&mut s, C, Step::DeclareAttackers);
    assert!(s.has(|_, o| *o
        == OptionDesc::Attack {
            attacker: bird,
            defender: A
        }));
    assert!(s.has(|_, o| *o
        == OptionDesc::AttackPlaneswalker {
            attacker: bird,
            planeswalker: walker
        }));
    assert_eq!(s.st.lasting.len(), 1);
    advance(&mut s, A, Step::Upkeep);
    assert!(s.st.lasting.is_empty());
}

#[test]
fn cr_118_12_only_players_taking_the_placement_are_restricted() {
    let mut sc = bargain_setup();
    let own = sc.card(A, Battlefield, "Test Smoke Bird");
    let other = sc.card(B, Battlefield, "Test Smoke Bird");
    sc.card(B, Battlefield, "Test Pale Cat");
    sc.card(C, Battlefield, "Test Smoke Bird");
    let mut s = Script::new(sc.build());
    let text =
        rules_text(s.st.card_def(s.find(A, Battlefield, "Test Spring Bargain").unwrap())).join(" ");
    assert!(
        text.contains("planeswalkers you control until your next turn"),
        "{text}"
    );
    s.pass_all().pass_all();
    choose(&mut s, own);
    assert_eq!(s.options(), [OptionDesc::Card { card: other }]);
    choose(&mut s, other);
    assert_eq!(s.who(), C);
    assert!(s.st.lasting.is_empty());
    assert_eq!(s.st.object(other).counters_of(K::PlusOne), 0);
    s.respond(Response::Pick(vec![]));
    assert_eq!(
        s.st.lasting
            .iter()
            .map(|e| e.affected_player)
            .collect::<Vec<_>>(),
        [Some(A), Some(B)]
    );
    for id in [own, other] {
        assert_eq!(s.st.object(id).counters_of(K::PlusOne), 1);
        assert!(s.st.object(id).goaded.is_empty());
    }
}
