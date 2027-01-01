//! D-322. Invented games. See docs/rules-notes/d322-top-library-life.md.
use engine_core::testing::Scenario;
use engine_core::zones::Zone::{Battlefield, Hand, Library};
use engine_core::{GameConfig, OptionDesc, PlayerId, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const ALT: &str = "Name:Test Crown Engine\nManaCost:4\nTypes:Artifact\n\
    S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.\n\
    S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayPlay$ True | MayPlayAltManaCost$ PayLife<ConvertedManaCost> | Description$ Text.\nOracle:Text.";
const SPELL: &str = "Name:Test Crown Call\nManaCost:2 R\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Crown Lock\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ CantLoseLife | ValidPlayer$ Opponent | Description$ Text.\nOracle:Text.";
const BODY: &str =
    "Name:Test Crown Giant\nManaCost:4 G\nTypes:Creature Giant\nPT:3/3\nOracle:Text.";
const DISCOUNT: &str = "Name:Test Crown Discount\nManaCost:0\nTypes:Enchantment\n\
    S:Mode$ ReduceCost | Type$ Spell | ValidCard$ Creature | Activator$ You | Amount$ 2\nOracle:Text.";

fn setup(cards: &[&str]) -> Scenario {
    let mut cat = vec![ALT, LOCK, DISCOUNT];
    cat.extend_from_slice(cards);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&cat, &[]), 322);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Crown Engine");
    sc
}

#[test]
fn cr_401_5_the_next_card_is_private_until_the_top_spell_is_cast() {
    let mut sc = setup(&[SPELL]);
    sc.cards(A, Battlefield, &["Mountain", "Mountain", "Mountain"]);
    let card = sc.card(A, Library, "Test Crown Call");
    let mut s = Script::new(sc.build());
    let top = |s: &Script, p| {
        player_view(&s.st, p).players[0]
            .library_top
            .as_ref()
            .map(|c| c.id)
    };
    assert_eq!(top(&s, A), Some(card));
    assert_eq!(top(&s, B), None);
    assert!(!s.can_cast("Test Crown Call"));
    s.cast_with("Test Crown Call");
    assert_eq!(top(&s, A), None);
    assert_eq!(top(&s, B), None);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.target_player(B).pay();
    assert_eq!(s.st.player(A).life, 37);
    assert_ne!(top(&s, A), Some(card));
    assert!(top(&s, A).is_some());
    assert_eq!(top(&s, B), None);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 39);
}

#[test]
fn cr_118_9a_only_one_cost_per_permission_and_none_from_hand() {
    let free=SPELL.replace("Oracle:Text.","S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | Description$ Text.\nOracle:Text.");
    let regular = ALT
        .replace("Test Crown Engine", "Test Crown Gate")
        .replace(" | MayPlayAltManaCost$ PayLife<ConvertedManaCost>", "");
    for other in [false, true] {
        let mut sc = setup(&[&free, &regular]);
        let source = sc.card(A, Hand, "Test Crown Engine");
        if other {
            sc.card(A, Battlefield, "Test Crown Gate");
        }
        sc.card(A, Battlefield, "Test Crown Engine");
        let spell = sc.card(A, Library, "Test Crown Call");
        let s = Script::new(sc.build());
        let options = |id| {
            s.options()
                .iter()
                .filter(|o| matches!(o,OptionDesc::CastWith{card,..}if *card==id))
                .count()
        };
        assert_eq!(options(source), 0);
        assert_eq!(options(spell), if other { 2 } else { 1 });
    }
}

#[test]
fn cr_118_9d_discounts_do_not_reduce_life_and_kicker_still_costs_mana() {
    let kicked=BODY.replace("Oracle:Text.","K:Kicker:U\nK:etbCounter:P1P1:2:CheckSVar$ Paid:Text.\nSVar:Paid:Count$Kicked.1.0\nOracle:Text.");
    let mut sc = setup(&[&kicked]);
    sc.cards(A, Battlefield, &["Test Crown Discount", "Island"]);
    sc.card(A, Library, "Test Crown Giant");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Crown Giant")
        .pick("pay kicker", |_, o| matches!(o, OptionDesc::PayCost { .. }))
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).life, 35);
    let id = s.find(A, Battlefield, "Test Crown Giant").unwrap();
    assert_eq!(s.st.object(id).spent_to_cast.total(), 1);
    assert_eq!(
        s.st.object(id)
            .counters_of(card_model::CounterKind::PlusOne),
        2
    );
}

#[test]
fn cr_107_3b_x_is_zero_and_absent_cost_also_uses_zero() {
    for (mana, paid) in [("X G", 1), ("no cost", 0), ("2 RG", 3)] {
        let mut body = BODY.replace("4 G", mana);
        if mana == "no cost" {
            body = body.replace("Oracle:Text.", "K:Suspend:2:G\nOracle:Text.");
        }
        let mut sc = setup(&[&body]);
        sc.card(A, Library, "Test Crown Giant");
        let mut s = Script::new(sc.build());
        s.cast_with("Test Crown Giant").pay().pass_all();
        assert_eq!(s.st.player(A).life, 40 - paid);
        let id = s.find(A, Battlefield, "Test Crown Giant").unwrap();
        assert!(s.st.object(id).spent_to_cast.is_empty());
    }
}

#[test]
fn cr_119_4_check_life_and_life_payment_prohibition() {
    for (life, lock, available) in [(4, false, false), (5, false, true), (6, true, false)] {
        let mut sc = setup(&[BODY]);
        sc.life(A, life);
        if lock {
            sc.card(B, Battlefield, "Test Crown Lock");
        }
        sc.card(A, Library, "Test Crown Giant");
        let s = Script::new(sc.build());
        assert_eq!(s.can_cast_with("Test Crown Giant"), available);
    }
}

#[test]
fn cr_712_8c_only_the_selected_face_sets_the_cost_and_a_land_uses_the_land_play() {
    for land in [false, true] {
        let back = if land {
            "Name:Test Crown Lake\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.\nOracle:Text."
        } else {
            BODY
        };
        let modal = SPELL.replace(
            "Oracle:Text.",
            &format!("AlternateMode:Modal\nOracle:Text.\n\nALTERNATE\n\n{back}"),
        );
        let mut sc = setup(&[&modal]);
        sc.card(A, Library, "Test Crown Call");
        let mut s = Script::new(sc.build());
        assert!(s.can_cast_with("Test Crown Call"));
        if land {
            s.play_face("Test Crown Lake");
            assert_eq!(s.st.player(A).life, 40);
            assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
        } else {
            s.cast_with("Test Crown Giant").pay().pass_all();
            assert_eq!(s.st.player(A).life, 35);
        }
    }
}

#[test]
fn refuse_other_zones_costs_limits_and_missing_visibility() {
    for bad in [
        ALT.replace("PayLife<ConvertedManaCost>", "PayLife<1>"),
        ALT.replace("MayPlay$ True", "MayPlay$ False"),
        ALT.replace("MayPlay$ True", "MayPlay$ True | MayPlayLimit$ 1"),
        ALT.replace("MayLookAt$ You", "MayLookAt$ Player"),
        ALT.replace("Card.TopLibrary+YouCtrl", "Creature.TopLibrary+YouCtrl"),
        ALT.replace("AffectedZone$ Library", "AffectedZone$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
