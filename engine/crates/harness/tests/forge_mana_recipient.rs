//! D-1139. CR 605.1a, 605.3b, 106.12a. Choosing who adds mana.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId,
    mana::ManaType::{Colorless, Green},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BELL: &str = "Name:Test Courier Bell\nManaCost:2\nTypes:Artifact\n\
A:AB$ ChoosePlayer | Cost$ T | Defined$ You | Choices$ Player | ChoiceTitle$ Pick a player | SubAbility$ Give | SpellDescription$ Text.\n\
SVar:Give:DB$ Mana | Defined$ ChosenPlayer | Produced$ C\nOracle:{T}: A player of your choice adds {C}.";
const DOUBLER: &str = "Name:Test Resonance Chamber\nManaCost:3\nTypes:Enchantment\n\
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Permanent | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceMana | ReplaceAmount$ 2\nOracle:Text.";
const COPY: &str = "Name:Test Landsong\nManaCost:3 G\nTypes:Enchantment\n\
T:Mode$ TapsForMana | ValidCard$ Land | Execute$ Add | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
SVar:Add:DB$ ManaReflected | ColorOrType$ Type | ReflectProperty$ Produced | Defined$ TriggeredActivator\n\
Oracle:Whenever a player taps a land for mana, that player adds one mana of any type that land produced.";
const ROCK: &str = "Name:Test Courier Slate\nManaCost:1\nTypes:Artifact\nOracle:";
fn scenario(bell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[bell, DOUBLER, COPY, ROCK], &[]),
        1139,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Test Courier Slate");
    sc
}
fn choose(s: &mut Script, p: PlayerId) {
    assert_eq!(s.kind(), ChoiceKind::ChoosePlayer);
    assert_eq!(s.who(), A);
    assert_eq!(s.options().len(), 3);
    s.pick(
        "mana recipient",
        |_, o| matches!(o,OptionDesc::Player{player} if *player==p),
    );
}
fn pool(s: &Script, p: PlayerId) -> u32 {
    s.st.player(p).mana_pool.amounts[Colorless.index()]
}
#[test]
fn tap_first_then_choose_any_live_player_without_a_stack_item() {
    let mut sc = scenario(BELL);
    let source = sc.card(A, Battlefield, "Test Courier Bell");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(source)).join(" ");
    assert_eq!(words, "{T}: A player of your choice adds {C}.");
    s.tap("Test Courier Bell", Colorless);
    assert!(s.st.object(source).tapped);
    assert!(s.st.stack.is_empty());
    assert_eq!(pool(&s, A), 0);
    for p in [A, B, C] {
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        choose(&mut g, p);
        assert!(g.st.stack.is_empty());
        assert_eq!(g.kind(), ChoiceKind::Priority);
        for q in [A, B, C] {
            assert_eq!(pool(&g, q), u32::from(p == q));
        }
    }
}
#[test]
fn production_multiplier_watches_the_activator_not_the_recipient() {
    for owner in [A, B] {
        let mut sc = scenario(BELL);
        sc.card(A, Battlefield, "Test Courier Bell");
        sc.card(owner, Battlefield, "Test Resonance Chamber");
        let mut s = Script::new(sc.build());
        s.tap("Test Courier Bell", Colorless);
        choose(&mut s, B);
        assert_eq!(pool(&s, A), 0);
        assert_eq!(pool(&s, B), if owner == A { 2 } else { 1 });
    }
}
#[test]
fn payment_allows_a_gift_only_when_the_activator_can_still_pay() {
    for spare in [false, true] {
        let mut sc = scenario(BELL);
        sc.card(A, Battlefield, "Test Courier Bell");
        if spare {
            sc.card(A, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Courier Slate")
            .tap("Test Courier Bell", Colorless);
        if spare {
            choose(&mut s, B);
            s.tap("Forest", Green);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(pool(&s, B), u32::from(spare));
        assert_eq!(pool(&s, A), 0);
        s.pass_all();
        assert!(s.find(A, Battlefield, "Test Courier Slate").is_some());
    }
}
#[test]
fn tap_triggers_can_pay_for_the_spell_even_if_the_output_goes_elsewhere() {
    let land = BELL.replace("ManaCost:2\nTypes:Artifact", "ManaCost:no cost\nTypes:Land");
    let mut sc = scenario(&land);
    sc.card(A, Battlefield, "Test Courier Bell");
    sc.card(B, Battlefield, "Test Landsong");
    let mut s = Script::new(sc.build());
    s.cast("Test Courier Slate")
        .tap("Test Courier Bell", Colorless);
    choose(&mut s, C);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(pool(&s, A), 0);
    assert_eq!(pool(&s, C), 1);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Courier Slate").is_some());
}
#[test]
fn different_recipients_targets_and_additional_instructions_are_not_inferred() {
    for bad in [
        BELL.replace("Defined$ You", "Defined$ Opponent"),
        BELL.replace("Choices$ Player", "Choices$ Opponent"),
        BELL.replace("Choices$ Player", "ValidTgts$ Player"),
        BELL.replace("Defined$ ChosenPlayer", "Defined$ You"),
        BELL.replace("Produced$ C", "Produced$ Any"),
        BELL.replace("Produced$ C", "Produced$ C | Amount$ 2"),
        BELL.replace("Cost$ T", "Cost$ 1 T"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2731. The activation doesn't announce a color. Only the
// recipient chooses it, while this mana ability resolves.
fn colored() -> String {
    BELL.replace("Produced$ C", "Produced$ Any").replace(
        "A player of your choice adds {C}.",
        "Pick a player. That player adds one mana of any color they choose.",
    )
}
fn select_color(s: &mut Script, p: PlayerId, color: engine_core::mana::ManaType) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseColor, p));
    assert_eq!(s.options().len(), 5);
    assert!(!s.options().contains(&OptionDesc::Mana { mana: Colorless }));
    s.pick("color", |_, o| *o == OptionDesc::Mana { mana: color });
}
#[test]
fn the_recipient_chooses_after_the_tap_and_multipliers_watch_the_activator() {
    assert_eq!(forge_test_blockers(&colored()), Vec::<String>::new());
    let mut sc = scenario(&colored());
    let source = sc.card(A, Battlefield, "Test Courier Bell");
    sc.card(A, Battlefield, "Test Resonance Chamber");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("That player adds") && text.contains("color they choose"),
        "{text}"
    );
    assert!(!s.has(|_, o| matches!(o,OptionDesc::TapForMana{source:id,..}if *id==source)));
    s.activate("Test Courier Bell");
    assert!(s.st.object(source).tapped);
    assert!(s.st.stack.is_empty());
    for recipient in [A, B, C] {
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        choose(&mut g, recipient);
        let hash = g.st.state_hash();
        let mut g = Script::new(load_json(&save_json(&g.st)).unwrap());
        assert_eq!(g.st.state_hash(), hash);
        select_color(&mut g, recipient, Green);
        for p in [A, B, C] {
            assert_eq!(
                g.st.player(p).mana_pool.amounts[Green.index()],
                if p == recipient { 2 } else { 0 }
            );
        }
        assert_eq!((g.who(), g.kind()), (A, ChoiceKind::Priority));
        assert!(g.st.stack.is_empty());
    }
}
#[test]
fn nested_cast_keeps_the_gift_in_the_other_pool_and_returns_to_the_original_payer() {
    use engine_core::mana::ManaType::Blue;
    let mut sc = scenario(&colored());
    sc.card(A, Battlefield, "Test Courier Bell");
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Courier Slate").activate("Test Courier Bell");
    choose(&mut s, B);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    select_color(&mut s, B, Blue);
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::PayMana));
    s.tap("Forest", Green).pass_all();
    assert_eq!(s.st.player(B).mana_pool.amounts[Blue.index()], 1);
    assert!(s.find(A, Battlefield, "Test Courier Slate").is_some());
    assert_eq!(s.st.player(A).mana_pool.amounts, [0; 6]);
}

#[test]
fn a_color_required_for_the_cost_cannot_be_given_away_or_substituted() {
    // Different color choices are all legal for a gift. A matching
    // mana trigger can't guarantee the required red in that case.
    for matching_trigger in [false, true] {
        let mut bell = colored();
        if matching_trigger {
            bell = bell.replace("ManaCost:2\nTypes:Artifact", "ManaCost:no cost\nTypes:Land");
        }
        let spell = ROCK.replace("ManaCost:1", "ManaCost:R");
        let mut sc = Scenario::new(
            GameConfig::free_for_all(3),
            forge_test_catalog(&[&bell, &spell, COPY], &[]),
            2731,
        );
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Hand, "Test Courier Slate");
        sc.card(A, Battlefield, "Test Courier Bell");
        if matching_trigger {
            sc.card(B, Battlefield, "Test Landsong");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Courier Slate").activate("Test Courier Bell");
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(
            s.st.player(A).mana_pool.amounts[engine_core::mana::ManaType::Red.index()],
            u32::from(matching_trigger)
        );
        s.pass_all();
        assert!(s.find(A, Battlefield, "Test Courier Slate").is_some());
    }
}
#[test]
fn recipient_can_choose_freely_when_every_color_also_supplies_the_generic_cost() {
    use engine_core::mana::ManaType::Black;
    let land = colored().replace("ManaCost:2\nTypes:Artifact", "ManaCost:no cost\nTypes:Land");
    let mut sc = scenario(&land);
    sc.card(A, Battlefield, "Test Courier Bell");
    sc.card(B, Battlefield, "Test Landsong");
    let mut s = Script::new(sc.build());
    s.cast("Test Courier Slate").activate("Test Courier Bell");
    choose(&mut s, C);
    select_color(&mut s, C, Black);
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::Priority));
    assert_eq!(s.st.player(C).mana_pool.amounts[Black.index()], 1);
    assert_eq!(s.st.player(A).mana_pool.amounts, [0; 6]);
}
#[test]
fn without_another_source_the_activator_can_still_choose_any_color_for_generic_mana() {
    let mut sc = scenario(&colored());
    sc.card(A, Battlefield, "Test Courier Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test Courier Slate").activate("Test Courier Bell");
    select_color(&mut s, A, Green);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Courier Slate").is_some());
}
#[test]
fn reject_wrong_color_chooser_or_extra_mana() {
    for (a, b) in [
        ("they choose", "you choose"),
        ("Produced$ Any", "Produced$ Any | Amount$ 2"),
        ("Defined$ ChosenPlayer", "Defined$ You"),
        ("Choices$ Player", "ValidTgts$ Player"),
    ] {
        assert!(
            !forge_test_blockers(&colored().replace(a, b)).is_empty(),
            "{a}"
        );
    }
}
