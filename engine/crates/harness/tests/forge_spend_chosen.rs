//! D-416. See docs/rules-notes/d416-spend-chosen.md.
use card_model::Color;
use engine_core::mana::ManaType::{Blue, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Tinted Desk";
const DESK: &str = "Name:Test Tinted Desk\nManaCost:0\nTypes:Artifact\n\
K:ETBReplacement:Other:Tint\nSVar:Tint:DB$ ChooseColor | Defined$ You | SpellDescription$ Text.\n\
A:AB$ Draw | Cost$ 3 T | NumCards$ 2 | ManaRestriction$ ChosenColor | SpellDescription$ Text.\nOracle:Spend only mana of the chosen color to activate this ability.";
const STONE: &str = "Name:Test Ink\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ U | Amount$ 3 | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
const LENS: &str = "Name:Test Lens\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ 1 T | Produced$ U U | SpellDescription$ Text.\nOracle:Text.";
const CUT: &str = "Name:Test Clerk\nManaCost:U\nTypes:Creature Human\nPT:2/2\nS:Mode$ ReduceCost | Type$ Ability | ValidCard$ Artifact.YouCtrl | AffectedZone$ Battlefield | Amount$ 3 | MinMana$ 1 | Description$ Text.\nOracle:Text.";
fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![DESK];
    cards.extend(extra);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&cards, &[]),
        416,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 15);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn choose(s: &mut Script, color: Color) {
    s.cast(NAME)
        .pass_all()
        .pick("color", |_, o| *o == OptionDesc::Color { color });
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id))
}
#[test]
fn cr_118_3_color_is_checked_for_this_activation_and_this_source() {
    let mut sc = scene(&[]);
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, &["Island", "Island", "Island", "Forest"]);
    let mut s = Script::new(sc.build());
    choose(&mut s, Color::Blue);
    let first = s.find(A, Battlefield, NAME).unwrap();
    choose(&mut s, Color::Green);
    let second = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| id != first && s.name(id) == NAME)
        .unwrap();
    assert!(offered(&s, first));
    assert!(!offered(&s, second));
    let text = card_model::describe::rules_text(s.st.card_def(first)).join(" ");
    assert!(
        text.contains("{3}") && text.contains("Spend only mana of the chosen color"),
        "{text}"
    );
    s.tap("Forest", Green).activate(NAME).tap("Island", Blue);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pay().pass_all();
        assert_eq!(g.st.player(A).mana_pool.amounts[Green.index()], 1);
        assert!(g.st.object(first).tapped);
        assert!(!g.st.object(second).tapped);
        assert_eq!(g.st.zones.hands[A.index()].len(), 2);
        assert_eq!(
            g.count(|e| matches!(e, Event::ManaPaid { amount: 3, .. })),
            1
        );
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_118_7_apply_generic_discounts_and_minimum_first() {
    for (minimum, land, ok) in [
        (true, "Forest", false),
        (true, "Island", true),
        (false, "Forest", true),
    ] {
        let cut = if minimum {
            CUT.into()
        } else {
            CUT.replace("MinMana$ 1 | ", "")
        };
        let mut sc = scene(&[&cut]);
        sc.cards(A, Battlefield, &["Test Clerk", land]);
        let mut s = Script::new(sc.build());
        choose(&mut s, Color::Blue);
        let id = s.find(A, Battlefield, NAME).unwrap();
        assert_eq!(offered(&s, id), ok);
        if ok {
            let land = s.find(A, Battlefield, land).unwrap();
            s.activate(NAME).pay().pass_all();
            assert_eq!(s.st.object(land).tapped, minimum);
            assert_eq!(s.st.zones.hands[A.index()].len(), 2);
        }
    }
}
#[test]
fn cr_106_6_a_producers_spending_restriction_also_applies() {
    let mut sc = scene(&[STONE]);
    sc.card(A, Battlefield, "Test Ink");
    let mut s = Script::new(sc.build());
    choose(&mut s, Color::Blue);
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert!(!offered(&s, id));
    s.tap("Test Ink", Blue);
    assert!(!offered(&s, id));
}
#[test]
fn cr_605_3b_a_filter_can_spend_other_mana_for_its_own_activation() {
    let mut sc = scene(&[LENS]);
    sc.cards(A, Battlefield, &["Test Lens", "Forest", "Island"]);
    let mut s = Script::new(sc.build());
    choose(&mut s, Color::Blue);
    s.activate(NAME)
        .tap("Forest", Green)
        .tap("Test Lens", Blue)
        .pay()
        .pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
}
#[test]
fn cr_607_5a_no_chosen_color_supplies_no_matching_mana() {
    let mut sc = scene(&[]);
    let source = sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Island", "Island", "Island"]);
    let s = Script::new(sc.build());
    assert!(!offered(&s, source));
}
#[test]
fn cr_607_2d_sacrificing_the_source_after_announcing_the_ability_preserves_its_choice() {
    let desk=DESK.replace("Cost$ 3 T","Cost$ 3").replace("Oracle:","A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ U | Amount$ 3 | SpellDescription$ Text.\nOracle:");
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&desk], &[]),
        416,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 15);
    }
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    choose(&mut s, Color::Blue);
    s.activate(NAME).tap(NAME, Blue).pay().pass_all();
    assert!(
        s.find(A, engine_core::zones::Zone::Graveyard, NAME)
            .is_some()
    );
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
}
#[test]
fn reject_nonmatching_prices_or_unlinked_choices() {
    for bad in [
        DESK.replace("ChosenColor", "Treasure"),
        DESK.replace("ChosenColor", ""),
        DESK.replace("3 T", "2 U T"),
        DESK.replace("3 T", "X T"),
        DESK.replace("K:ETBReplacement:Other:Tint\n", ""),
        DESK.replace(
            "ManaRestriction$ ChosenColor",
            "ManaRestriction$ ChosenColor | ActivationZone$ Graveyard",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
