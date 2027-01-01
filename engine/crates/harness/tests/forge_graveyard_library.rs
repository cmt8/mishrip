//! D-766. See docs/rules-notes/d766-graveyard-library.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view, players,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BEAR: &str = "Name:Test Tide Bear\nManaCost:0\nTypes:Creature Bear\nPT:1/1\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Put | TriggerDescription$ Text.\n\
SVar:Put:DB$ ChangeZoneAll | ValidTgts$ Player | TargetMin$ 0 | TargetMax$ 1 | ChangeType$ Card | Origin$ Graveyard | Destination$ Library | LibraryPosition$ -1 | RandomOrder$ True\nOracle:Text.";
const FLOW: &str = "Name:Test Tide Flow\nManaCost:X\nTypes:Sorcery\n\
A:SP$ ChangeZoneAll | ChangeType$ Card.YouOwn | Origin$ Graveyard | Destination$ Library | Shuffle$ True | SubAbility$ Cards | UseAllOriginZones$ True | ConditionCheckSVar$ X | ConditionSVarCompare$ GE3 | SpellDescription$ Text.\n\
SVar:Cards:DB$ Draw | NumCards$ X | SubAbility$ Ready\n\
SVar:Ready:DB$ Untap | UntapUpTo$ True | UntapType$ Land | Amount$ 1 | SubAbility$ Raise | ConditionCheckSVar$ X | ConditionSVarCompare$ GE3\n\
SVar:Raise:DB$ Effect | StaticAbilities$ Size | Duration$ Permanent | SubAbility$ End | ConditionCheckSVar$ X | ConditionSVarCompare$ GE3\n\
SVar:Size:Mode$ Continuous | Affected$ You | SetMaxHandSize$ Unlimited\n\
SVar:End:DB$ ChangeZone | Origin$ Stack | Destination$ Exile\nSVar:X:Count$xPaid\nOracle:Draw X cards. If X is 3 or more, instead shuffle your graveyard into your library, draw X cards, untap up to one land, and you have no maximum hand size for the rest of the game.\\nExile this spell.";
fn setup(seed: u64, text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[text], &[]),
        seed,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}
#[test]
fn randomize_only_the_returned_cards_inside_the_library() {
    let mut orders = std::collections::BTreeSet::new();
    for seed in 766..772 {
        let mut sc = setup(seed, BEAR);
        sc.card(A, Hand, "Test Tide Bear");
        let before = sc.card(A, Graveyard, "Forest");
        sc.cards(B, Graveyard, &["Swamp", "Mountain", "Island", "Plains"]);
        let mut s = Script::new(sc.build());
        let old = s.st.zones.list(Library, B).to_vec();
        s.cast("Test Tide Bear").pass_all();
        let text =
            rules_text(s.st.card_def(s.find(A, Battlefield, "Test Tide Bear").unwrap())).join(" ");
        assert!(
            text.contains("random order") && text.contains("target player"),
            "{text}"
        );
        let start = s.st.clone();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.target_player(B).pass_all();
            let after = g.st.zones.list(Library, B);
            assert_eq!(&after[4..], old);
            assert_eq!(g.st.zones.list(Graveyard, A), &[before]);
            assert!(g.st.zones.list(Graveyard, B).is_empty());
            orders.insert(
                after[..4]
                    .iter()
                    .map(|id| g.name(*id).to_owned())
                    .collect::<Vec<_>>(),
            );
        }
        let public = EventView::new(&start, Seat::Spectator).redact(&s.events[mark..]);
        assert!(public.iter().any(|e| matches!(
            e,
            Event::LibraryArranged {
                player: B,
                top: 0,
                bottom: 4
            }
        )));
        assert!(
            !public
                .iter()
                .any(|e| matches!(e, Event::Shuffled { .. } | Event::Revealed { .. }))
        );
        assert_eq!(&s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(player_view(&s.st, B), player_view(&saved.st, B));
    }
    assert!(orders.len() > 1);
}
#[test]
fn an_omitted_player_leaves_every_graveyard_in_place() {
    let mut sc = setup(766, BEAR);
    sc.card(A, Hand, "Test Tide Bear");
    sc.card(A, Graveyard, "Forest");
    sc.card(B, Graveyard, "Swamp");
    let mut s = Script::new(sc.build());
    s.cast("Test Tide Bear")
        .pass_all()
        .respond(Response::Pick(vec![]))
        .pass_all();
    for p in [A, B] {
        assert_eq!(s.st.zones.list(Graveyard, p).len(), 1);
    }
    assert!(s.st.stack.is_empty());
}
#[test]
fn owner_shuffle_depends_on_x_and_occurs_even_for_an_empty_graveyard() {
    for (n, empty) in [(2, false), (3, true), (3, false)] {
        let mut sc = setup(766, FLOW);
        sc.card(A, Hand, "Test Tide Flow");
        sc.cards(A, Battlefield, &["Forest", "Forest", "Forest"]);
        if !empty {
            sc.card(A, Graveyard, "Island");
        }
        let safe = sc.card(B, Graveyard, "Plains");
        let mut s = Script::new(sc.build());
        s.cast("Test Tide Flow").x(n).pay().pass_all();
        if n >= 3 {
            assert_eq!(s.kind(), ChoiceKind::Untap);
            s.pick("land", |_, o| matches!(o, OptionDesc::Card { .. }));
        }
        assert_eq!(s.st.zones.list(Graveyard, A).len(), usize::from(n < 3));
        assert_eq!(s.st.zones.list(Graveyard, B), &[safe]);
        assert_eq!(s.st.zones.list(Hand, A).len(), n as usize);
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { player: A })),
            usize::from(n >= 3)
        );
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: B })), 0);
        assert_eq!(
            players::max_hand_size(&s.st, A),
            if n < 3 { Some(7) } else { None }
        );
        assert!(s.find(A, Exile, "Test Tide Flow").is_some());
    }
}
#[test]
fn reject_nonrandom_and_discrepant_library_instructions() {
    for text in [
        BEAR.replace("RandomOrder$ True", "RandomOrder$ False"),
        BEAR.replace("LibraryPosition$ -1", "LibraryPosition$ 0"),
        FLOW.replace("shuffle your graveyard", "shuffle all graveyards"),
        FLOW.replace("UseAllOriginZones$ True", "UseAllOriginZones$ False"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
