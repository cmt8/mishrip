//! D-813. See docs/rules-notes/d813-exchange-life-stat.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FISH: &str = "Test Gloss Fish";
const HARE: &str = "Test Broad Hare";
const TRADE: &str = "Name:Test Gloss Fish\nManaCost:2\nTypes:Creature Fish\nPT:2/7\n\
 A:AB$ ExchangeLifeVariant | Cost$ T | ValidTgts$ Opponent | Mode$ Toughness | SpellDescription$ Text.\nOracle:Text.";
const OWN: &str = "Name:Test Broad Hare\nManaCost:3\nTypes:Creature Rabbit\nPT:3/5\n\
 A:AB$ ExchangeLifeVariant | Cost$ 0 | Defined$ You | Mode$ Power | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Glass Basin\nManaCost:3\nTypes:Artifact\n\
 S:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const BOOST: &str = "Name:Test Gloss Boost\nManaCost:0\nTypes:Instant\n\
 A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +3 | NumDef$ +2 | SpellDescription$ Text.\nOracle:Text.";
const SWITCH: &str = "Name:Test Gloss Twist\nManaCost:0\nTypes:Instant\n\
 A:SP$ Pump | ValidTgts$ Creature | KW$ HIDDEN CARDNAME's power and toughness are switched | SpellDescription$ Text.\nOracle:Text.";
const DESTROY: &str = "Name:Test Gloss Break\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Ripple Echo\nManaCost:2\nTypes:Artifact\n\
 R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Twice | Description$ Text.\n\
 SVar:Twice:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ More\nSVar:More:ReplaceCount$LifeGained/Twice\nOracle:Text.";
const SAFE: &str = "Name:Test River Blessing\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | Layer$ CantHappen | Description$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TRADE, OWN, LOCK, BOOST, SWITCH, DESTROY, GAIN, SAFE], &[]),
        813,
    );
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::End);
    sc.cards(
        A,
        Hand,
        &["Test Gloss Boost", "Test Gloss Twist", "Test Gloss Break"],
    );
    sc
}
fn stats(s: &Script, id: ObjectId) -> (i32, i32) {
    let c = chars(&s.st, id);
    (c.power.unwrap(), c.toughness.unwrap())
}
#[test]
fn cr_613_4_the_new_base_toughness_keeps_counters_and_modifiers() {
    let mut sc = setup();
    let id = sc.card(A, Battlefield, FISH);
    sc.counters(id, CounterKind::PlusOne, 1);
    sc.life(B, 21);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("Exchange target opponent's life total") && text.contains("toughness"),
        "{text}"
    );
    s.activate(FISH);
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::Target {
            target: engine_core::stack::Target::Player(A)
        }
    )));
    s.target_player(B).pay();
    s.cast("Test Gloss Boost")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(stats(&s, id), (6, 10));
    s.pass_all();
    assert_eq!(s.st.player(B).life, 10);
    assert_eq!(s.st.player(B).life_lost_this_turn, 11);
    assert_eq!(stats(&s, id), (6, 24));
    s.pass_all();
    assert_eq!(stats(&s, id), (3, 22));
}
#[test]
fn cr_613_4d_a_switch_changes_the_read_value_then_applies_after_the_new_setting() {
    let mut sc = setup();
    let id = sc.card(A, Battlefield, FISH);
    sc.life(B, 16);
    let mut s = Script::new(sc.build());
    s.activate(FISH).target_player(B).pay();
    s.cast("Test Gloss Twist")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 2);
    assert_eq!(stats(&s, id), (16, 2));
    s.pass_all();
    assert_eq!(stats(&s, id), (2, 16));
}
#[test]
fn cr_119_7_and_119_8_prohibition_in_either_direction_prevents_both_sides() {
    for start in [3, 20] {
        let mut sc = setup();
        sc.life(B, start);
        sc.card(B, Battlefield, "Test Glass Basin");
        let id = sc.card(A, Battlefield, FISH);
        let mut s = Script::new(sc.build());
        s.activate(FISH).target_player(B).pay().pass_all();
        assert_eq!(stats(&s, id), (2, 7));
        assert_eq!(s.st.player(B).life, start);
        assert_eq!(s.count(|e| matches!(e, Event::LifeChanged { .. })), 0);
    }
}
#[test]
fn cr_701_12a_losing_the_source_leaves_the_player_unchanged() {
    let mut sc = setup();
    let id = sc.card(A, Battlefield, FISH);
    let mut s = Script::new(sc.build());
    s.activate(FISH).target_player(B).pay();
    s.cast("Test Gloss Break")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert!(s.find(A, Graveyard, FISH).is_some());
}
#[test]
fn order_replacements_before_changing_either_side_then_use_the_original_life_total() {
    let mut sc = setup();
    let id = sc.card(A, Battlefield, FISH);
    sc.life(B, 3);
    sc.cards(B, Battlefield, &["Test Ripple Echo", "Test Ripple Echo"]);
    let mut s = Script::new(sc.build());
    s.activate(FISH).target_player(B).pay().pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::ChooseReplacement));
    assert_eq!(stats(&s, id), (2, 7));
    assert_eq!(s.st.player(B).life, 3);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(stats(g, id), (2, 3));
        assert_eq!(g.st.player(B).life, 19);
        assert_eq!(g.st.player(B).life_gained_this_turn, 16);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_untargeted_power_exchange_is_signed_and_the_most_recent_setting_wins() {
    let mut sc = setup();
    let id = sc.card(A, Battlefield, HARE);
    sc.card(A, Battlefield, "Test River Blessing");
    sc.life(A, -2);
    let mut s = Script::new(sc.build());
    s.activate(HARE).pay().pass_all();
    assert_eq!(s.st.player(A).life, 3);
    assert_eq!(stats(&s, id), (-2, 5));
    s.activate(HARE).pay().pass_all();
    assert_eq!(s.st.player(A).life, -2);
    assert_eq!(stats(&s, id), (3, 5));
}
#[test]
fn reject_unsupported_modes_subjects_and_continuations() {
    for bad in [
        TRADE.replace("Mode$ Toughness", "Mode$ Loyalty"),
        TRADE.replace("ValidTgts$ Opponent", "ValidTgts$ Creature"),
        TRADE.replace("ValidTgts$ Opponent", "ValidTgts$ Opponent | TargetMax$ 2"),
        TRADE.replace("Mode$ Toughness", "Mode$ Toughness | SubAbility$ Missing"),
        OWN.replace("Defined$ You", "Defined$ Opponent"),
        OWN.replace("Mode$ Power", "Mode$ Power | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
