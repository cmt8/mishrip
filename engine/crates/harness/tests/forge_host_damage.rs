//! D-914. CR 303.4m, 608.2b,h. Invented scripts.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const AURA: &str = "Name:Test Echo Seal\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature.YouCtrl:creature you control\n\
 A:AB$ Attach | Cost$ 0 | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Hit | TriggerDescription$ Text.\n\
 SVar:Hit:DB$ DealDamage | DamageSource$ Enchanted | ValidTgts$ Any.!EnchantedBy | NumDmg$ P\n\
 SVar:P:Enchanted$CardPower\n\
 T:Mode$ DamageDoneOnce | ValidTarget$ Card.AttachedBy | Execute$ Echo | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Echo:DB$ DamageAll | ValidPlayers$ Opponent | NumDmg$ N | DamageSource$ TriggeredTargetLKICopy\n\
 SVar:N:TriggerCount$DamageAmount\nOracle:Enchant creature you control\\nWhen this Aura enters, enchanted creature deals damage equal to its power to any other target.\\nWhenever enchanted creature is dealt damage, it deals that much damage to each opponent.";
const BIRD: &str =
    "Name:Test Peak Healer\nManaCost:1\nTypes:Creature Bird\nPT:3/2\nK:Lifelink\nOracle:Lifelink";
const CRAB: &str = "Name:Test Peak Crab\nManaCost:2\nTypes:Creature Crab\nPT:1/4\nOracle:";
const BURN: &str = "Name:Test Peak Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Peak Mist\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Peak Wind\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[AURA, BIRD, CRAB, BURN, KILL, GROW], &[]),
        914,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    let aura = sc.card(A, Hand, "Test Echo Seal");
    sc.cards(
        A,
        Hand,
        &["Test Peak Spark", "Test Peak Mist", "Test Peak Wind"],
    );
    let bird = sc.card(A, Battlefield, "Test Peak Healer");
    let crab = sc.card(A, Battlefield, "Test Peak Crab");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(aura)).join(" ");
    assert!(
        text.contains("enchanted creature deals damage equal to its power to any other target")
            && text.contains("it deals that much damage to each opponent"),
        "{text}"
    );
    s.cast("Test Echo Seal").target_object(bird).pass_all();
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Object(bird)
    }));
    assert!(s.options().contains(&OptionDesc::Target {
        target: Target::Object(crab)
    }));
    (s, bird, crab)
}
#[test]
fn live_or_departed_creature_supplies_its_own_power_and_keywords() {
    for remove in [None, Some("Test Echo Seal"), Some("Test Peak Healer")] {
        let (mut s, bird, _) = scene();
        s.target_player(B);
        s.cast("Test Peak Wind").target_object(bird).pass_all();
        if let Some(name) = remove {
            s.cast("Test Peak Mist").target(name).pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.player(B).life, 35);
            assert_eq!(g.st.player(A).life, 45);
        }
        assert!(
            s.events[mark..]
                .iter()
                .any(|e| matches!(e,Event::DamageDealt{source,..}if *source==bird))
        );
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn reattaching_changes_the_dealer_and_can_invalidate_the_target() {
    for same in [true, false] {
        let (mut s, _, crab) = scene();
        if same {
            s.target_object(crab);
        } else {
            s.target_player(B);
        }
        s.activate("Test Echo Seal").target_object(crab).pass_all();
        let mark = s.events.len();
        s.pass_all();
        assert_eq!(s.st.player(B).life, if same { 40 } else { 39 });
        assert_eq!(s.st.player(A).life, 40);
        assert_eq!(s.st.object(crab).damage_marked, 0);
        assert_eq!(
            s.events[mark..]
                .iter()
                .any(|e| matches!(e,Event::DamageDealt{source,..}if *source==crab)),
            !same
        );
    }
}
#[test]
fn damage_to_the_original_host_still_hits_all_opponents_after_lethal_damage() {
    let (mut s, bird, _) = scene();
    s.target_player(B);
    s.cast("Test Peak Spark").target_object(bird).pass_all();
    assert!(s.find(A, Graveyard, "Test Peak Healer").is_some());
    assert!(s.find(A, Graveyard, "Test Echo Seal").is_some());
    s.pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert_eq!(s.st.player(C).life, 38);
    assert_eq!(s.st.player(A).life, 44);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 35);
    assert_eq!(s.st.player(A).life, 47);
}
#[test]
fn moving_the_aura_does_not_change_a_damage_event_recipient() {
    let (mut s, bird, crab) = scene();
    s.target_player(B);
    s.activate("Test Echo Seal")
        .target_object(crab)
        .pass_all()
        .pass_all();
    s.cast("Test Peak Spark").target_object(crab).pass_all();
    s.activate("Test Echo Seal")
        .target_object(bird)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(B).life, 37);
    assert_eq!(s.st.player(C).life, 38);
}
#[test]
fn unbound_or_uncertain_host_references_fail_closed() {
    for bad in [
        AURA.replace("Any.!EnchantedBy", "Any"),
        AURA.replace("ValidCard$ Card.Self", "ValidCard$ Creature"),
        AURA.replace("Enchanted$CardPower", "Enchanted$CardToughness"),
        AURA.replace("TriggeredTargetLKICopy", "TriggeredSourceLKICopy"),
        AURA.replace("DamageDoneOnce", "DamageDealtOnce"),
        AURA.replace("ValidTarget$ Card.AttachedBy", "ValidTarget$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2640. An attached source can deal damage to several recipients.
const RETURN_DAMAGE: &str = "Name:Test Return Seal\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 A:AB$ Attach | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\n\
 T:Mode$ DamageDealtOnce | ValidSource$ Card.AttachedBy | Execute$ Return | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Return:DB$ DealDamage | Defined$ TriggeredSourceLKICopy | NumDmg$ N\n\
 SVar:N:TriggerCount$DamageAmount\nOracle:Text.";
const CINDER: &str = "Name:Test Grey Cinder\nManaCost:1\nTypes:Creature Elemental\nPT:1/6\nK:Shroud\n\
 A:AB$ DamageAll | Cost$ 0 | ValidPlayers$ Opponent | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Shroud";
const WARD: &str = "Name:Test Grey Guard\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Player | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const EXIT: &str = "Name:Test Grey Gate\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | SubAbility$ Return | SpellDescription$ Text.\n\
SVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ All | Destination$ Battlefield | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile target creature you control, then return that card to the battlefield under its owner's control.";
const SEAL: &str = "Test Return Seal";
const SOURCE: &str = "Test Grey Cinder";
fn cinder(shroud: bool) -> (Script, ObjectId, ObjectId, ObjectId) {
    let dealer = if shroud {
        CINDER.into()
    } else {
        CINDER
            .replace("K:Shroud\n", "")
            .replace("Oracle:Shroud", "Oracle:")
    };
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[RETURN_DAMAGE, &dealer, WARD, EXIT, CRAB, KILL], &[]),
        2640,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 6);
    }
    let aura = sc.card(A, Battlefield, SEAL);
    let host = sc.card(A, Battlefield, SOURCE);
    let other = sc.card(A, Battlefield, "Test Peak Crab");
    sc.attach(aura, host);
    sc.cards(
        A,
        Hand,
        &[
            "Test Grey Guard",
            "Test Grey Guard",
            "Test Grey Gate",
            "Test Peak Mist",
        ],
    );
    (Script::new(sc.build()), aura, host, other)
}
#[test]
fn aggregate_only_actual_damage_then_use_the_same_dealer_without_targeting() {
    for prevented in 0..=2 {
        let (mut s, aura, host, other) = cinder(true);
        let text = rules_text(s.st.card_def(aura)).join(" ");
        assert!(
            text.contains("enchanted creature deals damage")
                && text.contains("deals that much damage"),
            "{text}"
        );
        for p in [B, C].into_iter().take(prevented) {
            s.cast("Test Grey Guard").target_player(p).pay().pass_all();
        }
        s.activate(SOURCE).pay().pass_all();
        assert_eq!(s.st.stack.len(), usize::from(prevented < 2));
        if prevented == 2 {
            continue;
        }
        let amount = 4 - 2 * prevented as u32;
        assert_eq!(s.st.stack[0].facts.amount, amount);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.activate(SEAL)
                .target_object(other)
                .pay()
                .pass_all()
                .pass_all();
            assert_eq!(g.st.object(other).damage_marked, 0);
            assert_eq!(g.st.object(host).damage_marked, amount);
            assert_eq!(g.count(|e|matches!(e,Event::DamageDealt{source,target:engine_core::events::DamageTarget::Object(id),..}if *source==aura&&*id==host)),1);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn an_absent_aura_can_still_deal_damage_but_a_returned_creature_is_different() {
    for moved_host in [false, true] {
        let (mut s, aura, host, _) = cinder(false);
        s.activate(SOURCE).pay().pass_all();
        if moved_host {
            s.cast("Test Grey Gate").target_object(host);
        } else {
            s.cast("Test Peak Mist").target_object(aura);
        }
        s.pay().pass_all().pass_all();
        assert!(!s.st.still_there(aura));
        let current = s.find(A, Battlefield, SOURCE).unwrap();
        assert_eq!(current != host, moved_host);
        assert_eq!(
            s.st.object(current).damage_marked,
            if moved_host { 0 } else { 4 }
        );
    }
}
#[test]
fn reject_damage_without_a_unique_host_dealer() {
    for bad in [
        RETURN_DAMAGE.replace("DamageDealtOnce", "DamageDoneOnce"),
        RETURN_DAMAGE.replace("ValidSource$ Card.AttachedBy | ", ""),
        RETURN_DAMAGE.replace("TriggeredSourceLKICopy", "TriggeredTargetLKICopy"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_loss_of_life_uses_the_dealers_current_or_last_controller() {
    let toll = RETURN_DAMAGE.replace(
        "DealDamage | Defined$ TriggeredSourceLKICopy | NumDmg$ N",
        "LoseLife | Defined$ TriggeredSourceController | LifeAmount$ N",
    );
    let dealer = CINDER
        .replace("K:Shroud\n", "")
        .replace("Oracle:Shroud", "Oracle:");
    let take = "Name:Test Grey Lease\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    for leaves in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[&toll, &dealer, take, KILL], &[]),
            2640,
        );
        sc.turn(A, Step::PostcombatMain);
        for p in [A, B, C] {
            sc.library(p, "Island", 6);
        }
        let aura = sc.card(C, Battlefield, SEAL);
        let host = sc.card(A, Battlefield, SOURCE);
        sc.attach(aura, host);
        sc.card(A, Hand, "Test Peak Mist");
        sc.card(B, Hand, "Test Grey Lease");
        let mut s = Script::new(sc.build());
        s.activate(SOURCE).pay().pass_all();
        assert_eq!(s.st.stack[0].controller, C);
        s.pass()
            .cast("Test Grey Lease")
            .target_object(host)
            .pay()
            .pass_all();
        if leaves {
            s.cast("Test Peak Mist")
                .target_object(host)
                .pay()
                .pass_all();
            assert!(!s.st.still_there(host));
        }
        s.pass_all();
        assert_eq!(
            (
                s.st.player(A).life,
                s.st.player(B).life,
                s.st.player(C).life
            ),
            (40, 34, 38)
        );
    }
}
