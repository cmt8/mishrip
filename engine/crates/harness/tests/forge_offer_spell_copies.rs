//! D-1445. See docs/rules-notes/d1445-offer-spell-copies.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Circular Echo";
const OFFER:&str="Name:Test Circular Echo
ManaCost:0
Types:Instant
A:SP$ RepeatEach | ValidTgts$ Instant,Sorcery | TgtZone$ Stack | RepeatSubAbility$ Mimic | RepeatPlayers$ Player.Opponent | SubAbility$ Return | RepeatOptionalForEachPlayer$ True | RepeatOptionalMessage$ Join? | SpellDescription$ Text.
SVar:Mimic:DB$ CopySpellAbility | Defined$ Targeted | Controller$ Remembered | MayChooseTarget$ True | RememberCopies$ True
SVar:Return:DB$ CopySpellAbility | Defined$ Targeted | Amount$ X | MayChooseTarget$ True | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
SVar:X:PlayerCountRememberedController$Amount/Plus.1
Oracle:You may choose new targets. Copy an additional time for each participating opponent.";
const BURN: &str = "Name:Test Scorch\nManaCost:0\nTypes:Sorcery\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const REST: &str = "Name:Test Shade\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const UNIQUE: &str = "Name:Test Unique Glow\nManaCost:0\nTypes:Instant\nS:Mode$ CantBeCopied | ValidCard$ Card.Self | EffectZone$ Stack | Description$ Text.\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Quiet\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const ELF: &str = "Name:Test Root Elf\nManaCost:0\nTypes:Creature Elf\nPT:1/2\nOracle:";
const EXTRA:&str="Name:Test Repeater
ManaCost:0
Types:Artifact
R:Event$ CopySpell | ValidPlayer$ You | ActiveZones$ Battlefield | ValidSpell$ Spell | ReplaceWith$ Another | Description$ Text.
SVar:Another:DB$ ReplaceEffect | VarName$ Amount | VarValue$ More
SVar:More:ReplaceCount$Amount/Plus.1
Oracle:If you would copy a spell one or more times, instead copy it that many times plus an additional time. You may choose new targets for the additional copy.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[OFFER, BURN, REST, UNIQUE, DENY, ELF, EXTRA], &[]),
        1445,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            "Test Shade",
            "Test Scorch",
            "Test Root Elf",
            "Test Unique Glow",
            "Test Quiet",
        ],
    );
    sc.cards(B, Hand, &[NAME, "Test Quiet"]);
    sc
}
fn decide(s: &mut Script, p: PlayerId, yes: bool) {
    assert_eq!(
        (s.who(), s.kind()),
        (p, ChoiceKind::MayCopySpell { is_copy: false })
    );
    s.pick("offer", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
fn controllers(s: &Script) -> Vec<PlayerId> {
    s.st.stack.iter().map(|x| x.controller).collect()
}
#[test]
fn the_active_opponent_copies_and_retargets_before_the_other_decides() {
    let mut s = Script::new(setup().build());
    let text = rules_text(s.st.card_def(s.find(B, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("target instant or sorcery spell") && text.contains("for each opponent"),
        "{text}"
    );
    s.cast("Test Scorch").target_player(B).pass();
    let original = s.st.stack[0].id;
    s.cast(NAME).target_object(original).pass_all();
    decide(&mut s, A, true);
    assert_eq!(s.who(), A);
    assert_eq!(
        s.count(|e| matches!(e,Event::CopiedOnStack{original:id,..} if *id==original)),
        1
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let previous = g.events.len();
        g.target_player(C);
        assert_eq!(
            g.st.stack.last().unwrap().all_targets().next(),
            Some(&Target::Player(C))
        );
        decide(g, C, true);
        assert_eq!(g.who(), C);
        g.target_player(B);
        for p in [C, C, A] {
            assert_eq!(g.who(), B);
            g.target_player(p);
        }
        assert_eq!(controllers(g), [A, A, C, B, B, B]);
        assert_eq!(
            g.events[previous..]
                .iter()
                .filter(|e| matches!(e,Event::CopiedOnStack{original:id,..} if *id==original))
                .count(),
            4
        );
        g.pass_all();
        assert_eq!(g.st.player(A).life, 38);
        g.pass_all().pass_all().pass_all();
        assert_eq!(g.st.player(C).life, 36);
        assert_eq!(g.st.player(B).life, 38);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(C).life, 34);
        assert_eq!(g.st.player(B).life, 36);
        assert!(g.st.stack.is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn count_copiers_once_even_with_extra_copies_and_add_to_the_final_batch_only_once() {
    let mut sc = setup();
    for p in [A, B, C] {
        sc.card(p, Battlefield, "Test Repeater");
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Shade");
    let original = s.st.stack[0].id;
    s.cast(NAME).target_object(original).pass_all();
    decide(&mut s, B, true);
    assert_eq!(
        s.count(|e| matches!(e, Event::CopiedOnStack { controller: B, .. })),
        2
    );
    s.st = load_json(&save_json(&s.st)).unwrap();
    decide(&mut s, C, false);
    assert_eq!(controllers(&s), [A, B, B, A, A, A]);
    for _ in 0..6 {
        s.pass_all();
    }
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [52, 46, 40]);
}
#[test]
fn all_decline_but_the_base_copy_remains_and_the_target_can_be_a_copy() {
    let mut s = Script::new(setup().build());
    s.cast("Test Shade");
    let original = s.st.stack[0].id;
    s.cast(NAME).target_object(original).pass_all();
    decide(&mut s, B, false);
    decide(&mut s, C, false);
    assert_eq!(controllers(&s), [A, A]);
    let copy = s.st.stack[1].id;
    s.pass().cast(NAME).target_object(copy).pass_all();
    for p in [A, C] {
        assert_eq!(
            (s.who(), s.kind()),
            (p, ChoiceKind::MayCopySpell { is_copy: true })
        );
        s.pick("decline", |_, o| *o == OptionDesc::Decline);
    }
    assert_eq!(controllers(&s), [A, A, B]);
    assert_eq!(
        s.count(|e| matches!(e,Event::CopiedOnStack{original,..} if *original==copy)),
        1
    );
}
#[test]
fn later_copiers_may_target_the_already_placed_spell_copies() {
    let mut s = Script::new(setup().build());
    s.cast("Test Root Elf");
    let elf = s.st.stack[0].id;
    s.cast("Test Quiet").target_object(elf).pass();
    let deny = s.st.stack[1].id;
    s.cast(NAME);
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Object(elf)
    }));
    s.target_object(deny).pass_all();
    decide(&mut s, A, true);
    s.target_object(elf);
    let first = s.st.stack.last().unwrap().id;
    decide(&mut s, C, true);
    let second = s.st.stack.last().unwrap().id;
    s.target_object(first);
    assert_eq!(s.who(), B);
    s.target_object(second)
        .target_object(deny)
        .target_object(first);
    assert_eq!(controllers(&s), [A, A, A, C, B, B, B]);
    for _ in 0..4 {
        s.pass_all();
    }
    assert!(s.find(A, Battlefield, "Test Root Elf").is_some());
}
#[test]
fn illegal_or_uncopyable_target_never_offers_a_copy() {
    for forbidden in [false, true] {
        let mut s = Script::new(setup().build());
        let target = if forbidden {
            "Test Unique Glow"
        } else {
            "Test Shade"
        };
        s.cast(target).pass();
        let original = s.st.stack[0].id;
        s.cast(NAME).target_object(original);
        if !forbidden {
            s.cast("Test Quiet").target_object(original).pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.stack.len(), usize::from(forbidden));
        assert_eq!(
            s.count(|e| matches!(e, Event::CopiedOnStack { .. } | Event::MayChosen { .. })),
            0
        );
    }
}
#[test]
fn only_the_linked_optional_opponents_then_controller_count_is_supported() {
    for (from, to) in [
        ("RepeatPlayers$ Player.Opponent", "RepeatPlayers$ Player"),
        ("TgtZone$ Stack", "TgtZone$ Battlefield"),
        (
            "RepeatOptionalForEachPlayer$ True",
            "RepeatOptionalForEachPlayer$ False",
        ),
        ("Amount/Plus.1", "Amount/Plus.2"),
        ("RememberCopies$ True", "RememberCopies$ False"),
        ("Instant,Sorcery", "Instant"),
        ("Controller$ Remembered", "Controller$ You"),
        ("MayChooseTarget$ True", "MayChooseTarget$ False"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(
            !forge_test_blockers(&OFFER.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}

// D-2554. A public vote on one announced target, shared by
// ordinary counter, copy, replacement and retargeting rules.
const POLL: &str = "Test Council Echo";
const ECHO:&str="Name:Test Council Echo
ManaCost:0
Types:Instant
A:SP$ Vote | ValidTgts$ Instant,Sorcery | TgtZone$ Stack | TargetType$ Spell | Defined$ Player | Choices$ Stop,Mirror | VoteTiedAbility$ Mirror | SpellDescription$ Text.
SVar:Stop:DB$ Counter | Defined$ Targeted | SpellDescription$ Denial
SVar:Mirror:DB$ CopySpellAbility | Defined$ Targeted | MayChooseTarget$ True | SpellDescription$ Duplication
Oracle:Choose target instant or sorcery spell. Starting with you, each player votes for denial or duplication. You may choose new targets for the copy.";
const VOICE: &str = "Name:Test Council Voice\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ You | AdditionalVote$ 1 | Description$ Text.\nOracle:Text.";
const UNSTOPPABLE: &str = "Name:Test Council Gift\nManaCost:0\nTypes:Instant\nR:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:This spell can't be countered.";

fn spell_poll(n: u8) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(
            &[
                ECHO,
                BURN,
                REST,
                UNIQUE,
                DENY,
                ELF,
                EXTRA,
                VOICE,
                UNSTOPPABLE,
            ],
            &[],
        ),
        2554,
    );
    for p in 0..n {
        sc.library(PlayerId(p), "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Hand,
        &[
            "Test Scorch",
            "Test Shade",
            "Test Quiet",
            "Test Root Elf",
            "Test Unique Glow",
            "Test Council Gift",
        ],
    );
    sc.card(B, Hand, POLL);
    sc
}
fn vote(g: &mut Script, voter: PlayerId, deny: bool) {
    use engine_core::decision::VoteWord::{Denial, Duplication};
    assert_eq!(g.who(), voter);
    assert_eq!(g.kind(), ChoiceKind::Vote { optional: false });
    let word = if deny { Denial } else { Duplication };
    g.pick("vote", |_, o| *o == OptionDesc::Vote { word });
}

#[test]
fn a_tie_copies_and_the_poll_controller_can_retarget_on_another_players_turn() {
    use engine_core::{
        client::Seat,
        decision::{Ballot, VoteWord},
        seat_view,
    };
    let mut g = Script::new(spell_poll(2).build());
    g.cast("Test Scorch").target_player(B).pass();
    let spell = g.st.stack[0].id;
    g.cast(POLL).target_object(spell).pass_all();
    vote(&mut g, B, true);
    assert_eq!(
        seat_view(&g.st, Seat::Spectator).public_votes,
        [(B, Ballot::Word(VoteWord::Denial))]
    );
    let mut reload = Script::new(load_json(&save_json(&g.st)).unwrap());
    for g in [&mut g, &mut reload] {
        vote(g, A, false);
        assert_eq!(g.who(), B);
        g.target_player(A);
        assert_eq!(controllers(g), [A, B]);
        g.pass_all();
        assert_eq!((g.st.player(A).life, g.st.player(B).life), (38, 40));
        g.pass_all();
        assert_eq!((g.st.player(A).life, g.st.player(B).life), (38, 38));
    }
    assert_eq!(g.st.state_hash(), reload.st.state_hash());
}

#[test]
fn a_majority_counters_unless_prohibited_and_never_falls_back_to_copying() {
    for (spell, immune) in [("Test Shade", false), ("Test Council Gift", true)] {
        let mut sc = spell_poll(2);
        sc.card(A, Battlefield, "Test Council Voice");
        let mut g = Script::new(sc.build());
        g.cast(spell).pass().cast(POLL).target(spell).pass_all();
        vote(&mut g, B, false);
        vote(&mut g, A, true);
        vote(&mut g, A, true);
        assert_eq!(g.st.stack.len(), usize::from(immune));
        if immune {
            g.pass_all();
        }
        assert_eq!(g.st.player(A).life, if immune { 43 } else { 40 });
        assert_eq!(g.count(|e| matches!(e, Event::CopiedOnStack { .. })), 0);
    }
}

#[test]
fn duplication_uses_existing_replacements_and_copy_prohibitions() {
    for (spell, can_copy) in [("Test Shade", true), ("Test Unique Glow", false)] {
        let mut sc = spell_poll(3);
        sc.card(B, Battlefield, "Test Repeater");
        let mut g = Script::new(sc.build());
        g.cast(spell).pass().cast(POLL).target(spell).pass_all();
        vote(&mut g, B, false);
        vote(&mut g, C, true);
        vote(&mut g, A, false);
        if can_copy {
            assert_eq!(controllers(&g), [A, B, B]);
            g.pass_all().pass_all();
            assert_eq!(g.st.player(B).life, 46);
        }
        assert_eq!(controllers(&g), [A]);
    }
}

#[test]
fn no_vote_if_the_only_target_leaves_or_no_stack_spell_qualifies() {
    let mut g = Script::new(spell_poll(2).build());
    g.cast("Test Root Elf").pass();
    assert!(!g.can_cast(POLL));
    g.pass()
        .cast("Test Shade")
        .pass()
        .cast(POLL)
        .target("Test Shade")
        .pass()
        .cast("Test Quiet")
        .target("Test Shade")
        .pass_all()
        .pass_all();
    assert!(g.st.stack.is_empty());
    assert_eq!(g.count(|e| matches!(e, Event::Voted { .. })), 0);
}

#[test]
fn public_spell_ballot_requires_the_expected_tie_and_shared_target() {
    assert!(forge_test_blockers(ECHO).is_empty());
    for (from, to) in [
        ("VoteTiedAbility$ Mirror", "VoteTiedAbility$ Stop"),
        ("MayChooseTarget$ True", "MayChooseTarget$ False"),
        ("ValidTgts$ Instant,Sorcery", "ValidTgts$ Card"),
        ("TargetType$ Spell", "TargetType$ Ability"),
        ("Defined$ Targeted", "Defined$ Self"),
        ("SpellDescription$ Denial", "SpellDescription$ Duplication"),
    ] {
        assert!(
            !forge_test_blockers(&ECHO.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
