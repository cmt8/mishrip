//! D-950. See docs/rules-notes/d950-imprint-reduction.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield as Field, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Copper Press";
const PRESS: &str = "Name:Test Copper Press\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Mark | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Mark:DB$ ChangeZone | Origin$ Hand | Destination$ Exile | ChangeNum$ 1 | Imprint$ True | ChangeType$ Card.nonLand\n\
 S:Mode$ ReduceCost | Type$ Spell | Activator$ You | Amount$ 2 | ValidCard$ Card.sharesCardTypeWith Imprinted | Description$ Text.\n\
 T:Mode$ ChangesZone | Origin$ Exile | Destination$ Any | ValidCard$ Card.IsImprinted+ExiledWithSourceLKI | Static$ True | Execute$ Depart\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Static$ True | Execute$ Reset\n\
 SVar:Depart:DB$ Pump | ForgetImprinted$ TriggeredCard\n\
 SVar:Reset:DB$ Cleanup | ClearImprinted$ True\nOracle:Text.";
const BRONZE: &str = "Name:Test Copper Golem\nManaCost:3\nTypes:Legendary Artifact Creature Golem\nPT:2/2\nOracle:Text.";
const CRAB: &str = "Name:Test Copper Crab\nManaCost:2\nTypes:Creature Crab\nPT:1/3\nOracle:Text.";
const LAMP: &str = "Name:Test Copper Lamp\nManaCost:2\nTypes:Artifact\nOracle:Text.";
const GLINT: &str = "Name:Test Copper Glint\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CROWN: &str = "Name:Test Copper Crown\nManaCost:2\nTypes:Legendary Enchantment\nOracle:Text.";
const TWICE: &str = "Name:Test Copper Mirror\nManaCost:2\nTypes:Artifact\nA:AB$ CopySpellAbility | TargetType$ Triggered | ValidTgts$ Card,Emblem | Cost$ T | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Copper Seizure\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const BACK: &str = "Name:Test Copper Squall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";

fn scene(press: &str, crab: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[press, crab, BRONZE, LAMP, GLINT, CROWN, TWICE, TAKE, BACK],
            &[],
        ),
        950,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn choose(s: &mut Script, name: &str) {
    s.pick("imprint", |_, o| *o == OptionDesc::Accept);
    s.pick(
        name,
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}

#[test]
fn cr_205_2b_multiple_shared_types_still_give_one_discount() {
    let mut sc = scene(PRESS, CRAB);
    sc.cards(
        A,
        Hand,
        &[
            "Test Copper Golem",
            "Test Copper Golem",
            "Test Copper Lamp",
            "Test Copper Crab",
            "Test Copper Crown",
            "Forest",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("share a card type with the exiled card") && text.contains("{2} less"),
        "{text}"
    );
    assert!(!s.can_cast("Test Copper Crab"));
    s.cast(NAME).pass_all().pass_all();
    choose(&mut s, "Test Copper Golem");
    assert!(s.can_cast("Test Copper Crab"));
    assert!(s.can_cast("Test Copper Lamp"));
    assert!(!s.can_cast("Test Copper Golem"));
    assert!(!s.can_cast("Test Copper Crown"));
    s.cast("Test Copper Lamp").pass_all();
    s.cast("Test Copper Crab").pass_all();
    assert!(s.find(A, Field, "Test Copper Crab").is_some());
}

#[test]
fn cr_607_3_each_linked_card_counts_but_the_reduction_applies_once() {
    let mut sc = scene(PRESS, CRAB);
    sc.card(A, Field, "Test Copper Mirror");
    sc.cards(
        A,
        Hand,
        &[
            "Test Copper Lamp",
            "Test Copper Lamp",
            "Test Copper Crab",
            "Test Copper Crab",
            "Test Copper Golem",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let trigger = s.st.stack[0].id;
    s.activate("Test Copper Mirror")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all();
    choose(&mut s, "Test Copper Lamp");
    s.pass_all();
    choose(&mut s, "Test Copper Crab");
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(s.can_cast("Test Copper Lamp"));
    assert!(s.can_cast("Test Copper Crab"));
    assert!(!s.can_cast("Test Copper Golem"));
}

#[test]
fn cr_118_7a_generic_reductions_do_not_pay_colored_costs_and_price_locks_before_payment() {
    let press = PRESS.replace(
        "Oracle:",
        "A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ U | SpellDescription$ Text.\nOracle:",
    );
    for (color, can) in [("U", true), ("G", false)] {
        let crab = CRAB.replace("ManaCost:2", &format!("ManaCost:2 {color}"));
        let mut sc = scene(&press, &crab);
        sc.cards(A, Hand, &["Test Copper Crab", "Test Copper Golem"]);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().pass_all();
        choose(&mut s, "Test Copper Golem");
        assert_eq!(s.can_cast("Test Copper Crab"), can);
        if can {
            s.cast("Test Copper Crab");
            assert_eq!(s.kind(), ChoiceKind::PayMana);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut saved] {
                g.pay().pass_all();
                assert!(g.find(A, Graveyard, NAME).is_some());
                assert!(g.find(A, Field, "Test Copper Crab").is_some());
                assert_eq!(
                    g.count(|e| matches!(e, Event::ManaPaid { amount: 1, .. })),
                    1
                );
            }
        }
    }
}

#[test]
fn cr_607_2a_a_new_controller_can_use_the_link_but_a_new_permanent_cannot() {
    for transfer in [false, true] {
        let mut sc = scene(PRESS, CRAB);
        sc.cards(A, Hand, &["Test Copper Glint"; 2]);
        sc.card(A, Hand, "Test Copper Squall");
        sc.cards(B, Hand, &["Test Copper Glint", "Test Copper Seizure"]);
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().pass_all();
        choose(&mut s, "Test Copper Glint");
        assert!(s.can_cast("Test Copper Glint"));
        if transfer {
            s.pass();
            assert!(!s.can_cast("Test Copper Glint"));
            s.cast("Test Copper Seizure").target(NAME).pay().pass_all();
            assert!(!s.can_cast("Test Copper Glint"));
            s.pass();
            assert!(s.can_cast("Test Copper Glint"));
        } else {
            s.cast("Test Copper Squall").target(NAME).pay().pass_all();
            s.cast(NAME)
                .pass_all()
                .pass_all()
                .pick("decline", |_, o| *o == OptionDesc::Decline);
            assert!(!s.can_cast("Test Copper Glint"));
        }
    }
}

#[test]
fn reject_unpaired_rules_unknown_filters_and_changed_scopes() {
    for script in [
        PRESS.replace("Amount$ 2", "Amount$ 0"),
        PRESS.replace("Amount$ 2", "Amount$ 2 | FutureTax$ True"),
        PRESS.replace("Activator$ You", "Activator$ Opponent"),
        PRESS.replace("Type$ Spell", "Type$ Ability"),
        PRESS.replace("sharesCardTypeWith Imprinted", "sharesColorWith Imprinted"),
        PRESS.replace("Imprint$ True | ", ""),
        PRESS.replace(
            "ForgetImprinted$ TriggeredCard",
            "ForgetImprinted$ Targeted",
        ),
    ] {
        assert!(!forge_test_blockers(&script).is_empty(), "{script}");
    }
}
