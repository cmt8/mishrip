//! D-778. See docs/rules-notes/d778-optional-discards.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Lost Notes";
const NOTES: &str = "Name:Test Lost Notes\nManaCost:0\nTypes:Instant\n\
A:SP$ Discard | Mode$ TgtChoose | NumCards$ 2 | Optional$ True | RememberDiscarded$ True | SubAbility$ More | SpellDescription$ Text.\n\
SVar:More:DB$ Draw | NumCards$ X | SubAbility$ End\nSVar:End:DB$ Cleanup | ClearRemembered$ True\n\
SVar:X:Remembered$Amount\nOracle:Discard up to two cards, then draw that many cards.";
const LAMP: &str = "Name:Test Ash Lamp\nManaCost:1\nTypes:Artifact\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Toss | TriggerDescription$ At the beginning of your upkeep, you may discard any number of cards. If you do, draw that many cards and add that much {R}.\nSVar:Toss:DB$ Discard | AnyNumber$ True | Optional$ True | Mode$ TgtChoose | RememberDiscarded$ True | SubAbility$ More | SpellDescription$ Text.\n\
SVar:More:DB$ Draw | Defined$ You | NumCards$ X | SubAbility$ Mana\n\
SVar:Mana:DB$ Mana | Produced$ R | Amount$ X | PersistentMana$ True | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Remembered$Amount\nOracle:At the beginning of your upkeep, you may discard any number of cards, then draw that many cards and add that much {R}.";
fn setup(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[NOTES, LAMP], &[]),
        778,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &vec!["Island"; n]);
    sc
}
#[test]
fn private_choice_allows_zero_one_or_two_and_draws_the_actual_count() {
    for (cards, take) in [(0, 0), (1, 1), (3, 0), (3, 1), (3, 2)] {
        let mut sc = setup(cards);
        let id = sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(text.contains("Discard up to two cards"), "{text}");
        s.cast(NAME).pass_all();
        assert_eq!(s.kind(), ChoiceKind::Discard);
        assert_eq!(
            s.decision().prim,
            Primitive::PickN {
                min: 0,
                max: 2.min(cards)
            }
        );
        assert!(player_view(&s.st, B).decision.is_none());
        assert_eq!(s.options().len(), cards);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick((0..take).collect()))
                .keep_graveyard_order();
            assert_eq!(
                g.count(|e| matches!(e, Event::Discarded { player: A, .. })),
                take
            );
            assert_eq!(
                g.count(|e| matches!(e, Event::Drew { player: A, .. })),
                take
            );
            assert_eq!(g.st.zones.list(Hand, A).len(), cards);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn each_later_instruction_reads_the_same_group() {
    let mut sc = setup(4);
    sc.turn(B, Step::End);
    let id = sc.card(A, Battlefield, "Test Ash Lamp");
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(id))
            .join(" ")
            .contains("discard any number of cards")
    );
    s.pass_all()
        .pass_all()
        .pick("accept", |_, o| *o == engine_core::OptionDesc::Accept);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 4 });
    s.respond(Response::Pick(vec![0, 2, 3]))
        .keep_graveyard_order();
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: A, .. })), 3);
    assert_eq!(s.st.player(A).mana_pool.total(), 3);
    s.pass_all();
    assert_eq!(s.st.player(A).mana_pool.total(), 3);
}
#[test]
fn exact_optional_discard_is_not_the_same_as_a_range() {
    for text in [
        NOTES.replace("Discard up to two", "You may discard two"),
        NOTES.replace("Mode$ TgtChoose", "Mode$ Random"),
        NOTES.replace("NumCards$ 2", "NumCards$ 2 | DiscardValid$ Land"),
        LAMP.replace("AnyNumber$ True", "AnyNumber$ True | NumCards$ 2"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
