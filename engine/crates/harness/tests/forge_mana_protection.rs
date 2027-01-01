//! D-1119. Compare the source’s mana value at each relevant time.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, layers::chars, protection,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LOW: &str = "Name:Test Low Gate\nManaCost:1\nTypes:Creature Wall\nPT:0/8\nK:Protection:Card.cmcLE2:mana value 2 or less\nOracle:Text.";
const HIGH: &str = "Name:Test High Gate\nManaCost:3\nTypes:Creature Wall\nPT:0/8\nK:Protection:Card.cmcGE2:mana value 2 or greater\nOracle:Text.";
const BOLT: &str = "Name:Test Long Arrow\nManaCost:X\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const NAME: &str = "Test Long Arrow";
const SMALL: &str = "Name:Test Short Spear\nManaCost:2\nTypes:Artifact\nA:AB$ DamageAll | Cost$ 4 Sac<1/CARDNAME> | ValidCards$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LARGE: &str = "Name:Test Tall Spear\nManaCost:4\nTypes:Artifact\nA:AB$ DamageAll | Cost$ Sac<1/CARDNAME> | ValidCards$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PIN: &str = "Name:Test Cold Pin\nManaCost:2\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const NET: &str = "Name:Test Cold Net\nManaCost:3\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | Affected$ Creature | AffectedDefined$ Enchanted | AddPower$ 3 | Description$ Text.\nOracle:Text.";
const WRATH: &str = "Name:Test Cold Wind\nManaCost:X\nTypes:Sorcery\nA:SP$ DamageAll | ValidCards$ Creature | NumDmg$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
fn scene(bolt: &str, lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LOW, HIGH, bolt, SMALL, LARGE, PIN, NET, WRATH], &[]),
        1119,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    for _ in 0..lands {
        sc.card(A, Battlefield, "Forest");
    }
    sc.card(A, Hand, NAME);
    sc
}
fn values(s: &Script) -> Vec<u32> {
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    match s.decision().prim {
        Primitive::PickNumber { min, max } => (min..=max).collect(),
        _ => s
            .options()
            .iter()
            .map(|o| match o {
                OptionDesc::AnnounceX { value } => *value,
                _ => panic!("{o:?}"),
            })
            .collect(),
    }
}
#[test]
fn a_fixed_spell_and_aura_check_the_inclusive_threshold() {
    let mut sc = scene(BOLT, 5);
    let low = sc.card(B, Battlefield, "Test Low Gate");
    let high = sc.card(B, Battlefield, "Test High Gate");
    sc.cards(A, Hand, &["Test Cold Net", "Test Cold Pin"]);
    let mut s = Script::new(sc.build());
    for (id, end) in [(low, "less"), (high, "greater")] {
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains(&format!("Protection from mana value 2 or {end}")),
            "{text}"
        );
    }
    assert!(!s.can_cast("Test Cold Pin"));
    s.cast("Test Cold Net");
    assert_eq!(s.options().len(), 1);
    s.target_object(low).pay().pass_all();
    assert_eq!(chars(&s.st, low).power, Some(3));
}

#[test]
fn protection_excludes_only_blockers_in_the_stated_range() {
    let mut sc = scene(BOLT, 0);
    let low = sc.card(A, Battlefield, "Test Low Gate");
    let high = sc.card(A, Battlefield, "Test High Gate");
    let small = sc.card(B, Battlefield, "Test Low Gate");
    let large = sc.card(B, Battlefield, "Test High Gate");
    let s = Script::new(sc.build());
    assert!(!protection::may_block(&s.st, large, high));
    assert!(protection::may_block(&s.st, large, low));
    assert!(!protection::may_block(&s.st, small, low));
    assert!(protection::may_block(&s.st, small, high));
}

#[test]
fn x_distinct_targets_can_become_available_together() {
    let spell = BOLT.replace(
        "DealDamage | ValidTgts$ Creature | NumDmg$ X",
        "Tap | ValidTgts$ Creature | TargetMin$ X | TargetMax$ X",
    );
    let mut sc = scene(&spell, 4);
    let low = sc.cards(B, Battlefield, &["Test Low Gate"; 3]);
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(values(&s), [0, 3]);
    s.x(3);
    for &id in &low {
        s.target_object(id);
    }
    s.pay().pass_all();
    for id in low {
        assert!(s.st.object(id).tapped);
    }
}
#[test]
fn one_value_in_the_middle_has_no_legal_target() {
    for x in [1, 3] {
        let mut sc = scene(BOLT, 4);
        let low = sc.card(B, Battlefield, "Test Low Gate");
        let high = sc.card(B, Battlefield, "Test High Gate");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        assert_eq!(values(&s), [0, 1, 3, 4]);
        s.x(x);
        assert_eq!(s.options().len(), 1);
        let id = if x == 1 { high } else { low };
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.target_object(id).pay().pass_all();
            assert_eq!(g.st.object(id).damage_marked, x);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn two_symbols_each_count_and_the_only_possible_target_must_be_affordable() {
    for lands in [3, 4] {
        let mut sc = scene(&BOLT.replace("ManaCost:X", "ManaCost:X X"), lands);
        let low = sc.card(B, Battlefield, "Test Low Gate");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), lands == 4);
        if lands == 4 {
            s.cast(NAME);
            assert_eq!(values(&s), [2]);
            s.x(2).target_object(low).pay().pass_all();
            assert_eq!(s.st.object(low).damage_marked, 2);
        }
    }
}
#[test]
fn a_high_threshold_caps_a_contiguous_numeric_announcement() {
    let mut sc = scene(BOLT, 4);
    let high = sc.card(B, Battlefield, "Test High Gate");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(values(&s), [0, 1]);
    s.x(1).target_object(high).pay().pass_all();
    assert_eq!(s.st.object(high).damage_marked, 1);
}
#[test]
fn damage_without_a_target_uses_the_full_mana_value_on_the_stack() {
    for x in [1, 2, 3] {
        let mut sc = scene(BOLT, 4);
        let low = sc.card(B, Battlefield, "Test Low Gate");
        let high = sc.card(B, Battlefield, "Test High Gate");
        sc.card(A, Hand, "Test Cold Wind");
        let mut s = Script::new(sc.build());
        s.cast("Test Cold Wind").x(x).pay().pass_all();
        assert_eq!(s.st.object(low).damage_marked, if x > 2 { x } else { 0 });
        assert_eq!(s.st.object(high).damage_marked, if x < 2 { x } else { 0 });
    }
}
#[test]
fn damage_by_a_sacrificed_source_uses_its_own_last_value() {
    let mut sc = scene(BOLT, 4);
    let low = sc.card(B, Battlefield, "Test Low Gate");
    sc.cards(A, Battlefield, &["Test Short Spear", "Test Tall Spear"]);
    let mut s = Script::new(sc.build());
    for (name, marks) in [("Test Short Spear", 0), ("Test Tall Spear", 1)] {
        s.activate(name).pay();
        assert!(s.find(A, Graveyard, name).is_some());
        s.pass_all();
        assert_eq!(s.st.object(low).damage_marked, marks);
    }
}
#[test]
fn variable_or_malformed_thresholds_remain_blocked() {
    for value in [
        "cmcLEX",
        "cmcGE-1",
        "cmcLE2+Blue",
        "cmcLE",
        "cmcEQ2",
        "cmcGE+2",
    ] {
        assert!(
            !forge_test_blockers(&LOW.replace("cmcLE2", value)).is_empty(),
            "{value}"
        );
    }
}
