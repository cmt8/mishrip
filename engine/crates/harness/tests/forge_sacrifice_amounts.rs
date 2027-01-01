//! D-164. CR 601.2h, 608.2h, 707.10 (2026-11-06). Invented scripts.
//! See docs/rules-notes/d164-sacrifice-amounts.md.
use card_model::CounterKind::{MinusOne, Named, PlusOne};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const ELF: &str = "Name:Test Harvest Scout\nManaCost:1 G W\nTypes:Creature Elf\nPT:2/4\nOracle:";
const HUMAN: &str = "Name:Test Harvest Mage\nManaCost:U\nTypes:Creature Human\nPT:1/1\nOracle:";

fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![ELF, HUMAN];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        164,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 14);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}
fn give_up(s: &mut Script, id: ObjectId) {
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.pick(
        "sacrifice",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==id),
    );
}

#[test]
fn self_sacrifice_uses_old_power_even_if_the_card_returned() {
    let card = "Name:Test Harvest Fox\nManaCost:0\nTypes:Creature Fox\nPT:4/3\nK:Persist\n\
        A:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Player | NumDmg$ X | SpellDescription$ Text.\n\
        SVar:X:Sacrificed$CardPower\nOracle:Text.";
    let mut sc = scenario(&[card]);
    let old = sc.card(P0, Zone::Battlefield, "Test Harvest Fox");
    sc.counters(old, PlusOne, 1);
    let mut s = Script::new(sc.build());
    s.activate("Test Harvest Fox").target_player(P1).pay();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(player_view(&s.st, P1).stack[0].sacrifices[0].power, Some(5));
    s.pass_all();
    let new = s.find(P0, Zone::Battlefield, "Test Harvest Fox").unwrap();
    assert_ne!(old, new);
    assert_eq!(s.st.object(new).counters_of(MinusOne), 1);
    s.pass_all();
    assert_eq!(s.st.player(P1).life, 35);
}

#[test]
fn different_quantities_use_the_same_additional_cost_on_a_spell_and_its_copy() {
    let card = "Name:Test Harvest Study\nManaCost:0\nTypes:Instant\n\
        A:SP$ Draw | Cost$ 0 Sac<1/Creature> | NumCards$ XPower | SubAbility$ DBGain | SpellDescription$ Text.\n\
        SVar:DBGain:DB$ GainLife | LifeAmount$ XToughness\n\
        SVar:XPower:Sacrificed$CardPower\nSVar:XToughness:Sacrificed$CardToughness\nOracle:Text.";
    let copy = "Name:Test Harvest Mirror\nManaCost:0\nTypes:Instant\n\
        A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\n\
        Oracle:Copy target instant or sorcery spell. You may choose new targets for the copy.";
    let mut sc = scenario(&[card, copy]);
    let old = sc.card(P0, Zone::Battlefield, "Test Harvest Scout");
    sc.counters(old, PlusOne, 1);
    sc.card(P0, Zone::Battlefield, "Test Harvest Mage");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Harvest Study", "Test Harvest Mirror"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Harvest Study").pay();
    give_up(&mut s, old);
    let spell = s.st.stack[0].id;
    s.cast("Test Harvest Mirror")
        .target_object(spell)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack[0].sacrifices, s.st.stack[1].sacrifices);
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all().pass_all();
        assert_eq!(g.st.zones.hands[0].len(), 6);
        assert_eq!(g.st.player(P0).life, 50);
        assert!(g.find(P0, Zone::Battlefield, "Test Harvest Mage").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn copied_payment_on_resolution_is_a_new_choice() {
    let card = "Name:Test Harvest Guest\nManaCost:0\nTypes:Creature Human\nPT:1/2\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigGain | TriggerDescription$ Text.\n\
        SVar:TrigGain:AB$ GainLife | Cost$ Sac<1/Creature.Other/another creature> | LifeAmount$ X | SubAbility$ DBDraw\n\
        SVar:DBDraw:DB$ Draw | NumCards$ X\nSVar:X:Sacrificed$CardToughness\nOracle:Text.";
    let copy = "Name:Test Harvest Prism\nManaCost:0\nTypes:Artifact\n\
        A:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\n\
        Oracle:Copy target triggered ability you control. You may choose new targets for the copy.";
    for decline in [true, false] {
        let mut sc = scenario(&[card, copy]);
        let scout = sc.card(P0, Zone::Battlefield, "Test Harvest Scout");
        let mage = sc.card(P0, Zone::Battlefield, "Test Harvest Mage");
        sc.card(P0, Zone::Battlefield, "Test Harvest Prism");
        sc.card(P0, Zone::Hand, "Test Harvest Guest");
        let mut s = Script::new(sc.build());
        s.cast("Test Harvest Guest").pay().pass_all();
        let trigger = s.st.stack[0].id;
        s.activate("Test Harvest Prism")
            .target_object(trigger)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
        s.pick("accept", |_, o| matches!(o, OptionDesc::Accept));
        assert_eq!(s.options().len(), 2);
        let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            give_up(g, scout);
            assert_eq!(g.st.player(P0).life, 44);
            assert_eq!(g.st.zones.hands[0].len(), 4);
            assert!(g.st.stack[0].sacrifices.is_empty());
            g.pass_all();
            if decline {
                g.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
            } else {
                g.pick("accept", |_, o| matches!(o, OptionDesc::Accept));
                give_up(g, mage);
            }
            assert_eq!(g.st.player(P0).life, if decline { 44 } else { 45 });
            assert_eq!(g.st.zones.hands[0].len(), if decline { 4 } else { 5 });
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn source_counters_are_captured_before_it_leaves() {
    let card = "Name:Test Harvest Lens\nManaCost:0\nTypes:Artifact\n\
        A:AB$ GainLife | Cost$ T Sac<1/CARDNAME> | LifeAmount$ X | SpellDescription$ Text.\n\
        SVar:X:Sacrificed$CardCounters.CHARGE\nOracle:Text.";
    let mut sc = scenario(&[card]);
    let old = sc.card(P0, Zone::Battlefield, "Test Harvest Lens");
    sc.counters(
        old,
        Named(card_model::CounterName::new("charge").unwrap()),
        3,
    );
    sc.counters(old, Named(card_model::CounterName::new("oil").unwrap()), 2);
    let mut s = Script::new(sc.build());
    s.activate("Test Harvest Lens").pay().pass_all();
    assert_eq!(s.st.player(P0).life, 43);
}

#[test]
fn the_chosen_permanent_supplies_its_colors_type_and_mana_value() {
    for (expr, scout, mage) in [
        ("CardManaCost/Plus.2", 5, 3),
        ("CardNumColors", 2, 1),
        ("Amount", 1, 1),
        ("Valid Human", 0, 1),
        ("Valid Card.Elf", 1, 0),
    ] {
        let card = format!(
            "Name:Test Harvest Bell\nManaCost:0\nTypes:Artifact\n\
            A:AB$ GainLife | Cost$ Sac<1/Creature> | LifeAmount$ X | SpellDescription$ Text.\n\
            SVar:X:Sacrificed${expr}\nOracle:Text."
        );
        let mut sc = scenario(&[&card]);
        sc.card(P0, Zone::Battlefield, "Test Harvest Bell");
        let a = sc.card(P0, Zone::Battlefield, "Test Harvest Scout");
        let b = sc.card(P0, Zone::Battlefield, "Test Harvest Mage");
        let mut s = Script::new(sc.build());
        s.activate("Test Harvest Bell");
        give_up(&mut s, a);
        s.pass_all();
        assert_eq!(s.st.player(P0).life, 40 + scout, "{expr}");
        s.activate("Test Harvest Bell");
        give_up(&mut s, b);
        s.pass_all();
        assert_eq!(s.st.player(P0).life, 40 + scout + mage, "{expr}");
    }
}

// CR 107.1b, 608.2h: calculate a total from signed values first.
#[test]
fn multiple_sacrifices_are_recorded_together() {
    let shadow = "Name:Test Harvest Shadow\nManaCost:0\nTypes:Creature Shade\nPT:-1/2\nOracle:";
    let altar = "Name:Test Harvest Altar\nManaCost:0\nTypes:Artifact\n\
        A:AB$ GainLife | Cost$ Sac<2/Creature> | LifeAmount$ X | SpellDescription$ Text.\n\
        SVar:X:Sacrificed$CardPower\nOracle:Text.";
    for (expr, total) in [("CardPower", 1), ("CardToughness", 6), ("Amount", 2)] {
        let a = altar.replace("CardPower", expr);
        let mut sc = scenario(&[shadow, &a]);
        sc.cards(
            P0,
            Zone::Battlefield,
            &[
                "Test Harvest Altar",
                "Test Harvest Scout",
                "Test Harvest Shadow",
            ],
        );
        let mut s = Script::new(sc.build());
        s.activate("Test Harvest Altar");
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
        assert_eq!(s.st.stack[0].sacrifices.len(), 2);
        s.pass_all();
        assert_eq!(s.st.player(P0).life, 40 + total, "{expr}");
    }
}

// A cost on another ability, an instruction or a nested conditional
// cannot supply these amounts. Reject unknown expressions and arithmetic
// that would need the unclamped signed amount.
#[test]
fn requires_one_unambiguous_payment_record() {
    let template = "Name:Test Harvest Fence\nManaCost:0\nTypes:Artifact\n\
        A:AB$ GainLife | Cost$ Sac<1/Creature> | LifeAmount$ X | SpellDescription$ Text.\n\
        SVar:X:Sacrificed$CardManaCost\nOracle:Text.";
    assert!(forge_test_blockers(template).is_empty());
    // D-1455. A single chosen sacrifice supplies its mana value
    // even when this payment is part of a mana ability.
    let mana = template.replace(
        "AB$ GainLife | Cost$ Sac<1/Creature> | LifeAmount$",
        "AB$ Mana | Cost$ T Sac<1/Creature> | Produced$ B | Amount$",
    );
    assert!(forge_test_blockers(&mana).is_empty());
    for bad in [
        template.replace("Sac<1/Creature>","T"),
        template.replace("Sac<1/Creature>","T").replace("SVar:X:", "A:AB$ Draw | Cost$ Sac<1/Creature> | NumCards$ 1 | SpellDescription$ Text.\nSVar:X:"),
        template.replace("CardManaCost","CardToughness/Plus.2"),
        template.replace("CardManaCost","CardPower/Plus.1"),
        template.replace("CardManaCost","Valid Card.Human+Blue"),
        template.replace("CardManaCost","CardCounters."),
        template.replace("CardManaCost","CardPowerLKI"),
        template.replace("A:AB$ GainLife | Cost$ Sac<1/Creature>","T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ TrigGain | TriggerDescription$ Text.\nSVar:TrigGain:DB$ GainLife"),
        template.replace("A:AB$ GainLife | Cost$ Sac<1/Creature>","A:AB$ Sacrifice | Cost$ T | SacValid$ Creature | SubAbility$ DBGain | SpellDescription$ Text.\nSVar:DBGain:DB$ GainLife"),
        mana.replace("Sac<1/Creature>","Sac<2/Creature>"),
    ]{
        assert!(!forge_test_blockers(&bad).is_empty(),"accepted {bad}");
    }
}

// D-630. A count of paid permanents uses battlefield characteristics.
const CHRONICLE: &str = "Name:Test Harvest Chronicle
ManaCost:0
Types:Instant
A:SP$ Draw | Cost$ 0 Sac<1/Creature> | NumCards$ X | SpellDescription$ Text.
SVar:Y:Sacrificed$Valid Card.Legendary
SVar:X:Count$Compare Y EQ1.3.2
Oracle:Text.";
const HERO: &str =
    "Name:Test Harvest Hero\nManaCost:1\nTypes:Legendary Creature Human\nPT:2/2\nOracle:";
#[test]
fn sacrifice_supertype_uses_the_paid_creature_on_spell_and_copy() {
    let copy = "Name:Test Harvest Copy\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell. You may choose new targets for the copy.";
    for (sac, expected) in [("Test Harvest Hero", 6), ("Test Harvest Mage", 4)] {
        let mut sc = scenario(&[HERO, CHRONICLE, copy]);
        sc.cards(
            P0,
            Zone::Hand,
            &["Test Harvest Chronicle", "Test Harvest Copy"],
        );
        sc.cards(
            P0,
            Zone::Battlefield,
            &["Test Harvest Mage", "Test Harvest Hero"],
        );
        let mut s = Script::new(sc.build());
        let id = s.find(P0, Zone::Battlefield, sac).unwrap();
        s.cast("Test Harvest Chronicle").pay();
        give_up(&mut s, id);
        let spell = s.st.stack[0].id;
        s.cast("Test Harvest Copy")
            .target_object(spell)
            .pay()
            .pass_all();
        s.st = harness::load_json(&harness::save_json(&s.st)).unwrap();
        s.pass_all().pass_all();
        assert_eq!(s.st.zones.hands[0].len(), expected);
    }
}
#[test]
fn two_matching_sacrifices_do_not_equal_one() {
    let other = HERO.replace("Harvest Hero", "Harvest Prince");
    let study = CHRONICLE.replace("Sac<1/Creature>", "Sac<2/Creature>");
    let mut sc = scenario(&[HERO, &other, &study]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Harvest Hero", "Test Harvest Prince"],
    );
    sc.card(P0, Zone::Hand, "Test Harvest Chronicle");
    let mut s = Script::new(sc.build());
    s.cast("Test Harvest Chronicle").pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    s.respond(Response::Pick(vec![0, 1]))
        .keep_graveyard_order()
        .pass_all();
    assert_eq!(s.st.zones.hands[0].len(), 2);
}
#[test]
fn draw_description_leaves_power_measure_and_payment_intact() {
    let card = "Name:Test Harvest Reader\nManaCost:0\nTypes:Creature Human\nPT:1/1\nA:AB$ Draw | Cost$ T Sac<1/Creature.Other/another creature> | NumCards$ X | IfDesc$ True | SpellDescription$ Text.\nSVar:X:Sacrificed$CardPower\nOracle:Text.";
    let mut sc = scenario(&[card]);
    let reader = sc.card(P0, Zone::Battlefield, "Test Harvest Reader");
    let scout = sc.card(P0, Zone::Battlefield, "Test Harvest Scout");
    sc.counters(scout, PlusOne, 1);
    let mut s = Script::new(sc.build());
    s.activate("Test Harvest Reader");
    give_up(&mut s, scout);
    s.pass_all();
    assert!(s.st.object(reader).tapped);
    assert_eq!(s.st.zones.hands[0].len(), 3);
}
#[test]
fn reject_unbound_or_signed_sacrifice_comparisons() {
    for bad in [
        CHRONICLE.replace("0 Sac<1/Creature>", "0"),
        CHRONICLE.replace("Valid Card.Legendary", "CardToughness"),
        CHRONICLE.replace("Valid Card.Legendary", "CardPower"),
        CHRONICLE.replace("Valid Card.Legendary", "Valid Card.Legendary+Blue"),
        CHRONICLE.replace("EQ1.3.2", "EQ1.3.2.1"),
        CHRONICLE.replace("NumCards$ X", "NumCards$ X | IfDesc$ True | Unknown$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

#[test]
fn the_chosen_creature_supplies_one_mana_value_in_a_mana_ability() {
    use engine_core::mana::ManaType::Black;
    let fence = "Name:Test Harvest Fence\nManaCost:0\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T Sac<1/Creature> | Produced$ B | Amount$ X | SpellDescription$ Text.\n\
        SVar:X:Sacrificed$CardManaCost\nOracle:Text.";
    for (name, amount) in [("Test Harvest Scout", 3), ("Test Harvest Mage", 1)] {
        let mut sc = scenario(&[fence]);
        sc.card(P0, Zone::Battlefield, "Test Harvest Fence");
        sc.cards(
            P0,
            Zone::Battlefield,
            &["Test Harvest Scout", "Test Harvest Mage"],
        );
        let mut s = Script::new(sc.build());
        let creature = s.find(P0, Zone::Battlefield, name).unwrap();
        s.tap("Test Harvest Fence", Black);
        s.pick("choose a sacrifice", |_, o| {
            *o == OptionDesc::Card { card: creature }
        });
        assert!(s.find(P0, Zone::Graveyard, name).is_some());
        assert_eq!(s.st.player(P0).mana_pool.amounts[Black.index()], amount);
        assert!(s.st.stack.is_empty());
    }
}

const TAXER: &str = "Name:Test Harvest Sentinel\nManaCost:U\nTypes:Creature Spirit\nPT:1/2\n\
A:AB$ Counter | Cost$ Sac<1/CARDNAME> | TargetType$ Spell | ValidTgts$ Instant,Sorcery | UnlessCost$ X | SpellDescription$ Text.\n\
SVar:X:Sacrificed$CardPower\nOracle:Text.";
const RAIN: &str = "Name:Test Harvest Rain\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";

#[test]
fn spell_controller_can_pay_the_power_of_the_sacrificed_source() {
    for pay in [false, true] {
        let mut sc = scenario(&[TAXER, RAIN]);
        let taxer = sc.card(P1, Zone::Battlefield, "Test Harvest Sentinel");
        sc.counters(taxer, PlusOne, 2);
        let lands = sc.cards(P0, Zone::Battlefield, &["Forest"; 4]);
        sc.card(P0, Zone::Hand, "Test Harvest Rain");
        let mut s = Script::new(sc.build());
        s.cast("Test Harvest Rain").pay().pass();
        let spell = s.st.stack[0].id;
        s.activate("Test Harvest Sentinel")
            .target_object(spell)
            .pay()
            .pass_all();
        assert_eq!((s.who(), s.kind()), (P0, ChoiceKind::PayUnlessCost));
        assert!(
            s.find(P1, Zone::Graveyard, "Test Harvest Sentinel")
                .is_some()
        );
        let mut copy = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            if pay {
                g.pick("pay for the spell", |_, o| {
                    matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
                })
                .pay();
                assert_eq!(
                    lands.iter().filter(|&&id| g.st.object(id).tapped).count(),
                    3
                );
                g.pass_all();
            } else {
                g.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
            }
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.player(P0).life, if pay { 44 } else { 40 });
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn this_sacrifice_payment_cannot_bind_to_a_different_cost() {
    for bad in [
        TAXER.replace("Sac<1/CARDNAME>", "T"),
        TAXER.replace("Sac<1/CARDNAME>", "Sac<1/Creature.Other>"),
        TAXER.replace("UnlessCost$ X", "UnlessCost$ X | UnlessSwitched$ True"),
        TAXER.replace("UnlessCost$ X", "UnlessCost$ X | UnlessPayer$ You"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
