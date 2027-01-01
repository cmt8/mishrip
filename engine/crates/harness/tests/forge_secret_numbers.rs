//! D-777. See docs/rules-notes/d777-secret-numbers.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Sealed Offers";
const OFFERS: &str = "Name:Test Sealed Offers\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChooseNumber | Defined$ Player | Secretly$ True | Highest$ Burn | NotLowest$ Empty | AILogic$ HighestLoseLife | StackDescription$ SpellDescription | SpellDescription$ Text.\n\
SVar:Burn:DB$ DealDamage | Defined$ Remembered | NumDmg$ Count$ChosenNumber\n\
SVar:Empty:DB$ Discard | Defined$ Remembered | Mode$ Hand | SubAbility$ New\n\
SVar:New:DB$ Draw | Defined$ Remembered | NumCards$ 2\nOracle:Each player secretly chooses a number 0 or greater, then all players reveal those numbers simultaneously.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[OFFERS], &[]),
        777,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
        sc.card(p, Hand, "Island");
    }
    sc.turn(B, Step::PrecombatMain);
    sc.card(B, Hand, NAME);
    sc
}
fn choose(s: &mut Script, player: PlayerId, n: u32) {
    assert_eq!(s.kind(), ChoiceKind::SecretNumber);
    assert_eq!(s.who(), player);
    assert_eq!(
        s.decision().prim,
        Primitive::PickNumber {
            min: 0,
            max: u32::MAX
        }
    );
    s.respond(Response::Number(n));
}
#[test]
fn choices_stay_private_until_the_last_player_answers() {
    let st = setup().build();
    let mut left = Script::new(st.clone());
    let mut right = Script::new(st.clone());
    for (s, n) in [(&mut left, 0), (&mut right, 4)] {
        let spell = s.find(B, Hand, NAME).unwrap();
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("secretly chooses") && text.contains("didn't choose the lowest number"),
            "{text}"
        );
        s.cast(NAME).pass_all();
        choose(s, B, n);
        choose(s, C, 4);
        assert_eq!(s.count(|e| matches!(e, Event::NumbersRevealed { .. })), 0);
    }
    for seat in [Seat::Spectator, Seat::Player(A), Seat::Player(C)] {
        assert_eq!(seat_view(&left.st, seat), seat_view(&right.st, seat));
        assert_eq!(
            EventView::new(&st, seat).redact(&left.events),
            EventView::new(&st, seat).redact(&right.events)
        );
    }
    let mut saved = Script::new(load_json(&save_json(&right.st)).unwrap());
    let mark = right.events.len();
    for g in [&mut right, &mut saved] {
        choose(g, A, 1);
        assert_eq!(g.st.player(B).life, 36);
        assert_eq!(g.st.player(C).life, 36);
        assert_eq!(g.st.player(A).life, 40);
        assert_eq!(g.st.zones.list(Hand, A).len(), 1);
        let drew: Vec<_> = g
            .events
            .iter()
            .filter_map(|e| {
                if let Event::Drew { player, .. } = e {
                    Some(*player)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(drew, [B, B, C, C]);
        let reveal = g
            .events
            .iter()
            .position(|e| matches!(e, Event::NumbersRevealed { .. }))
            .unwrap();
        let damage = g
            .events
            .iter()
            .position(|e| matches!(e, Event::DamageDealt { .. }))
            .unwrap();
        let discard = g
            .events
            .iter()
            .position(|e| matches!(e, Event::Discarded { .. }))
            .unwrap();
        let draw = g
            .events
            .iter()
            .position(|e| matches!(e, Event::Drew { .. }))
            .unwrap();
        assert!(reveal < damage && damage < discard && discard < draw);
    }
    let public = EventView::new(&st, Seat::Spectator).redact(&right.events);
    assert!(
        public.iter().any(
            |e| matches!(e,Event::NumbersRevealed{choices,..}if *choices==[(B,4),(C,4),(A,1)])
        )
    );
    assert_eq!(right.st.state_hash(), saved.st.state_hash());
    assert_eq!(&right.events[mark..], saved.events);
}
#[test]
fn everyone_tying_including_at_zero_discards_nothing() {
    for n in [0, 5] {
        let mut s = Script::new(setup().build());
        s.cast(NAME).pass_all();
        for p in [B, C, A] {
            choose(&mut s, p, n);
        }
        for p in [A, B, C] {
            assert_eq!(s.st.player(p).life, 40 - n as i32);
        }
        assert_eq!(
            s.count(|e| matches!(e, Event::DamageDealt { .. })),
            if n == 0 { 0 } else { 3 }
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::Discarded { .. } | Event::Drew { .. })),
            0
        );
    }
}
#[test]
fn tied_lowest_keep_their_hand_and_lethal_damage_waits_for_resolution() {
    let mut s = Script::new(setup().build());
    s.cast(NAME).pass_all();
    choose(&mut s, B, 1);
    choose(&mut s, C, u32::MAX);
    choose(&mut s, A, 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::Discarded { player: C, .. })),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: C, .. })), 2);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 2);
    assert!(!s.st.in_game(C));
}
#[test]
fn reject_other_comparisons_draw_counts_and_public_chains() {
    for text in [
        OFFERS.replace("NotLowest$", "Lowest$"),
        OFFERS.replace("NumCards$ 2", "NumCards$ X"),
        OFFERS.replace("Secretly$ True", "Secretly$ False"),
        OFFERS.replace("Count$ChosenNumber", "3"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
