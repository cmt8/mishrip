//! D-2476. CR 121.2c, 608.2e, 614.6, 701.24c–e, 903.9b.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Swirl";
const SWIRL:&str="Name:Test Swirl
Types:Creature Fish
PT:2/2
ManaCost:0
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Mix | TriggerDescription$ Text.
SVar:Mix:DB$ ChangeZoneAll | Origin$ Hand | Destination$ Library | Defined$ You | ForgetOtherRemembered$ True | RememberChanged$ True | Shuffle$ True | SubAbility$ Count
SVar:Count:DB$ Draw | NumCards$ N | Defined$ You | SubAbility$ Reset
SVar:Reset:DB$ Cleanup | ClearRemembered$ True
SVar:N:Remembered$Amount
Oracle:Shuffle your hand into your library, then draw that many cards.";
const DIE: &str = "T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Mix | TriggerDescription$ Text.\n";
const SHARE:&str="A:AB$ RepeatEach | Cost$ R Sac<1/CARDNAME> | RepeatPlayers$ Player | RepeatSubAbility$ MixAll | SpellDescription$ Text.
SVar:MixAll:DB$ ChangeZoneAll | Origin$ Hand | Destination$ Library | LibraryPosition$ -1 | Defined$ Player.IsRemembered | Shuffle$ True | RememberChanged$ True | SubAbility$ Refill
SVar:Refill:DB$ Draw | Defined$ Player.IsRemembered | NumCards$ N | SubAbility$ Reset
";
const KILL: &str = "Name:Test Bait\nTypes:Instant\nManaCost:0\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const LEADER: &str =
    "Name:Test Admiral\nTypes:Legendary Creature Merfolk\nManaCost:3\nPT:3/3\nOracle:";
fn scene(extra: &str) -> Scenario {
    let card = SWIRL.replace("Oracle:", &format!("{extra}Oracle:"));
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&card, KILL, LEADER], &[]),
        2476,
    );
    sc.turn(B, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 5);
    }
    sc
}
fn shuffles(s: &Script) -> Vec<PlayerId> {
    s.events
        .iter()
        .filter_map(|e| {
            if let Event::Shuffled { player } = e {
                Some(*player)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn entry_and_death_each_count_only_their_own_batch() {
    let mut sc = scene(DIE);
    sc.cards(B, Hand, &[NAME, "Forest", "Forest"]);
    sc.card(C, Hand, "Test Bait");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().pass_all();
    assert_eq!(s.st.player(B).drawn_this_turn, 2);
    s.pass()
        .cast("Test Bait")
        .target(NAME)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).drawn_this_turn, 4);
    assert_eq!(s.st.zones.list(Hand, B).len(), 2);
    assert_eq!(shuffles(&s), [B, B]);
}

#[test]
fn even_a_commander_redirected_out_of_an_otherwise_empty_hand_still_shuffles() {
    for command in [false, true] {
        let mut sc = scene("");
        sc.commander(B, Hand, "Test Admiral");
        sc.card(B, Hand, NAME);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, B));
        assert!(shuffles(&s).is_empty());
        assert!(player_view(&s.st, A).decision.is_none());
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            let choice = if command {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            };
            g.pick("commander", |_, o| *o == choice);
            assert_eq!(g.find(B, Command, "Test Admiral").is_some(), command);
            assert_eq!(g.st.player(B).drawn_this_turn, u32::from(!command));
            assert_eq!(shuffles(g), [B]);
            assert_eq!(g.st.zones.list(Hand, B).len(), usize::from(!command));
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}

#[test]
fn sacrifice_shuffles_all_hands_before_each_player_draws_in_turn_order() {
    let mut sc = scene(SHARE);
    sc.card(B, Battlefield, NAME);
    sc.card(B, Battlefield, "Mountain");
    sc.cards(B, Hand, &["Plains", "Forest"]);
    sc.commander(C, Hand, "Test Admiral");
    sc.card(A, Hand, "Swamp");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay().pass_all();
    assert!(s.find(B, Graveyard, NAME).is_some());
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::ChooseReplacement));
    s.pick("commander", |_, o| *o == OptionDesc::Accept);
    assert_eq!(shuffles(&s), [B, C, A]);
    let last = s
        .events
        .iter()
        .rposition(|e| matches!(e, Event::Shuffled { .. }))
        .unwrap();
    let first = s
        .events
        .iter()
        .position(|e| matches!(e, Event::Drew { .. }))
        .unwrap();
    assert!(last < first);
    let draws: Vec<_> = s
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
    assert_eq!(draws, [B, B, A]);
    assert!(s.find(C, Command, "Test Admiral").is_some());
    assert!(s.st.zones.list(Hand, C).is_empty());
}

#[test]
fn initial_empty_hand_still_shuffles() {
    let mut sc = scene("");
    sc.card(B, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().pass_all();
    assert_eq!(shuffles(&s), [B]);
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
}

#[test]
fn an_unrelated_or_unterminated_memory_reset_is_still_blocked() {
    for (a, b) in [
        ("Shuffle$ True", "Shuffle$ False"),
        (
            "ForgetOtherRemembered$ True",
            "ForgetOtherRemembered$ False",
        ),
        ("Origin$ Hand", "Origin$ Graveyard"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("Defined$ You", "Defined$ Player"),
    ] {
        let bad = SWIRL.replace(a, b);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
