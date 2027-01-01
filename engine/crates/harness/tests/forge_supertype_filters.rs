//! D-1044. The first word can be a supertype in multiple scopes.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    mana::ManaType as M, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEARCH: &str = "Name:Test Quarry Lens\nManaCost:0\nTypes:Artifact\n\
 A:AB$ ChangeZone | Cost$ T | Origin$ Library | Destination$ Hand | ChangeType$ Legendary | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:Reveal the chosen card.";
const LAND: &str =
    "Name:Test Founding Isle\nManaCost:no cost\nTypes:Legendary Land Island\nOracle:";
const STONE: &str = "Name:Test Old Stone\nManaCost:0\nTypes:Legendary Artifact\nOracle:";
const HERO: &str =
    "Name:Test Ice Hound\nManaCost:0\nTypes:Legendary Snow Creature Dog\nPT:2/5\nOracle:";
const PLAIN: &str = "Name:Test White Hound\nManaCost:0\nTypes:Creature Dog\nPT:2/5\nOracle:";
const WATCH: &str = "Name:Test Trophy Stand\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Legendary | ValidActivatingPlayer$ You | Execute$ Reward | TriggerZones$ Battlefield | ActivationLimit$ 1 | TriggerDescription$ Text.\n\
 SVar:Reward:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const COLD: &str = "Name:Test Icy Wind\nManaCost:0\nTypes:Instant\n\
 A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ X | SpellDescription$ Text.\nSVar:X:Count$Valid Snow.YouCtrl\nOracle:Text.";
const FROST: &str = "Name:Test Frost Lamp\nManaCost:0\nTypes:Snow Artifact\nOracle:";
const PUMP: &str = "Name:Test Heroes' Mantle\nManaCost:0\nTypes:Instant\n\
 A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | NumDef$ +2 | SubAbility$ Grant | SpellDescription$ Text.\n\
 SVar:Grant:DB$ Pump | Defined$ Targeted | KW$ Vigilance | ConditionDefined$ Targeted | ConditionPresent$ Legendary\nOracle:Text.";
const MIRROR: &str = "Name:Test Path Mirror\nManaCost:0\nTypes:Artifact\n\
 A:AB$ ManaReflected | Cost$ T | ColorOrType$ Color | Valid$ Basic.YouCtrl | ReflectProperty$ Produce | SpellDescription$ Text.\nOracle:Text.";
const FIGHT: &str = "Name:Test Last Duel\nManaCost:0\nTypes:Instant\n\
 A:SP$ PutCounter | ValidTgts$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ 1 | ConditionDefined$ ThisTargetedCard | ConditionPresent$ Legendary | SubAbility$ Clash | SpellDescription$ Text.\n\
 SVar:Clash:DB$ Fight | Defined$ ParentTarget | ValidTgts$ Creature.OppCtrl\nOracle:Target creature you control fights target creature an opponent controls.";
const REDUCE: &str = "Name:Test Tale Keeper\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ ReduceCost | ValidCard$ Legendary | Type$ Spell | Activator$ You | Amount$ 1 | Color$ B G | IgnoreGeneric$ True | Description$ Text.\nOracle:Text.";
const TREASURE: &str = "Name:Test Mossy Gem\nManaCost:B G\nTypes:Legendary Artifact\nOracle:";
const PEBBLE: &str = "Name:Test Mossy Pebble\nManaCost:B G\nTypes:Artifact\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                SEARCH, LAND, STONE, HERO, PLAIN, WATCH, COLD, FROST, PUMP, MIRROR, FIGHT, REDUCE,
                TREASURE, PEBBLE,
            ],
            &[],
        ),
        1044,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn search_for_any_legendary_card_or_find_nothing() {
    for find in [false, true] {
        let mut sc = scene();
        let lens = sc.card(A, Battlefield, "Test Quarry Lens");
        let land = sc.card(A, Library, "Test Founding Isle");
        let stone = sc.card(A, Library, "Test Old Stone");
        let hero = sc.card(A, Library, "Test Ice Hound");
        sc.card(A, Library, "Test Frost Lamp");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(lens)).join(" ");
        assert!(text.contains("a legendary card"), "{text}");
        s.activate("Test Quarry Lens").pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options().len(), 3);
        for card in [land, stone, hero] {
            assert!(s.options().contains(&OptionDesc::Card { card }));
        }
        if find {
            s.pick("legendary land", |_, o| {
                *o == OptionDesc::Card { card: land }
            });
        } else {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.find(A, Hand, "Test Founding Isle").is_some(), find);
        assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
        assert_eq!(
            s.count(|e| matches!(e, Event::Revealed { .. })),
            usize::from(find)
        );
    }
}
#[test]
fn a_land_play_does_not_consume_a_legendary_spell_trigger() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Trophy Stand");
    let card = sc.card(A, Hand, "Test Founding Isle");
    sc.cards(
        A,
        Hand,
        &["Test White Hound", "Test Old Stone", "Test Ice Hound"],
    );
    let mut s = Script::new(sc.build());
    s.pick("play land", |_, o| *o == OptionDesc::PlayLand { card });
    assert!(s.st.stack.is_empty());
    s.cast("Test White Hound").pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Old Stone");
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all().cast("Test Ice Hound");
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).life, 22);
}
#[test]
fn conditional_bonus_tests_the_target_and_snow_counts_all_permanents_you_control() {
    let mut sc = scene();
    let hero = sc.card(A, Battlefield, "Test Ice Hound");
    let plain = sc.card(A, Battlefield, "Test White Hound");
    sc.card(A, Battlefield, "Test Frost Lamp");
    sc.card(B, Battlefield, "Test Frost Lamp");
    sc.cards(
        A,
        Hand,
        &[
            "Test Heroes' Mantle",
            "Test Heroes' Mantle",
            "Test Icy Wind",
        ],
    );
    let mut s = Script::new(sc.build());
    for id in [hero, plain] {
        s.cast("Test Heroes' Mantle").target_object(id).pass_all();
        let c = chars(&s.st, id);
        assert_eq!((c.power, c.toughness), (Some(3), Some(7)));
        assert_eq!(c.has(Keyword::Vigilance), id == hero);
    }
    s.cast("Test Icy Wind").target_object(plain).pass_all();
    assert_eq!(s.st.object(plain).damage_marked, 2);
}
#[test]
fn reflected_colors_use_even_tapped_basic_lands_but_not_nonbasic_islands() {
    let mut sc = scene();
    let forest = sc.card(A, Battlefield, "Forest");
    sc.tapped(forest);
    sc.card(A, Battlefield, "Test Founding Isle");
    sc.card(B, Battlefield, "Swamp");
    let mirror = sc.card(A, Battlefield, "Test Path Mirror");
    let mut s = Script::new(sc.build());
    let colors: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana { source, mana, .. } if *source == mirror => Some(*mana),
            _ => None,
        })
        .collect();
    assert_eq!(colors, [M::Green]);
    s.tap("Test Path Mirror", M::Green);
    assert_eq!(s.st.player(A).mana_pool.amounts[M::Green.index()], 1);
}
#[test]
fn the_condition_only_applies_to_the_first_instruction() {
    for (name, damage) in [("Test White Hound", 2), ("Test Ice Hound", 3)] {
        let mut sc = scene();
        let own = sc.card(A, Battlefield, name);
        let opponent = sc.card(B, Battlefield, "Test White Hound");
        sc.card(A, Hand, "Test Last Duel");
        let mut s = Script::new(sc.build());
        s.cast("Test Last Duel")
            .target_object(own)
            .target_object(opponent)
            .pass_all();
        assert_eq!(s.st.object(opponent).damage_marked, damage);
        assert_eq!(s.st.object(own).damage_marked, 2);
    }
}
#[test]
fn discounts_use_the_supertype_independently_of_card_type() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Tale Keeper");
    sc.cards(A, Hand, &["Test Mossy Gem", "Test Mossy Pebble"]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Mossy Pebble"));
    s.cast("Test Mossy Gem").pass_all();
    assert!(s.find(A, Battlefield, "Test Mossy Gem").is_some());
}
#[test]
fn reject_unknown_heads_and_modifiers() {
    for word in ["Legend", "Legendary.Unknown", "LegendaryS", "!Legendary"] {
        assert!(
            !forge_test_blockers(&SEARCH.replace("Legendary", word)).is_empty(),
            "{word}"
        );
    }
    assert!(
        !forge_test_blockers(&MIRROR.replace("Basic.YouCtrl", "Basic.YouCtrl+Unknown")).is_empty()
    );
}
