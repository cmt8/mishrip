//! D-987. See docs/rules-notes/d987-event-controller-targets.md.
use card_model::{CounterKind as C, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const D: PlayerId = PlayerId(2);
const FOX: &str = "Name:Test Dusk Fox\nManaCost:0\nTypes:Artifact Creature Fox\nPT:2/3\nOracle:";
const MOON: &str = "Name:Test Dusk Bell\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ Opponent | TriggerZones$ Battlefield | Execute$ Drain | TriggerDescription$ Text.\n\
 SVar:Drain:DB$ LoseLife | Defined$ TriggeredPlayer | LifeAmount$ 2 | SubAbility$ Weaken\n\
 SVar:Weaken:DB$ PutCounter | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | CounterType$ M1M1 | CounterNum$ 1 | TargetsWithDefinedController$ TriggeredPlayer\nOracle:Text.";
const SHATTER: &str = "Name:Test Dusk Rider\nManaCost:0\nTypes:Creature Knight\nPT:3/3\n\
 T:Mode$ DamageDoneOnce | CombatDamage$ True | ValidSource$ Creature.Knight+YouCtrl | ValidTarget$ Player | TriggerZones$ Battlefield | Execute$ Break | TriggerDescription$ Text.\n\
 SVar:Break:DB$ Destroy | TargetMin$ 0 | TargetMax$ 1 | ValidTgts$ Artifact,Enchantment | TargetsWithDefinedController$ TriggeredTarget\nOracle:Text.";
const TAP: &str = "Name:Test Dusk Mist\nManaCost:0\nTypes:Creature Spirit\nPT:1/3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Lock | TriggerDescription$ Text.\n\
 SVar:Lock:DB$ Tap | ValidTgts$ Creature | TargetsWithDefinedController$ TriggeredDefendingPlayer\nOracle:Text.";
const AURA: &str = "Name:Test Dusk Cloak\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 T:Mode$ DamageDone | ValidSource$ Creature.AttachedBy | ValidTarget$ Player | TriggerZones$ Battlefield | Execute$ Recall | TriggerDescription$ Text.\n\
 SVar:Recall:DB$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | TargetsWithDefinedController$ TriggeredTarget\nOracle:Text.";
const TAKE: &str = "Name:Test Dusk Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn game(active: PlayerId, step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOX, MOON, SHATTER, TAP, AURA, TAKE], &[]),
        987,
    );
    sc.turn(active, step);
    for p in [A, B, D] {
        sc.library(p, "Forest", 5);
    }
    sc
}
fn candidates(s: &Script) -> Vec<ObjectId> {
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect()
}
#[test]
fn up_to_one_can_skip_but_an_illegal_chosen_target_stops_the_life_loss() {
    for (take, steal) in [(false, false), (true, false), (true, true)] {
        let mut sc = game(B, Step::PostcombatMain);
        sc.card(A, Battlefield, "Test Dusk Bell");
        sc.card(A, Battlefield, "Test Dusk Fox");
        sc.card(D, Battlefield, "Test Dusk Fox");
        let fox = sc.card(B, Battlefield, "Test Dusk Fox");
        sc.card(D, Hand, "Test Dusk Theft");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.who(), A);
        assert_eq!(candidates(&s), [fox]);
        if take {
            s.target_object(fox);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        if steal {
            s.pass()
                .cast("Test Dusk Theft")
                .target_object(fox)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(B).life, if steal { 40 } else { 38 });
        assert_eq!(
            s.st.object(fox).counters_of(C::MinusOne),
            u32::from(take && !steal)
        );
    }
}
fn hit(s: &mut Script) {
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    s.pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
}
#[test]
fn damage_recipient_limits_both_artifacts_and_enchantments() {
    let mut sc = game(A, Step::BeginningOfCombat);
    let rider = sc.card(A, Battlefield, "Test Dusk Rider");
    let artifact = sc.card(B, Battlefield, "Test Dusk Fox");
    let enchantment = sc.card(B, Battlefield, "Test Dusk Bell");
    sc.card(D, Battlefield, "Test Dusk Bell");
    sc.card(D, Battlefield, "Test Dusk Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(rider)).join(" ");
    assert!(text.contains("that player controls"), "{text}");
    hit(&mut s);
    assert_eq!(candidates(&s), [artifact, enchantment]);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.target_object(enchantment).pass_all();
        assert!(g.find(B, Graveyard, "Test Dusk Bell").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn aura_controller_chooses_from_the_damaged_players_creatures() {
    let mut sc = game(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, "Test Dusk Fox");
    let cloak = sc.card(D, Battlefield, "Test Dusk Cloak");
    sc.attach(cloak, attacker);
    let victim = sc.card(B, Battlefield, "Test Dusk Fox");
    sc.card(D, Battlefield, "Test Dusk Fox");
    let mut s = Script::new(sc.build());
    hit(&mut s);
    assert_eq!(s.who(), D);
    assert_eq!(candidates(&s), [victim]);
    s.target_object(victim).pass_all();
    assert!(s.find(B, Hand, "Test Dusk Fox").is_some());
}
#[test]
fn attacker_targets_only_the_defenders_creatures() {
    let mut sc = game(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Test Dusk Mist");
    sc.card(B, Battlefield, "Test Dusk Fox");
    let victim = sc.card(D, Battlefield, "Test Dusk Fox");
    let mut s = Script::new(sc.build());
    s.pass_all().pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: D, .. })
    });
    assert_eq!(candidates(&s), [victim]);
    s.target_object(victim).pass_all();
    assert!(s.st.object(victim).tapped);
}
#[test]
fn wrong_events_players_and_conflicting_filters_stay_blocked() {
    for bad in [
        MOON.replace("TriggeredPlayer", "TriggeredTarget"),
        TAP.replace("TriggeredDefendingPlayer", "TriggeredPlayer"),
        AURA.replace("TriggeredTarget", "TriggeredDefendingPlayer"),
        SHATTER.replace("Artifact,Enchantment", "Artifact,Player"),
        SHATTER.replace("Artifact,Enchantment", "Artifact.YouCtrl,Enchantment"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
