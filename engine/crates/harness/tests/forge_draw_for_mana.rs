//! D-1821. CR 605.1a (2026-11-06) excludes an effect that moves a
//! library card, even when the first instruction adds mana.
use card_model::{AbilityDef, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    client::{EventView, HIDDEN, Seat},
    mana::ManaType::{Blue, Red},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sea Prism";
const SOURCE: &str = "Name:Test Sea Prism
ManaCost:2
Types:Artifact
A:AB$ Mana | Cost$ 1 T Sac<1/CARDNAME> | Produced$ Any | SubAbility$ Read | SpellDescription$ Text.
SVar:Read:DB$ Draw
Oracle:{1}, {T}, Sacrifice this artifact: Add one mana of any color. Draw a card.";
const STOP: &str = "Name:Test End Prism\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target activated ability.";
const PRICE: &str = "Name:Test Voyage\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:You gain 1 life.";
const GATE: &str = "Name:Test Wet Gate\nManaCost:2\nTypes:Artifact\nA:AB$ GainLife | Cost$ U | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:{U}: You gain 1 life.";
const NONE: &str = "Name:Test Sealed Page\nManaCost:0\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Player | Description$ Text.\nOracle:Players can't draw cards.";
const EXTRA: &str = "Name:Test Ocean Rain\nManaCost:1\nTypes:Enchantment\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | NotFirstCardInDrawStep$ True | ReplaceWith$ Read | Description$ Text.\nSVar:Read:DB$ Draw | NumCards$ 2 | Defined$ You\nOracle:Text.";

fn scene(source: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, STOP, PRICE, GATE, NONE, EXTRA], &[]),
        1821,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Voyage");
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Battlefield, "Test Wet Gate");
    let prism = sc.card(A, Battlefield, NAME);
    (sc, prism)
}

#[test]
fn cr_605_1a_not_a_payment_source_for_a_spell_or_activation() {
    let (sc, prism) = scene(SOURCE);
    let mut s = Script::new(sc.build());
    let def = s.st.card_def(prism);
    assert!(matches!(
        def.abilities.as_slice(),
        [AbilityDef::Activated { .. }]
    ));
    let text = rules_text(def).join(" ").to_lowercase();
    assert!(text.contains("add") && text.contains("draw"), "{text}");
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==prism)));
    assert!(!s.can_cast("Test Voyage"));
    let gate = s.find(A, Battlefield, "Test Wet Gate").unwrap();
    let has_gate = |s: &Script| {
        s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==gate))
    };
    assert!(!has_gate(&s));
    s.activate(NAME).pay();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    s.pass_all();
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mut public = EventView::new(&s.st, Seat::Spectator);
    let start = s.events.len();
    for g in [&mut s, &mut replay] {
        g.pick("blue", |_, o| *o == OptionDesc::Mana { mana: Blue });
        assert_eq!(g.st.player(A).mana_pool.amounts[Blue.index()], 1);
        assert_eq!(g.st.player(A).drawn_this_turn, 1);
        assert!(has_gate(g));
        assert!(g.can_cast("Test Voyage"));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    assert_eq!(s.events[start..], replay.events);
    assert!(public.redact(&replay.events).contains(&Event::Drew {
        player: A,
        card: HIDDEN
    }));
}

#[test]
fn cr_701_6_countering_the_activation_stops_both_effects_and_leaves_costs_paid() {
    let (mut sc, _) = scene(SOURCE);
    sc.card(B, Hand, "Test End Prism");
    let mut s = Script::new(sc.build());
    s.activate(NAME).pay();
    let id = s.st.stack[0].id;
    s.pass().cast("Test End Prism").target_object(id).pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
}

#[test]
fn cr_605_1a_ignore_draw_replacements_and_prohibitions_when_classifying_the_ability() {
    let source = SOURCE.replace("Produced$ Any", "Produced$ U R");
    for (rule, draws) in [("Test Sealed Page", 0), ("Test Ocean Rain", 2)] {
        let (mut sc, _) = scene(&source);
        sc.card(A, Battlefield, rule);
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast("Test Voyage"));
        s.activate(NAME).pay();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(A).mana_pool.amounts[Blue.index()], 1);
        assert_eq!(s.st.player(A).mana_pool.amounts[Red.index()], 1);
        assert_eq!(s.st.player(A).drawn_this_turn, draws);
    }
}

#[test]
fn incomplete_zero_or_conditional_draws_do_not_reclassify_anything() {
    for bad in [
        "DB$ Draw | NumCards$ 0",
        "DB$ Draw | NumCards$ X",
        "DB$ Draw | ConditionPresent$ Artifact.YouCtrl",
        "DB$ Draw | OptionalDecider$ You",
        "DB$ Draw | SubAbility$ Missing",
    ] {
        assert!(
            !forge_test_blockers(&SOURCE.replace("DB$ Draw", bad)).is_empty(),
            "{bad}"
        );
    }
}
