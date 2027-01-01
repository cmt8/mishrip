//! D-697. CR 701.38. Players vote during resolution, in a public order.
use engine_core::client::{EventView, Seat};
use engine_core::decision::{
    Ballot,
    VoteWord::{self, *},
};
use engine_core::events::Event;
use engine_core::layers::controller_of;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, seat_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const BID: &str = "Name:Test Hourglass Auction\nManaCost:0\nTypes:Instant\n\
A:SP$ Vote | Defined$ Player | Choices$ Again,Riches | EachVote$ True | SubAbility$ Finish | SpellDescription$ Text.\n\
SVar:Again:DB$ AddTurn | Defined$ You | NumTurns$ 1\n\
SVar:Riches:DB$ ChooseCard | Defined$ You | Choices$ Permanent.RememberedPlayerOwn | Mandatory$ True | SubAbility$ Take\n\
SVar:Take:DB$ GainControl | Defined$ ChosenCard | NewController$ You\n\
SVar:Finish:DB$ ChangeZone | Origin$ Stack | Destination$ Exile\nOracle:Text.";
const EXILE: &str = "Name:Test Town Ballot\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Vote | Defined$ Player | VoteSubAbility$ Send | VoteCard$ Permanent.nonLand+YouDontCtrl | VoteMessage$ vote | SpellDescription$ Text.\n\
SVar:Send:DB$ ChangeZone | Defined$ Remembered | Origin$ Battlefield | Destination$ Exile\nOracle:Text.";
const BOOK: &str = "Name:Test Scholar Ballot\nManaCost:0\nTypes:Instant\n\
A:SP$ Vote | Defined$ Player | Choices$ Again,Learn | VoteTiedAbility$ Learn | SpellDescription$ Text.\n\
SVar:Again:DB$ AddTurn | Defined$ You | NumTurns$ 1\n\
SVar:Learn:DB$ Draw | Defined$ You | NumCards$ 3\nOracle:Text.";
const DOUBLE: &str = "Name:Test Extra Voice\nManaCost:2\nTypes:Artifact\nS:Mode$ Continuous | Affected$ You | AdditionalVote$ 1 | Description$ Text.\nOracle:Text.";
const MAYBE: &str = "Name:Test Guest Voice\nManaCost:2\nTypes:Artifact\nS:Mode$ Continuous | Affected$ You | AdditionalOptionalVote$ 1 | Description$ Text.\nOracle:Text.";
const GUARD: &str =
    "Name:Test Invisible Guard\nManaCost:1 G\nTypes:Creature Elf\nPT:2/2\nK:Shroud\nOracle:Text.";
const STEAL: &str = "Name:Test Borrow Goods\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | NewController$ You | SpellDescription$ Text.\nOracle:Text.";

fn setup(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[BID, EXILE, BOOK, DOUBLE, MAYBE, GUARD, STEAL], &[]),
        697,
    );
    for p in 0..n {
        sc.library(PlayerId(p), "Forest", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn word(s: &mut Script, p: PlayerId, word: VoteWord) {
    assert_eq!(s.who(), p);
    assert!(matches!(s.kind(), ChoiceKind::Vote { .. }));
    s.pick("vote", |_, o| *o == OptionDesc::Vote { word });
}
fn object(s: &mut Script, p: PlayerId, id: ObjectId) {
    assert_eq!(s.who(), p);
    s.pick("permanent", |_, o| *o == OptionDesc::Card { card: id });
}
fn turns(s: &Script) -> Vec<(PlayerId, u32)> {
    seat_view(&s.st, Seat::Spectator)
        .extra_turns
        .into_iter()
        .map(|t| (t.player, t.count))
        .collect()
}

#[test]
fn the_controller_starts_even_out_of_turn_and_prior_votes_survive_save_and_replay() {
    let mut sc = setup(3);
    sc.card(B, Hand, "Test Hourglass Auction");
    let prize = sc.card(C, Battlefield, "Test Invisible Guard");
    sc.card(B, Battlefield, "Test Extra Voice");
    let st = sc.build();
    let mut spectator = EventView::new(&st, Seat::Spectator);
    let mut s = Script::new(st);
    s.pass().cast("Test Hourglass Auction");
    assert!(seat_view(&s.st, Seat::Spectator).public_votes.is_empty());
    s.pass_all();
    word(&mut s, B, Time);
    assert!(!s.options().contains(&OptionDesc::Decline));
    assert!(!s.events.iter().any(|e| matches!(e, Event::Voted { .. })));
    word(&mut s, B, Time);
    assert_eq!(s.who(), C);
    let prompt = harness::text::decision_prompt(&seat_view(&s.st, Seat::Player(C)), s.decision());
    assert_eq!(prompt.matches("voted for Time").count(), 2, "{prompt}");
    for seat in [Seat::Player(A), Seat::Spectator] {
        assert_eq!(
            seat_view(&s.st, seat).public_votes,
            [(B, Ballot::Word(Time)); 2]
        );
    }
    word(&mut s, C, Money);
    let mark = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        word(g, A, Money);
        assert_eq!(turns(g), [(B, 2)]);
        assert_eq!(g.kind(), ChoiceKind::ChooseVotedOwner { voter: C });
        assert_eq!(g.options(), &[OptionDesc::Card { card: prize }]);
        object(g, B, prize);
        assert_eq!(g.kind(), ChoiceKind::Priority, "empty owner skipped");
        assert_eq!(controller_of(&g.st, prize), B);
        assert!(g.find(B, Exile, "Test Hourglass Auction").is_some());
        assert!(seat_view(&g.st, Seat::Spectator).public_votes.is_empty());
    }
    assert_eq!(&s.events[mark..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert!(spectator.redact(&s.events).contains(&Event::Voted {
        player: B,
        votes: vec![Ballot::Word(Time); 2]
    }));
}

#[test]
fn money_uses_ownership_and_each_vote_creates_an_independent_choice() {
    let mut sc = setup(3);
    let land = sc.card(B, Battlefield, "Forest");
    let guard = sc.card(B, Battlefield, "Test Invisible Guard");
    let foreign = sc.card(C, Battlefield, "Plains");
    sc.card(B, Battlefield, "Test Guest Voice");
    sc.card(C, Hand, "Test Borrow Goods");
    sc.card(A, Hand, "Test Hourglass Auction");
    let mut s = Script::new(sc.build());
    s.pass()
        .pass()
        .cast("Test Borrow Goods")
        .target_object(land)
        .pass_all();
    assert_eq!(controller_of(&s.st, land), C);
    s.cast("Test Hourglass Auction").pass_all();
    word(&mut s, A, Time);
    word(&mut s, B, Money);
    assert_eq!(s.kind(), ChoiceKind::Vote { optional: true });
    word(&mut s, B, Money);
    word(&mut s, C, Time);
    assert!(!s.options().contains(&OptionDesc::Card { card: foreign }));
    object(&mut s, A, land);
    assert!(
        s.options().contains(&OptionDesc::Card { card: land }),
        "ownership has not changed"
    );
    object(&mut s, A, guard);
    assert_eq!(controller_of(&s.st, land), A);
    assert_eq!(controller_of(&s.st, guard), A);
    assert_eq!(turns(&s), [(A, 2)]);
}

#[test]
fn extra_votes_can_split_and_an_optional_vote_can_be_declined_but_no_one_can_abstain() {
    for optional in [false, true] {
        let mut sc = setup(2);
        sc.card(A, Hand, "Test Scholar Ballot");
        sc.card(B, Battlefield, "Test Guest Voice");
        let mut s = Script::new(sc.build());
        s.cast("Test Scholar Ballot").pass_all();
        word(&mut s, A, Time);
        assert_eq!(s.kind(), ChoiceKind::Vote { optional: false });
        assert!(!s.options().contains(&OptionDesc::Decline));
        word(&mut s, B, Knowledge);
        assert_eq!(s.kind(), ChoiceKind::Vote { optional: true });
        if optional {
            word(&mut s, B, Time);
            assert_eq!(turns(&s), [(A, 1)]);
            assert!(s.st.zones.list(Hand, A).is_empty());
        } else {
            s.pick("decline extra", |_, o| *o == OptionDesc::Decline);
            assert!(turns(&s).is_empty());
            assert_eq!(s.st.zones.list(Hand, A).len(), 3);
        }
    }
}

#[test]
fn object_eligibility_is_relative_to_the_controller_and_all_tied_winners_leave_together() {
    let mut sc = setup(3);
    let mine = sc.card(A, Battlefield, "Test Invisible Guard");
    let other = sc.card(B, Battlefield, "Test Invisible Guard");
    let third = sc.card(C, Battlefield, "Test Invisible Guard");
    let extra = sc.card(C, Battlefield, "Test Extra Voice");
    let land = sc.card(B, Battlefield, "Forest");
    sc.card(A, Hand, "Test Town Ballot");
    let st = sc.build();
    let mut public = EventView::new(&st, Seat::Spectator);
    let mut s = Script::new(st);
    s.cast("Test Town Ballot").pass_all();
    for (p, id) in [(A, third), (B, other), (C, third), (C, other)] {
        assert_eq!(s.options().len(), 3);
        assert!(!s.options().contains(&OptionDesc::Card { card: mine }));
        assert!(!s.options().contains(&OptionDesc::Card { card: land }));
        assert!(s.st.still_there(other) && s.st.still_there(third));
        object(&mut s, p, id);
    }
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.st.still_there(mine) && s.st.still_there(extra) && s.st.still_there(land));
    assert!(public.redact(&s.events).contains(&Event::Voted {
        player: C,
        votes: vec![Ballot::Permanent(third), Ballot::Permanent(other)]
    }));
}

#[test]
fn no_eligible_permanents_means_no_vote_and_no_implicit_winners() {
    let mut sc = setup(2);
    sc.card(B, Battlefield, "Forest");
    sc.card(A, Hand, "Test Town Ballot");
    let mut s = Script::new(sc.build());
    s.cast("Test Town Ballot").pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.st.zones.exile.is_empty());
    assert!(!s.events.iter().any(|e| matches!(e, Event::Voted { .. })));
}

#[test]
fn incompatible_ballots_and_outcomes_stay_blocked() {
    for bad in [
        BID.replace("EachVote$ True", "EachVote$ False"),
        BID.replace("RememberedPlayerOwn", "RememberedPlayerCtrl"),
        BID.replace("NewController$ You", "NewController$ Opponent"),
        BID.replace("Mandatory$ True", "Mandatory$ False"),
        BID.replace("Destination$ Exile", "Destination$ Hand"),
        BOOK.replace("VoteTiedAbility$ Learn", "VoteTiedAbility$ Again"),
        BOOK.replace("NumCards$ 3", "NumCards$ 0"),
        EXILE.replace(
            "VoteCard$ Permanent.nonLand+YouDontCtrl",
            "VoteCard$ Permanent",
        ),
        EXILE.replace("Defined$ Player", "Defined$ Opponent"),
        EXILE.replace("Defined$ Remembered", "Defined$ Self"),
        DOUBLE.replace("AdditionalVote$ 1", "AdditionalVote$ 2"),
        MAYBE.replace("Affected$ You", "Affected$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2354. CR 701.38, 701.31a. Games without a planar deck still vote.
const WHEEL:&str="A:SP$ Discard | Mode$ Hand | RememberDiscarded$ True | SubAbility$ Gain | SpellDescription$ Text.
SVar:Gain:DB$ Mana | Produced$ R | Amount$ N | SubAbility$ Fill
SVar:Fill:DB$ Draw | NumCards$ SVar$N/Plus.1 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Space
SVar:N:Remembered$Amount";
const DRAW: &str =
    "A:SP$ Draw | ValidTgts$ Player | NumCards$ 4 | SubAbility$ Space | SpellDescription$ Text.";
const PLANAR: &str = "Test Chalk Path";
fn path(first: &str) -> String {
    format!(
        "Name:{PLANAR}
ManaCost:0
Types:Instant
{first}
SVar:Space:DB$ BlankLine | SubAbility$ Ballot
SVar:Ballot:DB$ Vote | Defined$ Player | Choices$ Walk,Storm | VoteTiedAbility$ Storm
SVar:Walk:DB$ Planeswalk
SVar:Storm:DB$ ChaosEnsues
Oracle:Text."
    )
}

#[test]
fn a_hand_redraw_uses_the_same_discard_count_for_mana_and_draws_before_voting() {
    let ash="Name:Test Sky Ash
ManaCost:2
Types:Enchantment
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Away | Description$ Text.
SVar:Away:DB$ ChangeZone | Defined$ ReplacedCard | Hidden$ True | Origin$ All | Destination$ Exile
Oracle:Text.";
    let spell = path(WHEEL);
    assert!(
        forge_test_blockers(&spell).is_empty(),
        "{:?}",
        forge_test_blockers(&spell)
    );
    for (cards, replace) in [(0, false), (2, false), (2, true)] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[&spell, ash, DOUBLE], &[]),
            2354,
        );
        sc.turn(A, Step::PrecombatMain);
        for player in [A, B, C] {
            sc.library(player, "Island", 10);
        }
        let id = sc.card(B, Hand, PLANAR);
        for _ in 0..cards {
            sc.card(B, Hand, "Forest");
        }
        if replace {
            sc.card(A, Battlefield, "Test Sky Ash");
        }
        sc.card(B, Battlefield, "Test Extra Voice");
        let mut s = Script::new(sc.build());
        let words = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("planeswalk or chaos") && words.contains("discarded this way"),
            "{words}"
        );
        let rng = s.st.rng.clone();
        s.pass().cast(PLANAR);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all().keep_graveyard_order();
        assert_eq!(
            s.count(|e| matches!(e, Event::Discarded { player: B, .. })),
            cards
        );
        assert_eq!(s.st.zones.hands[B.index()].len(), cards + 1);
        assert_eq!(
            s.st.player(B).mana_pool.amounts[engine_core::mana::ManaType::Red.index()],
            cards as u32
        );
        if cards > 0 {
            assert!(
                s.find(B, if replace { Exile } else { Graveyard }, "Forest")
                    .is_some()
            );
        }
        word(&mut s, B, Planeswalk);
        word(&mut s, B, Chaos);
        assert_eq!(
            seat_view(&s.st, Seat::Spectator).public_votes,
            [(B, Ballot::Word(Planeswalk)), (B, Ballot::Word(Chaos))]
        );
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            word(g, C, Chaos);
            word(g, A, Planeswalk);
            assert_eq!(g.kind(), ChoiceKind::Priority);
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.rng, rng);
            assert_eq!(g.count(|e| matches!(e, Event::DiceRolled { .. })), 0);
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
        assert_eq!(s.count(|e| matches!(e, Event::Voted { .. })), 3);
    }
}

#[test]
fn an_ordinary_draw_keeps_its_target_and_all_players_still_vote() {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&path(DRAW)], &[]),
        2354,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Island", 10);
    sc.card(A, Hand, PLANAR);
    let mut s = Script::new(sc.build());
    s.cast(PLANAR).target_player(B).pass_all();
    assert_eq!(s.st.zones.hands[B.index()].len(), 4);
    assert_eq!(s.kind(), ChoiceKind::Vote { optional: false });
    word(&mut s, A, Planeswalk);
    word(&mut s, B, Planeswalk);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Voted { .. })), 2);
}

#[test]
fn a_separator_cannot_hide_another_instruction_or_an_unlinked_tie() {
    for bad in [
        path(DRAW).replace("VoteTiedAbility$ Storm", "VoteTiedAbility$ Walk"),
        path(DRAW).replace("Defined$ Player", "Defined$ Opponent"),
        path(DRAW).replace("DB$ Planeswalk", "DB$ Planeswalk | SubAbility$ Space"),
        path(DRAW).replace("DB$ ChaosEnsues", "DB$ Draw"),
        path(WHEEL).replace("SVar$N/Plus.1", "SVar$N/Plus.2"),
        path(WHEEL).replace("Remembered$Amount", "Count$Valid Creature"),
        path(WHEEL).replace("RememberDiscarded$ True", "RememberDiscarded$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
