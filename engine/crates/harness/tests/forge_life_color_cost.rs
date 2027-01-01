//! D-863. See docs/rules-notes/d863-life-color-cost.md.
use card_model::{Color, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    layers::chars,
    mana::ManaType,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GREEN: &str = "Test Moss Fountain";
const BLUE: &str = "Test Tidal Fountain";
const NAME: &str = "Test Moss Seed";
const OFFER: &str = "Name:Test Moss Fountain\nManaCost:3\nTypes:Artifact\n\
 S:Mode$ OptionalCost | Activator$ You | ValidSA$ Spell | ValidCard$ Permanent.Green | Cost$ PayLife<2> | ReduceColor$ G | Description$ Text.\nOracle:Text.";
const STILL: &str = "Name:Test Fixed Life\nManaCost:1\nTypes:Enchantment\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const ELF: &str = "Name:Test Thorn Elf\nManaCost:G\nTypes:Creature Elf\nPT:1/2\n\
 S:Mode$ RaiseCost | ValidTarget$ Card.Self | Activator$ Player.Opponent | Type$ Spell | Cost$ PayLife<3> | Description$ Text.\nOracle:Text.";
const ROCK: &str = "Name:Test Sharp Stone\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ T PayLife<1> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
const AURA: &str = "Name:Test Moss Seed\nManaCost:R G\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
const SEED: &str = "Name:Test Moss Seed\nManaCost:G\nTypes:Creature Plant\nPT:1/2\nOracle:";

fn scene(offer: &str, spell: &str, life: i32, sources: &[&str]) -> Scenario {
    let blue = OFFER
        .replace(GREEN, BLUE)
        .replace("Permanent.Green", "Permanent.Blue")
        .replace("ReduceColor$ G", "ReduceColor$ U");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[offer, &blue, STILL, ELF, ROCK, spell], &[]),
        863,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Swamp", 9);
    }
    sc.life(A, life);
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, sources);
    sc
}
fn seed(cost: &str) -> String {
    SEED.replace("ManaCost:G", &format!("ManaCost:{cost}"))
}
fn choose(s: &mut Script, color: Color, payments: u32) {
    assert_eq!(s.kind(), ChoiceKind::ChooseAdditionalCost);
    s.pick("life payment", |_, o| {
        *o == OptionDesc::LifeForColor { color, payments }
    });
}

// CR 118.7c, 118.8, 119.4 (2026-11-06).
#[test]
fn reductions_cannot_pay_generic_colorless_other_colors_or_more_than_one_symbol_per_source() {
    for (cost, sources, life, possible) in [
        ("G", vec![GREEN], 3, true),
        ("G", vec![GREEN], 1, false),
        ("G", vec![GREEN, "Test Fixed Life"], 10, false),
        ("1 G", vec![GREEN, GREEN], 10, false),
        ("C G", vec![GREEN, GREEN], 10, false),
        ("U G", vec![GREEN, GREEN], 10, false),
        ("G G", vec![GREEN], 10, false),
        ("G G", vec![GREEN, GREEN], 3, false),
        ("G G", vec![GREEN, GREEN], 5, true),
        ("U G", vec![GREEN, BLUE], 5, true),
        ("U G", vec![GREEN, BLUE], 3, false),
    ] {
        let mut s = Script::new(scene(OFFER, &seed(cost), life, &sources).build());
        assert_eq!(s.can_cast(NAME), possible, "{cost} {sources:?} {life}");
        if possible {
            s.cast(NAME);
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.player(A).life, 1);
            assert_eq!(s.count(|e| matches!(e, Event::ManaPaid { .. })), 0);
        }
    }
}

// CR 601.2b, 202.3. Paying for an extra offer is legal.
#[test]
fn choose_equivalent_offers_by_count_and_resume_the_same_payment() {
    let mut s = Script::new(scene(OFFER, SEED, 10, &[GREEN, GREEN, "Forest"]).build());
    let fountain = s.find(A, Battlefield, GREEN).unwrap();
    let text = rules_text(s.st.card_def(fountain)).join(" ");
    assert!(
        text.contains("green permanent spells")
            && text.contains("pay 2 life")
            && text.contains("{G} less")
            && text.contains("only the amount of green mana"),
        "{text}"
    );
    s.cast(NAME);
    assert_eq!(
        s.options(),
        (0..=2)
            .map(|payments| OptionDesc::LifeForColor {
                color: Color::Green,
                payments
            })
            .collect::<Vec<_>>()
    );
    assert!(player_view(&s.st, B).decision.is_none());
    let save = save_json(&s.st);
    let hash = s.st.state_hash();
    let mut bad = s.st.clone();
    assert!(engine_core::step(&mut bad, Response::Pick(vec![3])).is_err());
    assert_eq!(bad.state_hash(), hash);
    for n in 0..=2 {
        let mut g = Script::new(load_json(&save).unwrap());
        choose(&mut g, Color::Green, n);
        g.pay();
        assert_eq!(g.st.player(A).life, 10 - 2 * n as i32);
        assert_eq!(g.count(|e| matches!(e,Event::LifeForColorChosen{color:Color::Green,payments,..} if *payments==n)),usize::from(n>0));
        let spell = g.st.stack[0].id;
        assert_eq!(chars(&g.st, spell).mana_value(), 1);
        assert_eq!(g.st.object(spell).spent_to_cast.total(), u32::from(n == 0));
    }
}

// CR 601.2b. All offers look at spell colors. Each reduction uses
// the mana symbols actually announced, including hybrid and Phyrexian.
#[test]
fn hybrid_and_phyrexian_choices_share_the_remaining_life() {
    let mut s = Script::new(scene(OFFER, &seed("GU"), 3, &[GREEN, BLUE]).build());
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseHybrid);
    s.pick(
        "blue",
        |_, o| matches!(o, OptionDesc::HybridMana{choice} if choice.units().eq([ManaType::Blue])),
    );
    assert_eq!(s.st.player(A).life, 1);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::LifeForColorChosen {
                color: Color::Blue,
                payments: 1,
                ..
            }
        )),
        1
    );
    for pay_life in [true, false] {
        let mut s = Script::new(scene(OFFER, &seed("GP"), 3, &[GREEN]).build());
        s.cast(NAME);
        assert_eq!(s.kind(), ChoiceKind::ChoosePhyrexian);
        s.pick(
            "mana or life",
            |_, o| matches!(o,OptionDesc::PhyrexianMana{choice} if (choice.life>0)==pay_life),
        );
        assert_eq!(s.st.player(A).life, 1);
        assert_eq!(
            s.count(|e| matches!(e, Event::LifeForColorChosen { .. })),
            usize::from(!pay_life)
        );
    }
}

// CR 118.9d, 601.2f. The ability checks color, then reduces the alternative price.
#[test]
fn an_alternative_cost_and_mana_value_are_independent() {
    let spell = seed("4 G").replace("Oracle:", "S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ G | Description$ Text.\nOracle:");
    let mut s = Script::new(scene(OFFER, &spell, 9, &[GREEN]).build());
    assert!(!s.can_cast(NAME));
    s.cast_with(NAME);
    assert_eq!(s.st.player(A).life, 7);
    assert_eq!(chars(&s.st, s.st.stack[0].id).mana_value(), 5);
}

// CR 601.2f–h. The total stays fixed even as the source leaves.
#[test]
fn lock_the_offer_before_sacrificing_its_source_for_mana() {
    let offer=OFFER.replace("Oracle:Text.","A:AB$ Mana | Cost$ T Sac<1/CARDNAME/this artifact> | Produced$ R | SpellDescription$ Text.\nOracle:Text.");
    let mut s = Script::new(scene(&offer, &seed("R G"), 11, &[GREEN]).build());
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert_eq!(s.st.player(A).life, 11);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.tap(GREEN, ManaType::Red);
    assert_eq!(s.st.player(A).life, 9);
    assert!(s.find(A, Graveyard, GREEN).is_some());
    assert_eq!(s.st.object(s.st.stack[0].id).spent_to_cast.total(), 1);
}

// CR 601.2b–h. Life for an ability of a mana source, a target
// surcharge and an additional casting cost cannot be double-counted.
#[test]
fn the_aura_needs_an_affordable_target_and_mana_source() {
    for life in [5, 7] {
        let mut sc = scene(OFFER, AURA, life, &[GREEN, "Test Sharp Stone"]);
        let elf = sc.card(B, Battlefield, "Test Thorn Elf");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), life >= 6);
        if life >= 6 {
            s.cast(NAME).target_object(elf).pay().pass_all();
            assert_eq!(s.st.player(A).life, 1);
        }
    }
}

// CR 113.6, 110.4. Neither an opposing permanent nor a nonpermanent spell qualifies.
#[test]
fn only_your_own_offer_applies_to_a_permanent_spell() {
    let mut sc = scene(OFFER, SEED, 10, &[]);
    sc.card(B, Battlefield, GREEN);
    assert!(!Script::new(sc.build()).can_cast(NAME));
    let instant = "Name:Test Moss Seed\nManaCost:G\nTypes:Instant\nA:SP$ Draw | SpellDescription$ Text.\nOracle:Text.";
    assert!(!Script::new(scene(OFFER, instant, 10, &[GREEN]).build()).can_cast(NAME));
}

#[test]
fn reject_other_costs_filters_and_sources() {
    for bad in [
        OFFER.replace("Permanent.Green", "Creature.Green"),
        OFFER.replace("Permanent.Green", "Permanent.Blue"),
        OFFER.replace("PayLife<2>", "PayLife<3>"),
        OFFER.replace("You", "Opponent"),
        OFFER.replace("Spell", "Activated"),
        OFFER.replace("ReduceColor$ G", "ReduceColor$ G | EffectZone$ Hand"),
        OFFER.replace("ReduceColor$ G", "ReduceColor$ G | ValidTarget$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// CR 601.2i, 603.2. The cast trigger is independent of payment.
#[test]
fn cast_triggers_even_when_you_decline() {
    let offer=OFFER.replace("Oracle:Text.", "T:Mode$ SpellCast | ValidCard$ Permanent.Green | ValidActivatingPlayer$ You | Execute$ Read | TriggerZones$ Battlefield | TriggerDescription$ Text.\nSVar:Read:DB$ Draw\nOracle:Text.");
    let instant = "Name:Test Moss Seed\nManaCost:G\nTypes:Instant\nA:SP$ Draw | SpellDescription$ Text.\nOracle:Text.";
    let mut s = Script::new(scene(&offer, instant, 10, &[GREEN, "Forest"]).build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, GREEN).unwrap())).join(" ");
    assert!(text.contains("a green permanent spell,"), "{text}");
    s.cast(NAME).pay();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.player(A).life, 10);
    for payments in [0, 1] {
        let mut s = Script::new(scene(&offer, SEED, 10, &[GREEN, "Forest"]).build());
        s.cast(NAME);
        choose(&mut s, Color::Green, payments);
        s.pay();
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(s.st.player(A).life, 10 - 2 * payments as i32);
        assert!(s.find(A, Hand, "Swamp").is_none());
        s.pass_all();
        assert!(s.find(A, Hand, "Swamp").is_some());
        s.pass_all();
        assert!(s.find(A, Battlefield, NAME).is_some());
    }
}
