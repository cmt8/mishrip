//! D-960. See docs/rules-notes/d960-linked-mana.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId,
    mana::ManaType::{Blue, Colorless},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const VAULT: &str = "Test Salt Vault";
const LARGE: &str = "Test Salt Idol";
const GIANT: &str = "Test Salt Golem";
const SMALL: &str = "Test Salt Charm";
const LAND: &str = "Name:Test Salt Vault\nManaCost:no cost\nTypes:Land\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Hide | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Hide:DB$ ChangeZone | Origin$ Hand | Destination$ Exile | ChangeNum$ 1 | ChangeType$ Card.Colorless+cmcGE5\n\
 A:AB$ Mana | Cost$ T | Produced$ C | Amount$ Output | SpellDescription$ Text.\n\
 SVar:Output:Count$Compare Hidden GE1.3.1\nSVar:Hidden:Count$ValidExile Card.ExiledWithSource\n\
 A:AB$ ChangeZone | Origin$ Exile | Destination$ Hand | Defined$ ExiledWith | Cost$ T | SpellDescription$ Text.\nOracle:Text.";
const IDOL: &str = "Name:Test Salt Idol\nManaCost:5\nTypes:Artifact\nOracle:";
const GOLEM: &str =
    "Name:Test Salt Golem\nManaCost:8\nTypes:Artifact Creature Golem\nPT:1/1\nOracle:";
const CHARM: &str = "Name:Test Salt Charm\nManaCost:3\nTypes:Artifact\nOracle:";
const BLUE: &str = "Name:Test Salt Ray\nManaCost:4 U\nTypes:Creature Fish\nPT:1/1\nOracle:";
const BOUNCE: &str = "Name:Test Salt Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Land | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Salt Bell\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
fn scene(land: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[land, IDOL, GOLEM, CHARM, BLUE, BOUNCE, COPY], &[]),
        960,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, VAULT);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn play(s: &mut Script) {
    s.pick(
        "land",
        |s, o| matches!(o,OptionDesc::PlayLand{card}if s.name(*card)==VAULT),
    );
}
fn choose(s: &mut Script, name: &str) {
    s.pick("exile", |_, o| *o == OptionDesc::Accept);
    s.pick(
        name,
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}

#[test]
fn cr_605_3b_filter_the_hand_and_change_both_mana_production_and_affordability() {
    let mut sc = scene(LAND);
    sc.cards(A, Hand, &[LARGE, GIANT, SMALL, "Test Salt Ray"]);
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, VAULT).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("return the exiled card") || text.contains("Return the exiled card"),
        "{text}"
    );
    assert!(
        text.contains("{C}{C}{C} instead") && text.contains("colorless"),
        "{text}"
    );
    play(&mut s);
    assert!(!s.can_cast(SMALL));
    s.pass_all().pick("accept", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.options().len(), 2);
    s.pick(
        "idol",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==LARGE),
    );
    assert!(s.can_cast(SMALL));
    assert!(!s.can_cast(GIANT));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast(SMALL).pay().pass_all();
        assert_eq!(g.st.player(A).mana_pool.total(), 0);
        assert!(g.find(A, Battlefield, SMALL).is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_607_2a_decline_or_an_unrelated_exile_yields_the_smaller_amount() {
    let blue = LAND
        .replace("Produced$ C", "Produced$ U")
        .replace("GE1.3.1", "GE1.4.2");
    let mut sc = scene(&blue);
    sc.card(A, Exile, LARGE);
    sc.cards(A, Hand, &[GIANT, SMALL]);
    let mut s = Script::new(sc.build());
    play(&mut s);
    s.pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert!(!s.can_cast(SMALL));
    s.tap(VAULT, Blue);
    assert_eq!(s.st.player(A).mana_pool.amounts[Blue.index()], 2);
}
#[test]
fn cr_607_3_copied_entries_scale_once_and_return_each_linked_card() {
    let mut sc = scene(LAND);
    sc.card(A, Battlefield, "Test Salt Bell");
    sc.cards(A, Hand, &[LARGE, GIANT]);
    sc.card(A, Exile, SMALL);
    let mut s = Script::new(sc.build());
    play(&mut s);
    let trigger = s.st.stack[0].id;
    s.activate("Test Salt Bell")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all();
    choose(&mut s, LARGE);
    s.pass_all();
    choose(&mut s, GIANT);
    let mut mana = Script::new(load_json(&save_json(&s.st)).unwrap());
    mana.tap(VAULT, Colorless);
    assert_eq!(mana.st.player(A).mana_pool.total(), 3);
    s.activate(VAULT).pay().pass_all();
    assert!(s.find(A, Hand, LARGE).is_some() && s.find(A, Hand, GIANT).is_some());
    assert!(s.find(A, Exile, SMALL).is_some());
}
#[test]
fn cr_113_7a_an_announced_return_survives_source_removal() {
    let mut sc = scene(LAND);
    sc.cards(A, Hand, &[LARGE, "Test Salt Wind"]);
    let mut s = Script::new(sc.build());
    play(&mut s);
    s.pass_all();
    choose(&mut s, LARGE);
    s.activate(VAULT)
        .pay()
        .cast("Test Salt Wind")
        .target(VAULT)
        .pass_all();
    assert!(s.find(A, Hand, VAULT).is_some());
    s.pass_all();
    assert!(s.find(A, Hand, LARGE).is_some());
}
#[test]
fn reject_ambiguous_link_or_changed_comparison() {
    for bad in [
        LAND.replace("GE1", "GE2"),
        LAND.replace("GE1.3.1", "GE1.0.1"),
        LAND.replace("ExiledWithSource", "ExiledWithSource+Creature"),
        LAND.replace("Defined$ ExiledWith", "Defined$ Remembered"),
        LAND.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        LAND.replace("Origin$ Hand", "Origin$ Library"),
        LAND.replace("Amount$ Output", "Amount$ Output | Extra$ True"),
        LAND.replace("Cost$ T | Produced", "Cost$ T PayLife<1> | Produced"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
