//! D-417. See docs/rules-notes/d417-life-for-black.md.
use card_model::Color;
use engine_core::mana::ManaType::{self, Black, Blue, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HAG: &str = "Test Gate Witch";
const GRANT: &str = "Name:Test Gate Witch\nManaCost:B\nTypes:Creature Wizard\nPT:1/2\nS:Mode$ Continuous | Affected$ You | AddKeyword$ PayLifeInsteadOf:B | Description$ Text.\nOracle:Text.";
const BAN: &str = "Name:Test Jar\nManaCost:1\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const SPELL: &str = "Test Amber Ink";
const INK: &str = "Name:Test Amber Ink\nManaCost:B B\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WELL: &str = "Name:Test Well\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ B T | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const STORM: &str = "Name:Test Cold Storm\nManaCost:1\nTypes:Enchantment\n\
R:Event$ LifeReduced | ValidPlayer$ Opponent | PlayerTurn$ True | ReplaceWith$ Twice | ActiveZones$ Battlefield | Description$ Text.\n\
SVar:Twice:DB$ ReplaceEffect | VarName$ Amount | VarValue$ ReplaceCount$Amount/Twice\nOracle:Text.";
fn scene(price: &str, life: i32, extra: &[&str]) -> Scenario {
    let ink = INK.replace("B B", price);
    let mut cards = vec![GRANT, ink.as_str(), BAN, STORM];
    cards.extend(extra);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&cards, &[]),
        417,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.life(A, life);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Hand, SPELL);
    sc
}
fn blood(s: &mut Script) {
    s.pick("pay two life", |_, o| {
        *o == OptionDesc::PayBlackWithLife { symbols: 1 }
    });
}
fn spent(s: &Script) -> Vec<ManaType> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::ManaPaid {
                player: A, mana, ..
            } => Some(mana.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}
#[test]
fn cr_601_2h_offer_each_symbol_even_with_enough_mana_and_resume_after_one() {
    let mut sc = scene("B B", 10, &[]);
    let source = sc.card(A, Battlefield, HAG);
    sc.cards(A, Battlefield, &["Swamp", "Swamp"]);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("For each {B} in a cost, you may pay 2 life"),
        "{text}"
    );
    s.tap("Swamp", Black).tap("Swamp", Black).cast(SPELL);
    blood(&mut s);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert!(s.has(|_, o| matches!(o, OptionDesc::PayBlackWithLife { symbols: 1 })));
    assert!(player_view(&s.st, B).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("mana", |_, o| *o == OptionDesc::UseManaPool)
            .pass_all();
        assert_eq!(g.st.player(A).life, 8);
        assert_eq!(g.st.player(A).mana_pool.amounts[Black.index()], 1);
        assert_eq!(spent(g), [Black]);
        assert_eq!(g.st.zones.hands[A.index()].len(), 2);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_119_4_and_119_8_enough_life_and_a_controller_who_can_pay() {
    for (life, controller, ban, price, legal) in [
        (4, A, false, "B B", true),
        (3, A, false, "B B", false),
        (8, A, true, "B", false),
        (8, B, false, "B", false),
        (8, A, false, "1 B", false),
        (8, A, false, "1", false),
    ] {
        let mut sc = scene(price, life, &[]);
        sc.card(controller, Battlefield, HAG);
        if ban {
            sc.card(A, Battlefield, "Test Jar");
        }
        let s = Script::new(sc.build());
        assert_eq!(
            s.can_cast(SPELL),
            legal,
            "{price} {life} {controller:?} {ban}"
        );
    }
}
#[test]
fn cr_601_2b_announce_black_before_choosing_the_payment() {
    for price in ["BG", "BP"] {
        let mut sc = scene(price, 6, &[]);
        sc.cards(A, Battlefield, &[HAG, "Forest"]);
        let mut s = Script::new(sc.build());
        s.cast(SPELL);
        s.pick("choose black", |_, o| match o {
            OptionDesc::HybridMana { choice } => choice.units().eq([Black]),
            OptionDesc::PhyrexianMana { choice } => choice.mana == 1 && choice.life == 0,
            _ => false,
        });
        blood(&mut s);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 4);
        assert!(spent(&s).is_empty());
    }
}
#[test]
fn cr_601_2g_preserve_the_grant_until_after_mana_abilities() {
    let grove = "Name:Test Clay Door\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T Sac<1/Creature> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
    let cub = "Name:Test Cub\nManaCost:G\nTypes:Creature Bear\nPT:1/1\nOracle:";
    for spare in [false, true] {
        let mut sc = scene("1 B", 8, &[grove, cub]);
        let source = sc.card(A, Battlefield, HAG);
        sc.card(A, Battlefield, "Test Clay Door");
        if spare {
            sc.card(A, Battlefield, "Test Cub");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(SPELL), spare);
        if spare {
            s.cast(SPELL);
            assert!(!s.has(|_, o| matches!(o, OptionDesc::PayBlackWithLife { .. })));
            s.tap("Test Clay Door", Green);
            assert_eq!(s.options().len(), 1);
            s.respond(Response::Pick(vec![0]));
            blood(&mut s);
            s.pass_all();
            assert!(s.st.still_there(source));
            assert!(s.find(A, Graveyard, "Test Cub").is_some());
            assert_eq!(s.st.player(A).life, 6);
            assert_eq!(spent(&s), [Green]);
        }
    }
}

#[test]
fn cr_605_3_ability_mana_and_spell_share_one_life_total() {
    for (life, multiplier, legal) in [
        (3, false, false),
        (5, false, true),
        (5, true, false),
        (7, true, true),
    ] {
        let mut sc = scene("U B", life, &[WELL]);
        sc.cards(A, Battlefield, &[HAG, "Test Well"]);
        if multiplier {
            sc.card(B, Battlefield, "Test Cold Storm");
            sc.turn(B, Step::PrecombatMain);
        }
        let mut s = Script::new(sc.build());
        if multiplier {
            s.pass();
        }
        assert_eq!(s.can_cast(SPELL), legal, "life {life}");
        if legal {
            s.cast(SPELL).tap("Test Well", Blue);
            let paid = if multiplier { 4 } else { 2 };
            assert_eq!(s.st.player(A).life, life - paid);
            blood(&mut s);
            assert_eq!(s.st.player(A).life, life - 2 * paid);
            assert_eq!(spent(&s), [Blue]);
        }
    }
}
#[test]
fn cr_605_3b_activation_chooses_hybrid_then_how_to_pay_black() {
    let well = WELL.replace("Cost$ B T", "Cost$ BG T");
    for pay_life in [true, false] {
        let mut sc = scene("B", 5, &[&well]);
        sc.cards(A, Battlefield, &[HAG, "Test Well", "Forest", "Swamp"]);
        let mut s = Script::new(sc.build());
        s.tap("Forest", Green)
            .tap("Swamp", Black)
            .tap("Test Well", Blue);
        s.pick("choose black", |_, o| {
            *o == OptionDesc::Mana { mana: Black }
        });
        assert_eq!(s.kind(), ChoiceKind::PayMana);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            if pay_life {
                blood(g);
            } else {
                g.pick("use mana", |_, o| *o == OptionDesc::UseManaPool);
            }
            let pool = g.st.player(A).mana_pool;
            assert_eq!(pool.amounts[Blue.index()], 1);
            assert_eq!(pool.amounts[Green.index()], 1);
            assert_eq!(pool.amounts[Black.index()], u32::from(pay_life));
            assert_eq!(g.st.player(A).life, if pay_life { 3 } else { 5 });
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn cr_118_12_optional_costs_on_resolution_and_regular_activations() {
    let desk = "Name:Test Desk\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Read | TriggerDescription$ Text.\n\
SVar:Read:AB$ Draw | Cost$ B | Defined$ You | NumCards$ 1\n\
A:AB$ Draw | Cost$ B T | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene("B", 9, &[desk]);
    sc.card(A, Battlefield, HAG);
    sc.card(A, Hand, "Test Desk");
    let mut s = Script::new(sc.build());
    s.cast("Test Desk").pass_all().pass_all();
    s.pick("pay", |_, o| matches!(o, OptionDesc::Accept));
    blood(&mut s);
    assert_eq!(s.st.player(A).life, 7);
    s.activate("Test Desk");
    blood(&mut s);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 5);
    assert_eq!(s.st.zones.hands[A.index()].len(), 3);
}
#[test]
fn cr_118_7_restricting_generic_to_black_does_not_print_a_black_symbol() {
    let desk = "Name:Test Desk\nManaCost:0\nTypes:Artifact\n\
K:ETBReplacement:Other:Tint\nSVar:Tint:DB$ ChooseColor | Defined$ You | SpellDescription$ Text.\n\
A:AB$ Draw | Cost$ 1 T | NumCards$ 1 | ManaRestriction$ ChosenColor | SpellDescription$ Text.\nOracle:Spend only mana of the chosen color to activate this ability.";
    let mut sc = scene("B", 9, &[desk]);
    sc.card(A, Battlefield, HAG);
    sc.card(A, Hand, "Test Desk");
    let mut s = Script::new(sc.build());
    s.cast("Test Desk").pass_all().pick("black", |_, o| {
        *o == OptionDesc::Color {
            color: Color::Black,
        }
    });
    assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
}
#[test]
fn cr_702_51a_convoke_still_offered_with_mana_in_the_pool() {
    let song = "Name:Test Song\nManaCost:B\nTypes:Sorcery\nK:Convoke\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene("B", 9, &[song]);
    let witch = sc.card(A, Battlefield, HAG);
    sc.card(A, Battlefield, "Swamp");
    sc.card(A, Hand, "Test Song");
    let mut s = Script::new(sc.build());
    s.tap("Swamp", Black).cast("Test Song");
    assert!(s.has(|_, o| matches!(o, OptionDesc::PayBlackWithLife { .. })));
    s.pick("convoke", |_, o| {
        *o == OptionDesc::TapToPay {
            source: witch,
            mana: Some(Black),
        }
    })
    .pass_all();
    assert!(s.st.object(witch).tapped);
    assert_eq!(s.st.player(A).life, 9);
    assert_eq!(s.st.player(A).mana_pool.amounts[Black.index()], 1);
}
#[test]
fn reject_unmodeled_colors_players_and_conditions() {
    for bad in [
        GRANT.replace("InsteadOf:B", "InsteadOf:U"),
        GRANT.replace("Affected$ You", "Affected$ Opponent"),
        GRANT.replace("Affected$ You", "Affected$ Card.YouCtrl"),
        GRANT.replace("Affected$ You", "Affected$ You | Condition$ Threshold"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
