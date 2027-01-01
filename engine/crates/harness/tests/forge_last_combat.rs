//! D-2348. The previous actual combat, including those inserted this turn.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Fickle Raven";
const BIRD:&str="Name:Test Fickle Raven
ManaCost:0
Types:Creature Bird
PT:0/4
K:Haste
K:Vigilance
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | Execute$ Select | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Select:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent+!IsRemembered | Random$ True | ChooseSubAbility$ Urge | CantChooseSubAbility$ Rest
SVar:Urge:DB$ Effect | Defined$ Self | StaticAbilities$ Rule | Duration$ UntilEndOfCombat
SVar:Rule:Mode$ MustAttack | ValidCreature$ Card.EffectSource | MustAttack$ ChosenPlayer | Description$ Text.
SVar:Rest:DB$ Tap | Defined$ Self | SubAbility$ Forget
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Reset | Static$ True
SVar:Reset:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Write
SVar:Write:DB$ Pump | RememberObjects$ TriggeredDefendingPlayer
T:Mode$ Phase | Phase$ EndCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Forget | IsPresent$ Card.!attackedThisTurn+Self | Static$ True
SVar:Forget:DB$ Cleanup | ClearChosenPlayer$ True | ClearRemembered$ True
Oracle:Haste, vigilance. At the beginning of combat on your turn, choose an opponent at random excluding previous attacks. This creature attacks that player this combat if able. Otherwise tap this creature.";
const PAIR: &str = "Name:Test Raven Flight\nManaCost:0\nTypes:Instant\nA:SP$ AddPhase | ExtraPhase$ Combat | FollowedBy$ Main2 | ConditionPhases$ Main1,Main2 | SpellDescription$ Text.\nOracle:Text.";
const SHIELD: &str = "Name:Test Nest Ward\nManaCost:3\nTypes:Enchantment\nS:Mode$ CantAttack | ValidCard$ Creature | Target$ You | Description$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Nest Keeper\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TAX: &str = "Name:Test Nest Toll\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 2 | Description$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Nest Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Nest Call\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(n: u8, seed: u64) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[BIRD, PAIR, SHIELD, WALKER, TAX, TAKE, RETURN], &[]),
        seed,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in 0..n {
        sc.library(PlayerId(p), "Forest", 12);
    }
    let id = sc.card(A, Battlefield, NAME);
    (sc, id)
}
fn until(s: &mut Script, player: PlayerId, step: Step) {
    for _ in 0..120 {
        match s.kind() {
            ChoiceKind::Priority if (s.st.turn.active, s.st.turn.step) == (player, step) => return,
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            kind => panic!("unexpected {kind:?}"),
        };
    }
    panic!("missed {step:?}");
}
fn duty(s: &Script, id: ObjectId) -> Vec<PlayerId> {
    player_view(&s.st, B)
        .battlefield
        .into_iter()
        .find(|o| o.id == id)
        .unwrap()
        .attack_this_combat
}
fn begin(s: &mut Script, id: ObjectId) -> Vec<PlayerId> {
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
    assert_eq!(s.st.stack.len(), 1);
    assert!(duty(s, id).is_empty());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    duty(s, id)
}
fn attack(s: &mut Script, id: ObjectId, p: PlayerId) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(
        s.options(),
        &[OptionDesc::Attack {
            attacker: id,
            defender: p
        }]
    );
    s.respond(Response::Pick(vec![0]));
}

#[test]
fn consecutive_combats_exclude_direct_attacks_even_at_zero_power_and_preserve_replay() {
    let mut first = Vec::new();
    for seed in 0..8 {
        let (mut sc, id) = scene(3, seed);
        sc.card(A, Hand, "Test Raven Flight");
        let mut s = Script::new(sc.build());
        s.cast("Test Raven Flight").pay().pass_all();
        let p = begin(&mut s, id)[0];
        first.push(p);
        assert!(s.events.contains(&Event::RandomDefenderChosen {
            object: id,
            player: p
        }));
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            attack(g, id, p);
            until(g, A, Step::PostcombatMain);
            assert!(duty(g, id).is_empty());
            assert_eq!(g.st.player(p).life, 40);
            g.st = load_json(&save_json(&g.st)).unwrap();
            let other = if p == B { C } else { B };
            assert_eq!(begin(g, id), [other]);
            attack(g, id, other);
        }
    }
    assert!(first.contains(&B) && first.contains(&C));
}

#[test]
fn no_other_opponent_taps_then_the_empty_combat_clears_the_record() {
    let (mut sc, id) = scene(2, 2348);
    sc.card(A, Hand, "Test Raven Flight");
    let mut s = Script::new(sc.build());
    s.cast("Test Raven Flight").pay().pass_all();
    assert_eq!(begin(&mut s, id), [B]);
    attack(&mut s, id, B);
    until(&mut s, A, Step::PostcombatMain);
    assert!(begin(&mut s, id).is_empty());
    assert!(s.st.object(id).tapped);
    until(&mut s, A, Step::PrecombatMain);
    assert!(!s.st.object(id).tapped);
    assert_eq!(begin(&mut s, id), [B]);
}

#[test]
fn an_unattackable_player_is_eligible_and_their_planeswalker_does_not_count() {
    let (mut sc, id) = scene(2, 2348);
    sc.card(B, Battlefield, "Test Nest Ward");
    let walker = sc.card(B, Battlefield, "Test Nest Keeper");
    sc.counters(walker, CounterKind::LOYALTY, 5);
    sc.card(A, Hand, "Test Raven Flight");
    let mut s = Script::new(sc.build());
    s.cast("Test Raven Flight").pay().pass_all();
    assert_eq!(begin(&mut s, id), [B]);
    s.pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    s.pick("attack walker", |_, o| {
        matches!(o, OptionDesc::AttackPlaneswalker { .. })
    });
    until(&mut s, A, Step::PostcombatMain);
    assert_eq!(begin(&mut s, id), [B]);
    assert!(!s.st.object(id).tapped);
}

#[test]
fn paying_to_attack_the_chosen_opponent_is_optional() {
    let (mut sc, id) = scene(2, 2348);
    sc.card(B, Battlefield, "Test Nest Toll");
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    assert_eq!(begin(&mut s, id), [B]);
    s.pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    s.respond(Response::Pick(vec![]));
    until(&mut s, A, Step::PostcombatMain);
    assert!(duty(&s, id).is_empty());
}

#[test]
fn new_objects_and_new_controllers_use_their_own_history() {
    for steals in [false, true] {
        let (mut sc, id) = scene(2, 2348);
        sc.card(B, Hand, "Test Nest Theft");
        sc.cards(A, Hand, &["Test Raven Flight", "Test Nest Call"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Raven Flight").pay().pass_all();
        assert_eq!(begin(&mut s, id), [B]);
        attack(&mut s, id, B);
        until(&mut s, A, Step::PostcombatMain);
        if steals {
            s.pass()
                .cast("Test Nest Theft")
                .target_object(id)
                .pass_all();
            until(&mut s, B, Step::PrecombatMain);
            assert_eq!(begin(&mut s, id), [A]);
        } else {
            s.cast("Test Nest Call")
                .target_object(id)
                .pass_all()
                .cast(NAME)
                .pay()
                .pass_all();
            let new = s.find(A, Battlefield, NAME).unwrap();
            assert_ne!(id, new);
            assert_eq!(begin(&mut s, new), [B]);
        }
    }
}

#[test]
fn reject_other_fallbacks_live_conditions_and_tracking_shapes() {
    for (from, to) in [
        ("Random$ True", "Random$ False"),
        ("DB$ Tap", "DB$ Untap"),
        ("Duration$ UntilEndOfCombat", "Duration$ EndOfTurn"),
        ("MustAttack$ ChosenPlayer", "MustAttack$ You"),
        ("Static$ True", "Static$ False"),
        ("TriggeredDefendingPlayer", "TriggeredAttacker"),
    ] {
        assert!(
            !forge_test_blockers(&BIRD.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
