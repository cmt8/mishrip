//! D-2408. CR 603.3d, 603.12, 608.2b,d (2026-11-06).
use card_model::{CounterKind as K, Keyword, TargetFilter, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SCOUT: &str = "Name:Test Hill Scout\nManaCost:0\nTypes:Creature Bird Ninja\nPT:2/3\nK:Flying\nK:Ninjutsu:1 B\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | Execute$ Offer | CombatDamage$ True | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Offer:AB$ ImmediateTrigger | Cost$ Discard<1/Creature> | Execute$ Finish\n\
 SVar:Finish:DB$ Destroy | ValidTgts$ Creature.ControlledBy Spawner>TriggeredTarget,Planeswalker.ControlledBy Spawner>TriggeredTarget\nOracle:Ninjutsu {1}{B}\\nText.";
const SERPENT: &str = "Name:Test Hill Serpent\nManaCost:0\nTypes:Creature Bird Ninja\nPT:2/3\nK:Flying\nK:Ninjutsu:1 G\nK:etbCounter:Deathtouch:1\n\
 T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | Execute$ Offer | CombatDamage$ True | TriggerDescription$ Text.\n\
 SVar:Offer:AB$ ImmediateTrigger | Cost$ SubCounter<1/Deathtouch> | Execute$ Finish\n\
 SVar:Finish:DB$ ChangeZone | ValidTgts$ Artifact.ControlledBy Spawner>TriggeredTarget,Enchantment.ControlledBy Spawner>TriggeredTarget | Origin$ Battlefield | Destination$ Exile\nOracle:Ninjutsu {1}{G}\\nText.";
const CAT: &str = "Name:Test Hill Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/2\nOracle:";
const ROCK: &str = "Name:Test Hill Rock\nManaCost:0\nTypes:Artifact\nOracle:";
const RUNE: &str = "Name:Test Hill Rune\nManaCost:0\nTypes:Enchantment\nOracle:";
const WALKER: &str = "Name:Test Hill Guide\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Hill Prize\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Hill Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

const SHIFT: &str = "Name:Test Hill Shift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeTargets | TargetType$ Spell,Activated,Triggered | Optional$ True | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";

fn scene(src: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[src, CAT, ROCK, RUNE, WALKER, TAKE, REMOVE, SHIFT], &[]),
        2408,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        if p != B {
            sc.card(p, Battlefield, "Test Hill Rock");
            let cat = sc.card(p, Battlefield, "Test Hill Cat");
            sc.tapped(cat);
        }
    }
    sc.cards(A, Hand, &["Test Hill Prize", "Test Hill Fall"]);
    sc
}
fn hit(sc: Scenario, attacker: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker,
            defender: B,
        }
    });
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s
}
fn pay(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| {
        matches!(o, OptionDesc::Accept | OptionDesc::PayCost { .. })
    });
}
fn check_targets(s: &Script, ids: &[ObjectId]) {
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert_eq!(s.options().len(), ids.len());
    for id in ids {
        assert!(s.options().contains(&OptionDesc::Target {
            target: Target::Object(*id)
        }));
    }
}

#[test]
fn types_are_alternatives_and_do_not_require_a_creature() {
    for filter in [
        TargetFilter::DamagedPlayersPlaneswalkerOrCreature,
        TargetFilter::DamagedPlayersArtifactOrEnchantment,
    ] {
        assert!(!filter.requires_creature());
        assert!(filter.allows_permanents());
        assert!(!filter.allows_players());
    }
    assert!(TargetFilter::DamagedPlayersCreature.requires_creature());
}

#[test]
fn discard_after_the_attacker_leaves_and_target_the_actual_recipients_planeswalker() {
    let mut sc = scene(SCOUT);
    let bird = sc.card(A, Battlefield, "Test Hill Scout");
    let cat = sc.card(B, Battlefield, "Test Hill Cat");
    let walker = sc.card(B, Battlefield, "Test Hill Guide");
    sc.counters(walker, K::LOYALTY, 4);
    sc.card(B, Battlefield, "Test Hill Rock");
    let cost = sc.card(A, Hand, "Test Hill Cat");
    sc.card(A, Hand, "Test Hill Rock");
    let mut s = hit(sc, bird);
    let text = rules_text(s.st.card_def(bird)).join(" ");
    assert!(
        text.contains("target creature or planeswalker that player controls"),
        "{text}"
    );
    s.cast("Test Hill Fall").target_object(bird).pass_all();
    pay(&mut s);
    assert_eq!(s.options(), [OptionDesc::Card { card: cost }]);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick("discard", |_, o| *o == OptionDesc::Card { card: cost });
    assert!(s.find(A, Graveyard, "Test Hill Cat").is_some());
    check_targets(&s, &[cat, walker]);
    s.target_object(walker);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert!(s.find(B, Graveyard, "Test Hill Guide").is_some());
}

#[test]
fn a_target_leaving_the_damaged_players_control_does_not_refund_the_discard() {
    for have in [false, true] {
        let mut sc = scene(SCOUT);
        let source = sc.card(A, Battlefield, "Test Hill Scout");
        let cost = sc.card(A, Hand, "Test Hill Cat");
        let target = have.then(|| sc.card(B, Battlefield, "Test Hill Cat"));
        let mut s = hit(sc, source);
        pay(&mut s);
        s.pick("discard", |_, o| *o == OptionDesc::Card { card: cost });
        if let Some(target) = target {
            check_targets(&s, &[target]);
            s.target_object(target)
                .cast("Test Hill Prize")
                .target_object(target)
                .pass_all()
                .pass_all();
            assert!(s.st.zones.battlefield.contains(&target));
            assert_eq!(engine_core::layers::chars(&s.st, target).controller, A);
        }
        assert!(s.find(A, Graveyard, "Test Hill Cat").is_some());
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn the_printed_discard_filter_limits_the_offer_and_declining_is_final() {
    for any in [false, true] {
        let mut sc = scene(&SCOUT.replace(
            "Discard<1/Creature>",
            if any {
                "Discard<1/Card>"
            } else {
                "Discard<1/Creature>"
            },
        ));
        let source = sc.card(A, Battlefield, "Test Hill Scout");
        sc.card(B, Battlefield, "Test Hill Cat");
        sc.card(A, Hand, "Test Hill Rock");
        let mut s = hit(sc, source);
        s.pass_all();
        if any {
            assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert!(s.find(A, Hand, "Test Hill Rock").is_some());
    }
}

#[test]
fn a_specific_counter_pays_for_exile_of_an_artifact_or_enchantment() {
    for remove in [false, true] {
        let mut sc = scene(SERPENT);
        let source = sc.card(A, Battlefield, "Test Hill Serpent");
        let kind = K::of_keyword(Keyword::Deathtouch).unwrap();
        sc.counters(source, kind, 1);
        sc.counters(source, K::CHARGE, 1);
        let rock = sc.card(B, Battlefield, "Test Hill Rock");
        let rune = sc.card(B, Battlefield, "Test Hill Rune");
        sc.card(B, Battlefield, "Test Hill Cat");
        let mut s = hit(sc, source);
        if remove {
            s.cast("Test Hill Fall")
                .target_object(source)
                .pass_all()
                .pass_all();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.find(B, Battlefield, "Test Hill Rune").is_some());
        } else {
            pay(&mut s);
            check_targets(&s, &[rock, rune]);
            assert_eq!(s.st.object(source).counters_of(kind), 0);
            assert_eq!(s.st.object(source).counters_of(K::CHARGE), 1);
            s.target_object(rune).pass_all();
            assert!(s.find(B, Exile, "Test Hill Rune").is_some());
        }
    }
}

#[test]
fn both_target_branches_need_one_player_from_combat_damage() {
    for bad in [
        SCOUT.replace("CombatDamage$ True", "CombatDamage$ False"),
        SCOUT.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
        SCOUT.replace(
            "Planeswalker.ControlledBy Spawner>TriggeredTarget",
            "Planeswalker",
        ),
        SCOUT.replace("DB$ Destroy", "DB$ Destroy | TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn another_player_retargeting_the_second_trigger_uses_the_same_recipient() {
    let mut sc = scene(SCOUT);
    let bird = sc.card(A, Battlefield, "Test Hill Scout");
    let cat = sc.card(B, Battlefield, "Test Hill Cat");
    let walker = sc.card(B, Battlefield, "Test Hill Guide");
    sc.counters(walker, K::LOYALTY, 4);
    let cost = sc.card(A, Hand, "Test Hill Cat");
    sc.card(C, Hand, "Test Hill Shift");
    let mut s = hit(sc, bird);
    pay(&mut s);
    s.pick("discard", |_, o| *o == OptionDesc::Card { card: cost })
        .target_object(walker);
    let trigger = s.st.stack[0].id;
    s.pass()
        .pass()
        .cast("Test Hill Shift")
        .target_object(trigger)
        .pass_all();
    assert_eq!(s.who(), C);
    for o in s.options() {
        if let OptionDesc::Target { target } = o {
            assert!([Target::Object(walker), Target::Object(cat)].contains(target));
        }
    }
    s.target_object(cat).pass_all();
    assert!(s.find(B, Graveyard, "Test Hill Cat").is_some());
    assert!(s.st.zones.battlefield.contains(&walker));
}
