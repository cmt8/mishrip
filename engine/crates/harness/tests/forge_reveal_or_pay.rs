//! D-1785. CR 118.8, 601.2b,f–h and 701.20a.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, mana::ManaType::Black, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PUP: &str = "Name:Test Vale Cub
ManaCost:1
Types:Creature Fox
PT:2/1
K:AlternateAdditionalCost:Reveal<1/Fox>:2
Oracle:As an additional cost to cast this spell, reveal a Fox card from your hand or pay {2}.";
const BOLT:&str="Name:Test Vale Glint
ManaCost:1
Types:Instant
K:AlternateAdditionalCost:Reveal<1/Fox/Fox>:2
A:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.
Oracle:As an additional cost to cast this spell, reveal a Fox card from your hand or pay {2}. Text.";
const DEN: &str = "Name:Test Silent Den\nManaCost:3\nTypes:Kindred Enchantment Fox\nOracle:";
const ROCK: &str = "Name:Test Dross Watch\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ Discard<1/Card> | Produced$ B | SpellDescription$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Green Toll\nManaCost:3\nTypes:Artifact\nS:Mode$ ReduceCost | ValidCard$ Creature | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
const FREE: &str = "Name:Test Green Pass\nManaCost:0\nTypes:Instant\n\
A:SP$ Draw | NumCards$ 1 | SubAbility$ Try | SpellDescription$ Text.\n\
SVar:Try:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\nOracle:Text.";
fn setup(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[PUP, BOLT, DEN, ROCK, CUT, FREE], &[]),
        1785,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &vec!["Forest"; n]);
    sc
}
fn choose(s: &mut Script, reveal: bool) {
    assert_eq!(s.kind(), ChoiceKind::ChooseAdditionalCost);
    assert_eq!(s.options().len(), 2);
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick(
        "price",
        |_, o| matches!(o, OptionDesc::PayCost{cost} if cost.reveal_from_hand.is_some()==reveal),
    );
}
fn mana(s: &Script) -> usize {
    s.events
        .iter()
        .map(|e| match e {
            Event::ManaPaid {
                player: A, mana, ..
            } => mana.len(),
            _ => 0,
        })
        .sum()
}
#[test]
fn a_hand_card_is_revealed_before_targeting_and_only_until_the_spell_leaves() {
    let mut sc = setup(3);
    let spell = sc.card(A, Hand, "Test Vale Glint");
    let den = sc.card(A, Hand, "Test Silent Den");
    sc.cards(A, Hand, &["Test Vale Cub", "Island"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("reveal a Fox card from your hand or pay {2}"),
        "{text}"
    );
    s.cast("Test Vale Glint");
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resumed] {
        choose(g, true);
        assert_eq!(g.kind(), ChoiceKind::RevealCost);
        assert_eq!(g.options().len(), 2);
        assert!(player_view(&g.st, B).decision.is_none());
        assert!(player_view(&g.st, B).revealed.is_empty());
        *g = Script::new(load_json(&save_json(&g.st)).unwrap());
        g.pick("Kindred card", |_, o| *o == OptionDesc::Card { card: den });
        let shown = player_view(&g.st, B).revealed;
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].id, den);
        g.target_player(B).pay();
        assert_eq!(mana(g), 1);
        assert_eq!(player_view(&g.st, B).revealed.len(), 1);
        g.pass_all();
        assert!(player_view(&g.st, B).revealed.is_empty());
        assert_eq!(g.st.object(den).zone, Hand);
        assert_eq!(g.st.player(B).life, 19);
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}
#[test]
fn mana_choice_does_not_show_any_cards_or_change_the_spells_mana_value() {
    let mut sc = setup(3);
    sc.cards(A, Hand, &["Test Vale Cub", "Test Silent Den"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Vale Cub");
    choose(&mut s, false);
    s.pay();
    assert_eq!(mana(&s), 3);
    assert!(!s.events.iter().any(|e| matches!(e, Event::Revealed { .. })));
    assert_eq!(
        engine_core::layers::chars(&s.st, s.st.stack.last().unwrap().id).mana_value(),
        1
    );
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Vale Cub").is_some());
}
#[test]
fn the_creature_cannot_reveal_itself_and_a_reserved_card_cannot_be_discarded_for_mana() {
    for extra in [false, true] {
        let mut sc = setup(0);
        sc.card(A, Battlefield, "Test Dross Watch");
        sc.card(A, Hand, "Test Vale Cub");
        let den = sc.card(A, Hand, "Test Silent Den");
        let other = extra.then(|| sc.card(A, Hand, "Island"));
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Vale Cub"), extra);
        if let Some(card) = other {
            s.cast("Test Vale Cub");
            assert_eq!(s.kind(), ChoiceKind::RevealCost);
            assert_eq!(s.options(), [OptionDesc::Card { card: den }]);
            s.pick("den", |_, _| true).tap("Test Dross Watch", Black);
            assert_eq!(s.options(), [OptionDesc::Card { card }]);
            s.pick("discard", |_, _| true).pay().pass_all();
            assert!(s.find(A, Battlefield, "Test Vale Cub").is_some());
            assert_eq!(s.st.object(den).zone, Hand);
        }
    }
    let mut sc = setup(1);
    sc.card(A, Hand, "Test Vale Cub");
    assert!(!Script::new(sc.build()).can_cast("Test Vale Cub"));
}
#[test]
fn casting_without_mana_cost_keeps_the_payment_and_allows_reductions() {
    for (show, cut) in [(false, false), (true, false), (false, true)] {
        let mut sc = setup(1);
        let cub = sc.card(A, Hand, "Test Vale Cub");
        sc.card(A, Hand, "Test Green Pass");
        if show {
            sc.card(A, Hand, "Test Silent Den");
        }
        if cut {
            sc.card(A, Battlefield, "Test Green Toll");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Green Pass").pay().pass_all();
        assert_eq!(
            s.options().contains(&OptionDesc::Card { card: cub }),
            show || cut
        );
        if show || cut {
            s.pick("free cast", |_, o| *o == OptionDesc::Card { card: cub });
            if show {
                assert_eq!(s.kind(), ChoiceKind::RevealCost);
                s.pick("reveal", |_, _| true);
            }
            s.pay().pass_all();
            assert_eq!(mana(&s), usize::from(cut));
            assert!(s.find(A, Battlefield, "Test Vale Cub").is_some());
        }
    }
}
#[test]
fn reject_unsupported_options_even_if_mana_would_pay() {
    for option in [
        "Reveal<2/Fox>",
        "Reveal<1/Hand>",
        "Reveal<1/CARDNAME>",
        "Reveal<1/Fox/Fox/Extra>",
        "Reveal<1/Fox> Discard<1/Card>",
    ] {
        let bad = PUP.replace("Reveal<1/Fox>", option);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
