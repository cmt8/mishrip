//! D-366. Invented scripts. See docs/rules-notes/d366-mill-costs.md.
use engine_core::mana::ManaType::{Blue, Colorless};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library};
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mill Stone";
const SOURCE: &str = "Name:Test Mill Stone\nManaCost:3\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T Mill<2> | Produced$ C | Amount$ 2 | SpellDescription$ Text.\nOracle:{T}, Mill two cards: Add {C}{C}.";
const REPLACED: &str = "Name:Test Floating Leaf\nManaCost:0\nTypes:Artifact\n\
R:Event$ Moved | ValidCard$ Card.Self | Destination$ Graveyard | ReplaceWith$ Move | Description$ Text.\n\
SVar:Move:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ Exile\nOracle:Text.";
const STOP: &str = "Name:Test Halt Mill\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const PRICE: &str = "Name:Test Toll\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn build(source: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, REPLACED, STOP, PRICE], &[]),
        366,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 8);
    let id = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Toll");
    (sc, id)
}

#[test]
fn cr_701_17b_check_size_and_allow_payment_with_exactly_enough() {
    for n in 0..=3 {
        let (mut sc, id) = build(SOURCE);
        sc.library(A, "Forest", n);
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.options()
                .iter()
                .any(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)),
            n >= 2
        );
        assert!(
            !s.options()
                .iter()
                .any(|o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id))
        );
        assert!(!s.can_cast("Test Toll"));
        if n < 2 {
            continue;
        }
        s.activate(NAME).keep_graveyard_order();
        assert_eq!(s.st.stack.len(), 1);
        assert!(s.st.object(id).tapped);
        assert_eq!(s.st.zones.libraries[0].len(), n - 2);
        assert_eq!(s.st.zones.graveyards[0].len(), 2);
        assert!(!s.can_cast("Test Toll"));
        assert_eq!(s.st.player(A).mana_pool.total(), 0);
        s.pass_all();
        assert_eq!(s.st.player(A).mana_pool.amounts[Colorless.index()], 2);
        assert!(s.can_cast("Test Toll"));
    }
}

#[test]
fn cr_605_1a_response_can_counter_the_ability_after_tap_and_mill() {
    let (mut sc, id) = build(SOURCE);
    sc.library(A, "Forest", 5);
    sc.card(B, Hand, "Test Halt Mill");
    let mut s = Script::new(sc.build());
    s.activate(NAME).keep_graveyard_order();
    let ability = s.st.stack[0].id;
    s.pass()
        .cast("Test Halt Mill")
        .target_object(ability)
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.zones.graveyards[0].len(), 2);
}

#[test]
fn cr_118_11_replace_one_destination_without_canceling_the_cost() {
    let (mut sc, id) = build(SOURCE);
    sc.library(A, "Forest", 4);
    let old = sc.card(A, Library, "Test Floating Leaf");
    let mut s = Script::new(sc.build());
    s.activate(NAME);
    assert!(s.find(A, Exile, "Test Floating Leaf").is_some());
    assert!(s.find(A, Graveyard, "Forest").is_some());
    let tap = s
        .events
        .iter()
        .position(|e| matches!(e,Event::Tapped{object,..}if *object==id))
        .unwrap();
    let mill = s
        .events
        .iter()
        .position(|e| matches!(e,Event::ZoneChange{old:card,..} if *card==old))
        .unwrap();
    assert!(tap < mill);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(g.st.player(A).mana_pool.total(), 2);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn cr_605_5a_the_target_decides_which_color_to_add_on_resolution() {
    let text = SOURCE
        .replace(
            "Mill<2> | Produced$ C | Amount$ 2",
            "Mill<1> | ValidTgts$ Player | Defined$ Targeted | Produced$ Any",
        )
        .replace(
            "Mill two cards: Add {C}{C}.",
            "Mill a card: Target player adds one mana of any color.",
        );
    let (mut sc, _) = build(&text);
    sc.library(A, "Island", 6);
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_player(B);
    assert_eq!(s.st.zones.graveyards[0].len(), 1);
    assert_eq!(s.st.zones.graveyards[1].len(), 0);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseColor);
    assert_eq!(s.who(), B);
    s.pick("blue", |_, o| *o == OptionDesc::Mana { mana: Blue });
    assert_eq!(s.st.player(B).mana_pool.amounts[Blue.index()], 1);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
}

#[test]
fn reject_ambiguous_mill_amounts_and_order_sensitive_combined_costs() {
    for bad in [
        "Mill<0>",
        "Mill<X>",
        "Mill<1/Player>",
        "Mill<1> Mill<1>",
        "Mill<1> Sac<1/CARDNAME>",
    ] {
        assert!(
            !forge_test_blockers(&SOURCE.replace("Mill<2>", bad)).is_empty(),
            "{bad}"
        );
    }
}

#[test]
fn cr_613_1d_graveyard_threshold_changes_during_payment() {
    let text=SOURCE.replace("Types:Artifact", "Types:Artifact Creature Rat\nPT:3/3\nK:Haste\n\
        S:Mode$ Continuous | AffectedDefined$ Self | RemoveType$ Creature | CheckSVar$ N | SVarCompare$ LT2 | Description$ Text.\n\
        SVar:N:Count$ValidGraveyard Card.YouOwn");
    let (mut sc, id) = build(&text);
    sc.library(A, "Forest", 6);
    let mut s = Script::new(sc.build());
    assert!(!engine_core::layers::chars(&s.st, id).is(card_model::CardType::Creature));
    s.activate(NAME);
    assert!(engine_core::layers::chars(&s.st, id).is(card_model::CardType::Creature));
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.object(id).tapped);
}

#[test]
fn reject_mixed_or_multiple_recipients() {
    for filter in ["Any", "Creature", "Player | TargetMax$ 2"] {
        let bad = SOURCE.replace(
            "Produced$ C",
            &format!("Defined$ Targeted | ValidTgts$ {filter} | Produced$ Any"),
        );
        assert!(!forge_test_blockers(&bad).is_empty(), "{filter}");
    }
}
