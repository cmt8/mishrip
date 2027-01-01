//! CR 701.38, D-2553. Separate collection from public reveal.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId,
    client::{EventView, Seat},
    decision::Ballot,
    events::{DamageTarget, Event},
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Closed Ballot";
const VERDICT:&str="Name:Test Closed Ballot
ManaCost:0
Types:Instant
A:SP$ Vote | Defined$ Player | Secretly$ True | VotePlayer$ Other | StoreVoteNum$ True | SubAbility$ Penalize | SpellDescription$ Text.
SVar:Penalize:DB$ RepeatEach | RepeatPlayers$ Opponent | RepeatSubAbility$ Harm | AmountFromVotes$ True | SubAbility$ Reward
SVar:Harm:DB$ DamageAll | NumDmg$ SVar$Votes/Times.2 | ValidCards$ Creature.RememberedPlayerCtrl | ValidPlayers$ Remembered
SVar:Reward:DB$ RepeatEach | RepeatPlayers$ You | RepeatSubAbility$ Gain | AmountFromVotes$ True
SVar:Gain:DB$ Draw | Defined$ Remembered | NumCards$ Votes
Oracle:Each player secretly votes for another player.";
const DOUBLE: &str = "Name:Test Double Ballot\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ You | AdditionalVote$ 1 | Description$ Text.\nOracle:Text.";
const MAYBE: &str = "Name:Test Spare Ballot\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ You | AdditionalOptionalVote$ 1 | Description$ Text.\nOracle:Text.";
const FOX: &str =
    "Name:Test Ballot Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/8\nK:Shroud\nOracle:Shroud";

fn scene(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[VERDICT, DOUBLE, MAYBE, FOX], &[]),
        2553,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in 0..n {
        sc.library(PlayerId(p), "Forest", 12);
    }
    sc
}

fn vote(g: &mut Script, from: PlayerId, to: PlayerId) {
    assert_eq!(g.kind(), ChoiceKind::SecretVote { optional: false });
    assert_eq!(g.who(), from);
    assert!(!g.options().contains(&OptionDesc::Player { player: from }));
    assert!(!g.options().contains(&OptionDesc::Decline));
    g.pick("secret ballot", |_, o| {
        *o == OptionDesc::Player { player: to }
    });
}

#[test]
fn different_ballots_are_indistinguishable_to_every_later_voter_and_spectator() {
    let mut sc = scene(4);
    sc.card(B, Hand, NAME);
    let mut g = Script::new(sc.build());
    g.pass().cast(NAME).pass_all();
    let mut other = Script::new(g.st.clone());
    vote(&mut g, A, B);
    vote(&mut other, A, C);
    for (from, to) in [(B, A), (C, A), (D, A)] {
        if from == C {
            other = Script::new(load_json(&save_json(&other.st)).unwrap());
        }
        assert_eq!(g.decision(), other.decision());
        for seat in [Seat::Player(from), Seat::Spectator] {
            let view = seat_view(&g.st, seat);
            assert!(view.public_votes.is_empty());
            assert_eq!(view, seat_view(&other.st, seat));
        }
        assert_eq!(g.count(|e| matches!(e, Event::Voted { .. })), 0);
        vote(&mut g, from, to);
        vote(&mut other, from, to);
    }
    assert_eq!(g.count(|e| matches!(e, Event::Voted { .. })), 4);
    assert_eq!(g.st.zones.list(Hand, B).len(), 1);
    assert!(other.st.zones.list(Hand, B).is_empty());
    assert_eq!(g.st.player(A).life, 34);
    assert_eq!(g.st.player(C).life, 40);
    assert_eq!(other.st.player(C).life, 38);
}

#[test]
fn extra_votes_stay_private_across_reload_then_reveal_before_damage() {
    let mut sc = scene(3);
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, "Test Double Ballot");
    sc.card(B, Battlefield, "Test Spare Ballot");
    let protected = sc.card(A, Battlefield, "Test Ballot Fox");
    let fox = sc.card(C, Battlefield, "Test Ballot Fox");
    let st = sc.build();
    let mut spectator = EventView::new(&st, Seat::Spectator);
    let mut g = Script::new(st);
    g.cast(NAME).pass_all();
    vote(&mut g, A, C);
    vote(&mut g, A, C);
    vote(&mut g, B, C);
    assert_eq!(g.kind(), ChoiceKind::SecretVote { optional: true });
    assert!(seat_view(&g.st, Seat::Player(C)).public_votes.is_empty());
    assert!(
        !spectator
            .redact(&g.events)
            .iter()
            .any(|e| matches!(e, Event::Voted { .. }))
    );
    let mark = g.events.len();
    let mut loaded = Script::new(load_json(&save_json(&g.st)).unwrap());
    for g in [&mut g, &mut loaded] {
        g.pick("skip extra", |_, o| *o == OptionDesc::Decline);
        assert_eq!(g.count(|e| matches!(e, Event::Voted { .. })), 0);
        vote(g, C, A);
        assert_eq!(g.st.object(fox).damage_marked, 6);
        assert_eq!(g.st.object(protected).damage_marked, 0);
        assert_eq!(g.st.player(C).life, 34);
        assert_eq!(g.st.zones.list(Hand, A).len(), 1);
        assert!(g.st.stack.is_empty());
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::DamageDealt {
                    target: DamageTarget::Player(C),
                    amount: 6,
                    ..
                }
            )),
            1
        );
    }
    assert_eq!(&g.events[mark..], loaded.events);
    assert_eq!(g.st.state_hash(), loaded.st.state_hash());
    let public = spectator.redact(&g.events[mark..]);
    let damage = public
        .iter()
        .position(|e| matches!(e, Event::DamageDealt { .. }))
        .unwrap();
    let ballots = public[..damage]
        .iter()
        .filter_map(|e| match e {
            Event::Voted { player, votes } => Some((*player, votes.clone())),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        ballots,
        [
            (A, vec![Ballot::Player(C); 2]),
            (B, vec![Ballot::Player(C)]),
            (C, vec![Ballot::Player(A)])
        ]
    );
}

#[test]
fn an_optional_vote_may_be_split() {
    let mut sc = scene(3);
    sc.card(A, Hand, NAME);
    sc.card(C, Battlefield, "Test Spare Ballot");
    let mut g = Script::new(sc.build());
    g.cast(NAME).pass_all();
    vote(&mut g, A, B);
    vote(&mut g, B, A);
    vote(&mut g, C, A);
    assert_eq!(g.kind(), ChoiceKind::SecretVote { optional: true });
    assert!(!g.options().contains(&OptionDesc::Player { player: C }));
    g.pick("vote again", |_, o| *o == OptionDesc::Player { player: B });
    assert_eq!(g.st.player(B).life, 36);
    assert_eq!(g.st.zones.list(Hand, A).len(), 2);
}

#[test]
fn changed_secret_ballots_and_recipients_stay_blocked() {
    assert!(forge_test_blockers(VERDICT).is_empty());
    for (from, to) in [
        ("Secretly$ True", "Secretly$ False"),
        ("VotePlayer$ Other", "VotePlayer$ Player"),
        ("AmountFromVotes$ True", "AmountFromVotes$ False"),
        ("Times.2", "Times.0"),
        ("RepeatPlayers$ Opponent", "RepeatPlayers$ Player"),
        ("Creature.RememberedPlayerCtrl", "Creature.YouCtrl"),
        ("Defined$ Remembered", "Defined$ You"),
        ("NumCards$ Votes", "NumCards$ 1"),
    ] {
        assert!(
            !forge_test_blockers(&VERDICT.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
