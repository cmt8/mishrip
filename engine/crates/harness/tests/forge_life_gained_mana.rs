//! D-2702. CR 119, 605. See docs/rules-notes/d2702-life-gained-mana.md.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId,
    mana::ManaType::{Blue, Green, White},
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const SOURCE: &str = "Test Spring Channeler";
const DRUID: &str = "Name:Test Spring Channeler\nManaCost:1 G\nTypes:Creature Elf Druid\nPT:1/2\n\
 A:AB$ Mana | Cost$ T | Produced$ Any | SpellDescription$ Text.\n\
 A:AB$ Mana | Cost$ T | Produced$ Any | Amount$ X | SpellDescription$ Text.\n\
 SVar:X:Count$LifeYouGainedThisTurn\nOracle:Text.";
const GAIN: &str = "Name:Test Spring Drops\nManaCost:0\nTypes:Instant\n\
 A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Spring Drain\nManaCost:0\nTypes:Instant\n\
 A:SP$ LoseLife | Defined$ You | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Spring Echo\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ GainLife | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Gl | Description$ Text.\n\
 SVar:Gl:DB$ ReplaceEffect | VarName$ LifeGained | VarValue$ X\n\
 SVar:X:ReplaceCount$LifeGained/Twice\nOracle:Text.";
const WELL: &str = "Name:Test Spring Well\nManaCost:no cost\nTypes:Land\n\
 A:AB$ Mana | Cost$ T | Produced$ W | SubAbility$ Boost | SpellDescription$ Text.\n\
 SVar:Boost:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";

fn setup(cost: &str, extra: &[&str]) -> Script {
    let bear = format!(
        "Name:Test Spring Bear\nManaCost:{cost}\nTypes:Creature Bear\nPT:2/2\nOracle:Text."
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[DRUID, GAIN, LOSS, DOUBLE, WELL, &bear], &[]),
        2702,
    );
    for p in [A, PlayerId(1)] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, SOURCE);
    sc.cards(A, Battlefield, extra);
    sc.cards(
        A,
        Hand,
        &[
            "Test Spring Drops",
            "Test Spring Drops",
            "Test Spring Drain",
            "Test Spring Bear",
        ],
    );
    Script::new(sc.build())
}

fn counted(s: &mut Script) {
    s.pick("counted blue",|g,o|matches!(o,OptionDesc::TapForMana { source,mana:Blue,ability:Some(_) } if g.name(*source)==SOURCE));
}

#[test]
fn zero_allows_activation_without_mana_but_the_other_tap_still_produces_one() {
    let mut s = setup("U U", &[]);
    assert!(!s.can_cast("Test Spring Bear"));
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::TapForMana {
            ability: Some(_),
            ..
        }
    )));
    let mut fixed = Script::new(s.st.clone());
    fixed.tap(SOURCE, Green);
    assert_eq!(fixed.st.player(A).mana_pool.amounts[Green.index()], 1);
    let id = s.find(A, Battlefield, SOURCE).unwrap();
    s.activate(SOURCE);
    assert!(s.st.object(id).tapped);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).mana_pool.amounts.iter().sum::<u32>(), 0);
}

#[test]
fn two_gains_and_a_loss_pay_for_one_color_only() {
    let mut s = setup("U U", &[]);
    let before = s.st.player(A).life;
    s.cast("Test Spring Drops").pay().pass_all();
    assert!(
        !s.can_cast("Test Spring Bear"),
        "one tap shared by both abilities"
    );
    assert!(s.has(|_, o| matches!(
        o,
        OptionDesc::TapForMana {
            mana: Blue,
            ability: None,
            ..
        }
    )));
    assert!(s.has(|_, o| matches!(
        o,
        OptionDesc::TapForMana {
            mana: Blue,
            ability: Some(_),
            ..
        }
    )));
    s.cast("Test Spring Drops").pay().pass_all();
    s.cast("Test Spring Drain").pay().pass_all();
    assert_eq!(s.st.player(A).life, before);
    s.cast("Test Spring Bear");
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert_eq!(s.options().len(), 1);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        counted(g);
        g.pay().pass_all();
        assert!(g.find(A, Battlefield, "Test Spring Bear").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
    let mut two = setup("U G", &["Test Spring Echo"]);
    two.cast("Test Spring Drops").pay().pass_all();
    assert_eq!(two.st.player(A).life_gained_this_turn, 2);
    assert!(!two.can_cast("Test Spring Bear"));
    counted(&mut two);
    assert_eq!(two.st.player(A).mana_pool.amounts[Blue.index()], 2);
}

#[test]
fn a_gain_during_payment_updates_the_next_activation() {
    let mut s = setup("W U", &["Test Spring Well"]);
    s.cast("Test Spring Bear").tap("Test Spring Well", White);
    assert_eq!(s.st.player(A).life_gained_this_turn, 2);
    counted(&mut s);
    s.pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Spring Bear").is_some());
    assert_eq!(s.st.player(A).mana_pool.amounts[Blue.index()], 1);
}

#[test]
fn life_totals_life_loss_and_nested_calculations_stay_blocked() {
    for other in [
        "LifeYouLostThisTurn",
        "LifeTotal",
        "LifeYouGainedThisTurn/HalfDown",
    ] {
        let modified = DRUID.replace("LifeYouGainedThisTurn", other);
        assert!(!forge_test_blockers(&modified).is_empty(), "{modified}");
    }
}
