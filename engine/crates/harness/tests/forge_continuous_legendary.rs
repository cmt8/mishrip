//! D-1860. Legendary is a supertype, independent of abilities and card types.
use card_model::{CardType, Keyword, Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Ice Fox\nManaCost:2\nTypes:Snow Creature Fox\nPT:2/2\nOracle:";
const AURA: &str = "Name:Test Ice Crown\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 1 | AddToughness$ 1 | AddKeyword$ Flying & Vigilance | AddType$ Legendary | Description$ Text.\nOracle:Text.";
const FIELD: &str = "Name:Test Stories\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Permanent.nonLand | AddType$ Legendary | Description$ Text.\nOracle:All nonland permanents are legendary.";
const REMOVE: &str = "Name:Test Thaw\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Destroy target enchantment.";
const THEFT: &str = "Name:Test Ice Shackles\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Permanent\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Permanent | GainControl$ You | Description$ Text.\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Permanent | AddType$ Legendary | Description$ Text.\nOracle:Enchant permanent\\nYou control enchanted permanent.\\nEnchanted permanent is legendary.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOX, AURA, FIELD, REMOVE, THEFT], &[]),
        1860,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc
}

#[test]
fn cr_205_4_and_613_aura_preserves_existing_types_until_it_leaves() {
    let mut sc = scene();
    let host = sc.card(A, Battlefield, "Test Ice Fox");
    let other = sc.card(A, Battlefield, "Test Ice Fox");
    let aura = sc.card(A, Hand, "Test Ice Crown");
    sc.card(A, Hand, "Test Thaw");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(aura)).join(" ");
    assert!(
        text.contains("legendary") && text.contains("flying") && text.contains("+1/+1"),
        "{text}"
    );
    s.cast("Test Ice Crown")
        .target_object(host)
        .pay()
        .pass_all();
    let c = chars(&s.st, host);
    assert!(c.is(CardType::Creature) && c.supertypes.contains(&Supertype::Snow));
    assert!(c.supertypes.contains(&Supertype::Legendary));
    assert!(c.has(Keyword::Flying) && c.has(Keyword::Vigilance));
    assert_eq!(c.power, Some(3));
    assert!(
        !chars(&s.st, other)
            .supertypes
            .contains(&Supertype::Legendary)
    );
    s.cast("Test Thaw")
        .target("Test Ice Crown")
        .pay()
        .pass_all();
    let c = chars(&s.st, host);
    assert!(c.supertypes.contains(&Supertype::Snow));
    assert!(!c.supertypes.contains(&Supertype::Legendary) && !c.has(Keyword::Flying));
    assert_eq!(c.power, Some(2));
}

#[test]
fn cr_704_5j_legend_rule_uses_layered_supertypes_and_current_controller() {
    for steal in [false, true] {
        let mut sc = scene();
        let first = sc.card(A, Battlefield, "Test Ice Fox");
        let second = sc.card(if steal { B } else { A }, Battlefield, "Test Ice Fox");
        let land = sc.card(A, Battlefield, "Island");
        if steal {
            let aura = sc.card(A, Battlefield, "Test Ice Crown");
            sc.attach(aura, first);
            sc.card(A, Hand, "Test Ice Shackles");
        } else {
            sc.card(A, Hand, "Test Stories");
        }
        let mut s = Script::new(sc.build());
        if steal {
            s.cast("Test Ice Shackles").target_object(second);
        } else {
            s.cast("Test Stories");
        }
        s.pay().pass_all();
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::LegendRule));
        assert_eq!(s.options().len(), 2);
        assert!(
            !chars(&s.st, land)
                .supertypes
                .contains(&Supertype::Legendary)
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("keep the second", |_, o| {
                *o == OptionDesc::Card { card: second }
            });
            assert!(g.find(A, Graveyard, "Test Ice Fox").is_some());
            assert_eq!(chars(&g.st, second).controller, A);
            assert!(
                chars(&g.st, second)
                    .supertypes
                    .contains(&Supertype::Legendary)
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn invalid_supertype_and_other_operations_stay_blocked() {
    for card in [
        AURA.replace("Legendary", "Legendarish"),
        AURA.replace("Legendary", "Legendary & Unparsed"),
        FIELD.replace("AddType", "RemoveType"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
