//! D-368, D-468. See docs/rules-notes/d368-spree.md and d468-modal-prices.md.
use card_model::Color;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Rainbow Moment";
const CHARM: &str = "Name:Test Rainbow Moment\nManaCost:U\nTypes:Instant\nK:Spree\n\
    A:SP$ Charm | Choices$ Rest,Teach,Heal | MinCharmNum$ 1 | CharmNum$ 3\n\
    SVar:Rest:DB$ Tap | ModeCost$ 1 | ValidTgts$ Creature | SpellDescription$ Text.\n\
    SVar:Teach:DB$ Draw | ModeCost$ 2 | NumCards$ 1 | SpellDescription$ Text.\n\
    SVar:Heal:DB$ GainLife | ModeCost$ R | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const MOUSE: &str =
    "Name:Test Painter Mouse\nManaCost:0\nTypes:Creature Mouse\nPT:1/1\nOracle:Text.";
const DISCOUNT: &str = "Name:Test Palette\nManaCost:0\nTypes:Artifact\n\
    S:Mode$ ReduceCost | Type$ Spell | ValidCard$ Instant | Activator$ You | Amount$ 1\nOracle:Text.";
const FREE: &str = "Name:Test Empty Canvas\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ Continuous | Affected$ Card.nonLand+YouOwn | MayPlay$ True | MayPlayWithoutManaCost$ True | AffectedZone$ Hand | Description$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Print\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";

fn setup(lands: usize) -> Scenario {
    setup_spell(lands, CHARM)
}
fn setup_spell(lands: usize, spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[spell, MOUSE, DISCOUNT, FREE, MIRROR], &[]),
        368,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    for _ in 0..lands {
        sc.card(A, Battlefield, "Island");
    }
    sc
}

fn sets(s: &Script) -> Vec<Vec<u8>> {
    assert_eq!(s.kind(), ChoiceKind::ChooseModes);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.options()
        .iter()
        .map(|o| {
            let OptionDesc::Spree { modes, .. } = o else {
                panic!("{o:?}")
            };
            modes.clone()
        })
        .collect()
}

fn pick(s: &mut Script, want: &[u8]) {
    s.pick(
        "spree",
        |_, o| matches!(o,OptionDesc::Spree{modes,..} if modes==want),
    );
}

#[test]
fn cr_700_2a_target_availability_and_payments_restrict_each_combination() {
    for (lands, red, mouse, expect) in [
        (1, false, true, vec![]),
        (2, false, false, vec![]),
        (2, false, true, vec![vec![0]]),
        (3, false, true, vec![vec![0], vec![1]]),
        (2, true, false, vec![vec![1], vec![2]]),
        (3, true, false, vec![vec![1], vec![2], vec![1, 2]]),
        (
            4,
            true,
            true,
            vec![
                vec![0],
                vec![1],
                vec![0, 1],
                vec![2],
                vec![0, 2],
                vec![1, 2],
                vec![0, 1, 2],
            ],
        ),
    ] {
        let mut sc = setup(lands);
        if red {
            sc.card(A, Battlefield, "Mountain");
        }
        if mouse {
            sc.card(B, Battlefield, "Test Painter Mouse");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(NAME), !expect.is_empty());
        if expect.is_empty() {
            continue;
        }
        s.cast(NAME);
        assert_eq!(sets(&s), expect);
        assert!(s.decision().validate(&Response::Pick(Vec::new())).is_err());
        assert!(s.decision().validate(&Response::Pick(vec![0, 1])).is_err());
        assert!(player_view(&s.st, B).decision.is_none());
    }
}

#[test]
fn cr_702_172a_choose_then_target_and_pay_the_combined_price() {
    let mut sc = setup(4);
    sc.card(A, Battlefield, "Mountain");
    let mouse = sc.card(B, Battlefield, "Test Painter Mouse");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, NAME).unwrap();
    let def = s.st.card_def(id);
    let text = card_model::describe::rules_text(def).join(" ");
    assert!(
        text.contains("Spree") && text.contains("+ {1}") && text.contains("+ {R}"),
        "{text}"
    );
    assert!(card_model::color_identity(def).contains(&Color::Red));
    s.cast(NAME);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        pick(g, &[0, 1, 2]);
        g.target_object(mouse).pay();
        assert_eq!(g.st.stack[0].modes, [0, 1, 2]);
        assert_eq!(g.count(|e| matches!(e, Event::ModesChosen { .. })), 1);
        assert_eq!(g.count(|e| matches!(e, Event::Tapped { .. })), 5);
        assert_eq!(
            engine_core::layers::chars(&g.st, g.st.stack[0].id).mana_value(),
            1
        );
        g.pass_all();
        assert!(g.st.object(mouse).tapped);
        assert_eq!(g.st.zones.hands[0].len(), 1);
        assert_eq!(g.st.player(A).life, 23);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn cr_601_2f_reduction_applies_to_the_total_only_once() {
    for n in [2, 3] {
        let mut sc = setup(n);
        sc.card(A, Battlefield, "Test Palette");
        sc.card(B, Battlefield, "Test Painter Mouse");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        assert_eq!(sets(&s).contains(&vec![0, 1]), n == 3);
        if n == 3 {
            pick(&mut s, &[0, 1]);
            s.target("Test Painter Mouse").pay().pass_all();
            assert_eq!(s.count(|e| matches!(e, Event::Tapped { .. })), 4);
        }
    }
}

#[test]
fn cr_118_9d_free_cast_still_owes_the_chosen_mode_cost() {
    for n in 0..=2 {
        let mut sc = setup(n);
        sc.card(A, Battlefield, "Test Empty Canvas");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with(NAME), n == 2);
        assert!(!s.can_cast(NAME));
        if n == 2 {
            s.cast_with(NAME);
            assert_eq!(sets(&s), [vec![1]]);
            pick(&mut s, &[1]);
            s.pay().pass_all();
            assert_eq!(s.count(|e| matches!(e, Event::Tapped { .. })), 2);
            assert_eq!(s.st.zones.hands[0].len(), 1);
        }
    }
}

#[test]
fn cr_707_10_copy_inherits_modes_and_needs_no_new_payment() {
    let mut sc = setup(3);
    sc.card(A, Battlefield, "Mountain");
    sc.card(A, Hand, "Test Print");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    pick(&mut s, &[1, 2]);
    s.pay().cast("Test Print").target(NAME).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack.iter().all(|o| o.modes == [1, 2]));
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 26);
    assert_eq!(s.st.zones.hands[0].len(), 2);
}

#[test]
fn reject_unpriced_ambiguous_and_unrecognized_mode_costs() {
    for bad in [
        CHARM.replace("K:Spree\n", ""),
        CHARM.replace("K:Spree", "K:Spree\nK:Spree"),
        CHARM.replace("K:Spree", "K:Spree\nK:Kicker:1"),
        CHARM.replace("MinCharmNum$ 1", "MinCharmNum$ 0"),
        CHARM.replace("CharmNum$ 3", "CharmNum$ 2"),
        CHARM.replace("ModeCost$ R | ", ""),
        CHARM.replace("ModeCost$ R", "ModeCost$ X"),
        CHARM.replace("ModeCost$ R", "ModeCost$ Discard<1/Card>"),
        CHARM.replace("LifeAmount$ 3", "LifeAmount$ 3 | SubAbility$ Bad")
            + "\nSVar:Bad:DB$ GainLife | LifeAmount$ 1 | ModeCost$ 1",
        MOUSE.replace("Oracle:", "K:Spree\nOracle:"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

fn escalate() -> String {
    CHARM
        .replace("K:Spree", "K:Escalate:G")
        .replace("ModeCost$ 1 | ", "")
        .replace("ModeCost$ 2 | ", "")
        .replace("ModeCost$ R | ", "")
}
fn tiered() -> String {
    CHARM
        .replace("K:Spree", "K:Tiered")
        .replace(" | MinCharmNum$ 1 | CharmNum$ 3", "")
        .replace("ModeCost$ 1", "PrecostDesc$ Rest | ModeCost$ 0")
}

#[test]
fn escalate_counts_choices_even_when_the_first_printed_mode_is_illegal() {
    for forests in 0..=2 {
        let mut sc = setup_spell(1, &escalate());
        for _ in 0..forests {
            sc.card(A, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        let id = s.st.zones.hands[0][0];
        let def = s.st.card_def(id);
        let lines = card_model::describe::rules_text(def).join(" ");
        assert!(
            lines.contains("Escalate {G}") && lines.contains("Choose one or more"),
            "{lines}"
        );
        assert!(card_model::color_identity(def).contains(&Color::Green));
        s.cast(NAME);
        let mut expected = vec![vec![1], vec![2]];
        if forests > 0 {
            expected.push(vec![1, 2]);
        }
        assert_eq!(sets(&s), expected);
        pick(&mut s, expected.last().unwrap());
        s.pay().pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::Tapped { .. })),
            if forests > 0 { 2 } else { 1 }
        );
        assert_eq!(s.st.player(A).life, 23);
        assert_eq!(s.st.zones.hands[0].len(), usize::from(forests > 0));
    }
}

#[test]
fn escalate_charges_each_extra_mode_before_a_single_reduction() {
    for n in 2..=4 {
        let mut sc = setup_spell(n, &escalate().replace("Escalate:G", "Escalate:2"));
        sc.card(A, Battlefield, "Test Palette");
        let mouse = sc.card(B, Battlefield, "Test Painter Mouse");
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        assert_eq!(sets(&s).contains(&vec![0, 1, 2]), n == 4);
        if n == 4 {
            let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
            for game in [&mut s, &mut again] {
                pick(game, &[0, 1, 2]);
                game.target_object(mouse).pay();
                assert_eq!(game.count(|e| matches!(e, Event::Tapped { .. })), 4);
                assert_eq!(game.st.stack[0].modes, [0, 1, 2]);
                assert_eq!(
                    engine_core::layers::chars(&game.st, game.st.stack[0].id).mana_value(),
                    1
                );
                game.pass_all();
            }
            assert_eq!(save_json(&s.st), save_json(&again.st));
        }
    }
}

#[test]
fn tiered_requires_exactly_one_additional_price_including_zero() {
    for (n, red, expect) in [
        (1, false, vec![vec![0]]),
        (1, true, vec![vec![0], vec![2]]),
        (3, true, vec![vec![0], vec![1], vec![2]]),
    ] {
        let mut sc = setup_spell(n, &tiered());
        let mouse = sc.card(B, Battlefield, "Test Painter Mouse");
        if red {
            sc.card(A, Battlefield, "Mountain");
        }
        let mut s = Script::new(sc.build());
        let def = s.st.card_def(s.st.zones.hands[0][0]);
        let text = card_model::describe::rules_text(def).join(" ");
        assert!(
            text.contains("Tiered") && text.contains("{0}") && text.contains("{R}"),
            "{text}"
        );
        assert!(card_model::color_identity(def).contains(&Color::Red));
        s.cast(NAME);
        assert_eq!(sets(&s), expect);
        assert!(s.decision().validate(&Response::Pick(vec![0, 1])).is_err());
        pick(&mut s, &[0]);
        s.target_object(mouse).pay().pass_all();
        assert!(s.st.object(mouse).tapped);
        assert_eq!(s.st.player(A).life, 20);
        assert!(s.st.zones.hands[0].is_empty());
    }
}

#[test]
fn free_tiered_cast_still_requires_the_legal_modes_price() {
    for n in 0..=2 {
        let mut sc = setup_spell(n, &tiered());
        sc.card(A, Battlefield, "Test Empty Canvas");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with(NAME), n == 2);
        if n == 2 {
            s.cast_with(NAME);
            assert_eq!(sets(&s), vec![vec![1]]);
            pick(&mut s, &[1]);
            s.pay().pass_all();
            assert_eq!(s.st.zones.hands[0].len(), 1);
        }
    }
}

#[test]
fn reject_mixed_prices_bounds_and_untranslated_costs() {
    for bad in [
        CHARM.replace("Spree", "Tiered"),
        tiered().replace("Tiered", "Spree"),
        tiered().replace("ModeCost$ 0 | ", ""),
        tiered().replace("Tiered", "Tiered\nK:Escalate:2"),
        tiered().replace("Tiered", "Tiered\nK:Kicker:G"),
        tiered().replace("Tiered", "Tiered\nK:Tiered"),
        escalate().replace("Escalate:G", "Escalate:tapXType<2/Creature>"),
        escalate().replace("Escalate:G", "Escalate:Discard<1/Creature>"),
        escalate().replace("Escalate:G", "Escalate:X"),
        escalate().replace("Escalate:G", "Escalate:no cost"),
        escalate().replace("CharmNum$ 3", "CharmNum$ 2"),
        escalate().replace("MinCharmNum$ 1", "MinCharmNum$ 0"),
        escalate().replace("LifeAmount$ 3", "LifeAmount$ 3 | ModeCost$ 1"),
        MOUSE.replace("Oracle:", "K:Escalate:2\nOracle:"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1298. Repeated nonmana actions must be payable together.
const TAP: &str = "tapXType<1/Creature>";
const DISCARD: &str = "Discard<1/Card>";
fn escalating(price: &str) -> String {
    escalate().replace("Escalate:G", &format!("Escalate:{price}"))
}
fn group(s: &Script, indices: &[u8]) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Escalate{modes,..} if modes.as_slice()==indices))
}
fn choose_group(s: &mut Script, indices: &[u8]) {
    s.pick(
        "escalate",
        |_, o| matches!(o,OptionDesc::Escalate{modes,..} if modes.as_slice()==indices),
    );
}
#[test]
fn tap_extra_modes_need_distinct_untapped_creatures_and_keep_their_targets() {
    let mut sc = setup_spell(1, &escalating(TAP));
    let opponent = sc.card(B, Battlefield, "Test Painter Mouse");
    let tapped = sc.card(A, Battlefield, "Test Painter Mouse");
    sc.tapped(tapped);
    let own = sc.cards(A, Battlefield, &["Test Painter Mouse"; 3]);
    let mut s = Script::new(sc.build());
    let words =
        card_model::describe::rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        words.contains("Escalate—Tap an untapped creature you control."),
        "{words}"
    );
    s.cast(NAME);
    assert_eq!(s.options().len(), 7);
    choose_group(&mut s, &[0, 1, 2]);
    s.target_object(opponent).pay();
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    assert_eq!(s.options().len(), 3);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![2, 0])).pay();
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(own.iter().filter(|&&id| g.st.object(id).tapped).count(), 2);
        assert!(!g.st.object(opponent).tapped);
        g.pass_all();
        assert!(g.st.object(opponent).tapped);
        assert_eq!(g.st.player(A).life, 23);
        assert_eq!(g.st.zones.hands[0].len(), 1);
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_fresh_creature_can_pay_once_but_a_tapped_or_opposing_creature_cannot() {
    let mut sc = setup_spell(1, &escalating(TAP));
    sc.card(A, Hand, "Test Painter Mouse");
    sc.card(B, Battlefield, "Test Painter Mouse");
    let old = sc.card(A, Battlefield, "Test Painter Mouse");
    sc.tapped(old);
    let mut s = Script::new(sc.build());
    s.cast("Test Painter Mouse").pay().pass_all();
    let new = s
        .st
        .zones
        .battlefield
        .iter()
        .copied()
        .find(|&id| id != old && s.name(id) == "Test Painter Mouse" && s.st.object(id).owner == A)
        .unwrap();
    s.cast(NAME);
    assert!(group(&s, &[1, 2]));
    assert!(!group(&s, &[0, 1, 2]));
    choose_group(&mut s, &[1, 2]);
    s.pay();
    if s.kind() == ChoiceKind::TapForCost {
        s.respond(Response::Pick(vec![0])).pay();
    }
    assert!(s.st.object(new).tapped);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 23);
}
#[test]
fn one_mana_creature_cannot_pay_for_both_mana_and_escalate() {
    let blue = MOUSE.replace(
        "Oracle:Text.",
        "A:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text.",
    );
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[&escalating(TAP), &blue], &[]),
        1298,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, "Test Painter Mouse");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert!(group(&s, &[1]));
    assert!(!group(&s, &[1, 2]));
    assert_eq!(s.options().len(), 3);
}
#[test]
fn the_spell_in_hand_cannot_pay_its_own_discard_price() {
    for n in 0..=2 {
        let mut sc = setup_spell(1, &escalating(DISCARD));
        let target = sc.card(B, Battlefield, "Test Painter Mouse");
        for _ in 0..n {
            sc.card(A, Hand, "Forest");
        }
        let mut s = Script::new(sc.build());
        let words = card_model::describe::rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
            .join(" ");
        assert!(words.contains("Escalate—Discard a card."), "{words}");
        s.cast(NAME);
        assert_eq!(group(&s, &[1, 2]), n >= 1);
        assert_eq!(group(&s, &[0, 1, 2]), n >= 2);
        choose_group(
            &mut s,
            match n {
                2 => &[0, 1, 2],
                1 => &[1, 2],
                _ => &[2],
            },
        );
        if n == 2 {
            s.target_object(target);
        }
        s.pay();
        if s.kind() == ChoiceKind::Discard {
            s.respond(Response::Pick((0..n).collect()))
                .keep_graveyard_order()
                .pay();
        }
        assert_eq!(s.st.zones.graveyards[0].len(), n);
        assert!(s.st.zones.hands[0].is_empty());
        s.pass_all();
        assert_eq!(s.st.object(target).tapped, n == 2);
        assert_eq!(s.st.zones.hands[0].len(), usize::from(n > 0));
        assert_eq!(s.st.player(A).life, 23);
    }
}

#[test]
fn copied_modes_do_not_charge_the_tap_action_twice() {
    let mut sc = setup_spell(1, &escalating(TAP));
    let mouse = sc.card(A, Battlefield, "Test Painter Mouse");
    sc.card(A, Hand, "Test Print");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    choose_group(&mut s, &[1, 2]);
    s.pay();
    if s.kind() == ChoiceKind::TapForCost {
        s.respond(Response::Pick(vec![0])).pay();
    }
    assert!(s.st.object(mouse).tapped);
    s.cast("Test Print").target(NAME).pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack.iter().all(|o| o.modes == [1, 2]));
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 26);
    assert_eq!(s.st.zones.hands[0].len(), 2);
}

// D-2385. A description shared by all tiers, with one grant in each.
fn tiered_shape() -> String {
    let heading = r#"Until end of turn, target creature you control gains "When this creature dies, it returns tapped" and has the chosen base power and toughness."#;
    format!(
        "Name:{NAME}\nManaCost:U\nTypes:Instant\nK:Tiered\n\
    A:SP$ Charm | Choices$ Small,Large | AdditionalDescription$ {heading}\n\
    SVar:Small:DB$ Animate | ModeCost$ 0 | ValidTgts$ Creature.YouCtrl | Triggers$ ComeBack | Power$ 2 | Toughness$ 2 | SpellDescription$ Text.\n\
    SVar:Large:DB$ Animate | ModeCost$ 2 | ValidTgts$ Creature.YouCtrl | Triggers$ ComeBack | Power$ 4 | Toughness$ 3 | SpellDescription$ Text.\n\
    SVar:ComeBack:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Return | TriggerController$ TriggeredCardController | TriggerDescription$ When this creature dies, it returns tapped.\n\
    SVar:Return:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Tapped$ True | Defined$ TriggeredNewCardLKICopy\n\
    Oracle:Tiered (Choose one additional cost.)\\n{heading}"
    )
}
fn shape_scene(lands: usize) -> (Script, engine_core::ObjectId) {
    const TAKE: &str = "Name:Test Paint Thief\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    const WIPE: &str = "Name:Test Paint Eraser\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[&tiered_shape(), MOUSE, TAKE, WIPE], &[]),
        2385,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, NAME, "Test Paint Eraser"]);
    sc.card(B, Hand, "Test Paint Thief");
    let mouse = sc.card(A, Battlefield, "Test Painter Mouse");
    sc.counters(mouse, card_model::CounterKind::PlusOne, 1);
    for _ in 0..lands {
        sc.card(A, Battlefield, "Island");
    }
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    (Script::new(sc.build()), mouse)
}

#[test]
fn each_tier_pays_once_and_grants_one_trigger_before_modifiers() {
    for (price, tier, power, toughness) in [(1, 0, 3, 3), (3, 1, 5, 4)] {
        let (mut s, mouse) = shape_scene(price);
        s.cast(NAME);
        if tier == 0 {
            assert_eq!(sets(&s), vec![vec![0]]);
        }
        pick(&mut s, &[tier]);
        s.target_object(mouse).pay().pass_all();
        let c = engine_core::layers::chars(&s.st, mouse);
        assert_eq!((c.power, c.toughness), (Some(power), Some(toughness)));
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).tapped)
                .count(),
            price
        );
        s.pass()
            .cast("Test Paint Thief")
            .target_object(mouse)
            .pay()
            .pass_all()
            .cast("Test Paint Eraser")
            .target_object(mouse)
            .pay()
            .pass_all();
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].controller, B);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            let back = g.find(A, Battlefield, "Test Painter Mouse").unwrap();
            assert_ne!(back, mouse);
            assert!(g.st.object(back).tapped);
            let c = engine_core::layers::chars(&g.st, back);
            assert_eq!(c.controller, A);
            assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_later_tier_sets_new_base_values_but_both_grants_last_until_death() {
    let (mut s, mouse) = shape_scene(4);
    for tier in [1, 0] {
        s.cast(NAME);
        pick(&mut s, &[tier]);
        s.target_object(mouse).pay().pass_all();
    }
    let c = engine_core::layers::chars(&s.st, mouse);
    assert_eq!((c.power, c.toughness), (Some(3), Some(3)));
    s.cast("Test Paint Eraser")
        .target_object(mouse)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![0, 1])).pass_all();
    let back = s.find(A, Battlefield, "Test Painter Mouse").unwrap();
    s.pass_all();
    assert_eq!(s.find(A, Battlefield, "Test Painter Mouse"), Some(back));
}
#[test]
fn reject_a_heading_without_the_same_grant_on_every_tier() {
    let shape = tiered_shape();
    assert!(forge_test_blockers(&shape).is_empty());
    for bad in [
        shape.replacen("it returns tapped", "it returns untapped", 1),
        shape.replacen("Triggers$ ComeBack | ", "", 1),
        shape.replacen("Creature.YouCtrl", "Creature", 1),
        shape.replacen("Power$ 2 | ", "", 1),
        shape.replacen("Until end of turn", "Until your next turn", 1),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
