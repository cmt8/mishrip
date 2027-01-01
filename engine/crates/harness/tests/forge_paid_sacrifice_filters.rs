//! D-1593. CR 601.2h, 602.2b, 608.2h, 700.9 and 707.10 (2026-11-06).
//! Invented scripts. See docs/rules-notes/d1593-sacrifice-tests.md.
use card_model::CounterKind::PlusOne;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const RED: &str = "Name:Test Ash Guard\nManaCost:R\nTypes:Creature Human\nPT:1/2\nOracle:";
const BLACK: &str =
    "Name:Test Old Spy\nManaCost:B\nTypes:Legendary Artifact Creature Rogue\nPT:1/2\nOracle:";
const BOTH: &str = "Name:Test Spy Master\nManaCost:B R\nTypes:Creature Human\nPT:1/2\nOracle:";
const CAR: &str = "Name:Test Cart\nManaCost:0\nTypes:Legendary Artifact Vehicle\nPT:3/3\nOracle:";
const COLOR: &str = "Name:Test Color Bell\nManaCost:0\nTypes:Artifact\n\
    A:AB$ DealDamage | Cost$ Sac<1/Creature> | ValidTgts$ Any | NumDmg$ 2 | ConditionDefined$ Sacrificed | ConditionPresent$ Card.Red | SubAbility$ DBMore | SpellDescription$ Text.\n\
    SVar:DBMore:DB$ Draw | ConditionDefined$ Sacrificed | ConditionPresent$ Card.Black\nOracle:Text.";
const SPELL: &str = "Name:Test Refine\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainLife | Cost$ 0 Sac<1/Permanent> | LifeAmount$ 1 | SubAbility$ DBMore | SpellDescription$ Text.\n\
    SVar:DBMore:DB$ Draw | ConditionDefined$ Sacrificed | ConditionPresent$ Artifact | ConditionCompare$ GE1\nOracle:Text.";

fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![RED, BLACK, BOTH, CAR];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        1593,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn give(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.pick(
        "sacrifice",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==id),
    );
}
#[test]
fn the_target_is_required_and_each_link_tests_the_same_payment_independently() {
    for (name, life, drawn) in [
        ("Test Ash Guard", 38, 0),
        ("Test Old Spy", 40, 1),
        ("Test Spy Master", 38, 1),
    ] {
        let mut sc = scenario(&[COLOR]);
        sc.card(A, Zone::Battlefield, "Test Color Bell");
        let payment = sc.card(A, Zone::Battlefield, name);
        sc.card(A, Zone::Battlefield, "Test Spy Master");
        let mut s = Script::new(sc.build());
        s.activate("Test Color Bell").target_player(B);
        give(&mut s, payment);
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.player(B).life, life, "{name}");
            assert_eq!(g.st.zones.hands[0].len(), drawn, "{name}");
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn test_the_actual_sacrifice_not_other_cards_with_the_property() {
    let names = ["Test Ash Guard", "Test Old Spy", "Test Cart"];
    for (property, hits) in [
        ("Artifact", [false, true, true]),
        ("Vehicle", [false, false, true]),
        ("Card.Legendary", [false, true, true]),
        ("Creature.Legendary", [false, true, false]),
        ("Card.Outlaw", [false, true, false]),
        ("Card.Rogue", [false, true, false]),
        ("Human", [true, false, false]),
        ("Card.modified", [true, false, false]),
    ] {
        let card = SPELL.replace("Artifact", property);
        let mut sc = scenario(&[&card]);
        let ids = names.map(|n| sc.card(A, Zone::Battlefield, n));
        sc.counters(ids[0], PlusOne, 1);
        sc.card(A, Zone::Hand, "Test Refine");
        let st = sc.build();
        for (id, hit) in ids.into_iter().zip(hits) {
            let mut s = Script::new(st.clone());
            s.cast("Test Refine");
            give(&mut s, id);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 41);
            assert_eq!(
                s.st.zones.hands[0].len(),
                usize::from(hit),
                "{property} {id:?}"
            );
        }
    }
}
#[test]
fn unbound_and_unrecognized_sacrifice_conditions_are_rejected() {
    for bad in [
        SPELL.replace("0 Sac<1/Permanent>", "0"),
        SPELL
            .replace(
                "Permanent>",
                "Creature/creature or sacrifice a modified creature>",
            )
            .replace("Artifact", "Card.modified"),
        SPELL.replace("Sacrificed", "Remembered"),
        SPELL.replace("GE1", "GE2"),
        SPELL.replace("Artifact", "Creature.Legendary+Other"),
        SPELL.replace("Artifact", "Card"),
        SPELL.replace("Artifact", "Creature.YouCtrl"),
        SPELL.replace("GE1", "GE1 | ConditionZone$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

#[test]
fn modification_uses_attachments_and_controller_before_the_sacrifice() {
    let aura = "Name:Test Sign\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Enchant creature";
    let gear = "Name:Test Hat\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:0\nOracle:Equip {0}";
    let card = SPELL.replace("Artifact", "Card.modified");
    for (name, owner, drawn) in [("Test Hat", B, 1), ("Test Sign", A, 1), ("Test Sign", B, 0)] {
        let mut sc = scenario(&[&card, aura, gear]);
        let payment = sc.card(A, Zone::Battlefield, "Test Ash Guard");
        let item = sc.card(owner, Zone::Battlefield, name);
        sc.attach(item, payment);
        sc.card(A, Zone::Hand, "Test Refine");
        let mut s = Script::new(sc.build());
        s.cast("Test Refine");
        give(&mut s, payment);
        s.pass_all();
        assert_eq!(s.st.zones.hands[0].len(), drawn, "{name} {owner:?}");
    }
}
