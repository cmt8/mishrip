//! D-1768. The command-zone object is the source of each activation.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CHIME: &str = "Name:Test Shining Chime\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Effect | Name$ Emblem — Test Chime | Abilities$ Ring | Duration$ Permanent | SpellDescription$ Text.\n\
SVar:Ring:AB$ DealDamage | Cost$ tapXType<1/Artifact> | ActivationZone$ Command | ValidTgts$ Any | NumDmg$ 2\nOracle:Text.";
const MOON: &str = "Name:Test Amber Moon\nManaCost:1\nTypes:Legendary Planeswalker\nLoyalty:3\n\
A:AB$ Effect | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Name$ Emblem — Test Moon | Duration$ Permanent | Abilities$ Bargain | SpellDescription$ Text.\n\
SVar:Bargain:AB$ GainLife | Cost$ G Sac<1/Creature> | ActivationZone$ Command | LifeAmount$ Size | SubAbility$ Draw | SpellDescription$ Text.\n\
SVar:Draw:DB$ Draw | NumCards$ Size\nSVar:Size:Sacrificed$CardPower\nOracle:Text.";
const BEETLE: &str =
    "Name:Test Shining Beetle\nManaCost:1\nTypes:Artifact Creature Insect\nPT:2/3\nOracle:";
const BREAK: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";

fn scene(emblem: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[emblem, BEETLE, BREAK], &[]),
        1768,
    );
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Battlefield, "Test Shining Beetle");
    sc.card(B, Hand, "Test Break");
    sc
}
fn can(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id))
}
fn use_emblem(s: &mut Script, id: ObjectId) {
    s.pick(
        "activate emblem",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id),
    );
}

#[test]
fn tapping_a_new_creature_is_legal_and_the_emblem_deals_the_damage() {
    let mut sc = scene(CHIME);
    let cost = sc.card(A, Battlefield, "Test Shining Beetle");
    sc.sick(cost);
    let tapped = sc.card(A, Battlefield, "Test Shining Beetle");
    sc.tapped(tapped);
    let spell = sc.card(A, Hand, "Test Shining Chime");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        words.contains("This emblem deals 2 damage to any target"),
        "{words}"
    );
    s.cast("Test Shining Chime").pass_all();
    let emblem = s.st.zones.command[0];
    assert!(chars(&s.st, emblem).colors.is_empty());
    use_emblem(&mut s, emblem);
    s.target_player(B);
    assert_eq!(s.kind(), ChoiceKind::TapForCost);
    assert_eq!(s.options(), &[OptionDesc::Card { card: cost }]);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("tap", |_, o| *o == OptionDesc::Card { card: cost });
        assert!(g.st.object(cost).tapped);
        assert!(!can(g, emblem));
        g.pass();
        assert!(!can(g, emblem));
        g.cast("Test Break")
            .target_object(cost)
            .pass_all()
            .pass_all();
        assert_eq!(g.st.player(B).life, 38);
        assert_eq!(
            g.count(|e| matches!(e,Event::DamageDealt{source,..} if *source==emblem)),
            1
        );
        assert!(g.st.object(emblem).emblem.is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn no_untapped_artifact_you_control_means_no_activation() {
    let mut sc = scene(CHIME);
    sc.card(A, Hand, "Test Shining Chime");
    let mut s = Script::new(sc.build());
    s.cast("Test Shining Chime").pass_all();
    assert!(!can(&s, s.st.zones.command[0]));
}

#[test]
fn sacrifice_uses_paid_power_for_both_instructions_after_the_creator_leaves() {
    let mut sc = scene(MOON);
    let walker = sc.card(A, Battlefield, "Test Amber Moon");
    sc.counters(walker, CounterKind::LOYALTY, 3);
    let body = sc.card(A, Battlefield, "Test Shining Beetle");
    sc.counters(body, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    s.activate("Test Amber Moon").pass_all();
    assert!(s.find(A, Graveyard, "Test Amber Moon").is_some());
    let emblem = s.st.zones.command[0];
    use_emblem(&mut s, emblem);
    s.pay();
    s.pick("sacrifice", |_, o| *o == OptionDesc::Card { card: body })
        .pay();
    assert!(s.find(A, Graveyard, "Test Shining Beetle").is_some());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(g.st.player(A).life, 43);
        assert_eq!(g.st.zones.hands[A.index()].len(), 3);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn the_grant_and_payable_cost_must_match() {
    assert!(forge_test_blockers(CHIME).is_empty());
    for (old, new) in [
        ("Command", "Battlefield"),
        ("Command", "Hand"),
        ("tapXType<1/Artifact>", "T"),
        ("tapXType<1/Artifact>", "Sac<1/CARDNAME>"),
        ("ValidTgts$ Any", "ValidTgts$ Creature"),
        ("NumDmg$ 2", "NumDmg$ X"),
    ] {
        assert!(
            !forge_test_blockers(&CHIME.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
