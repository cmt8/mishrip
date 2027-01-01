//! D-365. Invented scripts. See docs/rules-notes/d365-priority-mana.md.
use engine_core::mana::ManaType::{Blue, Red};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view, step,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Last Prism";
const SOURCE: &str = "Name:Test Last Prism\nManaCost:1\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ Sac<1/CARDNAME> Discard<0/Hand> | Produced$ Any | Amount$ 3 | InstantSpeed$ True | SpellDescription$ Text.\n\
    Oracle:Discard your hand, Sacrifice this artifact: Add three mana of any one color. Activate only as an instant.";
const PRICE: &str = "Name:Test Prism Fire\nManaCost:R R R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Prism Wish\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MAD: &str = "Name:Test Prism Frenzy\nManaCost:5 R\nTypes:Sorcery\nK:Madness:R R R\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";

fn scenario(source: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, PRICE, FREE, MAD], &[]),
        365,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 8);
    sc.library(B, "Forest", 8);
    let id = sc.card(A, Battlefield, NAME);
    (sc, id)
}

fn yes(s: &mut Script, yes: bool) {
    s.pick("order costs", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    })
    .keep_graveyard_order();
}

fn offered(s: &Script, id: ObjectId) -> bool {
    s.options()
        .iter()
        .any(|o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id))
}

#[test]
fn cr_602_5e_requires_priority_and_never_funds_the_current_cast() {
    for lands in [0, 3] {
        let (mut sc, id) = scenario(SOURCE);
        for _ in 0..lands {
            sc.card(A, Battlefield, "Mountain");
        }
        sc.card(A, Hand, "Test Prism Fire");
        let mut s = Script::new(sc.build());
        assert!(offered(&s, id));
        assert_eq!(s.can_cast("Test Prism Fire"), lands == 3);
        if lands > 0 {
            s.cast("Test Prism Fire");
            assert_eq!(s.kind(), ChoiceKind::PayMana);
            assert!(!offered(&s, id));
            s.pay().pass_all();
            assert!(s.st.objects.contains_key(&id));
            assert_eq!(s.st.player(A).life, 43);
        }
    }
}

#[test]
fn cr_605_3b_off_turn_with_an_empty_hand_resolves_immediately() {
    let (mut sc, id) = scenario(SOURCE);
    sc.turn(B, Step::Upkeep);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Discard your hand") && text.contains("Activate only as an instant"),
        "{text}"
    );
    s.pass().tap(NAME, Blue);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.who(), A);
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.player(A).mana_pool.amounts[Blue.index()], 3);
    assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 0);
}

#[test]
fn cr_601_2h_choose_cost_order_and_keep_the_spell_already_on_the_stack() {
    for first in [false, true] {
        let (mut sc, id) = scenario(SOURCE);
        sc.cards(A, Hand, &["Island", "Test Prism Wish", "Forest"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Prism Wish").tap(NAME, Red);
        assert_eq!(s.kind(), ChoiceKind::ManaDiscardFirst { before_tap: false });
        assert_eq!(s.st.player(A).mana_pool.total(), 0);
        assert!(player_view(&s.st, B).decision.is_none());
        assert_eq!(s.st.zones.hands[0].len(), 2);
        let save = save_json(&s.st);
        assert!(step(&mut s.st, Response::Pick(vec![])).is_err());
        assert_eq!(save_json(&s.st), save);
        let mut again = Script::new(load_json(&save).unwrap());
        for g in [&mut s, &mut again] {
            yes(g, first);
            let sac = g
                .events
                .iter()
                .position(|e| matches!(e,Event::ZoneChange{old,..} if *old==id))
                .unwrap();
            let discard = g
                .events
                .iter()
                .position(|e| matches!(e, Event::Discarded { .. }))
                .unwrap();
            assert_eq!(discard < sac, first);
            assert_eq!(g.count(|e| matches!(e, Event::Discarded { .. })), 2);
            assert_eq!(g.st.stack.len(), 1);
            assert!(g.st.zones.hands[0].is_empty());
            assert_eq!(g.st.player(A).mana_pool.amounts[Red.index()], 3);
            g.pass_all();
            assert_eq!(g.st.zones.hands[0].len(), 1);
        }
        assert_eq!(save_json(&s.st), save_json(&again.st));
    }
}

#[test]
fn cr_702_35a_madness_can_use_the_floating_mana_after_cost_payment() {
    let (mut sc, _) = scenario(SOURCE);
    sc.card(A, Hand, "Test Prism Frenzy");
    let mut s = Script::new(sc.build());
    s.tap(NAME, Red);
    yes(&mut s, true);
    assert!(s.find(A, Exile, "Test Prism Frenzy").is_some());
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).mana_pool.total(), 3);
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    s.respond(Response::Pick(vec![0])).pay().pass_all();
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert_eq!(s.st.player(A).life, 44);
}

#[test]
fn cr_602_5a_tap_cost_sickness_and_all_legal_discard_positions() {
    let source = SOURCE
        .replace("Types:Artifact", "Types:Artifact Creature Bird\nPT:1/1")
        .replace(
            "Cost$ Sac<1/CARDNAME> Discard<0/Hand>",
            "Cost$ T Discard<0/Hand> Sac<1/CARDNAME>",
        )
        .replace("Oracle:Discard", "Oracle:{T}, Discard");
    for pos in 0..=3 {
        let (mut sc, id) = scenario(&source);
        sc.card(A, Hand, "Forest");
        if pos == 3 {
            sc.sick(id);
        }
        let mut s = Script::new(sc.build());
        if pos == 3 {
            assert!(!offered(&s, id));
            continue;
        }
        s.tap(NAME, Red);
        assert_eq!(s.kind(), ChoiceKind::ManaDiscardFirst { before_tap: true });
        yes(&mut s, pos == 0);
        if pos != 0 {
            assert_eq!(s.kind(), ChoiceKind::ManaDiscardFirst { before_tap: false });
            yes(&mut s, pos == 1);
        }
        let tap = s
            .events
            .iter()
            .position(|e| matches!(e,Event::Tapped{object,..} if *object==id))
            .unwrap();
        let sac = s
            .events
            .iter()
            .position(|e| matches!(e,Event::ZoneChange{old,..} if *old==id))
            .unwrap();
        let discard = s
            .events
            .iter()
            .position(|e| matches!(e, Event::Discarded { .. }))
            .unwrap();
        assert!(tap < sac);
        assert_eq!(discard < tap, pos == 0);
        assert_eq!(discard < sac, pos < 2);
        assert_eq!(s.st.player(A).mana_pool.total(), 3);
    }
}

#[test]
fn reject_ambiguous_costs_or_unknown_timing() {
    for (from, to) in [
        ("InstantSpeed$ True", "InstantSpeed$ False"),
        (" | InstantSpeed$ True", ""),
        ("Discard<0/Hand>", "Discard<0/Card>"),
        ("Discard<0/Hand>", "Discard<0/Hand> Discard<0/Hand>"),
        ("Sac<1/CARDNAME>", "T"),
        ("Amount$ 3", "Amount$ Undefined"),
    ] {
        assert!(
            !forge_test_blockers(&SOURCE.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
