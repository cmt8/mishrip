//! D-1041. Land abilities while a particular kind of counter remains.
use card_model::{CardType, CounterKind as K, Keyword, Supertype, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, mana::ManaType as M,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BEAST: &str = "Name:Test Stone Beast\nManaCost:2\nTypes:Creature Beast\nPT:2/3\n\
 T:Mode$ Attacks | ValidCard$ Creature.Self | Execute$ Mark | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ PutCounter | ValidTgts$ Land | CounterType$ CHARGE | CounterNum$ 1 | SubAbility$ Change\n\
 SVar:Change:DB$ Effect | RememberObjects$ Targeted | StaticAbilities$ Replace | ForgetOnMoved$ Battlefield | ForgetCounter$ CHARGE | Duration$ Permanent\n\
 SVar:Replace:Mode$ Continuous | Affected$ Card.IsRemembered | RemoveLandTypes$ True | RemoveAllAbilities$ True | AddAbility$ Tap | Description$ Text.\n\
 SVar:Tap:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\n\
 T:Mode$ TapsForMana | ValidCard$ Land | Activator$ You | Produced$ C | Execute$ Extra | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
 SVar:Extra:DB$ Mana | Produced$ C\nOracle:Text.";
const GATE: &str = "Name:Test Ice Arch\nManaCost:no cost\nTypes:Snow Artifact Land Forest Gate\nK:Indestructible\n\
 A:AB$ Mana | Cost$ T | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
const ADD: &str = "Name:Test Mist Gate\nManaCost:0\nTypes:Artifact\n\
 A:AB$ PutCounter | Cost$ PayLife<1> | ValidTgts$ Land | CounterType$ CHARGE | CounterNum$ 1 | SubAbility$ Change | SpellDescription$ Text.\n\
 SVar:Change:DB$ Effect | RememberObjects$ Targeted | StaticAbilities$ Add | ForgetOnMoved$ Battlefield | ForgetCounter$ CHARGE | Duration$ Permanent\n\
 SVar:Add:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Island | Description$ Text.\nOracle:Text.";
const PRICE: &str = "Name:Test Twin Glass\nManaCost:C C\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Still Air\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPutCounter | ValidCard$ Land | Description$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Rinse\nManaCost:0\nTypes:Instant\nA:SP$ RemoveCounter | ValidTgts$ Land | CounterType$ CHARGE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Cull Beast\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[BEAST, GATE, ADD, PRICE, STOP, REMOVE, KILL], &[]),
        1041,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Battlefield, "Test Stone Beast");
    let id = sc.card(A, Battlefield, "Test Ice Arch");
    sc.cards(
        A,
        Hand,
        &[
            "Test Twin Glass",
            "Test Rinse",
            "Test Rinse",
            "Test Cull Beast",
        ],
    );
    (sc, id)
}
fn mana(s: &Script, id: ObjectId) -> Vec<M> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == id => Some(*mana),
            _ => None,
        })
        .collect()
}
fn attack(s: &mut Script, id: ObjectId) {
    s.pass_all()
        .pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        })
        .target_object(id);
}
#[test]
fn type_change_and_ability_grant_affect_both_the_planner_and_actual_payment() {
    let (sc, id) = scene();
    let mut s = Script::new(sc.build());
    let beast = s.find(A, Battlefield, "Test Stone Beast").unwrap();
    let text = rules_text(s.st.card_def(beast)).join(" ");
    assert!(
        text.contains("loses all land types and abilities") && text.contains("charge counter"),
        "{text}"
    );
    assert!(!s.can_cast("Test Twin Glass"));
    attack(&mut s, id);
    s.pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    let c = chars(&s.st, id);
    assert!(
        c.is(CardType::Land) && c.is(CardType::Artifact) && c.supertypes.contains(&Supertype::Snow)
    );
    assert!(!c.has_subtype("Gate") && !c.has_subtype("Forest") && !c.has(Keyword::Indestructible));
    assert_eq!(mana(&s, id), [M::Colorless]);
    assert!(s.can_cast("Test Twin Glass"));
    s.tap("Test Ice Arch", M::Colorless);
    assert_eq!(s.st.player(A).mana_pool.amounts[M::Colorless.index()], 2);
    assert!(s.st.stack.is_empty());
    s.cast("Test Twin Glass").pay().pass_all();
    assert_eq!(s.st.player(A).life, 22);
}
#[test]
fn removing_the_last_counter_restores_the_land_even_after_the_attacker_dies() {
    let (mut sc, id) = scene();
    sc.counters(id, K::CHARGE, 1);
    let mut s = Script::new(sc.build());
    attack(&mut s, id);
    s.cast("Test Cull Beast")
        .target("Test Stone Beast")
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(id).counters_of(K::CHARGE), 2);
    assert_eq!(mana(&s, id), [M::Colorless]);
    assert!(!s.can_cast("Test Twin Glass"));
    s.cast("Test Rinse").target_object(id).pass_all();
    assert_eq!(mana(&s, id), [M::Colorless]);
    s.cast("Test Rinse").target_object(id).pass_all();
    let c = chars(&s.st, id);
    assert!(c.has_subtype("Gate") && c.has_subtype("Forest") && c.has(Keyword::Indestructible));
    let choices = mana(&s, id);
    assert!(
        choices.contains(&M::Green)
            && choices.contains(&M::Red)
            && !choices.contains(&M::Colorless)
    );
}
#[test]
fn adding_an_island_type_keeps_every_old_ability_and_requires_a_counter() {
    for (stop, prior) in [(true, true), (true, false), (false, false)] {
        let (mut sc, id) = scene();
        let giver = sc.card(A, Battlefield, "Test Mist Gate");
        if stop {
            sc.card(B, Battlefield, "Test Still Air");
        }
        if prior {
            sc.counters(id, K::CHARGE, 1);
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(giver)).join(" ");
        assert!(
            text.contains("an Island in addition to its other types for as long as"),
            "{text}"
        );
        s.activate("Test Mist Gate").target_object(id).pass_all();
        let c = chars(&s.st, id);
        assert!(c.has_subtype("Gate") && c.has_subtype("Forest") && c.has(Keyword::Indestructible));
        assert_eq!(c.has_subtype("Island"), !stop || prior);
        let choices = mana(&s, id);
        assert!(choices.contains(&M::Green) && choices.contains(&M::Red));
        assert_eq!(choices.contains(&M::Blue), !stop || prior);
        if !stop || prior {
            s.cast("Test Rinse").target_object(id).pass_all();
            assert!(!mana(&s, id).contains(&M::Blue));
        }
    }
}
#[test]
fn block_incomplete_grants_wrong_duration_and_other_targets() {
    for (script, old, new) in [
        (BEAST, "RemoveLandTypes$ True", "RemoveLandTypes$ False"),
        (
            BEAST,
            "RemoveAllAbilities$ True",
            "RemoveAllAbilities$ False",
        ),
        (BEAST, "ForgetCounter$ CHARGE", "ForgetCounter$ LORE"),
        (BEAST, "Cost$ T", "Cost$ T PayLife<1>"),
        (ADD, "AddType$ Island", "AddType$ Creature"),
        (ADD, "ValidTgts$ Land", "ValidTgts$ Artifact"),
        (ADD, "Card.IsRemembered", "Card.Self"),
    ] {
        let bad = script.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
