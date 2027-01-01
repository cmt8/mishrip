//! D-524. See docs/rules-notes/d524-exile-creature-mana.md.
use engine_core::mana::ManaType::{Blue, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Hand};
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const TREE: &str = "Name:Test Tree\nManaCost:1\nTypes:Enchantment\n\
A:AB$ Mana | Cost$ Exile<1/Creature> | Produced$ Any | Amount$ X | RestrictValid$ Spell.Creature | SpellDescription$ Text.\n\
SVar:X:Exiled$CardManaCost/Plus.1\nOracle:Text.";
const DRAGON: &str =
    "Name:Test Cloud Dragon\nManaCost:2 G G\nTypes:Creature Dragon\nPT:4/4\nOracle:";
const CAT: &str = "Name:Test Cat\nManaCost:3\nTypes:Creature Cat\nPT:3/3\nOracle:";
const CUB: &str = "Name:Test Cub\nManaCost:0\nTypes:Creature Cat\nPT:1/1\nOracle:";
const CLONE: &str = "Name:Test Mask\nManaCost:0\nTypes:Creature Shapeshifter\nPT:0/0\n\
K:ETBReplacement:Copy:Imitate:Optional\n\
SVar:Imitate:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Leaf\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";

fn scene(dragon: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[TREE, dragon, CAT, CUB, CLONE, SPELL], &[]),
        524,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Tree");
    sc.card(A, Hand, "Test Cloud Dragon");
    sc.card(A, Hand, "Test Leaf");
    sc
}
fn choose(s: &mut Script, id: ObjectId) {
    s.pick("choice", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn cr_605_3_activate_during_casting_and_pay_with_one_color() {
    let mut sc = scene(DRAGON);
    let cat = sc.card(A, Battlefield, "Test Cat");
    sc.card(B, Battlefield, "Test Cat");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Leaf"));
    s.cast("Test Cloud Dragon").tap("Test Tree", Green);
    assert_eq!(s.kind(), ChoiceKind::ExilePermanents);
    assert_eq!(s.options(), [OptionDesc::Card { card: cat }]);
    assert!(player_view(&s.st, B).decision.is_none());
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        choose(g, cat);
        g.pay().pass_all();
        assert!(g.find(A, Exile, "Test Cat").is_some());
        assert!(g.find(A, Battlefield, "Test Cloud Dragon").is_some());
        assert!(g.st.player(A).restricted_mana.is_empty());
    }
    assert_eq!(save_json(&s.st), save_json(&copy.st));
}

#[test]
fn cr_106_6_each_activation_produces_one_color_for_creature_spells() {
    for second in [false, true] {
        let mut sc = scene(&DRAGON.replace("2 G G", "2 G U"));
        let cat = sc.card(A, Battlefield, "Test Cat");
        let cub = second.then(|| sc.card(A, Battlefield, "Test Cub"));
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Cloud Dragon"), second);
        s.tap("Test Tree", Green);
        choose(&mut s, cat);
        assert_eq!(s.st.player(A).restricted_mana[0].amount, 4);
        assert!(!s.can_cast("Test Leaf"));
        if let Some(id) = cub {
            s.cast("Test Cloud Dragon").tap("Test Tree", Blue);
            choose(&mut s, id);
            s.pay().pass_all();
            assert!(s.find(A, Battlefield, "Test Cloud Dragon").is_some());
        }
    }
}

#[test]
fn cr_608_2h_use_the_copied_creatures_last_value() {
    let mut sc = scene(DRAGON);
    let cat = sc.card(B, Battlefield, "Test Cat");
    sc.card(A, Hand, "Test Mask");
    let mut s = Script::new(sc.build());
    s.cast("Test Mask").pay().pass_all();
    choose(&mut s, cat);
    let copy = s.find(A, Battlefield, "Test Mask").unwrap();
    s.tap("Test Tree", Green);
    choose(&mut s, copy);
    assert!(s.find(A, Exile, "Test Mask").is_some());
    assert_eq!(s.st.player(A).restricted_mana[0].amount, 4);
}

#[test]
fn cr_702_66_exile_cannot_fund_delve() {
    let mut sc = scene(
        &DRAGON
            .replace("2 G G", "1 G")
            .replace("Oracle:", "K:Delve\nOracle:"),
    );
    sc.card(A, Battlefield, "Test Cub");
    assert!(!Script::new(sc.build()).can_cast("Test Cloud Dragon"));
}

#[test]
fn unsupported_exile_shapes_stay_blocked() {
    for text in [
        TREE.replace("1/Creature", "1/Artifact"),
        TREE.replace("1/Creature", "2/Creature"),
        TREE.replace("Plus.1", "Plus.2"),
        TREE.replace("Produced$ Any", "Produced$ Combo Any"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
