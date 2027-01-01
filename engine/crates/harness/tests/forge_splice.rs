//! D-514. See docs/rules-notes/d514-splice.md.
use engine_core::mana::ManaType::Red;
mod knowledge;
use engine_core::client::{EventView, Seat};
use engine_core::seat_view;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST: &str = "Name:Test Wave\nManaCost:0\nTypes:Instant Arcane\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MAIN: &str = "Name:Test Streak\nManaCost:1 R\nTypes:Instant Arcane\nK:Splice:Arcane:1 R\nA:SP$ Mana | Produced$ R | Amount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LIFE: &str = "Name:Test Touch\nManaCost:2 R\nTypes:Instant Arcane\nK:Splice:Arcane:R\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Echo Chamber\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Cut\nManaCost:0\nTypes:Instant Arcane\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ELF: &str = "Name:Test Field Elf\nManaCost:G\nTypes:Creature Elf\nPT:2/1\nOracle:";
const LESS: &str = "Name:Test Windfall\nManaCost:2\nTypes:Artifact\nS:Mode$ ReduceCost | Type$ Spell | ValidCard$ Instant | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
const TITHE: &str = "Name:Test Tithe\nManaCost:R\nTypes:Instant Arcane\nA:SP$ GainLife | Cost$ R Discard<1/Card> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scenario(lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[HOST, MAIN, LIFE, MIRROR, KILL, ELF, LESS, TITHE], &[]),
        514,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    for _ in 0..lands {
        sc.card(A, Battlefield, "Mountain");
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn splice(s: &mut Script, name: &str) {
    assert_eq!(s.kind(), ChoiceKind::Splice);
    s.pick(
        "splice",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}
#[test]
fn cr_702_47b_private_choice_then_one_reveal_in_announced_order() {
    let mut sc = scenario(3);
    sc.cards(A, Hand, &["Test Wave", "Test Streak", "Test Touch"]);
    let mut s = Script::new(sc.build());
    let ritual = s.find(A, Hand, "Test Streak").unwrap();
    let gain = s.find(A, Hand, "Test Touch").unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(ritual)).join(" ");
    assert!(text.contains("Splice onto Arcane {1}{R}"), "{text}");
    s.cast("Test Wave");
    assert_eq!(s.options().len(), 2);
    splice(&mut s, "Test Touch");
    assert_eq!(s.options(), &[OptionDesc::Card { card: ritual }]);
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(player_view(&s.st, B).revealed.is_empty());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for (g, reloaded) in [(&mut s, false), (&mut replay, true)] {
        splice(g, "Test Streak");
        assert!(
            g.events
                .iter()
                .any(|e| matches!(e,Event::Revealed{cards,..} if *cards==[gain,ritual]))
        );
        let view = player_view(&g.st, B);
        assert_eq!(view.revealed.len(), 2);
        assert_eq!(view.stack[0].spliced, ["Test Touch", "Test Streak"]);
        g.pay();
        let spell = g.st.stack[0].id;
        assert_eq!(g.st.object(spell).spent_to_cast.total(), 3);
        assert_eq!(engine_core::layers::chars(&g.st, spell).mana_value(), 0);
        if reloaded {
            *g = Script::new(load_json(&save_json(&g.st)).unwrap());
        }
        g.pass_all();
        assert_eq!(g.st.player(A).life, 25);
        assert_eq!(g.st.player(A).mana_pool.amounts[Red.index()], 3);
        assert_eq!(g.st.zones.hands[0], [ritual, gain]);
        assert!(player_view(&g.st, B).revealed.is_empty());
        assert!(g.find(A, Graveyard, "Test Wave").is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_118_8_discount_applies_to_the_combined_cost() {
    for less in [false, true] {
        let mut sc = scenario(1);
        if less {
            sc.card(A, Battlefield, "Test Windfall");
        }
        sc.cards(A, Hand, &["Test Wave", "Test Streak"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Wave");
        assert_eq!(s.kind(), ChoiceKind::Splice);
        assert_eq!(s.options().len(), usize::from(less));
        if less {
            splice(&mut s, "Test Streak");
            s.pay();
        } else {
            s.respond(Response::Pick(Vec::new()));
        }
        s.pass_all();
        assert_eq!(s.st.player(A).mana_pool.total(), if less { 3 } else { 0 });
    }
}
#[test]
fn cr_707_10_copy_keeps_the_text_without_another_payment() {
    let mut sc = scenario(2);
    sc.cards(A, Hand, &["Test Wave", "Test Streak", "Test Echo Chamber"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Wave");
    splice(&mut s, "Test Streak");
    s.pay()
        .cast("Test Echo Chamber")
        .target("Test Wave")
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack.iter().all(|so| so.spliced.len() == 1));
    s.pass_all();
    assert_eq!(s.st.player(A).mana_pool.total(), 3);
    assert_eq!(player_view(&s.st, B).revealed.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).mana_pool.total(), 6);
    assert_eq!(s.st.player(A).life, 22);
    assert!(player_view(&s.st, B).revealed.is_empty());
}
#[test]
fn cr_608_2b_an_illegal_target_stops_the_whole_spell() {
    let mut sc = scenario(2);
    sc.cards(A, Hand, &["Test Cut", "Test Streak"]);
    sc.card(A, Battlefield, "Test Field Elf");
    sc.card(B, Hand, "Test Cut");
    let mut s = Script::new(sc.build());
    s.cast("Test Cut");
    splice(&mut s, "Test Streak");
    s.target("Test Field Elf")
        .pay()
        .pass()
        .cast("Test Cut")
        .target("Test Field Elf")
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert!(player_view(&s.st, B).revealed.is_empty());
}
#[test]
fn cr_702_47a_keep_the_splice_card_in_hand_or_cast_it_normally() {
    for name in ["Test Streak", "Test Field Elf"] {
        let mut sc = scenario(2);
        sc.cards(A, Hand, &["Test Wave", name]);
        let mut s = Script::new(sc.build());
        s.cast("Test Wave");
        assert_eq!(s.kind(), ChoiceKind::Splice);
        assert!(player_view(&s.st, B).decision.is_none());
        s.respond(Response::Pick(Vec::new())).pass_all();
        assert_eq!(s.st.player(A).mana_pool.total(), 0);
        if name == "Test Streak" {
            s.cast(name).pay().pass_all();
            assert_eq!(s.st.player(A).mana_pool.total(), 3);
        }
    }
}
#[test]
fn cr_701_20a_the_revealed_card_can_leave_hand_during_payment() {
    let mut sc = scenario(3);
    sc.cards(A, Hand, &["Test Tithe", "Test Streak"]);
    let st = sc.build();
    let mut s = Script::new(st.clone());
    let seat = Seat::Spectator;
    let mut events = EventView::new(&st, seat);
    let mut model = knowledge::Model::new(&st, seat);
    s.cast("Test Tithe");
    splice(&mut s, "Test Streak");
    s.pay();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    let mut seen = 0;
    for paying in [true, false] {
        if !paying {
            s.respond(Response::Pick(vec![0]));
        }
        for e in &s.events[seen..] {
            let shown = events.redact(std::slice::from_ref(e));
            model.check(e, &shown);
        }
        seen = s.events.len();
        let view = seat_view(&s.st, seat);
        model.check_view(&s.st, &view);
        assert_eq!(view.revealed.len(), usize::from(paying));
        assert_eq!(view.stack[0].spliced, ["Test Streak"]);
    }
    assert!(s.find(A, Graveyard, "Test Streak").is_some());
    s.pass_all();
    assert_eq!(s.st.player(A).mana_pool.total(), 3);
}
#[test]
fn reject_unhandled_prices_and_targeted_text() {
    for bad in [
        MAIN.replace("Splice:Arcane:1 R", "Splice:Arcane:X"),
        MAIN.replace("Splice:Arcane:1 R", "Splice:Arcane:Sac<1/Creature>"),
        MAIN.replace("Splice:Arcane:1 R", "Splice:Instant,Sorcery:1 R"),
        MAIN.replace(
            "SP$ Mana | Produced$ R | Amount$ 3",
            "SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
