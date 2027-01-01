//! D-1436. See docs/rules-notes/d1436-land-production-cap.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    mana::ManaType::{Colorless, Green, Red},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CAP: &str = "Name:Test Ivory Cloud\nManaCost:3\nTypes:Enchantment\n\
R:Event$ ProduceMana | ActiveZones$ Battlefield | ValidCard$ Land | ManaAmount$ GE2 | ReplaceWith$ Fade | Description$ Text.\n\
SVar:Fade:DB$ ReplaceMana | ReplaceMana$ C\nOracle:Text.";
const TWIN: &str = "Name:Test Ivory Gorge\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ G | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const COLORS: &str = "Name:Test Ivory Meadow\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ Combo R G | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TIME: &str = "Name:Test Ivory Mirrors\nManaCost:2\nTypes:Artifact\nR:Event$ ProduceMana | ActiveZones$ Battlefield | ValidActivator$ You | ValidCard$ Permanent | ReplaceWith$ Again | Description$ Text.\nSVar:Again:DB$ ReplaceMana | ReplaceAmount$ 2\nOracle:Text.";
const MORE: &str = "Name:Test Ivory Echo\nManaCost:1\nTypes:Artifact\nT:Mode$ TapsForMana | ValidCard$ Land | Activator$ You | Produced$ C | Execute$ Add | TriggerZones$ Battlefield | Static$ True | TriggerDescription$ Text.\nSVar:Add:DB$ Mana | Produced$ C | Amount$ 1\nOracle:Text.";
const REFLECT: &str = "Name:Test Ivory Metal\nManaCost:1\nTypes:Artifact\nA:AB$ ManaReflected | Cost$ T | ColorOrType$ Type | Valid$ Land.YouCtrl | ReflectProperty$ Produce | SpellDescription$ Text.\nOracle:Text.";
fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![CAP, TWIN, COLORS, TIME, REFLECT];
    cards.extend(extra);
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&cards, &[]),
        1436,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(B, Battlefield, "Test Ivory Cloud");
    sc
}
fn spell(price: &str) -> String {
    format!("Name:Test Ivory Tower\nManaCost:{price}\nTypes:Artifact\nOracle:")
}
#[test]
fn only_a_land_tapped_for_at_least_two_has_its_whole_output_replaced() {
    let stone = TWIN
        .replace("Ivory Gorge", "Ivory Orb")
        .replace("no cost", "1")
        .replace("Types:Land", "Types:Artifact");
    let ritual = TWIN
        .replace("Ivory Gorge", "Ivory Gate")
        .replace("Cost$ T", "Cost$ Sac<1/CARDNAME>");
    let mut sc = scene(&[&stone, &ritual]);
    sc.cards(
        A,
        Battlefield,
        &[
            "Forest",
            "Test Ivory Gorge",
            "Test Ivory Orb",
            "Test Ivory Gate",
        ],
    );
    let mut s = Script::new(sc.build());
    let id = s.find(B, Battlefield, "Test Ivory Cloud").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("land is tapped for two or more mana") && text.contains("{C}"),
        "{text}"
    );
    s.tap("Test Ivory Gorge", Green)
        .tap("Forest", Green)
        .tap("Test Ivory Orb", Green)
        .tap("Test Ivory Gate", Green);
    assert_eq!(s.st.player(A).mana_pool.amounts[Colorless.index()], 1);
    assert_eq!(s.st.player(A).mana_pool.amounts[Green.index()], 5);
}
#[test]
fn reflected_types_triggers_and_payment_see_the_final_production() {
    let want = spell("C C U U");
    let no = spell("R").replace("Ivory Tower", "Ivory Rose");
    let red = MORE
        .replace("Ivory Echo", "Ivory Chime")
        .replace("Produced$ C", "Produced$ R");
    let blue = MORE
        .replace("Ivory Echo", "Ivory Sea")
        .replace("ManaCost:1", "ManaCost:no cost")
        .replace("Types:Artifact", "Types:Land")
        .replace("Produced$ C | Execute$", "Execute$")
        .replace("Produced$ C | Amount$ 1", "Produced$ U | Amount$ 2");
    let mut sc = scene(&[MORE, &red, &blue, &want, &no]);
    sc.cards(
        A,
        Battlefield,
        &[
            "Test Ivory Echo",
            "Test Ivory Sea",
            "Test Ivory Chime",
            "Test Ivory Meadow",
            "Test Ivory Metal",
        ],
    );
    sc.cards(A, Hand, &["Test Ivory Tower", "Test Ivory Rose"]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Ivory Rose"));
    let reflected = s.find(A, Battlefield, "Test Ivory Metal").unwrap();
    assert!(s.has(
        |_, o| matches!(o,OptionDesc::TapForMana{source,mana:Colorless,..}if *source==reflected)
    ));
    assert!(!s.has(
        |_, o| matches!(o,OptionDesc::TapForMana{source,mana:Green|Red,..}if *source==reflected)
    ));
    s.cast("Test Ivory Tower").tap("Test Ivory Meadow", Red);
    assert_eq!(s.kind(), ChoiceKind::ChooseColor);
    s.pick("green", |_, o| *o == OptionDesc::Mana { mana: Green })
        .pass_all();
    assert!(s.st.player(A).mana_pool.is_empty());
    assert!(s.find(A, Battlefield, "Test Ivory Tower").is_some());
}
#[test]
fn sacrificed_land_uses_last_characteristics_and_keeps_its_spending_restriction() {
    let land = TWIN
        .replace("Ivory Gorge", "Ivory Pit")
        .replace("Cost$ T", "Cost$ T Sac<1/CARDNAME>")
        .replace("Amount$ 2", "Amount$ 2 | RestrictValid$ Spell.Artifact");
    let non = "Name:Test Ivory Moon\nManaCost:1\nTypes:Enchantment\nOracle:";
    let mut sc = scene(&[&land, non, &spell("C")]);
    sc.card(A, Battlefield, "Test Ivory Pit");
    sc.cards(A, Hand, &["Test Ivory Moon", "Test Ivory Tower"]);
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Ivory Moon"));
    assert!(s.can_cast("Test Ivory Tower"));
    s.tap("Test Ivory Pit", Green);
    assert!(s.find(A, Graveyard, "Test Ivory Pit").is_some());
    let r = &s.st.player(A).restricted_mana[0];
    assert_eq!((r.mana, r.amount), (Colorless, 1));
    assert!(!s.can_cast("Test Ivory Moon"));
    s.cast("Test Ivory Tower").pay().pass_all();
    assert!(s.st.player(A).restricted_mana.is_empty());
}
#[test]
fn replacement_order_is_a_real_choice_with_priority_and_is_saved() {
    for cap_first in [false, true] {
        let mut sc = scene(&[]);
        sc.cards(A, Battlefield, &["Test Ivory Mirrors", "Test Ivory Gorge"]);
        let mut s = Script::new(sc.build());
        let cap = s.find(B, Battlefield, "Test Ivory Cloud").unwrap();
        s.tap("Test Ivory Gorge", Green);
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseReplacement, A));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick(
                "first",
                |_, o| matches!(o,OptionDesc::Replacement{source,..} if (*source==cap)==cap_first),
            );
            assert_eq!(
                g.st.player(A).mana_pool.amounts[Colorless.index()],
                if cap_first { 2 } else { 1 }
            );
            assert_eq!(g.st.player(A).mana_pool.amounts[Green.index()], 0);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn recalculate_after_multiplication_and_keep_only_payable_orders() {
    for (name, mirrors, caps, price, possible) in [
        ("Forest", 1, 1, "C", true),
        ("Forest", 1, 1, "G", false),
        ("Forest", 1, 1, "C C", false),
        ("Forest", 2, 1, "C C", true),
        ("Test Ivory Gorge", 1, 1, "C C", true),
        ("Test Ivory Gorge", 1, 2, "C C", false),
        ("Test Ivory Gorge", 2, 2, "C C", true),
        ("Test Ivory Gorge", 2, 2, "C C C", false),
    ] {
        let mut sc = scene(&[&spell(price)]);
        sc.card(A, Battlefield, name);
        for _ in 0..mirrors {
            sc.card(A, Battlefield, "Test Ivory Mirrors");
        }
        for _ in 1..caps {
            sc.card(A, Battlefield, "Test Ivory Cloud");
        }
        sc.card(A, Hand, "Test Ivory Tower");
        let mut s = Script::new(sc.build());
        assert_eq!(
            s.can_cast("Test Ivory Tower"),
            possible,
            "{name} {mirrors} {caps} {price}"
        );
        if possible {
            s.cast("Test Ivory Tower").tap(name, Green);
            while s.kind() == ChoiceKind::ChooseReplacement {
                s.respond(Response::Pick(vec![0]));
            }
            s.pay().pass_all();
            assert!(s.find(A, Battlefield, "Test Ivory Tower").is_some());
        }
    }
}
#[test]
fn reject_other_types_quantities_and_actors() {
    for bad in [
        CAP.replace("ManaAmount$ GE2", "ManaAmount$ GE3"),
        CAP.replace("ValidCard$ Land", "ValidCard$ Permanent"),
        CAP.replace("ReplaceMana$ C", "ReplaceMana$ G"),
        CAP.replace("ReplaceMana$ C", "ReplaceMana$ C | ReplaceAmount$ 2"),
        CAP.replace("ValidCard$ Land", "ValidCard$ Land | ValidActivator$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn paying_the_mana_ability_can_remove_the_only_replacement() {
    let cap = CAP
        .replace("Ivory Cloud", "Ivory Moon")
        .replace("Types:Enchantment", "Types:Creature Wolf\nPT:2/2");
    let land = TWIN
        .replace("Ivory Gorge", "Ivory Bank")
        .replace("Cost$ T", "Cost$ T Sac<1/Creature>");
    let other = "Name:Test Ivory Wolf\nManaCost:1\nTypes:Creature Wolf\nPT:2/2\nOracle:";
    let no = spell("C").replace("Ivory Tower", "Ivory Gem");
    for alternate in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[&cap, &land, other, &no, &spell("G G")], &[]),
            1436,
        );
        sc.turn(A, Step::PrecombatMain);
        let source = sc.card(A, Battlefield, "Test Ivory Moon");
        sc.card(A, Battlefield, "Test Ivory Bank");
        if alternate {
            sc.card(A, Battlefield, "Test Ivory Wolf");
        }
        sc.cards(A, Hand, &["Test Ivory Tower", "Test Ivory Gem"]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Ivory Gem"), alternate);
        s.cast("Test Ivory Tower").tap("Test Ivory Bank", Green);
        assert_eq!(s.options(), [OptionDesc::Card { card: source }]);
        s.respond(Response::Pick(vec![0])).pass_all();
        assert!(s.find(A, Battlefield, "Test Ivory Tower").is_some());
    }
}

// D-1533. Potential production is per land and includes a reflection
// walk rooted at that land. Whether the ability is payable is irrelevant.
const GORGESPELL: &str = "Name:Test Ivory Warden\nManaCost:3 R R\nTypes:Creature Dragon\nPT:4/4\n\
 S:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ X | EffectZone$ All | Description$ Text.\n\
 SVar:X:Count$Valid Land.OppCtrl+canProduceManaColor Colorless\nOracle:This spell costs {1} less to cast for each land your opponents control that could produce {C}.";
const WELL: &str = "Name:Test Ivory Well\nManaCost:no cost\nTypes:Land\n\
 A:AB$ Mana | Cost$ T | Produced$ C | Amount$ 2 | SpellDescription$ Text.\n\
 A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\nOracle:Text.";
const HILL: &str = "Name:Test Ivory Hill\nManaCost:no cost\nTypes:Land\n\
 A:AB$ Mana | Cost$ T | Produced$ Any | SpellDescription$ Text.\nOracle:Text.";
fn gorge(discount: &str) -> Scenario {
    let pool = REFLECT
        .replace("Ivory Metal", "Ivory Glass")
        .replace("ManaCost:1", "ManaCost:no cost")
        .replace("Types:Artifact", "Types:Land");
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[discount, WELL, HILL, &pool, CAP, TWIN, REFLECT], &[]),
        1533,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Ivory Warden");
    sc
}
#[test]
fn cr_106_7_count_each_land_once_including_tapped_lands_and_distinct_reflectors() {
    let c = PlayerId(2);
    for (well, reflect, paid) in [
        (false, false, 5),
        (false, true, 5),
        (true, false, 4),
        (true, true, 2),
    ] {
        let mut sc = gorge(GORGESPELL);
        // These sources cannot supply a discount: own land, opposing
        // artifact, a land for every color, and unseeded reflection.
        sc.cards(
            A,
            Battlefield,
            &["Mountain", "Mountain", "Forest", "Forest", "Forest"],
        );
        let own = sc.card(A, Battlefield, "Test Ivory Well");
        sc.tapped(own);
        sc.cards(B, Battlefield, &["Test Ivory Metal", "Test Ivory Hill"]);
        sc.cards(c, Battlefield, &["Test Ivory Glass", "Test Ivory Glass"]);
        if well {
            let id = sc.card(B, Battlefield, "Test Ivory Well");
            sc.tapped(id);
        }
        if reflect {
            sc.cards(B, Battlefield, &["Test Ivory Glass", "Test Ivory Glass"]);
        }
        let mut s = Script::new(sc.build());
        let spell = s.find(A, Hand, "Test Ivory Warden").unwrap();
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("for each land your opponents control that could produce {C}"),
            "{text}"
        );
        s.cast("Test Ivory Warden").pay();
        assert_eq!(
            s.count(|e| matches!(e,engine_core::Event::ManaPaid{amount,..} if *amount==paid)),
            1,
            "{well} {reflect}"
        );
    }
}
#[test]
fn cr_601_2f_use_the_actual_land_output_after_replacement_and_keep_colored_costs() {
    for (cap, red, can_cast) in [
        (false, true, false),
        (true, true, true),
        (true, false, false),
    ] {
        let mut sc = gorge(GORGESPELL);
        sc.cards(
            A,
            Battlefield,
            &[
                "Mountain",
                if red { "Mountain" } else { "Forest" },
                "Forest",
                "Forest",
            ],
        );
        sc.card(B, Battlefield, "Test Ivory Gorge");
        if cap {
            sc.card(A, Battlefield, "Test Ivory Cloud");
        }
        let mut s = Script::new(sc.build());
        let card = s.find(A, Hand, "Test Ivory Warden").unwrap();
        assert_eq!(s.has(|_, o| *o == OptionDesc::CastSpell { card }), can_cast);
        if can_cast {
            s.cast("Test Ivory Warden").pay().pass_all();
            assert!(s.find(A, Battlefield, "Test Ivory Warden").is_some());
        }
    }
}
#[test]
fn cr_106_1b_colored_type_includes_an_intrinsic_land_and_any_color() {
    let spell = GORGESPELL.replace("Colorless", "Green");
    let mut sc = gorge(&spell);
    sc.cards(A, Battlefield, &["Mountain", "Mountain", "Forest"]);
    sc.cards(
        B,
        Battlefield,
        &["Forest", "Test Ivory Hill", "Test Ivory Well"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Ivory Warden").pay();
    assert_eq!(
        s.count(|e| matches!(e, engine_core::Event::ManaPaid { amount: 3, .. })),
        1
    );
    for (a, b) in [
        ("Colorless", "Any"),
        ("Colorless", "Colorless+tapped"),
        ("Land.OppCtrl", "Artifact.OppCtrl"),
        ("OppCtrl", "YouCtrl"),
    ] {
        assert!(
            !forge_test_blockers(&GORGESPELL.replace(a, b)).is_empty(),
            "{b}"
        );
    }
}
