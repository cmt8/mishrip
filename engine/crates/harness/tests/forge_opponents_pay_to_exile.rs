//! D-2471. CR 119.4, 121.5, 202.3e, 608.2c, 701.20a, 704.4.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, client::Seat,
    player_view, seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Coin Market";
const MARKET:&str="Name:Test Coin Market
Types:Enchantment
ManaCost:3 R
T:Mode$ Phase | ValidPlayer$ You | Phase$ Upkeep | Execute$ Go | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Go:DB$ RepeatEach | RepeatPlayers$ Opponent | RepeatSubAbility$ Show | StartingWith$ Opponent
SVar:Show:DB$ PeekAndReveal | NoPeek$ True | RememberRevealed$ True | PeekAmount$ 1 | SubAbility$ Offer
SVar:Offer:DB$ ChangeZone | Defined$ Remembered | Origin$ Library | Destination$ Exile | UnlessPayer$ Remembered | UnlessSwitched$ True | UnlessCost$ PayLife<Value> | ForgetChanged$ True | SubAbility$ Take
SVar:Take:DB$ ChangeZone | Origin$ Library | Destination$ Hand | Defined$ Remembered | ForgetChanged$ True
SVar:Value:Remembered$CardManaCost
Oracle:Reveal a card. Each opponent may pay life equal to that card's mana value.";
const FOUR: &str = "Test Coin Bird";
const TWO: &str = "Test Coin Frog";
const BIRD: &str = "Name:Test Coin Bird\nTypes:Creature Bird\nManaCost:3 G\nPT:2/2\nOracle:";
const FROG: &str = "Name:Test Coin Frog\nTypes:Creature Frog\nManaCost:X 1 U\nPT:2/2\nOracle:";
const SAFE: &str = "Name:Test Last Chance\nTypes:Artifact\nManaCost:4\nR:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | Layer$ CantHappen | ValidLoseReason$ LifeReachedZero | Description$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Locked Gate\nTypes:Artifact\nManaCost:3\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Open Gate\nTypes:Instant\nManaCost:0\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Destroy target enchantment.";

fn setup(cards: &[&str], life_c: i32, locks: &[PlayerId]) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[MARKET, BIRD, FROG, LOCK, REMOVE, SAFE], &[]),
        2471,
    );
    sc.turn(A, Step::End);
    for p in [A, C, D] {
        sc.library(p, "Forest", 2);
    }
    sc.life(C, life_c);
    if life_c <= 0 {
        sc.card(C, Battlefield, "Test Last Chance");
    }
    for &p in locks {
        sc.card(p, Battlefield, "Test Locked Gate");
    }
    let id = sc.card(B, Battlefield, NAME);
    let rules = rules_text(sc.st.card_def(id)).join(" ");
    assert!(
        rules.contains("each opponent in turn order") && rules.contains("mana value"),
        "{rules}"
    );
    sc.card(B, Hand, "Test Open Gate");
    let mut ids: Vec<_> = cards
        .iter()
        .rev()
        .map(|name| sc.card(B, Library, name))
        .collect();
    ids.reverse();
    let mut game = Script::new(sc.build());
    game.pass_all();
    assert_eq!(game.st.turn.step, Step::Upkeep);
    assert_eq!(game.st.stack.len(), 1);
    (game, ids)
}

fn check(s: &Script, actor: PlayerId, price: u32, id: ObjectId) {
    assert_eq!((s.who(), s.kind()), (actor, ChoiceKind::PayUnlessCost));
    assert!(if price == 0 {
        s.options() == [OptionDesc::Accept, OptionDesc::Decline]
    } else {
        matches!(s.options(),[OptionDesc::PayCost{cost},OptionDesc::Decline] if cost.life==price)
    });
    for p in [A, B, C, D] {
        let view = player_view(&s.st, p);
        assert_eq!(view.decision.is_some(), p == actor);
        assert_eq!(view.revealed.len(), 1);
        assert_eq!(view.revealed[0].id, id);
    }
    let view = seat_view(&s.st, Seat::Spectator);
    assert!(view.decision.is_none());
    assert_eq!(view.revealed.len(), 1);
    assert_eq!(view.revealed[0].id, id);
}

fn pay(s: &mut Script, yes: bool) {
    s.pick("life offer", |_, o| {
        if yes {
            matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    });
}

#[test]
fn each_seat_sees_only_the_current_card_and_payment_can_resume() {
    let (mut s, cards) = setup(&[FOUR, TWO, "Forest", "Island"], 7, &[A]);
    s.pass_all();
    check(&s, C, 4, cards[0]);
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![2])).is_err());
    assert_eq!(before, s.st.state_hash());
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        pay(game, true);
        assert_eq!(game.st.player(C).life, 3);
        assert!(game.find(B, Exile, FOUR).is_some());
        check(game, D, 2, cards[1]);
        pay(game, false);
        assert!(game.find(B, Hand, TWO).is_some());
        check(game, A, 0, cards[2]);
        let life = game.st.player(A).life;
        pay(game, true);
        assert_eq!(game.st.player(A).life, life);
        assert!(game.find(B, Exile, "Forest").is_some());
        assert_eq!(game.st.player(B).drawn_this_turn, 0);
        assert_eq!(game.st.zones.list(Library, B), &cards[3..]);
        assert!(player_view(&game.st, C).revealed.is_empty());
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 3);
}

#[test]
fn impossible_positive_price_goes_to_hand_but_zero_can_be_declined() {
    let (mut s, cards) = setup(&[FOUR, TWO, "Forest"], 3, &[D]);
    s.pass_all();
    check(&s, A, 0, cards[2]);
    assert!(s.find(B, Hand, FOUR).is_some() && s.find(B, Hand, TWO).is_some());
    pay(&mut s, false);
    assert!(s.find(B, Hand, "Forest").is_some());
    assert_eq!(s.st.player(C).life, 3);
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 3);
}

#[test]
fn paying_all_life_waits_for_the_remaining_opponents_and_stops_at_empty_library() {
    let (mut s, cards) = setup(&[FOUR, TWO], 4, &[]);
    s.pass_all();
    pay(&mut s, true);
    check(&s, D, 2, cards[1]);
    assert_eq!(s.st.player(C).life, 0);
    assert!(s.st.in_game(C));
    pay(&mut s, false);
    assert!(!s.st.in_game(C));
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 2);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
}

#[test]
fn paying_zero_is_available_at_nonpositive_life_despite_a_life_lock() {
    for life in [0, -2] {
        let (mut s, cards) = setup(&["Forest"], life, &[C]);
        s.pass_all();
        check(&s, C, 0, cards[0]);
        pay(&mut s, true);
        assert_eq!(s.st.player(C).life, life);
        assert!(s.find(B, Exile, "Forest").is_some());
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}

#[test]
fn removing_the_enchantment_does_not_end_the_trigger() {
    let (mut s, cards) = setup(&[FOUR], 7, &[]);
    let id = s.find(B, Battlefield, NAME).unwrap();
    s.cast("Test Open Gate").target_object(id).pass_all();
    assert!(s.find(B, Graveyard, NAME).is_some());
    s.pass_all();
    check(&s, C, 4, cards[0]);
    pay(&mut s, false);
    assert!(s.find(B, Hand, FOUR).is_some());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn decline_different_loops_prices_and_fallbacks() {
    for (old, new) in [
        ("StartingWith$ Opponent", "StartingWith$ You"),
        ("PeekAmount$ 1", "PeekAmount$ 2"),
        ("UnlessSwitched$ True", "UnlessSwitched$ False"),
        ("UnlessPayer$ Remembered", "UnlessPayer$ You"),
        ("Remembered$CardManaCost", "Number$2"),
        ("Destination$ Hand", "Destination$ Graveyard"),
        ("ForgetChanged$ True", "ForgetChanged$ False"),
        ("NoPeek$ True", "NoPeek$ True | Optional$ True"),
    ] {
        let bad = MARKET.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
