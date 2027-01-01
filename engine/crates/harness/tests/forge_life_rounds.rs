//! D-2543. Life paid each round is distinct from the later simultaneous token event.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, player_view,
    players::can_pay_life, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json, script::Script,
};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Lantern Chorus";
const SPELL:&str="Name:Test Lantern Chorus
Types:Instant
ManaCost:0
A:SP$ Repeat | RepeatCheckSVar$ Skips | RepeatSVarCompare$ LTSeats | RepeatSubAbility$ Reset | SubAbility$ Create | SpellDescription$ Text.
SVar:Reset:DB$ StoreSVar | Type$ Number | SVar$ Skips | Expression$ 0 | SubAbility$ Round
SVar:Round:DB$ RepeatEach | RepeatPlayers$ Player | StartingWith$ You | RepeatSubAbility$ Ask
SVar:Ask:DB$ ChooseNumber | Max$ Health | Defined$ Remembered | SubAbility$ Pass | ListTitle$ Offer
SVar:Pass:DB$ StoreSVar | Type$ CountSVar | SVar$ Skips | Expression$ Skips/Plus.1 | ConditionCheckSVar$ X | ConditionSVarCompare$ EQ0 | SubAbility$ Contribute
SVar:Contribute:DB$ StoreSVar | Type$ AdditiveForEach | SVar$ EachPlayer | Expression$ X | ConditionCheckSVar$ X | UnlessCost$ PayLife<X> | UnlessSwitched$ True | UnlessPayer$ Remembered | UnlessResolveSubs$ WhenNotPaid | SubAbility$ Decline
SVar:Decline:DB$ StoreSVar | Type$ CountSVar | SVar$ Skips | Expression$ Skips/Plus.1 | ConditionCheckSVar$ X | ConditionSVarCompare$ GE1
SVar:Create:DB$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Make | ChangeZoneTable$ True | SubAbility$ End
SVar:Make:DB$ Token | TokenScript$ test_candle | TokenOwner$ Remembered | TokenAmount$ Total
SVar:End:DB$ StoreSVar | SVar$ Skips | Type$ Number | Expression$ 0 | SubAbility$ Tidy
SVar:Tidy:DB$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Zero
SVar:Zero:DB$ StoreSVar | Type$ Number | SVar$ EachPlayer | Expression$ 0
SVar:Skips:Number$0
SVar:Seats:PlayerCountPlayers$Amount
SVar:Health:PlayerCountRemembered$LifeTotal
SVar:Total:PlayerCountRemembered$SVarAmount
SVar:X:Count$ChosenNumber
Oracle:Text.";
const TOKEN: &str =
    "Name:Test Candle\nManaCost:no cost\nTypes:Artifact Creature Construct\nPT:1/1\nOracle:Text.";
const LOCK: &str = "Name:Test Lantern Lock\nManaCost:2\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Lantern Pair\nManaCost:2\nTypes:Artifact\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | EffectOnly$ True | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";

fn start(permanents: &[(PlayerId, &str)]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, LOCK, DOUBLE], &[("test_candle", TOKEN)]),
        2543,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 3);
        sc.life(p, 7);
    }
    for &(p, name) in permanents {
        sc.card(p, Battlefield, name);
    }
    let id = sc.card(B, Hand, NAME);
    let text = rules_text(sc.st.card_def(id)).join(" ");
    assert!(
        text.contains("each player") && text.contains("until no one pays"),
        "{text}"
    );
    let mut g = Script::new(sc.build());
    g.pass().cast(NAME).pay().pass_all();
    g
}
fn pay(s: &mut Script, p: PlayerId, paid: u32, n: u32) {
    assert_eq!(
        (s.kind(), s.who()),
        (ChoiceKind::PayLifeForTokens { paid }, p)
    );
    let max = s.st.player(p).life as u32;
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
    assert_eq!(s.count(|e| matches!(e, Event::TokenCreated { .. })), 0);
    for q in [A, B, C] {
        assert_eq!(player_view(&s.st, q).decision.is_some(), q == p);
    }
    s.respond(Response::Number(n));
}
fn created(s: &Script) -> [usize; 3] {
    [A, B, C].map(|p| s.count(|e| matches!(e,Event::TokenCreated{controller,..} if *controller==p)))
}
#[test]
fn controller_starts_each_round_and_passing_is_not_permanent() {
    let mut s = start(&[(A, "Test Lantern Pair")]);
    pay(&mut s, B, 0, 3);
    assert_eq!(s.st.player(B).life, 4);
    pay(&mut s, C, 0, 0);
    pay(&mut s, A, 0, 0);
    pay(&mut s, B, 3, 0);
    // Three consecutive passes spanning a round boundary do not end the process.
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pay(g, C, 0, 1);
        pay(g, A, 0, 2);
        pay(g, B, 3, 1);
        pay(g, C, 1, 0);
        pay(g, A, 2, 0);
        pay(g, B, 4, 0);
        pay(g, C, 1, 0);
        pay(g, A, 2, 0);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(created(g), [4, 4, 1]);
        assert_eq!([A, B, C].map(|p| g.st.player(p).life), [5, 3, 6]);
        for &id in &g.st.zones.battlefield {
            let o = g.st.object(id);
            if o.is_token {
                assert_eq!(o.owner, o.controller);
            }
        }
        assert!(g.st.stack.is_empty());
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn life_lock_skips_the_offer_and_zero_life_waits_for_state_based_actions() {
    let mut s = start(&[(C, "Test Lantern Lock")]);
    pay(&mut s, B, 0, 7);
    assert_eq!(s.st.player(B).life, 0);
    assert!(s.st.in_game(B));
    pay(&mut s, A, 0, 1);
    pay(&mut s, A, 1, 0);
    assert_eq!(created(&s), [1, 7, 0]);
    assert!(!s.st.in_game(B));
    assert_eq!(s.st.player(C).life, 7);
}
#[test]
fn empty_first_round_and_oversized_payments() {
    let mut s = start(&[]);
    let before = s.st.state_hash();
    assert!(can_pay_life(&s.st, B, 7));
    for n in [8, i32::MAX as u32 + 1, u32::MAX] {
        assert!(!can_pay_life(&s.st, B, n));
        assert!(engine_core::step(&mut s.st, Response::Number(n)).is_err());
        assert_eq!(before, s.st.state_hash());
    }
    for p in [B, C, A] {
        pay(&mut s, p, 0, 0);
    }
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(created(&s), [0, 0, 0]);
    assert_eq!(s.count(|e| matches!(e, Event::LifeChanged { .. })), 0);
}
#[test]
fn reject_changes_to_order_prices_accumulation_or_cleanup() {
    let check = |card: &str| forge_test_blockers_with_tokens(card, &[("test_candle", TOKEN)]);
    assert_eq!(check(SPELL), Vec::<String>::new());
    for (from, to) in [
        ("LTSeats", "LESeats"),
        ("StartingWith$ You", "StartingWith$ Opponent"),
        ("Max$ Health", "Max$ 4"),
        ("PayLife<X>", "PayLife<1>"),
        ("SVar$ EachPlayer", "SVar$ Skips"),
        ("ConditionSVarCompare$ EQ0", "ConditionSVarCompare$ GE1"),
        ("ChangeZoneTable$ True", "ChangeZoneTable$ False"),
        ("TokenOwner$ Remembered", "TokenOwner$ You"),
        ("PlayerCountRemembered$SVarAmount", "Number$1"),
        ("Expression$ 0", "Expression$ 1"),
    ] {
        assert!(!check(&SPELL.replace(from, to)).is_empty(), "{from}");
    }
}
