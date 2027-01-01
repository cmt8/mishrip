//! D-1660. Graveyard exile payments in activated mana abilities.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    mana::ManaType::{Blue, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LENS: &str = "Name:Test Memory Lens\nManaCost:3\nTypes:Artifact\n\
 A:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\n\
 A:AB$ Mana | Cost$ 1 U T ExileFromGrave<7/Card> | Produced$ U | TriggersWhenSpent$ After | SpellDescription$ Text.\n\
 SVar:After:Mode$ SpellAbilityCast | ValidActivatingPlayer$ You | ValidSA$ Spell,Activated | Execute$ Double | TriggerDescription$ Text.\n\
 SVar:Double:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\nOracle:You may choose new targets for the copy.";
const SHARD: &str = "Name:Test Memory Shard\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T ExileFromGrave<1/Card> | Produced$ Any | SpellDescription$ Text.\nOracle:Text.";
const DEEP: &str = "Name:Test Deep Shard\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T ExileFromGrave<7/Card> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const FLASH: &str = "Name:Test Old Path\nManaCost:0\nTypes:Instant\nK:Flashback:U\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:You gain 1 life.\\nFlashback {U}";
const GIFT: &str =
    "Name:Test Gift\nManaCost:U R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5\nOracle:Text.";
const POND: &str = "Name:Test Pond\nManaCost:U R\nTypes:Creature Fish\nPT:1/2\nOracle:";
const NEED: &str = "Name:Test Need\nManaCost:U U R\nTypes:Creature Fish\nPT:1/2\nOracle:";
const MIST: &str =
    "Name:Test Mist\nManaCost:1 U U R\nTypes:Creature Elemental\nPT:2/3\nK:Delve\nOracle:Delve";
const TOMB: &str = "Name:Test Tomb\nManaCost:1\nTypes:Artifact\nA:AB$ ManaReflected | Cost$ T | Valid$ Defined.ValidGraveyard Creature.Legendary+YouOwn | ColorOrType$ Color | ReflectProperty$ Is | SpellDescription$ Text.\nOracle:Text.";
const SPARK: &str =
    "Name:Test Ember Donor\nManaCost:R\nTypes:Legendary Creature Elf\nPT:1/1\nOracle:";
const SNACK: &str = "Name:Test Snack\nManaCost:1\nTypes:Artifact Food\nOracle:";
const COOK: &str = "Name:Test Cook\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T Forage | Produced$ Combo Any | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";

fn scene(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                LENS, SHARD, DEEP, FLASH, GIFT, POND, NEED, MIST, TOMB, SPARK, SNACK, COOK,
            ],
            &[],
        ),
        1660,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Graveyard, &vec!["Forest"; n]);
    sc.cards(B, Graveyard, &["Forest"; 8]);
    sc.cards(
        A,
        Hand,
        &["Test Gift", "Test Pond", "Test Need", "Test Mist"],
    );
    sc
}

fn copy_mana(s: &Script, o: &OptionDesc) -> bool {
    matches!(o,OptionDesc::TapForMana { source, mana: Blue, ability: Some(_) } if s.name(*source)=="Test Memory Lens")
}

#[test]
fn tap_and_pay_seven_cards_and_two_mana_before_getting_a_delayed_copy() {
    for during_cast in [false, true] {
        let mut sc = scene(8);
        let lens = sc.card(A, Battlefield, "Test Memory Lens");
        sc.cards(A, Battlefield, &["Island", "Island", "Mountain"]);
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(lens)).join(" ");
        assert!(
            words.contains("7 cards from your graveyard") && words.contains("copy"),
            "{words}"
        );
        if during_cast {
            s.cast("Test Gift");
        }
        s.tap("Island", Blue)
            .tap("Island", Blue)
            .pick("copying mana", copy_mana);
        assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 7, max: 7 });
        assert_eq!(s.options().len(), 8);
        let old = s.st.state_hash();
        for invalid in [vec![0; 7], (0..6).collect(), (0..8).collect()] {
            assert!(engine_core::step(&mut s.st, Response::Pick(invalid)).is_err());
            assert_eq!(s.st.state_hash(), old);
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick((1..8).collect()));
            assert_eq!(g.st.zones.exile.len(), 7);
            assert_eq!(g.count(|e| matches!(e, Event::Foraged { .. })), 0);
            if !during_cast {
                assert_eq!(g.st.player(A).rider_mana.len(), 1);
                assert!(g.st.stack.is_empty());
                g.cast("Test Gift");
            }
            g.pay();
            assert_eq!(g.st.stack.len(), 2);
            g.pass_all().pass_all().pass_all();
            assert_eq!(g.st.player(A).life, 50);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn no_food_or_opponents_cards_for_mandatory_exile() {
    let mut sc = scene(6);
    sc.cards(
        A,
        Battlefield,
        &["Test Memory Lens", "Island", "Island", "Test Snack"],
    );
    let mut s = Script::new(sc.build());
    s.tap("Island", Blue).tap("Island", Blue);
    assert!(!s.has(copy_mana));
    s.tap("Test Memory Lens", Blue);
    assert_eq!(s.st.player(A).mana_pool.amounts[Blue.index()], 3);
    assert!(s.st.zones.exile.is_empty());
}

#[test]
fn simultaneous_reservations_for_fixed_exile_forage_and_delve() {
    for food in [false, true] {
        for n in 0..=5 {
            let mut sc = scene(n);
            sc.cards(A, Battlefield, &["Test Memory Shard", "Test Cook"]);
            if food {
                sc.card(A, Battlefield, "Test Snack");
            }
            let s = Script::new(sc.build());
            // Sacrificing the nontoken Food can supply the other cost.
            let need = if food { 0 } else { 4 };
            assert_eq!(s.can_cast("Test Need"), n >= need, "food {food}, {n} cards");
            assert_eq!(s.can_cast("Test Mist"), n > need, "food {food}, {n} cards");
        }
    }
}

#[test]
fn keep_the_last_color_donor_for_another_mana_ability() {
    let mut sc = scene(7);
    let donor = sc.card(A, Graveyard, "Test Ember Donor");
    sc.cards(A, Battlefield, &["Test Deep Shard", "Test Tomb"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Pond").tap("Test Deep Shard", Blue);
    for left in (1..=7).rev() {
        assert_eq!(s.kind(), ChoiceKind::ExileFromGraveyard);
        assert_eq!(s.options().len(), left);
        assert!(!s.options().contains(&OptionDesc::Card { card: donor }));
        s.respond(Response::Pick(vec![0]));
    }
    s.tap("Test Tomb", Red).pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Pond").is_some());
}

#[test]
fn casting_a_graveyard_card_cannot_pay_for_its_own_mana() {
    for n in [0, 1] {
        let mut sc = scene(n);
        sc.card(A, Battlefield, "Test Memory Shard");
        let spell = sc.card(A, Graveyard, "Test Old Path");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with("Test Old Path"), n == 1);
        if n == 1 {
            s.cast_with("Test Old Path").tap("Test Memory Shard", Blue);
            assert_eq!(s.options().len(), 1);
            assert!(!s.options().contains(&OptionDesc::Card { card: spell }));
            s.respond(Response::Pick(vec![0])).pay().pass_all();
            assert_eq!(s.st.player(A).life, 41);
        }
    }
}

#[test]
fn reject_nonfixed_filtered_and_combined_payments() {
    for bad in [
        "ExileFromGrave<1/Card>",
        "T ExileFromGrave<0/Card>",
        "T ExileFromGrave<8/Card>",
        "T ExileFromGrave<1/Creature>",
        "T ExileFromGrave<X/Card>",
        "T ExileFromGrave<1/Card> Forage",
        "T ExileFromGrave<1/Card> PayLife<1>",
    ] {
        assert!(
            !forge_test_blockers(&SHARD.replace("T ExileFromGrave<1/Card>", bad)).is_empty(),
            "{bad}"
        );
    }
}
