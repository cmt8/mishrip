//! D-2329. See docs/rules-notes/d2329-chosen-coin-batch.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    actions::{ActionResult, GameAction, execute},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FLYER:&str="Name:Test Coin Rider
ManaCost:2 U
Types:Creature Bird
PT:2/3
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Pick | TriggerDescription$ Text.
SVar:Pick:DB$ ChooseNumber | Defined$ You | Min$ 1 | Max$ 5 | SubAbility$ Batch
SVar:Batch:DB$ FlipCoin | Amount$ Count | WinSubAbility$ Prize | LoseSubAbility$ Sting | RememberNumber$ Wins | SubAbility$ Bonus
SVar:Prize:DB$ Draw | Defined$ You | NumCards$ Wins
SVar:Sting:DB$ DealDamage | NumDmg$ Blow | Defined$ You
SVar:Bonus:DB$ Effect | StaticAbilities$ Waive | Stackable$ False | ConditionCheckSVar$ Tally | ConditionSVarCompare$ EQ5 | SubAbility$ Clear
SVar:Waive:Mode$ Continuous | Affected$ Card.nonLand+YouOwn | MayPlay$ True | MayPlayWithoutManaCost$ True | AffectedZone$ Hand | Description$ Text.
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:Count:Count$ChosenNumber
SVar:Tally:Count$RememberedNumber
SVar:Blow:SVar$Losses/Times.2
Oracle:Text.";
const FREE: &str = "Name:Test Feast\nManaCost:9 G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const TITHE: &str = "Name:Test Levy\nManaCost:9 G\nTypes:Instant\nA:SP$ GainLife | Cost$ 9 G Discard<1/Card> | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const X: &str = "Name:Test Patience\nManaCost:X U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const KILL: &str = "Name:Test Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn game(leave: bool, hand: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FLYER, FREE, TITHE, X, KILL], &[]),
        2329,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    let source = sc.card(A, Battlefield, "Test Coin Rider");
    sc.cards(A, Hand, hand);
    sc.cards(B, Hand, &["Test Feast", "Test Fall"]);
    sc.card(A, Graveyard, "Test Feast");
    let mut s = Script::new(sc.build());
    s.pass_all().pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==source),
    );
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    if leave {
        s.pass().cast("Test Fall").target_object(source).pass_all();
        assert!(!s.st.objects.contains_key(&source));
    }
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCoinCount, A));
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 1, max: 5 });
    s
}

fn call(s: &mut Script, win: bool) {
    assert_eq!(s.kind(), ChoiceKind::CallCoin);
    let mut st = s.st.clone();
    let heads = matches!(
        execute(&mut st, GameAction::Random { below: 2 }),
        ActionResult::Random(0)
    );
    s.respond(Response::Pick(vec![usize::from(heads != win)]));
}

fn all_wins(s: &mut Script, n: u32) {
    s.respond(Response::Number(n));
    for _ in 0..n {
        call(s, true);
    }
    assert!(s.st.stack.is_empty());
}

#[test]
fn public_choice_and_each_call_survive_a_save_and_tallies_apply_after_the_last_flip() {
    let mut s = game(false, &["Test Feast"]);
    let hash = s.st.state_hash();
    for n in [0, 6] {
        assert!(engine_core::step(&mut s.st, Response::Number(n)).is_err());
        assert_eq!(s.st.state_hash(), hash);
    }
    let mark = s.events.len();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Number(4));
        assert_eq!(
            g.count(|e| matches!(e,Event::NumbersRevealed{choices,..} if choices==&[(A,4)])),
            1
        );
        for win in [false, true, false, true] {
            assert_eq!(g.st.player(A).life, 40);
            assert_eq!(g.st.zones.list(Hand, A).len(), 1);
            call(g, win);
        }
        assert_eq!(g.st.player(A).life, 36);
        assert_eq!(g.st.zones.list(Hand, A).len(), 3);
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::DamageDealt {
                    amount: 4,
                    combat: false,
                    ..
                }
            )),
            1
        );
        assert!(!g.can_cast_with("Test Feast"));
    }
    assert_eq!(&s.events[mark..], replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn smaller_perfect_batches_do_not_earn_the_hand_price() {
    for n in 1..=4 {
        let mut s = game(false, &["Test Feast"]);
        all_wins(&mut s, n);
        assert_eq!(s.st.zones.list(Hand, A).len(), n as usize + 1);
        assert_eq!(s.st.player(A).life, 40);
        assert!(!s.can_cast_with("Test Feast"));
    }
}

#[test]
fn five_wins_after_source_departure_grant_only_the_controllers_hand_until_cleanup() {
    let mut s = game(true, &["Test Feast", "Test Feast"]);
    all_wins(&mut s, 5);
    assert_eq!(s.st.zones.list(Hand, A).len(), 7);
    assert!(!s.can_cast("Test Feast"));
    assert!(s.can_cast_with("Test Feast"));
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::CastWith { .. }))
            .count(),
        2
    );
    s.pass();
    assert_eq!(s.who(), B);
    assert!(!s.can_cast_with("Test Feast"));
    s.pass();
    assert_eq!(s.who(), A);
    s.cast_with("Test Feast").pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert!(s.can_cast_with("Test Feast"));
    for _ in 0..18 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    s.pass();
    assert_eq!(s.who(), A);
    assert!(!s.can_cast_with("Test Feast"));
}

#[test]
fn free_x_is_zero_and_mandatory_additional_costs_still_apply() {
    let mut s = game(true, &["Test Patience", "Test Levy"]);
    all_wins(&mut s, 5);
    s.cast_with("Test Patience");
    assert_eq!(s.st.stack.last().unwrap().x, 0);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 40);
    s.cast_with("Test Levy");
    assert_eq!(s.options().len(), 5);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert_eq!(s.st.player(A).life, 44);
    assert!(s.find(A, Graveyard, "Forest").is_some());
}

#[test]
fn reject_wrong_tally_threshold_or_scope() {
    assert!(forge_test_blockers(FLYER).is_empty());
    for bad in [
        FLYER.replace("Min$ 1", "Min$ 0"),
        FLYER.replace("Max$ 5", "Max$ 6"),
        FLYER.replace("NumCards$ Wins", "NumCards$ Losses"),
        FLYER.replace("Losses/Times.2", "Wins/Times.2"),
        FLYER.replace("RememberNumber$ Wins", "RememberNumber$ Losses"),
        FLYER.replace("ConditionSVarCompare$ EQ5", "ConditionSVarCompare$ GE4"),
        FLYER.replace("AffectedZone$ Hand", "AffectedZone$ Exile"),
        FLYER.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
