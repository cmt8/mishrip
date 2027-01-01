//! D-2111. See docs/rules-notes/d2111-shared-library-reveal.md.
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, client::Seat, players::library_top, seat_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Open Index";
const SCRIPT: &str = "Name:Test Open Index\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Card.TopLibrary | AffectedZone$ Library | MayLookAt$ Player | Description$ Text.\n\
 A:AB$ Shuffle | Cost$ T Sac<1/CARDNAME> | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Players play with the top card of their libraries revealed.";
const SEED: &str = "Name:Test Field Spore\nManaCost:0\nTypes:Creature Fungus\nPT:1/1\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCRIPT, SEED], &[]),
        2111,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Library, &["Forest", "Test Field Spore"]);
    sc.cards(B, Library, &["Plains", "Island", "Swamp", "Mountain"]);
    sc
}
fn tops(s: &Script, public: bool) {
    for seat in [
        Seat::Player(A),
        Seat::Player(B),
        Seat::Player(C),
        Seat::Spectator,
    ] {
        let v = seat_view(&s.st, seat);
        for (i, p) in [A, B, C].into_iter().enumerate() {
            let expected = library_top(&s.st, p).filter(|_| public);
            assert_eq!(v.players[i].library_top.as_ref().map(|o| o.id), expected);
        }
    }
}
#[test]
fn reveal_only_the_tops_until_the_last_source_is_gone() {
    for keep in [false, true] {
        let mut sc = scene();
        if keep {
            sc.card(C, Battlefield, NAME);
        }
        let mut s = Script::new(sc.build());
        tops(&s, true);
        assert!(!s.can_cast("Test Field Spore"));
        assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        s.activate(NAME).target_player(B).pay();
        assert!(s.find(A, Graveyard, NAME).is_some());
        assert_eq!(s.st.stack.len(), 1);
        tops(&s, keep);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { player: B })), 1);
            tops(g, keep);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn shared_visibility_needs_an_unconditional_whole_top_rule() {
    for bad in [
        SCRIPT.replace("MayLookAt$ Player", "MayLookAt$ You"),
        SCRIPT.replace("Card.TopLibrary", "Creature.TopLibrary"),
        SCRIPT.replace("MayLookAt$ Player", "MayLookAt$ Player | MayPlay$ True"),
        SCRIPT.replace(
            "MayLookAt$ Player",
            "MayLookAt$ Player | Condition$ PlayerTurn",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
