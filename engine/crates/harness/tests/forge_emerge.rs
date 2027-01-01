//! D-2158. Emerge keeps one specific sacrifice reserved through payment.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Rock Dweller";
const SPELL: &str = "Name:Test Rock Dweller\nManaCost:8\nTypes:Creature Elemental\nPT:4/5\nK:Emerge:3 R:Artifact\nOracle:Emerge from artifact {3}{R}";
const GEM: &str = "Test Ruby";
const STONE: &str = "Name:Test Ruby\nManaCost:3\nTypes:Artifact\nOracle:";
const RAT: &str = "Name:Test Coal Rat\nManaCost:3\nTypes:Creature Rat\nPT:2/2\nOracle:";
const ANCHOR: &str = "Name:Test Anchor\nManaCost:6\nTypes:Artifact\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\nOracle:Text.";
const TAX: &str = "Name:Test Burn Toll\nManaCost:1\nTypes:Enchantment\nS:Mode$ RaiseCost | Type$ Spell | Activator$ Opponent | Amount$ 1 | Description$ Text.\nOracle:Text.";
const FLOOR: &str = "Name:Test Fixed Toll\nManaCost:3\nTypes:Enchantment\nS:Mode$ SetCost | Type$ Spell | ValidCard$ Card | IsPresent$ Card.Self+untapped | RaiseTo$ True | Amount$ 2 | Description$ Text.\nOracle:Text.";
fn setup(spell: &str, gem: &str, things: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell, gem, RAT, ANCHOR, TAX, FLOOR], &[]),
        2158,
    );
    sc.turn(A, Step::PrecombatMain);
    for player in [A, B] {
        sc.library(player, "Island", 7);
    }
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, things);
    sc
}
fn choose(s: &mut Script, name: &str) {
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.pick(
        "sacrifice",
        |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==name),
    );
}
#[test]
fn cr_702_119c_reserve_a_permanent_allow_its_tap_and_reject_a_second_sacrifice() {
    for tap in [true, false] {
        let pay = if tap { "T" } else { "Sac<1/CARDNAME>" };
        let gem = STONE.replace(
            "Oracle:",
            &format!("A:AB$ Mana | Cost$ {pay} | Produced$ R | SpellDescription$ Text.\nOracle:"),
        );
        let mut s = Script::new(setup(SPELL, &gem, &[GEM, "Test Anchor", "Test Coal Rat"]).build());
        assert!(!s.can_cast(NAME));
        assert_eq!(s.can_cast_with(NAME), tap);
        if tap {
            let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
            assert!(text.contains("Emerge from artifact {3}{R}"), "{text}");
            s.cast_with(NAME);
            assert_eq!(s.options().len(), 1);
            let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
            for game in [&mut s, &mut saved] {
                choose(game, GEM);
                assert_eq!(game.kind(), ChoiceKind::PayMana);
                assert!(game.find(A, Battlefield, GEM).is_some());
                game.pay();
                let spell = game.st.stack[0].id;
                assert_eq!(chars(&game.st, spell).mana_value(), 8);
                assert!(game.find(A, Graveyard, GEM).is_some());
                game.pass_all();
                assert!(game.find(A, Battlefield, NAME).is_some());
                game.st.check_invariants().unwrap();
            }
            assert_eq!(s.st.state_hash(), saved.st.state_hash());
        }
    }
}
#[test]
fn cr_601_2f_only_generic_mana_including_taxes_reduces_then_apply_floor() {
    for (cost, basic, rule, legal) in [
        ("3", "Mountain", "Test Burn Toll", false),
        ("4", "Mountain", "Test Burn Toll", true),
        ("8 R", "Forest", "Test Burn Toll", false),
        ("7", "Mountain", "Test Fixed Toll", false),
    ] {
        let mut sc = setup(
            SPELL,
            &STONE.replace("ManaCost:3", &format!("ManaCost:{cost}")),
            &[GEM, basic],
        );
        sc.card(B, Battlefield, rule);
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast_with(NAME), legal, "{cost} {rule}");
        if legal {
            s.cast_with(NAME);
            choose(&mut s, GEM);
            s.pay().pass_all();
            assert!(s.find(A, Battlefield, NAME).is_some());
        }
    }
}
#[test]
fn cr_702_119a_ordinary_emerge_selects_a_creature_and_never_grants_flash() {
    let spell = SPELL.replace(":Artifact", "").replace(" from artifact", "");
    let mut sc = setup(&spell, STONE, &["Mountain", GEM, "Test Coal Rat"]);
    sc.card(B, Battlefield, "Test Coal Rat");
    let mut s = Script::new(sc.build());
    s.cast_with(NAME);
    assert_eq!(s.options().len(), 1);
    choose(&mut s, "Test Coal Rat");
    s.pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Coal Rat").is_some());
    assert!(s.find(A, Battlefield, GEM).is_some());
    let mut sc = setup(&spell, STONE, &["Mountain", "Test Coal Rat"]);
    sc.turn(B, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.pass();
    assert!(!s.can_cast_with(NAME));
}
#[test]
fn zero_value_still_requires_a_sacrifice_but_regular_casting_does_not() {
    for alternative in [true, false] {
        let mut sc = setup(SPELL, &STONE.replace("ManaCost:3", "ManaCost:0"), &[GEM]);
        sc.cards(A, Battlefield, &["Mountain"; 8]);
        let mut s = Script::new(sc.build());
        assert!(s.can_cast(NAME) && s.can_cast_with(NAME));
        if alternative {
            s.cast_with(NAME);
            choose(&mut s, GEM);
        } else {
            s.cast(NAME);
        }
        s.pay().pass_all();
        assert_eq!(s.find(A, Graveyard, GEM).is_some(), alternative);
        assert!(s.find(A, Battlefield, NAME).is_some());
    }
}
#[test]
fn reject_mismatched_prices_other_qualities_and_competing_sacrifices() {
    for bad in [
        SPELL.replace(":Artifact", ":Land"),
        SPELL.replace("3 R:", "2 R:"),
        SPELL.replace(" from artifact", ""),
        SPELL.replace("K:Emerge", "K:Offering:Artifact\nK:Emerge"),
        SPELL.replace("Types:Creature Elemental\nPT:4/5", "Types:Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
