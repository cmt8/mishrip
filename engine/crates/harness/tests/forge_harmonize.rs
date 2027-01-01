//! D-418. See docs/rules-notes/d418-harmonize.md.
use engine_core::mana::ManaType::Blue;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, player_view,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Lantern Song";
const SONG: &str = "Name:Test Lantern Song\nManaCost:U\nTypes:Sorcery\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nK:Harmonize:3 U\nOracle:Text.";
const SCALE: &str = "Name:Test Lantern Song\nManaCost:X U\nTypes:Sorcery\nA:SP$ Draw | NumCards$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nK:Harmonize:X U U\nOracle:Text.";
const CUB: &str = "Name:Test Cub\nManaCost:G\nTypes:Creature Bear\nPT:3/3\nOracle:";
const PIPER: &str = "Name:Test Piper\nManaCost:U\nTypes:Creature Wizard\nPT:4/1\nA:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const DENY: &str = "Name:Test Denial\nManaCost:U\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | Destination$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
fn setup(spell: &str, others: &[&str]) -> Scenario {
    let mut cards = vec![spell, CUB, PIPER, DENY];
    cards.extend(others);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&cards, &[]),
        418,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 18);
    }
    sc
}
fn choose(s: &mut Script, id: Option<ObjectId>, reduction: u32) {
    s.pick("harmonize", |_, o| {
        *o == OptionDesc::Harmonize {
            creature: id,
            reduction,
        }
    });
}
#[test]
fn cr_702_180b_choose_a_creature_before_x_then_tap_it_at_payment() {
    let mut sc = setup(SCALE, &[]);
    sc.cards(A, Battlefield, &["Island", "Island"]);
    let id = sc.card(A, Battlefield, "Test Cub");
    sc.sick(id);
    let other = sc.card(A, Battlefield, "Test Piper");
    sc.tapped(other);
    sc.card(B, Battlefield, "Test Cub");
    let song = sc.card(A, Graveyard, NAME);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(song)).join(" ");
    assert!(text.contains("Harmonize {X}{U}{U}"), "{text}");
    assert!(!s.can_cast(NAME));
    s.cast_with(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseAdditionalCost);
    assert_eq!(s.options().len(), 2);
    assert!(player_view(&s.st, B).decision.is_none());
    choose(&mut s, Some(id), 3);
    assert!(!s.st.object(id).tapped);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 3 });
    s.x(3).tap("Island", Blue);
    assert!(!s.st.object(id).tapped);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pay();
        assert!(g.st.object(id).tapped);
        g.pass_all();
        assert!(g.find(A, Exile, NAME).is_some());
        assert_eq!(g.st.zones.hands[A.index()].len(), 3);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_601_2g_the_selected_creature_cannot_also_make_the_colored_mana() {
    for other in [false, true] {
        let mut sc = setup(SONG, &[]);
        let piper = sc.card(A, Battlefield, "Test Piper");
        let cub = other.then(|| sc.card(A, Battlefield, "Test Cub"));
        sc.card(A, Graveyard, NAME);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with(NAME), other);
        if other {
            s.cast_with(NAME);
            assert_eq!(s.options().len(), 1);
            choose(&mut s, cub, 3);
            s.tap("Test Piper", Blue).pass_all();
            assert!(s.st.object(piper).tapped);
            assert!(s.st.object(cub.unwrap()).tapped);
            assert!(s.find(A, Exile, NAME).is_some());
        }
    }
}

#[test]
fn cr_702_180a_an_optional_tap_and_a_countered_spell() {
    let mut sc = setup(SONG, &[]);
    sc.cards(A, Battlefield, &["Island", "Forest", "Forest", "Forest"]);
    sc.card(B, Battlefield, "Island");
    sc.card(B, Hand, "Test Denial");
    let cub = sc.card(A, Battlefield, "Test Cub");
    sc.card(A, Graveyard, NAME);
    let mut s = Script::new(sc.build());
    s.cast_with(NAME);
    choose(&mut s, None, 0);
    s.pay().pass();
    assert!(!s.st.object(cub).tapped);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ManaPaid {
                player: A,
                amount: 4,
                ..
            }
        )),
        1
    );
    s.cast("Test Denial").target(NAME).pay().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 1);
    assert!(s.find(A, Exile, NAME).is_some());
    assert!(s.st.zones.hands[A.index()].is_empty());
}
#[test]
fn cr_118_9_casting_normally_leaves_the_card_in_the_graveyard() {
    let mut sc = setup(SONG, &[]);
    sc.cards(A, Battlefield, &["Island", "Test Cub"]);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast_with(NAME));
    s.cast(NAME).pay().pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(!s.can_cast_with(NAME));
}
#[test]
fn cr_601_2g_do_not_sacrifice_the_creature_while_making_mana() {
    let gate = "Name:Test Pool\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T Sac<1/Creature> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
    for spare in [false, true] {
        let mut sc = setup(SONG, &[gate]);
        let cub = sc.card(A, Battlefield, "Test Cub");
        sc.card(A, Battlefield, "Test Pool");
        if spare {
            sc.card(A, Battlefield, "Test Cub");
        }
        sc.card(A, Graveyard, NAME);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with(NAME), spare);
        if spare {
            s.cast_with(NAME);
            choose(&mut s, Some(cub), 3);
            s.tap("Test Pool", Blue);
            assert!(!s.has(|_, o| *o == OptionDesc::Card { card: cub }));
            s.pick("sacrifice the other", |_, o| {
                matches!(o, OptionDesc::Card { .. })
            })
            .pass_all();
            assert!(s.st.object(cub).tapped);
            assert!(s.find(A, Exile, NAME).is_some());
        }
    }
}
#[test]
fn reject_bad_prices_and_nonspell_grants() {
    for bad in [
        SONG.replace("3 U", "3 U PayLife<1>"),
        SONG.replace("3 U", "X U"),
        SCALE.replace("X U U", "3 U U"),
        SONG.replace("3 U", "3 U:other"),
        SONG.replace("3 U", "3 U Sac<1/Creature>"),
        format!("{CUB}\nK:Harmonize:U"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_107_3a_no_cap_on_announcing_x_when_power_covers_the_generic_cost() {
    let mut sc = setup(SCALE, &[]);
    sc.cards(A, Battlefield, &["Island", "Island", "Forest"]);
    let cub = sc.card(A, Battlefield, "Test Cub");
    sc.counters(cub, card_model::CounterKind::PlusOne, 100_000);
    sc.card(A, Graveyard, NAME);
    let mut s = Script::new(sc.build());
    s.cast_with(NAME);
    choose(&mut s, Some(cub), 100_003);
    assert_eq!(
        s.decision().prim,
        Primitive::PickNumber {
            min: 0,
            max: 100_004
        }
    );
    s.x(1).pay().pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
}
