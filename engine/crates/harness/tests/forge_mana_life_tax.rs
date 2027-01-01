//! D-887. Life increases apply to the ability actually activated.
use card_model::{BasicLandType::Island, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId,
    layers::chars,
    mana::ManaType::{self, Blue, Red},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Hand},
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script,
    text::option_line,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Toll Bridge";
const TAX: &str = "S:Mode$ RaiseCost | ValidSpell$ Activated.ManaAbility | Type$ Ability | ValidCard$ Card.Self | Cost$ PayLife<2> | EffectZone$ All | Description$ Text.";
const LAND: &str = "Name:Test Toll Bridge\nManaCost:no cost\nTypes:Land Desert\n\
K:ETBReplacement:Other:Choose\nSVar:Choose:DB$ ChooseType | Type$ Basic Land | SpellDescription$ Text.\n\
S:Mode$ Continuous | AffectedDefined$ Self | AddType$ ChosenType | Description$ Text.\nOracle:Choose a basic land type. Use the chosen type.";
const SOURCE: &str = "Name:Test Toll Bridge\nManaCost:1\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T PayLife<1> | Produced$ U | SpellDescription$ Text.\n\
A:AB$ Draw | Cost$ T | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const HAND: &str = "Name:Test Toll Bridge\nManaCost:U\nTypes:Creature Spirit\nPT:1/1\nA:AB$ Mana | Cost$ ExileFromHand<1/CARDNAME> | Produced$ U | ActivationZone$ Hand | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Quiet Room\nManaCost:2\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const MASK: &str = "Name:Test Red Dust\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Land.nonBasic | AddType$ Mountain | RemoveLandTypes$ True | Description$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test New View\nManaCost:U\nTypes:Instant\nA:SP$ Draw | Cost$ U PayLife<2> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Echo Rock\nManaCost:2\nTypes:Artifact\nA:AB$ ManaReflected | Cost$ T | ColorOrType$ Type | Valid$ Land.YouCtrl | ReflectProperty$ Produce | SpellDescription$ Text.\nOracle:Text.";
fn taxed(source: &str) -> String {
    source.replace("Oracle:", &format!("{TAX}\nOracle:"))
}
fn scene(source: &str, life: i32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&taxed(source), LOCK, MASK, DRAW, MIRROR], &[]),
        887,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.life(A, life);
    sc
}
fn play(mut sc: Scenario) -> Script {
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.pick("land", |_, o| matches!(o, OptionDesc::PlayLand { .. }))
        .pick("island", |_, o| {
            *o == OptionDesc::BasicLand { kind: Island }
        });
    s
}
fn can(s: &Script, name: &str, m: ManaType) -> bool {
    s.has(|st,o|matches!(o,OptionDesc::TapForMana{source,mana,..} if *mana==m && st.name(*source)==name))
}
#[test]
fn choose_a_land_type_then_pay_for_its_intrinsic_ability() {
    let mut s = play(scene(LAND, 12));
    let id = s.find(A, Battlefield, NAME).unwrap();
    let card = chars(&s.st, id);
    assert!(card.has_subtype("Island") && card.has_subtype("Desert"));
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("cost an additional 2 life to activate."),
        "{text}"
    );
    let v = player_view(&s.st, A);
    let option = s
        .options()
        .iter()
        .find(|o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id))
        .unwrap();
    assert!(option_line(&v, option).contains("pay an additional 2 life"));
    s.tap(NAME, Blue);
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.player(A).life, 10);
    assert_eq!(s.st.player(A).mana_pool.total(), 1);
}
#[test]
fn reserve_the_outer_life_payment_while_activating_mana() {
    for life in [1, 2, 3, 4, 5] {
        let mut sc = scene(LAND, life);
        sc.card(A, Hand, "Test New View");
        let mut s = play(sc);
        assert_eq!(can(&s, NAME, Blue), life >= 2);
        assert_eq!(s.can_cast("Test New View"), life >= 4);
        if life == 5 {
            s.cast("Test New View");
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.tap(NAME, Blue).pay().pass_all();
                assert_eq!(g.st.player(A).life, 1);
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}
#[test]
fn printed_and_intrinsic_tap_abilities_share_a_single_life_reserve() {
    let source = LAND.replace(
        "Oracle:",
        "A:AB$ Mana | Cost$ T | Produced$ R | Amount$ 2 | SpellDescription$ Text.\nOracle:",
    );
    let mut sc = scene(&source, 5);
    sc.card(A, Hand, "Test New View");
    let mut s = play(sc);
    assert!(can(&s, NAME, Blue) && can(&s, NAME, Red));
    s.cast("Test New View").tap(NAME, Blue).pay().pass_all();
    assert_eq!(s.st.player(A).life, 1);
}
#[test]
fn costs_follow_the_current_abilities_and_leave_reflection_unchanged() {
    let mut sc = scene(LAND, 8);
    sc.card(A, Battlefield, "Test Quiet Room");
    sc.card(A, Battlefield, "Test Echo Rock");
    let mut s = play(sc);
    assert!(!can(&s, NAME, Blue));
    assert!(can(&s, "Test Echo Rock", Blue));
    s.tap("Test Echo Rock", Blue);
    assert_eq!(s.st.player(A).life, 8);
    let mut sc = scene(LAND, 8);
    sc.card(A, Battlefield, "Test Quiet Room");
    sc.card(B, Battlefield, "Test Red Dust");
    sc.card(A, Battlefield, NAME);
    let mut s = Script::new(sc.build());
    s.tap(NAME, Red);
    assert_eq!(s.st.player(A).life, 8);
}
#[test]
fn printed_life_and_distinct_increases_stack_only_for_mana_abilities() {
    for life in [4, 6] {
        let mut sc = scene(&taxed(SOURCE), life);
        sc.card(A, Battlefield, NAME);
        let mut s = Script::new(sc.build());
        assert_eq!(can(&s, NAME, Blue), life >= 5);
        if life == 6 {
            s.tap(NAME, Blue);
            assert_eq!(s.st.player(A).life, 1);
        } else {
            s.activate(NAME).pay().pass_all();
            assert_eq!(s.st.player(A).life, life);
            assert_eq!(s.st.zones.hands[0].len(), 1);
        }
    }
}
#[test]
fn an_all_zones_increase_also_applies_from_hand() {
    let mut sc = scene(HAND, 7);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.pick("exile", |_, o| {
        matches!(o, OptionDesc::ExileForMana { mana: Blue, .. })
    });
    assert!(s.find(A, Exile, NAME).is_some());
    assert_eq!(s.st.player(A).life, 5);
}
#[test]
fn unknown_filters_and_prices_must_stay_blocked() {
    for (old, new) in [
        ("Type$ Ability", "Type$ Spell"),
        ("EffectZone$ All", "EffectZone$ Battlefield"),
        ("PayLife<2>", "PayLife<X>"),
        ("PayLife<2>", "PayLife<0>"),
        ("Card.Self", "Land.YouCtrl"),
        ("Activated.ManaAbility", "Activated"),
        ("EffectZone$ All", "EffectZone$ All | Activator$ You"),
    ] {
        assert!(
            !forge_test_blockers(&taxed(LAND).replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
