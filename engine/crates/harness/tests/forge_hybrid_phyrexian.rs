//! D-2336. See docs/rules-notes/d2336-hybrid-phyrexian.md.
use card_model::{
    Color::{Green, White},
    CounterKind, ManaCost, color_identity,
};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Arbor";
const WALKER:&str="Name:Trial Arbor
ManaCost:GWP
Types:Planeswalker Nissa
Loyalty:5
K:Compleated
A:AB$ Draw | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.
Oracle:Compleated";
fn scene(cost: &str, lands: &[&str], life: i32) -> Script {
    let card = WALKER.replace("GWP", cost);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&card], &[]),
        2336,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.life(A, life);
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, lands);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    Script::new(sc.build())
}
fn expand(s: &mut Script, text: &str) {
    assert_eq!(s.kind(), ChoiceKind::ChooseHybrid);
    s.pick(
        "mana expansion",
        |_, o| matches!(o,OptionDesc::MonocoloredHybrid{cost} if cost.to_text()==text),
    );
}
fn pay_life(s: &mut Script, n: u32) {
    assert_eq!(s.kind(), ChoiceKind::ChoosePhyrexian);
    s.pick(
        "life",
        |_, o| matches!(o,OptionDesc::PhyrexianMana{choice} if choice.life==n),
    );
}
fn loyalty(s: &Script) -> u32 {
    s.st.object(s.find(A, Battlefield, NAME).unwrap())
        .counters_of(CounterKind::LOYALTY)
}
#[test]
fn all_ten_symbols_are_both_colors_but_count_once() {
    for pair in ["WU", "WB", "UB", "UR", "BR", "BG", "RW", "RG", "GW", "GU"] {
        let text = format!("{{{}/{}/P}}", &pair[..1], &pair[1..]);
        let cost = ManaCost::parse(&text).unwrap();
        assert_eq!(cost.to_text(), text);
        assert!(cost.has_hybrid() && cost.has_phyrexian());
        assert_eq!(cost.mana_value(), 1);
        let s = scene(&format!("{pair}P"), &[], 10);
        let id = s.find(A, Hand, NAME).unwrap();
        let def = s.st.card_def(id);
        assert_eq!(def.mana_cost.as_ref(), Some(&cost));
        let colors = def.printed_colors();
        assert_eq!(colors.len(), 2);
        assert_eq!(color_identity(def), colors);
        assert_eq!(cost.devotion(&colors), 1);
        for c in colors {
            assert_eq!(cost.devotion(&[c]), 1);
        }
    }
}

#[test]
fn three_choices_and_only_life_reduces_loyalty() {
    for (price, life, land) in [
        ("{W}", 0, Some("Plains")),
        ("{G/P}", 0, Some("Forest")),
        ("{G/P}", 2, None),
    ] {
        let mut s = scene("GWP", &["Forest", "Plains"], 20);
        s.cast(NAME);
        assert_eq!(s.options().len(), 2);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            expand(g, price);
            if price == "{G/P}" {
                pay_life(g, life);
            }
            if let Some(land) = land {
                let mana = if price == "{W}" {
                    engine_core::mana::ManaType::White
                } else {
                    engine_core::mana::ManaType::Green
                };
                g.tap(land, mana).pay();
                assert_eq!(
                    g.count(|e| matches!(e,Event::ManaPaid {mana: paid,..} if paid == &[mana])),
                    1
                );
            }
            for name in ["Forest", "Plains"] {
                let id = g.find(A, Battlefield, name).unwrap();
                assert_eq!(g.st.object(id).tapped, land == Some(name));
            }
            let spell = chars(&g.st, g.st.stack[0].id);
            assert_eq!(spell.colors, [White, Green]);
            assert_eq!(spell.mana_value(), 1);
            assert_eq!(spell.mana_cost.unwrap().to_text(), "{G/W/P}");
            assert_eq!(player_view(&g.st, B).stack[0].phyrexian_life, life);
            assert_eq!(g.st.player(A).life, 20 - life as i32);
            g.pass_all();
            assert_eq!(loyalty(g), 5 - life);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn include_only_feasible_payments_and_keep_the_fixed_colored_requirements() {
    let cost = "1 G GWP W";
    let three = ["Island", "Forest", "Plains"];
    assert!(!scene(cost, &three, 1).can_cast(NAME));
    assert!(!scene(cost, &["Island", "Forest", "Forest"], 20).can_cast(NAME));
    let mut s = scene(cost, &three, 3);
    s.cast(NAME).pay();
    assert_eq!(s.st.player(A).life, 1);
    assert_eq!(chars(&s.st, s.st.stack[0].id).mana_value(), 4);
    s.pass_all();
    assert_eq!(loyalty(&s), 3);
    for extra in ["Forest", "Plains"] {
        let mut s = scene(cost, &["Island", "Forest", "Plains", extra], 1);
        s.cast(NAME).pay().pass_all();
        assert_eq!(loyalty(&s), 5);
    }
}

#[test]
fn identical_symbols_offer_one_split_per_count_then_only_one_life_announcement() {
    let mut s = scene("GWP GWP", &["Forest", "Forest", "Plains", "Plains"], 20);
    s.cast(NAME);
    assert_eq!(s.options().len(), 3);
    expand(&mut s, "{W}{G/P}");
    pay_life(&mut s, 2);
    s.pay().pass_all();
    assert_eq!(s.st.player(A).life, 18);
    assert_eq!(loyalty(&s), 3);
    assert_eq!(
        s.count(|e| matches!(e, Event::ManaPaid { amount: 1, .. })),
        1
    );
}
