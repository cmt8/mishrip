//! D-2459. CR 118.8, 601.2b,g,h, 608.2h, 701.20a and 707.10.
use card_model::{OptionalCostKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Trial Flare";
const FLARE:&str="Name:Trial Flare
ManaCost:1 R
Types:Instant
S:Mode$ OptionalCost | EffectZone$ All | ValidCard$ Card.Self | ValidSA$ Spell | Cost$ RevealOrChoose<1/Dragon> | Description$ Text.
A:SP$ DealDamage | ValidTgts$ Creature,Planeswalker | NumDmg$ Hit | SpellDescription$ Text.
SVar:Hit:Count$OptionalGenericCostPaid.Scale.2
SVar:Scale:RevealedCards$CardPower
Oracle:You may reveal a Dragon card for more damage or choose a Dragon you control.";
const DRAGON: &str = "Name:Trial Drake\nManaCost:4 G\nTypes:Creature Dragon\nPT:4/5\nOracle:Text.";
const CUB: &str = "Name:Trial Cub\nManaCost:1 G\nTypes:Creature Bear\nPT:2/9\nOracle:Text.";
const SHIFTER: &str =
    "Name:Trial Mimic\nManaCost:1\nTypes:Creature Shapeshifter\nPT:3/4\nK:Changeling\nOracle:Text.";
const WHELP: &str = "Name:Trial Whelp\nManaCost:1\nTypes:Creature Dragon\nPT:1/2\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Trial Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const BUFF: &str = "Name:Trial Might\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +2 | NumDef$ +1 | SpellDescription$ Text.\nOracle:Text.";
const RECALL: &str = "Name:Trial Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DISCARD: &str = "Name:Trial Bell\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ Discard<1/Card> | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    mana_scene(2)
}
fn mana_scene(n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                FLARE, DRAGON, CUB, SHIFTER, WHELP, COPY, BUFF, RECALL, DISCARD,
            ],
            &[],
        ),
        2459,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    for _ in 0..n {
        sc.card(A, Battlefield, "Mountain");
    }
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn declining_without_an_eligible_card_uses_the_fixed_value() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, "Trial Cub");
    sc.card(B, Battlefield, "Trial Drake");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("dragon card") && text.contains("power") && text.contains("2 damage"),
        "{text}"
    );
    s.cast(NAME);
    assert_eq!(
        s.kind(),
        ChoiceKind::PayOptionalCost(OptionalCostKind::RevealOrChoose)
    );
    assert_eq!(s.options(), [OptionDesc::Decline]);
    s.respond(Response::Pick(vec![0]))
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.st.object(id).damage_marked, 2);
}
fn begin(s: &mut Script, hand: bool) {
    s.cast(NAME);
    assert_eq!(
        s.kind(),
        ChoiceKind::PayOptionalCost(OptionalCostKind::RevealOrChoose)
    );
    assert!(s.options().contains(&OptionDesc::Decline));
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick("additional payment", |_, o| {
        matches!(o,OptionDesc::PayCost{cost}
        if cost.reveal_from_hand.is_some()==hand && cost.choose_permanent.is_some()!=hand)
    });
}
fn choose(s: &mut Script, id: ObjectId) {
    s.pick("payment", |_, o| *o == OptionDesc::Card { card: id });
}
#[test]
fn reveal_one_card_privately_then_keep_only_that_choice_public_until_the_spell_leaves() {
    let mut sc = scene();
    sc.card(A, Hand, "Trial Drake");
    let chosen = sc.card(A, Hand, "Trial Mimic");
    sc.card(A, Hand, "Trial Cub");
    let victim = sc.card(B, Battlefield, "Trial Cub");
    let mut s = Script::new(sc.build());
    begin(&mut s, true);
    assert_eq!(s.kind(), ChoiceKind::RevealCost);
    assert_eq!(s.options().len(), 2);
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(player_view(&s.st, B).revealed.is_empty());
    let before = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![2])).is_err());
    assert_eq!(s.st.state_hash(), before);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        choose(g, chosen);
        let seen = player_view(&g.st, B);
        assert_eq!(seen.revealed.len(), 1);
        assert_eq!(seen.revealed[0].id, chosen);
        g.target_object(victim).pay();
        assert_eq!(player_view(&g.st, B).revealed[0].id, chosen);
        g.pass_all();
        assert!(player_view(&g.st, B).revealed.is_empty());
        assert_eq!(g.st.object(victim).damage_marked, 3);
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn choose_after_mana_then_read_power_at_resolution_even_if_the_permanent_has_left() {
    for moved in [false, true] {
        let mut sc = scene();
        let chosen = sc.card(A, Battlefield, "Trial Drake");
        sc.card(A, Battlefield, "Trial Mimic");
        sc.card(A, Hand, "Trial Drake");
        sc.cards(A, Hand, &["Trial Might", "Trial Recall"]);
        let victim = sc.card(B, Battlefield, "Trial Cub");
        sc.card(B, Battlefield, "Trial Drake");
        let mut s = Script::new(sc.build());
        begin(&mut s, false);
        s.target_object(victim).pay();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 2);
        choose(&mut s, chosen);
        let seen = player_view(&s.st, B);
        assert_eq!(seen.stack[0].about, Some(chosen));
        assert_eq!(seen.stack[0].targets.len(), 1);
        assert!(seen.revealed.is_empty());
        s.cast("Trial Might").target_object(chosen).pass_all();
        if moved {
            s.cast("Trial Recall").target_object(chosen).pass_all();
        }
        let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut copy] {
            g.pass_all();
            assert_eq!(g.st.object(victim).damage_marked, 6);
        }
        assert_eq!(s.st.state_hash(), copy.st.state_hash());
    }
}
#[test]
fn copies_keep_the_price_and_use_the_same_object_without_repaying() {
    for hand in [false, true] {
        let mut sc = scene();
        let chosen = sc.card(A, if hand { Hand } else { Battlefield }, "Trial Drake");
        let victim = sc.card(B, Battlefield, "Trial Cub");
        sc.card(A, Hand, "Trial Echo");
        let mut s = Script::new(sc.build());
        begin(&mut s, hand);
        if hand {
            choose(&mut s, chosen);
        }
        s.target_object(victim).pay();
        if !hand {
            choose(&mut s, chosen);
        }
        s.cast("Trial Echo").target(NAME).pass_all();
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        assert_eq!(s.st.object(victim).damage_marked, 4);
        assert_eq!(!player_view(&s.st, B).revealed.is_empty(), hand);
        s.pass_all();
        assert_eq!(s.st.object(victim).damage_marked, 8);
        assert!(player_view(&s.st, B).revealed.is_empty());
    }
}
#[test]
fn revealed_card_can_leave_before_resolution() {
    let mut sc = scene();
    let chosen = sc.card(A, Hand, "Trial Drake");
    sc.card(A, Battlefield, "Trial Bell");
    let victim = sc.card(B, Battlefield, "Trial Cub");
    let mut s = Script::new(sc.build());
    begin(&mut s, true);
    choose(&mut s, chosen);
    s.target_object(victim)
        .pay()
        .tap("Trial Bell", engine_core::mana::ManaType::Red);
    choose(&mut s, chosen);
    assert!(player_view(&s.st, B).revealed.is_empty());
    s.pass_all();
    assert_eq!(s.st.object(victim).damage_marked, 4);
}
#[test]
fn the_last_eligible_permanent_must_survive_mana_abilities() {
    for spare in [false, true] {
        let mut sc = scene();
        let mana = sc.card(A, Battlefield, "Trial Whelp");
        if spare {
            sc.card(A, Battlefield, "Trial Mimic");
        }
        let victim = sc.card(B, Battlefield, "Trial Cub");
        let mut s = Script::new(sc.build());
        begin(&mut s, false);
        s.target_object(victim);
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==mana)),
            spare
        );
        if spare {
            s.tap("Trial Whelp", engine_core::mana::ManaType::Red);
        }
        s.pay();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 1);
        s.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(s.st.object(victim).damage_marked, if spare { 3 } else { 1 });
    }
}
#[test]
fn unlinked_and_ambiguous_costs_stay_blocked() {
    for bad in [
        FLARE.replace("RevealOrChoose<1/", "RevealOrChoose<2/"),
        FLARE.replace("RevealOrChoose<1/Dragon>", "RevealOrChoose<1/Dragon,Elf>"),
        FLARE.replace("RevealedCards$CardPower", "RevealedCards$CardToughness"),
        FLARE.replace("Paid.Scale", "Paid.Other"),
        FLARE.replace("EffectZone$ All", "EffectZone$ Battlefield"),
        FLARE.replace("NumDmg$ Hit", "NumDmg$ 5"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn no_additional_price_is_offered_if_its_only_candidate_must_be_spent_on_mana() {
    for hand in [true, false] {
        let mut sc = mana_scene(1);
        let victim = sc.card(B, Battlefield, "Trial Cub");
        if hand {
            sc.card(A, Battlefield, "Trial Bell");
            sc.card(A, Hand, "Trial Drake");
        } else {
            sc.card(A, Battlefield, "Trial Whelp");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        assert_eq!(s.options(), [OptionDesc::Decline]);
        s.respond(Response::Pick(vec![0]))
            .target_object(victim)
            .pay();
        if hand {
            s.respond(Response::Pick(vec![0])).pay();
        }
        s.pass_all();
        assert_eq!(s.st.object(victim).damage_marked, 2);
    }
}
#[test]
fn paying_for_zero_power_does_not_use_the_declined_amount() {
    let mut sc = scene();
    let chosen = sc.card(A, Battlefield, "Trial Drake");
    sc.counters(chosen, card_model::CounterKind::MinusOne, 4);
    let victim = sc.card(B, Battlefield, "Trial Cub");
    let mut s = Script::new(sc.build());
    begin(&mut s, false);
    s.target_object(victim).pay();
    choose(&mut s, chosen);
    s.pass_all();
    assert_eq!(s.st.object(victim).damage_marked, 0);
}
