//! D-1455. Exact candidate quantities for a chosen sacrifice.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, mana::ManaType::Black, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Quartz Alchemist";
const ADEPT: &str = "Name:Test Quartz Alchemist\nManaCost:1 B\nTypes:Creature Human\nPT:1/2\n\
A:AB$ Mana | Cost$ T Sac<1/Artifact> | Produced$ B | Amount$ X | SpellDescription$ Text.\n\
SVar:X:Sacrificed$CardManaCost\nOracle:Text.";
const CAT: &str =
    "Name:Test Quartz Cat\nManaCost:2 B\nTypes:Artifact Creature Cat\nPT:3/3\nOracle:";
const BOX: &str = "Name:Test Quartz Box\nManaCost:1\nTypes:Artifact\nOracle:";
const FREE: &str = "Name:Test Quartz Coin\nManaCost:0\nTypes:Artifact\nOracle:";
const SPELL: &str = "Name:Test Quartz Rain\nManaCost:2 B\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const MASK: &str = "Name:Test Quartz Mask\nManaCost:0\nTypes:Creature Shapeshifter\nPT:0/0\nK:ETBReplacement:Copy:Imitate:Optional\nSVar:Imitate:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Quartz Glass\nManaCost:2\nTypes:Artifact\n\
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Permanent | ReplaceWith$ Again | Description$ Text.\n\
SVar:Again:DB$ ReplaceMana | ReplaceAmount$ 2\nOracle:Text.";
const RING: &str = "Name:Test Quartz Ring\nManaCost:2\nTypes:Artifact\nOracle:";
fn scene(src: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[src, CAT, BOX, FREE, SPELL, MASK, DOUBLE, RING], &[]),
        1455,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Quartz Rain");
    sc
}
fn pick(s: &mut Script, id: ObjectId) {
    s.pick("choose", |_, o| *o == OptionDesc::Card { card: id });
}
fn pool(s: &Script) -> u32 {
    s.st.player(A).mana_pool.amounts[Black.index()]
}
#[test]
fn the_chosen_payment_must_fund_the_cast() {
    let mut sc = scene(ADEPT);
    sc.card(A, Battlefield, "Test Quartz Box");
    sc.card(B, Battlefield, "Test Quartz Cat");
    let mut no = scene(ADEPT);
    no.card(A, Battlefield, "Test Quartz Box");
    no.card(B, Battlefield, "Test Quartz Cat");
    assert!(!Script::new(no.build()).can_cast("Test Quartz Rain"));
    let cat = sc.card(A, Battlefield, "Test Quartz Cat");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(words.contains("mana value"), "{words}");
    s.cast("Test Quartz Rain").tap(NAME, Black);
    assert_eq!(s.options(), [OptionDesc::Card { card: cat }]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        pick(g, cat);
        // An unambiguous mana payment can complete immediately.
        g.pay().pass_all();
        assert_eq!(
            g.count(|e| matches!(
                e,
                engine_core::Event::ManaAdded {
                    player: A,
                    mana: Black,
                    ..
                }
            )),
            3
        );
        assert_eq!(pool(g), 0);
        assert_eq!(g.st.player(A).life, 21);
        assert!(g.find(A, Graveyard, "Test Quartz Cat").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn priority_allows_zero_and_the_source_can_pay_both_costs() {
    for (name, n) in [("Test Quartz Box", 1), ("Test Quartz Coin", 0), (NAME, 2)] {
        let mut s = if name == NAME {
            Script::new(
                scene(&ADEPT.replace(
                    "1/Artifact",
                    "1/Creature.Black;Creature.Artifact/black or artifact creature",
                ))
                .build(),
            )
        } else {
            let mut sc = scene(ADEPT);
            sc.card(A, Battlefield, name);
            Script::new(sc.build())
        };
        let id = s.find(A, Battlefield, name).unwrap();
        s.tap(NAME, Black);
        pick(&mut s, id);
        assert_eq!(pool(&s), n);
        assert!(s.find(A, Graveyard, name).is_some());
    }
}
#[test]
fn a_copy_uses_its_battlefield_value() {
    let mut sc = scene(ADEPT);
    let cat = sc.card(B, Battlefield, "Test Quartz Cat");
    sc.card(A, Hand, "Test Quartz Mask");
    let mut s = Script::new(sc.build());
    s.cast("Test Quartz Mask").pay().pass_all();
    pick(&mut s, cat);
    let copy = s.find(A, Battlefield, "Test Quartz Mask").unwrap();
    s.tap(NAME, Black);
    pick(&mut s, copy);
    assert_eq!(pool(&s), 3);
}
#[test]
fn spending_restrictions_apply_to_all_units() {
    let mut sc = scene(&ADEPT.replace(
        "Amount$ X",
        "Amount$ X | RestrictValid$ Spell.Artifact,Activated.Artifact+inZoneBattlefield",
    ));
    let cat = sc.card(A, Battlefield, "Test Quartz Cat");
    sc.card(A, Hand, "Test Quartz Cat");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Quartz Rain"));
    assert!(s.can_cast("Test Quartz Cat"));
    s.tap(NAME, Black);
    pick(&mut s, cat);
    assert_eq!(s.st.player(A).restricted_mana[0].amount, 3);
    assert!(!s.can_cast("Test Quartz Rain"));
    s.cast("Test Quartz Cat").pay().pass_all();
    assert!(s.st.player(A).restricted_mana.is_empty());
}
#[test]
fn two_activations_cannot_spend_one_permanent_twice() {
    let mut sc = scene(ADEPT);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Quartz Ring");
    assert!(!Script::new(sc.build()).can_cast("Test Quartz Rain"));
    let mut sc = scene(ADEPT);
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Quartz Ring");
    sc.card(A, Battlefield, "Test Quartz Box");
    assert!(Script::new(sc.build()).can_cast("Test Quartz Rain"));
}
#[test]
fn unsupported_quantities_are_blocked() {
    for bad in [
        ADEPT.replace("1/Artifact", "2/Artifact"),
        ADEPT.replace("Produced$ B", "Produced$ Any"),
        ADEPT.replace("T Sac<1/Artifact>", "T"),
        ADEPT.replace("CardManaCost", "CardManaCost/Plus.1"),
        ADEPT.replace("T Sac", "1 T Sac"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn production_replacements_only_apply_if_still_present_after_payment() {
    for alone in [true, false] {
        let mut sc = scene(ADEPT);
        let glass = sc.card(A, Battlefield, "Test Quartz Glass");
        let ring = (!alone).then(|| sc.card(A, Battlefield, "Test Quartz Ring"));
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Quartz Rain"), !alone);
        s.tap(NAME, Black);
        pick(&mut s, ring.unwrap_or(glass));
        assert_eq!(pool(&s), if alone { 2 } else { 4 });
    }
}
