//! D-501. See docs/rules-notes/d501-spend-as.md.
use engine_core::mana::ManaType::{self, Black, Blue, Colorless, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GATE: &str = "Test Copper Mirror";
const ALL: &str = "Name:Test Copper Mirror\nManaCost:4\nTypes:Artifact\nS:Mode$ ManaConvert | ValidPlayer$ You | ManaConversion$ AnyType->AnyColor | Description$ Text.\nOracle:You may spend mana as though it were mana of any color.";
const CREATURES: &str = "Name:Test Copper Mirror\nManaCost:4\nTypes:Artifact\nS:Mode$ ManaConvert | ValidPlayer$ You | ValidCard$ Creature.YouCtrl | ValidSA$ Spell | ManaConversion$ AnyType->AnyType | Description$ Text.\nOracle:You may spend mana as though it were mana of any type to cast creature spells.";
const COIN: &str = "Name:Test Tin Coin\nManaCost:2\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const BOT: &str = "Test Tin Kitten";
const KIT: &str =
    "Name:Test Tin Kitten\nManaCost:W U\nTypes:Artifact Creature Cat\nPT:2/2\nOracle:";
const NOTE: &str = "Name:Test Tin Note\nManaCost:W U\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene(grant: &str, kit: &str, extra: &[&str]) -> Scenario {
    let mut cards = vec![grant, kit, NOTE, COIN];
    cards.extend(extra);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&cards, &[]),
        501,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[BOT, "Test Tin Note"]);
    sc
}
fn payments(s: &Script) -> Vec<Vec<ManaType>> {
    s.events
        .iter()
        .filter_map(|e| match e {
            Event::ManaPaid {
                player: A, mana, ..
            } => Some(mana.clone()),
            _ => None,
        })
        .collect()
}
#[test]
fn cr_609_4b_spend_the_actual_colors_and_keep_the_spell_price() {
    let mut sc = scene(ALL, KIT, &[]);
    let source = sc.card(A, Battlefield, GATE);
    sc.cards(A, Battlefield, &["Test Tin Coin", "Forest", "Swamp"]);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("as though it were mana of any color"),
        "{text}"
    );
    s.tap("Swamp", Black)
        .tap("Forest", Green)
        .tap("Test Tin Coin", Colorless);
    s.cast(BOT);
    assert!(matches!(
        s.decision().prim,
        Primitive::Allocate { total: 2, .. }
    ));
    assert!(player_view(&s.st, B).decision.is_none());
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        let allocation = g
            .options()
            .iter()
            .map(|o| {
                u32::from(matches!(
                    o,
                    OptionDesc::Mana {
                        mana: Green | Colorless
                    }
                ))
            })
            .collect();
        g.respond(Response::Allocate(allocation));
        assert_eq!(payments(g), [vec![Green, Colorless]]);
        let spent = player_view(&g.st, B).stack[0].spent_to_cast;
        assert_eq!(spent.colors(), 1);
        assert_eq!(spent.amounts[Green.index()], 1);
        assert_eq!(spent.amounts[Blue.index()], 0);
        let spell = g.st.stack.last().unwrap().id;
        assert_eq!(
            g.st.card_def(spell).mana_cost.as_ref().unwrap().to_text(),
            "{W}{U}"
        );
        assert_eq!(g.st.player(A).mana_pool.amounts[Black.index()], 1);
        g.pass_all();
    }
    assert_eq!(save_json(&s.st), save_json(&copy.st));
}
#[test]
fn cr_106_1_any_color_and_any_type_have_different_scope() {
    for (rule, owner, cast, instant) in [
        (ALL, A, false, true),
        (ALL, B, false, false),
        (CREATURES, A, true, false),
    ] {
        let mut sc = scene(rule, &KIT.replace("W U", "C C"), &[]);
        sc.card(owner, Battlefield, GATE);
        sc.cards(A, Battlefield, &["Forest", "Forest"]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(BOT), cast);
        assert_eq!(s.can_cast("Test Tin Note"), instant);
        if cast {
            s.cast(BOT).pay().pass_all();
            assert_eq!(payments(&s), [vec![Green, Green]]);
        }
    }
}

#[test]
fn cr_601_2g_an_ability_must_have_its_own_spending_permission() {
    let lens = "Name:Test Lens\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ W T | Produced$ U U | SpellDescription$ Text.\nOracle:Text.";
    for (rule, legal) in [(CREATURES, false), (ALL, true)] {
        let mut sc = scene(rule, KIT, &[lens]);
        sc.cards(A, Battlefield, &[GATE, "Forest", "Test Lens"]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(BOT), legal);
        if legal {
            s.cast(BOT)
                .tap("Forest", Green)
                .tap("Test Lens", Blue)
                .pay()
                .pass_all();
            assert_eq!(payments(&s), [vec![Green], vec![Blue, Blue]]);
        }
    }
}
#[test]
fn cr_601_2h_losing_the_source_during_mana_production() {
    let sacrificial=ALL.replace("Oracle:","A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | Amount$ 2 | SpellDescription$ Text.\nOracle:");
    for second in [false, true] {
        let mut sc = scene(&sacrificial, KIT, &[]);
        sc.card(A, Battlefield, GATE);
        if second {
            sc.card(A, Battlefield, GATE);
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(BOT), second);
        if second {
            s.cast(BOT).tap(GATE, Green).pay().pass_all();
            assert_eq!(payments(&s), [vec![Green, Green]]);
        }
    }
}
#[test]
fn cr_106_6_producer_restrictions_and_chosen_color() {
    let desk = "Name:Test Ink Desk\nManaCost:0\nTypes:Artifact\n\
K:ETBReplacement:Other:Tint\nSVar:Tint:DB$ ChooseColor | Defined$ You | SpellDescription$ Text.\n\
A:AB$ Draw | Cost$ 1 T | NumCards$ 1 | ManaRestriction$ ChosenColor | SpellDescription$ Text.\nOracle:Spend only mana of the chosen color to activate this ability.";
    let stone = "Name:Test Ink\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | Amount$ 2 | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
    for (source, can_activate) in [("Test Ink", false), ("Forest", true)] {
        let mut sc = scene(ALL, KIT, &[desk, stone]);
        sc.cards(A, Battlefield, &[GATE, source]);
        sc.card(A, Hand, "Test Ink Desk");
        let mut s = Script::new(sc.build());
        s.cast("Test Ink Desk").pass_all().pick("blue", |_, o| {
            *o == OptionDesc::Color {
                color: card_model::Color::Blue,
            }
        });
        let id = s.find(A, Battlefield, "Test Ink Desk").unwrap();
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id)),
            can_activate
        );
        if can_activate {
            s.activate("Test Ink Desk").pay().pass_all();
            assert_eq!(payments(&s), [vec![Green]]);
        } else {
            assert!(s.can_cast(BOT));
            assert!(!s.can_cast("Test Tin Note"));
            s.cast(BOT).pay().pass_all();
            assert_eq!(payments(&s), [vec![Green, Green]]);
        }
    }
}
#[test]
fn cr_702_51a_only_actual_mana_can_use_conversion() {
    let elf = "Name:Test Leaf\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nOracle:";
    let player = "Name:Test Token Payment\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ You | AddKeyword$ PayLifeInsteadOf:B | Description$ Text.\nOracle:Text.";
    let kit = KIT
        .replace("W U", "U")
        .replace("Oracle:", "K:Convoke\nOracle:");
    let mut sc = scene(ALL, &kit, &[elf, player]);
    sc.cards(A, Battlefield, &[GATE, "Test Leaf", "Test Token Payment"]);
    let s = Script::new(sc.build());
    assert!(!s.can_cast(BOT));
}
#[test]
fn cr_609_4b_all_players_and_later_hybrid_choices() {
    let shared = ALL
        .replace("ValidPlayer$ You | ", "")
        .replace("You may", "Players may");
    let mut sc = scene(&shared, &KIT.replace("W U", "WU"), &[]);
    sc.card(B, Battlefield, GATE);
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(BOT);
    s.pick(
        "blue",
        |_, o| matches!(o,OptionDesc::HybridMana{choice}if choice.units().eq([Blue])),
    );
    s.pay().pass_all();
    assert_eq!(payments(&s), [vec![Green]]);
}
#[test]
fn reject_unsupported_scopes_and_riders_without_a_rule() {
    for bad in [
        ALL.replace("AnyType->AnyColor", "Blue->AnyColor"),
        ALL.replace("You |", "Opponent |"),
        ALL.replace("Description$", "Optional$ True | Description$"),
        CREATURES.replace("Creature.YouCtrl", "Card.Self"),
        CREATURES.replace("ValidSA$ Spell", "ValidSA$ Activated"),
        String::from(
            "Name:Test Plain Lens\nManaCost:0\nTypes:Artifact\nOracle:You may spend mana as though it were mana of any color.",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_118_3c_floating_mana_already_covers_a_mandatory_payment() {
    let bill = "Name:Test Invoice\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 2 | SubAbility$ Bill | SpellDescription$ Text.\n\
    SVar:Bill:DB$ DelayedTrigger | Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ Collect | TriggerDescription$ At the beginning of your next upkeep, pay {U}. If you don't, you lose the game.\n\
    SVar:Collect:DB$ LosesGame | Defined$ You | UnlessCost$ U | UnlessPayer$ You\nOracle:Text.";
    let mut sc = scene(ALL, KIT, &[bill]);
    sc.cards(A, Battlefield, &[GATE, "Forest"]);
    sc.card(A, Hand, "Test Invoice");
    let mut s = Script::new(sc.build());
    s.cast("Test Invoice").pass_all();
    for _ in 0..90 {
        if s.st.turn.step == Step::Upkeep && s.st.turn.active == A {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.stack.len(), 1);
    s.tap("Forest", Green).pass_all();
    assert_eq!(s.kind(), engine_core::ChoiceKind::Priority);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
    assert!(s.st.result.is_none());
}

#[test]
fn cr_106_1_changing_the_spells_color_preserves_actual_mana() {
    let all=ALL.replace("S:Mode$ ManaConvert","S:Mode$ Continuous | Affected$ Card | SetColor$ Colorless | AffectedZone$ All | Description$ Text.\nS:Mode$ ManaConvert");
    let mut sc = scene(&all, KIT, &[]);
    let source = sc.card(A, Battlefield, GATE);
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("spells, and cards that aren't on the battlefield are colorless"),
        "{text}"
    );
    s.cast("Test Tin Note").pay();
    let spell = s.st.stack.last().unwrap().id;
    assert!(engine_core::layers::chars(&s.st, spell).colors.is_empty());
    assert_eq!(payments(&s), [vec![Green, Green]]);
    s.pass_all();
}

// D-1536. See docs/rules-notes/d1536-planeswalker-spending.md.
const WALKERS: &str = "Name:Test Copper Mirror\nManaCost:1\nTypes:Enchantment\n\
S:Mode$ ManaConvert | ValidPlayer$ You | ValidCard$ Planeswalker.YouCtrl | ValidSA$ Spell | ManaConversion$ AnyType->AnyColor | Description$ Text.\nOracle:Text.";
const SAGE: &str = "Test Copper Sage";
const WALKER: &str = "Name:Test Copper Sage\nManaCost:W U\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\n\
A:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn planeswalker_spells_keep_the_actual_types_and_their_own_controller() {
    for controller in [A, B] {
        let mut sc = scene(WALKERS, KIT, &[WALKER]);
        sc.card(A, Hand, SAGE);
        let source = sc.card(controller, Battlefield, GATE);
        sc.cards(A, Battlefield, &["Forest", "Test Tin Coin"]);
        let mut s = Script::new(sc.build());
        assert!(
            card_model::describe::rules_text(s.st.card_def(source))
                .join(" ")
                .contains("any color to cast planeswalker spells")
        );
        assert!(!s.can_cast(BOT));
        assert!(!s.can_cast("Test Tin Note"));
        assert_eq!(s.can_cast(SAGE), controller == A);
        if controller == A {
            s.cast(SAGE).tap("Forest", Green);
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut replay] {
                g.tap("Test Tin Coin", Colorless).pay().pass_all();
                assert_eq!(payments(g), [vec![Green, Colorless]]);
                assert!(g.find(A, Battlefield, SAGE).is_some());
            }
            assert_eq!(save_json(&s.st), save_json(&replay.st));
        }
    }
}

#[test]
fn planeswalker_color_permission_covers_neither_filters_nor_colorless() {
    let lens = "Name:Test Copper Lens\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ W T | Produced$ U U | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(WALKERS, KIT, &[WALKER, lens]);
    sc.card(A, Hand, SAGE);
    sc.cards(A, Battlefield, &[GATE, "Forest", "Test Copper Lens"]);
    assert!(!Script::new(sc.build()).can_cast(SAGE));
    let cost = WALKER.replace("W U", "W C");
    for (second, legal) in [("Forest", false), ("Test Tin Coin", true)] {
        let mut sc = scene(WALKERS, KIT, &[&cost]);
        sc.card(A, Hand, SAGE);
        sc.cards(A, Battlefield, &[GATE, "Forest", second]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast(SAGE), legal);
        if legal {
            s.cast(SAGE).pay().pass_all();
            assert!(s.find(A, Battlefield, SAGE).is_some());
        }
    }
}

#[test]
fn altered_planeswalker_permissions_need_separate_rules() {
    for (old, new) in [
        ("AnyType->AnyColor", "AnyType->AnyType"),
        ("Planeswalker.YouCtrl", "Planeswalker"),
        ("ValidPlayer$ You | ", ""),
        ("ValidSA$ Spell", "ValidSA$ Activated"),
        ("ValidSA$ Spell", "ValidSA$ Spell,Activated"),
    ] {
        assert!(
            !forge_test_blockers(&WALKERS.replace(old, new)).is_empty(),
            "{old}"
        );
    }
}
