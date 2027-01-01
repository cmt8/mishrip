//! D-2701. CR 118.8, 601.2f–h. See docs/rules-notes/d2701-half-sacrifice-cost.md.
use engine_core::{
    ChoiceKind, DecisionVersion, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    mana::ManaType::Green,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Canyon Spire";
const PRICE: &str = "Name:Test Canyon Spire\nManaCost:G\nTypes:Enchantment\n\
 S:Mode$ RaiseCost | ValidCard$ Card.Self | Activator$ You | Type$ Spell | Cost$ Sac<X/Land/land(s)> | EffectZone$ All | Description$ Text.\n\
 SVar:X:Count$Valid Land.YouCtrl/HalfUp\nOracle:Text.";
const PUDDLE: &str = "Name:Test Canyon Puddle\nManaCost:no cost\nTypes:Land\n\
 A:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const CLIFF: &str = "Name:Test Frozen Cliff\nManaCost:no cost\nTypes:Land\n\
 S:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.\nOracle:Text.";
const COUPON: &str = "Name:Test Canyon Pass\nManaCost:0\nTypes:Instant\n\
 A:SP$ Draw | NumCards$ 1 | SubAbility$ DBPlay | SpellDescription$ Text.\n\
 SVar:DBPlay:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\nOracle:Text.";

fn setup(lands: &[&str], version: DecisionVersion) -> Scenario {
    let mut config = GameConfig::commander(2);
    config.decision_version = version;
    let mut sc = Scenario::new(
        config,
        forge_test_catalog(&[PRICE, PUDDLE, CLIFF, COUPON], &[]),
        2701,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc.cards(A, Battlefield, lands);
    sc.card(B, Battlefield, "Forest");
    sc
}

fn sacrifice(s: &mut Script, available: usize, needed: usize) {
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.options().len(), available);
    assert_eq!(
        s.decision().prim,
        Primitive::PickN {
            min: needed,
            max: needed
        }
    );
    s.respond(Response::Pick((0..needed).collect()))
        .keep_graveyard_order()
        .pass_all();
    assert!(s.find(A, Battlefield, NAME).is_some());
    assert!(s.find(B, Battlefield, "Forest").is_some());
}

#[test]
fn round_up_from_the_live_group_including_tapped_lands() {
    for n in 1usize..=5 {
        let mut s = Script::new(setup(&vec!["Forest"; n], DecisionVersion::CURRENT).build());
        s.cast(NAME).pay();
        sacrifice(&mut s, n, n.div_ceil(2));
        assert_eq!(s.st.zones.battlefield.len(), n / 2 + 2);
    }
}

#[test]
fn sacrificing_for_mana_does_not_reduce_the_price_even_after_a_reload() {
    for version in [
        DecisionVersion::V1,
        DecisionVersion::V2,
        DecisionVersion::V3,
    ] {
        let mut s =
            Script::new(setup(&["Island", "Island", "Test Canyon Puddle"], version).build());
        s.cast(NAME);
        assert_eq!(s.kind(), ChoiceKind::PayMana);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.tap("Test Canyon Puddle", Green).pay();
            assert!(g.find(A, Graveyard, "Test Canyon Puddle").is_some());
            sacrifice(g, 2, 2);
            assert!(g.find(A, Battlefield, "Island").is_none());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn restricted_lands_count_but_cannot_pay_and_mana_must_leave_two_candidates() {
    let make = |other| {
        Script::new(
            setup(
                &["Test Frozen Cliff", "Test Canyon Puddle", other],
                DecisionVersion::CURRENT,
            )
            .build(),
        )
    };
    assert!(!make("Island").can_cast(NAME));
    let mut s = make("Forest");
    s.cast(NAME);
    assert!(!s.has(|g,o|matches!(o,OptionDesc::TapForMana{source,..} if g.name(*source)=="Test Canyon Puddle")));
    s.pay();
    sacrifice(&mut s, 2, 2);
    assert!(s.find(A, Battlefield, "Test Frozen Cliff").is_some());
}

#[test]
fn skipping_the_mana_cost_keeps_nonzero_sacrifices() {
    for n in 0usize..=2 {
        let mut sc = setup(&vec!["Island"; n], DecisionVersion::CURRENT);
        sc.card(A, Hand, "Test Canyon Pass");
        let mut s = Script::new(sc.build());
        s.cast("Test Canyon Pass").pay().pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        s.pick("cast", |_, o| matches!(o, OptionDesc::Card { .. }))
            .pay();
        if n == 0 {
            s.pass_all();
            assert!(s.find(A, Battlefield, NAME).is_some());
        } else {
            sacrifice(&mut s, n, 1);
        }
    }
}

#[test]
fn different_groups_rounding_or_cost_conditions_block() {
    for (a, b) in [
        ("HalfUp", "HalfDown"),
        ("Land.YouCtrl", "Artifact.YouCtrl"),
        ("land(s)", "creature(s)"),
        ("Card.Self", "Land.YouCtrl"),
        ("Activator$ You", "Activator$ Opponent"),
        ("Spell", "Ability"),
        ("EffectZone$ All", "EffectZone$ Battlefield"),
        ("EffectZone$ All", "EffectZone$ All | Mystery$ True"),
        ("ManaCost:G", "ManaCost:X G"),
        ("Types:Enchantment", "Types:Instant"),
        ("Oracle:Text.", "K:Kicker:1\nOracle:Text."),
    ] {
        let card = PRICE.replace(a, b);
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
