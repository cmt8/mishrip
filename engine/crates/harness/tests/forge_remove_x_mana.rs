//! D-1159. Counter payments announce an X local to the mana activation.
use card_model::{CounterKind, CounterName, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive,
    mana::ManaType::{Blue, Colorless, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BANK: &str = "Name:Test Storage Bell\nManaCost:2\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T SubCounter<X/STORAGE> | Produced$ C | Amount$ X | SpellDescription$ Text.\n\
SVar:X:Count$xPaid\nOracle:Text.";
const PRISM: &str = "Name:Test Storage Prism\nManaCost:2\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T SubCounter<X/STORAGE> | Produced$ Combo Any | Amount$ X | RestrictValid$ Spell.Dragon,Activated.Dragon+inZoneBattlefield | SpellDescription$ Text.\n\
SVar:X:Count$xPaid\nOracle:Text.";
const DRAGON: &str = "Name:Test Wind Dragon\nManaCost:R U\nTypes:Creature Dragon\nPT:2/3\n\
A:AB$ GainLife | Cost$ U | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Wind Bird\nManaCost:R U\nTypes:Creature Bird\nPT:2/2\nOracle:Text.";
const VAULT: &str = "Name:Test Storage Vault\nManaCost:C C C\nTypes:Artifact\nOracle:Text.";
const GATE: &str = "Name:Test Storage Gate\nManaCost:X C\nTypes:Artifact\nOracle:Text.";
const MULTIPLIER: &str = "Name:Test Storage Mirror\nManaCost:3\nTypes:Enchantment\n\
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Permanent | ReplaceWith$ Twice | Description$ Text.\n\
SVar:Twice:DB$ ReplaceMana | ReplaceAmount$ 2\nOracle:Text.";
fn storage() -> CounterKind {
    CounterKind::Named(CounterName::new("storage").unwrap())
}
fn board(bell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[bell, PRISM, DRAGON, BIRD, VAULT, GATE, MULTIPLIER], &[]),
        1159,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Storage Vault",
            "Test Storage Gate",
            "Test Wind Dragon",
            "Test Wind Bird",
        ],
    );
    sc
}
fn source(sc: &mut Scenario, name: &str, n: u32) -> ObjectId {
    let id = sc.card(A, Battlefield, name);
    sc.counters(id, storage(), n);
    sc.counters(id, CounterKind::CHARGE, 1);
    id
}
#[test]
fn choose_before_tapping_and_keep_unused_counters() {
    for x in [0, 2, 4] {
        let mut sc = board(BANK);
        let id = source(&mut sc, "Test Storage Bell", 4);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("Remove X storage counters") && text.contains("equal to X"),
            "{text}"
        );
        s.tap("Test Storage Bell", Colorless);
        assert_eq!(s.kind(), ChoiceKind::ChooseX);
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 4 });
        assert!(!s.st.object(id).tapped);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut replay] {
            t.x(x);
            assert!(t.st.object(id).tapped);
            assert_eq!(t.st.object(id).counters_of(storage()), 4 - x);
            assert_eq!(t.st.object(id).counters_of(CounterKind::CHARGE), 1);
            assert_eq!(t.st.player(A).mana_pool.amounts[Colorless.index()], x);
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn a_zero_activation_is_legal_but_cannot_pay() {
    for name in ["Test Storage Bell", "Test Storage Prism"] {
        let mut sc = board(BANK);
        let id = source(&mut sc, name, 0);
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast("Test Wind Dragon") && !s.can_cast("Test Storage Vault"));
        s.activate(name);
        assert!(s.st.object(id).tapped);
        assert_eq!(s.st.player(A).mana_pool.amounts, [0; 6]);
        assert!(s.st.player(A).restricted_mana.is_empty());
    }
}
#[test]
fn announce_the_mana_activation_independently_of_the_spell() {
    let mut sc = board(BANK);
    let id = source(&mut sc, "Test Storage Bell", 4);
    let mut s = Script::new(sc.build());
    s.cast("Test Storage Gate")
        .x(2)
        .tap("Test Storage Bell", Colorless);
    assert_eq!(
        s.options(),
        &[
            OptionDesc::AnnounceX { value: 3 },
            OptionDesc::AnnounceX { value: 4 }
        ]
    );
    s.x(4).pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Storage Gate").is_some());
    assert_eq!(s.st.object(id).counters_of(storage()), 0);
    assert_eq!(s.st.player(A).mana_pool.amounts[Colorless.index()], 1);
}
#[test]
fn production_replacement_changes_yield_only_once() {
    let mut sc = board(BANK);
    let id = source(&mut sc, "Test Storage Bell", 2);
    sc.card(A, Battlefield, "Test Storage Mirror");
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Storage Vault"));
    s.cast("Test Storage Vault")
        .tap("Test Storage Bell", Colorless)
        .x(2)
        .pay()
        .pass_all();
    assert_eq!(s.st.object(id).counters_of(storage()), 0);
    assert_eq!(s.st.player(A).mana_pool.amounts[Colorless.index()], 1);
}
#[test]
fn reserve_counters_for_an_ability_being_paid() {
    let combined=BANK.replace("SVar:X:", "A:AB$ GainLife | Cost$ C SubCounter<2/STORAGE> | LifeAmount$ 4 | SpellDescription$ Text.\nSVar:X:");
    for n in [2, 3, 4] {
        let mut sc = board(&combined);
        let id = source(&mut sc, "Test Storage Bell", n);
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)),
            n >= 3
        );
        if n >= 3 {
            s.activate("Test Storage Bell")
                .tap("Test Storage Bell", Colorless);
            assert_eq!(s.options().len(), (n - 2) as usize);
            s.x(1).pay().pass_all();
            assert_eq!(s.st.player(A).life, 44);
            assert_eq!(s.st.object(id).counters_of(storage()), n - 3);
        }
    }
}
#[test]
fn mixed_colors_are_usable_only_for_matching_spells_or_activations() {
    let mut sc = board(BANK);
    let id = source(&mut sc, "Test Storage Prism", 3);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Wind Dragon"));
    assert!(!s.can_cast("Test Wind Bird"));
    s.tap("Test Storage Prism", Red).x(3);
    assert!(s.st.object(id).tapped);
    assert_eq!(s.kind(), ChoiceKind::ChooseColor);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut replay] {
        for _ in 0..2 {
            t.pick("blue", |_, o| *o == OptionDesc::Mana { mana: Blue });
        }
        assert!(!t.can_cast("Test Wind Bird"));
        t.cast("Test Wind Dragon").pay().pass_all();
        t.activate("Test Wind Dragon").pay().pass_all();
        assert_eq!(t.st.player(A).life, 44);
        assert!(t.st.player(A).restricted_mana.is_empty());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn preserve_the_only_completion_for_an_enclosing_color_payment() {
    let mut sc = board(BANK);
    source(&mut sc, "Test Storage Prism", 2);
    let mut s = Script::new(sc.build());
    s.cast("Test Wind Dragon");
    let mut colors: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::TapForMana { mana, .. } = o {
                Some(*mana)
            } else {
                None
            }
        })
        .collect();
    colors.sort();
    assert_eq!(colors, [Blue, Red]);
    s.tap("Test Storage Prism", Red).x(2).pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Wind Dragon").is_some());
}
#[test]
fn mismatched_costs_yields_and_restrictions_remain_blocked() {
    for invalid in [
        BANK.replace("Cost$ T SubCounter", "Cost$ SubCounter"),
        BANK.replace("Cost$ T SubCounter", "Cost$ 1 T SubCounter"),
        BANK.replace("STORAGE", "LOYALTY"),
        BANK.replace("Amount$ X", "Amount$ 1"),
        BANK.replace("Count$xPaid", "Count$CardCounters.STORAGE"),
        BANK.replace("SubCounter<X", "SubCounter<1"),
        PRISM.replace("Dragon+inZoneBattlefield", "Dragon+Unknown"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
#[test]
fn one_tap_creates_one_mana_trigger_and_a_zero_yield_creates_none() {
    const BONUS: &str = "Name:Test Storage Chorus\nManaCost:3\nTypes:Enchantment\n\
T:Mode$ TapsForMana | ValidCard$ Land | Execute$ Bonus | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\n\
SVar:Bonus:DB$ ManaReflected | ColorOrType$ Type | ReflectProperty$ Produced | Defined$ TriggeredActivator\nOracle:Text.";
    let land = BANK.replace("ManaCost:2\nTypes:Artifact", "ManaCost:no cost\nTypes:Land");
    for n in [0, 2] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&land, BONUS, VAULT], &[]),
            1159,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 6);
        }
        let id = source(&mut sc, "Test Storage Bell", 2);
        sc.card(A, Hand, "Test Storage Vault");
        sc.card(A, Battlefield, "Test Storage Chorus");
        let mut s = Script::new(sc.build());
        assert!(s.can_cast("Test Storage Vault"));
        if n == 2 {
            s.cast("Test Storage Vault")
                .tap("Test Storage Bell", Colorless);
            assert_eq!(s.options(), &[OptionDesc::AnnounceX { value: 2 }]);
            s.x(2).pay().pass_all();
            assert!(s.find(A, Battlefield, "Test Storage Vault").is_some());
        } else {
            s.tap("Test Storage Bell", Colorless).x(0);
        }
        assert_eq!(s.st.object(id).counters_of(storage()), 2 - n);
        assert_eq!(s.st.player(A).mana_pool.amounts, [0; 6]);
    }
}
#[test]
fn zero_from_any_combination_does_not_make_the_first_selected_color() {
    let mut sc = board(BANK);
    let id = source(&mut sc, "Test Storage Prism", 2);
    let mut s = Script::new(sc.build());
    s.tap("Test Storage Prism", Red).x(0);
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.object(id).counters_of(storage()), 2);
    assert_eq!(s.st.player(A).mana_pool.amounts, [0; 6]);
    assert!(s.st.player(A).restricted_mana.is_empty());
}
#[test]
fn an_ordinary_tap_for_the_same_color_cannot_be_counted_twice() {
    let other = BANK.replace(
        "SVar:X:",
        "A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nSVar:X:",
    );
    let mut sc = board(&other);
    let id = source(&mut sc, "Test Storage Bell", 2);
    let s = Script::new(sc.build());
    assert!(!s.can_cast("Test Storage Vault"));
    let offers: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana {
                source,
                mana: Colorless,
                ability,
            } if *source == id => Some(*ability),
            _ => None,
        })
        .collect();
    assert_eq!(offers.len(), 2);
    assert_ne!(offers[0], offers[1]);
}
