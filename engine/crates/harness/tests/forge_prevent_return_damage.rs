//! D-1081. Return damage after prevention, once per source.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, events::DamageTarget, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MIRROR: &str = "Name:Test Aurora Mirror\nManaCost:W\nTypes:Instant\n\
A:SP$ Effect | ReplacementEffects$ Shield | SpellDescription$ Text.\n\
SVar:Shield:Event$ DamageDone | ValidSource$ Card.YouDontCtrl,Emblem.YouDontCtrl | ValidTarget$ You,Planeswalker.YouCtrl | ReplaceWith$ Beast | PreventionEffect$ True | ExecuteMode$ PerSource | Description$ Text.\n\
SVar:Beast:DB$ DealDamage | Defined$ ReplacedSource | DamageSource$ EffectSource | NumDmg$ N | ConditionDefined$ ReplacedSource | ConditionPresent$ Card.Creature | ConditionCompare$ GE1 | SubAbility$ Other\n\
SVar:Other:DB$ DealDamage | Defined$ ReplacedSourceController | DamageSource$ EffectSource | NumDmg$ N | ConditionDefined$ ReplacedSource | ConditionPresent$ Card.nonCreature | ConditionCompare$ GE1\n\
SVar:N:ReplaceCount$DamageAmount\nOracle:Text.";
const BOLT: &str = "Name:Test Aurora Burst\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const STORM: &str = "Name:Test Aurora Surge\nManaCost:0\nTypes:Instant\nA:SP$ DamageAll | ValidCards$ Planeswalker | ValidPlayers$ Player | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const MAGE: &str = "Name:Test Aurora Mage\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CUB: &str = "Name:Test Aurora Cub\nManaCost:0\nTypes:Creature Bear\nPT:2/4\nA:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const SPIRIT: &str = "Name:Test Aurora Spirit\nManaCost:0\nTypes:Creature Spirit\nPT:1/1\nA:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const GLASS: &str = "Name:Test Aurora Glass\nManaCost:0\nTypes:Artifact\nA:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const LAW: &str = "Name:Test Clear Rule\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantPreventDamage | Description$ Text.\nOracle:Text.";
const WALL: &str = "Name:Test Veiled Wall\nManaCost:0\nTypes:Enchantment\nR:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ You | Prevent$ True | Description$ Text.\nOracle:Text.";
const NAME: &str = "Test Aurora Mirror";
fn board() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[MIRROR, BOLT, STORM, MAGE, CUB, SPIRIT, GLASS, LAW, WALL],
            &[],
        ),
        1081,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
        sc.card(p, Battlefield, "Plains");
        sc.cards(p, Hand, &[NAME, "Test Aurora Burst"]);
    }
    sc.cards(
        B,
        Battlefield,
        &["Test Aurora Cub", "Test Aurora Spirit", "Test Aurora Glass"],
    );
    sc.card(B, Hand, "Test Aurora Surge");
    sc
}
#[test]
fn a_live_creature_receives_its_own_damage_and_departed_sources_use_lki() {
    for name in ["Test Aurora Cub", "Test Aurora Spirit", "Test Aurora Glass"] {
        let mut s = Script::new(board().build());
        let cub = s.find(B, Battlefield, "Test Aurora Cub").unwrap();
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("prevent")
                && text.contains("creature source")
                && text.contains("planeswalker"),
            "{text}"
        );
        s.cast(NAME).pay();
        let spell = s.st.stack[0].id;
        s.pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass().activate(name).target_player(A).pay().pass_all();
        assert_eq!(s.st.player(A).life, 20);
        assert_eq!(
            s.st.object(cub).damage_marked,
            if name.ends_with("Cub") { 3 } else { 0 }
        );
        assert_eq!(
            s.st.player(B).life,
            if name.ends_with("Glass") { 17 } else { 20 }
        );
        assert_eq!(s.count(|e|matches!(e,Event::DamageDealt{source,amount:3,combat:false,..} if *source==spell)),usize::from(!name.ends_with("Spirit")));
    }
}
#[test]
fn combine_the_same_source_across_player_and_planeswalker() {
    let mut sc = board();
    let walker = sc.card(A, Battlefield, "Test Aurora Mage");
    sc.counters(walker, CounterKind::LOYALTY, 5);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay();
    let spell = s.st.stack[0].id;
    s.pass_all().pass().cast("Test Aurora Surge").pass_all();
    assert_eq!(s.st.object(walker).counters_of(CounterKind::LOYALTY), 5);
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (20, 14));
    assert_eq!(s.count(|e|matches!(e,Event::DamageDealt{source,target:DamageTarget::Player(B),amount:4,combat:false}if *source==spell)),1);
}
#[test]
fn no_damage_returned_for_other_recipients_own_sources_or_unpreventable_hits() {
    for law in [true, false] {
        let mut sc = board();
        let cub = sc.card(A, Battlefield, "Test Aurora Cub");
        if law {
            sc.card(B, Battlefield, "Test Clear Rule");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .pay()
            .pass_all()
            .cast("Test Aurora Burst")
            .target_player(A)
            .pass_all();
        assert_eq!(s.st.player(A).life, 17);
        s.pass().cast("Test Aurora Burst");
        if law {
            s.target_player(A);
        } else {
            s.target_object(cub);
        }
        s.pass_all();
        assert_eq!(s.st.player(B).life, 20);
        assert_eq!(s.st.player(A).life, if law { 14 } else { 17 });
        assert_eq!(s.st.object(cub).damage_marked, if law { 0 } else { 3 });
    }
}
#[test]
fn only_a_forced_reciprocal_loop_is_a_draw() {
    for choice in [false, true] {
        let mut sc = board();
        if choice {
            sc.card(B, Battlefield, "Test Veiled Wall");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .pay()
            .pass_all()
            .pass()
            .cast(NAME)
            .pay()
            .pass_all();
        s.pass()
            .cast("Test Aurora Burst")
            .target_player(A)
            .pass_all();
        if choice {
            assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
            assert_eq!(s.who(), B);
            assert!(s.st.result.is_none());
        } else {
            assert_eq!(s.st.result.unwrap().winner, None);
        }
    }
}
#[test]
fn reject_missing_or_mismatched_halves() {
    for bad in [
        MIRROR.replace("PerSource", "PerTarget"),
        MIRROR.replace("Card.nonCreature", "Card.Creature"),
        MIRROR.replace("ReplacedSourceController", "You"),
        MIRROR.replace("ConditionCompare$ GE1", "ConditionCompare$ GE2"),
        MIRROR.replace("EffectSource", "Self"),
        MIRROR.replace(
            "ReplaceCount$DamageAmount",
            "ReplaceCount$DamageAmount/HalfUp",
        ),
        MIRROR.replace("You,Planeswalker.YouCtrl", "You,Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
