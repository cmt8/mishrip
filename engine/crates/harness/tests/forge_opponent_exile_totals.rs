//! D-1112. Simultaneous rounds with an independent stop for each opponent.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Crooked Shelves";
const SPELL: &str = "Name:Test Crooked Shelves\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ DigUntil | Defined$ Opponent | FoundDestination$ Exile | RevealedDestination$ Exile | MinTotalCMC$ 5 | SpellDescription$ Text.\nOracle:Text.";
const CAP: &str = "Name:Test Painted Cape\nManaCost:3\nTypes:Artifact\nOracle:";
const X: &str = "Name:Test Faint Whisper\nManaCost:X\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const SPLIT: &str = "Name:Test Oak Leaf\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\n\
Name:Test Elm Leaf\nManaCost:3\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LEAVES: &str = "Test Oak Leaf // Test Elm Leaf";
const WATCH: &str = "Name:Test Shelf Warden\nManaCost:2\nTypes:Creature Bird\nPT:1/2\n\
 T:Mode$ ChangesZoneAll | Origin$ Library | Destination$ Exile | ValidCards$ Card.!token | TriggerZones$ Battlefield | Execute$ Rise | TriggerDescription$ Whenever one or more cards leave libraries for exile, gain 3 life.\n\
 SVar:Rise:DB$ GainLife | LifeAmount$ 3\nOracle:Whenever one or more cards are exiled from libraries, you gain 3 life.";
fn scene(b: &[&str], c: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, CAP, X, SPLIT, WATCH], &[]),
        1112,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Island", 6);
    sc.cards(B, Library, b);
    sc.cards(C, Library, c);
    sc.card(B, Exile, LEAVES);
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn exact_and_overshooting_opponents_finish_independently() {
    let mut s = Script::new(
        scene(
            &["Mountain", LEAVES],
            &[
                "Island",
                "Test Painted Cape",
                "Test Faint Whisper",
                "Plains",
                "Test Painted Cape",
            ],
        )
        .build(),
    );
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("Each opponent exiles") && text.contains("total mana value 5 or more"),
        "{text}"
    );
    s.cast(NAME).pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.zones.list(Library, A).len(), 6);
        assert_eq!(g.st.zones.list(Library, B).len(), 1);
        assert_eq!(g.st.zones.list(Library, C).len(), 1);
        assert_eq!(g.st.zones.exile.len(), 6);
        let owners = g
            .events
            .iter()
            .filter_map(|e| match e {
                Event::ZoneChange {
                    from: Library,
                    to: Exile,
                    new,
                    ..
                } => Some(g.st.object(*new).owner),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(owners, [B, C, C, C, C]);
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::Revealed { .. } | Event::SearchedLibrary { .. } | Event::Shuffled { .. }
            )),
            0
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn one_trigger_for_the_cards_exiled_simultaneously() {
    let mut sc = scene(&[LEAVES], &[LEAVES]);
    sc.card(A, Battlefield, "Test Shelf Warden");
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert_eq!(s.st.zones.exile.len(), 3);
}
#[test]
fn empty_or_short_libraries_do_not_cause_a_failed_draw() {
    let mut s = Script::new(scene(&[], &["Forest", "Test Painted Cape"]).build());
    s.cast(NAME).pass_all();
    for p in [B, C] {
        assert!(s.st.zones.list(Library, p).is_empty());
        assert!(s.st.zones.list(Graveyard, p).is_empty());
        assert!(s.st.in_game(p));
    }
    assert_eq!(s.st.zones.exile.len(), 3);
}
#[test]
fn require_a_positive_total_without_a_find_filter_or_play_permission() {
    for bad in [
        SPELL.replace("MinTotalCMC$ 5", "MinTotalCMC$ 0"),
        SPELL.replace("FoundDestination$ Exile", "FoundDestination$ Hand"),
        SPELL.replace("Defined$ Opponent", "Defined$ Player"),
        SPELL.replace("SpellDescription", "Valid$ Creature | SpellDescription"),
        SPELL.replace("SpellDescription", "SubAbility$ Give | SpellDescription"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
