//! D-523. See docs/rules-notes/d523-discard-mana.md.
use engine_core::mana::ManaType::Black;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Name:Test Quill\nManaCost:1\nTypes:Creature Imp\nPT:2/2\nA:AB$ Mana | Cost$ Discard<1/Card> | Produced$ B | SpellDescription$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test Ledger\nManaCost:B B\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WISP: &str = "Name:Test Cinder\nManaCost:R\nTypes:Creature Spirit\nPT:1/1\n\
    A:AB$ Mana | Cost$ ExileFromHand<1/CARDNAME> | Produced$ R | ActivationZone$ Hand | SpellDescription$ Text.\nOracle:Text.";
const BUG: &str = "Name:Test Dismal Spider\nManaCost:2\nTypes:Creature Spider\nPT:1/2\nOracle:";

fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SOURCE, spell, WISP, BUG], &[]),
        523,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Quill");
    sc
}
fn discard(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.pick("discard", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn cr_601_2g_the_spell_cannot_discard_itself() {
    for n in 0..=2 {
        let mut sc = scene(DRAW);
        sc.card(A, Hand, "Test Ledger");
        sc.cards(A, Hand, &vec!["Forest"; n]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Ledger"), n == 2);
        if n == 2 {
            s.cast("Test Ledger").tap("Test Quill", Black);
            assert!(player_view(&s.st, B).decision.is_none());
            assert_eq!(s.options().len(), 2);
            let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut copy] {
                let id = g.find(A, Hand, "Forest").unwrap();
                discard(g, id);
                g.tap("Test Quill", Black);
                let id = g.find(A, Hand, "Forest").unwrap();
                discard(g, id);
                g.pay().pass_all();
                assert!(g.find(A, Graveyard, "Forest").is_some());
            }
            assert_eq!(save_json(&s.st), save_json(&copy.st));
        }
    }
}

#[test]
fn cr_118_3_no_card_pays_twice_by_also_exiling_itself() {
    for spare in [false, true] {
        let mut sc = scene(&DRAW.replace("B B", "R B"));
        sc.card(A, Hand, "Test Ledger");
        let red = sc.card(A, Hand, "Test Cinder");
        let extra = spare.then(|| sc.card(A, Hand, "Forest"));
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Ledger"), spare);
        if let Some(id) = extra {
            s.cast("Test Ledger").tap("Test Quill", Black);
            assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
            discard(&mut s, id);
            s.pick(
                "exile",
                |_, o| matches!(o,OptionDesc::ExileForMana{source,..}if *source==red),
            )
            .pay()
            .pass_all();
            assert!(s.find(A, Exile, "Test Cinder").is_some());
        }
    }
}

#[test]
fn cr_702_81_retrace_preserves_the_only_land() {
    let spell = DRAW.replace("B B", "B").replace("A:SP", "K:Retrace\nA:SP");
    for spare in [false, true] {
        let mut sc = scene(&spell);
        let spell = sc.card(A, Graveyard, "Test Ledger");
        let land = sc.card(A, Hand, "Forest");
        let extra = spare.then(|| sc.card(A, Hand, "Test Dismal Spider"));
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::CastRetrace{card,..} if *card==spell)),
            spare
        );
        if let Some(id) = extra {
            s.pick(
                "retrace",
                |_, o| matches!(o,OptionDesc::CastRetrace{card,..} if *card==spell),
            )
            .tap("Test Quill", Black);
            assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
            discard(&mut s, id);
            s.pay();
            discard(&mut s, land);
            s.pass_all();
            assert!(s.find(A, Graveyard, "Forest").is_some());
        }
    }
}

#[test]
fn cr_702_66_the_discard_can_pay_for_delve() {
    let spell = DRAW.replace("B B", "1 B").replace("A:SP", "K:Delve\nA:SP");
    let mut sc = scene(&spell);
    sc.card(A, Hand, "Test Ledger");
    let id = sc.card(A, Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Ledger").tap("Test Quill", Black);
    discard(&mut s, id);
    s.pay();
    assert_eq!(s.kind(), ChoiceKind::Delve);
    s.pick("delve", |_, o| matches!(o, OptionDesc::Card { .. }))
        .pass_all();
    assert!(s.find(A, Exile, "Forest").is_some());
}

#[test]
fn cr_605_3a_priority_activation_leaves_the_source_untapped() {
    let mut sc = scene(DRAW);
    let id = sc.card(A, Hand, "Test Dismal Spider");
    let mut s = Script::new(sc.build());
    s.tap("Test Quill", Black);
    discard(&mut s, id);
    let source = s.find(A, Battlefield, "Test Quill").unwrap();
    assert!(!s.st.object(source).tapped);
    assert!(s.find(A, Graveyard, "Test Dismal Spider").is_some());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::TapForMana { .. })));
}

#[test]
fn reject_other_hand_prices_and_outputs() {
    for text in [
        SOURCE.replace("Discard<1/Card>", "Discard<1/Creature>"),
        SOURCE.replace("Discard<1/Card>", "Discard<1/Random>"),
        SOURCE.replace("Discard<1/Card>", "Discard<2/Card>"),
        SOURCE.replace("Produced$ B", "Produced$ B B"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
