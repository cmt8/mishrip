//! D-1713. A graveyard source pays for a distinct reflexive ability.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RUNE:&str="Name:Test Restless Rune
ManaCost:1
Types:Sorcery
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
T:Mode$ SpellCast | ValidCard$ Card.Colorless+cmcGE3+YouCtrl | TriggerZones$ Graveyard | Execute$ Offer | TriggerDescription$ Text.
SVar:Offer:AB$ ImmediateTrigger | Cost$ ExileFromGrave<1/CARDNAME> | Execute$ Lift | TriggerDescription$ Text.
SVar:Lift:DB$ ChangeZoneAll | Origin$ Battlefield | Destination$ Hand | ChangeType$ Permanent.nonLand+YouDontCtrl
Oracle:Gain 1 life. Whenever you cast a colorless spell with mana value 3 or greater, you may exile this card from your graveyard. When you do, return all nonland permanents your opponents control to their owners' hands.";
const NAME: &str = "Test Restless Rune";
const WIND: &str = "Name:Test Hollow Wind\nManaCost:X\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const FRESH: &str = "Name:Test Sudden Sun\nManaCost:0\nTypes:Artifact\nK:Flash\nOracle:Flash";
const GREEN: &str =
    "Name:Test Towering Elm\nManaCost:2 G\nTypes:Creature Treefolk\nPT:2/4\nOracle:";
const REMOVE: &str = "Name:Test Rootless\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Copy Note\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Activated,Triggered,Instant,Sorcery | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target activated or triggered ability or instant or sorcery spell. You may choose new targets for the copy.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RUNE, WIND, FRESH, GREEN, REMOVE, MIRROR], &[]),
        1713,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
        sc.card(p, Graveyard, NAME);
        sc.card(p, Battlefield, "Test Towering Elm");
    }
    sc.cards(A, Battlefield, &["Forest"; 7]);
    sc.card(B, Battlefield, "Island");
    sc.cards(
        A,
        Hand,
        &["Test Hollow Wind", "Test Hollow Wind", "Test Towering Elm"],
    );
    sc.cards(
        B,
        Hand,
        &["Test Sudden Sun", "Test Rootless", "Test Copy Note"],
    );
    sc
}
fn pay(s: &mut Script) {
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::PayUnlessCost));
    s.pick(
        "exile",
        |_, o| matches!(o,OptionDesc::PayCost{cost} if cost.exile_self),
    );
}
#[test]
fn cr_603_12_cast_price_then_independent_trigger_then_original_spell() {
    let mut s = Script::new(scene().build());
    let rune = s.find(A, Graveyard, NAME).unwrap();
    let text = rules_text(s.st.card_def(rune)).join(" ");
    assert!(
        text.contains("colorless spell with mana value 3")
            && text.contains("exile this card from your graveyard. When you do")
            && text.contains("When you do"),
        "{text}"
    );
    s.cast("Test Hollow Wind").x(3).pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        pay(game);
        assert!(game.find(A, Exile, NAME).is_some());
        assert!(game.find(B, Graveyard, NAME).is_some());
        assert!(game.find(B, Battlefield, "Test Towering Elm").is_some());
        assert_eq!(game.st.stack.len(), 2);
        game.pass()
            .cast("Test Sudden Sun")
            .pay()
            .pass_all()
            .pass_all();
        assert!(game.find(B, Hand, "Test Sudden Sun").is_some());
        assert!(game.find(B, Hand, "Test Towering Elm").is_some());
        assert!(game.find(A, Battlefield, "Test Towering Elm").is_some());
        assert!(game.find(B, Battlefield, "Island").is_some());
        assert_eq!(game.st.player(A).life, 40);
        game.pass_all();
        assert_eq!(game.st.player(A).life, 43);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn cr_601_2i_check_color_value_and_owner_and_allow_decline() {
    let mut s = Script::new(scene().build());
    s.cast("Test Towering Elm").pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test Hollow Wind").x(1).pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test Hollow Wind").x(3).pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.find(A, Graveyard, NAME).is_some());
}
#[test]
fn cr_400_7_a_second_trigger_cannot_spend_the_same_card_twice() {
    let mut s = Script::new(scene().build());
    for _ in 0..2 {
        s.cast("Test Hollow Wind").x(3).pay();
    }
    assert_eq!(s.st.stack.len(), 4);
    s.pass_all();
    pay(&mut s);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn cr_118_3_an_opponent_copying_the_trigger_cannot_exile_the_owners_card() {
    let mut s = Script::new(scene().build());
    s.cast("Test Hollow Wind").x(3).pay();
    let trigger = s.st.stack.last().unwrap().id;
    s.pass()
        .cast("Test Copy Note")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 2);
    let rune = s.find(A, Graveyard, NAME).unwrap();
    s.pass()
        .cast("Test Rootless")
        .target_object(rune)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn reject_unknown_prices_sources_or_followups() {
    for bad in [
        RUNE.replace("GE3", "GT3"),
        RUNE.replace("YouCtrl", "OppCtrl"),
        RUNE.replace("1/CARDNAME", "2/CARDNAME"),
        RUNE.replace("ImmediateTrigger", "DelayedTrigger"),
        RUNE.replace("When you do", "If you do"),
        RUNE.replace("Destination$ Hand", "Destination$ Exile"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
