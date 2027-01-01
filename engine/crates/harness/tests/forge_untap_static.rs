//! D-179, CR 502.3 and 611.3a (2026-11-06). Invented Forge cards.
//! See docs/rules-notes/d179-untap-static.md.
use card_model::CounterKind;
use engine_core::actions::{GameAction, execute};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const SCOUT: &str = "Name:Test Dusk Scout\nManaCost:0\nTypes:Creature Soldier\nPT:2/2\nOracle:";
const BIRD: &str =
    "Name:Test Dusk Bird\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nK:Flying\nOracle:Flying";
const GIANT: &str = "Name:Test Dusk Giant\nManaCost:0\nTypes:Creature Giant\nPT:4/4\nOracle:";
const THAW: &str = "Name:Test Wake\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ONCE: &str = "Name:Test Dusk Nap\nManaCost:0\nTypes:Instant\n\
    A:SP$ Pump | ValidTgts$ Creature | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn rule(valid: &str) -> String {
    format!(
        "R:Event$ Untap | ValidCard$ {valid} | ValidStepTurnToController$ You | Layer$ CantHappen | Description$ Text."
    )
}
fn barrier(valid: &str, extra: &str) -> String {
    format!(
        "Name:Test Dusk Barrier\nManaCost:0\nTypes:Artifact\n{extra}\n{} | ActiveZones$ Battlefield\nOracle:Text.",
        rule(valid)
    )
}
fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![SCOUT, BIRD, GIANT, THAW, ONCE];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        179,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PostcombatMain);
    sc
}
fn upkeep(s: &mut Script, player: PlayerId) {
    for _ in 0..130 {
        if s.st.turn.active == player
            && s.st.turn.step == Step::Upkeep
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("unexpected choice {k:?}"),
        };
    }
    panic!("no upkeep");
}
fn tapped(sc: &mut Scenario, name: &str) -> ObjectId {
    let id = sc.card(P1, Zone::Battlefield, name);
    sc.tapped(id);
    id
}

#[test]
fn a_step_restriction_on_itself_leaves_other_untap_effects_legal() {
    let card = format!(
        "Name:Test Dusk Bell\nManaCost:0\nTypes:Artifact\n{}\n\
        A:AB$ Untap | Cost$ 0 | AIManaPref$ NotSameCard | SpellDescription$ Text.\nOracle:Text.",
        rule("Card.Self")
    );
    let mut sc = scene(&[&card]);
    let bell = tapped(&mut sc, "Test Dusk Bell");
    let other = tapped(&mut sc, "Test Dusk Scout");
    let mut s = Script::new(sc.build());
    upkeep(&mut s, P1);
    assert!(s.st.object(bell).tapped);
    assert!(!s.st.object(other).tapped);
    s.activate("Test Dusk Bell").pay().pass_all();
    assert!(!s.st.object(bell).tapped);
}

fn aura(filter: &str, extra: &str) -> String {
    format!(
        "Name:Test Dusk Web\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n{} | ActiveZones$ Battlefield | Secondary$ True\nOracle:Enchant creature. {extra}",
        rule(filter)
    )
}

#[test]
fn the_enchanted_creatures_step_matters_and_reattaching_changes_the_restriction() {
    for filter in [
        "Creature.EnchantedBy",
        "Creature.AttachedBy",
        "Permanent.AttachedBy",
        "Card.EnchantedBy",
    ] {
        let web = aura(filter, "");
        let mut sc = scene(&[&web]);
        let first = tapped(&mut sc, "Test Dusk Scout");
        let second = tapped(&mut sc, "Test Dusk Bird");
        let id = sc.card(P0, Zone::Battlefield, "Test Dusk Web");
        sc.attach(id, first);
        sc.card(P1, Zone::Hand, "Test Wake");
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("Enchanted creature doesn't untap during its controller's untap step"),
            "{text}"
        );
        upkeep(&mut s, P1);
        assert!(s.st.object(first).tapped);
        assert!(!s.st.object(second).tapped);
        s.cast("Test Wake").target_object(first).pay().pass_all();
        assert!(!s.st.object(first).tapped);
        for object in [first, second] {
            execute(
                &mut s.st,
                GameAction::Tap {
                    object,
                    cause: engine_core::events::TapCause::Effect,
                },
            );
        }
        execute(
            &mut s.st,
            GameAction::Attach {
                aura: id,
                to: second,
            },
        );
        upkeep(&mut s, P0);
        upkeep(&mut s, P1);
        assert!(!s.st.object(first).tapped);
        assert!(s.st.object(second).tapped);
    }
}

#[test]
fn the_controller_of_the_enchanted_creature_may_be_the_monarch() {
    let web = aura(
        "Creature.EnchantedBy+ControlledBy EnchantedController.!isMonarch",
        "It doesn't untap unless that player is the monarch.",
    );
    for monarch in [None, Some(P0), Some(P1)] {
        let mut sc = scene(&[&web]);
        let host = tapped(&mut sc, "Test Dusk Scout");
        let id = sc.card(P0, Zone::Battlefield, "Test Dusk Web");
        sc.attach(id, host);
        let mut s = Script::new(sc.build());
        if let Some(player) = monarch {
            execute(&mut s.st, GameAction::BecomeMonarch { player });
        }
        upkeep(&mut s, P1);
        assert_eq!(s.st.object(host).tapped, monarch != Some(P1));
    }
}

#[test]
fn equipped_creature_untaps_again_after_detachment() {
    let gear = format!(
        "Name:Test Dusk Shackles\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:1\n{}\nOracle:Equip {{1}}",
        rule("Card.EquippedBy")
    );
    let mut sc = scene(&[&gear]);
    let host = tapped(&mut sc, "Test Dusk Scout");
    let id = sc.card(P0, Zone::Battlefield, "Test Dusk Shackles");
    sc.attach(id, host);
    let mut s = Script::new(sc.build());
    let words = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(words.contains("Equipped creature doesn't untap"), "{words}");
    upkeep(&mut s, P1);
    assert!(s.st.object(host).tapped);
    execute(&mut s.st, GameAction::Unattach { object: id });
    upkeep(&mut s, P0);
    upkeep(&mut s, P1);
    assert!(!s.st.object(host).tapped);
}

#[test]
fn determine_the_entire_set_using_power_before_anything_untaps() {
    let force = "Name:Test Dusk Flag\nManaCost:0\nTypes:Artifact\n\
        S:Mode$ Continuous | Affected$ Creature.YouCtrl | IsPresent$ Card.Self+tapped | AddPower$ 1 | Description$ Text.\nOracle:Text.";
    let lock = barrier("Creature.powerGE3", "");
    let mut sc = scene(&[&lock, force]);
    let flag = tapped(&mut sc, "Test Dusk Flag");
    let two = tapped(&mut sc, "Test Dusk Scout");
    let four = tapped(&mut sc, "Test Dusk Giant");
    sc.card(P0, Zone::Battlefield, "Test Dusk Barrier");
    let mut s = Script::new(sc.build());
    assert_eq!(engine_core::layers::chars(&s.st, two).power, Some(3));
    upkeep(&mut s, P1);
    assert!(!s.st.object(flag).tapped);
    assert_eq!(engine_core::layers::chars(&s.st, two).power, Some(2));
    assert!(s.st.object(two).tapped && s.st.object(four).tapped);
    upkeep(&mut s, P0);
    upkeep(&mut s, P1);
    assert!(!s.st.object(two).tapped && s.st.object(four).tapped);
}

#[test]
fn source_abilities_after_phasing_and_a_real_save() {
    let phaser = "Name:Test Dusk Phantom\nManaCost:0\nTypes:Creature Illusion\nPT:2/2\nK:Phasing\n\
        R:Event$ Untap | ValidCard$ Creature.withFlying | ValidStepTurnToController$ You | Layer$ CantHappen | ActiveZones$ Battlefield\nOracle:Flying.";
    let mut sc = scene(&[phaser]);
    let src = sc.card(P1, Zone::Battlefield, "Test Dusk Phantom");
    let host = tapped(&mut sc, "Test Dusk Bird");
    let mut s = Script::new(sc.build());
    upkeep(&mut s, P1);
    assert!(s.st.zones.phased_out.contains(&src));
    assert!(!s.st.object(host).tapped);
    execute(
        &mut s.st,
        GameAction::Tap {
            object: host,
            cause: engine_core::events::TapCause::Effect,
        },
    );
    let mut resumed = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for s in [&mut s, &mut resumed] {
        upkeep(s, P0);
        upkeep(s, P1);
        assert!(s.st.zones.battlefield.contains(&src));
        assert!(s.st.object(host).tapped);
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}

#[test]
fn the_one_shot_expires_and_stun_counters_remain_while_the_static_rule_applies() {
    let lock = barrier("Creature", "");
    let mut sc = scene(&[&lock]);
    let src = sc.card(P0, Zone::Battlefield, "Test Dusk Barrier");
    let id = tapped(&mut sc, "Test Dusk Scout");
    sc.counters(id, CounterKind::STUN, 1);
    sc.card(P0, Zone::Hand, "Test Dusk Nap");
    let mut s = Script::new(sc.build());
    s.cast("Test Dusk Nap").target_object(id).pay().pass_all();
    assert_eq!(s.st.lasting.len(), 1);
    upkeep(&mut s, P1);
    assert!(s.st.lasting.is_empty());
    assert_eq!(s.st.object(id).counters_of(CounterKind::STUN), 1);
    upkeep(&mut s, P0);
    upkeep(&mut s, P1);
    assert_eq!(s.st.object(id).counters_of(CounterKind::STUN), 1);
    upkeep(&mut s, P0);
    execute(&mut s.st, GameAction::PhaseOut { objects: vec![src] });
    upkeep(&mut s, P1);
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.object(id).counters_of(CounterKind::STUN), 0);
}

#[test]
fn source_condition_and_loss_of_the_ability_are_checked_as_of_that_step() {
    let sleeper = format!(
        "Name:Test Dusk Sleeper\nManaCost:0\nTypes:Creature Spirit\nPT:1/3\n{} | IsPresent$ Bird.YouCtrl\nOracle:Text.",
        rule("Card.Self")
    );
    let quiet = "Name:Test Dusk Silence\nManaCost:0\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature | RemoveAllAbilities$ True | Description$ Text.\nOracle:Text.";
    for (bird, remove) in [(P0, false), (P1, true), (P1, false)] {
        let mut sc = scene(&[&sleeper, quiet]);
        let id = tapped(&mut sc, "Test Dusk Sleeper");
        sc.card(bird, Zone::Battlefield, "Test Dusk Bird");
        if remove {
            sc.card(P0, Zone::Battlefield, "Test Dusk Silence");
        }
        let mut s = Script::new(sc.build());
        upkeep(&mut s, P1);
        assert_eq!(s.st.object(id).tapped, bird == P1 && !remove);
    }
}

#[test]
fn matching_uses_the_actual_creature_type_chosen_as_the_source_entered() {
    let choice = "K:ETBReplacement:Other:ChooseCT\n\
        SVar:ChooseCT:DB$ ChooseType | Defined$ You | Type$ Creature | SpellDescription$ As CARDNAME enters, choose a creature type.";
    let card=barrier("Creature.ChosenType",choice).replace("Oracle:Text.","Oracle:As this artifact enters, choose a creature type. Creatures of the chosen type don't untap during their controllers' untap steps.");
    let mut sc = scene(&[&card]);
    let a = tapped(&mut sc, "Test Dusk Scout");
    let b = tapped(&mut sc, "Test Dusk Bird");
    sc.card(P0, Zone::Hand, "Test Dusk Barrier");
    let mut s = Script::new(sc.build());
    s.cast("Test Dusk Barrier").pay().pass_all();
    s.pick(
        "choose Bird",
        |_, opt| matches!(opt,OptionDesc::CreatureType {name} if name.name()=="Bird"),
    );
    upkeep(&mut s, P1);
    assert!(!s.st.object(a).tapped && s.st.object(b).tapped);
}

#[test]
fn unsupported_replacements_are_never_turned_into_step_restrictions() {
    let good = barrier("Creature", "");
    assert!(forge_test_blockers(&good).is_empty());
    for bad in [
        good.replace("ValidStepTurnToController$ You | ", ""),
        good.replace("Controller$ You", "Controller$ Opponent"),
        good.replace("Layer$ CantHappen", "ReplaceWith$ Remove"),
        good.replace("Layer$ CantHappen", "Layer$ CantHappen | Optional$ True"),
        good.replace(
            "Layer$ CantHappen",
            "Layer$ CantHappen | CheckSVar$ Unknown",
        ),
        good.replace("Battlefield", "Command"),
        good.replace("ValidCard$ Creature", "ValidCard$ Card.EnchantedBy"),
        good.replace("ValidCard$ Creature", "ValidCard$ Creature.EquippedBy"),
        good.replace(
            "ValidCard$ Creature",
            "ValidCard$ Creature.attackedLastCombat",
        ),
        good.replace("Types:Artifact", "Types:Instant"),
        aura("Creature.AttachedBy+attackedLastCombat", ""),
        aura("Card.EquippedBy", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "accepted {bad}");
    }
}
// D-1709. Controller's enduring story is checked at untap.
#[test]
fn cr_502_3_a_story_lifts_the_untap_restriction() {
    let tool = format!(
        "Name:Test Sleeping Tool\nManaCost:0\nTypes:Artifact\nK:Storied\n{} | EnduringStory$ False\nOracle:This artifact doesn't untap during your untap step unless you have an enduring story.",
        rule("Card.Self")
    );
    for third in [false, true] {
        let mut sc = scene(&[&tool]);
        let first = tapped(&mut sc, "Test Sleeping Tool");
        tapped(&mut sc, "Test Sleeping Tool");
        if third {
            tapped(&mut sc, "Test Sleeping Tool");
        }
        let mut s = Script::new(sc.build());
        upkeep(&mut s, P1);
        assert_eq!(s.st.object(first).tapped, !third);
        let text = card_model::describe::rules_text(s.st.card_def(first)).join(" ");
        assert!(text.contains("unless you have an enduring story"), "{text}");
    }
    assert!(!forge_test_blockers(&tool.replace("False", "Sometimes")).is_empty());
}
