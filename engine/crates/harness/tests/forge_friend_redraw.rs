//! D-2332. See docs/rules-notes/d2332-friend-redraw.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, events::DamageTarget,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const REDRAW:&str="Name:Test Exchange
ManaCost:0
Types:Sorcery
A:SP$ AssignGroup | Defined$ Player | Choices$ First,Second | SpellDescription$ Text.
SVar:First:DB$ RepeatEach | RepeatPlayers$ Remembered | ClearRememberedBeforeLoop$ True | RepeatSubAbility$ Drop
SVar:Drop:DB$ Discard | Defined$ Player.IsRemembered | Mode$ Hand | RememberDiscarded$ True | SubAbility$ Fill
SVar:Fill:DB$ Draw | NumCards$ Size | Defined$ Player.IsRemembered | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:Second:DB$ RepeatEach | RepeatPlayers$ Remembered | ClearRememberedBeforeLoop$ True | RepeatSubAbility$ Hit | DamageMap$ True
SVar:Hit:DB$ DealDamage | Defined$ Player.IsRemembered | NumDmg$ Total
SVar:Size:Remembered$Amount/Plus.1
SVar:Total:Count$ValidHand Card.RememberedPlayerCtrl
Oracle:Text.";
const THIEF:&str="Name:Test Thief
ManaCost:2
Types:Enchantment
R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ Opponent | NotFirstCardInDrawStep$ True | ReplaceWith$ Take | Description$ Text.
SVar:Take:DB$ Draw | NumCards$ 1 | Defined$ You
Oracle:Text.";
const COST: &str = "Name:Test Fee\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | Cost$ 0 Discard<1/Card> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[REDRAW, THIEF, COST], &[]),
        2332,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Hand, "Test Exchange");
    sc.cards(B, Hand, &["Island", "Island"]);
    sc.cards(C, Hand, &["Island", "Mountain"]);
    sc
}

#[test]
fn redraw_counts_only_this_batch_including_the_extra_card_for_an_empty_hand() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Fee");
    let cost = sc.card(A, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast("Test Fee")
        .pick("discard", |_, o| *o == OptionDesc::Card { card: cost })
        .pass_all();
    assert_eq!(s.st.player(A).discarded_this_turn, 1);
    s.cast("Test Exchange").pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseFriends);
    let mark = s.events.len();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.respond(Response::Pick(vec![2, 0]))
            .keep_graveyard_order();
        assert!(game.st.stack.is_empty());
        assert_eq!(game.st.zones.list(Hand, A).len(), 1);
        assert_eq!(game.st.zones.list(Hand, C).len(), 3);
        assert_eq!(game.st.zones.list(Hand, B).len(), 2);
        assert_eq!(game.st.player(B).life, 38);
        assert_eq!(game.st.player(D).life, 40);
        assert_eq!(game.count(|e| matches!(e, Event::DamageDealt { .. })), 1);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    assert_eq!(&s.events[mark..], replay.events);
    let draws = replay
        .events
        .iter()
        .filter_map(|e| {
            if let Event::Drew { player, .. } = e {
                Some(*player)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(draws, [A, C, C, C]);
    let discard = replay
        .events
        .iter()
        .rposition(|e| matches!(e, Event::Discarded { .. }))
        .unwrap();
    let draw = replay
        .events
        .iter()
        .position(|e| matches!(e, Event::Drew { .. }))
        .unwrap();
    let last = replay
        .events
        .iter()
        .rposition(|e| matches!(e, Event::Drew { .. }))
        .unwrap();
    let damage = replay
        .events
        .iter()
        .position(|e| matches!(e, Event::DamageDealt { .. }))
        .unwrap();
    assert!(discard < draw && last < damage);
}

#[test]
fn measure_foe_hands_after_a_foe_takes_all_of_the_friends_draws() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Thief");
    let mut s = Script::new(sc.build());
    s.cast("Test Exchange")
        .pass_all()
        .respond(Response::Pick(vec![0, 2]))
        .keep_graveyard_order();
    assert_eq!(s.st.zones.list(Hand, A).len(), 0);
    assert_eq!(s.st.zones.list(Hand, C).len(), 0);
    assert_eq!(s.st.zones.list(Hand, B).len(), 6);
    assert_eq!(s.st.player(B).life, 34);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::DamageDealt {
                target: DamageTarget::Player(B),
                combat: false,
                amount: 6,
                ..
            }
        )),
        1
    );
}

#[test]
fn all_foes_can_include_the_controller_without_any_draws_or_discards() {
    let mut sc = scene();
    sc.card(A, Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast("Test Exchange")
        .pass_all()
        .respond(Response::Pick(vec![]));
    assert_eq!(s.st.player(A).life, 39);
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.player(C).life, 38);
    assert_eq!(s.st.player(D).life, 40);
    assert_eq!(
        s.count(|e| matches!(e, Event::Drew { .. } | Event::Discarded { .. })),
        0
    );
}
#[test]
fn reject_other_redraws_and_other_damage_counts() {
    assert!(forge_test_blockers(REDRAW).is_empty());
    for bad in [
        REDRAW.replace("Mode$ Hand", "Mode$ Random"),
        REDRAW.replace(
            "ClearRememberedBeforeLoop$ True",
            "ClearRememberedBeforeLoop$ False",
        ),
        REDRAW.replace("Remembered$Amount/Plus.1", "Remembered$Amount/Plus.2"),
        REDRAW.replace("DamageMap$ True", "DamageMap$ False"),
        REDRAW.replace("Card.RememberedPlayerCtrl", "Card.YouOwn"),
        REDRAW.replace("Defined$ Player.IsRemembered", "Defined$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
